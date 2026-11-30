//! A pending instruction's moment may be `close` as well as `start` or
//! `write` since schema 4's rebuilt table. No app read matches on it, and
//! every read still works with one pending.

mod support;

use orcnotes_desktop::commands;
use serde_json::json;
use support::every_read;

/// The seeded workspace with its global instruction pending at close in s1.
fn with_close_pending() -> support::Seeded {
    let seeded = support::seeded();
    let conn = rusqlite::Connection::open(seeded.dir.path().join("orcnotes.db")).unwrap();
    let instruction: i64 = seeded.global.trim_start_matches('i').parse().unwrap();
    conn.execute(
        "INSERT INTO pending_instructions (session_id, instruction_id, moment, write_count, due_at)
         SELECT id, ?1, 'close', write_count, last_activity_at FROM sessions WHERE name = 's1'",
        [instruction],
    )
    .unwrap();
    seeded
}

mod given_an_instruction_pending_at_close {
    use super::*;

    #[test]
    fn when_the_database_opens_read_only_then_it_is_ready_at_this_cores_schema() {
        let seeded = with_close_pending();
        let status = commands::database_status(&seeded.state).unwrap();
        assert_eq!(
            (&status["state"], &status["schema_version"]),
            (
                &json!("ready"),
                &json!(orcnotes_core::schema::SCHEMA_VERSION)
            )
        );
    }

    #[test]
    fn when_every_read_runs_then_none_fails() {
        let seeded = with_close_pending();
        let failed: Vec<(&str, String)> = every_read(&seeded.state)
            .into_iter()
            .filter_map(|(name, result)| result.err().map(|error| (name, error)))
            .collect();
        assert!(failed.is_empty(), "failed: {failed:?}");
    }
}
