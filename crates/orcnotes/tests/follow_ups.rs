//! `log add --follow-up` writes the line and creates each follow-up as an
//! entry in the same command, `orcnotes log` and `session resume` show a
//! line's follow-ups, and a usage error or a refusal writes neither the line
//! nor any entry (spec FR-018 to FR-020, AC-019, AC-020, NFR-003).

mod support;

use serde_json::Value;
use support::{Env, Run};

/// Session s1 holding e1 "Ship it" in `work`/`todo`.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Ship it",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env
}

/// The flags of AC-019: one follow-up "Check CI" in `check`/`todo`.
const CHECK_CI: &[&str] = &[
    "--follow-up",
    "Check CI",
    "--follow-up-next",
    "Read the CI run",
    "--follow-up-by",
    "agent",
    "--follow-up-workflow",
    "check",
    "--follow-up-status",
    "todo",
];

mod given_a_session_with_an_entry {
    use super::*;

    mod when_a_line_naming_it_creates_a_follow_up {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let logged = env.write(&log_add("Will check CI later", CHECK_CI));
            (env, logged)
        }

        #[test]
        fn then_the_logged_line_names_the_follow_up() {
            let (_, logged) = act();
            assert_eq!(logged["data"]["log_line"]["follow_ups"], json_ids(&["e2"]));
        }

        #[test]
        fn then_the_log_shows_the_lines_follow_up() {
            let (env, _) = act();

            let log = env.json(&["log"]);

            assert_eq!(log["data"]["log_lines"][0]["follow_ups"], json_ids(&["e2"]));
        }

        #[test]
        fn then_one_line_is_written() {
            let (env, _) = act();
            assert_eq!(line_count(&env), 1);
        }

        #[test]
        fn then_the_follow_up_is_related_to_the_named_entry() {
            let (env, _) = act();

            let shown = env.json(&["entry", "show", "e2"]);

            assert_eq!(shown["data"]["entry"]["related_to"], json_ids(&["e1"]));
        }

        #[test]
        fn then_the_follow_up_has_its_next_step() {
            let (env, _) = act();

            let shown = env.json(&["entry", "show", "e2"]);

            assert_eq!(shown["data"]["entry"]["next_step"], "Read the CI run");
        }

        #[test]
        fn then_the_log_prints_the_lines_follow_up_after_it() {
            let (env, _) = act();

            let text = env.ok(&["log"]).stdout;

            assert!(text.contains("→ follow-ups: e2"), "{text}");
        }

        #[test]
        fn then_the_session_resume_prints_the_lines_follow_up() {
            let (env, _) = act();

            let text = env
                .ok(&["session", "resume", "s1", "--harness", "claude-code"])
                .stdout;

            assert!(text.contains("→ follow-ups: e2"), "{text}");
        }
    }

    #[test]
    fn when_a_line_creating_a_follow_up_is_logged_in_text_then_it_names_the_follow_up() {
        let env = setup();
        let mut args = vec!["--session", "s1"];
        args.extend(log_add("Will check CI later", CHECK_CI));

        let text = env.ok(&args).stdout;

        assert!(text.contains("Added follow-up e2"), "{text}");
    }

    #[test]
    fn when_a_line_creates_two_follow_ups_then_it_names_both() {
        let env = setup();
        let two = [
            "--follow-up",
            "Check CI",
            "--follow-up-next",
            "Read the CI run",
            "--follow-up-by",
            "agent",
            "--follow-up",
            "Tell the user",
            "--follow-up-next",
            "Say how it went",
            "--follow-up-by",
            "subagent",
            "--follow-up-workflow",
            "check",
            "--follow-up-status",
            "todo",
        ];

        let logged = env.write(&log_add("Will check CI and report", &two));

        assert_eq!(
            logged["data"]["log_line"]["follow_ups"],
            json_ids(&["e2", "e3"])
        );
    }

    #[test]
    fn when_a_line_creates_no_follow_up_then_its_follow_ups_are_empty() {
        let env = setup();

        let logged = env.write(&log_add("Noted", &[]));

        assert_eq!(logged["data"]["log_line"]["follow_ups"], json_ids(&[]));
    }

    mod when_two_follow_ups_have_one_follow_up_next {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let flags = [
                "--follow-up",
                "Check CI",
                "--follow-up",
                "Tell the user",
                "--follow-up-next",
                "Read the CI run",
                "--follow-up-by",
                "agent",
                "--follow-up-by",
                "agent",
                "--follow-up-workflow",
                "check",
                "--follow-up-status",
                "todo",
            ];
            let mut args = vec!["--session", "s1"];
            args.extend(log_add("Will check CI later", &flags));
            let run = env.run(&args);
            (env, run)
        }

        #[test]
        fn then_it_exits_2() {
            assert_eq!(act().1.code, 2);
        }

        #[test]
        fn then_the_error_names_each_count() {
            let (_, run) = act();
            assert!(
                run.stderr.contains("2 --follow-up,")
                    && run.stderr.contains("1 --follow-up-next")
                    && run.stderr.contains("2 --follow-up-by"),
                "{}",
                run.stderr
            );
        }

        #[test]
        fn then_no_line_is_written() {
            let (env, _) = act();
            assert_eq!(line_count(&env), 0);
        }

        #[test]
        fn then_no_entry_is_written() {
            let (env, _) = act();
            assert_eq!(entry_count(&env), 1);
        }
    }

    mod when_the_follow_up_status_is_in_the_done_group {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let mut flags = CHECK_CI.to_vec();
            *flags.last_mut().unwrap() = "done";
            let mut args = vec!["--json", "--session", "s1"];
            args.extend(log_add("Will check CI later", &flags));
            let refused = env.run(&args).json();
            (env, refused)
        }

        #[test]
        fn then_it_is_refused_as_status_done_not_allowed() {
            assert_eq!(act().1["error"]["code"], "STATUS_DONE_NOT_ALLOWED");
        }

        #[test]
        fn then_no_line_is_written() {
            let (env, _) = act();
            assert_eq!(line_count(&env), 0);
        }

        #[test]
        fn then_no_entry_is_written() {
            let (env, _) = act();
            assert_eq!(entry_count(&env), 1);
        }
    }

    mod when_the_follow_up_status_needs_the_human {
        use super::*;

        /// The flags of one follow-up "Ask about X" in `work`/`needs-human`.
        const ASK: &[&str] = &[
            "--follow-up",
            "Ask about X",
            "--follow-up-next",
            "Ask the user",
            "--follow-up-by",
            "human",
            "--follow-up-workflow",
            "work",
            "--follow-up-status",
            "needs-human",
        ];

        /// The setup with next steps left as the commands give them, so the
        /// advice is run as written.
        fn act() -> (Env, Run) {
            let mut env = setup();
            env.fill_next_steps = false;
            let mut args = vec!["--json", "--session", "s1"];
            args.extend(log_add("Will ask the user about X", ASK));
            let run = env.run(&args);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            let (_, run) = act();
            assert_eq!(
                (run.code, run.json()["error"]["code"].clone()),
                (1, Value::from("INVALID_INPUT"))
            );
        }

        #[test]
        fn then_no_line_is_written() {
            let (env, _) = act();
            assert_eq!(line_count(&env), 0);
        }

        #[test]
        fn then_no_entry_is_written() {
            let (env, _) = act();
            assert_eq!(entry_count(&env), 1);
        }

        #[test]
        fn then_following_the_advice_puts_the_follow_up_in_needs_human() {
            let (env, run) = act();
            let refusal = run.json();
            let status = refusal["error"]["details"]["statuses"][0]
                .as_str()
                .unwrap()
                .to_owned();
            let mut flags = ASK.to_vec();
            *flags.last_mut().unwrap() = &status;
            // A follow-up starts with the agent's step: a human's step
            // needs a status that needs the human (retro-findings FR-028).
            let by = flags
                .iter()
                .position(|flag| *flag == "--follow-up-by")
                .unwrap()
                + 1;
            flags[by] = "agent";
            let mut args = vec!["--json", "--session", "s1"];
            args.extend(log_add("Will ask the user about X", &flags));
            let logged = env.run(&args);
            assert_eq!(logged.code, 0, "{}", logged.stdout);
            let follow_up = logged.json()["data"]["log_line"]["follow_ups"][0]
                .as_str()
                .unwrap()
                .to_owned();
            let note = env.outside().join("r13-follow-up-note.md");
            std::fs::write(&note, support::noted("Ask the user about X.")).unwrap();
            let note = note.to_str().unwrap().to_owned();

            for command in advised(&refusal) {
                let words: Vec<&str> = command
                    .split_whitespace()
                    .skip(1)
                    .map(|word| match word {
                        "<id>" => follow_up.as_str(),
                        "<path>" => note.as_str(),
                        "<text>" => "Ask the user",
                        "<owner>" => "human",
                        word => word,
                    })
                    .collect();
                let mut all = vec!["--json"];
                all.extend(words);
                let followed = env.run(&all);
                assert_eq!(followed.code, 0, "{command} failed: {}", followed.stdout);
            }

            let shown = env.json(&["entry", "show", &follow_up]);
            assert_eq!(shown["data"]["entry"]["status"], "needs-human");
        }
    }

    #[test]
    fn when_a_follow_up_has_an_owner_outside_the_set_then_it_is_refused_as_invalid_input() {
        let env = setup();
        let flags: Vec<&str> = CHECK_CI
            .iter()
            .map(|flag| if *flag == "agent" { "robot" } else { flag })
            .collect();
        let mut args = vec!["--json", "--session", "s1"];
        args.extend(log_add("Will check CI later", &flags));

        let refused = env.run(&args).json();

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_a_follow_up_has_no_follow_up_workflow_then_it_exits_2() {
        let env = setup();
        let flags = without(CHECK_CI, "--follow-up-workflow");
        let mut args = vec!["--session", "s1"];
        args.extend(log_add("Will check CI later", &flags));

        assert_eq!(env.run(&args).code, 2);
    }

    #[test]
    fn when_a_follow_up_has_no_follow_up_status_then_it_exits_2() {
        let env = setup();
        let flags = without(CHECK_CI, "--follow-up-status");
        let mut args = vec!["--session", "s1"];
        args.extend(log_add("Will check CI later", &flags));

        assert_eq!(env.run(&args).code, 2);
    }

    #[test]
    fn when_follow_up_flags_come_without_a_follow_up_then_it_exits_2() {
        let env = setup();
        let flags = without(CHECK_CI, "--follow-up");
        let mut args = vec!["--session", "s1"];
        args.extend(log_add("Will check CI later", &flags));

        assert_eq!(env.run(&args).code, 2);
    }
}

/// `log add <text> --entry e1` followed by `flags`.
fn log_add<'a>(text: &'a str, flags: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["log", "add", text, "--entry", "e1"];
    args.extend_from_slice(flags);
    args
}

/// `flags` without the flag `name` and its value.
fn without<'a>(flags: &[&'a str], name: &str) -> Vec<&'a str> {
    let at = flags.iter().position(|flag| *flag == name).unwrap();
    let mut rest = flags.to_vec();
    rest.drain(at..at + 2);
    rest
}

/// The `orcnotes …` commands a refusal's envelope gives in backticks.
fn advised(refusal: &Value) -> Vec<String> {
    refusal["error"]["message"]
        .as_str()
        .unwrap()
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with("orcnotes "))
        .map(str::to_owned)
        .collect()
}

fn json_ids(ids: &[&str]) -> Value {
    Value::from(ids.to_vec())
}

/// How many lines the workspace's log holds.
fn line_count(env: &Env) -> usize {
    let log = env.json(&["log"]);
    log["data"]["log_lines"].as_array().unwrap().len()
}

/// How many entries the workspace holds, finished ones included.
fn entry_count(env: &Env) -> usize {
    let listed = env.json(&["entry", "list", "--all"]);
    listed["data"]["entries"].as_array().unwrap().len()
}

mod given_a_workflow_whose_needs_human_status_requires_a_reason_and_has_no_lead_in_from_a_plain_status {
    use super::*;

    /// Workflow `esc`: `open` (to do), `review` (waiting, needs the human),
    /// `escalated` (waiting, needs the human, requires a reason), and `done`,
    /// with `open -> review`, `review -> escalated`, and any to `done`.
    fn esc(env: &Env) {
        for args in [
            vec!["workflow", "create", "esc"],
            vec![
                "workflow", "status", "add", "esc", "done", "--group", "done",
            ],
            vec![
                "workflow",
                "transition",
                "add",
                "esc",
                "--from",
                "any",
                "--to",
                "done",
            ],
            vec![
                "workflow", "status", "add", "esc", "open", "--group", "todo",
            ],
            vec![
                "workflow",
                "status",
                "add",
                "esc",
                "review",
                "--group",
                "waiting",
                "--needs-human",
            ],
            vec![
                "workflow",
                "status",
                "add",
                "esc",
                "escalated",
                "--group",
                "waiting",
                "--needs-human",
                "--requires-reason",
            ],
            vec![
                "workflow",
                "transition",
                "add",
                "esc",
                "--from",
                "open",
                "--to",
                "review",
            ],
            vec![
                "workflow",
                "transition",
                "add",
                "esc",
                "--from",
                "review",
                "--to",
                "escalated",
            ],
        ] {
            env.write(&args);
        }
    }

    #[test]
    fn when_a_follow_up_names_escalated_then_the_advised_move_takes_a_reason() {
        let env = setup();
        esc(&env);

        let run = env.run(&[
            "--json",
            "--session",
            "s1",
            "log",
            "add",
            "Will escalate it",
            "--follow-up",
            "Escalate",
            "--follow-up-next",
            "Escalate it",
            "--follow-up-by",
            "human",
            "--follow-up-workflow",
            "esc",
            "--follow-up-status",
            "escalated",
        ]);
        let message = run.json()["error"]["message"].as_str().unwrap().to_owned();

        assert!(message.contains(
            "orcnotes entry status <id> escalated --human-note-file <path> --reason <text>"
        ));
    }

    #[test]
    fn when_the_advice_is_followed_to_escalated_then_the_follow_up_is_escalated() {
        let env = setup();
        esc(&env);
        let refused = env.run(&[
            "--json",
            "--session",
            "s1",
            "log",
            "add",
            "Will escalate it",
            "--follow-up",
            "Escalate",
            "--follow-up-next",
            "Escalate it",
            "--follow-up-by",
            "human",
            "--follow-up-workflow",
            "esc",
            "--follow-up-status",
            "escalated",
        ]);
        let message = refused.json()["error"]["message"]
            .as_str()
            .unwrap()
            .to_owned();
        let advised = message
            .split('`')
            .skip(1)
            .step_by(2)
            .find(|quoted| quoted.starts_with("orcnotes entry status"))
            .unwrap()
            .to_owned();
        let note = env.outside().join("r18-escalate-note.md");
        std::fs::write(&note, support::noted("Escalate this.")).unwrap();
        let note = note.to_str().unwrap().to_owned();
        let created = env.write(&[
            "log",
            "add",
            "Will escalate it",
            "--follow-up",
            "Escalate",
            "--follow-up-next",
            "Escalate it",
            "--follow-up-by",
            "agent",
            "--follow-up-workflow",
            "esc",
            "--follow-up-status",
            "open",
        ]);
        let id = created["data"]["log_line"]["follow_ups"][0]
            .as_str()
            .unwrap()
            .to_owned();
        env.write(&[
            "entry",
            "status",
            &id,
            "review",
            "--human-note-file",
            &note,
            "--next-step",
            "Review it",
            "--next-by",
            "human",
        ]);
        let words: Vec<String> = advised
            .split_whitespace()
            .skip(1)
            .map(|word| match word {
                "<id>" => id.clone(),
                "<path>" => note.clone(),
                "<text>" => "Escalating.".to_owned(),
                "<owner>" => "human".to_owned(),
                word => word.to_owned(),
            })
            .collect();
        let mut args = vec!["--json".to_owned()];
        args.extend(words);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();

        let moved = env.run(&args);

        assert_eq!(moved.json()["data"]["entry"]["status"], "escalated");
    }
}
