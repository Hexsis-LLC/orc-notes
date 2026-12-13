//! `HUMAN_STEP_NEEDS_HUMAN_STATUS` refusing a command that gave
//! `--next-step` quotes that step, shell-quoted, in the `entry status`
//! command its advice gives, on every path that gives one (agent-friction
//! FR-011, AC-008).

mod support;

use support::{Env, Run};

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
