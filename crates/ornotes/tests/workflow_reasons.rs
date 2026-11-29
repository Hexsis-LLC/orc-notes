//! The workflow changes that move entries require `--reason`, kept in each
//! moved entry's history, and moving entries out of an empty status is
//! refused with `NO_CHANGE` (spec FR-029, FR-037).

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

/// The reason on an entry's latest version.
fn latest_reason(env: &Env, id: &str) -> Value {
    let history = env.json(&["entry", "history", id]);
    let versions = history["data"]["versions"].as_array().unwrap().clone();
    versions
        .iter()
        .max_by_key(|version| version["version"].as_i64().unwrap())
        .unwrap()["reason"]
        .clone()
}

mod given_entries_in_waiting {
    use super::*;

    #[test]
    fn when_waiting_is_merged_into_doing_with_a_reason_then_each_entrys_history_keeps_it() {
        let env = setup();

        env.write(&[
            "workflow", "status", "merge", "work", "waiting", "--into", "doing", "--reason", "fold",
        ]);

        assert_eq!(
            [latest_reason(&env, "e1"), latest_reason(&env, "e2")],
            ["fold", "fold"]
        );
    }

    #[test]
    fn when_waiting_is_merged_without_a_reason_then_it_exits_2() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "workflow", "status", "merge", "work", "waiting", "--into", "doing",
            ],
        );

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_waiting_is_merged_with_a_blank_reason_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "workflow", "status", "merge", "work", "waiting", "--into", "doing", "--reason",
                " ",
            ],
        );

        assert_eq!(run.json()["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_waiting_is_removed_moving_entries_without_a_reason_then_it_exits_2() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "workflow",
                "status",
                "remove",
                "work",
                "waiting",
                "--move-to",
                "doing",
            ],
        );

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_a_status_is_removed_with_a_reason_but_no_target_then_it_exits_2() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "workflow", "status", "remove", "work", "todo", "--reason", "unused",
            ],
        );

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_work_is_deleted_moving_entries_without_a_reason_then_it_exits_2() {
        let env = setup();

        let run = attempt(
            &env,
            &["workflow", "delete", "work", "--move-to", "check:todo"],
        );

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_they_move_without_a_reason_then_it_exits_2() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "workflow",
                "move-entries",
                "--from",
                "work:waiting",
                "--to",
                "work:doing",
            ],
        );

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_they_move_to_check_with_a_reason_then_each_entrys_history_keeps_it() {
        let env = setup();

        env.write(&[
            "workflow",
            "move-entries",
            "--from",
            "work:waiting",
            "--to",
            "check:doing",
            "--reason",
            "belongs in check",
        ]);

        assert_eq!(latest_reason(&env, "e2"), "belongs in check");
    }
}

mod given_an_empty_status {
    use super::*;

    #[test]
    fn when_its_entries_move_with_a_reason_then_it_exits_1_with_no_change() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "workflow",
                "move-entries",
                "--from",
                "work:doing",
                "--to",
                "check:doing",
                "--reason",
                "tidy",
            ],
        );

        assert_eq!(
            (run.code, run.json()["error"]["code"].clone()),
            (1, "NO_CHANGE".into())
        );
    }
}
