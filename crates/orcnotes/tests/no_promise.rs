//! `orcnotes log add <text> --no-promise`: a line that declares it promises
//! nothing, kept with the line, which no later checkpoint raises; and a
//! `log add` that declares its promise, with `--no-promise` or a
//! `--follow-up`, going through an open checkpoint while every other hold
//! still applies (agent-friction FR-018, FR-019, AC-013).

mod support;

use serde_json::Value;
use support::{Env, Run};

const FOLLOW_UP: &[&str] = &[
    "--follow-up",
    "Write the docs",
    "--follow-up-next",
    "Draft them.",
    "--follow-up-by",
    "agent",
    "--follow-up-workflow",
    "work",
    "--follow-up-status",
    "todo",
];

/// Every line of the log, oldest first, as `orcnotes log --json` gives them.
fn lines(env: &Env) -> Vec<Value> {
    env.json(&["log", "--limit", "1000"])["data"]["log_lines"]
        .as_array()
        .unwrap()
        .clone()
}

/// The line whose text is `text`.
fn line(env: &Env, text: &str) -> Value {
    lines(env)
        .into_iter()
        .find(|line| line["text"] == text)
        .unwrap_or_default()
}

/// `log add <text>` in s1, with `extra` after it, as JSON.
fn log(env: &Env, text: &str, extra: &[&str]) -> Run {
    let mut args = vec!["--json", "--session", "s1", "log", "add", text];
    args.extend_from_slice(extra);
    env.run(&args)
}

mod given_a_session {
    use super::*;

    mod when_a_line_is_written_with_no_promise {
        use super::*;

        fn act() -> (Env, Run) {
            let env = Env::with_session();
            let run = log(&env, "Read the logs.", &["--no-promise"]);
            (env, run)
        }

        #[test]
        fn then_it_succeeds() {
            let (_, run) = act();
            assert_eq!(run.code, 0, "{}", run.stderr);
        }

        #[test]
        fn then_the_log_gives_it_no_promise_true() {
            let (env, _) = act();
            assert_eq!(line(&env, "Read the logs.")["no_promise"], true);
        }

        #[test]
        fn then_its_json_gives_no_promise_true() {
            let (_, run) = act();
            assert_eq!(run.json()["data"]["log_line"]["no_promise"], true);
        }

        #[test]
        fn then_the_log_marks_it_no_promise() {
            let (env, _) = act();
            let listed = env.ok(&["log"]).stdout;
            assert!(
                listed
                    .lines()
                    .any(|line| line.contains("Read the logs.") && line.contains("(no promise)")),
                "{listed}"
            );
        }

        #[test]
        fn then_session_show_marks_it_no_promise() {
            let (env, _) = act();
            let shown = env.ok(&["session", "show", "s1"]).stdout;
            assert!(
                shown
                    .lines()
                    .any(|line| line.contains("Read the logs.") && line.contains("(no promise)")),
                "{shown}"
            );
        }

        #[test]
        fn then_session_resume_marks_it_no_promise() {
            let (env, _) = act();
            let resumed = env
                .ok(&["session", "resume", "s1", "--harness", "claude-code"])
                .stdout;
            assert!(
                resumed
                    .lines()
                    .any(|line| line.contains("Read the logs.") && line.contains("(no promise)")),
                "{resumed}"
            );
        }
    }

    mod when_a_line_is_written_without_it {
        use super::*;

        fn act() -> Env {
            let env = Env::with_session();
            env.write(&["log", "add", "Merged #212."]);
            env
        }

        #[test]
        fn then_the_log_gives_it_no_promise_false() {
            let env = act();
            assert_eq!(line(&env, "Merged #212.")["no_promise"], false);
        }

        #[test]
        fn then_the_log_doesnt_mark_it() {
            let env = act();
            let listed = env.ok(&["log"]).stdout;
            assert!(!listed.contains("(no promise)"), "{listed}");
        }
    }

    mod when_a_line_is_written_with_no_promise_and_a_follow_up {
        use super::*;

        fn act() -> (Env, Run) {
            let env = Env::with_session();
            let mut extra = vec!["--no-promise"];
            extra.extend_from_slice(FOLLOW_UP);
            let run = log(&env, "Docs later.", &extra);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_invalid_input() {
            let (_, run) = act();
            assert_eq!(run.json()["error"]["code"], "INVALID_INPUT");
        }

        #[test]
        fn then_it_writes_no_line() {
            let (env, _) = act();
            assert!(lines(&env).is_empty(), "{:?}", lines(&env));
        }

        #[test]
        fn then_it_creates_no_follow_up() {
            let (env, _) = act();
            let listed = env.json(&["entry", "list"]);
            assert_eq!(listed["data"]["entries"], serde_json::json!([]));
        }
    }
}

/// s1 with the checkpoint c2 open, its one item the friction question, so
/// every `log add` meets it (the first checkpoint, c1, is settled at the
/// session's start).
fn checkpoint_open() -> Env {
    let env = Env::with_session();
    env.ok(&["--session", "s1", "checkpoint", "run"]);
    env
}

mod given_an_open_checkpoint {
    use super::*;

    mod when_a_line_is_written_with_no_promise {
        use super::*;

        #[test]
        fn then_it_succeeds() {
            let env = checkpoint_open();
            let run = log(&env, "Read the logs.", &["--no-promise"]);
            assert_eq!(run.code, 0, "{}", run.stdout);
        }
    }

    mod when_a_line_is_written_with_a_follow_up {
        use super::*;

        #[test]
        fn then_it_succeeds() {
            let env = checkpoint_open();
            let run = log(&env, "Docs later.", FOLLOW_UP);
            assert_eq!(run.code, 0, "{}", run.stdout);
        }
    }

    mod when_a_line_declares_nothing {
        use super::*;

        fn act() -> Run {
            let env = checkpoint_open();
            log(&env, "Merged #212.", &[])
        }

        #[test]
        fn then_it_is_refused_with_checkpoint_pending() {
            assert_eq!(act().json()["error"]["code"], "CHECKPOINT_PENDING");
        }

        #[test]
        fn then_its_refusal_says_a_declared_log_add_goes_through() {
            let refused = act().json();
            let message = refused["error"]["message"].as_str().unwrap_or_default();
            assert!(
                message.contains(
                    "a `log add` that declares its promise, with `--no-promise` or a `--follow-up`"
                ),
                "{message}"
            );
        }

        #[test]
        fn then_its_refusal_says_one_that_declares_nothing_stays_held() {
            let refused = act().json();
            let message = refused["error"]["message"].as_str().unwrap_or_default();
            assert!(
                message.contains("a `log add` that declares nothing and `fog add` stay held"),
                "{message}"
            );
        }
    }

    mod when_a_line_with_no_promise_gives_its_entry_a_new_next_step {
        use super::*;

        fn act() -> (Env, Run) {
            let env = Env::with_session();
            env.write(&[
                "entry",
                "add",
                "ship",
                "--workflow",
                "work",
                "--status",
                "doing",
            ]);
            env.ok(&["--session", "s1", "checkpoint", "run"]);
            let run = log(
                &env,
                "On ship.",
                &[
                    "--no-promise",
                    "--entry",
                    "e1",
                    "--next-step",
                    "Ship it.",
                    "--next-by",
                    "agent",
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_succeeds() {
            let (_, run) = act();
            assert_eq!(run.code, 0, "{}", run.stdout);
        }

        #[test]
        fn then_the_entry_takes_the_new_next_step() {
            let (env, _) = act();
            let shown = env.json(&["entry", "show", "e1"]);
            assert_eq!(shown["data"]["entry"]["next_step"], "Ship it.", "{shown}");
        }
    }
}

mod given_an_open_checkpoint_and_a_drifting_entry {
    use super::*;

    /// s1 holding e1 in `doing`, named three times since its next step
    /// changed, which drift-after 3 makes drifting, then c2 opened.
    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "ship",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        for n in 1..=3 {
            env.write(&["log", "add", &format!("About e1, {n}."), "--entry", "e1"]);
        }
        env.ok(&["--session", "s1", "checkpoint", "run"]);
        env
    }

    mod when_a_line_with_no_promise_names_it {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = log(&env, "Fourth.", &["--no-promise", "--entry", "e1"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_entry_drifting() {
            let (_, run) = act();
            assert_eq!(run.json()["error"]["code"], "ENTRY_DRIFTING");
        }

        #[test]
        fn then_its_first_command_keeps_no_promise() {
            let (_, run) = act();
            assert_eq!(
                first_command(&run),
                "orcnotes log add 'Fourth.' --entry e1 --no-promise --next-step <new step> --next-by <owner> --session s1"
            );
        }

        #[test]
        fn then_its_first_command_run_with_a_real_step_succeeds() {
            let (env, run) = act();
            let command = first_command(&run)
                .replace("<new step>", "'Ship it now.'")
                .replace("<owner>", "agent");
            let words = support::shell_words(&command);
            let args: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
            let rerun = env.run(&args);
            assert_eq!(rerun.code, 0, "{command}: {}{}", rerun.stdout, rerun.stderr);
        }
    }
}

/// The first backticked command of a refusal's message.
fn first_command(run: &Run) -> String {
    let refused = run.json();
    let message = refused["error"]["message"].as_str().unwrap_or_default();
    message.split('`').nth(1).unwrap_or_default().to_owned()
}

mod given_a_pending_friction_key {
    use super::*;

    /// s1 with the friction key `shell:quote` pending, recorded as many
    /// times as friction-after 3 makes it due.
    fn setup() -> Env {
        let env = Env::with_session();
        for _ in 0..3 {
            env.write(&["friction", "add", "shell", "--key", "shell:quote"]);
        }
        env
    }

    mod when_a_line_with_no_promise_is_written {
        use super::*;

        #[test]
        fn then_it_is_refused_with_friction_pending() {
            let env = setup();
            let run = log(&env, "Read the logs.", &["--no-promise"]);
            assert_eq!(run.json()["error"]["code"], "FRICTION_PENDING");
        }
    }
}

mod given_declared_lines_written_while_a_checkpoint_was_open {
    use super::*;

    /// c2 opened, two declared lines written while it was open, one with
    /// `--no-promise` and one with a follow-up, then c2 settled.
    fn setup() -> Env {
        let env = checkpoint_open();
        env.write(&["log", "add", "Read the logs.", "--no-promise"]);
        let mut declared = vec!["log", "add", "Docs later."];
        declared.extend_from_slice(FOLLOW_UP);
        env.write(&declared);
        let shown = env.json(&["--session", "s1", "checkpoint", "show"]);
        let ids: Vec<String> = shown["data"]["checkpoint"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["state"] == "pending")
            .map(|item| item["id"].as_str().unwrap().to_owned())
            .collect();
        for id in ids {
            env.ok(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                &id,
                "--outcome",
                "none",
            ]);
        }
        env
    }

    mod when_the_next_checkpoint_opens {
        use super::*;

        #[test]
        fn then_it_raises_no_log_line_item() {
            let env = setup();
            let opened = env.json(&["--session", "s1", "checkpoint", "run"]);
            let kinds: Vec<Value> = opened["data"]["checkpoint"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| item["kind"].clone())
                .collect();
            assert!(!kinds.iter().any(|kind| kind == "log_line"), "{opened}");
        }
    }
}

mod given_an_overdue_entry {
    use super::*;

    /// Session s1 holding e1 "ship" in `work`/`doing`, which must be checked
    /// within a day, last checked two days ago.
    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "doing",
            "--check-within",
            "1d",
        ]);
        env.write(&[
            "entry",
            "add",
            "ship",
            "--workflow",
            "work",
            "--status",
            "doing",
            "--next-step",
            "Carry on.",
            "--next-by",
            "agent",
        ]);
        let ago = orcnotes_core::clock::seconds_ago(2 * 86_400);
        env.sql(&format!(
            "UPDATE entries SET updated_at = '{ago}', checked_at = '{ago}'"
        ));
        env
    }

    mod when_a_line_with_no_promise_is_written {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = log(&env, "Read the logs.", &["--no-promise"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_entries_overdue() {
            let (_, run) = act();
            assert_eq!(
                run.json()["error"]["code"],
                "ENTRIES_OVERDUE",
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_it_writes_no_line() {
            let (env, _) = act();
            assert_eq!(line(&env, "Read the logs."), Value::Null);
        }
    }
}

mod given_a_pending_instruction {
    use super::*;

    /// Session s1 with the global instruction i3, asking for a log line
    /// after every write, which the line after it makes pending.
    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&[
            "instructions",
            "add",
            "Write a log line saying where you are.",
            "--layer",
            "global",
            "--cadence",
            "every:1",
        ]);
        env.write(&["log", "add", "Started.", "--no-promise"]);
        env
    }

    mod when_a_line_with_no_promise_is_written {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = log(&env, "Read the logs.", &["--no-promise"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_instructions_pending() {
            let (_, run) = act();
            assert_eq!(
                run.json()["error"]["code"],
                "INSTRUCTIONS_PENDING",
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_it_writes_no_line() {
            let (env, _) = act();
            assert_eq!(line(&env, "Read the logs."), Value::Null);
        }
    }
}
