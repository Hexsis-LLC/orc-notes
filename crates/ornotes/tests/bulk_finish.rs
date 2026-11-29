//! Workflow-level changes that move or regroup entries refuse to finish
//! them around the finish checks, refuse a regroup that changes whether an
//! entry is finished, and list each entry they affect (spec FR-035).

mod support;

use serde_json::Value;
use support::{Env, Run};

/// Session s1 with e1 "one" and e2 "two" in `work`/`waiting`.
fn setup() -> Env {
    let env = Env::with_session();
    for title in ["one", "two"] {
        env.write(&[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "waiting",
        ]);
    }
    env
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

/// The `id` of each object in a JSON array.
fn ids(items: &Value) -> Vec<String> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_owned())
        .collect()
}

/// An entry's status, read back.
fn status_of(env: &Env, id: &str) -> String {
    env.json(&["entry", "show", id])["data"]["entry"]["status"]
        .as_str()
        .unwrap()
        .to_owned()
}

mod given_entries_in_waiting {
    use super::*;

    mod when_waiting_is_regrouped_as_done {
        use super::*;

        fn act() -> Run {
            let env = setup();
            attempt(
                &env,
                &[
                    "workflow", "status", "set", "work", "waiting", "--group", "done",
                ],
            )
        }

        #[test]
        fn then_it_exits_1_as_changing_done() {
            assert_eq!(refusal(&act()), (1, "REGROUP_CHANGES_DONE".to_owned()));
        }

        #[test]
        fn then_the_details_list_each_entry() {
            assert_eq!(
                ids(&act().json()["error"]["details"]["entries"]),
                ["e1", "e2"]
            );
        }
    }

    mod when_waiting_is_regrouped_as_in_progress {
        use super::*;

        fn act(json: bool) -> Run {
            let env = setup();
            let mut args = vec![
                "--session",
                "s1",
                "workflow",
                "status",
                "set",
                "work",
                "waiting",
                "--group",
                "in_progress",
            ];
            if json {
                args.insert(0, "--json");
            }
            env.ok(&args)
        }

        #[test]
        fn then_the_json_lists_each_affected_entry() {
            assert_eq!(ids(&act(true).json()["data"]["affected"]), ["e1", "e2"]);
        }

        #[test]
        fn then_the_text_lists_each_affected_entry() {
            let stdout = act(false).stdout;
            assert!(stdout.contains("e1  one") && stdout.contains("e2  two"));
        }
    }

    #[test]
    fn when_they_move_to_doing_then_the_text_lists_each_moved_entry() {
        let env = setup();

        let run = env.ok(&[
            "--session",
            "s1",
            "workflow",
            "move-entries",
            "--from",
            "work:waiting",
            "--to",
            "work:doing",
            "--reason",
            "reshaping the workflow",
        ]);

        assert!(run.stdout.contains("e1  one") && run.stdout.contains("e2  two"));
    }
}

mod given_an_entry_in_waiting_holding_fog {
    use super::*;

    mod when_waiting_is_removed_moving_entries_to_done {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            env.write(&["fog", "add", "Unknown", "--entry", "e1"]);
            let run = attempt(
                &env,
                &[
                    "workflow",
                    "status",
                    "remove",
                    "work",
                    "waiting",
                    "--move-to",
                    "done",
                    "--reason",
                    "reshaping the workflow",
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_holding_fog() {
            assert_eq!(refusal(&act().1), (1, "ENTRY_HOLDS_FOG".to_owned()));
        }

        #[test]
        fn then_no_entry_moved() {
            let (env, _) = act();
            assert_eq!(status_of(&env, "e2"), "waiting");
        }
    }
}
