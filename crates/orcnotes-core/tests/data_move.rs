//! The one-time move of the data folder from before the rename (rename track
//! FR-004, FR-005, NFR-001, NFR-002). Every test passes a temporary parent
//! folder; none touches the OS's app-data folder.

use orcnotes_core::ErrorCode;
use orcnotes_core::data_move::{self, MOVED_RECORD, Step};
use orcnotes_core::names::{self, legacy};
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Every file under `dir`, by relative path, with its bytes.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in std::fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(dir).unwrap().to_path_buf();
                files.insert(relative, std::fs::read(&path).unwrap());
            }
        }
    }
    files
}

struct Base {
    dir: tempfile::TempDir,
}

impl Base {
    fn new() -> Base {
        Base {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn old(&self) -> PathBuf {
        self.path().join(legacy::IDENTIFIER)
    }

    fn new_folder(&self) -> PathBuf {
        self.path().join(names::IDENTIFIER)
    }

    /// An old data folder as OR Notes left it: a WAL-mode database whose
    /// last writes are still only in the WAL, a settings file, and a
    /// migration backup. The connection stays open so the WAL isn't
    /// checkpointed away.
    fn with_old_folder(&self) -> Connection {
        std::fs::create_dir_all(self.old()).unwrap();
        let conn = Connection::open(self.old().join(legacy::DATABASE_FILE)).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        conn.pragma_update(None, "user_version", 5).unwrap();
        conn.execute_batch(
            "PRAGMA wal_autocheckpoint = 0;
             CREATE TABLE kept (id INTEGER PRIMARY KEY, title TEXT);
             INSERT INTO kept (title) VALUES ('first'), ('second'), ('third');",
        )
        .unwrap();
        std::fs::write(
            self.old().join("settings.json"),
            "{\"check_for_updates\":true}\n",
        )
        .unwrap();
        std::fs::write(
            self.old().join("ornotes.db.backup-v4-20261129"),
            b"an older backup",
        )
        .unwrap();
        conn
    }

    fn with_new_database(&self) {
        std::fs::create_dir_all(self.new_folder()).unwrap();
        let conn = Connection::open(self.new_folder().join(names::DATABASE_FILE)).unwrap();
        conn.execute_batch("CREATE TABLE other (id INTEGER);")
            .unwrap();
    }
}

fn titles(path: &Path) -> Vec<String> {
    let conn = Connection::open(path).unwrap();
    let mut statement = conn.prepare("SELECT title FROM kept ORDER BY id").unwrap();
    statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

mod given_an_old_data_folder_with_a_database_settings_and_a_backup {
    use super::*;

    struct Moved {
        base: Base,
        old_before: BTreeMap<PathBuf, Vec<u8>>,
        moved: data_move::DataMoved,
        _conn: Connection,
    }

    fn act() -> Moved {
        let base = Base::new();
        let conn = base.with_old_folder();
        let old_before = snapshot(&base.old());
        let moved = data_move::resolve(base.path()).unwrap().expect("it moved");
        Moved {
            base,
            old_before,
            moved,
            _conn: conn,
        }
    }

    #[test]
    fn then_it_reports_where_the_data_went() {
        let moved = act();
        assert_eq!(moved.moved.to, moved.base.new_folder());
    }

    #[test]
    fn then_the_new_database_holds_every_row_the_wal_held() {
        let moved = act();
        assert_eq!(
            titles(&moved.base.new_folder().join(names::DATABASE_FILE)),
            vec!["first", "second", "third"]
        );
    }

    #[test]
    fn then_the_new_database_keeps_the_schema_version() {
        let moved = act();
        let conn = Connection::open(moved.base.new_folder().join(names::DATABASE_FILE)).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 5);
    }

    #[test]
    fn then_the_new_database_is_in_wal_mode() {
        let moved = act();
        let conn = Connection::open(moved.base.new_folder().join(names::DATABASE_FILE)).unwrap();
        let mode: String = conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn then_the_settings_and_the_older_backup_are_copied() {
        let moved = act();
        let new = snapshot(&moved.base.new_folder());
        assert_eq!(
            new.get(Path::new("settings.json")),
            moved.old_before.get(Path::new("settings.json"))
        );
        assert!(new.contains_key(Path::new("ornotes.db.backup-v4-20261129")));
    }

    #[test]
    fn then_the_new_folder_records_the_move() {
        let moved = act();
        let record: serde_json::Value = serde_json::from_slice(
            &std::fs::read(moved.base.new_folder().join(MOVED_RECORD)).unwrap(),
        )
        .unwrap();
        assert_eq!(
            record["backup"],
            moved.moved.backup.to_string_lossy().as_ref()
        );
    }

    #[test]
    fn then_the_backup_is_byte_identical_to_the_old_folder() {
        let moved = act();
        assert_eq!(snapshot(&moved.moved.backup), moved.old_before);
    }

    #[test]
    fn then_the_old_path_is_a_plain_file() {
        let moved = act();
        assert!(moved.base.old().is_file());
    }

    #[test]
    fn then_the_old_paths_file_names_the_new_folder_and_the_backup() {
        let moved = act();
        let text = std::fs::read_to_string(moved.base.old()).unwrap();
        assert!(text.contains(&moved.moved.to.display().to_string()));
        assert!(text.contains(&moved.moved.backup.display().to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn then_the_new_folder_is_readable_only_by_the_user() {
        use std::os::unix::fs::PermissionsExt;
        let moved = act();
        let mode = std::fs::metadata(moved.base.new_folder())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[test]
    fn when_it_is_resolved_again_then_nothing_moves() {
        let moved = act();
        assert_eq!(data_move::resolve(moved.base.path()).unwrap(), None);
    }

    #[test]
    fn when_the_new_folder_already_held_a_settings_file_then_that_file_is_kept() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        std::fs::create_dir_all(base.new_folder()).unwrap();
        std::fs::write(base.new_folder().join("settings.json"), "newer").unwrap();
        data_move::resolve(base.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(base.new_folder().join("settings.json")).unwrap(),
            "newer"
        );
    }
}

mod given_no_old_data_folder {
    use super::*;

    #[test]
    fn when_the_folder_is_resolved_then_nothing_moves() {
        let base = Base::new();
        assert_eq!(data_move::resolve(base.path()).unwrap(), None);
    }

    #[test]
    fn when_the_folder_is_resolved_then_no_new_folder_is_made() {
        let base = Base::new();
        data_move::resolve(base.path()).unwrap();
        assert!(!base.new_folder().exists());
    }
}

mod given_an_old_folder_without_a_database {
    use super::*;

    #[test]
    fn when_the_folder_is_resolved_then_nothing_moves() {
        let base = Base::new();
        std::fs::create_dir_all(base.old()).unwrap();
        std::fs::write(base.old().join("settings.json"), "{}").unwrap();
        assert_eq!(data_move::resolve(base.path()).unwrap(), None);
    }
}

mod given_both_folders_hold_a_database {
    use super::*;

    struct Refused {
        base: Base,
        old_before: BTreeMap<PathBuf, Vec<u8>>,
        new_before: BTreeMap<PathBuf, Vec<u8>>,
        error: orcnotes_core::Error,
        _conn: Connection,
    }

    fn act() -> Refused {
        let base = Base::new();
        let conn = base.with_old_folder();
        base.with_new_database();
        let old_before = snapshot(&base.old());
        let new_before = snapshot(&base.new_folder());
        let error = data_move::resolve(base.path()).unwrap_err();
        Refused {
            base,
            old_before,
            new_before,
            error,
            _conn: conn,
        }
    }

    #[test]
    fn then_it_is_refused_as_a_conflict() {
        assert_eq!(act().error.code, ErrorCode::DataFoldersConflict);
    }

    #[test]
    fn then_the_details_name_both_folders() {
        let refused = act();
        let details = refused.error.details.clone().unwrap();
        assert_eq!(
            details["old"]["path"],
            refused.base.old().to_string_lossy().as_ref()
        );
        assert_eq!(
            details["new"]["path"],
            refused.base.new_folder().to_string_lossy().as_ref()
        );
    }

    #[test]
    fn then_neither_folder_changed() {
        let refused = act();
        assert_eq!(snapshot(&refused.base.old()), refused.old_before);
        assert_eq!(snapshot(&refused.base.new_folder()), refused.new_before);
    }
}

mod given_a_move_that_fails_partway {
    use super::*;

    const STEPS: [Step; 6] = [
        Step::CopyDatabase,
        Step::CheckCopy,
        Step::CopyFiles,
        Step::Record,
        Step::Backup,
        Step::Marker,
    ];

    struct Failed {
        base: Base,
        old_before: BTreeMap<PathBuf, Vec<u8>>,
        error: orcnotes_core::Error,
        _conn: Connection,
    }

    fn act(step: Step) -> Failed {
        let base = Base::new();
        let conn = base.with_old_folder();
        let old_before = snapshot(&base.old());
        let error = data_move::resolve_failing_at(base.path(), step).unwrap_err();
        Failed {
            base,
            old_before,
            error,
            _conn: conn,
        }
    }

    #[test]
    fn then_each_failure_is_refused_naming_its_step() {
        for step in STEPS {
            let failed = act(step);
            assert_eq!(failed.error.code, ErrorCode::DataMoveFailed, "{step:?}");
            assert_eq!(
                failed.error.details.as_ref().unwrap()["step"],
                step.as_str(),
                "{step:?}"
            );
        }
    }

    #[test]
    fn then_the_old_folder_is_left_exactly_as_it_was() {
        for step in STEPS {
            let failed = act(step);
            assert!(failed.base.old().is_dir(), "{step:?}");
            assert_eq!(snapshot(&failed.base.old()), failed.old_before, "{step:?}");
        }
    }

    #[test]
    fn then_no_new_folder_is_left() {
        for step in STEPS {
            let failed = act(step);
            assert!(!failed.base.new_folder().exists(), "{step:?}");
        }
    }

    #[test]
    fn then_no_backup_folder_is_left() {
        for step in STEPS {
            let failed = act(step);
            let backups = std::fs::read_dir(failed.base.path())
                .unwrap()
                .filter(|entry| {
                    entry
                        .as_ref()
                        .unwrap()
                        .file_name()
                        .to_string_lossy()
                        .contains(".backup-")
                })
                .count();
            assert_eq!(backups, 0, "{step:?}");
        }
    }
}

// Two first runs at once (review B3): exactly one moves, the other waits for
// it and finds nothing left to move, and no data is lost.
mod given_two_first_runs_at_once {
    use super::*;

    #[test]
    fn when_both_resolve_then_exactly_one_moves_and_the_data_arrives() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        let path = base.path().to_path_buf();
        let other = path.clone();
        let first = std::thread::spawn(move || data_move::resolve(&path).unwrap());
        let second = std::thread::spawn(move || data_move::resolve(&other).unwrap());
        let results = [first.join().unwrap(), second.join().unwrap()];
        assert_eq!(results.iter().filter(|moved| moved.is_some()).count(), 1);
        assert_eq!(
            titles(&base.new_folder().join(names::DATABASE_FILE)),
            vec!["first", "second", "third"]
        );
    }

    // The lock lives beside the folders, not inside one a failed run could
    // remove, and is never deleted, so every run locks the same file.
    #[test]
    fn when_one_has_moved_then_the_move_lock_is_kept_in_the_parent_folder() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        data_move::resolve(base.path()).unwrap();
        assert!(base.path().join(data_move::LOCK_FILE).is_file());
    }

    #[test]
    fn when_one_holds_the_lock_past_the_others_wait_then_the_other_leaves_its_folder_alone() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        std::fs::create_dir_all(base.new_folder()).unwrap();
        std::fs::write(base.new_folder().join("filling"), "the first run's").unwrap();
        let held = std::fs::File::create(base.path().join(data_move::LOCK_FILE)).unwrap();
        held.lock().unwrap();
        let waited =
            data_move::resolve_waiting_at_most(base.path(), std::time::Duration::from_millis(100));
        assert_eq!(waited.unwrap_err().code, ErrorCode::DataMoveFailed);
        assert!(base.new_folder().join("filling").is_file());
    }
}

// A failed move never removes a new folder this run didn't create (review B3).
mod given_a_new_folder_that_already_existed {
    use super::*;

    #[test]
    fn when_the_move_fails_then_the_folder_and_its_files_stay() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        std::fs::create_dir_all(base.new_folder()).unwrap();
        std::fs::write(base.new_folder().join("app.log"), "kept").unwrap();
        data_move::resolve_failing_at(base.path(), Step::Record).unwrap_err();
        assert_eq!(
            std::fs::read_to_string(base.new_folder().join("app.log")).unwrap(),
            "kept"
        );
    }
}

// An interrupted move (review B1): what it left behind never blocks the next
// one, and a half-written copy is never offered as the one to keep.
mod given_a_move_that_was_interrupted {
    use super::*;

    fn interrupted(base: &Base, leave_partial_database: bool) {
        std::fs::create_dir_all(base.new_folder().join(".move-from-ornotes.scratch")).unwrap();
        std::fs::write(
            base.new_folder()
                .join(".move-from-ornotes.scratch")
                .join("copy.db"),
            b"half",
        )
        .unwrap();
        std::fs::write(base.new_folder().join(".move-from-ornotes.in-progress"), "").unwrap();
        if leave_partial_database {
            std::fs::write(base.new_folder().join(names::DATABASE_FILE), b"SQLite fo").unwrap();
        }
    }

    #[test]
    fn when_its_scratch_folder_is_left_then_the_next_resolve_moves_the_data() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        interrupted(&base, false);
        assert!(data_move::resolve(base.path()).unwrap().is_some());
        assert_eq!(
            titles(&base.new_folder().join(names::DATABASE_FILE)),
            vec!["first", "second", "third"]
        );
    }

    #[test]
    fn when_a_half_written_database_is_left_then_it_is_replaced_not_kept() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        interrupted(&base, true);
        assert!(data_move::resolve(base.path()).unwrap().is_some());
        assert_eq!(
            titles(&base.new_folder().join(names::DATABASE_FILE)),
            vec!["first", "second", "third"]
        );
    }

    #[test]
    fn when_it_stopped_after_the_backup_then_the_next_resolve_writes_the_marker() {
        let base = Base::new();
        let conn = base.with_old_folder();
        drop(conn);
        // A whole move, then undo only its last step, as a kill would leave it.
        let moved = data_move::resolve(base.path()).unwrap().unwrap();
        std::fs::remove_file(&moved.from).unwrap();
        std::fs::write(base.new_folder().join(".move-from-ornotes.in-progress"), "").unwrap();
        data_move::resolve(base.path()).unwrap();
        assert!(base.old().is_file());
        assert!(
            !base
                .new_folder()
                .join(".move-from-ornotes.in-progress")
                .exists()
        );
    }
}

// The database changing while it's copied (review B2) is refused, and the
// old folder is left as it was.
mod given_the_old_database_changing_during_the_move {
    use super::*;

    #[test]
    fn when_it_changes_after_the_copy_then_the_move_is_refused_and_undone() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        let error = data_move::resolve_changing_during_copy(base.path()).unwrap_err();
        assert_eq!(error.code, ErrorCode::DataMoveFailed);
        assert!(base.old().join(legacy::DATABASE_FILE).is_file());
        assert!(!base.new_folder().exists());
    }
}

// Another process with the old database open (review B2) refuses the move,
// naming what to stop. It needs the sqlite3 command to hold the lock from a
// second process, and says so when it's missing.
mod given_another_process_using_the_old_database {
    use super::*;
    use std::io::Write;

    #[test]
    fn when_the_move_runs_then_it_is_refused_until_that_process_stops() {
        let base = Base::new();
        drop(base.with_old_folder());
        let Ok(mut holder) = std::process::Command::new("sqlite3")
            .arg(base.old().join(legacy::DATABASE_FILE))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
        else {
            eprintln!("skipped: no sqlite3 command to hold the database open");
            return;
        };
        let stdin = holder.stdin.as_mut().unwrap();
        writeln!(stdin, "SELECT count(*) FROM kept;").unwrap();
        stdin.flush().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let refused = data_move::resolve(base.path());
        holder.kill().unwrap();
        holder.wait().unwrap();
        let error = refused.unwrap_err();
        assert_eq!(error.code, ErrorCode::DataMoveFailed);
        assert!(error.message.contains("in use"), "{}", error.message);
        assert!(base.old().is_dir());
    }
}

// A symlinked old folder (review B4) is refused, never skipped, so the data
// can't seem to vanish while the old CLI keeps using it.
#[cfg(unix)]
mod given_an_old_data_folder_that_is_a_symbolic_link {
    use super::*;

    fn setup() -> (Base, PathBuf) {
        let base = Base::new();
        drop(base.with_old_folder());
        let real = base.path().join("elsewhere");
        std::fs::rename(base.old(), &real).unwrap();
        std::os::unix::fs::symlink(&real, base.old()).unwrap();
        (base, real)
    }

    #[test]
    fn when_the_folder_is_resolved_then_it_is_refused() {
        let (base, _) = setup();
        let error = data_move::resolve(base.path()).unwrap_err();
        assert_eq!(error.code, ErrorCode::DataMoveFailed);
        assert!(error.message.contains("symbolic link"), "{}", error.message);
    }

    #[test]
    fn when_the_folder_is_resolved_then_no_new_database_is_made() {
        let (base, _) = setup();
        let _ = data_move::resolve(base.path());
        assert!(!base.new_folder().join(names::DATABASE_FILE).exists());
    }

    #[test]
    fn when_its_advice_is_followed_then_the_data_moves() {
        let (base, _) = setup();
        let error = data_move::resolve(base.path()).unwrap_err();
        for command in error.message.split('`').skip(1).step_by(2) {
            let status = std::process::Command::new("sh")
                .args(["-c", command])
                .status()
                .unwrap();
            assert!(status.success(), "`{command}` failed");
        }
        assert!(data_move::resolve(base.path()).unwrap().is_some());
    }
}
