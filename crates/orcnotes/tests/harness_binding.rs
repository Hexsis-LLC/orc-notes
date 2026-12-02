//! The harness-session binding (retro-findings FR-093): `session start` and
//! `session resume` record which session the harness conversation named by
//! `ORCNOTES_HARNESS_SESSION` runs, a later one replaces it, and no write's
//! session ever comes from it.

mod support;

use serde_json::json;
use support::Env;

const CONVERSATION: &str = "conversation-1";

/// The bindings, as `(harness session ID, Orc Notes session name)`.
fn bindings(env: &Env) -> Vec<(String, String)> {
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT b.harness_session_id, s.name FROM harness_sessions b
               JOIN sessions s ON s.id = b.session_id ORDER BY b.harness_session_id",
        )
        .unwrap();
    stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn with_conversation(env: &Env, args: &[&str]) -> support::Run {
    env.run_with(
        &env.repo,
        args,
        &[("ORCNOTES_HARNESS_SESSION", CONVERSATION)],
    )
}

fn initialised() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    env
}

mod given_a_harness_conversation {
    use super::*;

    #[test]
    fn when_a_session_starts_in_it_then_the_conversation_is_bound_to_that_session() {
        let env = initialised();
        with_conversation(
            &env,
            &["session", "start", "s1", "--harness", "claude-code"],
        );
        assert_eq!(
            bindings(&env),
            vec![(CONVERSATION.to_owned(), "s1".to_owned())]
        );
    }

    #[test]
    fn when_another_session_is_resumed_in_it_then_the_binding_is_replaced() {
        let env = initialised();
        with_conversation(
            &env,
            &["session", "start", "s1", "--harness", "claude-code"],
        );
        env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        with_conversation(&env, &["session", "resume", "s2"]);
        assert_eq!(
            bindings(&env),
            vec![(CONVERSATION.to_owned(), "s2".to_owned())]
        );
    }

    #[test]
    fn when_a_write_names_no_session_then_it_is_still_refused_as_session_required() {
        let env = initialised();
        with_conversation(
            &env,
            &["session", "start", "s1", "--harness", "claude-code"],
        );
        env.ack_pending("s1");
        let run = with_conversation(&env, &["--json", "log", "add", "A line."]);
        assert_eq!(run.json()["error"]["code"], json!("SESSION_REQUIRED"));
    }
}

mod given_no_harness_conversation {
    use super::*;

    #[test]
    fn when_a_session_starts_then_nothing_is_bound() {
        let env = initialised();
        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        assert_eq!(bindings(&env), Vec::new());
    }
}
