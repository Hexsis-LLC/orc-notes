//! The SQLite store: where the database lives, how connections are set up, and
//! how each command runs in one transaction (ADR 0002).

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::schema;
use rusqlite::{Connection, Transaction, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The app identifier the database folder is named after, shared with the
/// desktop app.
pub const APP_IDENTIFIER: &str = crate::names::IDENTIFIER;

/// The environment variable that replaces the data folder.
pub const DATA_DIR_ENV: &str = crate::names::DATA_DIR_ENV;

/// The database's file name inside the data folder.
pub const DATABASE_FILE: &str = crate::names::DATABASE_FILE;

/// How long a command waits for another writer before giving up.
pub const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// The OS app-data folder the data folder lives in, such as
/// `~/Library/Application Support` on macOS.
pub fn app_data_base() -> Option<PathBuf> {
    dirs::data_dir()
}

/// The data folder: `ORCNOTES_DATA_DIR` when set, else the OS app-data folder
/// joined with [`APP_IDENTIFIER`], after moving the data folder from before
/// the rename into it ([`crate::data_move`]).
pub fn data_dir() -> Result<PathBuf> {
    data_dir_resolving_move().map(|(dir, _)| dir)
}

/// [`data_dir`], and what the move did when this call moved the data
/// folder from before the rename, for the notice that reports it. With
/// `ORCNOTES_DATA_DIR` set nothing moves.
pub fn data_dir_resolving_move() -> Result<(PathBuf, Option<crate::data_move::DataMoved>)> {
    crate::renamed::ensure_no_renamed_variables()?;
    if let Some(dir) = std::env::var_os(DATA_DIR_ENV).filter(|dir| !dir.is_empty()) {
        return Ok((PathBuf::from(dir), None));
    }
    let base = dirs::data_dir().ok_or_else(|| {
        Error::new(
            ErrorCode::Io,
            format!("couldn't find the app-data folder; set {DATA_DIR_ENV} to choose one"),
        )
    })?;
    let moved = crate::data_move::resolve(&base)?;
    Ok((base.join(APP_IDENTIFIER), moved))
}

/// An open Orc Notes database.
#[derive(Debug)]
pub struct Store {
    conn: Connection,
    path: PathBuf,
    /// The connected machine its writes are by, if this machine is
    /// connected to a sync service.
    writer: Option<crate::sync::scope::Writer>,
    /// Whether a catch-up's transaction is open ([`Store::begin_catch_up`]),
    /// so each write runs in a savepoint of it.
    catching_up: bool,
    /// The changesets of the writes made since [`Store::capture_undo`], when
    /// they're kept for an undo log.
    captured: Option<Vec<Vec<String>>>,
}

impl Store {
    /// Opens the database in [`data_dir`].
    pub fn open_default() -> Result<Store> {
        Store::open(&data_dir()?)
    }

    /// Opens (creating if needed) the database in `dir`, migrating it to the
    /// newest schema and backing it up first when it already existed.
    pub fn open(dir: &Path) -> Result<Store> {
        let path = dir.join(DATABASE_FILE);
        let existed = std::fs::metadata(&path)
            .map(|meta| meta.len() > 0)
            .unwrap_or(false);
        if !existed {
            create_private_dir(dir)?;
        }
        let mut conn = Connection::open(&path)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.pragma_update(None, "foreign_keys", true)?;
        crate::sync::scope::register(&conn)?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version != schema::SCHEMA_VERSION {
            if version > schema::SCHEMA_VERSION {
                return Err(Error::new(
                    ErrorCode::DatabaseTooNew,
                    format!(
                        "the database at {} uses schema {version}, newer than this CLI's {}; upgrade orcnotes",
                        path.display(),
                        schema::SCHEMA_VERSION
                    ),
                ));
            }
            conn.pragma_update(None, "journal_mode", "WAL")?;
            schema::migrate(&mut conn, |found| {
                if existed {
                    backup(&path, dir, found)?;
                }
                Ok(())
            })?;
        }
        crate::deletion::finish_owed_checkpoints(&conn, dir);
        crate::sync::receive::finish_owed_checkpoint(&conn);
        Ok(Store {
            conn,
            path,
            writer: None,
            catching_up: false,
            captured: None,
        })
    }

    /// Names the connected machine every later write is by, or none when
    /// this machine isn't connected. A connected machine's writes get an
    /// operation ID, its machine on their history rows, and short IDs in its
    /// slot.
    pub fn set_writer(&mut self, writer: Option<crate::sync::scope::Writer>) {
        self.writer = writer;
    }

    /// The connected machine writes are by, if any.
    pub fn writer(&self) -> Option<&crate::sync::scope::Writer> {
        self.writer.as_ref()
    }

    /// The database file's path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The data folder holding the database.
    pub fn data_dir(&self) -> PathBuf {
        self.path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf()
    }

    /// Copies the database beside itself, as `orcnotes.db.backup-<label>-<time>`,
    /// before a change that can't be undone by a later write, such as
    /// renumbering instructions when the machine connects. Run outside a
    /// write: `VACUUM INTO` refuses to run in a transaction.
    pub fn back_up(&self, label: &str) -> Result<PathBuf> {
        let stamp: String = clock::system_now()
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect();
        let dir = self.path.parent().unwrap_or_else(|| Path::new("."));
        copy_to_new_file(
            &self.conn,
            dir,
            &format!("{DATABASE_FILE}.backup-{label}-{stamp}"),
        )
    }

    /// The underlying connection, for reads outside a command transaction.
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Runs `f` in one read transaction, or, during a catch-up, in its
    /// transaction.
    pub fn read<T>(&mut self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        if self.catching_up {
            return f(&self.conn);
        }
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Deferred)?;
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }

    /// Runs `f` in one `BEGIN IMMEDIATE` transaction, committing only when it
    /// succeeds, so a failed command leaves the database as it was. The
    /// write takes one time, this machine's clock when it begins, which
    /// every row it writes carries ([`crate::sync::scope`]). During a
    /// catch-up it runs in a savepoint of the catch-up's transaction
    /// instead. With workspaces shared ([`crate::sync::SHARING`]), a
    /// connected machine's own write to one held here keeps an undo log of
    /// what it changed (sync-service FR-019).
    pub fn write<T>(&mut self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let writer = self.writer.clone();
        let replaying = crate::sync::scope::time().is_some();
        let own = crate::sync::SHARING && writer.is_some() && !replaying;
        let mut session = if own || self.captured.is_some() {
            Some(crate::sync::undo::record(&self.conn)?)
        } else {
            None
        };
        let value = self.in_transaction(|tx| {
            // A replay sets its own scope, the operation's, around its writes.
            if replaying {
                let value = f(tx)?;
                crate::sync::scope::store_cursor(tx)?;
                return Ok(value);
            }
            let (value, _) = crate::sync::scope::record(clock::system_now(), writer, || {
                let value = f(tx)?;
                if let Some(session) = session.as_mut() {
                    crate::sync::undo::keep_own(tx, session)?;
                }
                Ok(value)
            });
            let value = value?;
            crate::sync::scope::store_cursor(tx)?;
            Ok(value)
        })?;
        let changes = captured_changes(session, self.captured.is_some())?;
        if let (Some(changes), Some(captured)) = (changes, self.captured.as_mut()) {
            captured.push(changes);
        }
        Ok(value)
    }

    /// [`Store::write`], waiting at most `within` for the database while
    /// another process holds it, rather than [`BUSY_TIMEOUT`]: a database
    /// still held then fails with `DATABASE_BUSY`, and `within` of zero
    /// tries once. SQLite's own wait can overshoot its limit by a tenth of
    /// a second or more, so this tries again itself, every
    /// [`Store::RETRY_HELD`], and stops on time, as a command's network
    /// budget needs (sync-service FR-038, #202).
    pub fn write_within<T>(
        &mut self,
        within: Duration,
        f: impl Fn(&Connection) -> Result<T>,
    ) -> Result<T> {
        let deadline = std::time::Instant::now() + within;
        self.conn.busy_timeout(Duration::ZERO)?;
        let written = loop {
            match self.write(&f) {
                Err(error) if error.code == ErrorCode::DatabaseBusy => {
                    let left = deadline.saturating_duration_since(std::time::Instant::now());
                    if left.is_zero() {
                        break Err(error);
                    }
                    std::thread::sleep(left.min(Store::RETRY_HELD));
                }
                other => break other,
            }
        };
        self.conn.busy_timeout(BUSY_TIMEOUT)?;
        written
    }

    /// How often [`Store::write_within`] tries a held database again.
    pub const RETRY_HELD: Duration = Duration::from_millis(5);

    /// Runs `f` in one `BEGIN IMMEDIATE` transaction with no write scope of
    /// its own, for a replay that sets its own ([`crate::sync::replay`]),
    /// or in a savepoint during a catch-up.
    pub fn write_unscoped<T>(&mut self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let session = if self.captured.is_some() {
            Some(crate::sync::undo::record(&self.conn)?)
        } else {
            None
        };
        let value = self.in_transaction(|tx| {
            let value = f(tx)?;
            crate::sync::scope::store_cursor(tx)?;
            Ok(value)
        })?;
        let changes = captured_changes(session, self.captured.is_some())?;
        if let (Some(changes), Some(captured)) = (changes, self.captured.as_mut()) {
            captured.push(changes);
        }
        Ok(value)
    }

    /// Runs `f` in a write transaction of its own, or, during a catch-up, in
    /// a savepoint that a failure rolls back alone.
    fn in_transaction<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        if self.catching_up {
            // SQLite takes back the whole transaction itself on some
            // failures, as when the disk is full; a savepoint would then
            // begin, and commit, one of its own.
            if self.conn.is_autocommit() {
                return Err(Error::new(
                    ErrorCode::Storage,
                    "the catch-up's transaction is no longer open, since an earlier write in it failed",
                ));
            }
            self.conn.execute_batch("SAVEPOINT orcnotes_write")?;
            return match f(&self.conn) {
                Ok(value) => {
                    self.conn.execute_batch("RELEASE orcnotes_write")?;
                    Ok(value)
                }
                Err(error) => {
                    self.conn
                        .execute_batch("ROLLBACK TO orcnotes_write; RELEASE orcnotes_write")?;
                    Err(error)
                }
            };
        }
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }

    /// Opens a catch-up's transaction: until [`Store::end_catch_up`], every
    /// write runs in a savepoint of it, so the whole catch-up, the rewinding,
    /// the arrivals, the own operations applied again, and the cursor,
    /// commits as one, or not at all (sync-service FR-019).
    pub fn begin_catch_up(&mut self) -> Result<()> {
        self.conn.execute_batch("BEGIN IMMEDIATE")?;
        self.catching_up = true;
        Ok(())
    }

    /// Commits the catch-up's transaction when `commit`, and otherwise rolls
    /// it back.
    pub fn end_catch_up(&mut self, commit: bool) -> Result<()> {
        if !self.catching_up {
            return Ok(());
        }
        self.catching_up = false;
        self.conn
            .execute_batch(if commit { "COMMIT" } else { "ROLLBACK" })?;
        Ok(())
    }

    /// Opens a unit every write runs in until [`Store::end_atomic`], so
    /// they commit or roll back as one: a savepoint of the catch-up's
    /// transaction, or, outside a catch-up, a transaction of its own. A
    /// replay runs its command's writes in one, since it knows whether they
    /// did what the operation recorded only once they're done (#227).
    pub fn begin_atomic(&mut self) -> Result<Atomic> {
        let captured = self.captured.as_ref().map(Vec::len);
        if self.catching_up {
            self.conn.execute_batch("SAVEPOINT orcnotes_atomic")?;
            return Ok(Atomic {
                own_transaction: false,
                captured,
            });
        }
        self.begin_catch_up()?;
        Ok(Atomic {
            own_transaction: true,
            captured,
        })
    }

    /// Commits `atomic` when `commit`, and otherwise rolls it back, with
    /// what [`Store::capture_undo`] kept of its writes, so an undo log
    /// holds nothing they changed.
    pub fn end_atomic(&mut self, atomic: Atomic, commit: bool) -> Result<()> {
        if !commit && let (Some(kept), Some(captured)) = (atomic.captured, self.captured.as_mut()) {
            captured.truncate(kept);
        }
        if atomic.own_transaction {
            return self.end_catch_up(commit);
        }
        self.conn.execute_batch(if commit {
            "RELEASE orcnotes_atomic"
        } else {
            "ROLLBACK TO orcnotes_atomic; RELEASE orcnotes_atomic"
        })?;
        Ok(())
    }

    /// Commits the catch-up's transaction with the unit open in it, and goes
    /// on in a new one of each. SQLite checks a foreign key a write put off
    /// (`PRAGMA defer_foreign_keys`) only then: when one names nothing, this
    /// fails, and the unit, still open, holds none of its writes.
    pub fn commit_unit(&mut self) -> rusqlite::Result<()> {
        let committed = self.conn.execute_batch("COMMIT");
        if committed.is_ok() {
            self.conn
                .execute_batch("BEGIN IMMEDIATE; SAVEPOINT orcnotes_atomic")?;
        } else if !self.conn.is_autocommit() {
            self.conn
                .execute_batch("ROLLBACK TO orcnotes_atomic; PRAGMA defer_foreign_keys = OFF")?;
        }
        committed
    }

    /// Whether a catch-up's transaction is open.
    pub fn catching_up(&self) -> bool {
        self.catching_up
    }

    /// Keeps what every later write changes, until [`Store::take_undo`].
    pub fn capture_undo(&mut self) {
        self.captured = Some(Vec::new());
    }

    /// The undo log of the writes made since [`Store::capture_undo`]: the
    /// changeset that takes them all back.
    pub fn take_undo(&mut self) -> Result<String> {
        let captured = self.captured.take().unwrap_or_default();
        crate::sync::undo::undo_of(&captured)
    }
}

/// A unit of writes [`Store::begin_atomic`] opened, which
/// [`Store::end_atomic`] commits or rolls back.
#[derive(Debug)]
#[must_use = "an atomic unit is ended with Store::end_atomic"]
pub struct Atomic {
    /// Whether it's a transaction of its own, rather than a savepoint of a
    /// catch-up's.
    own_transaction: bool,
    /// How many writes' changes were captured for an undo log when it
    /// began, if any were being.
    captured: Option<usize>,
}

/// What `session` recorded of a write that succeeded, when `capturing`.
fn captured_changes(
    recording: Option<crate::sync::undo::Recording<'_>>,
    capturing: bool,
) -> Result<Option<Vec<String>>> {
    match (recording, capturing) {
        (Some(mut recording), true) => Ok(Some(recording.changes()?)),
        _ => Ok(None),
    }
}

fn create_private_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Writes a copy of the database, at schema `version`, next to it. It runs
/// inside the migration's write transaction, so it reads through a second
/// connection, which WAL lets read while the first holds the write lock. The
/// reader opens before the backup file exists, so failing to open it leaves
/// no file behind.
fn backup(path: &Path, dir: &Path, version: i64) -> Result<()> {
    let reader = Connection::open(path)?;
    reader.busy_timeout(BUSY_TIMEOUT)?;
    let stamp: String = clock::system_now()
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    copy_to_new_file(
        &reader,
        dir,
        &format!("{DATABASE_FILE}.backup-v{version}-{stamp}"),
    )?;
    Ok(())
}

/// Copies the database `reader` reads into a new file named after `name` in
/// `dir`, and removes that file again when the copy fails, so a failed backup
/// leaves no empty file.
fn copy_to_new_file(reader: &Connection, dir: &Path, name: &str) -> Result<PathBuf> {
    let target = new_backup_file(dir, name)?;
    if let Err(error) = reader.execute("VACUUM INTO ?1", [target.to_string_lossy().into_owned()]) {
        let _ = std::fs::remove_file(&target);
        return Err(error.into());
    }
    Ok(target)
}

/// Creates an empty file named `name` in `dir`, or `name-2`, `name-3`, and so
/// on when that name is taken, so two backups never share a file. `VACUUM
/// INTO` writes into an empty file.
fn new_backup_file(dir: &Path, name: &str) -> Result<PathBuf> {
    const ATTEMPTS: u32 = 1_000;
    for attempt in 1..=ATTEMPTS {
        let target = if attempt == 1 {
            dir.join(name)
        } else {
            dir.join(format!("{name}-{attempt}"))
        };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(_) => return Ok(target),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(Error::new(
        ErrorCode::Io,
        format!(
            "couldn't name a backup of the database in {}",
            dir.display()
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    // `VACUUM INTO` refuses to run inside a transaction, which makes the copy
    // fail after its file has been created.
    mod given_a_reader_inside_a_transaction {
        use super::*;

        fn setup() -> (tempfile::TempDir, Connection) {
            let dir = tempfile::tempdir().unwrap();
            let reader = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            reader
                .execute_batch("CREATE TABLE kept (id INTEGER); BEGIN;")
                .unwrap();
            (dir, reader)
        }

        mod when_a_backup_is_copied {
            use super::*;

            fn act() -> (tempfile::TempDir, Result<PathBuf>) {
                let (dir, reader) = setup();
                let result = copy_to_new_file(&reader, dir.path(), "orcnotes.db.backup-test");
                (dir, result)
            }

            #[test]
            fn then_it_fails() {
                let (_dir, result) = act();
                assert!(result.is_err());
            }

            #[test]
            fn then_no_backup_file_is_left() {
                let (dir, _) = act();
                assert!(!dir.path().join("orcnotes.db.backup-test").exists());
            }
        }
    }
}
