//! Deleting the old backups Orc Notes made of a database (prune-old-work
//! FR-018): the files `<database>.backup-<label>-<time>` beside it, which a
//! migration and a connect to a sync service write ([`crate::store`]).
//!
//! These are a person's way back, so a file is deleted only when everything
//! about it says that it's one of ours, and only in a daily look, never in
//! the run that made another one of the database in the data folder.
//!
//! The data folder that the rename kept as a backup ([`crate::data_move`])
//! lies outside the data folder, and is never looked at.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::names::{DATABASE_FILE, legacy};
use crate::store::Store;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// How many days a backup is kept, even one of the two. Only the owner
/// changes it (docs/product-decisions.md, "Keep two local backups, none over
/// 30 days old").
const KEPT_DAYS: u64 = 30;

/// The `sync_state` key that holds when a look last began.
const LOOKED_AT: &str = "backups_looked_at";

/// The `sync_state` key that holds when this database was made. One an older
/// release made has none ([`database_made_at`]). It's about this file alone: nothing sends it, and
/// a backup put back brings its own, or none.
const MADE_AT: &str = "database_made_at";

/// How often to look, in seconds.
const LOOKS_EVERY: i64 = 86_400;

/// The labels of backups made for something other than a migration. No
/// release made `replace` or `abandon` ones; a build with sharing switched
/// on could.
const LABELS: &[&str] = &["renumber", "slot-numbers", "replace", "abandon"];

/// Begins the day's look, and returns whether to go on with [`prune`]. A
/// machine's first look only marks the day, and nothing begins while the
/// data folder is being moved, or while another process holds the database,
/// as a migration does: a later write or sync tries again.
pub fn begin_look(store: &mut Store) -> Result<bool> {
    if store.data_dir().join(crate::data_move::JOURNAL).exists() {
        return Ok(false);
    }
    let looked = |at: &Option<String>| clock::within(at.as_deref(), LOOKS_EVERY);
    if looked(&store.read(looked_at)?) {
        return Ok(false);
    }
    let began = store.write_within(Duration::ZERO, |tx| {
        // A newer build migrated the database since this one opened it.
        let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        let at = looked_at(tx)?;
        if version != crate::schema::SCHEMA_VERSION || looked(&at) {
            return Ok(false);
        }
        record(tx, LOOKED_AT, &clock::now())?;
        Ok(at.is_some())
    });
    match began {
        Err(error) if error.code == ErrorCode::DatabaseBusy => Ok(false),
        began => began,
    }
}

fn read(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()?)
}

fn record(tx: &Connection, key: &str, value: &str) -> Result<()> {
    tx.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

/// Records when a new database was made, in the transaction that makes it.
pub(crate) fn database_made(tx: &Connection) -> Result<()> {
    record(tx, MADE_AT, &clock::system_now())
}

/// The earliest time a row of the database itself shows. No row of these
/// tables is given a time from before its write, and nothing deletes an
/// acknowledged skill, which every write needs. A workspace received from
/// another machine, which only an unreleased build kept here, has that
/// machine's times.
const FIRST_ROW: &str = "SELECT MIN(at) FROM (
    SELECT acked_at AS at FROM skill_acks
    UNION ALL
    SELECT created_at FROM workspaces WHERE received_at IS NULL
    UNION ALL
    SELECT s.created_at FROM sessions s JOIN workspaces w ON w.id = s.workspace_id
     WHERE w.received_at IS NULL)";

/// When the database of `store` was made. One an older release made holds no
/// such time, and counts as made at its first row: no backup from before that
/// can hold work of this database. With no row it counts as made now, so every
/// backup is of an earlier one. A first row that was deleted only makes the
/// time later, which keeps more.
pub fn database_made_at(store: &mut Store) -> Result<OffsetDateTime> {
    let made = store.read(|conn| match read(conn, MADE_AT)? {
        Some(at) => Ok(Some(at)),
        None => Ok(conn.query_row(FIRST_ROW, [], |row| row.get(0))?),
    })?;
    let Some(at) = made else {
        return Ok(OffsetDateTime::now_utc());
    };
    OffsetDateTime::parse(&at, &Rfc3339).map_err(|_| {
        Error::new(
            ErrorCode::Storage,
            format!("can't read when the database was made: {at}"),
        )
    })
}

/// When the last look began. A machine that never looked has none.
pub(crate) fn looked_at(conn: &Connection) -> Result<Option<String>> {
    read(conn, LOOKED_AT)
}

/// Counts making a backup of the database in the data folder as the day's
/// look, so nothing goes in the run that made another one of it: a migration
/// calls it in its transaction, and [`Store::back_up`] for every other backup.
/// A machine that never looked still has its first look to come, which deletes
/// nothing. Returns the time it marked.
pub(crate) fn count_as_look(conn: &Connection) -> Result<String> {
    let now = clock::now();
    conn.execute(
        "UPDATE sync_state SET value = ?2 WHERE key = ?1",
        params![LOOKED_AT, now],
    )?;
    Ok(now)
}

/// Puts the look `before` back in place of the one `marked` for a backup that
/// then wasn't made, unless another process has marked one since.
pub(crate) fn put_look_back(conn: &Connection, marked: &str, before: &str) -> Result<()> {
    conn.execute(
        "UPDATE sync_state SET value = ?3 WHERE key = ?1 AND value = ?2",
        params![LOOKED_AT, marked, before],
    )?;
    Ok(())
}

/// Deletes the old backups of the database in `dir`, which is the data folder
/// or a copy's folder, and keeps at most two: the newest made before a
/// migration, which lets an older release open the data again, and the newest
/// of another kind, or else the next newest. Neither stays past
/// [`KEPT_DAYS`], unless both would go while the database itself is damaged.
///
/// `since` is when the database there was made ([`database_made_at`]). A
/// whole backup from before that is of another database, which was deleted or
/// moved aside, and may be all that's left of it: it stays, and isn't one of
/// the two. A copy's folder has no such rule, since a copy is made again from
/// the service.
///
/// Returns why it left what it left, which the next look tries again.
pub fn prune(dir: &Path, since: Option<OffsetDateTime>) -> Vec<String> {
    let now = OffsetDateTime::now_utc();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => return vec![format!("couldn't list {}: {error}", dir.display())],
    };
    let mut whole = Vec::new();
    let mut going = Vec::new();
    for backup in entries
        .flatten()
        .filter_map(|entry| Backup::read(&entry.path()))
        // One named ahead of the clock says nothing about its age.
        .filter(|backup| backup.made <= now)
    {
        if backup.finished {
            whole.push(backup);
        } else if is_too_old(&backup, now) {
            going.push(backup);
        }
    }
    let mut left = Vec::new();
    let found = whole.len();
    whole.retain(|backup| since.is_none_or(|since| backup.made >= since));
    if whole.len() < found {
        left.push(format!(
            "kept the backups in {} made before the database there, since they're of an earlier one; delete them yourself once you don't need them",
            dir.display()
        ));
    }
    whole.sort_by_key(|backup| std::cmp::Reverse((backup.made, backup.counter)));

    let mut kept = Vec::new();
    if !whole.is_empty() {
        let first = whole.iter().position(Backup::is_of_migration).unwrap_or(0);
        kept.push(whole.remove(first));
        if !whole.is_empty() {
            let second = whole
                .iter()
                .position(|backup| backup.label != kept[0].label);
            kept.push(whole.remove(second.unwrap_or(0)));
        }
    }
    going.append(&mut whole);

    let all_too_old = !kept.is_empty() && kept.iter().all(|backup| is_too_old(backup, now));
    if !all_too_old || is_sound(dir) {
        going.extend(kept.into_iter().filter(|backup| is_too_old(backup, now)));
    } else {
        left.push(format!(
            "kept the last backups in {}, since the database there can't be opened or is damaged",
            dir.display()
        ));
    }
    left.extend(going.iter().filter_map(|backup| backup.delete().err()));
    left
}

/// Whether `backup` is past [`KEPT_DAYS`] by both its name and its file's own
/// time, so a file that was copied or renamed isn't taken for an old one. A
/// clock that was wrong when the backup was made gave both the same wrong
/// time, which this can't tell.
fn is_too_old(backup: &Backup, now: OffsetDateTime) -> bool {
    let limit = Duration::from_secs(KEPT_DAYS * 86_400);
    now - backup.made > limit && now - backup.modified > limit
}

/// Whether the database in `dir` opens and passes SQLite's own check.
fn is_sound(dir: &Path) -> bool {
    let check = || -> Result<bool> {
        let conn = Connection::open_with_flags(
            dir.join(DATABASE_FILE),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        crate::sync::scope::register(&conn)?;
        // An empty file passes the check, and holds nothing.
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        let found: String = conn.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
        Ok(version > 0 && found == "ok")
    };
    check().unwrap_or(false)
}

/// A backup Orc Notes made.
struct Backup {
    path: PathBuf,
    /// What it was made for: `v<N>`, before a migration of schema N, or one
    /// of [`LABELS`].
    label: String,
    /// The time in its name.
    made: OffsetDateTime,
    /// The number after the time, when that name was taken, or 1.
    counter: u32,
    /// The file's own time.
    modified: OffsetDateTime,
    /// Whether it holds the whole database: the process that made one that
    /// doesn't ended partway.
    finished: bool,
}

impl Backup {
    /// Reads `path` as a backup of ours, or `None` when anything about it
    /// says that it isn't one, or can't be read.
    fn read(path: &Path) -> Option<Backup> {
        let (label, made, counter) = parse_name(path.file_name()?.to_str()?)?;
        // A link names a file someone put there.
        let meta = fs::symlink_metadata(path).ok()?;
        if !meta.is_file() {
            return None;
        }
        let finished = match read_content(path, meta.len())? {
            Content::Unfinished => false,
            Content::Whole { version } => {
                if label
                    .strip_prefix('v')
                    .is_some_and(|n| n != version.to_string())
                {
                    return None;
                }
                !journal_of(path).exists()
            }
        };
        Some(Backup {
            path: path.to_path_buf(),
            label,
            made,
            counter,
            modified: meta.modified().ok()?.into(),
            finished,
        })
    }

    fn is_of_migration(&self) -> bool {
        !LABELS.contains(&self.label.as_str())
    }

    /// Deletes the file, and the journal SQLite left beside an unfinished
    /// one, or says why it couldn't.
    fn delete(&self) -> std::result::Result<(), String> {
        let remove = |path: &Path| {
            ensure_deletable(path)
                .and_then(|()| fs::remove_file(path))
                .map_err(|error| format!("couldn't delete the backup {}: {error}", path.display()))
        };
        remove(&self.path)?;
        let journal = journal_of(&self.path);
        if !self.finished && fs::symlink_metadata(&journal).is_ok_and(|meta| meta.is_file()) {
            remove(&journal)?;
        }
        Ok(())
    }
}

/// Refuses in a build made for tests or development when `path` isn't in a
/// temporary folder, so no such run can delete a person's backup.
fn ensure_deletable(path: &Path) -> std::io::Result<()> {
    if cfg!(debug_assertions)
        && !fs::canonicalize(path)?.starts_with(fs::canonicalize(std::env::temp_dir())?)
    {
        return Err(std::io::Error::other(
            "a debug build deletes backups only in a temporary folder",
        ));
    }
    Ok(())
}

/// The journal SQLite writes beside the file at `path`, and leaves there when
/// its process ends partway.
fn journal_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push("-journal");
    PathBuf::from(name)
}

/// The label, the time, and the counter in `name`, when the whole of it is a
/// name Orc Notes gives a backup.
fn parse_name(name: &str) -> Option<(String, OffsetDateTime, u32)> {
    let (rest, old) = match name.strip_prefix(DATABASE_FILE) {
        Some(rest) => (rest, false),
        None => (name.strip_prefix(legacy::DATABASE_FILE)?, true),
    };
    let rest = rest.strip_prefix(".backup-")?;
    let (label, rest) = match LABELS.iter().find(|label| {
        rest.strip_prefix(*label)
            .is_some_and(|rest| rest.starts_with('-'))
    }) {
        // Before the rename only a migration made one.
        Some(_) if old => return None,
        Some(label) => (*label, &rest[label.len() + 1..]),
        None => {
            let (label, rest) = rest.split_once('-')?;
            number(label.strip_prefix('v')?)?;
            (label, rest)
        }
    };
    let (time, counter) = match rest.split_once('-') {
        Some((time, counter)) => (time, number(counter).filter(|counter| *counter > 1)?),
        None => (rest, 1),
    };
    if time.len() != 17 || !time.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let made = format!(
        "{}-{}-{}T{}:{}:{}.{}Z",
        &time[..4],
        &time[4..6],
        &time[6..8],
        &time[8..10],
        &time[10..12],
        &time[12..14],
        &time[14..]
    );
    let made = OffsetDateTime::parse(&made, &Rfc3339).ok()?;
    Some((label.to_owned(), made, counter))
}

/// `text` as a number written the one way Orc Notes writes it.
fn number(text: &str) -> Option<u32> {
    text.parse()
        .ok()
        .filter(|number: &u32| number.to_string() == text)
}

/// What a backup's file holds.
enum Content {
    /// The whole of a database at schema `version`.
    Whole { version: u32 },
    /// Nothing, or a part of one.
    Unfinished,
}

/// Reads what the file at `path`, of `length` bytes, holds from SQLite's
/// header, without opening it as a database, which could change it. `None`
/// when it's neither a database nor the start of one.
fn read_content(path: &Path, length: u64) -> Option<Content> {
    use std::io::Read;
    if length == 0 {
        return Some(Content::Unfinished);
    }
    let mut header = [0u8; 100];
    fs::File::open(path).ok()?.read_exact(&mut header).ok()?;
    // SQLite writes the first page last.
    if header.iter().all(|byte| *byte == 0) {
        return Some(Content::Unfinished);
    }
    if !header.starts_with(b"SQLite format 3\0") {
        return None;
    }
    let field = |at: usize| u32::from_be_bytes([0, 1, 2, 3].map(|byte| header[at + byte]));
    let page_size = match u16::from_be_bytes([header[16], header[17]]) {
        1 => 65_536,
        size => u64::from(size),
    };
    let pages = u64::from(field(28));
    if page_size == 0 || pages == 0 {
        return None;
    }
    if length < page_size * pages {
        return Some(Content::Unfinished);
    }
    Some(Content::Whole { version: field(60) })
}
