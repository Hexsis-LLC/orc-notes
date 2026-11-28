mod support;

use ornotes_core::schema::SCHEMA_VERSION;
use ornotes_core::store::DATABASE_FILE;
use ornotes_core::{ErrorCode, Store};
use rusqlite::Connection;

mod given_an_empty_data_folder {
    use super::*;

    mod when_the_store_opens {
        use super::*;

        fn act() -> (tempfile::TempDir, std::path::PathBuf) {
            let parent = tempfile::tempdir().unwrap();
            let dir = parent.path().join("data");
            Store::open(&dir).unwrap();
            (parent, dir)
        }

        #[test]
        fn then_the_database_is_created_in_that_folder() {
            let (_parent, dir) = act();
            assert!(dir.join(DATABASE_FILE).is_file());
        }

        #[cfg(unix)]
        #[test]
        fn then_only_the_user_can_open_the_folder() {
            use std::os::unix::fs::PermissionsExt;
            let (_parent, dir) = act();
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0);
        }

        #[test]
        fn then_the_database_is_at_the_newest_schema() {
            let (_parent, dir) = act();
            assert_eq!(user_version(&dir), SCHEMA_VERSION);
        }

        #[test]
        fn then_no_backup_is_written() {
            let (_parent, dir) = act();
            assert!(backups(&dir).is_empty());
        }

        #[test]
        fn then_the_database_uses_wal_mode() {
            let (_parent, dir) = act();
            let conn = Connection::open(dir.join(DATABASE_FILE)).unwrap();
            let mode: String = conn
                .pragma_query_value(None, "journal_mode", |row| row.get(0))
                .unwrap();
            assert_eq!(mode, "wal");
        }
    }
}

mod given_a_database_at_an_older_schema {
    use super::*;

    fn setup() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        conn.execute_batch("CREATE TABLE older (id INTEGER); PRAGMA user_version = 0;")
            .unwrap();
        dir
    }

    mod when_the_store_opens {
        use super::*;

        fn act() -> tempfile::TempDir {
            let dir = setup();
            Store::open(dir.path()).unwrap();
            dir
        }

        #[test]
        fn then_a_backup_exists_in_the_data_folder() {
            let dir = act();
            assert_eq!(backups(dir.path()).len(), 1);
        }

        #[test]
        fn then_the_database_reports_the_newest_schema() {
            let dir = act();
            assert_eq!(user_version(dir.path()), SCHEMA_VERSION);
        }
    }
}

mod given_a_database_at_schema_1_holding_a_workspace {
    use super::*;

    /// A database as schema 1 left it: the newest schema without the session
    /// log's tables, holding one workspace.
    fn setup() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        Store::open(dir.path()).unwrap();
        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        conn.execute_batch(
            "DROP TABLE log_line_entries; DROP TABLE log_lines;
             INSERT INTO workspaces (name, created_at) VALUES ('kept', 'now');
             PRAGMA user_version = 1;",
        )
        .unwrap();
        dir
    }

    mod when_the_store_opens {
        use super::*;

        fn act() -> tempfile::TempDir {
            let dir = setup();
            Store::open(dir.path()).unwrap();
            dir
        }

        #[test]
        fn then_a_backup_named_for_schema_1_is_written() {
            let dir = act();
            let names: Vec<String> = backups(dir.path())
                .iter()
                .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            assert!(
                names
                    .iter()
                    .any(|name| name.starts_with(&format!("{DATABASE_FILE}.backup-v1-"))),
                "backups: {names:?}"
            );
        }

        #[test]
        fn then_the_session_log_tables_exist() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master
                      WHERE type = 'table' AND name IN ('log_lines', 'log_line_entries')",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 2);
        }

        #[test]
        fn then_the_workspace_it_held_is_kept() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let name: String = conn
                .query_row("SELECT name FROM workspaces", [], |row| row.get(0))
                .unwrap();
            assert_eq!(name, "kept");
        }
    }

    mod when_two_stores_open_it_at_once {
        use super::*;

        fn act() -> (tempfile::TempDir, Vec<ornotes_core::Result<()>>) {
            let dir = setup();
            let start = std::sync::Barrier::new(2);
            let results = std::thread::scope(|scope| {
                let opens: Vec<_> = (0..2)
                    .map(|_| {
                        scope.spawn(|| {
                            start.wait();
                            Store::open(dir.path()).map(|_| ())
                        })
                    })
                    .collect();
                opens.into_iter().map(|open| open.join().unwrap()).collect()
            });
            (dir, results)
        }

        #[test]
        fn then_both_open() {
            let (_dir, results) = act();
            assert!(results.iter().all(Result::is_ok), "{results:?}");
        }

        #[test]
        fn then_exactly_one_backup_is_written() {
            let (dir, _) = act();
            assert_eq!(backups(dir.path()).len(), 1);
        }
    }
}

mod given_a_database_newer_than_the_cli {
    use super::*;

    #[test]
    fn when_the_store_opens_then_it_is_refused_as_too_new() {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();

        let error = Store::open(dir.path()).unwrap_err();

        assert_eq!(error.code, ErrorCode::DatabaseTooNew);
    }
}

mod given_an_open_store {
    use super::*;
    use support::TestStore;

    #[test]
    fn when_a_write_fails_then_nothing_it_wrote_is_kept() {
        let mut test = TestStore::new();

        let _ = test.store.write(|tx| {
            tx.execute(
                "INSERT INTO workspaces (name, created_at) VALUES ('kept', 'now')",
                [],
            )?;
            Err::<(), _>(ornotes_core::Error::new(ErrorCode::InvalidInput, "refused"))
        });

        let count: i64 = test
            .store
            .connection()
            .query_row("SELECT COUNT(*) FROM workspaces", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
}

fn user_version(dir: &std::path::Path) -> i64 {
    let conn = Connection::open(dir.join(DATABASE_FILE)).unwrap();
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap()
}

fn backups(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .contains(".backup-")
        })
        .collect()
}
