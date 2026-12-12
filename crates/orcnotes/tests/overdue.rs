//! The CLI lists overdue entries, refuses the session's other writes with
//! `ENTRIES_OVERDUE` until each is moved or touched, and touches an entry
//! with a note (spec FR-039, FR-040, AC-046, NFR-002).

mod support;

use orcnotes_core::clock;
use serde_json::Value;
use support::{Env, Run};

const TWO_DAYS: i64 = 2 * 86_400;

/// Session s1 with `doing` of `work` checked within 1d, e1 "ship" in
/// `doing` last changed two days ago, and e2 "other" in `todo`, which has no
/// rule; session s2 is open and holds nothing.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "workflow",
        "status",
        "set",
        "work",
        "doing",
        "--check-within",
        "1d",
    ]);
    env.write(&[
        "entry",
        "add",
        "ship",
        "--workflow",
        "work",
        "--status",
        "doing",
    ]);
    env.write(&[
        "entry",
        "add",
        "other",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env.ok(&["session", "start", "s2", "--harness", "codex"]);
    env.ack_pending("s2");
    age_entry(&env, 1, TWO_DAYS);
    env
}

mod given_e1_overdue_in_s1 {
    use super::*;

    #[test]
    fn when_s2_renames_the_workflow_and_back_then_a_write_in_s1_is_still_refused_as_entries_overdue()
     {
        let env = setup();
        env.ok(&["--session", "s2", "workflow", "rename", "work", "work2"]);
        env.ok(&["--session", "s2", "workflow", "rename", "work2", "work"]);

        let run = attempt(&env, "s1", &["entry", "edit", "e2", "--title", "renamed"]);

        assert_eq!(refusal(&run), (1, "ENTRIES_OVERDUE".to_owned()));
    }

    mod when_s1_writes_something_else {
        use super::*;

        fn message() -> String {
            let env = setup();
            let run = attempt(&env, "s1", &["entry", "edit", "e2", "--title", "renamed"]);
            run.json()["error"]["message"].as_str().unwrap().to_owned()
        }

        #[test]
        fn then_the_refusal_names_entry_next_for_an_entry_with_no_next_step_or_one_that_drifts() {
            assert!(message().contains(
                "`orcnotes entry next <entry> --next-step <text> --next-by <owner> --session s1`"
            ));
        }

        #[test]
        fn then_the_refusal_names_the_session_in_its_touch_command() {
            assert!(
                message().contains("`orcnotes entry touch <entry> --note <text> --session s1`")
            );
        }
    }

    mod when_the_overdue_entries_are_listed_as_json {
        use super::*;

        fn act() -> Vec<Value> {
            let env = setup();
            let envelope = env.json(&["entry", "list", "--overdue"]);
            envelope["data"]["entries"].as_array().unwrap().clone()
        }

        #[test]
        fn then_e1_is_listed() {
            assert!(ids(&act()).contains(&"e1".to_owned()));
        }

        #[test]
        fn then_e2_is_left_out() {
            assert!(!ids(&act()).contains(&"e2".to_owned()));
        }

        #[test]
        fn then_e1_is_overdue_by_about_a_day_in_seconds() {
            let overdue_by = act()[0]["overdue_by"].as_i64().unwrap();

            assert!((86_400..87_000).contains(&overdue_by), "{overdue_by}");
        }

        #[test]
        fn then_e1_carries_the_rule_of_doing() {
            assert_eq!(act()[0]["check_within"], "1d");
        }
    }

    #[test]
    fn when_the_overdue_entries_are_listed_then_e1_shows_how_long_it_is_overdue() {
        let env = setup();

        let run = env.ok(&["entry", "list", "--overdue"]);

        assert!(run.stdout.contains("overdue by 1d (check within 1d)"));
    }

    #[test]
    fn when_the_overdue_entries_of_s2_are_listed_then_e1_is_left_out() {
        let env = setup();

        let envelope = env.json(&["--session", "s2", "entry", "list", "--overdue"]);

        assert!(!ids(envelope["data"]["entries"].as_array().unwrap()).contains(&"e1".to_owned()));
    }

    mod when_e2_is_edited_in_s1 {
        use super::*;

        /// The refused run, the environment, and s1's write count before it.
        fn act() -> (Run, Env, i64) {
            let env = setup();
            let before = write_count(&env, "s1");
            let run = attempt(&env, "s1", &["entry", "edit", "e2", "--title", "renamed"]);
            (run, env, before)
        }

        #[test]
        fn then_it_exits_1_as_entries_overdue() {
            assert_eq!(refusal(&act().0), (1, "ENTRIES_OVERDUE".to_owned()));
        }

        #[test]
        fn then_the_refusal_lists_e1() {
            assert_eq!(act().0.json()["error"]["details"]["entries"][0]["id"], "e1");
        }

        #[test]
        fn then_e2_keeps_its_version() {
            let (_, env, _) = act();

            assert_eq!(version_of(&env, "e2"), 1);
        }

        #[test]
        fn then_s1s_write_count_is_unchanged() {
            let (_, env, before) = act();

            assert_eq!(write_count(&env, "s1"), before);
        }
    }

    #[test]
    fn when_a_workspace_instruction_is_added_in_s1_then_it_exits_1_as_entries_overdue() {
        let env = setup();

        let run = attempt(
            &env,
            "s1",
            &[
                "instructions",
                "add",
                "Check the map.",
                "--layer",
                "workspace",
                "--cadence",
                "start",
            ],
        );

        assert_eq!(refusal(&run), (1, "ENTRIES_OVERDUE".to_owned()));
    }

    #[test]
    fn when_e2_is_touched_then_it_exits_1_as_entries_overdue() {
        let env = setup();

        let run = attempt(&env, "s1", &["entry", "touch", "e2", "--note", "fine"]);

        assert_eq!(refusal(&run), (1, "ENTRIES_OVERDUE".to_owned()));
    }

    #[test]
    fn when_a_write_runs_in_s2_then_it_succeeds() {
        let env = setup();

        let run = attempt(
            &env,
            "s2",
            &[
                "entry",
                "add",
                "new",
                "--workflow",
                "work",
                "--status",
                "todo",
            ],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_e1_is_moved_to_waiting_then_it_succeeds() {
        let env = setup();

        let run = attempt(&env, "s1", &["entry", "status", "e1", "waiting"]);

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_e1_is_moved_to_another_workflow_then_it_succeeds() {
        let env = setup();

        let run = attempt(
            &env,
            "s1",
            &["entry", "workflow", "e1", "check", "--status", "doing"],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_e1_is_moved_to_s2_then_it_succeeds() {
        let env = setup();

        let run = attempt(
            &env,
            "s1",
            &[
                "entry",
                "move",
                "e1",
                "--to-session",
                "s2",
                "--reason",
                "s2 owns it",
            ],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_e1_is_touched_with_a_blank_note_then_it_exits_1_as_invalid_input() {
        let env = setup();

        let run = attempt(&env, "s1", &["entry", "touch", "e1", "--note", " "]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    mod when_e1_is_touched_with_a_note {
        use super::*;

        fn act() -> Env {
            let env = setup();
            env.write(&["entry", "touch", "e1", "--note", "still going"]);
            env
        }

        #[test]
        fn then_it_is_no_longer_overdue() {
            let env = act();

            let envelope = env.json(&["entry", "list", "--overdue"]);

            assert!(
                !ids(envelope["data"]["entries"].as_array().unwrap()).contains(&"e1".to_owned())
            );
        }

        #[test]
        fn then_its_history_shows_the_note() {
            let env = act();

            let run = env.ok(&["entry", "history", "e1"]);

            assert!(run.stdout.contains("touched  (reason: still going)"));
        }

        #[test]
        fn then_its_latest_version_names_the_changed_field_touched() {
            let env = act();

            let envelope = env.json(&["entry", "history", "e1"]);

            let versions = envelope["data"]["versions"].as_array().unwrap();
            assert_eq!(
                versions.last().unwrap()["changed"],
                serde_json::json!(["touched"])
            );
        }

        #[test]
        fn then_s1_can_write_again() {
            let env = act();

            let run = attempt(&env, "s1", &["entry", "edit", "e2", "--title", "renamed"]);

            assert_eq!(run.code, 0, "{}", run.stdout);
        }
    }
}

mod given_e1_overdue_and_a_start_instruction_pending_in_s1 {
    use super::*;

    fn setup_pending() -> Env {
        let env = setup();
        env.ok(&["session", "resume", "s1", "--harness", "claude-code"]);
        env
    }

    #[test]
    fn when_e2_is_edited_then_it_exits_1_as_instructions_pending_first() {
        let env = setup_pending();

        let run = attempt(&env, "s1", &["entry", "edit", "e2", "--title", "renamed"]);

        assert_eq!(refusal(&run), (1, "INSTRUCTIONS_PENDING".to_owned()));
    }

    #[test]
    fn when_the_instruction_is_acknowledged_then_it_succeeds() {
        let env = setup_pending();

        let run = attempt(&env, "s1", &["instructions", "ack", "i1"]);

        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}

// An entry that went overdue after a checkpoint opened has no item, so the
// checkpoint hold must not refuse the write that resolves it (ADR 0006).
mod given_a_checkpoint_open_in_s1_and_e1_overdue_with_no_item_about_it {
    use super::*;

    /// Session s1 with `doing` of `work` checked within 1d and e1 "ship" in
    /// `doing`; `checkpoint run` opens a checkpoint, whose only item is the
    /// friction question, then e1 is made overdue.
    fn setup_open_checkpoint() -> Env {
        let env = Env::with_session();
        env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "doing",
            "--check-within",
            "1d",
        ]);
        env.write(&[
            "entry",
            "add",
            "ship",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env.ok(&["checkpoint", "run", "--session", "s1"]);
        age_entry(&env, 1, TWO_DAYS);
        env
    }

    #[test]
    fn when_e1_is_given_a_next_step_with_entry_next_then_it_succeeds() {
        let env = setup_open_checkpoint();

        let run = attempt(
            &env,
            "s1",
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Ship it today",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}

mod given_a_finished_entry_in_s1 {
    use super::*;

    #[test]
    fn when_it_is_touched_then_it_exits_1_as_invalid_input() {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "ship",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "status", "e1", "done"]);

        let run = attempt(
            &env,
            "s1",
            &["entry", "touch", "e1", "--note", "still done"],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }
}

/// Sets entry `number`'s latest change, and when it was last checked, to
/// `seconds` ago.
fn age_entry(env: &Env, number: i64, seconds: i64) {
    let ago = clock::seconds_ago(seconds);
    env.sql(&format!(
        "UPDATE entries SET updated_at = '{ago}', checked_at = '{ago}' WHERE number = {number}"
    ));
}

/// Runs a command in `session` with `--json`, whatever its outcome.
fn attempt(env: &Env, session: &str, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", session];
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

/// The IDs of listed entries.
fn ids(entries: &[Value]) -> Vec<String> {
    entries
        .iter()
        .map(|entry| entry["id"].as_str().unwrap().to_owned())
        .collect()
}

/// An entry's latest version.
fn version_of(env: &Env, id: &str) -> i64 {
    env.json(&["entry", "show", id])["data"]["entry"]["version"]
        .as_i64()
        .unwrap()
}

/// A session's write count.
fn write_count(env: &Env, session: &str) -> i64 {
    env.json(&["session", "list"])["data"]["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["name"] == session)
        .unwrap()["write_count"]
        .as_i64()
        .unwrap()
}
