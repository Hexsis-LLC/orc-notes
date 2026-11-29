mod support;

use serde_json::Value;
use support::{Env, noted};

/// Sessions a and b; e1 in session a holds the fog item f1.
fn setup() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    env.ok(&["session", "start", "a", "--harness", "claude-code"]);
    env.ok(&["session", "start", "b", "--harness", "codex"]);
    env.ack_pending("a");
    env.ack_pending("b");
    env.ok(&[
        "--session",
        "a",
        "entry",
        "add",
        "Ship",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env.ok(&["--session", "a", "fog", "add", "Unknown", "--entry", "e1"]);
    env
}

/// Runs a command with `--json` as session b.
fn as_b(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--session", "b"];
    all.extend_from_slice(args);
    env.run(&all).json()
}

mod given_an_entry_of_session_a {
    use super::*;

    mod when_session_b_moves_its_status {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let envelope = as_b(&env, &["entry", "status", "e1", "doing"]);
            (env, envelope)
        }

        #[test]
        fn then_it_is_refused_as_not_in_the_acting_session() {
            assert_eq!(act().1["error"]["code"], "NOT_IN_ACTING_SESSION");
        }

        #[test]
        fn then_the_refusal_names_session_a() {
            assert_eq!(act().1["error"]["details"]["session"], "a");
        }

        #[test]
        fn then_the_entry_keeps_its_status_and_version() {
            let (env, _) = act();
            let entry = env.json(&["entry", "show", "e1"])["data"]["entry"].clone();
            assert_eq!(
                (entry["status"].clone(), entry["version"].clone()),
                ("todo".into(), 1.into())
            );
        }
    }

    #[test]
    fn when_session_b_sets_its_human_note_then_it_is_refused_as_not_in_the_acting_session() {
        let env = setup();

        let envelope = as_b(
            &env,
            &[
                "entry",
                "human-note",
                "set",
                "e1",
                "--text",
                &noted("Read me"),
            ],
        );

        assert_eq!(envelope["error"]["code"], "NOT_IN_ACTING_SESSION");
    }

    #[test]
    fn when_session_b_moves_it_without_a_reason_then_it_is_a_usage_error() {
        let env = setup();

        let run = env.run(&["--session", "b", "entry", "move", "e1", "--to-session", "b"]);

        assert_eq!(run.code, 2);
    }

    mod when_session_b_takes_it_over {
        use super::*;

        fn act() -> Env {
            let env = setup();
            as_b(
                &env,
                &[
                    "entry",
                    "move",
                    "e1",
                    "--to-session",
                    "b",
                    "--reason",
                    "taking over",
                ],
            );
            env
        }

        #[test]
        fn then_it_belongs_to_session_b() {
            assert_eq!(
                act().json(&["entry", "show", "e1"])["data"]["entry"]["session"],
                "b"
            );
        }

        #[test]
        fn then_its_fog_moves_to_session_b() {
            assert_eq!(
                act().json(&["fog", "list"])["data"]["fog"][0]["session"],
                "b"
            );
        }

        #[test]
        fn then_session_b_can_move_its_status() {
            let env = act();
            let envelope = as_b(&env, &["entry", "status", "e1", "doing"]);
            assert_eq!(envelope["data"]["entry"]["status"], "doing");
        }
    }

    #[test]
    fn when_session_b_moves_it_with_a_blank_reason_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let envelope = as_b(
            &env,
            &["entry", "move", "e1", "--to-session", "b", "--reason", " "],
        );

        assert_eq!(envelope["error"]["code"], "INVALID_INPUT");
    }
}

mod given_a_fog_item_of_session_a {
    use super::*;

    #[test]
    fn when_session_b_retitles_it_then_it_is_refused_as_not_in_the_acting_session() {
        let env = setup();

        let envelope = as_b(&env, &["fog", "edit", "f1", "--title", "Mine"]);

        assert_eq!(envelope["error"]["code"], "NOT_IN_ACTING_SESSION");
    }
    #[test]
    fn when_session_b_dismisses_it_then_it_is_refused_as_not_in_the_acting_session() {
        let env = setup();

        let envelope = as_b(&env, &["fog", "dismiss", "f1", "--reason", "not ours"]);

        assert_eq!(envelope["error"]["code"], "NOT_IN_ACTING_SESSION");
    }
}
