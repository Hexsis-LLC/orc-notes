//! Schema 11: the tables of the first build of shared workspaces
//! (sync-service phase 6, FR-043, AC-038), which schema 16 drops. The
//! migration backs up first and changes no row.

use orcnotes_core::Store;
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use rusqlite::Connection;

/// A database as schema 10 left it: the workspace `kept` with the session
/// s1.
fn schema_10() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    orcnotes_core::sync::scope::register(&conn).unwrap();
    create_at_version(&conn, 10).unwrap();
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, created_at) VALUES (1, 'kept', 't');
         INSERT INTO sessions (id, workspace_id, name, harness, write_count, created_at, last_activity_at)
             VALUES (1, 1, 's1', 'claude-code', 7, 't', 't');",
    )
    .unwrap();
    dir
}

fn act() -> (tempfile::TempDir, Store) {
    let dir = schema_10();
    let store = Store::open(dir.path()).unwrap();
    (dir, store)
}

mod given_a_schema_10_database_holding_a_workspace {
    use super::*;

    mod when_the_store_opens {
        use super::*;

        #[test]
        fn then_it_reaches_this_builds_schema() {
            let (_dir, store) = act();
            let version: i64 = store
                .connection()
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap();
            assert_eq!(version, SCHEMA_VERSION);
        }

        #[test]
        fn then_the_workspace_and_its_session_are_unchanged() {
            let (_dir, store) = act();
            let row: (String, String, i64) = store
                .connection()
                .query_row(
                    "SELECT w.name, s.name, s.write_count FROM workspaces w
                       JOIN sessions s ON s.workspace_id = w.id WHERE w.id = 1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .unwrap();
            assert_eq!(row, ("kept".to_owned(), "s1".to_owned(), 7));
        }

        #[test]
        fn then_a_backup_of_schema_10_is_written_beside_it() {
            let (dir, _store) = act();
            let backups = std::fs::read_dir(dir.path())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("orcnotes.db.backup-v10-")
                })
                .count();
            assert_eq!(backups, 1);
        }
    }
}
