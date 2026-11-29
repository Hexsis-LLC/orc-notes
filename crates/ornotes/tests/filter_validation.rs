//! Every filter value names something that exists, or the read is refused
//! with the not-found code (spec FR-031, AC-039).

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

mod given_no_session_named_typo {
    use super::*;

    #[test]
    fn when_entries_are_listed_in_it_then_it_is_refused_with_session_not_found() {
        assert_eq!(
            code(&setup(), &["--session", "typo", "entry", "list"]),
            "SESSION_NOT_FOUND"
        );
    }

    #[test]
    fn when_fog_is_listed_in_it_then_it_is_refused_with_session_not_found() {
        assert_eq!(
            code(&setup(), &["--session", "typo", "fog", "list"]),
            "SESSION_NOT_FOUND"
        );
    }

    #[test]
    fn when_changes_are_listed_in_it_then_it_is_refused_with_session_not_found() {
        assert_eq!(
            code(&setup(), &["--session", "typo", "changes", "--since", "1h"]),
            "SESSION_NOT_FOUND"
        );
    }

    #[test]
    fn when_its_log_is_listed_then_it_is_refused_with_session_not_found() {
        assert_eq!(
            code(&setup(), &["--session", "typo", "log"]),
            "SESSION_NOT_FOUND"
        );
    }

    #[test]
    fn when_its_map_is_printed_then_it_is_refused_with_session_not_found() {
        assert_eq!(
            code(&setup(), &["--session", "typo", "map"]),
            "SESSION_NOT_FOUND"
        );
    }

    #[test]
    fn when_an_entrys_map_is_printed_with_it_then_it_is_refused_with_session_not_found() {
        assert_eq!(
            code(&setup(), &["--session", "typo", "map", "--entry", "e1"]),
            "SESSION_NOT_FOUND"
        );
    }

    #[test]
    fn when_a_view_of_it_is_linked_then_it_is_refused_with_session_not_found() {
        assert_eq!(
            code(&setup(), &["--session", "typo", "link", "view"]),
            "SESSION_NOT_FOUND"
        );
    }

    #[test]
    fn when_a_view_reference_naming_it_is_shown_then_it_is_refused_with_session_not_found() {
        assert_eq!(
            code(&setup(), &["show", "ornotes://repo/entries?session=typo"]),
            "SESSION_NOT_FOUND"
        );
    }
}

mod given_no_workflow_named_typo {
    use super::*;

    #[test]
    fn when_entries_are_listed_in_it_then_it_is_refused_with_workflow_not_found() {
        assert_eq!(
            code(&setup(), &["entry", "list", "--workflow", "typo"]),
            "WORKFLOW_NOT_FOUND"
        );
    }

    #[test]
    fn when_a_view_of_it_is_linked_then_it_is_refused_with_workflow_not_found() {
        assert_eq!(
            code(&setup(), &["link", "view", "--workflow", "typo"]),
            "WORKFLOW_NOT_FOUND"
        );
    }

    #[test]
    fn when_a_view_reference_naming_it_is_shown_then_it_is_refused_with_workflow_not_found() {
        assert_eq!(
            code(&setup(), &["show", "ornotes://repo/entries?workflow=typo"]),
            "WORKFLOW_NOT_FOUND"
        );
    }
}

mod given_the_baseline_workflows {
    use super::*;

    #[test]
    fn when_entries_are_listed_in_a_status_no_workflow_has_then_it_is_refused_with_status_not_found()
     {
        assert_eq!(
            code(&setup(), &["entry", "list", "--status", "typo"]),
            "STATUS_NOT_FOUND"
        );
    }

    #[test]
    fn when_entries_are_listed_in_a_status_another_workflow_has_then_it_is_refused_with_status_not_found()
     {
        assert_eq!(
            code(
                &setup(),
                &[
                    "entry",
                    "list",
                    "--workflow",
                    "work",
                    "--status",
                    "answered"
                ]
            ),
            "STATUS_NOT_FOUND"
        );
    }

    #[test]
    fn when_entries_are_listed_in_a_status_of_any_workflow_then_the_read_succeeds() {
        let env = setup();

        let run = env.run(&["entry", "list", "--status", "answered"]);

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_a_view_of_an_unknown_status_is_linked_then_it_is_refused_with_status_not_found() {
        assert_eq!(
            code(&setup(), &["link", "view", "--status", "typo"]),
            "STATUS_NOT_FOUND"
        );
    }

    #[test]
    fn when_a_view_reference_naming_an_unknown_status_is_shown_then_it_is_refused_with_status_not_found()
     {
        assert_eq!(
            code(&setup(), &["show", "ornotes://repo/entries?status=typo"]),
            "STATUS_NOT_FOUND"
        );
    }
}

mod given_no_entry_e99 {
    use super::*;

    #[test]
    fn when_its_children_are_listed_then_it_is_refused_with_entry_not_found() {
        assert_eq!(
            code(&setup(), &["entry", "list", "--parent", "e99"]),
            "ENTRY_NOT_FOUND"
        );
    }

    #[test]
    fn when_a_view_of_its_children_is_linked_then_it_is_refused_with_entry_not_found() {
        assert_eq!(
            code(&setup(), &["link", "view", "--parent", "e99"]),
            "ENTRY_NOT_FOUND"
        );
    }

    #[test]
    fn when_a_view_reference_naming_it_as_parent_is_shown_then_it_is_refused_with_entry_not_found()
    {
        assert_eq!(
            code(&setup(), &["show", "ornotes://repo/entries?parent=e99"]),
            "ENTRY_NOT_FOUND"
        );
    }

    #[test]
    fn when_its_fog_is_listed_then_it_is_refused_with_entry_not_found() {
        assert_eq!(
            code(&setup(), &["fog", "list", "--entry", "e99"]),
            "ENTRY_NOT_FOUND"
        );
    }

    #[test]
    fn when_its_map_is_printed_then_it_is_refused_with_entry_not_found() {
        assert_eq!(
            code(&setup(), &["map", "--entry", "e99"]),
            "ENTRY_NOT_FOUND"
        );
    }
}

mod given_a_deleted_session {
    use super::*;

    /// The session s2, closed and deleted, beside s1.
    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        env.ack_pending("s2");
        env.ack_close("s2");
        env.ok(&["session", "close", "s2"]);
        env.ok(&["session", "delete", "s2", "--reason", "tidying up"]);
        env
    }

    mod when_entries_are_listed_in_it {
        use super::*;

        fn act() -> Value {
            setup().json(&["--session", "s2", "entry", "list"])
        }

        #[test]
        fn then_it_is_refused_with_session_not_found() {
            assert_eq!(act()["error"]["code"], "SESSION_NOT_FOUND");
        }

        #[test]
        fn then_the_refusal_says_to_restore_it() {
            let message = act()["error"]["message"].as_str().unwrap().to_owned();
            assert!(message.contains("ornotes session restore s2"), "{message}");
        }
    }

    #[test]
    fn when_changes_are_listed_in_it_then_it_is_refused_with_session_not_found() {
        assert_eq!(
            code(&setup(), &["--session", "s2", "changes", "--since", "1h"]),
            "SESSION_NOT_FOUND"
        );
    }
}

/// The error code of a read run with `--json`, which must fail.
fn code(env: &Env, args: &[&str]) -> String {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_ne!(run.code, 0, "ornotes {all:?} succeeded: {}", run.stdout);
    run.json()["error"]["code"].as_str().unwrap().to_owned()
}
