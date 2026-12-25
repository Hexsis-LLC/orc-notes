//! `HUMAN_STEP_NEEDS_HUMAN_STATUS` refusing a command that gave
//! `--next-step` quotes that step, shell-quoted, in the `entry status`
//! command its advice gives, on every path that gives one (agent-friction
//! FR-011, AC-008).

mod support;

use support::{Env, Run, noted, shell_words};

const STEP: &str = "Ask the user about it";
const QUOTED: &str = "--next-step 'Ask the user about it'";

/// Session s1 holding e1 "Ship" in `work`/`doing`.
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
    env
}

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn message(run: &Run) -> String {
    let refused = run.json();
    assert_eq!(
        refused["error"]["code"], "HUMAN_STEP_NEEDS_HUMAN_STATUS",
        "{refused}"
    );
    refused["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

mod given_e1_in_doing {
    use super::*;

    #[test]
    fn when_entry_next_gives_the_human_a_step_then_its_advice_quotes_the_step() {
        let env = setup();
        let run = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                STEP,
                "--next-by",
                "human",
            ],
        );
        assert!(message(&run).contains(QUOTED), "{}", message(&run));
    }

    #[test]
    fn when_entry_edit_gives_the_human_a_step_then_its_advice_quotes_the_step() {
        let env = setup();
        let run = s1(
            &env,
            &[
                "entry",
                "edit",
                "e1",
                "--next-step",
                STEP,
                "--next-by",
                "human",
            ],
        );
        assert!(message(&run).contains(QUOTED), "{}", message(&run));
    }

    #[test]
    fn when_entry_status_gives_the_human_a_step_then_its_advice_quotes_the_step() {
        let env = setup();
        let run = s1(
            &env,
            &[
                "entry",
                "status",
                "e1",
                "waiting",
                "--next-step",
                STEP,
                "--next-by",
                "human",
            ],
        );
        assert!(message(&run).contains(QUOTED), "{}", message(&run));
    }

    #[test]
    fn when_entry_workflow_gives_the_human_a_step_then_its_advice_quotes_the_step() {
        let env = setup();
        let run = s1(
            &env,
            &[
                "entry",
                "workflow",
                "e1",
                "question",
                "--status",
                "open",
                "--next-step",
                STEP,
                "--next-by",
                "human",
            ],
        );
        assert!(message(&run).contains(QUOTED), "{}", message(&run));
    }

    #[test]
    fn when_a_step_with_a_quote_is_given_then_its_advice_quotes_it_for_the_shell() {
        let env = setup();
        let run = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Ask for the user's OK",
                "--next-by",
                "human",
            ],
        );
        assert!(
            message(&run).contains(r"--next-step 'Ask for the user'\''s OK'"),
            "{}",
            message(&run)
        );
    }

    // Review round 1 of #223, L2: a backtick in the step would end a
    // one-backtick code span early, so the command takes a two-backtick one.
    #[test]
    fn when_a_step_with_a_backtick_is_given_then_its_advice_holds_the_whole_command_in_one_span() {
        let env = setup();
        let run = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Run `task check`",
                "--next-by",
                "human",
            ],
        );
        assert!(
            message(&run).contains(
                "``orcnotes entry status e1 needs-human --human-note-file <path> --next-step 'Run `task check`' --next-by human --session s1``"
            ),
            "{}",
            message(&run)
        );
    }
}

mod given_e1_deleted_while_in_doing {
    use super::*;

    #[test]
    fn when_entry_restore_gives_the_human_a_step_then_its_advice_quotes_the_step() {
        let env = setup();
        // Deleted while unfinished, as only a database from before the
        // guards holds one.
        env.sql(
            "UPDATE entries SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE number = 1;",
        );
        let run = s1(
            &env,
            &[
                "entry",
                "restore",
                "e1",
                "--reason",
                "Needed after all.",
                "--next-step",
                STEP,
                "--next-by",
                "human",
            ],
        );
        assert!(message(&run).contains(QUOTED), "{}", message(&run));
    }
}

mod given_e1_done_with_a_transition_from_done_to_needs_human {
    use super::*;

    #[test]
    fn when_entry_reopen_gives_the_human_a_step_then_its_advice_quotes_the_step() {
        let env = setup();
        env.write(&["entry", "status", "e1", "done"]);
        // A transition the advice can move it along, so it gives an
        // `entry status` command.
        env.write(&[
            "workflow",
            "transition",
            "add",
            "work",
            "--from",
            "done",
            "--to",
            "needs-human",
        ]);
        let run = s1(
            &env,
            &[
                "entry",
                "reopen",
                "e1",
                "--reason",
                "Not finished.",
                "--next-step",
                STEP,
                "--next-by",
                "human",
            ],
        );
        assert!(message(&run).contains(QUOTED), "{}", message(&run));
    }
}

/// Runs `command`, an `orcnotes` command line split as a shell splits it,
/// writing a human note file for `--human-note-file <path>`.
fn run_command(env: &Env, command: &str) -> Run {
    let note = env.outside().join("note.md");
    std::fs::write(&note, noted("Approve it.")).unwrap();
    // Quoted, as a shell takes the backslashes out of a bare Windows path.
    let command = command.replace("<path>", &format!("'{}'", note.display()));
    let words = shell_words(&command);
    let args: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
    env.run(&args)
}

/// The command in the one code span of `advice` that starts with `start`,
/// in one backtick or two.
fn advised(advice: &str, start: &str) -> String {
    let at = advice.find(start).unwrap_or_else(|| panic!("{advice}"));
    let end = advice[at..].find('`').map(|end| at + end).unwrap();
    advice[at..end].to_owned()
}

// Review round 2 of #223, L1: a status starting with `-` goes after `--`.
mod given_a_workflow_whose_status_needing_the_human_is_dash_x {
    use super::*;

    /// Workflow `w`: `doing`, `-x` (waiting, needs the human), and `done`,
    /// with `doing` to `-x` and back and any status to `done`; e1 in `doing`.
    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&["workflow", "create", "w"]);
        env.write(&["workflow", "status", "add", "w", "done", "--group", "done"]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "w",
            "--from",
            "any",
            "--to",
            "done",
        ]);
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
            "workflow",
            "status",
            "add",
            "--group",
            "waiting",
            "--needs-human",
            "--",
            "w",
            "-x",
        ]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "w",
            "--from",
            "doing",
            "--to=-x",
        ]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "w",
            "--from=-x",
            "--to",
            "doing",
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
    fn when_the_advised_move_is_run_then_the_entry_is_in_dash_x() {
        let env = setup();
        let refused = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                STEP,
                "--next-by",
                "human",
            ],
        );
        let command = advised(&message(&refused), "orcnotes entry status ");

        run_command(&env, &command);

        assert_eq!(status_of(&env, "e1"), "-x");
    }

    #[test]
    fn when_a_step_starting_with_a_dash_is_given_then_the_advised_move_runs() {
        let env = setup();
        let refused = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step=- Ask the user",
                "--next-by",
                "human",
            ],
        );
        let command = advised(&message(&refused), "orcnotes entry status ");

        let run = run_command(&env, &command);

        assert_eq!(run.code, 0, "{command}: {}{}", run.stdout, run.stderr);
    }
}

// Review round 2 of #223: a transition out of a finished status reopens, so
// the one the advice adds requires a reason, as in TRANSITION_NOT_ALLOWED.
mod given_e1_done_with_no_transition_from_done_to_needs_human {
    use super::*;

    fn refused(env: &Env) -> Run {
        env.write(&["entry", "status", "e1", "done"]);
        s1(
            env,
            &[
                "entry",
                "reopen",
                "e1",
                "--reason",
                "Not finished.",
                "--next-step",
                STEP,
                "--next-by",
                "human",
            ],
        )
    }

    #[test]
    fn when_entry_reopen_gives_the_human_a_step_then_its_add_command_requires_a_reason() {
        let env = setup();

        let advice = message(&refused(&env));

        assert!(
            advice.contains(
                "`orcnotes workflow transition add work --from done --to needs-human --requires-reason --session s1`"
            ),
            "{advice}"
        );
    }

    #[test]
    fn when_its_add_command_is_run_then_the_move_without_a_reason_is_refused_as_reason_required() {
        let env = setup();
        let advice = message(&refused(&env));
        let add = advised(&advice, "orcnotes workflow transition add ");
        let added = run_command(&env, &add);
        assert_eq!(added.code, 0, "{add}: {}{}", added.stdout, added.stderr);

        let run = run_command(
            &env,
            "orcnotes --json --session s1 entry status e1 needs-human --human-note-file <path> --next-step 'Ask the user about it' --next-by human",
        );

        assert_eq!(
            run.json()["error"]["code"],
            "REASON_REQUIRED",
            "{}",
            run.stdout
        );
    }
}

fn status_of(env: &Env, entry: &str) -> String {
    env.json(&["entry", "show", entry])["data"]["entry"]["status"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

// Review round 3 of #223, L1: the advice that names no status yet, after a
// workflow move or for a follow-up, puts its flags first and the entry and
// status after `--`, so a status starting with `-` can take the placeholder.
mod given_a_workflow_whose_status_needing_the_human_is_dash_human {
    use super::*;

    /// e1 in `work`/`doing`, and workflow `w`: `doing`, `-human` (waiting,
    /// needs the human), and `done`, with `doing` to `-human` and back and
    /// any status to `done`.
    fn setup() -> Env {
        let env = super::setup();
        env.write(&["workflow", "create", "w"]);
        env.write(&["workflow", "status", "add", "w", "done", "--group", "done"]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "w",
            "--from",
            "any",
            "--to",
            "done",
        ]);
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
            "workflow",
            "status",
            "add",
            "--group",
            "waiting",
            "--needs-human",
            "--",
            "w",
            "-human",
        ]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "w",
            "--from",
            "doing",
            "--to=-human",
        ]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "w",
            "--from=-human",
            "--to",
            "doing",
        ]);
        env
    }

    #[test]
    fn when_a_workflow_move_is_refused_then_the_advised_move_with_dash_human_moves_the_entry() {
        let env = setup();
        let refused = s1(
            &env,
            &[
                "entry",
                "workflow",
                "e1",
                "w",
                "--status",
                "doing",
                "--next-step",
                STEP,
                "--next-by",
                "human",
            ],
        );
        let command =
            advised(&message(&refused), "orcnotes entry status ").replace("<status>", "-human");
        // The advice's first half: the move, with the step given to the agent.
        s1(
            &env,
            &[
                "entry",
                "workflow",
                "e1",
                "w",
                "--status",
                "doing",
                "--next-step",
                "Ask soon.",
                "--next-by",
                "agent",
            ],
        );

        run_command(&env, &command);

        assert_eq!(status_of(&env, "e1"), "-human");
    }

    #[test]
    fn when_a_human_follow_up_is_refused_then_the_advised_move_with_dash_human_moves_it() {
        let env = setup();
        let follow_up = |by: &str| {
            s1(
                &env,
                &[
                    "log",
                    "add",
                    "Will ask the user.",
                    "--follow-up",
                    "Ask the user",
                    "--follow-up-next",
                    STEP,
                    "--follow-up-by",
                    by,
                    "--follow-up-workflow",
                    "w",
                    "--follow-up-status",
                    "doing",
                ],
            )
        };
        let refused = follow_up("human");
        let command = advised(&message(&refused), "orcnotes entry status ")
            .replace("<entry>", "e2")
            .replace("<status>", "-human");
        // The advice's first half: the follow-up, created for the agent.
        let created = follow_up("agent");
        assert_eq!(created.code, 0, "{}", created.stdout);

        run_command(&env, &command);

        assert_eq!(status_of(&env, "e2"), "-human");
    }
}

// Review round 3 of #223, L2: the advised move gives `--reason` when the
// transition it uses requires one.
mod given_e1_done_with_a_transition_to_needs_human_that_requires_a_reason {
    use super::*;

    fn refused(env: &Env) -> Run {
        env.write(&["entry", "status", "e1", "done"]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "work",
            "--from",
            "done",
            "--to",
            "needs-human",
            "--requires-reason",
        ]);
        s1(
            env,
            &[
                "entry",
                "reopen",
                "e1",
                "--reason",
                "Not finished.",
                "--next-step",
                STEP,
                "--next-by",
                "human",
            ],
        )
    }

    #[test]
    fn when_entry_reopen_gives_the_human_a_step_then_the_advised_move_gives_a_reason() {
        let env = setup();

        let command = advised(&message(&refused(&env)), "orcnotes entry status ");

        assert!(command.contains(" --reason <text> "), "{command}");
    }

    #[test]
    fn when_the_advised_move_is_run_with_a_reason_then_the_entry_is_in_needs_human() {
        let env = setup();
        let command = advised(&message(&refused(&env)), "orcnotes entry status ")
            .replace("<text>", "'Still needs the user.'");

        run_command(&env, &command);

        assert_eq!(status_of(&env, "e1"), "needs-human");
    }
}
