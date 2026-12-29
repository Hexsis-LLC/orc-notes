//! The one-time move of the data folder from before the rename to Orc Notes
//! (rename track FR-004, FR-005, ADR 0012).
//!
//! OR Notes kept its data in `<app-data>/com.exaby73.ornotes/ornotes.db`;
//! Orc Notes keeps it in `<app-data>/com.hexsis.orcnotes/orcnotes.db`. The
//! first CLI command or app start that finds the old folder holding a
//! database moves it, as a state machine whose every state the file system
//! alone shows, so a run killed at any point is finished or refused truly by
//! the next one:
//!
//! 1. lock [`LOCK_FILE`] in the parent folder, so one move runs at a time,
//!    and decide what to do only under the lock;
//! 2. claim the new folder with `create_dir`;
//! 3. refuse while any process holds SQLite's locks on the old database,
//!    then write the journal ([`JOURNAL`]): where the backup goes and the
//!    old database's size and modification time;
//! 4. copy the database through a scratch folder with `VACUUM INTO` to a
//!    temporary name, check it with `PRAGMA integrity_check`, and fsync it;
//! 5. check the old database is unchanged;
//! 6. **commit**: rename the copy to `orcnotes.db`.
//!
//! Before the commit only temporary names exist in the new folder, and a
//! failed or interrupted run's are deleted. After it the new database is the
//! data, so nothing is deleted: the rest only finishes, and each step is safe
//! to repeat:
//!
//! 7. copy every other file under a temporary name, fsync it, and rename it
//!    in, recursing into folders that exist and keeping files the new folder
//!    holds;
//! 8. write [`MOVED_RECORD`];
//! 9. check the old database is unchanged, rename the old folder to its
//!    backup, and check the backup is still unchanged;
//! 10. leave a plain file at the old path saying where the data went, so an
//!     old `ornotes` binary stops instead of starting a second, empty
//!     database there;
//! 11. remove the journal.
//!
//! If the old database changed after the commit, or the old path holds a
//! database again, the move refuses with `DATA_FOLDERS_CONFLICT`. Whichever
//! run finishes the move reports it. Once the old path is a plain file or
//! absent, resolving costs two `stat` calls.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::names::{self, legacy};
use crate::whole_file;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// The file in the new data folder that records the move.
pub const MOVED_RECORD: &str = "moved-from-ornotes.json";

/// The lock file, in the parent folder beside both data folders, that one
/// move holds at a time. It is never deleted, so every run locks the same
/// file, and it isn't inside a folder a failed run could remove.
pub const LOCK_FILE: &str = ".com.hexsis.orcnotes.move.lock";

/// The journal, in the new folder: written before the copy and removed
/// last, so its presence says a move started and hasn't finished. Whether
/// `orcnotes.db` exists beside it says which side of the commit it stopped.
pub const JOURNAL: &str = ".move-from-ornotes.in-progress";

/// The scratch folder, in the new folder, the old database and its WAL are
/// copied into before `VACUUM INTO` reads them: a temporary name.
const SCRATCH_DIR: &str = ".move-from-ornotes.scratch";

/// The copy of the database before the commit: a temporary name.
const COPY: &str = ".move-from-ornotes.copy.db";

/// The suffix of the temporary name each other file is copied to before it
/// is renamed in.
const TEMPORARY: &str = ".move-from-ornotes.tmp";

/// How long a move waits for another process's move before refusing.
const LOCK_WAIT: Duration = Duration::from_secs(10);

/// What a move did, for the notice that reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DataMoved {
    /// The old data folder, now a plain file.
    pub from: PathBuf,
    /// The new data folder.
    pub to: PathBuf,
    /// The old folder, renamed and untouched.
    pub backup: PathBuf,
}

/// A step of the move, named in a `DATA_MOVE_FAILED` refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Lock,
    Claim,
    CopyDatabase,
    CheckCopy,
    Commit,
    CopyFiles,
    Record,
    Backup,
    Marker,
}

impl Step {
    pub fn as_str(self) -> &'static str {
        match self {
            Step::Lock => "lock",
            Step::Claim => "claim",
            Step::CopyDatabase => "copy_database",
            Step::CheckCopy => "check_copy",
            Step::Commit => "commit",
            Step::CopyFiles => "copy_files",
            Step::Record => "record",
            Step::Backup => "backup",
            Step::Marker => "marker",
        }
    }

    /// Whether the step comes after the commit, when the new database is
    /// the data and a failure leaves the move to finish, not to undo.
    pub fn after_commit(self) -> bool {
        matches!(
            self,
            Step::CopyFiles | Step::Record | Step::Backup | Step::Marker
        )
    }
}

/// A point between two steps where a test stops the move as a kill would:
/// nothing after it runs, not even the cleanup of a failure.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    AfterClaim,
    AfterJournal,
    DuringDatabaseCopy,
    BeforeCommit,
    AfterCommit,
    BeforeFileRename,
    DuringFiles,
    AfterFiles,
    AfterRecord,
    AfterBackup,
    AfterMarker,
}

impl Stop {
    /// Every point, in the order the move reaches them.
    pub const ALL: [Stop; 11] = [
        Stop::AfterClaim,
        Stop::AfterJournal,
        Stop::DuringDatabaseCopy,
        Stop::BeforeCommit,
        Stop::AfterCommit,
        Stop::BeforeFileRename,
        Stop::DuringFiles,
        Stop::AfterFiles,
        Stop::AfterRecord,
        Stop::AfterBackup,
        Stop::AfterMarker,
    ];
}

/// What a stopped move unwinds with, so a test can tell it from a panic.
#[doc(hidden)]
#[derive(Debug)]
pub struct Stopped(pub Stop);

/// Where a test writes to the old database, as an old CLI still running
/// would.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// After the copy, before the commit.
    AfterCopy,
    /// After the commit, before the old folder is renamed.
    AfterCommit,
    /// After the old folder is renamed to the backup.
    AfterBackup,
}

/// Test hooks into the move.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Hooks {
    /// Fail after this step as if it had failed.
    pub fail_at: Option<Step>,
    /// Stop here as a kill would.
    pub stop_at: Option<Stop>,
    /// Write to the old database here.
    pub change_at: Option<Change>,
    /// Make putting a changed backup back fail, by filling the old path.
    pub block_put_back: bool,
    /// Wait this long for another run's lock instead of [`LOCK_WAIT`].
    pub wait: Option<Duration>,
}

/// Moves the old data folder under `base`, the OS app-data folder, when it
/// holds a database, or finishes a move an earlier run started, and says
/// what moved.
pub fn resolve(base: &Path) -> Result<Option<DataMoved>> {
    resolve_with(base, Hooks::default())
}

/// [`resolve`] with test hooks.
#[doc(hidden)]
pub fn resolve_with(base: &Path, hooks: Hooks) -> Result<Option<DataMoved>> {
    let paths = Paths::new(base);
    match old_state(&paths.old).map_err(Error::as_unchanged)? {
        Old::Database => {}
        // A move started and unfinished, or finished but for its journal.
        _ if paths.journal.exists() => {}
        _ => return Ok(None),
    }
    let _lock = lock(&paths.lock, hooks.wait.unwrap_or(LOCK_WAIT))
        .map_err(|error| failed(Step::Lock, &paths, error))?;
    // Decide only under the lock: another run may have moved, finished, or
    // undone everything while this one waited.
    locked(&paths, hooks)
}

/// Whether data from before the rename is waiting to move under `base`, for
/// a build that may not move it: it moves nothing, and refuses with
/// `DATA_FOLDERS_CONFLICT` when both folders hold a database.
pub fn waiting(base: &Path) -> Result<bool> {
    let paths = Paths::new(base);
    let journal = paths.journal.exists();
    let committed = paths.database.exists();
    Ok(match old_state(&paths.old)? {
        Old::Database if committed && !journal => return Err(conflict(&paths, None)),
        Old::Database => true,
        // Committed, and waiting for the old path's marker.
        Old::Missing => journal && committed,
        Old::Marker | Old::Other => false,
    })
}

/// Every path the move uses under one parent folder.
struct Paths {
    old: PathBuf,
    new: PathBuf,
    database: PathBuf,
    journal: PathBuf,
    scratch: PathBuf,
    copy: PathBuf,
    record: PathBuf,
    lock: PathBuf,
}

impl Paths {
    fn new(base: &Path) -> Paths {
        let new = base.join(names::IDENTIFIER);
        Paths {
            old: base.join(legacy::IDENTIFIER),
            database: new.join(names::DATABASE_FILE),
            journal: new.join(JOURNAL),
            scratch: new.join(SCRATCH_DIR),
            copy: new.join(COPY),
            record: new.join(MOVED_RECORD),
            lock: base.join(LOCK_FILE),
            new,
        }
    }

    fn old_database(&self) -> PathBuf {
        self.old.join(legacy::DATABASE_FILE)
    }
}

/// What is at the old path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Old {
    Missing,
    /// A folder holding the old database.
    Database,
    /// A plain file: the marker a move leaves.
    Marker,
    /// A folder without a database, or something else.
    Other,
}

/// What is at the old path: one `stat` unless it's a folder. A symbolic link
/// to a folder holding the database is refused, never skipped, or the old CLI
/// keeps using the data through the link while Orc Notes starts empty.
fn old_state(old: &Path) -> Result<Old> {
    match fs::symlink_metadata(old) {
        Ok(meta) if meta.is_dir() => Ok(if old.join(legacy::DATABASE_FILE).is_file() {
            Old::Database
        } else {
            Old::Other
        }),
        Ok(meta) if meta.file_type().is_symlink() => {
            if old.join(legacy::DATABASE_FILE).is_file() {
                Err(linked_old_folder(old))
            } else {
                Ok(Old::Other)
            }
        }
        Ok(meta) if meta.is_file() => Ok(Old::Marker),
        Ok(_) => Ok(Old::Other),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Old::Missing),
        Err(error) => Err(error.into()),
    }
}

/// The journal: what a started move needs to finish, written before its
/// copy so every later run can read it.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Journal {
    backup: PathBuf,
    fingerprint: Fingerprint,
    started_at: String,
}

/// The journal, if one is there and readable. An unreadable one can't
/// guide a finish, so it counts as none.
fn read_journal(path: &Path) -> Result<Option<Journal>> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn locked(paths: &Paths, hooks: Hooks) -> Result<Option<DataMoved>> {
    let old = old_state(&paths.old)?;
    let committed = paths.database.exists();
    let journal = if paths.journal.exists() {
        read_journal(&paths.journal)?
    } else {
        None
    };
    match (journal, committed) {
        // Before the commit: what the journal's run made is temporary.
        (_, false) => {
            clear_uncommitted(paths)?;
            if old == Old::Database {
                fresh_move(paths, hooks)
            } else {
                Ok(None)
            }
        }
        (Some(journal), true) => finish(paths, &journal, old, hooks).map(Some),
        // A database in the new folder that no move of ours committed.
        (None, true) => {
            if paths.journal.exists() {
                remove_if_there(&paths.journal)?;
            }
            match old {
                Old::Database => Err(conflict(paths, None)),
                _ => Ok(None),
            }
        }
    }
}

/// Removes the temporary names a move makes before its commit. They hold
/// nothing that isn't still in the old folder.
fn clear_uncommitted(paths: &Paths) -> Result<()> {
    if paths.scratch.exists() {
        fs::remove_dir_all(&paths.scratch)?;
    }
    remove_if_there(&paths.copy)?;
    remove_if_there(&paths.journal)?;
    Ok(())
}

fn remove_if_there(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn fresh_move(paths: &Paths, hooks: Hooks) -> Result<Option<DataMoved>> {
    let mut created_new = false;
    match before_commit(paths, hooks, &mut created_new) {
        Ok(journal) => finish(paths, &journal, Old::Database, hooks).map(Some),
        Err(error) => {
            // Only temporary names, and the folder if this run made it and
            // nothing else wrote there; the next run clears any left.
            let _ = clear_uncommitted(paths);
            if created_new {
                let _ = fs::remove_dir(&paths.new);
            }
            Err(error.as_unchanged())
        }
    }
}

/// Steps 2 to 6: everything up to and including the commit.
fn before_commit(paths: &Paths, hooks: Hooks, created_new: &mut bool) -> Result<Journal> {
    let fail = |step: Step, error: Error| failed(step, paths, error);
    // Made the user's alone in the same call, so no kill leaves it open to
    // others; the mode is set again in case the umask removed the owner's
    // bits.
    match create_private_dir(&paths.new) {
        Ok(()) => {
            *created_new = true;
            stop(hooks, Stop::AfterClaim);
            make_private(&paths.new).map_err(|error| fail(Step::Claim, error))?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(fail(Step::Claim, error.into())),
    }
    inject(hooks, Step::Claim).map_err(|error| fail(Step::Claim, error))?;

    // An OR Notes process with the old database open could write to it
    // during the copy, or to the backup after the rename, and the write would
    // be lost: refuse while any holds SQLite's locks on it.
    let old_database = paths.old_database();
    ensure_not_in_use(&old_database)?;
    let journal = Journal {
        backup: backup_path(&paths.old),
        fingerprint: Fingerprint::of(&old_database)?,
        started_at: clock::now(),
    };
    write_json(&paths.journal, &journal).map_err(|error| fail(Step::Claim, error))?;
    stop(hooks, Stop::AfterJournal);

    copy_database(&old_database, paths, hooks)
        .and_then(|()| inject(hooks, Step::CopyDatabase))
        .map_err(|error| fail(Step::CopyDatabase, error))?;
    check_copy(&paths.copy)
        .and_then(|()| inject(hooks, Step::CheckCopy))
        .map_err(|error| fail(Step::CheckCopy, error))?;
    if hooks.change_at == Some(Change::AfterCopy) {
        append(&old_database)?;
    }
    if Fingerprint::of(&old_database)? != journal.fingerprint {
        return Err(changed_during_copy());
    }
    stop(hooks, Stop::BeforeCommit);

    inject(hooks, Step::Commit).map_err(|error| fail(Step::Commit, error))?;
    fs::rename(&paths.copy, &paths.database).map_err(|error| fail(Step::Commit, error.into()))?;
    sync_folder(&paths.new);
    stop(hooks, Stop::AfterCommit);
    Ok(journal)
}

/// Steps 7 to 11, from whichever state a run left: after the commit the new
/// database is the data, so this never deletes anything but its own
/// temporary names, and refuses with `DATA_FOLDERS_CONFLICT` when the old
/// folder has changed or holds a database again.
fn finish(paths: &Paths, journal: &Journal, old: Old, hooks: Hooks) -> Result<DataMoved> {
    let fail = |step: Step, error: Error| failed(step, paths, error);
    let backup = &journal.backup;
    let moved = DataMoved {
        from: paths.old.clone(),
        to: paths.new.clone(),
        backup: backup.clone(),
    };
    match old {
        Old::Database => {
            // The rename already happened, and an old binary made a new
            // folder; or an old process wrote after the copy.
            if backup.exists() || Fingerprint::of(&paths.old_database())? != journal.fingerprint {
                return Err(conflict(paths, Some(backup)));
            }
            copy_files(&paths.old, paths, hooks)
                .and_then(|()| inject(hooks, Step::CopyFiles))
                .map_err(|error| fail(Step::CopyFiles, error))?;
            stop(hooks, Stop::AfterFiles);
            write_record(paths, &moved)
                .and_then(|()| inject(hooks, Step::Record))
                .map_err(|error| fail(Step::Record, error))?;
            stop(hooks, Stop::AfterRecord);
            if hooks.change_at == Some(Change::AfterCommit) {
                append(&paths.old_database())?;
            }
            if Fingerprint::of(&paths.old_database())? != journal.fingerprint {
                return Err(conflict(paths, Some(backup)));
            }
            fs::rename(&paths.old, backup).map_err(|error| fail(Step::Backup, error.into()))?;
            if hooks.change_at == Some(Change::AfterBackup) {
                append(&backup.join(legacy::DATABASE_FILE))?;
            }
            if Fingerprint::of(&backup.join(legacy::DATABASE_FILE))? != journal.fingerprint {
                return Err(put_back(paths, backup, hooks));
            }
            inject(hooks, Step::Backup).map_err(|error| fail(Step::Backup, error))?;
            stop(hooks, Stop::AfterBackup);
            write_marker(&moved)
                .and_then(|()| inject(hooks, Step::Marker))
                .map_err(|error| fail(Step::Marker, error))?;
            stop(hooks, Stop::AfterMarker);
        }
        // Killed after the rename, or the old folder moved to the backup's
        // name by the conflict's advice to keep the new database, perhaps
        // before step 7 ran: copy the other files from the backup, which
        // keeps those already in place.
        Old::Missing => {
            if backup.is_dir() {
                copy_files(backup, paths, hooks).map_err(|error| fail(Step::CopyFiles, error))?;
            }
            write_record(paths, &moved).map_err(|error| fail(Step::Record, error))?;
            write_marker(&moved).map_err(|error| fail(Step::Marker, error))?;
        }
        // Killed after the marker: only the journal is left.
        Old::Marker => {
            write_record(paths, &moved).map_err(|error| fail(Step::Record, error))?;
        }
        Old::Other => return Err(something_at_old_path(paths)),
    }
    remove_if_there(&paths.journal).map_err(|error| fail(Step::Marker, error))?;
    Ok(moved)
}

/// The backup changed between the last check and the rename, so an old
/// process wrote to it: put it back at the old path, where the conflict's
/// advice finds it, or say exactly how to.
fn put_back(paths: &Paths, backup: &Path, hooks: Hooks) -> Error {
    if hooks.block_put_back {
        let _ = fs::create_dir_all(&paths.old);
        let _ = fs::write(paths.old.join("written-by-an-old-binary"), "");
    }
    match fs::rename(backup, &paths.old) {
        Ok(()) => conflict(paths, Some(backup)),
        Err(error) => put_back_failed(paths, backup, &error),
    }
}

/// Takes the move's lock, waiting up to `wait` for another process's move.
/// The OS releases it when the process ends, so a crash leaves no stale
/// lock.
fn lock(path: &Path, wait: Duration) -> Result<File> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    let started = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) if started.elapsed() < wait => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(Error::new(
                    ErrorCode::DataMoveFailed,
                    "another Orc Notes process held the move's lock for too long",
                ));
            }
            Err(fs::TryLockError::Error(error)) => return Err(error.into()),
        }
    }
}

/// Copies the database to [`COPY`] in WAL mode, fsynced, without opening the
/// old one: SQLite writes read marks into a WAL database's shared-memory
/// file even for a read-only reader, and the old folder must stay byte for
/// byte as it was. So the database and its WAL are copied as files into the
/// scratch folder, SQLite recovers the WAL there, and `VACUUM INTO` writes
/// the copy, which only the commit renames into place.
fn copy_database(source: &Path, paths: &Paths, hooks: Hooks) -> Result<()> {
    fs::create_dir(&paths.scratch)?;
    let scratch_database = paths.scratch.join("database.db");
    fs::copy(source, &scratch_database)?;
    let wal = PathBuf::from(format!("{}-wal", source.display()));
    if wal.is_file() {
        fs::copy(&wal, paths.scratch.join("database.db-wal"))?;
    }
    stop(hooks, Stop::DuringDatabaseCopy);
    let reader = Connection::open(&scratch_database)?;
    reader.execute(
        "VACUUM INTO ?1",
        [paths.copy.to_string_lossy().into_owned()],
    )?;
    drop(reader);
    let writer = Connection::open(&paths.copy)?;
    writer.pragma_update(None, "journal_mode", "WAL")?;
    drop(writer);
    File::open(&paths.copy)?.sync_all()?;
    fs::remove_dir_all(&paths.scratch)?;
    Ok(())
}

fn check_copy(copy: &Path) -> Result<()> {
    let conn = Connection::open(copy)?;
    let result: String = conn.pragma_query_value(None, "integrity_check", |row| row.get(0))?;
    if result == "ok" {
        Ok(())
    } else {
        Err(Error::new(
            ErrorCode::DataMoveFailed,
            format!("the copy failed SQLite's integrity check: {result}"),
        ))
    }
}

/// Copies every file in `from`, the old folder or its backup, except the
/// database and its journal files, into the new one.
fn copy_files(from: &Path, paths: &Paths, hooks: Hooks) -> Result<()> {
    let skip = [
        legacy::DATABASE_FILE.to_owned(),
        format!("{}-wal", legacy::DATABASE_FILE),
        format!("{}-shm", legacy::DATABASE_FILE),
        format!("{}-journal", legacy::DATABASE_FILE),
    ];
    let mut placed = 0;
    copy_tree(from, &paths.new, &skip, hooks, &mut placed)
}

/// Copies each file under a temporary name, fsyncs it, and renames it in, so
/// a file is either whole or absent at its own name, and recurses into
/// folders whether or not they exist yet, so a part-copied folder is filled.
/// A file already at its name, the new folder's own or one an earlier run
/// renamed in whole, is kept.
fn copy_tree(
    from: &Path,
    to: &Path,
    skip: &[String],
    hooks: Hooks,
    placed: &mut usize,
) -> Result<()> {
    for entry in fs::read_dir(from).map_err(|error| unreadable(from, error))? {
        let entry = entry.map_err(|error| unreadable(from, error))?;
        let name = entry.file_name();
        if skip.iter().any(|skipped| name == skipped.as_str()) {
            continue;
        }
        let target = to.join(&name);
        let kind = entry.file_type()?;
        if kind.is_dir() {
            match fs::create_dir(&target) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    if !target.is_dir() {
                        continue;
                    }
                }
                Err(error) => return Err(error.into()),
            }
            copy_tree(&entry.path(), &target, &[], hooks, placed)?;
        } else if kind.is_file() {
            if fs::symlink_metadata(&target).is_ok() {
                continue;
            }
            let mut temporary = OsString::from(".");
            temporary.push(&name);
            temporary.push(TEMPORARY);
            let temporary = to.join(temporary);
            // Reading the old file is checked on its own, so a failure there
            // names that file; the rest is the new folder's disk.
            File::open(entry.path()).map_err(|error| unreadable(&entry.path(), error))?;
            fs::copy(entry.path(), &temporary)?;
            File::open(&temporary)?.sync_all()?;
            if *placed == 0 {
                stop(hooks, Stop::BeforeFileRename);
            }
            fs::rename(&temporary, &target)?;
            *placed += 1;
            if *placed == 1 {
                stop(hooks, Stop::DuringFiles);
            }
        }
    }
    Ok(())
}

/// A file or folder in the old folder that couldn't be read, named, so the
/// refusal can say which and how to fix it.
fn unreadable(path: &Path, error: std::io::Error) -> Error {
    Error::new(
        ErrorCode::Io,
        format!("reading {} failed: {error}", path.display()),
    )
    .with_details(serde_json::json!({
        "path": path,
        "permission": error.kind() == std::io::ErrorKind::PermissionDenied,
    }))
}

/// Writes the record whole, unless an earlier run did.
fn write_record(paths: &Paths, moved: &DataMoved) -> Result<()> {
    if paths.record.exists() {
        return Ok(());
    }
    let record = serde_json::json!({
        "from": moved.from,
        "to": moved.to,
        "backup": moved.backup,
        "moved_at": clock::now(),
        "version": names::VERSION,
    });
    write_json(&paths.record, &record)
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let mut text = serde_json::to_string_pretty(value)?;
    text.push('\n');
    whole_file::replace(path, text.as_bytes())?;
    Ok(())
}

/// Leaves the plain file at the old path, whole.
fn write_marker(moved: &DataMoved) -> Result<()> {
    let text = format!(
        "{product} moved the data in this folder to\n  {to}\non {at}, and kept the folder, untouched, as\n  {backup}\n\nThis file stands where the folder was so that the `{old_cli}` CLI from before\nthe rename stops instead of starting a new, empty database here. Use the\n`{cli}` CLI and the {product} app.\n",
        product = names::PRODUCT,
        to = moved.to.display(),
        at = clock::now(),
        backup = moved.backup.display(),
        old_cli = legacy::CLI,
        cli = names::CLI,
    );
    whole_file::replace(&moved.from, text.as_bytes())?;
    Ok(())
}

/// `<old>.backup-<stamp>`, or with `-2`, `-3`, … when that name is taken.
fn backup_path(old: &Path) -> PathBuf {
    let stamp = stamp();
    let name = format!("{}.backup-{stamp}", legacy::IDENTIFIER);
    let parent = old.parent().unwrap_or(old);
    let mut candidate = parent.join(&name);
    let mut attempt = 2;
    while candidate.exists() {
        candidate = parent.join(format!("{name}-{attempt}"));
        attempt += 1;
    }
    candidate
}

fn stamp() -> String {
    clock::now().chars().filter(char::is_ascii_digit).collect()
}

/// Makes `dir` with mode `0700` in one call.
#[cfg(unix)]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(dir)
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    fs::DirBuilder::new().create(dir)
}

#[cfg(unix)]
fn make_private(dir: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

#[cfg(not(unix))]
fn make_private(_dir: &Path) -> Result<()> {
    Ok(())
}

/// Makes a rename in `dir` durable, where the OS allows syncing a folder.
fn sync_folder(dir: &Path) {
    if let Ok(folder) = File::open(dir) {
        let _ = folder.sync_all();
    }
}

/// The size and last change of a file, as the journal stores them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Facts {
    bytes: u64,
    seconds: u64,
    nanos: u32,
}

/// The size and last change of the old database and its WAL, to tell
/// whether anything wrote to them since the copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Fingerprint {
    database: Option<Facts>,
    wal: Option<Facts>,
}

impl Fingerprint {
    fn of(database: &Path) -> Result<Fingerprint> {
        Ok(Fingerprint {
            database: facts(database)?,
            wal: facts(&PathBuf::from(format!("{}-wal", database.display())))?,
        })
    }
}

fn facts(path: &Path) -> Result<Option<Facts>> {
    match fs::metadata(path) {
        Ok(meta) => {
            let since = meta
                .modified()?
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            Ok(Some(Facts {
                bytes: meta.len(),
                seconds: since.as_secs(),
                nanos: since.subsec_nanos(),
            }))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Writes one byte to the end of `database`, as a test's stand-in for an old
/// process's write.
fn append(database: &Path) -> Result<()> {
    let mut file = File::options().append(true).open(database)?;
    std::io::Write::write_all(&mut file, b"\0")?;
    Ok(())
}

fn changed_during_copy() -> Error {
    Error::new(
        ErrorCode::DataMoveFailed,
        format!(
            "something wrote to the database from before the rename while it was copied, so the copy would miss it; nothing was changed: quit any {} app and stop every `{}` command, then retry",
            legacy::PRODUCT,
            legacy::CLI
        ),
    )
    .with_details(serde_json::json!({ "step": "changed" }))
}

/// SQLite's lock bytes: in the database file, the pending, reserved, and
/// shared bytes a connection locks during a transaction; in a WAL database's
/// shared-memory file, the slots and the byte every open connection holds a
/// read lock on for as long as it is open.
const DATABASE_LOCKS: (i64, i64) = (0x4000_0000, 512);
const WAL_INDEX_LOCKS: (i64, i64) = (120, 9);

/// Refuses while another process holds SQLite's locks on the old database
/// or its WAL index, which `fcntl(F_GETLK)` reads without opening the
/// database or taking a lock.
fn ensure_not_in_use(database: &Path) -> Result<()> {
    let shm = PathBuf::from(format!("{}-shm", database.display()));
    for (path, (start, len)) in [
        (database.to_path_buf(), DATABASE_LOCKS),
        (shm, WAL_INDEX_LOCKS),
    ] {
        if let Some(pid) = lock_holder(&path, start, len)? {
            return Err(Error::new(
                ErrorCode::DataMoveFailed,
                format!(
                    "the database from before the rename, {}, is in use by process {pid}, so moving it now could lose that process's writes; nothing was changed: quit any {} app and stop every `{}` command, then retry",
                    database.display(),
                    legacy::PRODUCT,
                    legacy::CLI
                ),
            )
            .with_details(serde_json::json!({ "step": "in_use", "pid": pid })));
        }
    }
    Ok(())
}

/// The process holding a lock that conflicts with a write lock on `len`
/// bytes at `start` of `path`, if any.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn lock_holder(path: &Path, start: i64, len: i64) -> Result<Option<i32>> {
    use nix::fcntl::{FcntlArg, fcntl};
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let mut probe = libc::flock {
        l_start: start,
        l_len: len,
        l_pid: 0,
        l_type: libc::F_WRLCK as libc::c_short,
        l_whence: libc::SEEK_SET as libc::c_short,
    };
    fcntl(&file, FcntlArg::F_GETLK(&mut probe)).map_err(|error| {
        Error::new(
            ErrorCode::Io,
            format!("couldn't check {}'s locks: {error}", path.display()),
        )
    })?;
    Ok((probe.l_type != libc::F_UNLCK as libc::c_short).then_some(probe.l_pid))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn lock_holder(_path: &Path, _start: i64, _len: i64) -> Result<Option<i32>> {
    Ok(None)
}

/// The refusal for an old data folder that is a symbolic link. Moving it
/// through the link would leave the marker file inside the linked folder and
/// the link in place; so the link is replaced by the folder first, which
/// then moves like any other.
fn linked_old_folder(old: &Path) -> Error {
    let target = fs::canonicalize(old).unwrap_or_else(|_| old.to_path_buf());
    Error::new(
        ErrorCode::DataMoveFailed,
        format!(
            "the data folder from before the rename, {}, is a symbolic link to {}, and Orc Notes moves only a real folder, so the old CLI and Orc Notes never split your data between them; nothing was changed: put the folder in place of the link with `rm {}` (which removes the link, not the folder), then `mv {} {}`, then retry",
            old.display(),
            target.display(),
            shell_quote(old),
            shell_quote(&target),
            shell_quote(old)
        ),
    )
    .with_details(serde_json::json!({ "step": "symbolic_link", "from": old, "target": target }))
    .as_unchanged()
}

/// The backup changed after the copy and couldn't be put back, because
/// something now stands at the old path. Nothing was deleted; the advice
/// sets that aside, puts the backup back, and the next run then shows the
/// conflict for the person to settle.
fn put_back_failed(paths: &Paths, backup: &Path, cause: &std::io::Error) -> Error {
    let aside = set_aside(&paths.old);
    let clear = if paths.old.is_dir() {
        format!("`mv {} {}`", shell_quote(&paths.old), shell_quote(&aside))
    } else {
        format!("`rm -f {}`", shell_quote(&paths.old))
    };
    Error::new(
        ErrorCode::DataMoveFailed,
        format!(
            "an old {} process wrote to the database from before the rename after it was copied to {}, so the copy may miss that write; the folder holding that write is at {}, and putting it back at {} failed ({cause}); nothing was deleted: run {clear}, then `mv {} {}`, then retry, and choose which data to keep",
            legacy::PRODUCT,
            paths.new.display(),
            backup.display(),
            paths.old.display(),
            shell_quote(backup),
            shell_quote(&paths.old)
        ),
    )
    .with_details(serde_json::json!({
        "step": "put_back",
        "from": paths.old,
        "to": paths.new,
        "backup": backup,
    }))
}

/// A folder without a database, or something else, at the old path after
/// the commit: the marker can't go there until it's set aside.
fn something_at_old_path(paths: &Paths) -> Error {
    let aside = set_aside(&paths.old);
    Error::new(
        ErrorCode::DataMoveFailed,
        format!(
            "the data from before the rename is already copied to {}, but something without a database now stands at {}, where the move leaves its marker; nothing was deleted: set it aside with `mv {} {}`, then retry",
            paths.new.display(),
            paths.old.display(),
            shell_quote(&paths.old),
            shell_quote(&aside)
        ),
    )
    .with_details(serde_json::json!({ "step": "marker", "from": paths.old, "to": paths.new }))
}

fn set_aside(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.set-aside-{}", path.display(), stamp()))
}

fn inject(hooks: Hooks, step: Step) -> Result<()> {
    if hooks.fail_at == Some(step) {
        Err(Error::new(ErrorCode::Io, "injected failure"))
    } else {
        Ok(())
    }
}

/// Stops the move here as a kill would, unwinding without the panic hook so
/// no cleanup runs and the lock is released.
fn stop(hooks: Hooks, at: Stop) {
    if hooks.stop_at == Some(at) {
        std::panic::resume_unwind(Box::new(Stopped(at)));
    }
}

fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

fn failed(step: Step, paths: &Paths, cause: Error) -> Error {
    let disk = format!(
        "check that the disk holding {} has free space and that you can write to it",
        shell_quote(paths.new.parent().unwrap_or(&paths.new))
    );
    let message = if step.after_commit() {
        let unreadable = cause
            .details
            .as_ref()
            .and_then(|details| details["path"].as_str())
            .map(PathBuf::from);
        let advice = match (&unreadable, &cause.details) {
            (Some(path), Some(details)) if details["permission"] == true => {
                // The folder being copied from, the old folder or its
                // backup: one recursive `chmod` there makes every file
                // readable and every folder enterable, whatever the layout.
                // Moving anything out isn't offered: moving the old folder
                // itself would leave no backup.
                let base = paths.old.parent().unwrap_or(&paths.old);
                let source = path
                    .ancestors()
                    .find(|ancestor| ancestor.parent() == Some(base))
                    .unwrap_or(&paths.old);
                format!(
                    "make what it copies from readable with `chmod -R u+rX {}`",
                    shell_quote(source)
                )
            }
            _ => disk.clone(),
        };
        format!(
            "the data from before the rename is already copied to {}, and nothing was lost, but finishing the move from {} failed ({} failed: {}): {advice}, then run any `{}` command to finish it",
            paths.new.display(),
            paths.old.display(),
            step.as_str(),
            cause.message,
            names::CLI
        )
    } else {
        let advice = match step {
            // Waiting timed out; an I/O error opening the lock file is the
            // disk's, below.
            Step::Lock if cause.code == ErrorCode::DataMoveFailed => format!(
                "another Orc Notes process may be moving it: quit the Orc Notes app and any running `{}` command, then retry",
                names::CLI
            ),
            Step::CheckCopy => format!(
                "the original is untouched; check it with `sqlite3 {} 'PRAGMA integrity_check'`, then retry",
                shell_quote(&paths.old_database())
            ),
            _ => format!("{disk}, then retry"),
        };
        format!(
            "couldn't move the data folder from before the rename, {}, to {} ({} failed: {}); nothing was changed: {advice}",
            paths.old.display(),
            paths.new.display(),
            step.as_str(),
            cause.message,
        )
    };
    let path = cause
        .details
        .as_ref()
        .and_then(|details| details.get("path").cloned());
    let refusal = Error::new(ErrorCode::DataMoveFailed, message).with_details(serde_json::json!({
        "step": step.as_str(),
        "from": paths.old,
        "to": paths.new,
        "committed": step.after_commit(),
        "path": path,
    }));
    if step.after_commit() {
        refusal
    } else {
        refusal.as_unchanged()
    }
}

fn folder_facts(folder: &Path, database: &str) -> serde_json::Value {
    let meta = fs::metadata(folder.join(database)).ok();
    serde_json::json!({
        "path": folder,
        "database_bytes": meta.as_ref().map(fs::Metadata::len),
        "database_modified": meta
            .and_then(|meta| meta.modified().ok())
            .map(|time| time::OffsetDateTime::from(time).to_string()),
    })
}

/// Both folders hold a database. After a commit (`backup` given), keeping
/// the new one moves the old folder to the journal's backup name when that's
/// free, so the next run finishes the move there and leaves the marker.
/// Without a journal no run would, so keeping the new one also leaves a plain
/// file at the old path, and an old binary stops there instead of starting
/// an empty database.
fn conflict(paths: &Paths, backup: Option<&Path>) -> Error {
    let old_aside = match backup {
        Some(backup) if !backup.exists() => backup.to_path_buf(),
        _ => set_aside(&paths.old),
    };
    let mut keep_new = format!("mv {} {}", shell_quote(&paths.old), shell_quote(&old_aside));
    if backup.is_none() {
        let marker = format!(
            "{} keeps its data in {}; the folder from before the rename that was here is at {}.",
            names::PRODUCT,
            paths.new.display(),
            old_aside.display()
        );
        keep_new.push_str(&format!(
            " && printf '%s\\n' {} > {}",
            shell_quote(Path::new(&marker)),
            shell_quote(&paths.old)
        ));
    }
    let keep_old = format!(
        "mv {} {}",
        shell_quote(&paths.new),
        shell_quote(&set_aside(&paths.new))
    );
    // With a backup name a move has committed, maybe in this run.
    let unchanged = match backup {
        None => ", and nothing was changed",
        Some(_) => "",
    };
    let refusal = Error::new(
        ErrorCode::DataFoldersConflict,
        format!(
            "both the data folder from before the rename, {}, and the new one, {}, hold a database, so neither is moved or merged{unchanged}: ask the user which to keep, then keep the new one with `{keep_new}`, or move the old one in with `{keep_old}`, and retry",
            paths.old.display(),
            paths.new.display(),
        ),
    )
    .with_details(serde_json::json!({
        "old": folder_facts(&paths.old, legacy::DATABASE_FILE),
        "new": folder_facts(&paths.new, names::DATABASE_FILE),
        "keep_new": keep_new,
        "keep_old": keep_old,
    }));
    match backup {
        None => refusal.as_unchanged(),
        Some(_) => refusal,
    }
}
