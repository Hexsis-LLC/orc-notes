//! Schema 11: the time this machine received each row `changes --since`
//! and `log --since` select by (sync-service phase 6, FR-019, AC-018). The
//! migration backs up first and changes no row: a row from before it has
//! no time received, and `--since` takes the time it was written instead.

use orcnotes_core::Store;
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use rusqlite::Connection;

/// The time the writes of these tests are applied at.
const APPLIED: &str = "2026-12-12T10:00:00Z";

/// A database as schema 10 left it: the workspace `kept` with the session
/// s1, its log line, its friction key with one occurrence and its
/// settlement, its checkpoint with one unsettled item, and its retro.
fn schema_10() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    orcnotes_core::sync::scope::register(&conn).unwrap();
    create_at_version(&conn, 10).unwrap();
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, created_at) VALUES (1, 'kept', 't');
         INSERT INTO sessions (id, workspace_id, name, harness, write_count, created_at, last_activity_at)
             VALUES (1, 1, 's1', 'claude-code', 7, 't', 't');
         INSERT INTO log_lines (id, session_id, text, written_at) VALUES (1, 1, 'Parsed.', 't');
         INSERT INTO friction_keys (id, workspace_id, key, kind, created_at)
             VALUES (1, 1, 'slow-build', 'tooling', 't');
         INSERT INTO friction_occurrences (id, key_id, session_id, recorded_at) VALUES (1, 1, 1, 't');
         INSERT INTO friction_settlements (id, key_id, session_id, outcome, covers_occurrence_id, settled_at)
             VALUES (1, 1, 1, 'dismissed', 1, 't');
         INSERT INTO checkpoints (id, session_id, number, opened_at, opened_by, opened_write_count)
             VALUES (1, 1, 1, 't', 'run', 7);
         INSERT INTO checkpoint_items (id, checkpoint_id, number, kind, log_line_id)
             VALUES (1, 1, 1, 'log_line', 1);
         INSERT INTO retros (id, session_id, number, summary, since, recorded_at)
             VALUES (1, 1, 1, 'Went well.', 't', 't');",
    )
    .unwrap();
    dir
}

fn act() -> (tempfile::TempDir, Store) {
    let dir = schema_10();
    let store = Store::open(dir.path()).unwrap();
    (dir, store)
}

/// The time received of the row `id` of `table`, in `column`.
fn received(conn: &Connection, table: &str, column: &str, id: i64) -> Option<String> {
    conn.query_row(
        &format!("SELECT {column} FROM {table} WHERE id = ?1"),
        [id],
        |row| row.get(0),
    )
    .unwrap()
}

/// Runs `sql` as a write applied at [`APPLIED`].
fn write(conn: &Connection, sql: &str) {
    let (result, _) = orcnotes_core::sync::scope::record(APPLIED.to_owned(), None, || {
        Ok(conn.execute_batch(sql)?)
    });
    result.unwrap();
}

mod given_a_schema_10_database {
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
        fn then_no_row_from_before_has_a_time_received() {
            let (_dir, store) = act();
            let conn = store.connection();
            let times: Vec<Option<String>> = [
                ("log_lines", "applied_at"),
                ("friction_occurrences", "applied_at"),
                ("friction_settlements", "applied_at"),
                ("checkpoints", "applied_at"),
                ("checkpoint_items", "settled_applied_at"),
                ("retros", "applied_at"),
            ]
            .iter()
            .map(|(table, column)| received(conn, table, column, 1))
            .collect();
            assert_eq!(times, vec![None; 6]);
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

mod given_a_write_applied_here {
    use super::*;

    #[test]
    fn when_it_logs_a_line_then_the_line_has_the_time_it_was_applied() {
        let (_dir, store) = act();
        let conn = store.connection();
        write(
            conn,
            "INSERT INTO log_lines (id, session_id, text, written_at) VALUES (2, 1, 'Again.', 't')",
        );
        assert_eq!(
            received(conn, "log_lines", "applied_at", 2).as_deref(),
            Some(APPLIED)
        );
    }

    #[test]
    fn when_it_records_friction_then_the_occurrence_has_the_time_it_was_applied() {
        let (_dir, store) = act();
        let conn = store.connection();
        write(
            conn,
            "INSERT INTO friction_occurrences (id, key_id, session_id, recorded_at) VALUES (2, 1, 1, 't')",
        );
        assert_eq!(
            received(conn, "friction_occurrences", "applied_at", 2).as_deref(),
            Some(APPLIED)
        );
    }

    #[test]
    fn when_it_settles_friction_then_the_settlement_has_the_time_it_was_applied() {
        let (_dir, store) = act();
        let conn = store.connection();
        write(
            conn,
            "INSERT INTO friction_settlements (id, key_id, session_id, outcome, covers_occurrence_id, settled_at)
                 VALUES (2, 1, 1, 'dismissed', 1, 't')",
        );
        assert_eq!(
            received(conn, "friction_settlements", "applied_at", 2).as_deref(),
            Some(APPLIED)
        );
    }

    #[test]
    fn when_it_opens_a_checkpoint_then_the_checkpoint_has_the_time_it_was_applied() {
        let (_dir, store) = act();
        let conn = store.connection();
        write(
            conn,
            "INSERT INTO checkpoints (id, session_id, number, opened_at, opened_by, opened_write_count)
                 VALUES (2, 1, 2, 't', 'run', 8)",
        );
        assert_eq!(
            received(conn, "checkpoints", "applied_at", 2).as_deref(),
            Some(APPLIED)
        );
    }

    #[test]
    fn when_it_settles_a_checkpoint_item_then_the_item_has_the_time_it_was_settled_here() {
        let (_dir, store) = act();
        let conn = store.connection();
        write(
            conn,
            "UPDATE checkpoint_items SET outcome = 'recorded', settled_at = 't' WHERE id = 1",
        );
        assert_eq!(
            received(conn, "checkpoint_items", "settled_applied_at", 1).as_deref(),
            Some(APPLIED)
        );
    }

    #[test]
    fn when_it_records_a_retro_then_the_retro_has_the_time_it_was_applied() {
        let (_dir, store) = act();
        let conn = store.connection();
        write(
            conn,
            "INSERT INTO retros (id, session_id, number, summary, since, recorded_at)
                 VALUES (2, 1, 2, 'Again.', 't', 't')",
        );
        assert_eq!(
            received(conn, "retros", "applied_at", 2).as_deref(),
            Some(APPLIED)
        );
    }
}
