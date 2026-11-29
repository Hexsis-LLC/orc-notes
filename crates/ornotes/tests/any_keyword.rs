//! The transition keyword `any` matches only in lowercase, and no status can
//! be named `any` in any case (spec FR-034, PR #27 round 1, review
//! 6101207078 Low 6).

mod support;

use support::{Env, Run};

mod given_the_baseline {
    use super::*;

    #[test]
    fn when_a_status_named_any_is_added_then_it_exits_1_as_invalid_name() {
        let run = attempt(
            &Env::with_session(),
            &[
                "workflow", "status", "add", "work", "any", "--group", "waiting",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_NAME".to_owned()));
    }

    #[test]
    fn when_a_status_named_any_in_another_case_is_added_then_it_exits_1_as_invalid_name() {
        let run = attempt(
            &Env::with_session(),
            &[
                "workflow", "status", "add", "work", "Any", "--group", "waiting",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_NAME".to_owned()));
    }

    mod when_waiting_is_renamed_to_any_in_capitals {
        use super::*;

        fn act() -> (Env, Run) {
            let env = Env::with_session();
            let run = attempt(
                &env,
                &["workflow", "status", "rename", "work", "waiting", "ANY"],
            );
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_invalid_name() {
            assert_eq!(refusal(&act().1), (1, "INVALID_NAME".to_owned()));
        }

        #[test]
        fn then_waiting_keeps_its_name() {
            let (env, _) = act();
            let shown = env.json(&["workflow", "show", "work"]);
            let names: Vec<&str> = shown["data"]["workflow"]["statuses"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|status| status["name"].as_str())
                .collect();
            assert!(names.contains(&"waiting"), "{names:?}");
        }
    }

    mod when_a_transition_is_added_from_any_in_another_case {
        use super::*;

        fn act() -> (Env, Run) {
            let env = Env::with_session();
            let run = attempt(
                &env,
                &[
                    "workflow",
                    "transition",
                    "add",
                    "work",
                    "--from",
                    "Any",
                    "--to",
                    "waiting",
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_status_not_found() {
            assert_eq!(refusal(&act().1), (1, "STATUS_NOT_FOUND".to_owned()));
        }

        #[test]
        fn then_no_transition_from_any_status_to_waiting_exists() {
            let (env, _) = act();
            let shown = env.json(&["workflow", "show", "work"]);
            let from_any = shown["data"]["workflow"]["transitions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|transition| transition["from"].is_null() && transition["to"] == "waiting");
            assert!(!from_any);
        }
    }
}

/// Runs a write as s1 with `--json`, whatever its outcome.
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
