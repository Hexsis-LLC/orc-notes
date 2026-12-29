//! `orcnotes retro`, `retro record`, and `retro list` (retro-findings
//! FR-050 to FR-057, AC-014, AC-015): the report's window and sections as
//! text and JSON, recording a retro the next report starts from, and the
//! retros `changes` lists.

mod support;

use serde_json::{Value, json};
use support::{Env, Run};

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn report(env: &Env) -> Value {
    env.json(&["--session", "s1", "retro"])["data"].clone()
}

fn record(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1", "retro", "record"];
    all.extend_from_slice(args);
    env.run(&all)
}

mod given_a_session_that_has_done_nothing {
    use super::*;

    /// A workspace with s1 just started, its first checkpoint left unopened:
    /// its start instruction is pending, which holds writes but not reads.
    fn started() -> Env {
        let mut env = Env::new();
        env.settle_first_checkpoints = false;
        env.ok(&["init"]);
        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        env
    }

    #[test]
    fn when_its_retro_is_read_then_the_first_line_says_it_starts_when_the_session_started() {
        let run = s1(&started(), &["retro"]);
        assert!(
            run.stdout.starts_with("Since the session started, "),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_its_retro_is_read_then_each_section_says_none() {
        let run = s1(&started(), &["retro"]);
        let none: Vec<&str> = run
            .stdout
            .lines()
            .filter_map(|line| line.strip_suffix(": none"))
            .collect();
        assert_eq!(
            none,
            vec![
                "Friction",
                "Refusals",
                "Context checks",
                "Reopened",
                "Corrected",
                "Checkpoints",
                "Instructions added",
                "Overdue time",
                "Waiting on the human",
            ]
        );
    }

    #[test]
    fn when_its_retro_is_read_without_a_session_then_it_is_refused_as_session_required() {
        let run = started().run(&["--json", "retro"]);
        assert_eq!(run.json()["error"]["code"], json!("SESSION_REQUIRED"));
    }
}

mod given_a_harness_instruction_added_while_s1_ran {
    use super::*;

    fn added() -> Env {
        let env = Env::with_session();
        env.ok(&[
            "instructions",
            "add",
            "Say which harness this is.",
            "--layer",
            "harness",
            "--harness",
            "claude-code",
            "--cadence",
            "every:150",
        ]);
        env
    }

    #[test]
    fn when_its_retro_is_read_as_text_then_it_is_labelled_as_instructions_list_does() {
        let env = added();
        let label = "[harness claude-code, every:150] Say which harness this is.";
        let listed = env.ok(&["instructions", "list"]).stdout;
        let retro = env.ok(&["--session", "s1", "retro"]).stdout;
        assert!(
            listed.contains(label) && retro.contains(label),
            "{listed}\n{retro}"
        );
    }

    #[test]
    fn when_its_retro_is_read_as_json_then_it_names_the_harness() {
        let added = report(&added())["instructions_added"][0].clone();
        assert_eq!(
            (added["layer"].clone(), added["harness"].clone()),
            (json!("harness"), json!("claude-code"))
        );
    }
}

mod given_two_entry_status_refusals_and_a_usage_error_in_s1 {
    use super::*;

    fn refused() -> Env {
        let env = Env::with_session();
        s1(&env, &["entry", "status", "e9", "done"]);
        s1(&env, &["entry", "status", "e8", "done"]);
        s1(&env, &["entry", "status"]);
        env
    }

    #[test]
    fn when_its_retro_is_read_then_it_reports_them_by_code_and_command() {
        let refusals = report(&refused())["refusals"].clone();
        assert_eq!(
            refusals,
            json!([
                {"code": "ENTRY_NOT_FOUND", "count": 2, "commands": [{"command": "entry status", "count": 2}]},
                {"code": "USAGE", "count": 1, "commands": [{"command": "entry status", "count": 1}]},
            ])
        );
    }

    #[test]
    fn when_its_retro_is_read_as_text_then_it_names_each_code_with_its_commands() {
        let run = s1(&refused(), &["retro"]);
        assert!(
            run.stdout.contains("  ENTRY_NOT_FOUND 2: entry status 2"),
            "{}",
            run.stdout
        );
    }
}

mod given_a_checkpoint_item_settled_as_still_current {
    use super::*;

    /// s1 with e1 blocked by e2; e2 finishes, a checkpoint raises
    /// `blocker_finished` on e1, and it is settled as still-current.
    fn settled() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "build",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env.write(&[
            "entry",
            "add",
            "approve",
            "--workflow",
            "check",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "link", "e1", "--blocked-by", "e2"]);
        env.write(&["entry", "status", "e2", "done"]);
        let run = env.json(&["--session", "s1", "checkpoint", "run"]);
        let item = run["data"]["checkpoint"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["kind"] == json!("blocker_finished"))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        env.ok(&[
            "--session",
            "s1",
            "checkpoint",
            "settle",
            &item,
            "--outcome",
            "still-current",
            "--note",
            "Another blocker holds it.",
        ]);
        env
    }

    #[test]
    fn when_its_retro_is_read_then_still_current_is_counted() {
        assert_eq!(report(&settled())["checkpoints"]["still_current"], json!(1));
    }

    #[test]
    fn when_its_retro_is_read_as_text_then_still_current_has_its_own_line() {
        let run = s1(&settled(), &["retro"]);
        assert!(
            run.stdout.contains("  still-current 1, still-open 0"),
            "{}",
            run.stdout
        );
    }
}

mod given_a_retro_recorded_with_an_instruction_and_an_issue {
    use super::*;

    fn recorded() -> (Env, Run) {
        let env = Env::with_session();
        let run = record(
            &env,
            &[
                "--summary",
                "Found the quoting slip.",
                "--instruction",
                "i1",
                "--issue",
                "https://github.com/o/r/issues/1",
            ],
        );
        (env, run)
    }

    #[test]
    fn when_it_is_recorded_then_it_is_r1_with_its_links() {
        let (_, run) = recorded();
        let retro = &run.json()["data"]["retro"];
        assert_eq!(
            (retro["id"].clone(), retro["links"].clone()),
            (
                json!("r1"),
                json!({"instructions": ["i1"], "issues": ["https://github.com/o/r/issues/1"], "entries": []})
            )
        );
    }

    #[test]
    fn when_the_retro_is_read_next_then_its_window_starts_from_r1() {
        let (env, _) = recorded();
        let run = s1(&env, &["retro"]);
        assert!(run.stdout.starts_with("Since r1, "), "{}", run.stdout);
    }

    #[test]
    fn when_the_retros_are_listed_then_r1_is_listed() {
        let (env, _) = recorded();
        let listed = env.json(&["--session", "s1", "retro", "list"]);
        assert_eq!(listed["data"]["retros"][0]["id"], json!("r1"));
    }

    #[test]
    fn when_changes_are_read_then_it_is_listed_under_retros() {
        let (env, _) = recorded();
        let run = s1(&env, &["changes", "--since", "1h"]);
        assert!(
            run.stdout
                .contains("Retros:\n  r1 in s1, 0s ago: Found the quoting slip."),
            "{}",
            run.stdout
        );
    }
}

mod given_a_session_recording_a_retro {
    use super::*;

    #[test]
    fn when_an_issue_isnt_an_https_url_then_it_is_refused_as_invalid_input() {
        let run = record(
            &Env::with_session(),
            &[
                "--summary",
                "Found it.",
                "--issue",
                "github.com/o/r/issues/1",
            ],
        );
        assert_eq!(run.json()["error"]["code"], json!("INVALID_INPUT"));
    }

    #[test]
    fn when_it_has_no_summary_then_it_is_a_usage_error() {
        let run = record(&Env::with_session(), &[]);
        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_it_is_refused_then_no_retro_is_recorded() {
        let env = Env::with_session();
        record(
            &env,
            &[
                "--summary",
                "Found it.",
                "--issue",
                "github.com/o/r/issues/1",
            ],
        );
        let listed = env.json(&["--session", "s1", "retro", "list"]);
        assert_eq!(listed["data"]["retros"], json!([]));
    }
}
