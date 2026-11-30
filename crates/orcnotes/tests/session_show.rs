//! `orcnotes session show <name>` is a read: it prints what `session resume`
//! prints, but records no session event, leaves the session's activity and
//! harness as they were, and makes no instruction pending (spec FR-051,
//! AC-052).

mod support;

use serde_json::Value;
use support::{Env, Run};

const START_INSTRUCTION: &str = "Record every commitment as an entry before you act on it: work, a question you owe the user, or something to check, test, research, or prototype.";

/// The session s1, its start instructions acknowledged, holding the
/// unfinished entry e1 and the fog item f1.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Unfinished",
        "--workflow",
        "work",
        "--status",
        "todo",
        "--next-step",
        "Write the parser",
        "--next-by",
        "agent",
    ]);
    env.write(&["fog", "add", "Unknown"]);
    env
}

mod given_a_session_holding_an_unfinished_entry_and_a_fog_item {
    use super::*;

    mod when_it_is_shown {
        use super::*;

        struct Shown {
            envelope: Value,
            events_before: usize,
            events_after: usize,
            pending_before: Value,
            pending_after: Value,
            activity_before: Value,
            activity_after: Value,
        }

        fn act() -> Shown {
            let env = setup();
            let events_before = session_events(&env);
            let pending_before = pending(&env);
            let activity_before = last_activity(&env);
            let envelope = env.json(&["session", "show", "s1"]);
            Shown {
                envelope,
                events_before,
                events_after: session_events(&env),
                pending_before,
                pending_after: pending(&env),
                activity_before,
                activity_after: last_activity(&env),
            }
        }

        #[test]
        fn then_it_succeeds() {
            assert_eq!(act().envelope["ok"], true);
        }

        #[test]
        fn then_its_unfinished_entries_include_the_entry() {
            assert!(ids(&act().envelope, "unfinished", "id").contains(&"e1".to_owned()));
        }

        #[test]
        fn then_its_fog_includes_the_fog_item() {
            assert!(ids(&act().envelope, "fog", "id").contains(&"f1".to_owned()));
        }

        #[test]
        fn then_its_recent_versions_include_the_entrys_version() {
            assert!(ids(&act().envelope, "recent", "entry").contains(&"e1".to_owned()));
        }

        #[test]
        fn then_it_records_no_session_event() {
            let shown = act();
            assert_eq!(shown.events_after, shown.events_before);
        }

        #[test]
        fn then_the_pending_instructions_are_unchanged() {
            let shown = act();
            assert_eq!(shown.pending_after, shown.pending_before);
        }

        #[test]
        fn then_no_instruction_is_due() {
            assert_eq!(act().envelope["instructions"], serde_json::json!([]));
        }

        #[test]
        fn then_the_sessions_last_activity_is_unchanged() {
            let shown = act();
            assert_eq!(shown.activity_after, shown.activity_before);
        }
    }

    mod when_it_is_shown_in_text_mode {
        use super::*;

        fn act() -> String {
            setup().ok(&["session", "show", "s1"]).stdout
        }

        #[test]
        fn then_it_prints_the_unfinished_entry_with_its_next_step() {
            let text = act();
            assert!(
                text.contains("Unfinished entries:\n  e1  [work/todo]  Unfinished")
                    && text.contains("    next (agent): Write the parser"),
                "{text}"
            );
        }

        #[test]
        fn then_it_prints_the_fog_item() {
            let text = act();
            assert!(text.contains("Fog:\n  f1  Unknown"), "{text}");
        }

        #[test]
        fn then_it_prints_the_open_checkpoint_section() {
            let text = act();
            assert!(text.contains("Open checkpoint"), "{text}");
        }

        #[test]
        fn then_it_prints_the_pending_friction_section() {
            let text = act();
            assert!(text.contains("Pending friction"), "{text}");
        }

        #[test]
        fn then_it_does_not_say_it_resumed_the_session() {
            let text = act();
            assert!(!text.contains("Resumed"), "{text}");
        }
    }

    // A read passes the skill gate, which holds only writes (ADR 0006), so
    // `session show` runs without a copy of the skill.
    #[test]
    fn when_it_is_shown_without_a_copy_of_the_skill_then_it_succeeds() {
        let env = setup();
        std::fs::remove_file(env.claude.join("skills").join("orcnotes").join("SKILL.md")).unwrap();

        let run = env.run(&["session", "show", "s1"]);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn when_it_is_shown_with_session_then_it_exits_1_as_invalid_input() {
        let env = setup();

        let run = env.run(&["--json", "--session", "s1", "session", "show", "s1"]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_it_is_shown_with_for_then_it_exits_1_as_invalid_input() {
        let env = setup();

        let run = env.run(&["--json", "--for", "i1", "session", "show", "s1"]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }
}

mod given_a_started_session_whose_start_instructions_are_pending {
    use super::*;

    fn setup_pending() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        env
    }

    #[test]
    fn when_it_is_shown_then_its_pending_instructions_include_the_start_instruction() {
        let env = setup_pending();

        let envelope = env.json(&["session", "show", "s1"]);

        assert!(
            envelope["data"]["pending_instructions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|pending| pending["text"] == START_INSTRUCTION),
            "{envelope}"
        );
    }
}

// A closed session is still worth re-reading, and showing it writes
// nothing, so `session show` reads it where `session resume` would refuse.
mod given_a_closed_session {
    use super::*;

    fn setup_closed() -> Env {
        let env = Env::with_session();
        env.ack_close("s1");
        env.ok(&["session", "close", "s1"]);
        env
    }

    #[test]
    fn when_it_is_shown_then_it_reads_the_closed_session() {
        let env = setup_closed();

        let envelope = env.json(&["session", "show", "s1"]);

        assert_eq!(envelope["data"]["session"]["state"], "closed");
    }
}

mod given_no_session_named_missing {
    use super::*;

    #[test]
    fn when_it_is_shown_then_it_exits_1_as_session_not_found() {
        let env = Env::with_session();

        let run = env.run(&["--json", "session", "show", "missing"]);

        assert_eq!(refusal(&run), (1, "SESSION_NOT_FOUND".to_owned()));
    }
}

/// The values of `key` in each item of the envelope's `data[list]`.
fn ids(envelope: &Value, list: &str, key: &str) -> Vec<String> {
    envelope["data"][list]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item[key].as_str().unwrap().to_owned())
        .collect()
}

/// How many session events of the last hour `changes` lists.
fn session_events(env: &Env) -> usize {
    env.json(&["changes", "--since", "1h"])["data"]["session_events"]
        .as_array()
        .unwrap()
        .len()
}

/// The instructions pending in s1.
fn pending(env: &Env) -> Value {
    env.json(&["--session", "s1", "instructions", "pending"])["data"]["pending_instructions"]
        .clone()
}

/// When s1 was last active, as `session list` gives it.
fn last_activity(env: &Env) -> Value {
    env.json(&["session", "list"])["data"]["sessions"][0]["last_activity_at"].clone()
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
