//! The app reads a database the CLI hasn't migrated to schema 4 yet: schema
//! 4 only adds `entries.checked_at`, which no app read uses (see
//! `ornotes_core::read_only::OLDEST_READABLE`).

mod support;

use ornotes_desktop::commands;
use ornotes_desktop::state::AppState;
use serde_json::json;
use support::every_read;

/// The seeded workspace turned back into schema 3: schema 4's column
/// dropped, its pending-instructions table rebuilt with schema 3's moments
/// (start and write), and the version set back.
fn at_schema_3() -> support::Seeded {
    let seeded = support::seeded();
    let conn = rusqlite::Connection::open(seeded.dir.path().join("ornotes.db")).unwrap();
    conn.execute_batch(
        "ALTER TABLE entries DROP COLUMN checked_at;
         CREATE TABLE pending_instructions_v3 (
             session_id INTEGER NOT NULL REFERENCES sessions(id),
             instruction_id INTEGER NOT NULL REFERENCES instructions(id),
             moment TEXT NOT NULL CHECK (moment IN ('start', 'write')),
             write_count INTEGER NOT NULL,
             due_at TEXT NOT NULL,
             PRIMARY KEY (session_id, instruction_id)
         );
         INSERT INTO pending_instructions_v3
             SELECT * FROM pending_instructions WHERE moment IN ('start', 'write');
         DROP TABLE pending_instructions;
         ALTER TABLE pending_instructions_v3 RENAME TO pending_instructions;
         PRAGMA user_version = 3;",
    )
    .unwrap();
    drop(conn);
    let state = AppState::new(seeded.dir.path());
    support::Seeded { state, ..seeded }
}

mod given_a_database_at_schema_3 {
    use super::*;

    #[test]
    fn when_its_status_is_read_then_it_is_ready_at_schema_3() {
        let seeded = at_schema_3();
        let status = commands::database_status(&seeded.state).unwrap();
        assert_eq!(
            (&status["state"], &status["schema_version"]),
            (&json!("ready"), &json!(3))
        );
    }

    #[test]
    fn when_every_read_runs_then_none_fails() {
        let seeded = at_schema_3();
        let failed: Vec<(&str, String)> = every_read(&seeded.state)
            .into_iter()
            .filter_map(|(name, result)| result.err().map(|error| (name, error)))
            .collect();
        assert!(failed.is_empty(), "failed: {failed:?}");
    }

    #[test]
    fn when_every_read_runs_then_it_stays_at_schema_3() {
        let seeded = at_schema_3();
        every_read(&seeded.state);
        let conn = rusqlite::Connection::open(seeded.dir.path().join("ornotes.db")).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 3);
    }
}
