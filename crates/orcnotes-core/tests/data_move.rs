//! The one-time move of the data folder from before the rename (rename track
//! FR-004, FR-005, NFR-001, NFR-002). Every test passes a temporary parent
//! folder; none touches the OS's app-data folder.
//!
//! The tests that move a folder are ignored on Windows, where the move fails
//! (issue #345). No Windows machine has such a folder: Orc Notes first ran on
//! Windows in 0.8.0, after the rename.

use orcnotes_core::ErrorCode;
use orcnotes_core::data_move::{self, Change, Hooks, MOVED_RECORD, Step, Stop, Stopped};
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
        std::fs::create_dir_all(self.old().join("logs")).unwrap();
        std::fs::write(self.old().join("logs/one.log"), vec![b'1'; 4096]).unwrap();
        std::fs::write(self.old().join("logs/two.log"), vec![b'2'; 4096]).unwrap();
        conn
    }

    /// Runs the move with `hooks`.
    fn resolve_with(&self, hooks: Hooks) -> orcnotes_core::Result<Option<data_move::DataMoved>> {
        data_move::resolve_with(self.path(), hooks)
    }

    /// Runs the move until it stops at `at`, as if killed there.
    fn kill_at(&self, at: Stop) {
        let path = self.path().to_path_buf();
        let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            data_move::resolve_with(
                &path,
                Hooks {
                    stop_at: Some(at),
                    ..Hooks::default()
                },
            )
        }));
        let payload = stopped.expect_err("the move stopped");
        assert!(payload.downcast_ref::<Stopped>().is_some(), "{at:?}");
    }

    /// The folders beside the data folders whose name says they are a
    /// backup.
    fn backups(&self) -> Vec<PathBuf> {
        std::fs::read_dir(self.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.to_string_lossy().contains(".backup-"))
            .collect()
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
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_it_reports_where_the_data_went() {
        let moved = act();
        assert_eq!(moved.moved.to, moved.base.new_folder());
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_the_new_database_holds_every_row_the_wal_held() {
        let moved = act();
        assert_eq!(
            titles(&moved.base.new_folder().join(names::DATABASE_FILE)),
            vec!["first", "second", "third"]
        );
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_the_new_database_keeps_the_schema_version() {
        let moved = act();
        let conn = Connection::open(moved.base.new_folder().join(names::DATABASE_FILE)).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 5);
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_the_new_database_is_in_wal_mode() {
        let moved = act();
        let conn = Connection::open(moved.base.new_folder().join(names::DATABASE_FILE)).unwrap();
        let mode: String = conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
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
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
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
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_the_backup_is_byte_identical_to_the_old_folder() {
        let moved = act();
        assert_eq!(snapshot(&moved.moved.backup), moved.old_before);
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_the_old_path_is_a_plain_file() {
        let moved = act();
        assert!(moved.base.old().is_file());
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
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
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_it_is_resolved_again_then_nothing_moves() {
        let moved = act();
        assert_eq!(data_move::resolve(moved.base.path()).unwrap(), None);
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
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
    fn then_the_refusal_says_nothing_was_changed() {
        let error = act().error;
        assert!(says_nothing_was_changed(&error), "{}", error.message);
    }

    #[test]
    fn then_neither_folder_changed() {
        let refused = act();
        assert_eq!(snapshot(&refused.base.old()), refused.old_before);
        assert_eq!(snapshot(&refused.base.new_folder()), refused.new_before);
    }
}

mod given_a_move_that_fails_before_its_commit {
    use super::*;

    const STEPS: [Step; 4] = [
        Step::Claim,
        Step::CopyDatabase,
        Step::CheckCopy,
        Step::Commit,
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
        let error = base
            .resolve_with(Hooks {
                fail_at: Some(step),
                ..Hooks::default()
            })
            .unwrap_err();
        Failed {
            base,
            old_before,
            error,
            _conn: conn,
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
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
    fn then_each_refusal_says_nothing_changed() {
        for step in STEPS {
            let failed = act(step);
            assert!(says_nothing_was_changed(&failed.error), "{step:?}");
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
            assert_eq!(failed.base.backups(), Vec::<PathBuf>::new(), "{step:?}");
        }
    }
}

// After the commit the new database is the data: a failure is reported as
// unfinished, nothing is lost, and the next run finishes (round 2).
mod given_a_move_that_fails_after_its_commit {
    use super::*;

    const STEPS: [Step; 4] = [Step::CopyFiles, Step::Record, Step::Backup, Step::Marker];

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
        let error = base
            .resolve_with(Hooks {
                fail_at: Some(step),
                ..Hooks::default()
            })
            .unwrap_err();
        Failed {
            base,
            old_before,
            error,
            _conn: conn,
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_each_failure_is_refused_as_committed_naming_its_step() {
        for step in STEPS {
            let failed = act(step);
            let details = failed.error.details.clone().unwrap();
            assert_eq!(details["step"], step.as_str(), "{step:?}");
            assert_eq!(details["committed"], true, "{step:?}");
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_each_refusal_says_nothing_was_lost_and_how_to_finish() {
        for step in STEPS {
            let failed = act(step);
            assert!(
                failed.error.message.contains("nothing was lost"),
                "{step:?}"
            );
            assert!(failed.error.message.contains("to finish it"), "{step:?}");
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_the_new_database_holds_every_row() {
        for step in STEPS {
            let failed = act(step);
            assert_eq!(
                titles(&failed.base.new_folder().join(names::DATABASE_FILE)),
                vec!["first", "second", "third"],
                "{step:?}"
            );
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_it_is_resolved_again_then_it_finishes_and_reports_the_move() {
        for step in STEPS {
            let failed = act(step);
            let moved = data_move::resolve(failed.base.path())
                .unwrap()
                .expect("it finished");
            assert!(failed.base.old().is_file(), "{step:?}");
            assert_eq!(snapshot(&moved.backup), failed.old_before, "{step:?}");
        }
    }
}

// Two first runs at once (review B3): exactly one moves, the other waits for
// it and finds nothing left to move, and no data is lost.
mod given_two_first_runs_at_once {
    use super::*;

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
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
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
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
        let waited = base.resolve_with(Hooks {
            wait: Some(std::time::Duration::from_millis(100)),
            ..Hooks::default()
        });
        assert_eq!(waited.unwrap_err().code, ErrorCode::DataMoveFailed);
        assert!(base.new_folder().join("filling").is_file());
    }

    // A run that saw an unfinished move and waited decides again under the
    // lock, so the other run finishing it first isn't an error (round 2).
    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_one_finishes_while_the_other_waits_then_the_other_finds_nothing_to_do() {
        let base = Base::new();
        drop(base.with_old_folder());
        base.kill_at(Stop::AfterBackup);
        let held = std::fs::File::create(base.path().join(data_move::LOCK_FILE)).unwrap();
        held.lock().unwrap();
        let path = base.path().to_path_buf();
        let waiting = std::thread::spawn(move || data_move::resolve(&path));
        std::thread::sleep(std::time::Duration::from_millis(200));
        // The other run finishes: its marker, then its journal goes.
        std::fs::write(base.old(), "moved").unwrap();
        std::fs::remove_file(base.new_folder().join(data_move::JOURNAL)).unwrap();
        held.unlock().unwrap();
        assert_eq!(waiting.join().unwrap().unwrap(), None);
    }
}

// A failed move never removes a new folder this run didn't create (review B3).
mod given_a_new_folder_that_already_existed {
    use super::*;

    #[test]
    fn when_the_move_fails_before_its_commit_then_the_folder_and_its_files_stay() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        std::fs::create_dir_all(base.new_folder()).unwrap();
        std::fs::write(base.new_folder().join("app.log"), "kept").unwrap();
        base.resolve_with(Hooks {
            fail_at: Some(Step::Commit),
            ..Hooks::default()
        })
        .unwrap_err();
        assert_eq!(
            std::fs::read_to_string(base.new_folder().join("app.log")).unwrap(),
            "kept"
        );
    }
}

// A move killed at each point between its steps (round 2): the next run
// finishes it or starts again, loses nothing, and reports the move once.
mod given_a_move_killed_at_each_point {
    use super::*;

    struct Resumed {
        base: Base,
        old_before: BTreeMap<PathBuf, Vec<u8>>,
        moved: Option<data_move::DataMoved>,
        _conn: Connection,
    }

    fn act(at: Stop) -> Resumed {
        let base = Base::new();
        let conn = base.with_old_folder();
        let old_before = snapshot(&base.old());
        base.kill_at(at);
        let moved = data_move::resolve(base.path()).unwrap();
        Resumed {
            base,
            old_before,
            moved,
            _conn: conn,
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_the_next_run_reports_the_move() {
        for at in Stop::ALL {
            let resumed = act(at);
            let moved = resumed.moved.expect("it reported the move");
            assert_eq!(moved.to, resumed.base.new_folder(), "{at:?}");
            assert_eq!(moved.from, resumed.base.old(), "{at:?}");
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_the_new_database_holds_every_row() {
        for at in Stop::ALL {
            let resumed = act(at);
            assert_eq!(
                titles(&resumed.base.new_folder().join(names::DATABASE_FILE)),
                vec!["first", "second", "third"],
                "{at:?}"
            );
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_every_other_file_arrives_whole() {
        for at in Stop::ALL {
            let resumed = act(at);
            let new = snapshot(&resumed.base.new_folder());
            for name in [
                "settings.json",
                "ornotes.db.backup-v4-20261129",
                "logs/one.log",
                "logs/two.log",
            ] {
                assert_eq!(
                    new.get(Path::new(name)),
                    resumed.old_before.get(Path::new(name)),
                    "{at:?} {name}"
                );
            }
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_the_one_backup_is_byte_identical_to_the_old_folder() {
        for at in Stop::ALL {
            let resumed = act(at);
            let backup = resumed.moved.as_ref().unwrap().backup.clone();
            assert_eq!(resumed.base.backups(), vec![backup.clone()], "{at:?}");
            assert_eq!(snapshot(&backup), resumed.old_before, "{at:?}");
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_the_old_path_is_the_marker() {
        for at in Stop::ALL {
            let resumed = act(at);
            assert!(resumed.base.old().is_file(), "{at:?}");
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_no_temporary_name_is_left() {
        for at in Stop::ALL {
            let resumed = act(at);
            let left: Vec<PathBuf> = snapshot(&resumed.base.new_folder())
                .into_keys()
                .filter(|path| path.to_string_lossy().contains("move-from-ornotes"))
                .collect();
            assert_eq!(left, Vec::<PathBuf>::new(), "{at:?}");
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_it_is_resolved_once_more_then_nothing_is_reported() {
        for at in Stop::ALL {
            let resumed = act(at);
            assert_eq!(
                data_move::resolve(resumed.base.path()).unwrap(),
                None,
                "{at:?}"
            );
        }
    }
}

// A kill while the other files were being copied (round 2): a file cut
// short under its temporary name is copied again, and a part-copied folder
// is filled.
mod given_a_move_killed_while_copying_files {
    use super::*;

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_it_is_resolved_again_then_every_file_matches_the_original() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        let old_before = snapshot(&base.old());
        base.kill_at(Stop::DuringFiles);
        // The file the kill cut short, under the name it is copied to.
        std::fs::create_dir_all(base.new_folder().join("logs")).unwrap();
        std::fs::write(
            base.new_folder()
                .join("logs/.two.log.move-from-ornotes.tmp"),
            b"22",
        )
        .unwrap();
        data_move::resolve(base.path()).unwrap();
        let new = snapshot(&base.new_folder());
        for (name, bytes) in &old_before {
            // The database and its journal files arrive as the copy, not as files.
            let text = name.to_string_lossy();
            if ["ornotes.db", "ornotes.db-wal", "ornotes.db-shm"].contains(&text.as_ref()) {
                continue;
            }
            assert_eq!(new.get(name), Some(bytes), "{}", name.display());
        }
    }
}

// What an old binary does after a kill can't make the next run delete the
// moved data (round 2): it refuses with the conflict instead.
mod given_an_old_binary_running_after_a_kill {
    use super::*;

    /// An old binary's first run: a new folder with a database of its own.
    fn old_binary_runs(base: &Base) {
        if base.old().is_file() {
            std::fs::remove_file(base.old()).unwrap();
        }
        std::fs::create_dir_all(base.old()).unwrap();
        let conn = Connection::open(base.old().join(legacy::DATABASE_FILE)).unwrap();
        conn.execute_batch("CREATE TABLE kept (id INTEGER PRIMARY KEY, title TEXT); INSERT INTO kept (title) VALUES ('stray');")
            .unwrap();
    }

    fn act(at: Stop) -> (Base, orcnotes_core::Error) {
        let base = Base::new();
        drop(base.with_old_folder());
        base.kill_at(at);
        old_binary_runs(&base);
        let error = data_move::resolve(base.path()).unwrap_err();
        (base, error)
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_killed_after_the_backup_then_it_is_refused_as_a_conflict() {
        assert_eq!(
            act(Stop::AfterBackup).1.code,
            ErrorCode::DataFoldersConflict
        );
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_killed_after_the_backup_then_the_new_database_keeps_every_row() {
        let (base, _) = act(Stop::AfterBackup);
        assert_eq!(
            titles(&base.new_folder().join(names::DATABASE_FILE)),
            vec!["first", "second", "third"]
        );
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_killed_after_the_marker_then_the_new_database_keeps_every_row() {
        let (base, error) = act(Stop::AfterMarker);
        assert_eq!(error.code, ErrorCode::DataFoldersConflict);
        assert_eq!(
            titles(&base.new_folder().join(names::DATABASE_FILE)),
            vec!["first", "second", "third"]
        );
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_the_new_one_is_kept_as_advised_then_the_next_run_finishes_the_move() {
        let (base, error) = act(Stop::AfterBackup);
        let keep_new = error.details.unwrap()["keep_new"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            std::process::Command::new("sh")
                .args(["-c", &keep_new])
                .status()
                .unwrap()
                .success()
        );
        assert!(data_move::resolve(base.path()).unwrap().is_some());
        assert!(base.old().is_file());
    }
}

// The database changing during the move (review B2, round 2): before the
// commit the move is refused and nothing changes; after it, the move refuses
// with the conflict and deletes nothing.
mod given_the_old_database_changing_during_the_move {
    use super::*;

    fn act(change: Change) -> (Base, orcnotes_core::Error, Connection) {
        let base = Base::new();
        let conn = base.with_old_folder();
        let error = base
            .resolve_with(Hooks {
                change_at: Some(change),
                ..Hooks::default()
            })
            .unwrap_err();
        (base, error, conn)
    }

    #[test]
    fn when_it_changes_after_the_copy_then_the_move_is_refused_and_no_new_folder_is_left() {
        let (base, error, _conn) = act(Change::AfterCopy);
        assert_eq!(error.code, ErrorCode::DataMoveFailed);
        assert!(base.old().join(legacy::DATABASE_FILE).is_file());
        assert!(!base.new_folder().exists());
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_it_changes_after_the_commit_then_it_is_refused_as_a_conflict() {
        assert_eq!(
            act(Change::AfterCommit).1.code,
            ErrorCode::DataFoldersConflict
        );
    }

    #[test]
    fn when_it_changes_after_the_copy_then_the_refusal_says_nothing_was_changed() {
        let (_base, error, _conn) = act(Change::AfterCopy);
        assert!(says_nothing_was_changed(&error), "{}", error.message);
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_it_changes_after_the_commit_then_the_refusal_doesnt_say_nothing_was_changed() {
        for change in [Change::AfterCommit, Change::AfterBackup] {
            let (_base, error, _conn) = act(change);
            assert!(!says_nothing_was_changed(&error), "{}", error.message);
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_it_changes_after_the_commit_then_both_databases_stay() {
        let (base, _, _conn) = act(Change::AfterCommit);
        assert!(base.old().join(legacy::DATABASE_FILE).is_file());
        assert!(base.new_folder().join(names::DATABASE_FILE).is_file());
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_it_changes_after_the_backup_then_it_is_refused_as_a_conflict() {
        assert_eq!(
            act(Change::AfterBackup).1.code,
            ErrorCode::DataFoldersConflict
        );
    }

    #[test]
    fn when_it_changes_after_the_backup_then_the_old_folder_is_put_back() {
        let (base, _, _conn) = act(Change::AfterBackup);
        assert!(base.old().join(legacy::DATABASE_FILE).is_file());
        assert_eq!(base.backups(), Vec::<PathBuf>::new());
    }
}

// Putting a changed backup back can fail (round 2): the refusal says where
// the data is, never that nothing changed, and its advice works.
mod given_a_changed_backup_that_cant_be_put_back {
    use super::*;

    fn act() -> (Base, orcnotes_core::Error, Connection) {
        let base = Base::new();
        let conn = base.with_old_folder();
        let error = base
            .resolve_with(Hooks {
                change_at: Some(Change::AfterBackup),
                block_put_back: true,
                ..Hooks::default()
            })
            .unwrap_err();
        (base, error, conn)
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_the_refusal_names_the_backup() {
        let (base, error, _conn) = act();
        let backup = base.backups().pop().unwrap();
        assert!(
            error.message.contains(&backup.display().to_string()),
            "{}",
            error.message
        );
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_the_refusal_never_says_nothing_changed() {
        let (_, error, _conn) = act();
        assert!(!says_nothing_was_changed(&error), "{}", error.message);
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_its_advice_is_followed_then_the_next_run_shows_the_conflict() {
        let (base, error, _conn) = act();
        for command in error.message.split('`').skip(1).step_by(2) {
            let status = std::process::Command::new("sh")
                .args(["-c", command])
                .status()
                .unwrap();
            assert!(status.success(), "`{command}` failed");
        }
        assert_eq!(
            data_move::resolve(base.path()).unwrap_err().code,
            ErrorCode::DataFoldersConflict
        );
    }
}

// Another process with the old database open (review B2) refuses the move,
// naming what to stop. It needs the sqlite3 command to hold the lock from a
// second process, and says so when it's missing.
mod given_another_process_using_the_old_database {
    use super::*;
    use std::io::Write;

    struct Held {
        base: Base,
        refused: orcnotes_core::Result<Option<data_move::DataMoved>>,
        after: orcnotes_core::Result<Option<data_move::DataMoved>>,
    }

    fn act() -> Option<Held> {
        let base = Base::new();
        drop(base.with_old_folder());
        let Ok(mut holder) = std::process::Command::new("sqlite3")
            .arg(base.old().join(legacy::DATABASE_FILE))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
        else {
            eprintln!("skipped: no sqlite3 command to hold the database open");
            return None;
        };
        let stdin = holder.stdin.as_mut().unwrap();
        writeln!(stdin, "SELECT count(*) FROM kept;").unwrap();
        stdin.flush().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let refused = data_move::resolve(base.path());
        holder.kill().unwrap();
        holder.wait().unwrap();
        let after = data_move::resolve(base.path());
        Some(Held {
            base,
            refused,
            after,
        })
    }

    #[test]
    fn when_the_move_runs_then_it_is_refused_as_in_use() {
        let Some(held) = act() else { return };
        let error = held.refused.unwrap_err();
        assert_eq!(error.code, ErrorCode::DataMoveFailed);
        assert!(error.message.contains("in use"), "{}", error.message);
    }

    #[test]
    fn when_that_process_stops_then_the_move_runs() {
        let Some(held) = act() else { return };
        assert!(held.after.unwrap().is_some());
        assert!(held.base.old().is_file());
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

// Claiming the new folder can fail for reasons no other process causes
// (round 2): the advice is about the disk, not about quitting apps.
#[cfg(unix)]
mod given_a_parent_folder_the_user_cant_write_to {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn act() -> orcnotes_core::Error {
        let base = Base::new();
        let _conn = base.with_old_folder();
        // The lock file is there from an earlier run, so only the claim fails.
        std::fs::write(base.path().join(data_move::LOCK_FILE), "").unwrap();
        std::fs::set_permissions(base.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
        let error = data_move::resolve(base.path()).unwrap_err();
        std::fs::set_permissions(base.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        error
    }

    #[test]
    fn when_the_move_runs_then_it_is_refused_at_the_claim() {
        assert_eq!(act().details.unwrap()["step"], "claim");
    }

    #[test]
    fn when_the_move_runs_then_the_advice_is_about_the_disk() {
        let error = act();
        assert!(error.message.contains("free space"), "{}", error.message);
        assert!(
            !error.message.contains("another Orc Notes process"),
            "{}",
            error.message
        );
    }
}

// A build that may not move the data (review A, round 2) still sees a
// conflict.
mod given_a_build_that_only_checks {
    use super::*;

    #[test]
    fn when_only_the_old_folder_holds_a_database_then_the_data_is_waiting() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        assert!(data_move::waiting(base.path()).unwrap());
    }

    #[test]
    fn when_both_folders_hold_a_database_then_it_is_refused_as_a_conflict() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        base.with_new_database();
        assert_eq!(
            data_move::waiting(base.path()).unwrap_err().code,
            ErrorCode::DataFoldersConflict
        );
    }

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_the_move_is_done_then_nothing_is_waiting() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        data_move::resolve(base.path()).unwrap();
        assert!(!data_move::waiting(base.path()).unwrap());
    }
}

// The conflict's advice to keep the new database, after a run killed before
// it copied the other files, still carries them over (#51).
mod given_the_new_database_kept_after_a_kill_before_the_files_were_copied {
    use super::*;

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_the_next_run_finishes_the_move_then_every_other_file_arrives() {
        let base = Base::new();
        let conn = base.with_old_folder();
        let old_before = snapshot(&base.old());
        base.kill_at(Stop::AfterCommit);
        // An old process writes once, so the next run sees the conflict.
        conn.execute("INSERT INTO kept (title) VALUES ('late')", [])
            .unwrap();
        drop(conn);
        let error = data_move::resolve(base.path()).unwrap_err();
        let keep_new = error.details.unwrap()["keep_new"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            std::process::Command::new("sh")
                .args(["-c", &keep_new])
                .status()
                .unwrap()
                .success()
        );
        data_move::resolve(base.path()).unwrap();
        let new = snapshot(&base.new_folder());
        for name in [
            "settings.json",
            "ornotes.db.backup-v4-20261129",
            "logs/one.log",
            "logs/two.log",
        ] {
            assert_eq!(
                new.get(Path::new(name)),
                old_before.get(Path::new(name)),
                "{name}"
            );
        }
    }
}

// A file in the old folder the user can't read stops the move after its
// commit; the refusal names that file and how to make it readable, not the
// disk (#51).
#[cfg(unix)]
mod given_a_file_in_the_old_folder_the_user_cant_read {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn unreadable(base: &Base) -> PathBuf {
        let path = base.old().join("ornotes.db.backup-v4-20261129");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        path
    }

    #[test]
    fn when_the_move_runs_then_the_refusal_names_the_file() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        let path = unreadable(&base);
        let error = data_move::resolve(base.path()).unwrap_err();
        assert_eq!(
            error.details.unwrap()["path"],
            path.to_string_lossy().as_ref()
        );
    }

    #[test]
    fn when_the_move_runs_then_the_advice_makes_the_old_folder_readable() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        unreadable(&base);
        let error = data_move::resolve(base.path()).unwrap_err();
        assert!(
            error
                .message
                .contains(&format!("`chmod -R u+rX '{}'`", base.old().display())),
            "{}",
            error.message
        );
    }

    #[test]
    fn when_its_advice_is_followed_then_the_next_run_finishes_the_move() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        unreadable(&base);
        let error = data_move::resolve(base.path()).unwrap_err();
        for command in error.message.split('`').skip(1).step_by(2) {
            if command.starts_with("chmod") {
                let status = std::process::Command::new("sh")
                    .args(["-c", command])
                    .status()
                    .unwrap();
                assert!(status.success(), "`{command}` failed");
            }
        }
        assert!(data_move::resolve(base.path()).unwrap().is_some());
    }
}

// The new folder is the user's alone from the moment it exists, so a kill
// right after it's made leaves no folder others can read (#51).
#[cfg(unix)]
mod given_a_move_killed_right_after_making_the_new_folder {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn then_the_new_folder_is_readable_only_by_the_user() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        base.kill_at(Stop::AfterClaim);
        let mode = std::fs::metadata(base.new_folder())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
    }
}

// A file appears at its own name only whole: killed after a file is copied
// and before it is renamed in, the copy exists only under its temporary
// name (#51, which found the torn-file test passing with a direct copy).
mod given_a_move_killed_before_a_copied_file_is_renamed_in {
    use super::*;

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn then_no_other_file_is_at_its_own_name_yet() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        base.kill_at(Stop::BeforeFileRename);
        let placed: Vec<PathBuf> = snapshot(&base.new_folder())
            .into_keys()
            .filter(|path| {
                let text = path.to_string_lossy();
                !text.contains("move-from-ornotes") && text != names::DATABASE_FILE
            })
            .collect();
        assert_eq!(placed, Vec::<PathBuf>::new());
    }
}

// The conflict's advice to keep the old database, followed exactly, moves
// it in on the next run (NFR-004, #51).
mod given_both_folders_hold_a_database_and_the_old_one_is_kept {
    use super::*;

    #[test]
    #[cfg_attr(windows, ignore = "the move fails on Windows (#345)")]
    fn when_the_next_run_resolves_then_the_old_data_moves_in() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        base.with_new_database();
        let error = data_move::resolve(base.path()).unwrap_err();
        let keep_old = error.details.unwrap()["keep_old"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            std::process::Command::new("sh")
                .args(["-c", &keep_old])
                .status()
                .unwrap()
                .success()
        );
        assert!(data_move::resolve(base.path()).unwrap().is_some());
        assert_eq!(
            titles(&base.new_folder().join(names::DATABASE_FILE)),
            vec!["first", "second", "third"]
        );
    }
}

// Advice that works whatever the unreadable layout (review 6108650818): one
// recursive `chmod` on the folder being copied from, and never moving the
// old folder itself away.
#[cfg(unix)]
mod given_an_old_folder_with_parts_the_user_cant_read {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn refused(base: &Base) -> orcnotes_core::Error {
        data_move::resolve(base.path()).unwrap_err()
    }

    /// Runs the advice's fix; the `orcnotes` it then names is the next
    /// resolve.
    fn follow(error: &orcnotes_core::Error) {
        let fixes = error
            .message
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|command| command.starts_with("chmod"));
        for command in fixes {
            let status = std::process::Command::new("sh")
                .args(["-c", command])
                .status()
                .unwrap();
            assert!(status.success(), "`{command}` failed");
        }
    }

    // A folder that can be listed but not entered.
    fn with_logs_at_0600(base: &Base) {
        std::fs::set_permissions(
            base.old().join("logs"),
            std::fs::Permissions::from_mode(0o600),
        )
        .unwrap();
    }

    #[test]
    fn when_a_folder_inside_is_at_0600_then_the_advice_makes_the_whole_folder_readable() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        with_logs_at_0600(&base);
        let error = refused(&base);
        assert!(
            error
                .message
                .contains(&format!("`chmod -R u+rX '{}'`", base.old().display())),
            "{}",
            error.message
        );
    }

    #[test]
    fn when_a_folder_inside_is_at_0600_and_the_advice_is_followed_then_the_move_finishes() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        with_logs_at_0600(&base);
        follow(&refused(&base));
        assert!(data_move::resolve(base.path()).unwrap().is_some());
    }

    #[test]
    fn when_the_old_folder_itself_is_unreadable_then_the_advice_never_moves_it_away() {
        let base = Base::new();
        let _conn = base.with_old_folder();
        std::fs::set_permissions(base.old(), std::fs::Permissions::from_mode(0o300)).unwrap();
        let error = refused(&base);
        std::fs::set_permissions(base.old(), std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(!error.message.contains("move it out"), "{}", error.message);
    }

    #[test]
    fn when_the_old_folder_itself_is_unreadable_and_the_advice_is_followed_then_the_move_finishes()
    {
        let base = Base::new();
        let _conn = base.with_old_folder();
        std::fs::set_permissions(base.old(), std::fs::Permissions::from_mode(0o300)).unwrap();
        follow(&refused(&base));
        assert!(data_move::resolve(base.path()).unwrap().is_some());
    }
}

/// Whether a refusal claims it, which its message and its mark, for the
/// CLI's last line, do together or not at all (agent-paper-cuts FR-010).
fn says_nothing_was_changed(error: &orcnotes_core::Error) -> bool {
    let says = error.message.contains("nothing was changed");
    assert_eq!(says, error.unchanged, "{}", error.message);
    says
}
