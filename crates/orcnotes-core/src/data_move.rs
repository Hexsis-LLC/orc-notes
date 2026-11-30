//! The one-time move of the data folder from before the rename to Orc Notes
//! (rename track FR-004, FR-005, ADR 0012).
//!
//! OR Notes kept its data in `<app-data>/com.exaby73.ornotes/ornotes.db`;
//! Orc Notes keeps it in `<app-data>/com.hexsis.orcnotes/orcnotes.db`. The
//! first CLI command or app start that finds the old folder holding a
//! database, and the new one holding none, moves it:
//!
//! 1. locks [`LOCK_FILE`] in the parent folder, so one move runs at a time;
//! 2. claims the new folder with `create_dir`, so it removes only a folder
//!    it made, and clears what an interrupted move left there;
//! 3. refuses while any process holds SQLite's locks on the old database,
//!    and notes its size and modification time, and its WAL's;
//! 4. copies the database with `VACUUM INTO`, which reads the WAL too, to a
//!    temporary name, checks the copy with `PRAGMA integrity_check`, and
//!    only then renames it into place;
//! 5. copies every other file, keeping any the new folder already holds;
//! 6. writes [`MOVED_RECORD`] in the new folder;
//! 7. renames the old folder to `<old>.backup-<stamp>`, untouched, as the
//!    backup;
//! 8. leaves a plain file at the old path saying where the data went, so an
//!    old `ornotes` binary stops instead of starting a second, empty
//!    database there.
//!
//! The old database must be unchanged after the copy and after the rename.
//! A failure at any step undoes what the move did and leaves the old folder
//! exactly as it was, or, if putting it back fails, says where everything
//! is. A run killed partway leaves an in-progress file, so the next run
//! clears its leftovers, or finishes it once the backup exists. An old
//! folder that is a symbolic link is refused, not skipped. Once the old
//! path is a plain file, resolving costs one `stat`.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::names::{self, legacy};
use rusqlite::Connection;
use serde::Serialize;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The file in the new data folder that records the move.
pub const MOVED_RECORD: &str = "moved-from-ornotes.json";

/// The lock file, in the parent folder beside both data folders, that one
/// move holds at a time. It is never deleted, so every run locks the same
/// file, and it isn't inside a folder a failed run could remove.
pub const LOCK_FILE: &str = ".com.hexsis.orcnotes.move.lock";

/// The scratch folder, inside the new folder, the database is copied through.
const SCRATCH_DIR: &str = ".move-from-ornotes.scratch";

/// The file, in the new folder, that says a move has started and not
/// finished: written first and removed last, so a run killed partway leaves
/// it, and the next run knows what it finds is that run's leftovers.
const IN_PROGRESS: &str = ".move-from-ornotes.in-progress";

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
    CopyDatabase,
    CheckCopy,
    CopyFiles,
    Record,
    Backup,
    Marker,
}

impl Step {
    pub fn as_str(self) -> &'static str {
        match self {
            Step::Lock => "lock",
            Step::CopyDatabase => "copy_database",
            Step::CheckCopy => "check_copy",
            Step::CopyFiles => "copy_files",
            Step::Record => "record",
            Step::Backup => "backup",
            Step::Marker => "marker",
        }
    }
}

/// Moves the old data folder under `base`, the OS app-data folder, when it
/// holds a database and the new one doesn't, and says what moved.
pub fn resolve(base: &Path) -> Result<Option<DataMoved>> {
    resolve_with(base, Hooks::default(), LOCK_WAIT)
}

/// Test hooks that make a move fail or see its database change.
#[derive(Debug, Clone, Copy, Default)]
struct Hooks {
    fail_at: Option<Step>,
    change_after_copy: bool,
}

/// [`resolve`], with the old database written to right after it was copied,
/// as an old CLI still running would, for the tests of that refusal.
#[doc(hidden)]
pub fn resolve_changing_during_copy(base: &Path) -> Result<Option<DataMoved>> {
    let hooks = Hooks {
        change_after_copy: true,
        ..Hooks::default()
    };
    resolve_with(base, hooks, LOCK_WAIT)
}

/// [`resolve`], waiting at most `wait` for another run's lock, for the tests
/// of a run that gives up waiting.
#[doc(hidden)]
pub fn resolve_waiting_at_most(base: &Path, wait: Duration) -> Result<Option<DataMoved>> {
    resolve_with(base, Hooks::default(), wait)
}

/// [`resolve`], failing after `step` as if it had failed there, for the tests
/// that check a failed move leaves everything as it was.
#[doc(hidden)]
pub fn resolve_failing_at(base: &Path, step: Step) -> Result<Option<DataMoved>> {
    let hooks = Hooks {
        fail_at: Some(step),
        ..Hooks::default()
    };
    resolve_with(base, hooks, LOCK_WAIT)
}

fn resolve_with(base: &Path, hooks: Hooks, wait: Duration) -> Result<Option<DataMoved>> {
    let old = base.join(legacy::IDENTIFIER);
    let new = base.join(names::IDENTIFIER);
    if !holds_old_database(&old)? {
        // A run killed after renaming the old folder, before leaving the
        // marker file, left its in-progress file: finish it. This costs a
        // second `stat` only while no old folder or marker exists.
        if !old.exists() && new.join(IN_PROGRESS).exists() {
            let _lock = lock(&base.join(LOCK_FILE), wait)
                .map_err(|error| failed(Step::Lock, &old, &new, error))?;
            finish_after_backup(&old, &new)
                .map_err(|error| failed(Step::Marker, &old, &new, error))?;
        }
        return Ok(None);
    }
    // The lock comes first: a run that gives up waiting has made nothing, so
    // it has nothing to undo.
    let lock =
        lock(&base.join(LOCK_FILE), wait).map_err(|error| failed(Step::Lock, &old, &new, error))?;
    let mut undo = Undo::default();
    let result = locked_move(&old, &new, &mut undo, hooks);
    // Undo under the lock, and say so when putting things back failed: the
    // refusal must never claim nothing changed when something did.
    let result = match result {
        Err(error) => {
            let backup = undo.renamed.as_ref().map(|(backup, _)| backup.clone());
            match undo.run() {
                Ok(()) => Err(error),
                Err(problem) => Err(undo_failed(&old, &new, backup.as_deref(), &error, &problem)),
            }
        }
        moved => moved,
    };
    drop(lock);
    result
}

/// Whether data from before the rename is waiting to move under `base`: the
/// old folder holds a database and the new one doesn't. It moves nothing,
/// for a build that may not move it (rename track, review round 1).
pub fn waiting(base: &Path) -> Result<bool> {
    let old = base.join(legacy::IDENTIFIER);
    let new = base.join(names::IDENTIFIER);
    Ok(holds_old_database(&old)? && !new.join(names::DATABASE_FILE).exists())
}

/// Whether `old` is a folder holding the old database: one `stat` when it
/// isn't a folder.
fn holds_old_database(old: &Path) -> Result<bool> {
    match fs::symlink_metadata(old) {
        Ok(meta) if meta.is_dir() => Ok(old.join(legacy::DATABASE_FILE).is_file()),
        // A link to the real folder: refuse rather than skip, or the old CLI
        // keeps using the data through the link while Orc Notes starts empty.
        Ok(meta) if meta.file_type().is_symlink() => {
            if old.join(legacy::DATABASE_FILE).is_file() {
                Err(linked_old_folder(old))
            } else {
                Ok(false)
            }
        }
        Ok(_) => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn locked_move(old: &Path, new: &Path, undo: &mut Undo, hooks: Hooks) -> Result<Option<DataMoved>> {
    let fail_at = hooks.fail_at;
    let fail = |step: Step, error: Error| failed(step, old, new, error);
    inject(fail_at, Step::Lock).map_err(|error| fail(Step::Lock, error))?;
    // Another process may have moved it while this one waited.
    if !holds_old_database(old)? {
        return Ok(None);
    }
    // Claim the new folder: only a run that creates it may remove it again.
    match fs::create_dir(new) {
        Ok(()) => {
            undo.created_dir = Some(new.to_path_buf());
            make_private(new).map_err(|error| fail(Step::Lock, error))?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(fail(Step::Lock, error.into())),
    }
    // What an interrupted run left is its own, never data to keep.
    clear_interrupted(new).map_err(|error| fail(Step::Lock, error))?;
    let new_database = new.join(names::DATABASE_FILE);
    if new_database.exists() {
        return Err(conflict(old, new));
    }
    // An OR Notes process with the old database open could write to it
    // during the copy, or to the backup after the rename, and the write would
    // be lost: refuse while any holds SQLite's locks on it.
    let old_database = old.join(legacy::DATABASE_FILE);
    ensure_not_in_use(&old_database)?;
    let before = Fingerprint::of(&old_database)?;
    let in_progress = new.join(IN_PROGRESS);
    fs::write(&in_progress, format!("{}\n", clock::now()))
        .map_err(|error| fail(Step::Lock, error.into()))?;
    undo.created_files.push(in_progress.clone());

    let copy = copy_database(&old.join(legacy::DATABASE_FILE), new, undo)
        .and_then(|copy| inject(fail_at, Step::CopyDatabase).map(|()| copy))
        .map_err(|error| fail(Step::CopyDatabase, error))?;
    check_copy(&copy)
        .and_then(|()| place_copy(&copy, &new_database, undo))
        .and_then(|()| inject(fail_at, Step::CheckCopy))
        .map_err(|error| fail(Step::CheckCopy, error))?;
    copy_files(old, new, undo)
        .and_then(|()| inject(fail_at, Step::CopyFiles))
        .map_err(|error| fail(Step::CopyFiles, error))?;
    if hooks.change_after_copy {
        let mut file = File::options().append(true).open(&old_database)?;
        std::io::Write::write_all(&mut file, b"\0")?;
    }
    ensure_unchanged(&old_database, &before).map_err(|error| fail(Step::CopyFiles, error))?;

    let backup = backup_path(old);
    let moved = DataMoved {
        from: old.to_path_buf(),
        to: new.to_path_buf(),
        backup: backup.clone(),
    };
    write_record(new, &moved, undo)
        .and_then(|()| inject(fail_at, Step::Record))
        .map_err(|error| fail(Step::Record, error))?;
    fs::rename(old, &backup)
        .map_err(Error::from)
        .map_err(|error| fail(Step::Backup, error))?;
    undo.renamed = Some((backup.clone(), old.to_path_buf()));
    inject(fail_at, Step::Backup).map_err(|error| fail(Step::Backup, error))?;
    ensure_unchanged(&backup.join(legacy::DATABASE_FILE), &before)
        .map_err(|error| fail(Step::Backup, error))?;
    write_marker(&moved)
        .and_then(|()| inject(fail_at, Step::Marker))
        .map_err(|error| fail(Step::Marker, error))?;
    let _ = fs::remove_file(&in_progress);

    Ok(Some(moved))
}

/// Takes the move's lock, waiting up to [`LOCK_WAIT`] for another process's
/// move. The OS releases it when the process ends, so a crash leaves no
/// stale lock.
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

/// Copies the database into the scratch folder in WAL mode, without opening
/// the old one, and returns the copy's path: SQLite writes read marks into a
/// WAL database's shared-memory file even for a read-only reader, and the old
/// folder must stay byte for byte as it was. So the database and its WAL are
/// copied as files, SQLite recovers the WAL there, and `VACUUM INTO` writes
/// the copy under a temporary name, which only [`place_copy`] renames into
/// place, so a killed run never leaves a half-written `orcnotes.db`.
fn copy_database(source: &Path, new: &Path, undo: &mut Undo) -> Result<PathBuf> {
    let scratch = new.join(SCRATCH_DIR);
    fs::create_dir(&scratch)?;
    undo.created_files.push(scratch.clone());
    let scratch_database = scratch.join("database.db");
    fs::copy(source, &scratch_database)?;
    let wal = PathBuf::from(format!("{}-wal", source.display()));
    if wal.is_file() {
        fs::copy(&wal, scratch.join("database.db-wal"))?;
    }
    let copy = scratch.join("copy.db");
    let reader = Connection::open(&scratch_database)?;
    reader.execute("VACUUM INTO ?1", [copy.to_string_lossy().into_owned()])?;
    drop(reader);
    let writer = Connection::open(&copy)?;
    writer.pragma_update(None, "journal_mode", "WAL")?;
    drop(writer);
    Ok(copy)
}

/// Renames the checked copy to its final name and removes the scratch folder.
fn place_copy(copy: &Path, target: &Path, undo: &mut Undo) -> Result<()> {
    undo.created_files.push(target.to_path_buf());
    for suffix in ["-wal", "-shm"] {
        undo.created_files
            .push(PathBuf::from(format!("{}{suffix}", target.display())));
    }
    fs::rename(copy, target)?;
    if let Some(scratch) = copy.parent() {
        fs::remove_dir_all(scratch)?;
    }
    Ok(())
}

/// Removes what a run killed partway left in the new folder: its scratch
/// folder always, and, while its in-progress file is there, the database,
/// journal, and record it wrote, so this run starts over from the old
/// folder, which that run never changed.
fn clear_interrupted(new: &Path) -> Result<()> {
    let scratch = new.join(SCRATCH_DIR);
    if scratch.exists() {
        fs::remove_dir_all(&scratch)?;
    }
    let in_progress = new.join(IN_PROGRESS);
    if in_progress.exists() {
        for name in [
            names::DATABASE_FILE.to_owned(),
            format!("{}-wal", names::DATABASE_FILE),
            format!("{}-shm", names::DATABASE_FILE),
            MOVED_RECORD.to_owned(),
        ] {
            let path = new.join(name);
            if path.exists() {
                fs::remove_file(path)?;
            }
        }
        fs::remove_file(in_progress)?;
    }
    Ok(())
}

/// Finishes a move killed after it renamed the old folder: writes the marker
/// file the record describes and removes the in-progress file.
fn finish_after_backup(old: &Path, new: &Path) -> Result<()> {
    let record: serde_json::Value = serde_json::from_slice(&fs::read(new.join(MOVED_RECORD))?)?;
    let backup = record["backup"]
        .as_str()
        .map(PathBuf::from)
        .ok_or_else(|| {
            Error::new(
                ErrorCode::DataMoveFailed,
                "the move's record names no backup",
            )
        })?;
    write_marker(&DataMoved {
        from: old.to_path_buf(),
        to: new.to_path_buf(),
        backup,
    })?;
    fs::remove_file(new.join(IN_PROGRESS))?;
    Ok(())
}

fn check_copy(target: &Path) -> Result<()> {
    let copy = Connection::open(target)?;
    let result: String = copy.pragma_query_value(None, "integrity_check", |row| row.get(0))?;
    if result == "ok" {
        Ok(())
    } else {
        Err(Error::new(
            ErrorCode::DataMoveFailed,
            format!("the copy failed SQLite's integrity check: {result}"),
        ))
    }
}

/// Copies every file in `old` except the database and its journal files
/// into `new`, keeping any file `new` already holds.
fn copy_files(old: &Path, new: &Path, undo: &mut Undo) -> Result<()> {
    let skip = [
        legacy::DATABASE_FILE.to_owned(),
        format!("{}-wal", legacy::DATABASE_FILE),
        format!("{}-shm", legacy::DATABASE_FILE),
        format!("{}-journal", legacy::DATABASE_FILE),
    ];
    copy_tree(old, new, &skip, undo)
}

fn copy_tree(from: &Path, to: &Path, skip: &[String], undo: &mut Undo) -> Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if skip.iter().any(|skipped| name == skipped.as_str()) {
            continue;
        }
        let target = to.join(&name);
        if target.exists() {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            fs::create_dir(&target)?;
            undo.created_files.push(target.clone());
            copy_tree(&entry.path(), &target, &[], undo)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &target)?;
            undo.created_files.push(target);
        }
    }
    Ok(())
}

fn write_record(new: &Path, moved: &DataMoved, undo: &mut Undo) -> Result<()> {
    let record = serde_json::json!({
        "from": moved.from,
        "to": moved.to,
        "backup": moved.backup,
        "moved_at": clock::now(),
        "version": names::VERSION,
    });
    let path = new.join(MOVED_RECORD);
    undo.created_files.push(path.clone());
    let mut text = serde_json::to_string_pretty(&record)?;
    text.push('\n');
    fs::write(path, text)?;
    Ok(())
}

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
    fs::write(&moved.from, text)?;
    Ok(())
}

/// `<old>.backup-<stamp>`, or with `-2`, `-3`, … when that name is taken.
fn backup_path(old: &Path) -> PathBuf {
    let stamp: String = clock::now().chars().filter(char::is_ascii_digit).collect();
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

fn make_private(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// The size and last change of the old database and its WAL, to tell
/// whether anything wrote to them while they were copied.
#[derive(Debug, PartialEq, Eq)]
struct Fingerprint(Vec<Option<(u64, std::time::SystemTime)>>);

impl Fingerprint {
    fn of(database: &Path) -> Result<Fingerprint> {
        let mut facts = Vec::new();
        for path in [
            database.to_path_buf(),
            PathBuf::from(format!("{}-wal", database.display())),
        ] {
            facts.push(match fs::metadata(&path) {
                Ok(meta) => Some((meta.len(), meta.modified()?)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => return Err(error.into()),
            });
        }
        Ok(Fingerprint(facts))
    }
}

fn ensure_unchanged(database: &Path, before: &Fingerprint) -> Result<()> {
    if Fingerprint::of(database)? == *before {
        Ok(())
    } else {
        Err(Error::new(
            ErrorCode::DataMoveFailed,
            format!(
                "something wrote to the database from before the rename while it was copied, so the copy would miss it; quit any {} app and stop every `{}` command, then retry",
                legacy::PRODUCT,
                legacy::CLI
            ),
        ))
    }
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
                    "the database from before the rename, {}, is in use by process {pid}, so moving it now could lose that process's writes; quit any {} app and stop every `{}` command, then retry",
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
            "the data folder from before the rename, {}, is a symbolic link to {}, and Orc Notes moves only a real folder, so the old CLI and Orc Notes never split your data between them; put the folder in place of the link with `rm {}` (which removes the link, not the folder), then `mv {} {}`, then retry",
            old.display(),
            target.display(),
            shell_quote(old),
            shell_quote(&target),
            shell_quote(old)
        ),
    )
    .with_details(serde_json::json!({ "step": "symbolic_link", "from": old, "target": target }))
}

/// A failed move whose undo couldn't put everything back, with the exact
/// way to restore the untouched backup.
fn undo_failed(
    old: &Path,
    new: &Path,
    backup: Option<&Path>,
    error: &Error,
    problem: &str,
) -> Error {
    let restore = match backup {
        Some(backup) => format!(
            "your data is untouched in {}; restore it with `rm -f {}`, then `mv {} {}`, then retry",
            backup.display(),
            shell_quote(old),
            shell_quote(backup),
            shell_quote(old)
        ),
        None => format!(
            "check {} and {} before retrying",
            old.display(),
            new.display()
        ),
    };
    Error::new(
        ErrorCode::DataMoveFailed,
        format!(
            "the move from before the rename failed ({}) and then {problem}, so things are not as they were: {restore}",
            error.message
        ),
    )
    .with_details(serde_json::json!({ "step": "undo", "from": old, "to": new, "backup": backup }))
}

fn inject(fail_at: Option<Step>, step: Step) -> Result<()> {
    if fail_at == Some(step) {
        Err(Error::new(ErrorCode::Io, "injected failure"))
    } else {
        Ok(())
    }
}

fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

fn failed(step: Step, old: &Path, new: &Path, cause: Error) -> Error {
    let advice = match step {
        Step::Lock => format!(
            "another Orc Notes process may be moving it: quit the Orc Notes app and any running `{}` command, then retry",
            names::CLI
        ),
        Step::CheckCopy => format!(
            "the original is untouched; check it with `sqlite3 {} 'PRAGMA integrity_check'`, then retry",
            shell_quote(&old.join(legacy::DATABASE_FILE))
        ),
        _ => format!(
            "check that the disk holding {} has free space and that you can write to it, then retry",
            shell_quote(new.parent().unwrap_or(new))
        ),
    };
    Error::new(
        ErrorCode::DataMoveFailed,
        format!(
            "couldn't move the data folder from before the rename, {}, to {} ({} failed: {}); nothing changed: {advice}",
            old.display(),
            new.display(),
            step.as_str(),
            cause.message,
        ),
    )
    .with_details(serde_json::json!({
        "step": step.as_str(),
        "from": old,
        "to": new,
    }))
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

fn conflict(old: &Path, new: &Path) -> Error {
    let stamp: String = clock::now().chars().filter(char::is_ascii_digit).collect();
    let keep_new = format!(
        "mv {} {}",
        shell_quote(old),
        shell_quote(&PathBuf::from(format!(
            "{}.set-aside-{stamp}",
            old.display()
        )))
    );
    let keep_old = format!(
        "mv {} {}",
        shell_quote(new),
        shell_quote(&PathBuf::from(format!(
            "{}.set-aside-{stamp}",
            new.display()
        )))
    );
    Error::new(
        ErrorCode::DataFoldersConflict,
        format!(
            "both the data folder from before the rename, {}, and the new one, {}, hold a database, so neither is moved or merged: ask the user which to keep, then keep the new one with `{keep_new}`, or move the old one in with `{keep_old}`, and retry",
            old.display(),
            new.display(),
        ),
    )
    .with_details(serde_json::json!({
        "old": folder_facts(old, legacy::DATABASE_FILE),
        "new": folder_facts(new, names::DATABASE_FILE),
        "keep_new": keep_new,
        "keep_old": keep_old,
    }))
}

/// What a failed move undoes, in reverse.
#[derive(Default)]
struct Undo {
    created_dir: Option<PathBuf>,
    created_files: Vec<PathBuf>,
    renamed: Option<(PathBuf, PathBuf)>,
}

impl Undo {
    /// Puts things back, or says what it couldn't put back.
    fn run(self) -> std::result::Result<(), String> {
        if let Some((backup, old)) = &self.renamed {
            if old.is_file() {
                let _ = fs::remove_file(old);
            }
            if let Err(error) = fs::rename(backup, old) {
                return Err(format!(
                    "couldn't rename {} back to {} ({error})",
                    backup.display(),
                    old.display()
                ));
            }
        }
        match &self.created_dir {
            Some(dir) => {
                let _ = fs::remove_dir_all(dir);
            }
            None => {
                for path in self.created_files.iter().rev() {
                    if path.is_dir() {
                        let _ = fs::remove_dir_all(path);
                    } else {
                        let _ = fs::remove_file(path);
                    }
                }
            }
        }
        Ok(())
    }
}
