//! A configuration write that would change nothing is refused with
//! `NO_CHANGE`, and is neither counted nor versioned (spec FR-029, AC-037).
//! An entry or fog write that would change nothing is a harmless repeat
//! instead, which `repeat_writes.rs` tests (issue #141).

mod support;

use serde_json::Value;
use support::{Env, noted};

/// The session s1 holding e1 "Ship it" in `work`/`todo` with the body
/// "Notes." and the human note "For you.", and the fog item f1 "Which API?"
/// on e1.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Ship it",
        "--workflow",
        "work",
        "--status",
        "todo",
        "--body",
        "Notes.",
        "--human-note",
        &noted("For you."),
    ]);
    env.write(&["fog", "add", "Which API?", "--entry", "e1"]);
    env
}

mod given_a_workspace_instruction {
    use super::*;

    /// The session s1 with the workspace instruction i3 "Check the map." at
    /// every:5.
    fn setup() -> Env {
        let env = Env::with_session();
        let added = env.write(&[
            "instructions",
            "add",
            "Check the map.",
            "--layer",
            "workspace",
            "--cadence",
            "every:5",
        ]);
        assert_eq!(
            added["data"]["instruction"]["id"], "i3",
            "the baseline has i1 and i2"
        );
        env
    }

    mod when_it_is_edited_with_its_own_text_and_cadence {
        use super::*;

        fn act() -> (Env, i64, Value) {
            let env = setup();
            let count = write_count(&env, "s1");
            let refused = refusal(
                &env,
                &[
                    "instructions",
                    "edit",
                    "i3",
                    "--text",
                    "Check the map.",
                    "--cadence",
                    "every:5",
                ],
            );
            (env, count, refused)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2["error"]["code"], "NO_CHANGE");
        }

        #[test]
        fn then_the_write_count_is_unchanged() {
            let (env, count, _) = act();
            assert_eq!(write_count(&env, "s1"), count);
        }
    }

    #[test]
    fn when_only_its_cadence_changes_then_the_edit_succeeds() {
        let env = setup();

        let edited = env.write(&["instructions", "edit", "i3", "--cadence", "every:6"]);

        assert_eq!(edited["data"]["instruction"]["cadence"], "every:6");
    }
}

mod given_the_baseline_workflows {
    use super::*;

    mod when_work_is_renamed_to_its_own_name {
        use super::*;

        fn act() -> (Env, i64, Value) {
            let env = setup();
            let count = write_count(&env, "s1");
            let refused = refusal(&env, &["workflow", "rename", "work", "work"]);
            (env, count, refused)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2["error"]["code"], "NO_CHANGE");
        }

        #[test]
        fn then_the_write_count_is_unchanged() {
            let (env, count, _) = act();
            assert_eq!(write_count(&env, "s1"), count);
        }
    }

    #[test]
    fn when_a_status_is_renamed_to_its_own_name_then_it_is_refused_with_no_change() {
        let env = setup();

        let refused = refusal(
            &env,
            &["workflow", "status", "rename", "work", "todo", "todo"],
        );

        assert_eq!(refused["error"]["code"], "NO_CHANGE");
    }

    mod when_a_status_is_set_to_its_own_values {
        use super::*;

        fn act() -> (Env, i64, Value) {
            let env = setup();
            let count = write_count(&env, "s1");
            let refused = refusal(
                &env,
                &[
                    "workflow",
                    "status",
                    "set",
                    "work",
                    "todo",
                    "--group",
                    "todo",
                    "--not-needs-human",
                    "--position",
                    "1",
                ],
            );
            (env, count, refused)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2["error"]["code"], "NO_CHANGE");
        }

        #[test]
        fn then_its_entrys_version_is_unchanged() {
            let (env, _, _) = act();
            assert_eq!(version(&env, "e1"), 1);
        }

        #[test]
        fn then_the_write_count_is_unchanged() {
            let (env, count, _) = act();
            assert_eq!(write_count(&env, "s1"), count);
        }
    }

    #[test]
    fn when_a_status_is_set_with_no_flags_then_it_is_refused_with_no_change() {
        let env = setup();

        let refused = refusal(&env, &["workflow", "status", "set", "work", "todo"]);

        assert_eq!(refused["error"]["code"], "NO_CHANGE");
    }
}

/// Runs a write with `--session s1` and `--json` that must fail, returning
/// its envelope.
fn refusal(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_ne!(run.code, 0, "orcnotes {all:?} succeeded: {}", run.stdout);
    run.json()
}

/// The session's write count.
fn write_count(env: &Env, session: &str) -> i64 {
    let listed = env.json(&["session", "list"]);
    listed["data"]["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["name"] == session)
        .unwrap()["write_count"]
        .as_i64()
        .unwrap()
}

/// The entry's latest version.
fn version(env: &Env, entry: &str) -> i64 {
    env.json(&["entry", "show", entry])["data"]["entry"]["version"]
        .as_i64()
        .unwrap()
}
