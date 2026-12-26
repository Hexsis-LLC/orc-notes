//! Schema 16 drops the four tables of the first build of shared workspaces:
//! `workspace_links`, `sync_applied`, `sync_undo`, and `sync_conflicts`
//! (sync-service FR-052, AC-038, AC-046). The migration backs up first and
//! changes no other row. No release wrote those tables, but a development
//! build did: its rows stay in the backup.

use orcnotes_core::Store;
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use rusqlite::Connection;

const DROPPED: [&str; 4] = [
    "workspace_links",
    "sync_applied",
    "sync_undo",
    "sync_conflicts",
];

mod given_a_schema_15_database_a_development_build_linked_a_workspace_in {
    use super::*;

    /// The workspace `kept` with the session s1, and a row in each of the
    /// four tables, which name the workspace, the session, and one another.
    fn setup() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        orcnotes_core::sync::scope::register(&conn).unwrap();
        create_at_version(&conn, 15).unwrap();
        conn.execute_batch(
            "INSERT INTO workspaces (id, name, created_at) VALUES (1, 'kept', 't');
             INSERT INTO sessions (id, workspace_id, name, harness, write_count, created_at, last_activity_at)
                 VALUES (1, 1, 's1', 'claude-code', 7, 't', 't');
             INSERT INTO workspace_links (workspace_id, machine, first, linked_at)
                 VALUES (1, 'm-b', 1, 't');
             INSERT INTO sync_applied (seq, op, workspace, machine, kind, state, applied_at)
                 VALUES (NULL, 'op-1', 'w-1', 'm-a', 'entry.add', 'unconfirmed', 't');
             INSERT INTO sync_undo (op, undo) VALUES ('op-1', '[]');
             INSERT INTO sync_conflicts
                 (number, seq, op, workspace_id, session_id, code, message, raised_at)
                 VALUES (1, 1, 'op-2', 1, 1, 'ENTRY_NOT_FOUND', 'gone', 't');",
        )
        .unwrap();
        dir
    }

    /// Which of the four tables the database `conn` has.
    fn dropped_tables_in(conn: &Connection) -> Vec<String> {
        conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .filter(|name: &String| DROPPED.contains(&name.as_str()))
            .collect()
    }

    mod when_the_store_opens {
        use super::*;

        fn act() -> (tempfile::TempDir, Store) {
            let dir = setup();
            let store = Store::open(dir.path()).unwrap();
            (dir, store)
        }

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
        fn then_the_four_tables_are_gone() {
            let (_dir, store) = act();
            assert_eq!(dropped_tables_in(store.connection()), Vec::<String>::new());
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
        fn then_the_backup_of_schema_15_keeps_every_row_of_the_four_tables() {
            let (dir, _store) = act();
            let backup = std::fs::read_dir(dir.path())
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| path.to_string_lossy().contains("orcnotes.db.backup-v15-"))
                .expect("a backup of schema 15");
            let backup = Connection::open(backup).unwrap();
            let rows = DROPPED.map(|table| {
                backup
                    .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                        row.get::<_, i64>(0)
                    })
                    .unwrap()
            });
            assert_eq!(rows, [1, 1, 1, 1]);
        }
    }
}
