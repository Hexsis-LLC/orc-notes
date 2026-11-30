//! The CLI shows each version's reason in `entry history`, `entry show
//! --version`, `entry diff`, and `changes`, in text and JSON (spec FR-026,
//! AC-031).

mod support;

use serde_json::Value;
use support::Env;

/// Session s1 with e1 added in `work`/`doing` (v1) and dropped with the
/// reason "not needed" (v2).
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
    env.write(&["entry", "status", "e1", "dropped", "--reason", "not needed"]);
    env
}

mod given_an_entry_dropped_with_a_reason {
    use super::*;

    #[test]
    fn when_its_history_is_read_then_the_drop_line_shows_the_reason() {
        let env = setup();

        let run = env.ok(&["entry", "history", "e1"]);

        let drop_line = run
            .stdout
            .lines()
            .find(|line| line.starts_with("v2"))
            .unwrap();
        assert!(drop_line.contains("reason: not needed"));
    }

    #[test]
    fn when_its_history_is_read_then_the_first_line_says_no_reason_was_recorded() {
        let env = setup();

        let run = env.ok(&["entry", "history", "e1"]);

        let first_line = run
            .stdout
            .lines()
            .find(|line| line.starts_with("v1"))
            .unwrap();
        assert!(first_line.contains("no reason recorded"));
    }

    #[test]
    fn when_its_history_is_read_as_json_then_each_version_has_its_reason_or_null() {
        let env = setup();

        let envelope = env.json(&["entry", "history", "e1"]);

        let reasons: Vec<Value> = envelope["data"]["versions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|version| version["reason"].clone())
            .collect();
        assert_eq!(reasons, [Value::Null, Value::from("not needed")]);
    }

    #[test]
    fn when_the_drop_version_is_shown_then_it_shows_the_reason() {
        let env = setup();

        let run = env.ok(&["entry", "show", "e1", "--version", "2"]);

        assert!(run.stdout.contains("reason: not needed"));
    }

    #[test]
    fn when_the_drop_version_is_shown_as_json_then_it_has_the_reason() {
        let env = setup();

        let envelope = env.json(&["entry", "show", "e1", "--version", "2"]);

        assert_eq!(envelope["data"]["version"]["reason"], "not needed");
    }

    #[test]
    fn when_its_versions_are_compared_then_the_diff_shows_the_drop_reason() {
        let env = setup();

        let run = env.ok(&["entry", "diff", "e1", "1", "2"]);

        assert!(run.stdout.contains("v2: reason: not needed"));
    }

    #[test]
    fn when_its_versions_are_compared_as_json_then_the_diff_lists_the_reason() {
        let env = setup();

        let envelope = env.json(&["entry", "diff", "e1", "1", "2"]);

        assert_eq!(
            envelope["data"]["diff"]["reasons"],
            serde_json::json!([{"version": 2, "reason": "not needed"}])
        );
    }

    #[test]
    fn when_the_changes_are_listed_then_they_show_the_reason() {
        let env = setup();

        let run = env.ok(&["changes", "--since", "1h"]);

        assert!(run.stdout.contains("reason: not needed"));
    }

    #[test]
    fn when_the_changes_are_listed_as_json_then_the_change_lists_the_reason() {
        let env = setup();

        let envelope = env.json(&["changes", "--since", "1h"]);

        assert!(
            envelope["data"]["changes"][0]["reasons"]
                .as_array()
                .unwrap()
                .contains(&serde_json::json!({"version": 2, "reason": "not needed"}))
        );
    }
}
