//! The CLI refuses a workflow change that leaves an unfinished status with
//! no path to a done-group status, and a new workflow can still be built in
//! the order the refusal gives (spec FR-036).

mod support;

use support::{Env, Run};

/// Runs a write as s1 with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

mod given_work_whose_waiting_leaves_only_through_doing {
    use super::*;

    mod when_every_transition_from_doing_into_a_done_group_status_is_removed {
        use super::*;

        fn act() -> Run {
            let env = Env::with_session();
            env.write(&[
                "workflow",
                "transition",
                "remove",
                "work",
                "--from",
                "any",
                "--to",
                "dropped",
            ]);
            attempt(
                &env,
                &[
                    "workflow",
                    "transition",
                    "remove",
                    "work",
                    "--from",
                    "doing",
                    "--to",
                    "done",
                ],
            )
        }

        #[test]
        fn then_it_exits_1_as_no_path_to_done() {
            let run = act();
            assert_eq!(
                (run.code, run.json()["error"]["code"].clone()),
                (1, "NO_PATH_TO_DONE".into())
            );
        }

        #[test]
        fn then_the_details_name_waiting() {
            let statuses = act().json()["error"]["details"]["statuses"].clone();
            assert!(statuses.as_array().unwrap().contains(&"waiting".into()));
        }
    }
}

mod given_a_new_workflow {
    use super::*;

    #[test]
    fn when_its_first_status_is_unfinished_then_it_exits_1_as_no_path_to_done() {
        let env = Env::with_session();
        env.write(&["workflow", "create", "review"]);

        let run = attempt(
            &env,
            &[
                "workflow", "status", "add", "review", "open", "--group", "todo",
            ],
        );

        assert_eq!(run.json()["error"]["code"], "NO_PATH_TO_DONE");
    }

    #[test]
    fn when_it_is_built_done_status_first_then_each_step_succeeds() {
        let env = Env::with_session();
        let steps: [&[&str]; 6] = [
            &["workflow", "create", "review"],
            &[
                "workflow", "status", "add", "review", "closed", "--group", "done",
            ],
            &[
                "workflow",
                "transition",
                "add",
                "review",
                "--from",
                "any",
                "--to",
                "closed",
            ],
            &[
                "workflow", "status", "add", "review", "open", "--group", "todo",
            ],
            &[
                "workflow",
                "transition",
                "add",
                "review",
                "--from",
                "open",
                "--to",
                "closed",
            ],
            &[
                "workflow",
                "transition",
                "remove",
                "review",
                "--from",
                "any",
                "--to",
                "closed",
            ],
        ];

        let codes: Vec<i32> = steps.iter().map(|step| attempt(&env, step).code).collect();

        assert_eq!(codes, [0; 6]);
    }
}
