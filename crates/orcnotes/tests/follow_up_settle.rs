//! A checkpoint's `log_line` item about a line naming e1 can always be
//! settled with a follow-up, even when e1 starts drifting or loses its next
//! step while the checkpoint is open: `entry next` itself goes through the
//! checkpoint hold for its entry, and a follow-up only links to the line's
//! entries, so their drift doesn't refuse it. Any other write that carries a
//! next step stays held (spec FR-043 revision 3, AC-058, AC-059; PR #38
//! review 6103602668, `log.rs:218`).
//!
//! Every test here turns off the helpers that fill in next steps and settle
//! a session's first checkpoint, so the advice is followed as written.

mod support;

use support::{Env, Run};

mod given_a_pending_log_line_item_naming_e1_which_then_drifts {
    use super::*;

    fn setup() -> Env {
        let env = open_c2_about_a_line_naming_e1();
        for n in 1..=3 {
            let text = format!("s2 looked at e1, take {n}");
            env.ok(&["--session", "s2", "log", "add", &text, "--entry", "e1"]);
        }
        env
    }

    #[test]
    fn when_s1_gives_e1_a_new_next_step_then_the_checkpoint_lets_it_through() {
        let env = setup();

        let run = attempt(&env, &next_e1("Read what s2 found"));

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_s1_edits_e1_with_a_new_next_step_then_it_is_refused_as_checkpoint_pending() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "entry",
                "edit",
                "e1",
                "--append",
                "s2 looked too.",
                "--next-step",
                "Read what s2 found",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(code(&run), "CHECKPOINT_PENDING");
    }

    #[test]
    fn when_s1_edits_e1_repeating_its_next_step_then_it_is_refused_as_checkpoint_pending() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "entry",
                "edit",
                "e1",
                "--append",
                "s2 looked too.",
                "--next-step",
                FIRST_NEXT,
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(code(&run), "CHECKPOINT_PENDING");
    }

    #[test]
    fn when_s1_settles_the_item_with_a_follow_up_then_following_any_advice_settles_it() {
        let env = setup();

        settle_with_follow_up_following_advice(&env);

        assert!(item_settled(&env, "c2.1"));
    }

    #[test]
    fn when_s1_settles_the_item_with_a_follow_up_then_e1_drifting_doesnt_refuse_it() {
        let env = setup();

        let run = attempt(&env, &SETTLE_WITH_FOLLOW_UP);

        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}

mod given_a_checkpoint_open_with_no_pending_item_about_e1 {
    use super::*;

    fn edit_with_a_new_next_step(env: &Env) -> Run {
        attempt(
            env,
            &[
                "entry",
                "edit",
                "e1",
                "--append",
                "More on A.",
                "--next-step",
                "Finish A",
                "--next-by",
                "agent",
            ],
        )
    }

    #[test]
    fn when_s1_edits_e1_with_a_new_next_step_then_it_is_refused_as_checkpoint_pending() {
        let env = open_c2_about_a_line_naming_e1();

        assert_eq!(code(&edit_with_a_new_next_step(&env)), "CHECKPOINT_PENDING");
    }

    #[test]
    fn when_s1_edits_e1_with_a_new_next_step_then_e1_keeps_its_version() {
        let env = open_c2_about_a_line_naming_e1();
        let before = env.json(&["entry", "show", "e1"])["data"]["entry"]["version"].clone();

        edit_with_a_new_next_step(&env);

        assert_eq!(
            env.json(&["entry", "show", "e1"])["data"]["entry"]["version"],
            before
        );
    }

    #[test]
    fn when_s1_moves_e1_to_doing_with_a_new_next_step_then_it_is_refused_as_checkpoint_pending() {
        let env = open_c2_about_a_line_naming_e1();

        let run = attempt(
            &env,
            &[
                "entry",
                "status",
                "e1",
                "doing",
                "--next-step",
                "Do A",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(code(&run), "CHECKPOINT_PENDING");
    }

    #[test]
    fn when_s1_runs_entry_next_on_e1_then_the_checkpoint_lets_it_through() {
        let env = open_c2_about_a_line_naming_e1();

        let run = attempt(&env, &next_e1("Finish A"));

        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}

mod given_a_pending_log_line_item_naming_e1_which_then_has_no_next_step {
    use super::*;

    /// c2 open, then e1's next step cleared, as data from before schema
    /// version 5 or a workflow-level reopen leaves it.
    fn setup() -> Env {
        let env = open_c2_about_a_line_naming_e1();
        env.sql("UPDATE entries SET next_step = NULL, next_by = NULL WHERE number = 1");
        env
    }

    #[test]
    fn when_s1_gives_e1_a_next_step_then_the_checkpoint_lets_it_through() {
        let env = setup();

        let run = attempt(&env, &next_e1("Pick it up again"));

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_s1_settles_the_item_with_a_follow_up_then_following_any_advice_settles_it() {
        let env = setup();

        settle_with_follow_up_following_advice(&env);

        assert!(item_settled(&env, "c2.1"));
    }
}

/// The next step e1 is given before c2 opens.
const FIRST_NEXT: &str = "Look at A";

/// The review's state: s1 with e1, named by a line written before e1 was
/// given its current next step, so e1 qualifies for no item; then
/// `checkpoint run` opens c2 with c2.1 the line and c2.2 the friction
/// question; and s2 started with its own first checkpoint settled, so it can
/// write about e1.
fn open_c2_about_a_line_naming_e1() -> Env {
    let mut env = Env::new();
    env.fill_next_steps = false;
    env.settle_first_checkpoints = false;
    env.ok(&["init"]);
    for session in ["s1", "s2"] {
        env.ok(&["session", "start", session, "--harness", "claude-code"]);
        env.ack_pending(session);
        settle_first_checkpoint(&env, session);
    }
    env.ok(&[
        "--session",
        "s1",
        "entry",
        "add",
        "A",
        "--workflow",
        "work",
        "--status",
        "todo",
        "--next-step",
        "Start A",
        "--next-by",
        "agent",
    ]);
    env.ok(&[
        "--session",
        "s1",
        "log",
        "add",
        "Will look at A later",
        "--entry",
        "e1",
    ]);
    env.ok(&[
        "--session",
        "s1",
        "entry",
        "next",
        "e1",
        "--next-step",
        FIRST_NEXT,
        "--next-by",
        "agent",
    ]);
    let opened = env.json(&["--session", "s1", "checkpoint", "run"]);
    let kinds: Vec<&str> = opened["checkpoint"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        (opened["checkpoint"]["id"].as_str(), kinds),
        (Some("c2"), vec!["log_line", "friction"]),
        "{opened}"
    );
    env
}

/// Opens `session`'s first checkpoint with `checkpoint run` and settles its
/// one item, the friction question, as `none`.
fn settle_first_checkpoint(env: &Env, session: &str) {
    env.ok(&["--session", session, "checkpoint", "run"]);
    env.ok(&[
        "--session",
        session,
        "checkpoint",
        "settle",
        "c1.1",
        "--outcome",
        "none",
    ]);
}

fn next_e1(text: &str) -> Vec<&str> {
    vec![
        "entry",
        "next",
        "e1",
        "--next-step",
        text,
        "--next-by",
        "agent",
    ]
}

/// Settles c2.1 with a follow-up; when that is refused, follows each
/// refusal's advice, at most three times, and settles again, failing when
/// a command the advice gives fails or the settle never succeeds.
fn settle_with_follow_up_following_advice(env: &Env) {
    for _ in 0..3 {
        let run = attempt(env, &SETTLE_WITH_FOLLOW_UP);
        if run.code == 0 {
            return;
        }
        follow(env, &advised(&run));
    }
    panic!("following the advice never let c2.1 settle");
}

/// Settles c2.1 with one follow-up in `check`.
const SETTLE_WITH_FOLLOW_UP: [&str; 15] = [
    "checkpoint",
    "settle",
    "c2.1",
    "--outcome",
    "follow-up",
    "--follow-up",
    "Look at A",
    "--follow-up-next",
    "Open A",
    "--follow-up-by",
    "agent",
    "--follow-up-workflow",
    "check",
    "--follow-up-status",
    "todo",
];

fn item_settled(env: &Env, id: &str) -> bool {
    let shown = env.json(&["--session", "s1", "checkpoint", "show", "c2"]);
    shown["data"]["checkpoint"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["id"] == id && item["state"] == "settled")
}

/// Runs a command as s1 with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn code(run: &Run) -> String {
    run.json()["error"]["code"]
        .as_str()
        .unwrap_or("")
        .to_owned()
}

/// Each `orcnotes ...` command quoted in a refusal's message, in order.
fn advised(run: &Run) -> Vec<String> {
    run.json()["error"]["message"]
        .as_str()
        .unwrap_or("")
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with("orcnotes "))
        .map(str::to_owned)
        .collect()
}

/// Runs each command, requiring success, with a value for each placeholder.
fn follow(env: &Env, commands: &[String]) {
    assert!(!commands.is_empty(), "the refusal gave no advice");
    for command in commands {
        let mut words = vec!["--json"];
        words.extend(command.split_whitespace().skip(1).map(|word| match word {
            "<text>" => "following the advice",
            "<owner>" => "agent",
            "<title>" => "Follow the advice up",
            "<workflow>" => "check",
            "<status>" => "todo",
            word => word,
        }));
        let run = env.run(&words);
        assert_eq!(
            run.code, 0,
            "`{command}` failed: {}{}",
            run.stdout, run.stderr
        );
    }
}
