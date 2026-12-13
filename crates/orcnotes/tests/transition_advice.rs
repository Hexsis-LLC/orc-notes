//! `TRANSITION_NOT_ALLOWED` gives the shortest path of the workflow's
//! transitions to the status asked for, as the `entry status` commands to
//! run in order with the flags each move needs, and the `workflow
//! transition add` command that makes it one move; without a path, the add
//! command alone (agent-friction FR-010, AC-007).

mod support;

use serde_json::Value;
use support::{Env, Run, noted};

const ADD: &str = "orcnotes workflow transition add work --from needs-human --to done --session s1";

mod given_e1_in_needs_human {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env.write(&[
            "entry",
            "status",
            "e1",
            "needs-human",
            "--human-note",
            &noted("Approve the release."),
            "--next-step",
            "Approve it.",
            "--next-by",
            "human",
        ]);
        env
    }

    mod when_it_is_moved_to_done {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = move_to(&env, "done");
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_transition_not_allowed() {
            let (_, run) = act();
            assert_eq!(run.json()["error"]["code"], "TRANSITION_NOT_ALLOWED");
        }

        #[test]
        fn then_its_details_give_the_path_through_doing() {
            let (_, run) = act();
            assert_eq!(
                run.json()["error"]["details"]["path"],
                serde_json::json!(["needs-human", "doing", "done"])
            );
        }

        #[test]
        fn then_its_details_give_the_add_transition_command() {
            let (_, run) = act();
            assert_eq!(run.json()["error"]["details"]["add_transition"], ADD);
        }

        #[test]
        fn then_its_message_gives_the_paths_commands_in_order_then_the_add_command() {
            let (_, run) = act();
            assert_eq!(
                commands(&run),
                [
                    "orcnotes entry status e1 doing --next-step <text> --next-by <owner> --session s1",
                    "orcnotes entry status e1 done --session s1",
                    ADD,
                ]
            );
        }

        #[test]
        fn then_its_message_says_the_workflow_is_the_agents_to_shape() {
            let (_, run) = act();
            assert!(
                message(&run).contains("yours to shape"),
                "{}",
                message(&run)
            );
        }

        #[test]
        fn then_the_entry_stays_in_needs_human() {
            let (env, _) = act();
            assert_eq!(status_of(&env), "needs-human");
        }
    }

    mod when_its_add_command_is_run_then_the_move_again {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let refused = move_to(&env, "done");
            let add = run_command(&env, &commands(&refused)[2]);
            assert_eq!(add.code, 0, "{}", add.stderr);
            let run = move_to(&env, "done");
            (env, run)
        }

        #[test]
        fn then_the_move_succeeds() {
            let (_, run) = act();
            assert_eq!(run.code, 0, "{}", run.stdout);
        }

        #[test]
        fn then_the_entry_is_done() {
            let (env, _) = act();
            assert_eq!(status_of(&env), "done");
        }
    }

    mod when_its_paths_commands_are_run_with_real_values {
        use super::*;

        fn act() -> Env {
            let env = setup();
            let refused = move_to(&env, "done");
            for command in &commands(&refused)[..2] {
                let filled = command
                    .replace("<text>", "'Ship it now.'")
                    .replace("<owner>", "agent");
                let run = run_command(&env, &filled);
                assert_eq!(run.code, 0, "{filled}: {}", run.stdout);
            }
            env
        }

        #[test]
        fn then_the_entry_is_done() {
            assert_eq!(status_of(&act()), "done");
        }
    }
}

mod given_e1_done {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "status", "e1", "done"]);
        env
    }

    mod when_it_is_moved_to_needs_human {
        use super::*;

        fn act() -> Run {
            move_to(&setup(), "needs-human")
        }

        #[test]
        fn then_each_move_of_the_path_has_the_flags_it_needs() {
            assert_eq!(
                commands(&act())[..2],
                [
                    "orcnotes entry status e1 doing --reason <text> --next-step <text> --next-by <owner> --session s1",
                    "orcnotes entry status e1 needs-human --human-note-file <path> --next-step <text> --next-by <owner> --session s1",
                ]
            );
        }
    }
}

mod given_a_status_no_transition_reaches {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "workflow", "status", "add", "work", "parked", "--group", "waiting",
        ]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "work",
            "--from",
            "parked",
            "--to",
            "doing",
        ]);
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env
    }

    mod when_an_entry_is_moved_there {
        use super::*;

        fn act() -> Run {
            move_to(&setup(), "parked")
        }

        #[test]
        fn then_its_only_command_is_the_add_transition_command() {
            assert_eq!(
                commands(&act()),
                ["orcnotes workflow transition add work --from todo --to parked --session s1"]
            );
        }

        #[test]
        fn then_its_details_give_no_path() {
            assert_eq!(act().json()["error"]["details"]["path"], Value::Null);
        }

        #[test]
        fn then_it_still_lists_the_allowed_statuses() {
            let message = message(&act());
            assert!(
                message
                    .contains("can't move from 'todo' to 'parked'; it can move to doing, dropped"),
                "{message}"
            );
        }
    }
}

fn move_to(env: &Env, status: &str) -> Run {
    env.run(&["--json", "--session", "s1", "entry", "status", "e1", status])
}

fn message(run: &Run) -> String {
    run.json()["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// The backticked commands of a refusal's message, in order.
fn commands(run: &Run) -> Vec<String> {
    message(run)
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|part| part.starts_with("orcnotes "))
        .map(str::to_owned)
        .collect()
}

/// Runs `command`, an `orcnotes` command line whose quoted words are single
/// quoted, writing a human note file for `--human-note-file <path>`.
fn run_command(env: &Env, command: &str) -> Run {
    let note = env.outside().join("note.md");
    std::fs::write(&note, noted("Approve the release.")).unwrap();
    let command = command.replace("<path>", note.to_str().unwrap());
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    for c in command.chars() {
        match c {
            '\'' => quoted = !quoted,
            ' ' if !quoted => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            c => word.push(c),
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    let args: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
    env.run(&args)
}

fn status_of(env: &Env) -> String {
    env.json(&["entry", "show", "e1"])["data"]["entry"]["status"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}
