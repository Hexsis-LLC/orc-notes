//! The CLI sets the workspace's idle-after rule, marks stale sessions, keeps
//! one with a reason, and refuses starting or resuming a session while
//! another is stale (spec FR-029, FR-033, FR-041, AC-047).

mod support;

use orcnotes_core::clock;
use serde_json::Value;
use support::{Env, Run};

const FOUR_DAYS: i64 = 4 * 86_400;

/// The baseline with the sessions `old` and `fresh`, an idle-after rule of
/// 3d set in `old`, and `old` last active four days ago.
fn setup() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    for name in ["old", "fresh"] {
        env.ok(&["session", "start", name, "--harness", "claude-code"]);
        env.ack_pending(name);
    }
    env.ok(&["--session", "old", "workspace", "set", "--idle-after", "3d"]);
    age_session(&env, "old", FOUR_DAYS);
    env
}

mod given_a_workspace_with_a_session {
    use super::*;

    #[test]
    fn when_a_zero_rule_is_set_then_it_exits_1_as_invalid_input() {
        let env = Env::with_session();

        let run = attempt(
            &env,
            &["--session", "s1", "workspace", "set", "--idle-after", "0d"],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_a_rule_is_set_without_a_session_then_it_exits_1_as_session_required() {
        let env = Env::with_session();

        let run = attempt(&env, &["workspace", "set", "--idle-after", "3d"]);

        assert_eq!(refusal(&run), (1, "SESSION_REQUIRED".to_owned()));
    }

    #[test]
    fn when_neither_flag_is_given_then_it_exits_2_as_usage() {
        let env = Env::with_session();

        let run = attempt(&env, &["--session", "s1", "workspace", "set"]);

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_a_rule_is_set_and_cleared_at_once_then_it_exits_2_as_usage() {
        let env = Env::with_session();

        let run = attempt(
            &env,
            &[
                "--session",
                "s1",
                "workspace",
                "set",
                "--idle-after",
                "3d",
                "--clear-idle-after",
            ],
        );

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_a_rule_is_set_then_the_workspace_shows_it_as_a_duration() {
        let env = Env::with_session();
        env.write(&["workspace", "set", "--idle-after", "72h"]);

        let envelope = env.json(&["workspace", "show"]);

        assert_eq!(envelope["data"]["workspace"]["idle_after"], "3d");
    }

    #[test]
    fn when_the_workspace_is_shown_then_it_says_it_has_no_idle_after_rule() {
        let env = Env::with_session();

        let run = env.ok(&["workspace", "show"]);

        assert!(run.stdout.contains("no idle-after rule"));
    }
}

mod given_old_idle_past_a_three_day_rule {
    use super::*;

    mod when_a_new_session_starts {
        use super::*;

        fn act() -> (Run, Env) {
            let env = setup();
            let run = attempt(
                &env,
                &["session", "start", "new", "--harness", "claude-code"],
            );
            (run, env)
        }

        #[test]
        fn then_it_exits_1_as_stale_sessions() {
            assert_eq!(refusal(&act().0), (1, "STALE_SESSIONS".to_owned()));
        }

        #[test]
        fn then_the_refusal_lists_old() {
            assert_eq!(
                act().0.json()["error"]["details"]["sessions"][0]["name"],
                "old"
            );
        }

        #[test]
        fn then_the_refusal_leaves_out_fresh() {
            let sessions = act().0.json()["error"]["details"]["sessions"].clone();

            assert!(!names(&sessions).contains(&"fresh".to_owned()));
        }

        #[test]
        fn then_no_session_is_created() {
            let (_, env) = act();

            let all = env.json(&["session", "list", "--all"]);

            assert!(!names(&all["data"]["sessions"]).contains(&"new".to_owned()));
        }
    }

    #[test]
    fn when_a_new_session_starts_as_text_then_the_refusal_lists_old_by_name_and_idle_time() {
        let env = setup();

        let run = env.run(&["session", "start", "new", "--harness", "claude-code"]);

        assert!(
            run.stderr.contains("\n  sessions: old (idle 4d)\n"),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_fresh_is_resumed_then_it_exits_1_as_stale_sessions() {
        let env = setup();

        let run = attempt(
            &env,
            &["session", "resume", "fresh", "--harness", "claude-code"],
        );

        assert_eq!(refusal(&run), (1, "STALE_SESSIONS".to_owned()));
    }

    #[test]
    fn when_old_itself_is_resumed_then_it_succeeds() {
        let env = setup();

        let run = attempt(
            &env,
            &["session", "resume", "old", "--harness", "claude-code"],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_the_sessions_are_listed_as_json_then_old_is_stale() {
        let env = setup();

        let envelope = env.json(&["session", "list"]);

        assert_eq!(session(&envelope, "old")["stale"], true);
    }

    #[test]
    fn when_the_sessions_are_listed_as_json_then_fresh_isnt_stale() {
        let env = setup();

        let envelope = env.json(&["session", "list"]);

        assert_eq!(session(&envelope, "fresh")["stale"], false);
    }

    #[test]
    fn when_the_sessions_are_listed_then_olds_line_is_marked_stale() {
        let env = setup();

        let run = env.ok(&["session", "list"]);

        let old = run
            .stdout
            .lines()
            .find(|line| line.starts_with("old "))
            .unwrap();
        assert!(old.ends_with("  stale"), "{old}");
    }

    #[test]
    fn when_old_is_kept_with_a_reason_then_a_new_session_starts() {
        let env = setup();
        env.ok(&["session", "keep", "old", "--reason", "parked for review"]);

        let run = attempt(
            &env,
            &["session", "start", "new", "--harness", "claude-code"],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_old_is_kept_then_its_events_show_the_reason() {
        let env = setup();
        env.ok(&["session", "keep", "old", "--reason", "parked for review"]);

        let run = env.ok(&["session", "resume", "old", "--harness", "claude-code"]);

        assert!(run.stdout.contains("kept: parked for review"));
    }

    #[test]
    fn when_old_is_closed_then_a_new_session_starts() {
        let env = setup();
        env.ack_close("old");
        env.ok(&["session", "close", "old"]);

        let run = attempt(
            &env,
            &["session", "start", "new", "--harness", "claude-code"],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_old_is_kept_with_a_blank_reason_then_it_exits_1_as_invalid_input() {
        let env = setup();

        let run = attempt(&env, &["session", "keep", "old", "--reason", " "]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_fresh_is_kept_then_it_exits_1_as_no_change() {
        let env = setup();

        let run = attempt(&env, &["session", "keep", "fresh", "--reason", "why"]);

        assert_eq!(refusal(&run), (1, "NO_CHANGE".to_owned()));
    }

    #[test]
    fn when_the_same_rule_is_set_then_it_exits_1_as_no_change() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "--session",
                "fresh",
                "workspace",
                "set",
                "--idle-after",
                "3d",
            ],
        );

        assert_eq!(refusal(&run), (1, "NO_CHANGE".to_owned()));
    }

    #[test]
    fn when_the_rule_is_cleared_then_old_isnt_stale() {
        let env = setup();
        env.ok(&[
            "--session",
            "fresh",
            "workspace",
            "set",
            "--clear-idle-after",
        ]);

        let envelope = env.json(&["session", "list"]);

        assert_eq!(session(&envelope, "old")["stale"], false);
    }
}

mod given_a_closed_session {
    use super::*;

    #[test]
    fn when_it_is_kept_then_it_exits_1_as_session_closed() {
        let env = Env::with_session();
        env.ack_close("s1");
        env.ok(&["session", "close", "s1"]);

        let run = attempt(&env, &["session", "keep", "s1", "--reason", "why"]);

        assert_eq!(refusal(&run), (1, "SESSION_CLOSED".to_owned()));
    }
}

/// Sets the session `name`'s last activity to `seconds` ago.
fn age_session(env: &Env, name: &str, seconds: i64) {
    env.sql(&format!(
        "UPDATE sessions SET last_activity_at = '{}' WHERE name = '{name}'",
        clock::seconds_ago(seconds)
    ));
}

/// Runs a command with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// The exit code and the envelope's error code.
fn refusal(run: &Run) -> (i32, String) {
    (
        run.code,
        run.json()["error"]["code"]
            .as_str()
            .unwrap_or("")
            .to_owned(),
    )
}

/// The names in a JSON list of sessions.
fn names(sessions: &Value) -> Vec<String> {
    sessions
        .as_array()
        .unwrap()
        .iter()
        .map(|found| found["name"].as_str().unwrap().to_owned())
        .collect()
}

/// The session `name` of a `session list` envelope.
fn session(envelope: &Value, name: &str) -> Value {
    envelope["data"]["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["name"] == name)
        .unwrap()
        .clone()
}
