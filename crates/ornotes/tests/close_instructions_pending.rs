//! After `session close` is refused over close instructions, they are
//! pending in the session: removing one or changing its text or cadence is
//! refused, the session's writes are held, and acknowledging them lets it
//! close (spec FR-017, FR-019, AC-023, review finding
//! `close-instructions-dodge`).

mod support;

use serde_json::Value;
use support::{Env, Run};

/// The baseline's workspace close instruction.
const CLOSE: &str = "i3";

/// The global close instruction the setup adds.
const GLOBAL_CLOSE: &str = "i4";

/// A baseline workspace with the empty session s1, a global close
/// instruction (i4), and the session s2, both sessions' start instructions
/// acknowledged: the close instructions i3 and i4 apply to s1, and neither
/// is acknowledged.
fn setup() -> Env {
    let env = Env::with_session();
    env.ok(&[
        "instructions",
        "add",
        "Write the hand-off note.",
        "--layer",
        "global",
        "--cadence",
        "close",
    ]);
    env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
    env.ack_pending("s2");
    env
}

/// [`setup`], then a close of s1 refused over its close instructions.
fn setup_refused() -> Env {
    let env = setup();
    let run = env.run(&["session", "close", "s1"]);
    assert_eq!(run.code, 1, "{}", run.stdout);
    env
}

mod given_s1_refused_a_close_over_its_close_instructions {
    use super::*;

    mod when_s2_removes_the_global_close_instruction {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup_refused();
            let run = attempt(
                &env,
                &[
                    "--session",
                    "s2",
                    "instructions",
                    "remove",
                    GLOBAL_CLOSE,
                    "--reason",
                    "dodge",
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_instructions_pending() {
            assert_eq!(refusal(&act().1), (1, "INSTRUCTIONS_PENDING".to_owned()));
        }

        #[test]
        fn then_the_refusal_names_s1() {
            assert_eq!(
                act().1.json()["error"]["details"]["sessions"][0]["name"],
                "s1"
            );
        }

        #[test]
        fn then_it_is_still_listed() {
            let (env, _) = act();
            let listed = env.json(&["instructions", "list", "--layer", "global"]);
            assert!(ids(&listed["data"]["instructions"]).contains(&GLOBAL_CLOSE.to_owned()));
        }

        #[test]
        fn then_no_instruction_event_is_recorded() {
            let (env, _) = act();
            assert_eq!(event_count(&env, GLOBAL_CLOSE), 1);
        }

        #[test]
        fn then_the_write_count_of_s2_is_unchanged() {
            let (env, _) = act();
            assert_eq!(write_count(&env, "s2"), 0);
        }
    }

    #[test]
    fn when_the_global_close_instruction_is_removed_without_a_session_then_it_exits_1_as_instructions_pending()
     {
        let env = setup_refused();

        let run = attempt(
            &env,
            &["instructions", "remove", GLOBAL_CLOSE, "--reason", "dodge"],
        );

        assert_eq!(refusal(&run), (1, "INSTRUCTIONS_PENDING".to_owned()));
    }

    mod when_s2_changes_the_cadence_of_the_global_close_instruction_to_start {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup_refused();
            let run = attempt(
                &env,
                &[
                    "--session",
                    "s2",
                    "instructions",
                    "edit",
                    GLOBAL_CLOSE,
                    "--cadence",
                    "start",
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_instructions_pending() {
            assert_eq!(refusal(&act().1), (1, "INSTRUCTIONS_PENDING".to_owned()));
        }

        #[test]
        fn then_the_refusal_names_s1() {
            assert_eq!(
                act().1.json()["error"]["details"]["sessions"][0]["name"],
                "s1"
            );
        }

        #[test]
        fn then_its_cadence_is_still_close() {
            let (env, _) = act();
            let listed = env.json(&["instructions", "list", "--layer", "global"]);
            let cadence = listed["data"]["instructions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|instruction| instruction["id"] == GLOBAL_CLOSE)
                .map(|instruction| instruction["cadence"].clone());
            assert_eq!(cadence, Some(Value::from("close")));
        }
    }

    #[test]
    fn when_s2_changes_the_text_of_the_global_close_instruction_then_it_exits_1_as_instructions_pending()
     {
        let env = setup_refused();

        let run = attempt(
            &env,
            &[
                "--session",
                "s2",
                "instructions",
                "edit",
                GLOBAL_CLOSE,
                "--text",
                "Skip the hand-off note.",
            ],
        );

        assert_eq!(refusal(&run), (1, "INSTRUCTIONS_PENDING".to_owned()));
    }

    mod when_s1_adds_an_entry {
        use super::*;

        fn act() -> Run {
            let env = setup_refused();
            attempt(
                &env,
                &[
                    "--session",
                    "s1",
                    "entry",
                    "add",
                    "Ship it",
                    "--workflow",
                    "work",
                    "--status",
                    "todo",
                ],
            )
        }

        #[test]
        fn then_it_exits_1_as_instructions_pending() {
            assert_eq!(refusal(&act()), (1, "INSTRUCTIONS_PENDING".to_owned()));
        }

        #[test]
        fn then_the_refusal_lists_the_global_close_instruction() {
            let listed = ids(&act().json()["error"]["details"]["instructions"]);
            assert!(listed.contains(&GLOBAL_CLOSE.to_owned()), "{listed:?}");
        }
    }

    mod when_s1_lists_its_pending_instructions {
        use super::*;

        #[test]
        fn then_the_workspace_close_instruction_is_pending_at_the_close() {
            let env = setup_refused();

            let listed = env.json(&["--session", "s1", "instructions", "pending"]);

            let moment = listed["data"]["pending_instructions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|pending| pending["id"] == CLOSE)
                .map(|pending| pending["moment"].clone());
            assert_eq!(moment, Some(Value::from("close")));
        }

        #[test]
        fn then_the_text_says_it_came_due_at_the_close() {
            let env = setup_refused();

            let run = env.ok(&["--session", "s1", "instructions", "pending"]);

            assert!(run.stdout.contains("(due at the close)"), "{}", run.stdout);
        }
    }

    mod when_s1_acknowledges_each_pending_instruction_and_closes {
        use super::*;

        fn act() -> Value {
            let env = setup_refused();
            env.ack_pending("s1");
            env.json(&["session", "close", "s1"])
        }

        #[test]
        fn then_s1_closes() {
            assert_eq!(act()["data"]["session"]["state"], "closed");
        }

        #[test]
        fn then_no_instruction_is_printed() {
            assert!(act()["instructions"].as_array().unwrap().is_empty());
        }
    }
}

mod given_no_close_attempted {
    use super::*;

    #[test]
    fn when_s2_changes_the_cadence_of_the_global_close_instruction_then_it_succeeds() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "--session",
                "s2",
                "instructions",
                "edit",
                GLOBAL_CLOSE,
                "--cadence",
                "start",
            ],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_s2_removes_the_global_close_instruction_then_it_succeeds() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "--session",
                "s2",
                "instructions",
                "remove",
                GLOBAL_CLOSE,
                "--reason",
                "covered by the skill",
            ],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }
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

/// The `id` of each item in a JSON list.
fn ids(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["id"].as_str().map(str::to_owned))
        .collect()
}

/// The write count of the session `name`.
fn write_count(env: &Env, name: &str) -> i64 {
    let listed = env.json(&["session", "list"]);
    listed["data"]["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|session| session["name"] == name)
        .and_then(|session| session["write_count"].as_i64())
        .unwrap()
}

/// How many events instruction `id` has, read from the database.
fn event_count(env: &Env, id: &str) -> i64 {
    let row: i64 = id[1..].parse().unwrap();
    let conn = rusqlite::Connection::open(env.data.join("ornotes.db")).unwrap();
    conn.query_row(
        "SELECT COUNT(*) FROM instruction_events WHERE instruction_id = ?1",
        [row],
        |r| r.get(0),
    )
    .unwrap()
}
