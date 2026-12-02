//! `orcnotes retro record` and `retro list` (retro-findings FR-053 to
//! FR-057, AC-015): recording a retro the next report starts from, and the
//! retros `changes` lists.

mod support;

use serde_json::json;
use support::{Env, Run};

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn record(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1", "retro", "record"];
    all.extend_from_slice(args);
    env.run(&all)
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
