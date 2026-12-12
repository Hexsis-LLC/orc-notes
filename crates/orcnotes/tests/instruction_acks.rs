//! Acknowledging due instructions with `orcnotes instructions ack`: one or
//! several IDs in one call, each named, with one shared note; a call naming
//! any instruction that isn't pending is refused as a whole and records
//! nothing (issue #31's acceptance, retro-findings FR-045, AC-012).

mod support;

use serde_json::Value;
use support::{Env, Run};

/// The baseline's start instruction.
const START: &str = "i1";

/// The baseline's close instruction.
const CLOSE: &str = "i2";

const ADD: &[&str] = &[
    "entry",
    "add",
    "Ship it",
    "--workflow",
    "work",
    "--status",
    "todo",
];

/// A baseline workspace with the session s1 just started, so its start
/// instruction is pending.
fn started() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env
}

mod given_a_baseline_workspace {
    use super::*;

    mod when_a_session_starts_in_text_mode {
        use super::*;

        fn act() -> Run {
            let env = Env::new();
            env.ok(&["init"]);
            env.ok(&["session", "start", "s1", "--harness", "claude-code"])
        }

        #[test]
        fn then_it_prints_the_start_instruction() {
            assert!(act().stdout.contains(&format!("({START})")));
        }

        #[test]
        fn then_it_says_how_to_acknowledge_each_instruction() {
            assert!(
                act()
                    .stdout
                    .contains("orcnotes instructions ack <id> --session s1")
            );
        }
    }
}

mod given_a_session_with_its_start_instruction_pending {
    use super::*;

    mod when_an_entry_is_added {
        use super::*;

        fn act() -> (Env, Value) {
            let env = started();
            let mut args = vec!["--json", "--session", "s1"];
            args.extend_from_slice(ADD);
            let envelope = env.run(&args).json();
            (env, envelope)
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(act().1["error"]["code"], "INSTRUCTIONS_PENDING");
        }

        #[test]
        fn then_the_refusal_lists_the_start_instruction() {
            assert_eq!(act().1["error"]["details"]["instructions"][0]["id"], START);
        }

        #[test]
        fn then_no_entry_is_added() {
            let (env, _) = act();
            let listed = env.json(&["entry", "list", "--all"]);
            assert!(listed["data"]["entries"].as_array().unwrap().is_empty());
        }

        #[test]
        fn then_the_write_count_is_unchanged() {
            let (env, _) = act();
            assert_eq!(write_count(&env), 0);
        }
    }

    #[test]
    fn when_entries_are_listed_then_the_read_succeeds() {
        let env = started();

        assert_eq!(env.run(&["entry", "list"]).code, 0);
    }

    #[test]
    fn when_a_workspace_instruction_is_added_then_it_is_refused_as_instructions_pending() {
        let env = started();

        let envelope = env
            .run(&[
                "--json",
                "--session",
                "s1",
                "instructions",
                "add",
                "x",
                "--layer",
                "workspace",
                "--cadence",
                "start",
            ])
            .json();

        assert_eq!(envelope["error"]["code"], "INSTRUCTIONS_PENDING");
    }

    #[test]
    fn when_the_pending_instructions_are_listed_then_they_include_the_start_instruction() {
        let env = started();

        let listed = env.json(&["--session", "s1", "instructions", "pending"]);

        assert_eq!(listed["data"]["pending_instructions"][0]["id"], START);
    }

    #[test]
    fn when_the_pending_instructions_are_listed_without_a_session_then_it_is_refused_as_session_required()
     {
        let env = started();

        let envelope = env.json(&["instructions", "pending"]);

        assert_eq!(envelope["error"]["code"], "SESSION_REQUIRED");
    }

    mod when_the_start_instruction_is_acknowledged_with_a_note {
        use super::*;

        fn act() -> (Env, Value) {
            let env = started();
            let envelope = env.json(&[
                "--session",
                "s1",
                "instructions",
                "ack",
                START,
                "--note",
                "done",
            ]);
            (env, envelope)
        }

        #[test]
        fn then_it_succeeds() {
            assert_eq!(act().1["ok"], true);
        }

        #[test]
        fn then_the_acknowledgement_keeps_the_note() {
            assert_eq!(act().1["data"]["acknowledgement"]["note"], "done");
        }

        #[test]
        fn then_the_write_count_is_unchanged() {
            let (env, _) = act();
            assert_eq!(write_count(&env), 0);
        }

        #[test]
        fn then_the_next_entry_add_succeeds() {
            let (env, _) = act();
            let mut args = vec!["--session", "s1"];
            args.extend_from_slice(ADD);
            assert_eq!(env.run(&args).code, 0);
        }
    }

    #[test]
    fn when_an_instruction_that_isnt_pending_is_acknowledged_then_it_is_refused_as_not_pending() {
        let env = started();

        let envelope = env.json(&["--session", "s1", "instructions", "ack", CLOSE]);

        assert_eq!(envelope["error"]["code"], "INSTRUCTION_NOT_PENDING");
    }

    #[test]
    fn when_an_acknowledgement_has_a_blank_note_then_it_is_refused_as_invalid_input() {
        let env = started();

        let envelope = env.json(&[
            "--session",
            "s1",
            "instructions",
            "ack",
            START,
            "--note",
            " ",
        ]);

        assert_eq!(envelope["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_the_session_resumes_then_its_resume_lists_the_pending_start_instruction() {
        let env = started();

        let resumed = env.json(&["session", "resume", "s1", "--harness", "claude-code"]);

        assert_eq!(resumed["data"]["pending_instructions"][0]["id"], START);
    }

    #[test]
    fn when_the_session_resumes_in_text_mode_then_it_prints_a_pending_instructions_section() {
        let env = started();

        let text = env
            .ok(&["session", "resume", "s1", "--harness", "claude-code"])
            .stdout;

        assert!(
            text.contains("Pending instructions:\n  [workspace, start]"),
            "{text}"
        );
    }
}

mod given_a_session_and_an_every_2_instruction {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&[
            "instructions",
            "add",
            "Every second write.",
            "--layer",
            "global",
            "--cadence",
            "every:2",
        ]);
        env
    }

    mod when_the_second_write_succeeds {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            env.write(&["log", "add", "first"]);
            env.write(&["log", "add", "second"]);
            let pending = env.json(&["--session", "s1", "instructions", "pending"]);
            (env, pending)
        }

        #[test]
        fn then_the_every_2_instruction_is_pending() {
            let (_, pending) = act();
            assert_eq!(
                pending["data"]["pending_instructions"][0]["text"],
                "Every second write."
            );
        }

        #[test]
        fn then_the_third_write_is_refused_as_instructions_pending() {
            let (env, _) = act();
            let envelope = env
                .run(&["--json", "--session", "s1", "log", "add", "third"])
                .json();
            assert_eq!(envelope["error"]["code"], "INSTRUCTIONS_PENDING");
        }
    }
}

mod given_a_closed_session_with_a_start_instruction {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        // Closed directly, so this scenario doesn't depend on what closing asks.
        env.sql("UPDATE sessions SET closed_at = '2026-11-29T00:00:00.000Z' WHERE name = 's1'");
        env
    }

    mod when_it_is_reopened {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let reopened = env.json(&["session", "reopen", "s1", "--reason", "More to do"]);
            (env, reopened)
        }

        #[test]
        fn then_it_prints_the_start_instruction() {
            assert_eq!(act().1["instructions"][0]["id"], START);
        }

        #[test]
        fn then_the_start_instruction_is_pending() {
            let (env, _) = act();
            let pending = env.json(&["--session", "s1", "instructions", "pending"]);
            assert_eq!(pending["data"]["pending_instructions"][0]["id"], START);
        }
    }
}

mod given_an_empty_session_and_a_close_instruction {
    use super::*;

    mod when_it_is_closed {
        use super::*;

        fn act() -> (Env, Value) {
            let env = Env::with_session();
            let envelope = env.json(&["session", "close", "s1"]);
            (env, envelope)
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(act().1["error"]["code"], "INSTRUCTIONS_PENDING");
        }

        #[test]
        fn then_the_refusal_lists_the_close_instruction() {
            assert_eq!(act().1["error"]["details"]["instructions"][0]["id"], CLOSE);
        }

        #[test]
        fn then_it_prints_the_close_instruction() {
            assert_eq!(act().1["instructions"][0]["id"], CLOSE);
        }

        #[test]
        fn then_the_session_stays_open() {
            let (env, _) = act();
            let listed = env.json(&["session", "list"]);
            assert_eq!(listed["data"]["sessions"][0]["state"], "open");
        }
    }

    mod when_the_close_instruction_is_acknowledged_before_any_close {
        use super::*;

        fn act() -> Run {
            let env = Env::with_session();
            env.run(&["--json", "--session", "s1", "instructions", "ack", CLOSE])
        }

        #[test]
        fn then_it_exits_1_as_not_pending() {
            let run = act();
            assert_eq!(
                (run.code, run.json()["error"]["code"].clone()),
                (1, "INSTRUCTION_NOT_PENDING".into())
            );
        }

        #[test]
        fn then_the_refusal_says_to_close_the_session_first() {
            let refused = act().json();
            let message = refused["error"]["message"].as_str().unwrap();
            assert!(
                message.contains("run `orcnotes session close s1` first"),
                "{message}"
            );
        }
    }

    mod when_a_close_is_refused_over_it_then_it_is_acknowledged_and_the_session_closed {
        use super::*;

        fn act() -> Value {
            let env = Env::with_session();
            assert_eq!(env.run(&["session", "close", "s1"]).code, 1);
            env.ok(&["--session", "s1", "instructions", "ack", CLOSE]);
            env.json(&["session", "close", "s1"])
        }

        #[test]
        fn then_the_session_closes() {
            assert_eq!(act()["data"]["session"]["state"], "closed");
        }

        #[test]
        fn then_no_instruction_is_printed() {
            assert!(act()["instructions"].as_array().unwrap().is_empty());
        }
    }
}

mod given_a_session_with_an_unfinished_entry_and_its_close_instruction_acknowledged {
    use super::*;

    #[test]
    fn when_it_is_closed_in_text_mode_then_the_refusal_prints_no_close_instruction() {
        let env = Env::with_session();
        env.ack_close("s1");
        env.write(ADD);

        let run = env.run(&["session", "close", "s1"]);

        assert!(!run.stdout.contains("Instructions due:"), "{}", run.stdout);
    }
}

mod given_a_session_with_an_unfinished_entry_and_its_close_instruction_unacknowledged {
    use super::*;

    #[test]
    fn when_it_is_closed_in_text_mode_then_the_refusal_prints_the_close_instruction() {
        let env = Env::with_session();
        env.write(ADD);

        let run = env.run(&["session", "close", "s1"]);

        assert!(run.stdout.contains(&format!("({CLOSE})")), "{}", run.stdout);
    }

    #[test]
    fn when_it_is_closed_in_text_mode_then_the_refusal_doesnt_say_to_acknowledge_the_close_instruction()
     {
        let env = Env::with_session();
        env.write(ADD);

        let run = env.run(&["session", "close", "s1"]);

        assert!(!run.stdout.contains("instructions ack"), "{}", run.stdout);
    }

    #[test]
    fn when_the_close_instruction_is_acknowledged_after_a_close_refused_as_not_empty_then_it_exits_1_as_not_pending()
     {
        let env = Env::with_session();
        env.write(ADD);
        env.run(&["session", "close", "s1"]);

        let refused = env.json(&["--session", "s1", "instructions", "ack", CLOSE]);

        assert_eq!(refused["error"]["code"], "INSTRUCTION_NOT_PENDING");
    }

    mod when_it_is_emptied_after_a_close_refused_as_not_empty_and_closed_again {
        use super::*;

        fn act() -> (Env, Value) {
            let env = Env::with_session();
            env.write(&[
                "entry",
                "add",
                "Ship it",
                "--workflow",
                "work",
                "--status",
                "doing",
            ]);
            env.run(&["session", "close", "s1"]);
            env.write(&["entry", "status", "e1", "done"]);
            let refused = env.json(&["session", "close", "s1"]);
            (env, refused)
        }

        #[test]
        fn then_it_is_refused_over_the_close_instruction() {
            let (_, refused) = act();
            assert_eq!(refused["error"]["details"]["instructions"][0]["id"], CLOSE);
        }

        #[test]
        fn then_acknowledging_the_close_instruction_lets_the_next_close_succeed() {
            let (env, _) = act();
            env.ok(&["--session", "s1", "instructions", "ack", CLOSE]);
            let closed = env.json(&["session", "close", "s1"]);
            assert_eq!(closed["data"]["session"]["state"], "closed");
        }
    }
}

/// A baseline workspace with a second start instruction and the session s1
/// just started, so both start instructions are pending.
fn started_with_two_pending() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    env.ok(&[
        "instructions",
        "add",
        "Read the plan.",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env
}

/// The second start instruction [`started_with_two_pending`] adds.
const SECOND_START: &str = "i3";

mod given_a_session_with_two_start_instructions_pending {
    use super::*;

    mod when_both_are_acknowledged_at_once_with_a_note {
        use super::*;

        fn act() -> (Env, Value) {
            let env = started_with_two_pending();
            let envelope = env.json(&[
                "--session",
                "s1",
                "instructions",
                "ack",
                START,
                SECOND_START,
                "--note",
                "x",
            ]);
            (env, envelope)
        }

        #[test]
        fn then_it_records_one_acknowledgement_per_instruction() {
            let ids: Vec<Value> = act().1["data"]["acknowledgements"]
                .as_array()
                .unwrap()
                .iter()
                .map(|ack| ack["instruction"]["id"].clone())
                .collect();
            assert_eq!(ids, [START, SECOND_START]);
        }

        #[test]
        fn then_each_acknowledgement_keeps_the_note() {
            let (_, envelope) = act();
            let acks = envelope["data"]["acknowledgements"].as_array().unwrap();
            assert!(acks.iter().all(|ack| ack["note"] == "x"));
        }

        #[test]
        fn then_the_single_acknowledgement_field_is_null() {
            assert!(act().1["data"]["acknowledgement"].is_null());
        }

        #[test]
        fn then_nothing_is_pending() {
            let (env, _) = act();
            let pending = env.json(&["--session", "s1", "instructions", "pending"]);
            assert!(
                pending["data"]["pending_instructions"]
                    .as_array()
                    .unwrap()
                    .is_empty()
            );
        }
    }

    mod when_one_of_them_and_an_instruction_that_isnt_pending_are_acknowledged {
        use super::*;

        fn act() -> (Env, Value) {
            let env = started_with_two_pending();
            let envelope = env.json(&["--session", "s1", "instructions", "ack", START, CLOSE]);
            (env, envelope)
        }

        #[test]
        fn then_it_is_refused_as_not_pending() {
            assert_eq!(act().1["error"]["code"], "INSTRUCTION_NOT_PENDING");
        }

        #[test]
        fn then_the_refusal_names_the_instruction_that_isnt_pending() {
            assert_eq!(
                act().1["error"]["details"]["not_pending"],
                serde_json::json!([CLOSE])
            );
        }

        #[test]
        fn then_the_named_pending_instruction_stays_pending() {
            let (env, _) = act();
            let pending = env.json(&["--session", "s1", "instructions", "pending"]);
            let ids: Vec<&Value> = pending["data"]["pending_instructions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|pending| &pending["id"])
                .collect();
            assert!(ids.contains(&&Value::from(START)));
        }
    }

    #[test]
    fn when_one_of_them_is_named_twice_then_it_is_refused_as_invalid_input() {
        let env = started_with_two_pending();

        let envelope = env.json(&["--session", "s1", "instructions", "ack", START, START]);

        assert_eq!(envelope["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_one_is_acknowledged_in_text_mode_then_it_says_the_other_is_still_pending() {
        let env = started_with_two_pending();

        let run = env.ok(&["--session", "s1", "instructions", "ack", START]);

        assert!(
            run.stdout
                .contains(&format!("Still pending: {SECOND_START}.")),
            "{}",
            run.stdout
        );
    }
}

fn write_count(env: &Env) -> i64 {
    let listed = env.json(&["session", "list"]);
    listed["data"]["sessions"][0]["write_count"]
        .as_i64()
        .unwrap()
}
