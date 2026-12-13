//! `orcnotes log add <text> --entry <entry> --next-step <text> --next-by
//! <owner>`: one command writes the line and gives its one entry a new next
//! step, as `entry next` does, the line left out of the entry's drift; it
//! meets every rule `entry next` meets and every hold a plain `log add`
//! meets; and `ENTRY_DRIFTING` refusing a one-entry `log add` offers it
//! first (agent-friction FR-006 to FR-008, AC-004, AC-005).

mod support;

use orcnotes_core::clock;
use serde_json::Value;
use support::{Env, Run};

const STEP: &str = "Ship the fix.";

mod given_e1_named_twice_since_its_next_step_changed {
    use super::*;

    fn setup() -> Env {
        let env = setup_e1();
        name_in_log(&env, 2);
        env
    }

    mod when_a_third_line_names_it_with_a_new_next_step {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = log_with_step(&env, "Third, with a step.", "e1", STEP, "agent");
            (env, run)
        }

        #[test]
        fn then_it_succeeds() {
            let (_, run) = act();
            assert_eq!(run.code, 0, "{}", run.stderr);
        }

        #[test]
        fn then_it_writes_the_line() {
            let (env, _) = act();
            assert_eq!(
                last_line(&env)["text"],
                "Third, with a step.",
                "{}",
                last_line(&env)
            );
        }

        #[test]
        fn then_the_entry_takes_the_new_next_step() {
            let (env, _) = act();
            let shown = env.json(&["entry", "show", "e1"]);
            assert_eq!(shown["data"]["entry"]["next_step"], STEP, "{shown}");
        }

        #[test]
        fn then_it_writes_a_version_that_changes_the_next_step() {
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
                    .iter()
                    .any(|field| field == "next_step"),
                "{last}"
            );
        }

        #[test]
        fn then_its_json_gives_the_changed_entry_as_next() {
            let (_, run) = act();
            assert_eq!(run.json()["data"]["next"]["id"], "e1");
        }

        #[test]
        fn then_two_more_lines_naming_it_leave_it_not_drifting() {
            let (env, _) = act();
            name_in_log(&env, 2);
            let shown = env.json(&["entry", "show", "e1"]);
            assert_eq!(shown["data"]["entry"]["drifting"], false, "{shown}");
        }
    }
}

mod given_e1_drifting {
    use super::*;

    fn setup() -> Env {
        let env = setup_e1();
        name_in_log(&env, 3);
        env
    }

    mod when_a_line_names_it_without_a_next_step {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "log",
                "add",
                "Fourth.",
                "--entry",
                "e1",
            ]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_entry_drifting() {
            let (_, run) = act();
            assert_eq!(run.json()["error"]["code"], "ENTRY_DRIFTING");
        }

        #[test]
        fn then_its_first_command_is_the_same_log_add_with_a_next_step() {
            let (_, run) = act();
            assert_eq!(
                first_command(&run),
                "orcnotes log add 'Fourth.' --entry e1 --next-step <new step> --next-by <owner> --session s1"
            );
        }

        #[test]
        fn then_its_first_command_run_with_a_real_step_succeeds() {
            let (env, run) = act();
            let command = first_command(&run)
                .replace("<new step>", "'Ship it now.'")
                .replace("<owner>", "agent");
            let words = shell_words(&command);
            let words: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
            let rerun = env.run(&words);
            assert_eq!(rerun.code, 0, "{command}: {}", rerun.stderr);
        }
    }

    mod when_a_line_names_it_with_its_current_next_step {
        use super::*;

        fn act() -> Run {
            let env = setup();
            log_with_step(&env, "Same step.", "e1", "Carry on.", "agent")
        }

        #[test]
        fn then_it_is_refused_with_entry_drifting() {
            assert_eq!(act().json()["error"]["code"], "ENTRY_DRIFTING");
        }
    }
}

// Review round 2 of #223: a line starting with `-` goes after `--`, and one
// holding a backtick goes in a longer code span, so the same command the
// advice gives still runs.
mod given_e1_drifting_and_a_line_that_needs_care {
    use super::*;

    fn refused(env: &Env, text: &str) -> Run {
        name_in_log(env, 3);
        env.run(&[
            "--json",
            "--session",
            "s1",
            "log",
            "add",
            "--entry",
            "e1",
            "--",
            text,
        ])
    }

    /// The command after "give it in this same command, ", inside its code
    /// span of one or more backticks.
    fn same_command(run: &Run) -> String {
        let refused = run.json();
        let message = refused["error"]["message"].as_str().unwrap_or_default();
        let start = message
            .find("give it in this same command, ")
            .unwrap_or_else(|| panic!("{message}"))
            + "give it in this same command, ".len();
        let rest = &message[start..];
        let fence = rest.len() - rest.trim_start_matches('`').len();
        let body = &rest[fence..];
        let end = body.find(&"`".repeat(fence)).unwrap();
        body[..end].trim().to_owned()
    }

    fn rerun(env: &Env, command: &str) -> Run {
        let command = command
            .replace("<new step>", "'Ship it now.'")
            .replace("<owner>", "agent");
        let words = shell_words(&command);
        let words: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
        env.run(&words)
    }

    #[test]
    fn when_the_line_starts_with_a_dash_then_its_same_command_gives_the_line_after_a_double_dash() {
        let env = setup_e1();
        let run = refused(&env, "- Fourth.");
        assert_eq!(
            same_command(&run),
            "orcnotes log add --entry e1 --next-step <new step> --next-by <owner> --session s1 -- '- Fourth.'"
        );
    }

    #[test]
    fn when_the_line_starts_with_a_dash_then_its_same_command_run_with_a_real_step_succeeds() {
        let env = setup_e1();
        let run = refused(&env, "- Fourth.");
        let command = same_command(&run);

        let rerun = rerun(&env, &command);

        assert_eq!(rerun.code, 0, "{command}: {}{}", rerun.stdout, rerun.stderr);
    }

    #[test]
    fn when_the_line_holds_a_backtick_then_its_same_command_run_with_a_real_step_succeeds() {
        let env = setup_e1();
        let run = refused(&env, "Ran `task check`.");
        let command = same_command(&run);

        let rerun = rerun(&env, &command);

        assert_eq!(rerun.code, 0, "{command}: {}{}", rerun.stdout, rerun.stderr);
    }

    #[test]
    fn when_the_line_holds_a_backtick_then_its_same_command_is_in_a_two_backtick_span() {
        let env = setup_e1();
        let run = refused(&env, "Ran `task check`.");
        let message = run.json()["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        assert!(
            message.contains(
                "``orcnotes log add 'Ran `task check`.' --entry e1 --next-step <new step> --next-by <owner> --session s1``"
            ),
            "{message}"
        );
    }
}

mod given_e1_in_doing {
    use super::*;

    fn setup() -> Env {
        setup_e1()
    }

    mod when_a_line_gives_it_a_human_step {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = log_with_step(&env, "Ask them.", "e1", "Ask the user.", "human");
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_human_step_needs_human_status() {
            let (_, run) = act();
            assert_eq!(run.json()["error"]["code"], "HUMAN_STEP_NEEDS_HUMAN_STATUS");
        }

        #[test]
        fn then_it_writes_no_line() {
            let (env, _) = act();
            assert_eq!(line_count(&env), 0);
        }
    }

    mod when_a_line_names_two_entries_with_a_next_step {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            env.write(&[
                "entry",
                "add",
                "other",
                "--workflow",
                "work",
                "--status",
                "todo",
            ]);
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "log",
                "add",
                "Both.",
                "--entry",
                "e1",
                "--entry",
                "e2",
                "--next-step",
                STEP,
                "--next-by",
                "agent",
            ]);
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
            assert_eq!(line_count(&env), 0);
        }
    }

    mod when_a_line_with_no_entry_gives_a_next_step {
        use super::*;

        fn act() -> Run {
            let env = setup();
            env.run(&[
                "--json",
                "--session",
                "s1",
                "log",
                "add",
                "None.",
                "--next-step",
                STEP,
                "--next-by",
                "agent",
            ])
        }

        #[test]
        fn then_it_is_refused_with_invalid_input() {
            assert_eq!(act().json()["error"]["code"], "INVALID_INPUT");
        }
    }

    mod when_a_line_gives_a_next_step_without_its_owner {
        use super::*;

        fn act() -> Run {
            let env = setup();
            env.run(&[
                "--session",
                "s1",
                "log",
                "add",
                "Half.",
                "--entry",
                "e1",
                "--next-step",
                STEP,
            ])
        }

        #[test]
        fn then_it_exits_2() {
            assert_eq!(act().code, 2);
        }
    }

    mod when_another_session_logs_a_line_giving_it_a_next_step {
        use super::*;

        fn act() -> (Run, Run) {
            let env = setup();
            env.ok(&["session", "start", "s2", "--harness", "codex"]);
            env.ack_pending("s2");
            let logged = env.run(&[
                "--json",
                "--session",
                "s2",
                "log",
                "add",
                "From s2.",
                "--entry",
                "e1",
                "--next-step",
                STEP,
                "--next-by",
                "agent",
            ]);
            let next = env.run(&[
                "--json",
                "--session",
                "s2",
                "entry",
                "next",
                "e1",
                "--next-step",
                STEP,
                "--next-by",
                "agent",
            ]);
            (logged, next)
        }

        #[test]
        fn then_it_is_refused_as_entry_next_refuses_it() {
            let (logged, next) = act();
            assert_eq!(
                (
                    logged.json()["error"]["code"].clone(),
                    next.json()["error"]["code"].clone()
                ),
                (
                    serde_json::json!("NOT_IN_ACTING_SESSION"),
                    serde_json::json!("NOT_IN_ACTING_SESSION")
                )
            );
        }
    }

    mod when_a_checkpoint_is_open_and_a_line_gives_it_a_new_next_step {
        use super::*;

        fn act() -> Run {
            let env = setup();
            env.ok(&["--session", "s1", "checkpoint", "run"]);
            log_with_step(&env, "While open.", "e1", STEP, "agent")
        }

        #[test]
        fn then_it_is_refused_with_checkpoint_pending() {
            assert_eq!(act().json()["error"]["code"], "CHECKPOINT_PENDING");
        }
    }
}

mod given_e1_finished {
    use super::*;

    fn setup() -> Env {
        let env = setup_e1();
        env.write(&["entry", "status", "e1", "done"]);
        env
    }

    #[test]
    fn when_a_line_gives_it_a_next_step_then_it_is_refused_as_entry_next_refuses_it() {
        let env = setup();
        let logged = log_with_step(&env, "Done already.", "e1", STEP, "agent");
        let next = env.run(&[
            "--json",
            "--session",
            "s1",
            "entry",
            "next",
            "e1",
            "--next-step",
            STEP,
            "--next-by",
            "agent",
        ]);
        assert_eq!(logged.json()["error"]["code"], next.json()["error"]["code"]);
    }
}

mod given_e1_overdue_and_e2_overdue {
    use super::*;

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
        for title in ["ship", "other"] {
            env.write(&[
                "entry",
                "add",
                title,
                "--workflow",
                "work",
                "--status",
                "doing",
            ]);
        }
        let ago = clock::seconds_ago(2 * 86_400);
        env.sql(&format!(
            "UPDATE entries SET updated_at = '{ago}', checked_at = '{ago}'"
        ));
        env
    }

    #[test]
    fn when_a_line_gives_e1_a_new_next_step_then_it_goes_through_as_entry_next_does() {
        let logged = log_with_step(&setup(), "On e1.", "e1", STEP, "agent");
        let next = setup().run(&[
            "--json",
            "--session",
            "s1",
            "entry",
            "next",
            "e1",
            "--next-step",
            STEP,
            "--next-by",
            "agent",
        ]);
        assert_eq!(
            (logged.code, next.code),
            (0, 0),
            "{}{}",
            logged.stdout,
            next.stdout
        );
    }
}

mod given_e1_overdue {
    use super::*;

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
        ]);
        let ago = clock::seconds_ago(2 * 86_400);
        env.sql(&format!(
            "UPDATE entries SET updated_at = '{ago}', checked_at = '{ago}'"
        ));
        env
    }

    #[test]
    fn when_a_line_gives_it_a_new_next_step_then_it_succeeds() {
        let env = setup();
        let run = log_with_step(&env, "On e1.", "e1", STEP, "agent");
        assert_eq!(run.code, 0, "{}", run.stderr);
    }

    #[test]
    fn when_a_line_gives_it_its_current_next_step_then_it_is_refused_with_entries_overdue() {
        let env = setup();
        let current = env.json(&["entry", "show", "e1"])["data"]["entry"]["next_step"]
            .as_str()
            .unwrap()
            .to_owned();
        let run = log_with_step(&env, "Same.", "e1", &current, "agent");
        assert_eq!(run.json()["error"]["code"], "ENTRIES_OVERDUE");
    }
}

// Review round 1 of #222, M1: `log add` takes `--runs-on` as `entry next`
// does, so a line can repeat a next step that runs on a named machine.
mod given_e1_whose_next_step_runs_on_buildbox {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&["machine", "add", "buildbox", "--reason", "The build box."]);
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
            "--runs-on",
            "buildbox",
        ]);
        env
    }

    fn log_on_buildbox(env: &Env, text: &str, step: &str) -> Run {
        env.run(&[
            "--json",
            "--session",
            "s1",
            "log",
            "add",
            text,
            "--entry",
            "e1",
            "--next-step",
            step,
            "--next-by",
            "agent",
            "--runs-on",
            "buildbox",
        ])
    }

    fn versions(env: &Env) -> usize {
        env.json(&["entry", "history", "e1"])["data"]["versions"]
            .as_array()
            .unwrap()
            .len()
    }

    mod when_a_line_repeats_its_step_owner_and_machine {
        use super::*;

        fn act() -> (Env, usize, Run) {
            let env = setup();
            let before = versions(&env);
            let run = log_on_buildbox(&env, "Same plan.", "Carry on.");
            (env, before, run)
        }

        #[test]
        fn then_it_writes_the_line_and_no_new_version() {
            let (env, before, run) = act();
            assert_eq!(
                (run.code, last_line(&env)["text"].clone(), versions(&env)),
                (0, serde_json::json!("Same plan."), before),
                "{}",
                run.stderr
            );
        }

        #[test]
        fn then_the_entry_keeps_its_machine() {
            let (env, _, _) = act();
            let shown = env.json(&["entry", "show", "e1"]);
            assert_eq!(shown["data"]["entry"]["runs_on"], "buildbox", "{shown}");
        }
    }

    mod when_it_drifts_and_a_line_repeats_its_step_owner_and_machine {
        use super::*;

        fn act() -> (Env, usize, Run) {
            let env = setup();
            name_in_log(&env, 3);
            let before = line_count(&env);
            let run = log_on_buildbox(&env, "Same plan again.", "Carry on.");
            (env, before, run)
        }

        #[test]
        fn then_it_is_refused_as_drifting() {
            let (_, _, run) = act();
            assert_eq!(
                run.json()["error"]["code"],
                "ENTRY_DRIFTING",
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_it_writes_no_line() {
            let (env, before, _) = act();
            assert_eq!(line_count(&env), before);
        }
    }

    // Review round 2 of #222, L1: leaving out `--runs-on` gives a step that
    // runs on no machine, as `entry next` does, so even the same text and
    // owner is a new step: the machine is cleared and the drift with it.
    mod when_it_drifts_and_a_line_repeats_its_step_and_owner_without_the_machine {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            name_in_log(&env, 3);
            let run = log_with_step(&env, "Same plan, no box.", "e1", "Carry on.", "agent");
            (env, run)
        }

        #[test]
        fn then_the_entry_runs_on_no_machine_and_no_longer_drifts() {
            let (env, run) = act();
            let entry = env.json(&["entry", "show", "e1"])["data"]["entry"].clone();
            assert_eq!(
                (
                    run.code,
                    entry["runs_on"].clone(),
                    entry["drifting"].clone()
                ),
                (0, Value::Null, serde_json::json!(false)),
                "{}{entry}",
                run.stderr
            );
        }
    }

    mod when_a_line_gives_it_a_new_step_on_the_same_machine {
        use super::*;

        fn act() -> Env {
            let env = setup();
            log_on_buildbox(&env, "New plan.", STEP);
            env
        }

        #[test]
        fn then_the_entry_takes_the_step_and_keeps_its_machine() {
            let env = act();
            let entry = env.json(&["entry", "show", "e1"])["data"]["entry"].clone();
            assert_eq!(
                (entry["next_step"].clone(), entry["runs_on"].clone()),
                (serde_json::json!(STEP), serde_json::json!("buildbox")),
                "{entry}"
            );
        }
    }

    mod when_it_drifts_and_a_plain_line_names_it {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            name_in_log(&env, 3);
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "log",
                "add",
                "Plain again.",
                "--entry",
                "e1",
            ]);
            (env, run)
        }

        #[test]
        fn then_its_first_command_keeps_the_machine() {
            let (_, run) = act();
            let command = first_command(&run);
            assert!(command.contains("--runs-on buildbox"), "{command}");
        }

        #[test]
        fn then_its_first_command_run_with_a_real_step_keeps_the_machine() {
            let (env, run) = act();
            let command = first_command(&run)
                .replace("<new step>", "\'Next, really.\'")
                .replace("<owner>", "agent");
            let words = shell_words(&command);
            let args: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
            let rerun = env.run(&args);
            let entry = env.json(&["entry", "show", "e1"])["data"]["entry"].clone();
            assert_eq!(
                (rerun.code, entry["runs_on"].clone()),
                (0, serde_json::json!("buildbox")),
                "{}{}",
                rerun.stdout,
                rerun.stderr
            );
        }
    }
}

// Review round 1 of #222, L1: the same-command form gives its line the
// acting session, so it's offered only for an entry of that session.
mod given_a_drifting_entry_of_another_session {
    use super::*;

    fn setup() -> Env {
        let env = setup_e1();
        env.ok(&["session", "start", "s2", "--harness", "codex"]);
        env.ack_pending("s2");
        for n in 1..=3 {
            env.ok(&[
                "--session",
                "s2",
                "log",
                "add",
                &format!("From s2 about e1, {n}."),
                "--entry",
                "e1",
            ]);
        }
        env
    }

    mod when_a_line_of_the_other_session_names_it {
        use super::*;

        fn act() -> Run {
            let env = setup();
            env.run(&[
                "--json",
                "--session",
                "s2",
                "log",
                "add",
                "From s2 again.",
                "--entry",
                "e1",
            ])
        }

        #[test]
        fn then_its_first_command_is_entry_next_in_the_entrys_session() {
            let run = act();
            let command = first_command(&run);
            assert!(
                command.starts_with("orcnotes entry next e1 ") && command.ends_with("--session s1"),
                "{command}"
            );
        }
    }
}

/// Session s1 holding e1 "ship" in `work`/`doing` with the next step
/// "Carry on." taken by the agent.
fn setup_e1() -> Env {
    let env = Env::with_session();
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
    env
}

/// Writes `count` lines in s1 naming e1.
fn name_in_log(env: &Env, count: usize) {
    for n in 1..=count {
        env.write(&["log", "add", &format!("About e1, {n}."), "--entry", "e1"]);
    }
}

fn log_with_step(env: &Env, text: &str, entry: &str, step: &str, by: &str) -> Run {
    env.run(&[
        "--json",
        "--session",
        "s1",
        "log",
        "add",
        text,
        "--entry",
        entry,
        "--next-step",
        step,
        "--next-by",
        by,
    ])
}

fn lines(env: &Env) -> Vec<Value> {
    env.json(&["log", "--limit", "1000"])["data"]["log_lines"]
        .as_array()
        .unwrap()
        .clone()
}

fn last_line(env: &Env) -> Value {
    lines(env).last().cloned().unwrap_or_default()
}

fn line_count(env: &Env) -> usize {
    lines(env).len()
}

/// The first backticked command of a refusal's message.
fn first_command(run: &Run) -> String {
    let refused = run.json();
    let message = refused["error"]["message"].as_str().unwrap_or_default();
    message.split('`').nth(1).unwrap_or_default().to_owned()
}

/// `command` split into words as a POSIX shell splits it, for the
/// single-quoted words advice gives.
fn shell_words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                quoted = !quoted;
                started = true;
            }
            '\\' if !quoted => {
                if let Some(next) = chars.next() {
                    word.push(next);
                }
            }
            ' ' if !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            _ => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}
