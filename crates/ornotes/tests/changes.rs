mod support;

use serde_json::Value;
use support::{Env, internal_fields_in};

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
    env.write(&[
        "entry",
        "add",
        "first",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env.write(&["entry", "status", "e1", "doing"]);
    env.write(&[
        "entry",
        "add",
        "second",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env.write(&[
        "entry",
        "add",
        "third",
        "--workflow",
        "check",
        "--status",
        "todo",
    ]);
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
            assert!(line.contains("created; status now doing"), "{line}");
        }

        #[test]
        fn then_it_names_no_internal_field() {
            let line = act();
            assert_eq!(internal_fields_in(&line), Vec::<&str>::new(), "{line}");
        }
    }
}

// Each test lists the changes since e1's second version, so only the change
// under test is described.
mod given_an_entry_in_doing {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "first",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.write(&["entry", "status", "e1", "doing"]);
        env
    }

    #[test]
    fn when_it_is_finished_and_deleted_then_changes_say_deleted() {
        let env = setup();
        env.write(&["entry", "status", "e1", "done"]);
        env.write(&["entry", "delete", "e1", "--reason", "shipped"]);

        let line = line_about(&env, "e1@3", "e1");

        assert!(line.contains("  deleted  ("), "{line}");
    }

    #[test]
    fn when_it_is_finished_deleted_and_restored_then_changes_say_restored() {
        let env = setup();
        env.write(&["entry", "status", "e1", "done"]);
        env.write(&["entry", "delete", "e1", "--reason", "shipped"]);
        env.write(&["entry", "restore", "e1"]);

        let line = line_about(&env, "e1@4", "e1");

        assert!(line.contains("  restored  ("), "{line}");
    }

    #[test]
    fn when_it_moves_to_another_session_then_changes_name_the_session() {
        let env = setup();
        env.ok(&["session", "start", "s2", "--harness", "codex"]);
        env.write(&[
            "entry",
            "move",
            "e1",
            "--to-session",
            "s2",
            "--reason",
            "handing over",
        ]);

        let line = line_about(&env, "e1@2", "e1");

        assert!(line.contains("moved to session s2"), "{line}");
    }

    #[test]
    fn when_it_moves_to_another_workflow_then_changes_name_the_workflow() {
        let env = setup();
        env.write(&["entry", "workflow", "e1", "check", "--status", "todo"]);

        let line = line_about(&env, "e1@2", "e1");

        assert!(line.contains("workflow now check"), "{line}");
    }

    #[test]
    fn when_its_status_is_renamed_then_changes_name_the_status_without_a_move() {
        let env = setup();
        env.write(&["workflow", "status", "rename", "work", "doing", "active"]);

        let line = line_about(&env, "e1@2", "e1");

        assert!(line.contains("  status now active  ("), "{line}");
    }

    #[test]
    fn when_it_is_made_part_of_another_entry_then_changes_name_the_part_of_link() {
        let env = setup();
        env.write(&[
            "entry",
            "add",
            "parent",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.write(&["entry", "link", "e1", "--part-of", "e2"]);

        let line = line_about(&env, "e1@2", "e1");

        assert!(line.contains("part-of link changed"), "{line}");
    }

    mod when_it_moves_to_needs_human {
        use super::*;

        fn act() -> String {
            let env = setup();
            env.write(&[
                "entry",
                "status",
                "e1",
                "needs-human",
                "--human-note",
                "Please decide.",
            ]);
            line_about(&env, "e1@2", "e1")
        }

        #[test]
        fn then_changes_name_the_new_status() {
            let line = act();
            assert!(line.contains("status now needs-human"), "{line}");
        }

        #[test]
        fn then_changes_leave_out_the_status_group() {
            let line = act();
            assert!(!line.contains("status group"), "{line}");
        }

        #[test]
        fn then_changes_leave_out_the_needs_the_human_flag() {
            let line = act();
            assert!(!line.contains("needs-the-human"), "{line}");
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

/// The text line `changes --since <since>` prints about one entry.
fn line_about(env: &Env, since: &str, id: &str) -> String {
    let run = env.ok(&["changes", "--since", since]);
    run.stdout
        .lines()
        .find(|line| line.starts_with(&format!("{id} ")))
        .unwrap_or_else(|| panic!("no line about {id}: {}", run.stdout))
        .to_owned()
}
