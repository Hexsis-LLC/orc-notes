//! The app reads a database the CLI hasn't migrated to schema 4 yet: schema
//! 4 only adds `entries.checked_at`, which no app read uses (see
//! `ornotes_core::read_only::OLDEST_READABLE`).

mod support;

use ornotes_desktop::commands::{self, FilterArgs, ScopeArgs};
use ornotes_desktop::state::AppState;
use serde_json::{Value, json};

/// The seeded workspace turned back into schema 3: schema 4's one column
/// dropped and the version set back.
fn at_schema_3() -> support::Seeded {
    let seeded = support::seeded();
    let conn = rusqlite::Connection::open(seeded.dir.path().join("ornotes.db")).unwrap();
    conn.execute_batch("ALTER TABLE entries DROP COLUMN checked_at; PRAGMA user_version = 3;")
        .unwrap();
    drop(conn);
    let state = AppState::new(seeded.dir.path());
    support::Seeded { state, ..seeded }
}

fn every_read(state: &AppState) -> Vec<(&'static str, Result<Value, String>)> {
    let run = |result: Result<Value, ornotes_desktop::error::CommandError>| {
        result.map_err(|error| format!("{} {}", error.code, error.message))
    };
    vec![
        ("workspaces", run(commands::workspaces(state))),
        ("waiting_on_you", run(commands::waiting_on_you(state))),
        ("workspace", run(commands::workspace(state, "ws"))),
        (
            "entries",
            run(commands::entries(state, "ws", &FilterArgs::default())),
        ),
        (
            "map",
            run(commands::map(state, "ws", &ScopeArgs::default())),
        ),
        ("entry", run(commands::entry(state, "ws", "e2"))),
        (
            "human_note",
            run(commands::human_note(state, "ws", "e1", Some(1))),
        ),
        ("history", run(commands::history(state, "ws", "e1"))),
        ("version", run(commands::version(state, "ws", "e1", 1))),
        ("compare", run(commands::compare(state, "ws", "e1", 1, 2))),
        ("activity", run(commands::activity(state, "ws", None, None))),
        (
            "session_log",
            run(commands::session_log(state, "ws", "s1", None)),
        ),
        (
            "machine_instructions",
            run(commands::machine_instructions(state)),
        ),
        (
            "workspace_instructions",
            run(commands::workspace_instructions(state, "ws")),
        ),
        (
            "resolve_reference",
            run(commands::resolve_reference(state, "ornotes://ws/entry/e1")),
        ),
    ]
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
