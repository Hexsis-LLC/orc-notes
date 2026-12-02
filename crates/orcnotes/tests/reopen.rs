//! `orcnotes entry reopen` (retro-findings FR-020 to FR-025, AC-006): a
//! finished entry moves back along its workflow's reopen transition to the
//! first unfinished status, with a reason, as a new version; a workflow
//! without one is refused with the command that adds it.

mod support;

use serde_json::{Value, json};
use support::{Env, Run};

/// Session s1 holding e1 "verify", a `check` entry in `done`.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "verify",
        "--workflow",
        "check",
        "--status",
        "doing",
    ]);
    env.write(&["entry", "status", "e1", "done"]);
    env
}

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn code(run: &Run) -> Value {
    run.json()["error"]["code"].clone()
}

const REOPEN: &[&str] = &[
    "entry",
    "reopen",
    "e1",
    "--reason",
    "The owner only saw an update notice.",
    "--next-step",
    "Check it again.",
    "--next-by",
    "agent",
];

mod given_a_done_check_in_a_new_workspace {
    use super::*;

    mod when_it_is_reopened {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = s1(&env, REOPEN);
            (env, run)
        }

        #[test]
        fn then_it_is_in_todo() {
            let (_env, run) = act();
            assert_eq!(run.json()["data"]["entry"]["status"], json!("todo"));
        }

        #[test]
        fn then_its_new_version_keeps_the_reason() {
            let (env, _) = act();
            let history = env.json(&["entry", "history", "e1"]);
            let last = history["data"]["versions"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()
                .clone();
            assert_eq!(
                last["reason"],
                json!("The owner only saw an update notice.")
            );
        }

        #[test]
        fn then_its_new_version_names_it_reopened() {
            let (env, _) = act();
            let history = env.json(&["entry", "history", "e1"]);
            let last = history["data"]["versions"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()
                .clone();
            assert!(
                last["changed"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("reopened"))
            );
        }

        #[test]
        fn then_it_has_the_next_step() {
            let (_env, run) = act();
            assert_eq!(
                run.json()["data"]["entry"]["next_step"],
                json!("Check it again.")
            );
        }
    }
}

mod given_a_check_workflow_without_its_reopen_transition {
    use super::*;

    /// [`setup`], with the reopen transition from `done` removed.
    fn without() -> Env {
        let env = setup();
        env.write(&[
            "workflow",
            "transition",
            "remove",
            "check",
            "--from",
            "done",
            "--to",
            "todo",
        ]);
        env
    }

    mod when_a_done_entry_is_reopened {
        use super::*;

        fn act() -> (Env, Run) {
            let env = without();
            let run = s1(&env, REOPEN);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_reopen_not_allowed() {
            assert_eq!(code(&act().1), json!("REOPEN_NOT_ALLOWED"));
        }

        #[test]
        fn then_it_says_the_workflow_differs_from_the_baseline() {
            let (_env, run) = act();
            assert!(
                run.json()["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("differs from the baseline")
            );
        }

        #[test]
        fn then_following_its_advice_reopens_the_entry() {
            let (env, run) = act();
            let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
            let add = message
                .split('`')
                .skip(1)
                .step_by(2)
                .find(|quoted| quoted.starts_with("orcnotes workflow transition add"))
                .unwrap()
                .to_owned();
            let words: Vec<&str> = add.split_whitespace().skip(1).collect();
            assert_eq!(env.run(&words).code, 0);
            let reopened = s1(&env, REOPEN);
            assert_eq!(reopened.json()["data"]["entry"]["status"], json!("todo"));
        }
    }
}

mod given_a_dropped_entry {
    use super::*;

    #[test]
    fn when_it_is_reopened_then_it_is_in_todo() {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "idea",
            "--workflow",
            "check",
            "--status",
            "todo",
        ]);
        env.write(&["entry", "status", "e1", "dropped", "--reason", "Not now."]);
        let run = s1(&env, REOPEN);
        assert_eq!(run.json()["data"]["entry"]["status"], json!("todo"));
    }
}

mod given_a_deleted_entry {
    use super::*;

    #[test]
    fn when_it_is_reopened_then_it_is_refused_as_deleted_advising_restore() {
        let env = setup();
        env.write(&["entry", "delete", "e1", "--reason", "Tidying up."]);
        let run = s1(&env, REOPEN);
        assert_eq!(
            (
                code(&run),
                run.json()["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("orcnotes entry restore e1 --reason <text>")
            ),
            (json!("ENTRY_DELETED"), true)
        );
    }
}

mod given_an_unfinished_entry {
    use super::*;

    #[test]
    fn when_it_is_reopened_then_it_is_refused_as_no_change() {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "open",
            "--workflow",
            "check",
            "--status",
            "doing",
        ]);
        assert_eq!(code(&s1(&env, REOPEN)), json!("NO_CHANGE"));
    }
}

mod given_a_finished_child_of_a_finished_parent {
    use super::*;

    #[test]
    fn when_the_child_is_reopened_then_it_is_refused_naming_the_parent() {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "parent",
            "--workflow",
            "check",
            "--status",
            "doing",
        ]);
        env.write(&[
            "entry",
            "add",
            "child",
            "--workflow",
            "check",
            "--status",
            "doing",
            "--part-of",
            "e1",
        ]);
        env.write(&["entry", "status", "e2", "done"]);
        env.write(&["entry", "status", "e1", "done"]);
        let run = s1(
            &env,
            &[
                "entry",
                "reopen",
                "e2",
                "--reason",
                "x",
                "--next-step",
                "Redo it.",
                "--next-by",
                "agent",
            ],
        );
        assert_eq!(code(&run), json!("ENTRY_HAS_UNFINISHED_CHILDREN"));
    }
}
