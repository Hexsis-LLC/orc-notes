mod support;

use serde_json::Value;
use support::Env;

/// The session s1, closed.
fn setup_closed() -> Env {
    let env = Env::with_session();
    env.ack_close("s1");
    env.ok(&["session", "close", "s1"]);
    env
}

/// The events in a JSON list whose kind is `kind`.
fn of_kind(events: &Value, kind: &str) -> Vec<Value> {
    events
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["kind"] == kind)
        .cloned()
        .collect()
}

mod given_a_closed_session {
    use super::*;

    #[test]
    fn when_it_is_reopened_without_a_reason_then_it_is_a_usage_error() {
        let env = setup_closed();

        let run = env.run(&["session", "reopen", "s1"]);

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_it_is_reopened_with_a_blank_reason_then_it_is_refused_as_invalid_input() {
        let env = setup_closed();

        let envelope = env.json(&["session", "reopen", "s1", "--reason", " "]);

        assert_eq!(envelope["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_it_is_deleted_without_a_reason_then_it_is_a_usage_error() {
        let env = setup_closed();

        let run = env.run(&["session", "delete", "s1"]);

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_it_is_deleted_without_the_users_words_then_it_says_to_ask_them_first() {
        let env = setup_closed();

        let run = env.run(&["session", "delete", "s1", "--reason", "obsolete"]);

        assert_eq!(
            run.stderr.lines().next().unwrap(),
            "error: only the user decides to delete a session, so ask them first whether to delete 's1', then pass what they answered: run `orcnotes session delete s1 --user-said \"<their words>\" --reason <text>`"
        );
    }

    #[test]
    fn when_it_is_deleted_with_blank_words_then_it_is_refused_as_invalid_input() {
        let env = setup_closed();

        let refused = env.json(&[
            "session",
            "delete",
            "s1",
            "--user-said",
            " ",
            "--reason",
            "obsolete",
        ]);

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    mod when_it_is_reopened_with_a_reason {
        use super::*;

        fn act() -> Env {
            let env = setup_closed();
            env.ok(&["session", "reopen", "s1", "--reason", "one more fix"]);
            env
        }

        #[test]
        fn then_resume_lists_a_reopened_event_with_the_reason() {
            let envelope = act().json(&["session", "resume", "s1", "--harness", "claude-code"]);
            let reopened = of_kind(&envelope["data"]["events"], "reopened");
            assert_eq!(reopened[0]["reason"], "one more fix");
        }

        #[test]
        fn then_changes_list_it_under_session_events() {
            let stdout = act().ok(&["changes", "--since", "1h"]).stdout;
            let section = &stdout[stdout.find("Session events:").expect(&stdout)..];
            assert!(section.contains("reopened: one more fix"), "{stdout}");
        }

        #[test]
        fn then_changes_list_it_in_session_events_with_json() {
            let envelope = act().json(&["changes", "--since", "1h"]);
            let reopened = of_kind(&envelope["data"]["session_events"], "reopened");
            assert_eq!(reopened[0]["reason"], "one more fix");
        }
    }
}

mod given_a_closed_and_deleted_session {
    use super::*;

    #[test]
    fn when_it_is_restored_without_a_reason_then_it_is_a_usage_error() {
        let env = setup_closed();
        env.ok(&[
            "session",
            "delete",
            "s1",
            "--user-said",
            "Yes, delete it.",
            "--reason",
            "done with it",
        ]);

        let run = env.run(&["session", "restore", "s1"]);

        assert_eq!(run.code, 2);
    }
}

mod given_a_session_in_claude_code {
    use super::*;

    mod when_it_is_resumed_in_t3_code {
        use super::*;

        fn act() -> Value {
            Env::with_session().json(&["session", "resume", "s1", "--harness", "t3-code"])
        }

        #[test]
        fn then_the_json_names_both_harnesses() {
            assert_eq!(
                act()["data"]["harness_changed"],
                serde_json::json!({"from": "claude-code", "to": "t3-code"})
            );
        }

        #[test]
        fn then_a_harness_changed_event_is_recorded() {
            assert_eq!(
                of_kind(&act()["data"]["events"], "harness_changed").len(),
                1
            );
        }
    }

    #[test]
    fn when_it_is_resumed_in_t3_code_as_text_then_the_text_says_the_harness_changed() {
        let env = Env::with_session();

        let stdout = env
            .ok(&["session", "resume", "s1", "--harness", "t3-code"])
            .stdout;

        assert!(
            stdout.contains("Harness changed from claude-code to t3-code."),
            "{stdout}"
        );
    }

    #[test]
    fn when_it_is_resumed_in_the_same_harness_then_the_json_reports_no_harness_change() {
        let env = Env::with_session();

        let envelope = env.json(&["session", "resume", "s1", "--harness", "claude-code"]);

        assert!(envelope["data"]["harness_changed"].is_null());
    }

    #[test]
    fn when_it_is_resumed_as_text_then_it_shows_its_session_events() {
        let env = Env::with_session();

        let stdout = env
            .ok(&["session", "resume", "s1", "--harness", "claude-code"])
            .stdout;

        let section = &stdout[stdout.find("Session events:").expect(&stdout)..];
        assert!(section.contains("s1  started"), "{stdout}");
    }
}

mod given_two_sessions {
    use super::*;

    #[test]
    fn when_changes_are_listed_for_one_session_then_the_others_events_are_left_out() {
        let env = Env::with_session();
        env.ok(&["session", "start", "s2", "--harness", "codex"]);

        let envelope = env.json(&["--session", "s1", "changes", "--since", "1h"]);

        let sessions: Vec<Value> = envelope["data"]["session_events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| event["session"].clone())
            .collect();
        assert!(!sessions.contains(&"s2".into()), "{sessions:?}");
    }
}
