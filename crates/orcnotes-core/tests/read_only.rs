mod support;

use orcnotes_core::read_only::{self, DatabaseState, OLDEST_READABLE, Opened};
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use rusqlite::Connection;
use std::path::Path;
use support::TestWorkspace;

fn bytes(dir: &Path) -> Vec<u8> {
    std::fs::read(dir.join(DATABASE_FILE)).unwrap()
}

fn ready(dir: &Path) -> read_only::ReadOnlyStore {
    match read_only::open(dir).unwrap() {
        Opened::Ready(store) => store,
        Opened::Unavailable(status) => panic!("not ready: {status:?}"),
    }
}

mod given_an_empty_data_folder {
    use super::*;

    mod when_it_opens_read_only {
        use super::*;

        fn act() -> (tempfile::TempDir, read_only::DatabaseStatus) {
            let parent = tempfile::tempdir().unwrap();
            let dir = parent.path().join("data");
            let status = read_only::status(&dir).unwrap();
            (parent, status)
        }

        #[test]
        fn then_the_database_is_missing() {
            let (_parent, status) = act();
            assert_eq!(
                (status.state, status.schema_version),
                (DatabaseState::Missing, None)
            );
        }

        #[test]
        fn then_nothing_is_created() {
            let (parent, _) = act();
            assert!(!parent.path().join("data").exists());
        }
    }
}

mod given_a_database_older_than_the_app_reads {
    use super::*;

    fn setup() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        create_at_version(&conn, OLDEST_READABLE - 1).unwrap();
        dir
    }

    mod when_it_opens_read_only {
        use super::*;

        fn act() -> (tempfile::TempDir, Vec<u8>, read_only::DatabaseStatus) {
            let dir = setup();
            let before = bytes(dir.path());
            let status = read_only::status(dir.path()).unwrap();
            (dir, before, status)
        }

        #[test]
        fn then_it_is_older_at_its_own_version() {
            let (_dir, _, status) = act();
            assert_eq!(
                (
                    status.state,
                    status.schema_version,
                    status.app_schema_version
                ),
                (
                    DatabaseState::Older,
                    Some(OLDEST_READABLE - 1),
                    SCHEMA_VERSION
                )
            );
        }

        #[test]
        fn then_it_is_not_migrated() {
            let (dir, before, _) = act();
            assert_eq!(bytes(dir.path()), before);
        }

        #[test]
        fn then_no_backup_is_written() {
            let (dir, _, _) = act();
            let names: Vec<String> = std::fs::read_dir(dir.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name.contains("backup"))
                .collect();
            assert!(names.is_empty(), "backups: {names:?}");
        }
    }
}

mod given_a_database_one_schema_behind {
    use super::*;

    mod when_it_opens_read_only {
        use super::*;

        fn act() -> (tempfile::TempDir, Vec<u8>, read_only::DatabaseStatus) {
            let dir = tempfile::tempdir().unwrap();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            create_at_version(&conn, SCHEMA_VERSION - 1).unwrap();
            drop(conn);
            let before = bytes(dir.path());
            let status = read_only::status(dir.path()).unwrap();
            (dir, before, status)
        }

        #[test]
        fn then_it_is_ready_at_its_own_version() {
            let (_dir, _, status) = act();
            assert_eq!(
                (status.state, status.schema_version),
                (DatabaseState::Ready, Some(SCHEMA_VERSION - 1))
            );
        }

        #[test]
        fn then_it_is_not_migrated() {
            let (dir, before, _) = act();
            assert_eq!(bytes(dir.path()), before);
        }
    }
}

// The app reads schemas 3 to 7 through a copy migrated in memory, and 8
// directly: schema 7's rebuilt tables keep every row, so the in-memory
// migration reads a schema 6 database as it is (ADR 0021), and schema 8
// only adds `workspace_renames`, which a schema 7 database reads as empty
// (ADR 0024). Schema 9 only adds `instructions.scope_machine` and
// `owner_machine`, which an older database reads as NULL: every instruction
// on every machine, owned by this one (sync-service phase 5). Schema 10
// only adds `harnesses`, which an older database's copy in memory holds
// empty: no harness registered (ADR 0026). Schema 11 only adds the links,
// the applied and undo logs, and the sync conflicts, which an older database
// reads as empty: linked nowhere (sync-service phase 6). Schema 12 only adds
// the time this machine received a row, which an older database reads as
// NULL: `--since` then takes the time written (sync-service phase 6).
// Schema 13 only adds an entry's wake trigger, park reason, and deadline, and
// a workspace's deadline warning, which an older database reads as NULL: no
// park on a trigger and no deadline; the two tables it rebuilds keep every
// row (ADR 0029). Schema 14 only adds a log line's `no_promise` and an entry
// version's `human_note_unchanged`, which an older database's copy in memory
// reads as false: no line declared and no note kept (agent-friction FR-024).
// Schema 15 adds no column: a workflow change's text gains the global IDs of
// the rows it touches, which the app doesn't read (ADR 0030). A later schema
// must revisit which versions the app reads before this pin changes.
mod given_the_schemas_the_app_reads {
    use super::*;

    #[test]
    fn then_they_are_3_to_15() {
        assert_eq!((OLDEST_READABLE, SCHEMA_VERSION), (3, 15));
    }
}

mod given_a_database_at_a_newer_schema {
    use super::*;

    mod when_it_opens_read_only {
        use super::*;

        #[test]
        fn then_it_is_newer() {
            let dir = tempfile::tempdir().unwrap();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
                .unwrap();
            drop(conn);

            let status = read_only::status(dir.path()).unwrap();

            assert_eq!(status.state, DatabaseState::Newer);
        }
    }
}

mod given_a_database_at_this_schema {
    use super::*;

    mod when_it_opens_read_only {
        use super::*;

        #[test]
        fn then_it_is_ready() {
            let test = TestWorkspace::new();
            let store = ready(test.test.dir.path());
            assert_eq!(store.status().state, DatabaseState::Ready);
        }
    }

    mod when_a_write_is_tried_through_it {
        use super::*;

        fn act() -> (TestWorkspace, Vec<u8>, rusqlite::Result<usize>) {
            let test = TestWorkspace::new();
            let before = bytes(test.test.dir.path());
            let store = ready(test.test.dir.path());
            let result = store
                .connection()
                .execute("UPDATE workspaces SET name = 'renamed'", []);
            (test, before, result)
        }

        #[test]
        fn then_the_write_is_refused() {
            let (_test, _, result) = act();
            assert!(result.is_err());
        }

        #[test]
        fn then_the_database_is_unchanged() {
            let (test, before, _) = act();
            assert_eq!(bytes(test.test.dir.path()), before);
        }
    }

    mod when_another_connection_commits {
        use super::*;

        #[test]
        fn then_its_data_version_changes() {
            let mut test = TestWorkspace::new();
            let store = ready(test.test.dir.path());
            let before = store.data_version().unwrap();

            support::start_session(&mut test, "s1");

            assert_ne!(store.data_version().unwrap(), before);
        }
    }
}

mod given_a_database_open_read_only_whose_file_is_replaced {
    use super::*;

    // Windows lets nobody rename over a database that is open, or delete it.
    #[cfg(not(windows))]
    mod when_another_database_is_renamed_over_it {
        use super::*;

        #[test]
        fn then_the_store_is_no_longer_current() {
            let test = TestWorkspace::new();
            let store = ready(test.test.dir.path());
            let other = TestWorkspace::new();

            std::fs::rename(
                other.test.dir.path().join(DATABASE_FILE),
                test.test.dir.path().join(DATABASE_FILE),
            )
            .unwrap();

            assert!(!store.is_current());
        }
    }

    #[cfg(not(windows))]
    mod when_it_is_deleted {
        use super::*;

        #[test]
        fn then_the_store_is_no_longer_current() {
            let test = TestWorkspace::new();
            let store = ready(test.test.dir.path());

            std::fs::remove_file(test.test.dir.path().join(DATABASE_FILE)).unwrap();

            assert!(!store.is_current());
        }
    }

    mod when_nothing_happens_to_it {
        use super::*;

        #[test]
        fn then_the_store_is_current() {
            let test = TestWorkspace::new();
            let store = ready(test.test.dir.path());
            assert!(store.is_current());
        }
    }
}
