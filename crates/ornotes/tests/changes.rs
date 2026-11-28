mod support;

use serde_json::Value;
use support::Env;

fn ids(envelope: &Value) -> Vec<String> {
    envelope["data"]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .collect()
}

/// e1 changed twice, then e2 and e3 added.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&["entry", "add", "first", "--workflow", "work"]);
    env.write(&["entry", "status", "e1", "doing"]);
    env.write(&["entry", "add", "second", "--workflow", "work"]);
    env.write(&["entry", "add", "third", "--workflow", "check"]);
    env
}

mod given_entries_changed_before_and_after_a_version {
    use super::*;

    #[test]
    fn when_changes_since_e1_at_2_are_listed_then_only_later_entries_are_listed() {
        assert_eq!(
            ids(&setup().json(&["changes", "--since", "e1@2"])),
            vec!["e3", "e2"]
        );
    }

    #[test]
    fn when_changes_in_the_last_hour_are_listed_then_every_entry_is_listed() {
        assert_eq!(ids(&setup().json(&["changes", "--since", "1h"])).len(), 3);
    }

    #[test]
    fn when_changes_since_a_future_time_are_listed_then_none_are_listed() {
        assert!(ids(&setup().json(&["changes", "--since", "2999-01-01T00:00:00Z"])).is_empty());
    }

    #[test]
    fn when_changes_in_another_session_are_listed_then_none_are_listed() {
        let env = setup();
        env.ok(&["session", "start", "s2", "--harness", "codex"]);

        assert!(ids(&env.json(&["--session", "s2", "changes", "--since", "1h"])).is_empty());
    }

    #[test]
    fn when_changes_since_a_malformed_point_are_listed_then_it_exits_1_as_invalid() {
        let run = setup().run(&["--json", "changes", "--since", "yesterday"]);

        assert_eq!(
            (run.code, run.json()["error"]["code"].clone()),
            (1, "INVALID_INPUT".into())
        );
    }
}

mod given_an_entry_created_and_moved_to_doing {
    use super::*;

    mod when_changes_are_listed_in_text_mode {
        use super::*;

        /// The text line about e1.
        fn act() -> String {
            let run = setup().ok(&["changes", "--since", "1h"]);
            run.stdout
                .lines()
                .find(|line| line.starts_with("e1 "))
                .expect("a line about e1")
                .to_owned()
        }

        #[test]
        fn then_it_describes_the_changes_in_plain_words() {
            let line = act();
            assert!(line.contains("created; moved to doing"), "{line}");
        }

        #[test]
        fn then_it_names_no_internal_field() {
            let line = act();
            assert!(!line.contains("status_group"), "{line}");
        }
    }
}

mod given_a_since_duration_too_large_to_represent {
    use super::*;

    #[test]
    fn when_changes_are_listed_then_it_exits_1_with_an_invalid_input_envelope() {
        let run = setup().run(&["--json", "changes", "--since", "99999999d"]);

        assert_eq!(
            (run.code, run.json()["error"]["code"].clone()),
            (1, "INVALID_INPUT".into())
        );
    }
}
