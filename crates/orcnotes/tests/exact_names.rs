//! Workflow, status, and session names match exactly, including case, and
//! a name that differs only in case is refused with `details.did_you_mean`
//! naming the stored spelling (spec FR-034, AC-042).

mod support;

use serde_json::Value;
use support::Env;

/// The session s1 holding e1 in `work`/`todo`.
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
    ]);
    env
}

mod given_the_baseline {
    use super::*;

    mod when_an_entry_moves_to_doing_in_another_case {
        use super::*;

        fn act() -> Value {
            refusal(
                &setup(),
                &["--session", "s1", "entry", "status", "e1", "Doing"],
            )
        }

        #[test]
        fn then_it_is_refused_with_status_not_found() {
            assert_eq!(act()["error"]["code"], "STATUS_NOT_FOUND");
        }

        #[test]
        fn then_the_details_name_the_stored_spelling() {
            assert_eq!(act()["error"]["details"]["did_you_mean"], "doing");
        }
    }

    mod when_an_entry_is_added_to_a_workflow_in_another_case {
        use super::*;

        fn act() -> Value {
            refusal(
                &setup(),
                &[
                    "--session",
                    "s1",
                    "entry",
                    "add",
                    "Next",
                    "--workflow",
                    "Work",
                    "--status",
                    "todo",
                ],
            )
        }

        #[test]
        fn then_it_is_refused_with_workflow_not_found() {
            assert_eq!(act()["error"]["code"], "WORKFLOW_NOT_FOUND");
        }

        #[test]
        fn then_the_details_name_the_stored_spelling() {
            assert_eq!(act()["error"]["details"]["did_you_mean"], "work");
        }
    }

    #[test]
    fn when_entries_move_from_a_workflow_status_pair_in_another_case_then_the_details_name_the_stored_spelling()
     {
        let refused = refusal(
            &setup(),
            &[
                "--session",
                "s1",
                "workflow",
                "move-entries",
                "--from",
                "work:TODO",
                "--to",
                "check:todo",
                "--reason",
                "reshaping the workflow",
            ],
        );

        assert_eq!(refused["error"]["details"]["did_you_mean"], "todo");
    }

    #[test]
    fn when_entries_are_listed_in_a_status_in_another_case_then_the_details_name_the_stored_spelling()
     {
        let refused = refusal(&setup(), &["entry", "list", "--status", "Doing"]);

        assert_eq!(refused["error"]["details"]["did_you_mean"], "doing");
    }

    #[test]
    fn when_a_status_differing_only_in_case_is_added_then_it_is_refused_with_status_exists() {
        let refused = refusal(
            &setup(),
            &[
                "--session",
                "s1",
                "workflow",
                "status",
                "add",
                "work",
                "Doing",
                "--group",
                "in_progress",
            ],
        );

        assert_eq!(refused["error"]["code"], "STATUS_EXISTS");
    }
}

mod given_a_session_s1 {
    use super::*;

    mod when_a_write_names_it_in_another_case {
        use super::*;

        fn act() -> Value {
            refusal(&setup(), &["--session", "S1", "fog", "add", "Which API?"])
        }

        #[test]
        fn then_it_is_refused_with_session_not_found() {
            assert_eq!(act()["error"]["code"], "SESSION_NOT_FOUND");
        }

        #[test]
        fn then_the_details_name_the_stored_spelling() {
            assert_eq!(act()["error"]["details"]["did_you_mean"], "s1");
        }
    }

    #[test]
    fn when_a_reference_names_it_in_another_case_then_the_details_name_the_stored_spelling() {
        let refused = refusal(&setup(), &["show", "orcnotes://repo/session/S1"]);

        assert_eq!(refused["error"]["details"]["did_you_mean"], "s1");
    }

    #[test]
    fn when_a_session_differing_only_in_case_starts_then_it_is_refused_with_session_exists() {
        let refused = refusal(
            &setup(),
            &["session", "start", "S1", "--harness", "claude-code"],
        );

        assert_eq!(refused["error"]["code"], "SESSION_EXISTS");
    }
}

/// Runs a command with `--json` that must fail, returning its envelope.
fn refusal(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_ne!(run.code, 0, "orcnotes {all:?} succeeded: {}", run.stdout);
    run.json()
}
