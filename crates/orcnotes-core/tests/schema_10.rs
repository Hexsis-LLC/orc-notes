//! Schema 10: `harnesses`, the harnesses agents register (ADR 0026;
//! session-overview-harness FR-011, AC-006, NFR-005). The migration backs up
//! first, adds the empty table, and leaves every harness a session or
//! instruction names as it was.

use orcnotes_core::Store;
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use rusqlite::Connection;

/// A database as schema 9 left it: the workspace `kept` with the session s1
/// in t3-code and a harness instruction for codex.
fn schema_9() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    orcnotes_core::sync::scope::register(&conn).unwrap();
    create_at_version(&conn, 9).unwrap();
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, created_at) VALUES (1, 'kept', 't');
         INSERT INTO sessions (id, workspace_id, name, harness, write_count, created_at, last_activity_at)
             VALUES (1, 1, 's1', 't3-code', 7, 't', 't');",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO instructions (number, layer, harness, cadence, text, created_at, updated_at)
             VALUES (1, 'harness', 'codex', 'start', 'x', 't', 't')",
        [],
    )
    .unwrap();
    dir
}

fn one<T: rusqlite::types::FromSql>(conn: &Connection, sql: &str) -> T {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

mod given_a_schema_9_database_holding_a_session_and_a_harness_instruction {
    use super::*;

    fn act() -> (tempfile::TempDir, Store) {
        let dir = schema_9();
        let store = Store::open(dir.path()).unwrap();
        (dir, store)
    }

    #[test]
    fn when_the_store_opens_then_it_reaches_this_builds_schema() {
        let (_dir, store) = act();
        let version: i64 = one(store.connection(), "PRAGMA user_version");
        assert_eq!(version, SCHEMA_VERSION);
    }

    #[test]
    fn when_the_store_opens_then_harnesses_exists_and_is_empty() {
        let (_dir, store) = act();
        let count: i64 = one(store.connection(), "SELECT COUNT(*) FROM harnesses");
        assert_eq!(count, 0);
    }

    #[test]
    fn when_the_store_opens_then_the_sessions_harness_is_unchanged() {
        let (_dir, store) = act();
        let harness: String = one(
            store.connection(),
            "SELECT harness FROM sessions WHERE id = 1",
        );
        assert_eq!(harness, "t3-code");
    }

    #[test]
    fn when_the_store_opens_then_the_instructions_harness_is_unchanged() {
        let (_dir, store) = act();
        let harness: String = one(
            store.connection(),
            "SELECT harness FROM instructions WHERE number = 1",
        );
        assert_eq!(harness, "codex");
    }

    #[test]
    fn when_the_store_opens_then_a_backup_of_schema_9_is_written_beside_it() {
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

    #[test]
    fn when_one_owner_registers_an_id_twice_then_the_second_is_refused() {
        let (_dir, store) = act();
        let conn = store.connection();
        conn.execute(
            "INSERT INTO harnesses (slug, name, added_at) VALUES ('pi', 'Pi', 't')",
            [],
        )
        .unwrap();

        let again = conn.execute(
            "INSERT INTO harnesses (slug, name, added_at) VALUES ('pi', 'Pi', 'u')",
            [],
        );

        assert!(again.is_err());
    }
}
