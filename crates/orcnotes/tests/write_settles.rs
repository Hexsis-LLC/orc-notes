//! What a write says of the checkpoint items it settled, in text and JSON
//! (agent-paper-cuts FR-061, AC-064).

mod support;

use serde_json::{Value, json};
use support::Env;
use support::checkpoint::open_c2;

mod given_an_open_checkpoint_of_five_items {
    use super::*;

    fn setup() -> Env {
        open_c2()
    }

    const EDIT_E1: &[&str] = &["entry", "edit", "e1", "--append", "Checked again."];

    mod when_a_write_settles_one {
        use super::*;

        #[test]
        fn then_its_text_goes_on_with_what_it_settled_and_what_is_left() {
            let stdout = in_s1(&setup(), EDIT_E1);
            let lines: Vec<&str> = stdout.lines().skip(1).take(2).collect();
            assert_eq!(
                lines,
                [
                    "Settled c2.1 as resolved.",
                    "c2 has 4 pending items; next: c2.2 [next_step_missing] e2 Plan it: `orcnotes entry next e2 --next-step <text> --next-by <owner> --session s1` (takes no --outcome). All of them: `orcnotes checkpoint show --session s1`."
                ],
                "{stdout}"
            );
        }

        #[test]
        fn then_the_envelope_names_the_item() {
            let envelope = setup().write(EDIT_E1);
            assert_eq!(
                envelope["settled"]["items"],
                json!([{"id": "c2.1", "session": "s1", "kind": "entry_not_updated", "outcome": "resolved"}])
            );
        }

        #[test]
        fn then_the_envelope_has_the_checkpoint_as_checkpoint_show_gives_it() {
            let env = setup();
            let envelope = env.write(EDIT_E1);
            let shown = env.json(&["--session", "s1", "checkpoint", "show"]);
            assert_eq!(
                envelope["settled"]["checkpoint"],
                shown["data"]["checkpoint"]
            );
        }
    }

    mod when_a_write_settles_the_last {
        use super::*;

        fn setup_with_one_left() -> Env {
            let env = setup();
            env.write(&["fog", "dismiss", "f1", "--reason", "x"]);
            env.write(&[
                "entry",
                "next",
                "e2",
                "--next-step",
                "Go",
                "--next-by",
                "agent",
            ]);
            let settle = ["checkpoint", "settle"];
            env.write(&[&settle[..], &["c2.4", "--outcome", "no-promise"]].concat());
            env.write(&[&settle[..], &["c2.5", "--outcome", "none"]].concat());
            env
        }

        #[test]
        fn then_its_text_says_the_checkpoint_is_fully_settled() {
            let stdout = in_s1(&setup_with_one_left(), EDIT_E1);
            assert!(
                stdout
                    .contains("\nSettled c2.1 as resolved.\nThe checkpoint c2 is fully settled.\n"),
                "{stdout}"
            );
        }

        #[test]
        fn then_the_envelopes_checkpoint_is_settled() {
            let envelope = setup_with_one_left().write(EDIT_E1);
            assert!(
                envelope["settled"]["checkpoint"]["settled_at"].is_string(),
                "{envelope}"
            );
        }
    }

    // `friction add` is held by no checkpoint and settles nothing.
    mod when_a_write_settles_none {
        use super::*;

        const ADD_FRICTION: &[&str] = &["friction", "add", "shell", "--key", "quoting"];

        #[test]
        fn then_its_text_says_nothing_of_the_checkpoint() {
            let stdout = in_s1(&setup(), ADD_FRICTION);
            assert!(
                !stdout.contains("Settled ") && !stdout.contains("c2"),
                "{stdout}"
            );
        }

        #[test]
        fn then_the_envelopes_field_is_null() {
            let envelope = setup().write(ADD_FRICTION);
            assert_eq!(envelope.get("settled"), Some(&Value::Null));
        }
    }

    mod when_another_session_takes_over_the_entry_of_one {
        use super::*;

        fn setup_with_s2() -> Env {
            let env = setup();
            env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
            env.ack_pending("s2");
            env
        }

        const TAKE_E1: &[&str] = &[
            "--session",
            "s2",
            "entry",
            "move",
            "e1",
            "--to-session",
            "s2",
            "--reason",
            "x",
        ];

        #[test]
        fn then_its_text_names_the_session_and_not_what_is_left() {
            let stdout = setup_with_s2().ok(TAKE_E1).stdout;
            let after: Vec<&str> = stdout.lines().skip(1).collect();
            assert_eq!(
                after,
                [
                    "Settled c2.1 of the session s1 as resolved.",
                    "Session: s2."
                ],
                "{stdout}"
            );
        }

        #[test]
        fn then_the_envelope_has_no_checkpoint() {
            let envelope = setup_with_s2().json(TAKE_E1);
            assert_eq!(
                envelope["settled"],
                json!({
                    "items": [{"id": "c2.1", "session": "s1", "kind": "entry_not_updated", "outcome": "resolved"}],
                    "checkpoint": null,
                })
            );
        }
    }

    #[test]
    fn when_the_write_brings_an_instruction_due_then_that_comes_after_what_it_settled() {
        let env = setup();
        let every_write = ["--layer", "global", "--cadence", "every:1"];
        env.ok(&[&["instructions", "add", "Look."][..], &every_write].concat());
        let stdout = in_s1(&env, EDIT_E1);
        let at = |text: &str| {
            stdout
                .find(text)
                .unwrap_or_else(|| panic!("{text}: {stdout}"))
        };
        assert!(
            at("\nc2 has 4 pending items") < at("\nInstructions due:\n"),
            "{stdout}"
        );
    }
}

/// c2 of s1, with items about e1 and the open fog item f1 it holds.
mod given_an_open_checkpoint_with_items_about_an_entry_and_its_fog {
    use super::*;

    #[test]
    fn when_one_write_settles_both_then_its_text_names_each() {
        let env = Env::with_session();
        env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        env.write(&[
            "entry",
            "add",
            "Ship it",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.write(&["fog", "add", "Which DB?", "--entry", "e1"]);
        let minute_ago = orcnotes_core::clock::seconds_ago(60);
        env.sql(&format!(
            "UPDATE entries SET checked_at = '{minute_ago}', updated_at = '{minute_ago}',
                    next_step_changed_at = '{minute_ago}';"
        ));
        env.write(&["log", "add", "Looked at e1", "--entry", "e1"]);
        env.write(&["checkpoint", "run"]);

        let stdout = in_s1(
            &env,
            &["entry", "move", "e1", "--to-session", "s2", "--reason", "x"],
        );

        assert!(
            stdout.contains("\nSettled c2.1 as resolved.\nSettled c2.2 as resolved.\n"),
            "{stdout}"
        );
    }
}

/// The text of `args`, run in s1.
fn in_s1(env: &Env, args: &[&str]) -> String {
    env.ok(&[&["--session", "s1"], args].concat()).stdout
}
