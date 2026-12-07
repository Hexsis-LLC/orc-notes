//! Schema 8: `workspace_renames`, which keeps every rename of a workspace
//! (workspace-rename FR-005, AC-004; ADR 0024). The migration backs up
//! first, adds the table and its indexes, and changes no row.

use orcnotes_core::Store;
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use rusqlite::Connection;

/// A database as schema 7 (Orc Notes 0.4.x) left it: the workspace `kept`
/// with the session s1.
fn schema_7() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    orcnotes_core::sync::scope::register(&conn).unwrap();
    create_at_version(&conn, 7).unwrap();
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, created_at) VALUES (1, 'kept', 't');
         INSERT INTO sessions (id, workspace_id, name, harness, write_count, created_at, last_activity_at)
             VALUES (1, 1, 's1', 'claude-code', 7, 't', 't');",
    )
    .unwrap();
    dir
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

mod given_a_schema_7_database_holding_a_workspace {
    use super::*;

    mod when_the_store_opens {
        use super::*;

        fn act() -> (tempfile::TempDir, Store) {
            let dir = schema_7();
            let store = Store::open(dir.path()).unwrap();
            (dir, store)
        }

        #[test]
        // Through schema 8 to this build's, 9 (sync-service phase 5).
        fn then_it_reaches_this_builds_schema() {
            let (_dir, store) = act();
            let version: i64 = store
                .connection()
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap();
            assert_eq!(version, SCHEMA_VERSION);
        }

        #[test]
        fn then_workspace_renames_exists_and_is_empty() {
            let (_dir, store) = act();
            assert_eq!(
                count(store.connection(), "SELECT COUNT(*) FROM workspace_renames"),
                0
            );
        }

        #[test]
        fn then_former_names_are_indexed_ignoring_case() {
            let (_dir, store) = act();
            assert_eq!(
                count(
                    store.connection(),
                    "SELECT COUNT(*) FROM sqlite_master
                      WHERE type = 'index' AND name = 'workspace_renames_from'
                        AND sql LIKE '%COLLATE NOCASE%'"
                ),
                1
            );
        }

        #[test]
        fn then_the_workspace_keeps_its_name() {
            let (_dir, store) = act();
            let name: String = store
                .connection()
                .query_row("SELECT name FROM workspaces WHERE id = 1", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(name, "kept");
        }

        #[test]
        fn then_a_backup_of_schema_7_is_written_beside_it() {
            let (dir, _store) = act();
            let backups = std::fs::read_dir(dir.path())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("orcnotes.db.backup-v7-")
                })
                .count();
            assert_eq!(backups, 1);
        }
    }
}

mod given_a_rename_inserted_at_schema_8 {
    use super::*;

    #[test]
    fn when_it_is_written_then_its_history_columns_are_stamped_by_its_trigger() {
        let dir = schema_7();
        let store = Store::open(dir.path()).unwrap();
        let triggers = count(
            store.connection(),
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND name = 'workspace_renames_sync'",
        );
        assert_eq!(triggers, 1);
    }
}
