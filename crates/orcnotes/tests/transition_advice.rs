//! `TRANSITION_NOT_ALLOWED` gives the shortest path of the workflow's
//! transitions to the status asked for, as the `entry status` commands to
//! run in order with the flags each move needs, and the `workflow
//! transition add` command that makes it one move; without a path, the add
//! command alone (agent-friction FR-010, AC-007).

mod support;

use serde_json::Value;
use support::{Env, Run, noted, shell_words};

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
                let filled = filled(command);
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

mod given_e1_done_and_moved_to_needs_human {
    use super::*;

    fn setup() -> (Env, Run) {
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
        let refused = move_to(&env, "needs-human");
        (env, refused)
    }

    // Review round 1 of #223, M2: a transition out of a finished status
    // reopens, so the one the refusal advises requires a reason.
    #[test]
    fn then_its_add_transition_command_requires_a_reason() {
        let (_, refused) = setup();
        assert_eq!(
            refused.json()["error"]["details"]["add_transition"],
            "orcnotes workflow transition add work --from done --to needs-human --requires-reason --session s1"
        );
    }

    mod when_the_add_command_is_run_then_the_move_without_a_reason {
        use super::*;

        fn act() -> Run {
            let (env, refused) = setup();
            let add = refused.json()["error"]["details"]["add_transition"]
                .as_str()
                .unwrap()
                .to_owned();
            let added = run_command(&env, &add);
            assert_eq!(added.code, 0, "{}", added.stdout);
            run_command(
                &env,
                &filled(
                    "orcnotes --json --session s1 entry status e1 needs-human --human-note-file <path> --next-step <text> --next-by human",
                ),
            )
        }

        #[test]
        fn then_the_move_is_refused_as_reason_required() {
            assert_eq!(act().json()["error"]["code"], "REASON_REQUIRED");
        }
    }
}

// Review round 1 of #223, M3: a path never passes through a finished
// status or one that needs the human.
mod given_e1_in_doing_and_moved_to_todo {
    use super::*;

    fn act() -> Run {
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
        move_to(&env, "todo")
    }

    #[test]
    fn then_its_details_give_no_path_through_a_finished_status() {
        assert_eq!(act().json()["error"]["details"]["path"], Value::Null);
    }

    #[test]
    fn then_its_only_command_is_the_add_transition_command() {
        assert_eq!(
            commands(&act()),
            ["orcnotes workflow transition add work --from doing --to todo --session s1"]
        );
    }
}

mod given_a_status_reached_only_through_needs_human {
    use super::*;

    /// `review` in `work`, reached only from `needs-human`, and e1 in
    /// `doing`.
    fn act() -> Run {
        let env = Env::with_session();
        env.write(&[
            "workflow",
            "status",
            "add",
            "work",
            "review",
            "--group",
            "in_progress",
        ]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "work",
            "--from",
            "needs-human",
            "--to",
            "review",
        ]);
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        move_to(&env, "review")
    }

    #[test]
    fn then_its_details_give_no_path_through_needs_human() {
        assert_eq!(act().json()["error"]["details"]["path"], Value::Null);
    }

    #[test]
    fn then_its_only_command_is_the_add_transition_command() {
        assert_eq!(
            commands(&act()),
            ["orcnotes workflow transition add work --from doing --to review --session s1"]
        );
    }
}

// Review round 1 of #223, M1: names that need quoting are quoted.
mod given_a_status_named_in_review {
    use super::*;

    /// `in review` in `work`, reached from `doing`, and e1 in `todo`.
    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "workflow",
            "status",
            "add",
            "work",
            "in review",
            "--group",
            "in_progress",
        ]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "work",
            "--from",
            "doing",
            "--to",
            "in review",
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

    #[test]
    fn when_the_paths_commands_are_run_then_the_entry_is_in_review() {
        let env = setup();
        let refused = move_to(&env, "in review");
        for command in commands(&refused) {
            if command.contains(" transition add ") {
                continue;
            }
            let command = filled(&command);
            let run = run_command(&env, &command);
            assert_eq!(run.code, 0, "{command}: {}", run.stdout);
        }

        assert_eq!(status_of(&env), "in review");
    }

    #[test]
    fn when_the_add_command_is_run_then_the_move_succeeds() {
        let env = setup();
        let refused = move_to(&env, "in review");
        let add = refused.json()["error"]["details"]["add_transition"]
            .as_str()
            .unwrap()
            .to_owned();
        let added = run_command(&env, &add);
        assert_eq!(added.code, 0, "{add}: {}", added.stdout);

        let run = move_to(&env, "in review");

        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}

// Review round 2 of #223, L1: a name starting with `-` would read as a
// flag, so the advice gives a flag's value after `=` and positional
// arguments after `--`.
mod given_a_status_named_dash_x_reached_from_doing {
    use super::*;

    /// `-x` in `work`, reached from `doing`, and e1 in `todo`.
    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "workflow",
            "status",
            "add",
            "--group",
            "in_progress",
            "--",
            "work",
            "-x",
        ]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "work",
            "--from",
            "doing",
            "--to=-x",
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

    /// Moves e1 to `-x` with a next step.
    fn move_to_dash_x(env: &Env) -> Run {
        env.run(&[
            "--json",
            "--session",
            "s1",
            "entry",
            "status",
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
            "--",
            "e1",
            "-x",
        ])
    }

    #[test]
    fn then_its_path_gives_the_status_after_a_double_dash() {
        let env = setup();

        let refused = move_to_dash_x(&env);

        assert_eq!(
            commands(&refused),
            [
                "orcnotes entry status e1 doing --next-step <text> --next-by <owner> --session s1",
                "orcnotes entry status --next-step <text> --next-by <owner> --session s1 -- e1 -x",
                "orcnotes workflow transition add work --from todo --to=-x --session s1",
            ]
        );
    }

    #[test]
    fn when_the_paths_commands_are_run_then_the_entry_is_in_dash_x() {
        let env = setup();
        let refused = move_to_dash_x(&env);
        for command in commands(&refused) {
            if command.contains(" transition add ") {
                continue;
            }
            let command = filled(&command);
            let run = run_command(&env, &command);
            assert_eq!(run.code, 0, "{command}: {}{}", run.stdout, run.stderr);
        }

        assert_eq!(status_of(&env), "-x");
    }

    #[test]
    fn when_the_add_command_is_run_then_the_move_succeeds() {
        let env = setup();
        let refused = move_to_dash_x(&env);
        let add = refused.json()["error"]["details"]["add_transition"]
            .as_str()
            .unwrap()
            .to_owned();
        let added = run_command(&env, &add);
        assert_eq!(added.code, 0, "{add}: {}{}", added.stdout, added.stderr);

        let run = move_to_dash_x(&env);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    mod when_e1_in_dash_x_is_moved_to_done {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            env.write(&["entry", "status", "e1", "doing"]);
            let moved = move_to_dash_x(&env);
            assert_eq!(moved.code, 0, "{}", moved.stdout);
            let run = move_to(&env, "done");
            (env, run)
        }

        #[test]
        fn then_its_add_command_gives_the_from_status_after_an_equals_sign() {
            let (_, run) = act();
            assert_eq!(
                run.json()["error"]["details"]["add_transition"],
                "orcnotes workflow transition add work --from=-x --to done --session s1"
            );
        }

        #[test]
        fn then_after_its_add_command_the_move_succeeds() {
            let (env, run) = act();
            let add = run.json()["error"]["details"]["add_transition"]
                .as_str()
                .unwrap()
                .to_owned();
            let added = run_command(&env, &add);
            assert_eq!(added.code, 0, "{add}: {}{}", added.stdout, added.stderr);

            let moved = move_to(&env, "done");

            assert_eq!(moved.code, 0, "{}", moved.stdout);
        }
    }
}

// Review round 2 of #223, L2: a backtick in a name would end a
// single-backtick span early, so those commands take two-backtick spans.
mod given_a_status_with_a_backtick_reached_from_doing {
    use super::*;

    const STATUS: &str = "in`review";

    /// `in`review` in `work`, reached from `doing`, and e1 in `todo`.
    fn setup() -> (Env, Run) {
        let env = Env::with_session();
        env.write(&[
            "workflow",
            "status",
            "add",
            "work",
            STATUS,
            "--group",
            "in_progress",
        ]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "work",
            "--from",
            "doing",
            "--to",
            STATUS,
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
        let refused = move_to(&env, STATUS);
        (env, refused)
    }

    const MOVE: &str =
        "orcnotes entry status e1 'in`review' --next-step <text> --next-by <owner> --session s1";
    const ADD: &str =
        "orcnotes workflow transition add work --from todo --to 'in`review' --session s1";

    #[test]
    fn then_its_move_into_it_is_in_a_two_backtick_span() {
        let (_, refused) = setup();
        let message = message(&refused);
        assert!(message.contains(&format!("``{MOVE}``")), "{message}");
    }

    #[test]
    fn then_its_add_command_is_in_a_two_backtick_span() {
        let (_, refused) = setup();
        let message = message(&refused);
        assert!(message.contains(&format!("``{ADD}``")), "{message}");
    }

    #[test]
    fn then_its_move_out_of_todo_keeps_a_one_backtick_span() {
        let (_, refused) = setup();
        let message = message(&refused);
        assert!(
            message.contains(
                "run `orcnotes entry status e1 doing --next-step <text> --next-by <owner> --session s1`, then"
            ),
            "{message}"
        );
    }

    #[test]
    fn when_the_paths_commands_are_run_then_the_entry_is_in_it() {
        let (env, _) = setup();
        for command in [
            "orcnotes entry status e1 doing --next-step <text> --next-by <owner> --session s1",
            MOVE,
        ] {
            let command = filled(command);
            let run = run_command(&env, &command);
            assert_eq!(run.code, 0, "{command}: {}{}", run.stdout, run.stderr);
        }

        assert_eq!(status_of(&env), STATUS);
    }

    #[test]
    fn when_the_add_command_is_run_then_the_move_succeeds() {
        let (env, _) = setup();
        let added = run_command(&env, ADD);
        assert_eq!(added.code, 0, "{}{}", added.stdout, added.stderr);

        let run = move_to(&env, STATUS);

        assert_eq!(run.code, 0, "{}", run.stdout);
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

/// Runs `command`, an `orcnotes` command line split as a shell splits it,
/// writing a human note file for `--human-note-file <path>`.
fn run_command(env: &Env, command: &str) -> Run {
    let note = env.outside().join("note.md");
    std::fs::write(&note, noted("Approve the release.")).unwrap();
    let command = command.replace("<path>", note.to_str().unwrap());
    let words = shell_words(&command);
    let args: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
    env.run(&args)
}

/// `command` with real values in place of `<text>` and `<owner>`.
fn filled(command: &str) -> String {
    command
        .replace("<text>", "'Ship it now.'")
        .replace("<owner>", "agent")
}

fn status_of(env: &Env) -> String {
    env.json(&["entry", "show", "e1"])["data"]["entry"]["status"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}
