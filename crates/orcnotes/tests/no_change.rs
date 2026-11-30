//! A write that would change nothing is refused with `NO_CHANGE`, and is
//! neither counted nor versioned (spec FR-029, AC-037).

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

mod given_an_entry_and_a_fog_item {
    use super::*;

    mod when_the_entry_is_edited_with_its_own_title {
        use super::*;

        fn act() -> (Env, i64, Value) {
            let env = setup();
            let count = write_count(&env, "s1");
            let refused = refusal(&env, &["entry", "edit", "e1", "--title", "Ship it"]);
            (env, count, refused)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2["error"]["code"], "NO_CHANGE");
        }

        #[test]
        fn then_the_message_says_nothing_changed() {
            let message = act().2["error"]["message"].as_str().unwrap().to_owned();
            assert!(message.contains("nothing changed"), "{message}");
        }

        #[test]
        fn then_its_version_is_unchanged() {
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
    fn when_the_entry_is_edited_with_its_own_body_then_it_is_refused_with_no_change() {
        let env = setup();

        let refused = refusal(&env, &["entry", "edit", "e1", "--body", "Notes."]);

        assert_eq!(refused["error"]["code"], "NO_CHANGE");
    }

    #[test]
    fn when_the_entry_is_edited_with_only_its_own_human_note_then_it_is_refused_with_no_change() {
        let env = setup();

        let refused = refusal(
            &env,
            &["entry", "edit", "e1", "--human-note", &noted("For you.")],
        );

        assert_eq!(refused["error"]["code"], "NO_CHANGE");
    }

    mod when_the_entry_moves_to_its_own_status {
        use super::*;

        fn act() -> (Env, i64, Value) {
            let env = setup();
            let count = write_count(&env, "s1");
            let refused = refusal(&env, &["entry", "status", "e1", "todo"]);
            (env, count, refused)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2["error"]["code"], "NO_CHANGE");
        }

        #[test]
        fn then_its_version_is_unchanged() {
            let (env, _, _) = act();
            assert_eq!(version(&env, "e1"), 1);
        }

        #[test]
        fn then_the_write_count_is_unchanged() {
            let (env, count, _) = act();
            assert_eq!(write_count(&env, "s1"), count);
        }
    }

    mod when_the_entry_moves_to_its_own_workflow_and_status {
        use super::*;

        fn act() -> (Env, i64, Value) {
            let env = setup();
            let count = write_count(&env, "s1");
            let refused = refusal(
                &env,
                &["entry", "workflow", "e1", "work", "--status", "todo"],
            );
            (env, count, refused)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2["error"]["code"], "NO_CHANGE");
        }

        #[test]
        fn then_its_version_is_unchanged() {
            let (env, _, _) = act();
            assert_eq!(version(&env, "e1"), 1);
        }

        #[test]
        fn then_the_write_count_is_unchanged() {
            let (env, count, _) = act();
            assert_eq!(write_count(&env, "s1"), count);
        }
    }

    mod when_the_entry_moves_to_its_own_session {
        use super::*;

        fn act() -> (Env, i64, Value) {
            let env = setup();
            let count = write_count(&env, "s1");
            let refused = refusal(
                &env,
                &["entry", "move", "e1", "--to-session", "s1", "--reason", "x"],
            );
            (env, count, refused)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2["error"]["code"], "NO_CHANGE");
        }

        #[test]
        fn then_its_version_is_unchanged() {
            let (env, _, _) = act();
            assert_eq!(version(&env, "e1"), 1);
        }

        #[test]
        fn then_the_write_count_is_unchanged() {
            let (env, count, _) = act();
            assert_eq!(write_count(&env, "s1"), count);
        }

        #[test]
        fn then_its_fog_item_records_no_event() {
            let (env, _, _) = act();
            assert_eq!(fog_events(&env, "f1"), 1);
        }
    }

    mod when_the_fog_item_is_retitled_with_its_own_title {
        use super::*;

        fn act() -> (Env, i64, Value) {
            let env = setup();
            let count = write_count(&env, "s1");
            let refused = refusal(&env, &["fog", "edit", "f1", "--title", "Which API?"]);
            (env, count, refused)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2["error"]["code"], "NO_CHANGE");
        }

        #[test]
        fn then_it_records_no_event() {
            let (env, _, _) = act();
            assert_eq!(fog_events(&env, "f1"), 1);
        }

        #[test]
        fn then_the_write_count_is_unchanged() {
            let (env, count, _) = act();
            assert_eq!(write_count(&env, "s1"), count);
        }
    }

    mod when_the_fog_item_moves_to_where_it_is {
        use super::*;

        fn act() -> (Env, i64, Value) {
            let env = setup();
            let count = write_count(&env, "s1");
            let refused = refusal(
                &env,
                &[
                    "fog",
                    "move",
                    "f1",
                    "--to-session",
                    "s1",
                    "--entry",
                    "e1",
                    "--reason",
                    "x",
                ],
            );
            (env, count, refused)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2["error"]["code"], "NO_CHANGE");
        }

        #[test]
        fn then_it_records_no_event() {
            let (env, _, _) = act();
            assert_eq!(fog_events(&env, "f1"), 1);
        }

        #[test]
        fn then_the_write_count_is_unchanged() {
            let (env, count, _) = act();
            assert_eq!(write_count(&env, "s1"), count);
        }
    }

    #[test]
    fn when_the_fog_item_moves_to_its_sessions_top_level_then_it_leaves_the_entry() {
        let env = setup();

        let moved = env.write(&["fog", "move", "f1", "--to-session", "s1", "--reason", "x"]);

        assert_eq!(moved["data"]["fog_item"]["entry"], Value::Null);
    }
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

/// How many events the fog item has.
fn fog_events(env: &Env, fog: &str) -> usize {
    env.json(&["fog", "history", fog])["data"]["events"]
        .as_array()
        .unwrap()
        .len()
}
