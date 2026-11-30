//! The CLI marks statuses and transitions as requiring a reason, shows the
//! marks, and refuses a move that needs a reason without one (spec FR-021,
//! FR-024, AC-032).

mod support;

use support::{Env, Run};

/// Session s1 with e1 "ship" in `work`/`todo`, and the status `review` of
/// `work` (in progress) added with `--requires-reason` and reachable from
/// `todo`.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "ship",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env.write(&[
        "workflow",
        "status",
        "add",
        "work",
        "review",
        "--group",
        "in_progress",
        "--requires-reason",
    ]);
    env.write(&[
        "workflow",
        "transition",
        "add",
        "work",
        "--from",
        "todo",
        "--to",
        "review",
    ]);
    env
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

mod given_a_status_added_as_requiring_a_reason {
    use super::*;

    #[test]
    fn when_the_workflow_is_shown_then_the_status_is_marked_as_requiring_a_reason() {
        let env = setup();

        let run = env.ok(&["workflow", "show", "work"]);

        assert!(
            run.stdout
                .contains("review (in progress, requires a reason)")
        );
    }

    #[test]
    fn when_the_workflow_is_shown_as_json_then_the_status_requires_a_reason() {
        let env = setup();

        let envelope = env.json(&["workflow", "show", "work"]);

        let review = envelope["data"]["workflow"]["statuses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|status| status["name"] == "review")
            .unwrap()
            .clone();
        assert_eq!(review["requires_reason"], true);
    }

    #[test]
    fn when_the_instructions_are_printed_then_the_workflow_reference_marks_the_status() {
        let env = setup();

        let run = env.ok(&["--session", "s1", "instructions"]);

        assert!(
            run.stdout
                .contains("review (in progress, requires a reason)")
        );
    }

    #[test]
    fn when_an_entry_moves_into_it_without_a_reason_then_it_exits_1_as_reason_required() {
        let env = setup();

        let run = attempt(&env, &["entry", "status", "e1", "review"]);

        assert_eq!(refusal(&run), (1, "REASON_REQUIRED".to_owned()));
    }

    #[test]
    fn when_an_entry_moves_into_it_with_a_reason_then_it_moves() {
        let env = setup();

        let envelope = env.write(&["entry", "status", "e1", "review", "--reason", "ready"]);

        assert_eq!(envelope["data"]["entry"]["status"], "review");
    }

    #[test]
    fn when_an_entry_moves_into_it_with_a_blank_reason_then_it_exits_1_as_invalid_input() {
        let env = setup();

        let run = attempt(&env, &["entry", "status", "e1", "review", "--reason", " "]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_the_entrys_transitions_are_listed_then_the_move_into_it_requires_a_reason() {
        let env = setup();

        let envelope = env.json(&["entry", "transitions", "e1"]);

        assert!(
            envelope["data"]["requires_reason"]
                .as_array()
                .unwrap()
                .contains(&"review".into())
        );
    }

    #[test]
    fn when_the_entrys_transitions_are_listed_in_text_then_the_move_is_marked() {
        let env = setup();

        let run = env.ok(&["entry", "transitions", "e1"]);

        assert!(run.stdout.contains("review (requires a reason)"));
    }

    #[test]
    fn when_its_mark_is_cleared_then_a_move_into_it_needs_no_reason() {
        let env = setup();
        env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "review",
            "--not-requires-reason",
        ]);

        let envelope = env.write(&["entry", "status", "e1", "review"]);

        assert_eq!(envelope["data"]["entry"]["status"], "review");
    }
}

mod given_a_transition_added_as_requiring_a_reason {
    use super::*;

    /// The transition todo -> waiting of `work`, added with
    /// `--requires-reason`.
    fn setup_marked() -> Env {
        let env = setup();
        env.write(&[
            "workflow",
            "transition",
            "add",
            "work",
            "--from",
            "todo",
            "--to",
            "waiting",
            "--requires-reason",
        ]);
        env
    }

    #[test]
    fn when_the_workflow_is_shown_then_the_transition_is_marked() {
        let env = setup_marked();

        let run = env.ok(&["workflow", "show", "work"]);

        assert!(run.stdout.contains("todo -> waiting (requires a reason)"));
    }

    #[test]
    fn when_an_entry_moves_along_it_without_a_reason_then_it_exits_1_as_reason_required() {
        let env = setup_marked();

        let run = attempt(&env, &["entry", "status", "e1", "waiting"]);

        assert_eq!(refusal(&run), (1, "REASON_REQUIRED".to_owned()));
    }

    #[test]
    fn when_its_mark_is_set_again_then_it_exits_1_as_no_change() {
        let env = setup_marked();

        let run = attempt(
            &env,
            &[
                "workflow",
                "transition",
                "set",
                "work",
                "--from",
                "todo",
                "--to",
                "waiting",
                "--requires-reason",
            ],
        );

        assert_eq!(refusal(&run), (1, "NO_CHANGE".to_owned()));
    }

    mod when_its_mark_is_cleared {
        use super::*;

        fn act() -> Env {
            let env = setup_marked();
            env.write(&[
                "workflow",
                "transition",
                "set",
                "work",
                "--from",
                "todo",
                "--to",
                "waiting",
                "--not-requires-reason",
            ]);
            env
        }

        #[test]
        fn then_a_move_along_it_needs_no_reason() {
            let env = act();

            let envelope = env.write(&["entry", "status", "e1", "waiting"]);

            assert_eq!(envelope["data"]["entry"]["status"], "waiting");
        }

        #[test]
        fn then_clearing_it_again_exits_1_as_no_change() {
            let env = act();

            let run = attempt(
                &env,
                &[
                    "workflow",
                    "transition",
                    "set",
                    "work",
                    "--from",
                    "todo",
                    "--to",
                    "waiting",
                    "--not-requires-reason",
                ],
            );

            assert_eq!(refusal(&run), (1, "NO_CHANGE".to_owned()));
        }
    }
}

mod given_a_workflow {
    use super::*;

    #[test]
    fn when_a_missing_transitions_mark_is_set_then_it_exits_1_as_transition_not_found() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "workflow",
                "transition",
                "set",
                "work",
                "--from",
                "todo",
                "--to",
                "done",
                "--requires-reason",
            ],
        );

        assert_eq!(refusal(&run), (1, "TRANSITION_NOT_FOUND".to_owned()));
    }

    #[test]
    fn when_a_transitions_mark_is_set_without_a_mark_flag_then_it_exits_2_as_a_usage_error() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "workflow",
                "transition",
                "set",
                "work",
                "--from",
                "todo",
                "--to",
                "doing",
            ],
        );

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }
}

mod given_a_finished_entry {
    use super::*;

    /// e1 moved todo -> doing -> done.
    fn setup_finished() -> Env {
        let env = setup();
        env.write(&["entry", "status", "e1", "doing"]);
        env.write(&["entry", "status", "e1", "done"]);
        env
    }

    #[test]
    fn when_it_moves_to_another_workflow_without_a_reason_then_it_exits_1_as_reason_required() {
        let env = setup_finished();

        let run = attempt(
            &env,
            &["entry", "workflow", "e1", "question", "--status", "open"],
        );

        assert_eq!(refusal(&run), (1, "REASON_REQUIRED".to_owned()));
    }

    #[test]
    fn when_it_moves_to_another_workflow_with_a_reason_then_it_moves() {
        let env = setup_finished();

        let envelope = env.write(&[
            "entry",
            "workflow",
            "e1",
            "question",
            "--status",
            "open",
            "--reason",
            "it turned into a question",
        ]);

        assert_eq!(envelope["data"]["entry"]["workflow"], "question");
    }
}

mod given_a_new_baseline_workspace {
    use super::*;

    /// Session s1 with e1 in `work`/`doing`.
    fn setup_baseline() -> Env {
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
        env
    }

    #[test]
    fn when_an_entry_is_dropped_without_a_reason_then_it_exits_1_as_reason_required() {
        let env = setup_baseline();

        let run = attempt(&env, &["entry", "status", "e1", "dropped"]);

        assert_eq!(refusal(&run), (1, "REASON_REQUIRED".to_owned()));
    }

    #[test]
    fn when_an_entry_is_dropped_with_a_reason_then_it_moves() {
        let env = setup_baseline();

        let envelope = env.write(&["entry", "status", "e1", "dropped", "--reason", "not needed"]);

        assert_eq!(envelope["data"]["entry"]["status"], "dropped");
    }

    #[test]
    fn when_a_done_entry_is_reopened_without_a_reason_then_it_exits_1_as_reason_required() {
        let env = setup_baseline();
        env.write(&["entry", "status", "e1", "done"]);

        let run = attempt(&env, &["entry", "status", "e1", "doing"]);

        assert_eq!(refusal(&run), (1, "REASON_REQUIRED".to_owned()));
    }

    #[test]
    fn when_the_workflow_is_shown_then_reopening_done_is_marked_as_requiring_a_reason() {
        let env = setup_baseline();

        let run = env.ok(&["workflow", "show", "work"]);

        assert!(run.stdout.contains("done -> doing (requires a reason)"));
    }
}
