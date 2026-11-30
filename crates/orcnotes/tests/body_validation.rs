//! `--body` and `--body-file` refuse empty or whitespace-only text, and
//! `entry edit --clear-body` empties a body (spec FR-030, AC-038).

mod support;

use serde_json::Value;
use support::Env;

const ADD: &[&str] = &[
    "entry",
    "add",
    "Ship it",
    "--workflow",
    "work",
    "--status",
    "todo",
];

/// The session s1 holding e1 "Ship it" with the body "Notes.".
fn setup() -> Env {
    let env = Env::with_session();
    let mut args = ADD.to_vec();
    args.extend_from_slice(&["--body", "Notes."]);
    env.write(&args);
    env
}

mod given_an_entry_with_a_body {
    use super::*;

    #[test]
    fn when_it_is_edited_with_an_empty_body_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let refused = refusal(&env, &["entry", "edit", "e1", "--body", ""]);

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_it_is_edited_from_a_whitespace_only_file_then_it_is_refused_as_invalid_input() {
        let env = setup();
        let path = blank_file(&env);

        let refused = refusal(&env, &["entry", "edit", "e1", "--body-file", &path]);

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_its_body_is_cleared_then_the_body_is_empty() {
        let env = setup();

        let cleared = env.write(&["entry", "edit", "e1", "--clear-body"]);

        assert_eq!(cleared["data"]["entry"]["body"], "");
    }

    #[test]
    fn when_clear_body_is_given_with_body_then_it_is_refused_as_a_usage_error() {
        let env = setup();

        let refused = refusal(
            &env,
            &["entry", "edit", "e1", "--clear-body", "--body", "New."],
        );

        assert_eq!(refused["error"]["code"], "USAGE");
    }

    #[test]
    fn when_clear_body_is_given_with_body_file_then_it_is_refused_as_a_usage_error() {
        let env = setup();
        let path = blank_file(&env);

        let refused = refusal(
            &env,
            &["entry", "edit", "e1", "--clear-body", "--body-file", &path],
        );

        assert_eq!(refused["error"]["code"], "USAGE");
    }

    #[test]
    fn when_clear_body_is_given_with_append_then_it_is_refused_as_a_usage_error() {
        let env = setup();

        let refused = refusal(
            &env,
            &["entry", "edit", "e1", "--clear-body", "--append", "More."],
        );

        assert_eq!(refused["error"]["code"], "USAGE");
    }
}

mod given_a_session {
    use super::*;

    #[test]
    fn when_an_entry_is_added_with_a_whitespace_only_body_then_it_is_refused_as_invalid_input() {
        let env = Env::with_session();
        let mut args = ADD.to_vec();
        args.extend_from_slice(&["--body", "  "]);

        let refused = refusal(&env, &args);

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_an_entry_is_added_from_a_whitespace_only_file_then_it_is_refused_as_invalid_input() {
        let env = Env::with_session();
        let path = blank_file(&env);
        let mut args = ADD.to_vec();
        args.extend_from_slice(&["--body-file", &path]);

        let refused = refusal(&env, &args);

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }
}

/// Runs a write with `--session s1` and `--json` that must fail, returning
/// its envelope.
fn refusal(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_ne!(run.code, 0, "orcnotes {all:?} succeeded: {}", run.stdout);
    run.json()
}

/// A file outside the repository holding only whitespace, and its path.
fn blank_file(env: &Env) -> String {
    let path = env.outside().join("blank.md");
    std::fs::write(&path, " \n\n\t\n").unwrap();
    path.to_string_lossy().into_owned()
}
