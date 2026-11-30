//! The CLI declares, shows, and clears a status's check-within staleness
//! rule, and refuses a zero rule or one on a done-group status (spec FR-033,
//! FR-038, AC-041).

mod support;

use serde_json::Value;
use support::{Env, Run};

mod given_the_baseline_workflows {
    use super::*;

    #[test]
    fn when_doing_is_given_a_zero_rule_then_it_exits_1_as_invalid_input() {
        let env = Env::with_session();

        let run = attempt(
            &env,
            &[
                "workflow",
                "status",
                "set",
                "work",
                "doing",
                "--check-within",
                "0d",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_doing_is_given_a_rule_that_isnt_a_duration_then_it_exits_1_as_invalid_input() {
        let env = Env::with_session();

        let run = attempt(
            &env,
            &[
                "workflow",
                "status",
                "set",
                "work",
                "doing",
                "--check-within",
                "soon",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_done_is_given_a_rule_then_it_exits_1_as_invalid_input() {
        let env = Env::with_session();

        let run = attempt(
            &env,
            &[
                "workflow",
                "status",
                "set",
                "work",
                "done",
                "--check-within",
                "1d",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_a_rule_is_given_and_cleared_at_once_then_it_exits_2_as_usage() {
        let env = Env::with_session();

        let run = attempt(
            &env,
            &[
                "workflow",
                "status",
                "set",
                "work",
                "doing",
                "--check-within",
                "1d",
                "--clear-check-within",
            ],
        );

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_a_status_is_added_with_a_rule_then_the_json_shows_it_as_a_duration() {
        let env = Env::with_session();

        let envelope = env.write(&[
            "workflow",
            "status",
            "add",
            "work",
            "review",
            "--group",
            "in_progress",
            "--check-within",
            "120m",
        ]);

        assert_eq!(
            status(&envelope["data"]["workflow"], "review")["check_within"],
            "2h"
        );
    }

    #[test]
    fn when_the_workflow_is_shown_as_json_then_a_status_without_a_rule_has_null() {
        let env = Env::with_session();

        let envelope = env.json(&["workflow", "show", "work"]);

        assert!(status(&envelope["data"]["workflow"], "todo")["check_within"].is_null());
    }
}

mod given_doing_with_a_one_day_rule {
    use super::*;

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
        env
    }

    #[test]
    fn when_the_workflow_is_shown_then_doing_shows_its_rule() {
        let env = setup();

        let run = env.ok(&["workflow", "show", "work"]);

        assert!(run.stdout.contains("doing (in progress, check within 1d)"));
    }

    #[test]
    fn when_the_instructions_are_printed_then_the_workflow_reference_shows_the_rule() {
        let env = setup();

        let run = env.ok(&["--session", "s1", "instructions"]);

        assert!(run.stdout.contains("doing (in progress, check within 1d)"));
    }

    #[test]
    fn when_the_instructions_are_printed_as_json_then_the_reference_carries_the_rule() {
        let env = setup();

        let envelope = env.json(&["--session", "s1", "instructions"]);

        let work = envelope["data"]["workflows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|workflow| workflow["name"] == "work")
            .unwrap()
            .clone();
        assert_eq!(status(&work, "doing")["check_within"], "1d");
    }

    #[test]
    fn when_the_same_rule_is_set_then_it_exits_1_as_no_change() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "workflow",
                "status",
                "set",
                "work",
                "doing",
                "--check-within",
                "24h",
            ],
        );

        assert_eq!(refusal(&run), (1, "NO_CHANGE".to_owned()));
    }

    #[test]
    fn when_the_rule_is_cleared_then_doing_has_no_rule() {
        let env = setup();

        let envelope = env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "doing",
            "--clear-check-within",
        ]);

        assert!(status(&envelope["data"]["workflow"], "doing")["check_within"].is_null());
    }

    #[test]
    fn when_doing_is_regrouped_into_done_without_clearing_the_rule_then_it_exits_1_as_invalid_input()
     {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "workflow", "status", "set", "work", "doing", "--group", "done",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_doing_is_regrouped_into_done_clearing_the_rule_then_doing_is_done() {
        let env = setup();

        let envelope = env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "doing",
            "--group",
            "done",
            "--clear-check-within",
        ]);

        assert_eq!(
            status(&envelope["data"]["workflow"], "doing")["group"],
            "done"
        );
    }
}

/// Runs a command as s1 with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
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

/// The status `name` of a workflow's JSON.
fn status(workflow: &Value, name: &str) -> Value {
    workflow["statuses"]
        .as_array()
        .unwrap()
        .iter()
        .find(|status| status["name"] == name)
        .unwrap()
        .clone()
}
