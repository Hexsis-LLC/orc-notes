//! A command with a placeholder that the reader fills from names the same
//! refusal lists parses with a listed name that starts with `-`
//! (agent-paper-cuts FR-020; review round 1 of #419, part A).
#![cfg(unix)]

mod support;

use support::Env;
use support::advice::{commands_in, parse_error};
use support::linked::working;
use support::sync_service::SyncService;

const SESSION: &str = "-Release 0.9";

mod given_a_workflow_whose_done_status_starts_with_a_dash {
    use super::*;

    const DROPPED: &str = "-dropped";

    /// Workflow `w`, with e1 in `doing` and [`DROPPED`] its one done status.
    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&["workflow", "create", "w"]);
        env.write(&[
            "workflow", "status", "add", "--group", "done", "--", "w", DROPPED,
        ]);
        let to = format!("--to={DROPPED}");
        env.write(&["workflow", "transition", "add", "w", "--from", "any", &to]);
        env.write(&[
            "workflow",
            "status",
            "add",
            "w",
            "doing",
            "--group",
            "in_progress",
        ]);
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "w",
            "--status",
            "doing",
        ]);
        env
    }

    #[test]
    fn when_an_unfinished_entry_is_deleted_then_the_command_that_drops_it_parses_with_that_status()
    {
        let env = setup();
        let refused = env.run(&["--session", "s1", "entry", "delete", "e1", "--reason", "x"]);
        assert_parses(&refused.stderr, "entry status", ("<status>", DROPPED));
    }

    #[test]
    fn when_its_only_way_to_done_is_removed_then_the_transition_advised_parses_with_that_status() {
        let env = setup();
        let to = format!("--to={DROPPED}");
        let refused = env.run(&[
            "--session",
            "s1",
            "workflow",
            "transition",
            "remove",
            "w",
            "--from",
            "any",
            &to,
        ]);
        assert_parses(&refused.stderr, "transition add", ("<status>", DROPPED));
    }
}

/// e1 and e2 of [`SESSION`], both of which a log line then names.
mod given_two_entries_of_a_session_whose_name_starts_with_a_dash {
    use super::*;

    fn setup() -> Env {
        let mut env = Env::with_session();
        env.settle_first_checkpoints = false;
        env.ok(&[
            "session",
            "start",
            "--harness",
            "claude-code",
            "--",
            SESSION,
        ]);
        env.settle_first_checkpoint(SESSION);
        env.sql("DELETE FROM pending_instructions");
        for title in ["One", "Two"] {
            let run = in_session(
                &env,
                &[
                    "entry",
                    "add",
                    title,
                    "--workflow",
                    "work",
                    "--status",
                    "todo",
                    "--next-step",
                    "Carry on.",
                    "--next-by",
                    "agent",
                ],
            );
            assert_eq!(run.code, 0, "{}", run.stderr);
        }
        env
    }

    fn in_session(env: &Env, args: &[&str]) -> support::Run {
        env.run(&[&["--session=-Release 0.9"], args].concat())
    }

    fn name_both(env: &Env) -> String {
        in_session(
            env,
            &[
                "log",
                "add",
                "About both.",
                "--entry",
                "e1",
                "--entry",
                "e2",
            ],
        )
        .stderr
    }

    #[test]
    fn when_both_are_moved_to_done_with_open_items_then_the_tick_advised_parses_with_that_session()
    {
        let env = setup();
        for entry in ["e1", "e2"] {
            let added = in_session(&env, &["entry", "checklist", "add", entry, "Try it"]);
            assert_eq!(added.code, 0, "{}", added.stderr);
        }

        let finish = [
            "workflow",
            "move-entries",
            "--from",
            "work:todo",
            "--to",
            "work:done",
            "--reason",
            "x",
        ];
        let refused = in_session(&env, &finish);

        assert_parses(&refused.stderr, "checklist tick", ("<session>", SESSION));
    }

    mod when_a_line_names_both_while_they_drift {
        use super::*;

        fn act() -> String {
            let env = setup();
            for _ in 0..3 {
                name_both(&env);
            }
            name_both(&env)
        }

        #[test]
        fn then_the_command_that_gives_a_new_step_parses_with_that_session() {
            assert_parses(&act(), "--next-by", ("<session>", SESSION));
        }

        #[test]
        fn then_the_command_that_confirms_the_step_parses_with_that_session() {
            assert_parses(&act(), "--still-current", ("<session>", SESSION));
        }
    }

    #[test]
    fn when_a_line_names_both_with_no_next_step_then_the_command_that_gives_one_parses_with_that_session()
     {
        let env = setup();
        env.sql("UPDATE entries SET next_step = NULL, next_by = NULL");
        assert_parses(&name_both(&env), "--next-by", ("<session>", SESSION));
    }
}

mod given_a_connected_machine_whose_name_starts_with_a_dash {
    use super::*;

    #[test]
    fn when_a_subagents_step_names_no_machine_then_the_flag_advised_takes_that_name() {
        let service = SyncService::start();
        let env = working(&service, "mac", None);
        let _other = working(&service, "-Ana", None);
        env.ok(&["sync", "now"]);

        let refused = env.run(&[
            "--session",
            "s1",
            "entry",
            "next",
            "e1",
            "--next-step",
            "x",
            "--next-by",
            "subagent",
        ]);

        assert!(
            refused.stderr.contains("add `--runs-on=<machine>`"),
            "{}",
            refused.stderr
        );
    }
}

/// Checks that the command of `text` that holds `part` parses with `name`
/// for each `placeholder`, quoted as a shell needs it.
fn assert_parses(text: &str, part: &str, (placeholder, name): (&str, &str)) {
    let holds = |command: &String| command.contains(part) && command.contains(placeholder);
    let command = commands_in(text).into_iter().find(holds);
    let command = command.unwrap_or_else(|| panic!("no `{part}` with {placeholder}: {text}"));
    let filled = command.replace(placeholder, &format!("'{name}'"));
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(parse_error(&filled, dir.path()), None);
}
