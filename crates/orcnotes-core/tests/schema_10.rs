//! Schema 10: shared workspaces (sync-service phase 6, FR-043, AC-038).
//! The migration backs up first, adds the machines that link each
//! workspace, the log of operations applied in the service's order, the
//! undo log, and the sync conflicts, and changes no row: a workspace from
//! before it is linked nowhere, and no operation is logged as applied.

use orcnotes_core::Store;
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use rusqlite::Connection;

/// A database as schema 9 (Orc Notes 0.6.0) left it: the workspace `kept`
/// with the session s1.
fn schema_9() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    orcnotes_core::sync::scope::register(&conn).unwrap();
    create_at_version(&conn, 9).unwrap();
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

fn act() -> (tempfile::TempDir, Store) {
    let dir = schema_9();
    let store = Store::open(dir.path()).unwrap();
    (dir, store)
}

mod given_a_schema_9_database_holding_a_workspace {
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
        fn then_the_workspace_is_linked_nowhere() {
            let (_dir, store) = act();
            assert_eq!(
                count(store.connection(), "SELECT COUNT(*) FROM workspace_links"),
                0
            );
        }

        #[test]
        fn then_no_operation_is_logged_as_applied() {
            let (_dir, store) = act();
            assert_eq!(
                count(store.connection(), "SELECT COUNT(*) FROM sync_applied"),
                0
            );
        }

        #[test]
        fn then_the_undo_log_is_empty() {
            let (_dir, store) = act();
            assert_eq!(
                count(store.connection(), "SELECT COUNT(*) FROM sync_undo"),
                0
            );
        }

        #[test]
        fn then_there_are_no_sync_conflicts() {
            let (_dir, store) = act();
            assert_eq!(
                count(store.connection(), "SELECT COUNT(*) FROM sync_conflicts"),
                0
            );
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
        fn then_a_backup_of_schema_9_is_written_beside_it() {
            let (dir, _store) = act();
            let backups = std::fs::read_dir(dir.path())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("orcnotes.db.backup-v9-")
                })
                .count();
            assert_eq!(backups, 1);
        }
    }
}

mod given_a_machine_linked_to_a_workspace {
    use super::*;

    fn link(conn: &Connection, machine: &str) -> rusqlite::Result<usize> {
        conn.execute(
            "INSERT INTO workspace_links (workspace_id, machine, reason, linked_at, op)
             VALUES (1, ?1, 'shared', 't', 'op-1')",
            [machine],
        )
    }

    #[test]
    fn when_the_same_machine_links_it_again_then_it_is_refused() {
        let (_dir, store) = act();
        link(store.connection(), "m-b").unwrap();
        assert!(link(store.connection(), "m-b").is_err());
    }

    #[test]
    fn when_another_machine_links_it_then_both_are_kept() {
        let (_dir, store) = act();
        link(store.connection(), "m-b").unwrap();
        link(store.connection(), "m-c").unwrap();
        assert_eq!(
            count(store.connection(), "SELECT COUNT(*) FROM workspace_links"),
            2
        );
    }
}

mod given_an_operation_logged_as_applied {
    use super::*;

    fn log(conn: &Connection, seq: Option<i64>, op: &str) -> rusqlite::Result<usize> {
        conn.execute(
            "INSERT INTO sync_applied (seq, op, workspace, machine, kind, state, applied_at)
             VALUES (?1, ?2, 'w-1', 'm-a', 'entry.add', 'applied', 't')",
            rusqlite::params![seq, op],
        )
    }

    #[test]
    fn when_the_same_operation_is_logged_again_then_it_is_refused() {
        let (_dir, store) = act();
        log(store.connection(), Some(1), "op-1").unwrap();
        assert!(log(store.connection(), Some(2), "op-1").is_err());
    }

    #[test]
    fn when_another_takes_its_place_in_the_services_order_then_it_is_refused() {
        let (_dir, store) = act();
        log(store.connection(), Some(1), "op-1").unwrap();
        assert!(log(store.connection(), Some(1), "op-2").is_err());
    }

    #[test]
    fn when_unconfirmed_operations_have_no_place_yet_then_each_is_kept() {
        let (_dir, store) = act();
        log(store.connection(), None, "op-1").unwrap();
        log(store.connection(), None, "op-2").unwrap();
        assert_eq!(
            count(
                store.connection(),
                "SELECT COUNT(*) FROM sync_applied WHERE seq IS NULL"
            ),
            2
        );
    }

    #[test]
    fn when_its_state_is_not_one_replay_knows_then_it_is_refused() {
        let (_dir, store) = act();
        let refused = store.connection().execute(
            "INSERT INTO sync_applied (seq, op, workspace, machine, kind, state, applied_at)
             VALUES (1, 'op-1', 'w-1', 'm-a', 'entry.add', 'guessed', 't')",
            [],
        );
        assert!(refused.is_err());
    }
}

mod given_a_sync_conflict {
    use super::*;

    fn raise(conn: &Connection, number: i64, op: &str) -> rusqlite::Result<usize> {
        conn.execute(
            "INSERT INTO sync_conflicts (number, seq, op, workspace_id, session_id, code, message, raised_at)
             VALUES (?1, 1, ?2, 1, 1, 'ENTRY_NOT_FOUND', 'gone', 't')",
            rusqlite::params![number, op],
        )
    }

    #[test]
    fn when_another_takes_its_short_id_then_it_is_refused() {
        let (_dir, store) = act();
        raise(store.connection(), 1, "op-1").unwrap();
        assert!(raise(store.connection(), 1, "op-2").is_err());
    }

    #[test]
    fn when_it_is_settled_other_than_by_redo_or_drop_then_it_is_refused() {
        let (_dir, store) = act();
        raise(store.connection(), 1, "op-1").unwrap();
        let refused = store.connection().execute(
            "UPDATE sync_conflicts SET settled_at = 't', settlement = 'ignore' WHERE number = 1",
            [],
        );
        assert!(refused.is_err());
    }
}
