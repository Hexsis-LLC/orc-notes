//! Padded titles, titles with control characters, a `--since` in the
//! future, and a zero `--since` duration are refused with `INVALID_INPUT`,
//! and a `--group` that isn't spelled as one of the four groups is refused
//! as a usage error (spec FR-032, FR-033, FR-034, AC-040, AC-041).

mod support;

use support::Env;

/// The session s1 holding e1 "Ship it".
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&add("Ship it"));
    env
}

fn add(title: &str) -> Vec<&str> {
    vec![
        "entry",
        "add",
        title,
        "--workflow",
        "work",
        "--status",
        "todo",
    ]
}

mod given_a_session {
    use super::*;

    #[test]
    fn when_an_entry_is_added_with_a_padded_title_then_it_is_refused_as_invalid_input() {
        assert_eq!(code(&setup(), &add(" padded")), "INVALID_INPUT");
    }

    #[test]
    fn when_an_entry_is_added_with_a_control_character_then_it_is_refused_as_invalid_input() {
        assert_eq!(code(&setup(), &add("one\u{1b}two")), "INVALID_INPUT");
    }

    #[test]
    fn when_a_fog_item_is_added_with_a_padded_title_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            code(&setup(), &["fog", "add", "Which API? "]),
            "INVALID_INPUT"
        );
    }

    #[test]
    fn when_an_entry_is_retitled_with_a_padded_title_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            code(&setup(), &["entry", "edit", "e1", "--title", "Ship it "]),
            "INVALID_INPUT"
        );
    }

    #[test]
    fn when_a_status_is_added_with_the_group_in_progress_hyphenated_then_it_is_refused_as_usage() {
        assert_eq!(
            code(
                &setup(),
                &[
                    "workflow",
                    "status",
                    "add",
                    "work",
                    "review",
                    "--group",
                    "in-progress",
                ],
            ),
            "USAGE"
        );
    }
}

mod given_an_entry_with_a_version {
    use super::*;

    #[test]
    fn when_changes_are_listed_since_a_future_time_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            code(&setup(), &["changes", "--since", "2999-01-01T00:00:00Z"]),
            "INVALID_INPUT"
        );
    }

    #[test]
    fn when_changes_are_listed_since_zero_minutes_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            code(&setup(), &["changes", "--since", "0m"]),
            "INVALID_INPUT"
        );
    }

    #[test]
    fn when_the_log_is_listed_since_a_future_time_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            code(&setup(), &["log", "--since", "2999-01-01T00:00:00Z"]),
            "INVALID_INPUT"
        );
    }

    #[test]
    fn when_the_log_is_listed_since_zero_days_then_it_is_refused_as_invalid_input() {
        assert_eq!(code(&setup(), &["log", "--since", "0d"]), "INVALID_INPUT");
    }

    #[test]
    fn when_changes_are_listed_since_its_first_version_then_the_read_succeeds() {
        let env = setup();

        let run = env.run(&["changes", "--since", "e1@1"]);

        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}

/// The error code of a command run with `--session s1` and `--json`, which
/// must fail.
fn code(env: &Env, args: &[&str]) -> String {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_ne!(run.code, 0, "orcnotes {all:?} succeeded: {}", run.stdout);
    run.json()["error"]["code"].as_str().unwrap().to_owned()
}
