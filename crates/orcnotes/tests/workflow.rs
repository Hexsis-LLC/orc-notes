mod support;

use serde_json::Value;
use support::Env;

fn status_names(envelope: &Value) -> Vec<String> {
    envelope["data"]["workflow"]["statuses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|status| status["name"].as_str().unwrap().to_owned())
        .collect()
}

mod given_the_baseline {
    use super::*;

    #[test]
    fn when_workflows_are_listed_then_the_three_baseline_workflows_are_listed() {
        let env = Env::with_session();

        let listed = env.json(&["workflow", "list"]);

        assert_eq!(listed["data"]["workflows"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn when_a_status_is_added_after_doing_then_it_comes_right_after_doing() {
        let env = Env::with_session();

        let envelope = env.write(&[
            "workflow",
            "status",
            "add",
            "work",
            "review",
            "--group",
            "in_progress",
            "--after",
            "doing",
        ]);

        let names = status_names(&envelope);
        let doing = names.iter().position(|name| name == "doing").unwrap();
        assert_eq!(names[doing + 1], "review");
    }

    #[test]
    fn when_a_status_is_added_with_a_bad_group_then_it_exits_2() {
        let env = Env::with_session();

        let run = env.run(&[
            "--session",
            "s1",
            "workflow",
            "status",
            "add",
            "work",
            "x",
            "--group",
            "later",
        ]);

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_a_workflow_is_created_then_it_has_no_statuses() {
        let env = Env::with_session();

        let envelope = env.write(&["workflow", "create", "review"]);

        assert!(status_names(&envelope).is_empty());
    }

    #[test]
    fn when_a_transition_from_any_status_is_added_then_the_workflow_shows_it_from_any() {
        let env = Env::with_session();

        let envelope = env.write(&[
            "workflow",
            "transition",
            "add",
            "check",
            "--from",
            "any",
            "--to",
            "todo",
        ]);

        let transitions = envelope["data"]["workflow"]["transitions"]
            .as_array()
            .unwrap()
            .clone();
        assert!(
            transitions
                .iter()
                .any(|t| t["from"].is_null() && t["to"] == "todo")
        );
    }

    #[test]
    fn when_a_missing_status_is_removed_then_it_exits_1_as_not_found() {
        let env = Env::with_session();

        let run = env.run(&[
            "--json",
            "--session",
            "s1",
            "workflow",
            "status",
            "remove",
            "work",
            "nowhere",
        ]);

        assert_eq!(
            (run.code, run.json()["error"]["code"].clone()),
            (1, "STATUS_NOT_FOUND".into())
        );
    }

    #[test]
    fn when_a_status_is_marked_as_needing_the_human_then_it_shows_the_mark() {
        let env = Env::with_session();

        let envelope = env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "waiting",
            "--needs-human",
        ]);

        let statuses = envelope["data"]["workflow"]["statuses"]
            .as_array()
            .unwrap()
            .clone();
        assert!(
            statuses
                .iter()
                .any(|s| s["name"] == "waiting" && s["needs_human"] == true)
        );
    }

    #[test]
    fn when_a_workflow_change_runs_without_a_session_then_it_is_refused() {
        let env = Env::with_session();

        assert_eq!(
            env.json(&["workflow", "create", "review"])["error"]["code"],
            "SESSION_REQUIRED"
        );
    }

    #[test]
    fn when_entries_move_with_a_malformed_target_then_it_is_refused_as_invalid() {
        let env = Env::with_session();

        let envelope = env
            .run(&[
                "--json",
                "--session",
                "s1",
                "workflow",
                "move-entries",
                "--from",
                "work",
                "--to",
                "check:todo",
                "--reason",
                "reshaping the workflow",
            ])
            .json();

        assert_eq!(envelope["error"]["code"], "INVALID_INPUT");
    }
}
