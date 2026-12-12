//! The CLI dismisses fog with a reason instead of removing it, shows
//! dismissed fog wherever fog is listed, and lists every fog change in
//! `fog history` and `changes` (spec FR-028, AC-035, AC-036).

mod support;

use serde_json::Value;
use support::{Env, Run};

/// Session s1 with e1 in `work`/`doing` and the top-level fog item f1.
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
    env.write(&["fog", "add", "which host?"]);
    env
}

/// [`setup`] with f1 dismissed because "answered".
fn setup_dismissed() -> Env {
    let env = setup();
    env.write(&["fog", "dismiss", "f1", "--reason", "answered"]);
    env
}

/// Runs a command as s1 with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// The exit code and the envelope's error code.
fn refusal(run: &Run) -> (i32, String) {
    (
        run.code,
        run.json()["error"]["code"]
            .as_str()
            .unwrap_or("")
            .to_owned(),
    )
}

mod given_an_open_fog_item {
    use super::*;

    #[test]
    fn when_it_is_removed_then_it_exits_2_as_a_usage_error() {
        let env = setup();

        let run = attempt(&env, &["fog", "remove", "f1"]);

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_it_is_dismissed_without_a_reason_then_it_exits_2_as_a_usage_error() {
        let env = setup();

        let run = attempt(&env, &["fog", "dismiss", "f1"]);

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_it_is_moved_without_a_reason_then_it_exits_2_as_a_usage_error() {
        let env = setup();

        let run = attempt(&env, &["fog", "move", "f1", "--to-session", "s1"]);

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_it_is_dismissed_then_the_result_is_marked_as_dismissed() {
        let env = setup();

        let envelope = env.write(&["fog", "dismiss", "f1", "--reason", "answered"]);

        assert_eq!(envelope["data"]["fog_item"]["resolution"], "dismissed");
    }
}

mod given_a_dismissed_fog_item {
    use super::*;

    #[test]
    fn when_the_session_is_closed_after_its_entry_finishes_then_it_closes() {
        let env = setup_dismissed();
        env.write(&["entry", "status", "e1", "done"]);
        env.ack_close("s1");

        let envelope = env.json(&["session", "close", "s1"]);

        assert_eq!(envelope["data"]["session"]["state"], "closed");
    }

    #[test]
    fn when_the_fog_is_listed_then_it_is_marked_as_dismissed_with_its_reason() {
        let env = setup_dismissed();

        let run = env.ok(&["fog", "list"]);

        assert!(
            run.stdout
                .contains("f1  which host?  (session s1, top level)  dismissed: answered")
        );
    }

    #[test]
    fn when_the_fog_is_listed_as_json_then_it_has_its_resolution_and_reason() {
        let env = setup_dismissed();

        let envelope = env.json(&["fog", "list"]);

        let f1 = &envelope["data"]["fog"][0];
        assert_eq!(
            (f1["resolution"].clone(), f1["reason"].clone()),
            (Value::from("dismissed"), Value::from("answered"))
        );
    }

    #[test]
    fn when_the_map_is_printed_then_it_is_marked_as_dismissed_with_its_reason() {
        let env = setup_dismissed();

        let run = env.ok(&["map"]);

        assert!(
            run.stdout
                .contains("? f1 which host?  (dismissed: answered)")
        );
    }

    #[test]
    fn when_the_session_is_resumed_then_it_is_marked_as_dismissed_with_its_reason() {
        let env = setup_dismissed();

        let run = env.ok(&["session", "resume", "s1", "--harness", "claude-code"]);

        assert!(run.stdout.contains("dismissed: answered"));
    }

    #[test]
    fn when_the_entries_are_listed_then_it_is_left_out_of_the_open_fog() {
        let env = setup_dismissed();

        let envelope = env.json(&["entry", "list"]);

        assert_eq!(envelope["data"]["fog"], serde_json::json!([]));
    }

    #[test]
    fn when_it_is_retitled_then_it_exits_1_as_invalid_input() {
        let env = setup_dismissed();

        let run = attempt(&env, &["fog", "edit", "f1", "--title", "new"]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }
}

mod given_a_dismissed_fog_item_on_an_entry {
    use super::*;

    #[test]
    fn when_the_entry_is_shown_then_it_lists_the_fog_item_as_dismissed() {
        let env = setup();
        env.write(&["fog", "add", "who reviews?", "--entry", "e1"]);
        env.write(&["fog", "dismiss", "f2", "--reason", "nobody needed"]);

        let run = env.ok(&["entry", "show", "e1"]);

        assert!(run.stdout.contains("dismissed: nobody needed"));
    }
}

mod given_a_fog_item_added_retitled_moved_and_dismissed {
    use super::*;

    /// f1 retitled, moved onto e1 because "belongs to e1", and dismissed
    /// because "answered".
    fn setup_events() -> Env {
        let env = setup();
        env.write(&["fog", "edit", "f1", "--title", "which region?"]);
        env.write(&[
            "fog",
            "move",
            "f1",
            "--to-session",
            "s1",
            "--entry",
            "e1",
            "--reason",
            "belongs to e1",
        ]);
        env.write(&["fog", "dismiss", "f1", "--reason", "answered"]);
        env
    }

    /// The kind and reason of each event in a JSON list.
    fn kinds_and_reasons(events: &Value) -> Vec<(String, Value)> {
        events
            .as_array()
            .unwrap()
            .iter()
            .map(|event| {
                (
                    event["kind"].as_str().unwrap().to_owned(),
                    event["reason"].clone(),
                )
            })
            .collect()
    }

    /// The four events with their reasons.
    fn expected() -> Vec<(String, Value)> {
        vec![
            ("added".into(), Value::Null),
            ("retitled".into(), Value::Null),
            ("moved".into(), Value::from("belongs to e1")),
            ("dismissed".into(), Value::from("answered")),
        ]
    }

    #[test]
    fn when_its_history_is_read_then_it_lists_the_four_events_with_their_reasons() {
        let env = setup_events();

        let envelope = env.json(&["fog", "history", "f1"]);

        assert_eq!(kinds_and_reasons(&envelope["data"]["events"]), expected());
    }

    #[test]
    fn when_its_history_is_read_in_text_then_it_shows_the_dismissal_reason() {
        let env = setup_events();

        let run = env.ok(&["fog", "history", "f1"]);

        assert!(run.stdout.contains("dismissed") && run.stdout.contains("reason: answered"));
    }

    #[test]
    fn when_the_changes_are_listed_then_they_list_the_four_events_with_their_reasons() {
        let env = setup_events();

        let envelope = env.json(&["changes", "--since", "1h"]);

        assert_eq!(
            kinds_and_reasons(&envelope["data"]["fog_events"]),
            expected()
        );
    }

    #[test]
    fn when_the_changes_are_listed_in_text_then_they_have_a_fog_events_section() {
        let env = setup_events();

        let run = env.ok(&["changes", "--since", "1h"]);

        assert!(run.stdout.contains("Fog events:"));
    }

    #[test]
    fn when_another_sessions_changes_are_listed_then_its_events_are_left_out() {
        let env = setup_events();
        env.ok(&["session", "start", "s2", "--harness", "codex"]);

        let envelope = env.json(&["--session", "s2", "changes", "--since", "1h"]);

        assert_eq!(envelope["data"]["fog_events"], serde_json::json!([]));
    }
}
