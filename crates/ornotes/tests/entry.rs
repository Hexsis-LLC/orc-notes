mod support;

use serde_json::Value;
use support::{Env, internal_fields_in};

fn ids(envelope: &Value) -> Vec<String> {
    envelope["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect()
}

mod given_an_open_session {
    use super::*;

    mod when_an_entry_is_added_with_no_session {
        use super::*;

        fn act() -> (Env, support::Run) {
            let env = Env::with_session();
            let run = env.run(&[
                "--json",
                "entry",
                "add",
                "Ship",
                "--workflow",
                "work",
                "--status",
                "todo",
            ]);
            (env, run)
        }

        #[test]
        fn then_it_exits_1() {
            let (_, run) = act();
            assert_eq!(run.code, 1);
        }

        #[test]
        fn then_nothing_is_written() {
            let (env, _) = act();
            assert!(ids(&env.json(&["entry", "list", "--all"])).is_empty());
        }
    }

    #[test]
    fn when_an_entry_is_added_with_ornotes_session_set_then_it_belongs_to_that_session() {
        let env = Env::with_session();

        let run = env.run_with(
            &env.repo,
            &[
                "--json",
                "entry",
                "add",
                "Ship",
                "--workflow",
                "work",
                "--status",
                "todo",
            ],
            &[("ORNOTES_SESSION", "s1")],
        );

        assert_eq!(run.json()["data"]["entry"]["session"], "s1");
    }

    #[test]
    fn when_an_entry_is_added_with_its_body_on_standard_input_then_it_has_that_body() {
        let env = Env::with_session();
        let mut command = env.command(&env.repo);
        command
            .args([
                "--json",
                "--session",
                "s1",
                "entry",
                "add",
                "Plan",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--body-file",
                "-",
            ])
            .write_stdin("# Plan\n\nSteps.\n");

        let output = command.output().unwrap();

        let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(envelope["data"]["entry"]["body"], "# Plan\n\nSteps.\n");
    }
}

mod given_an_entry_in_todo {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env
    }

    mod when_it_moves_to_done {
        use super::*;

        fn act() -> support::Run {
            setup().run(&["--json", "--session", "s1", "entry", "status", "e1", "done"])
        }

        #[test]
        fn then_it_exits_1_as_not_allowed() {
            let run = act();
            assert_eq!(
                (run.code, run.json()["error"]["code"].clone()),
                (1, "TRANSITION_NOT_ALLOWED".into())
            );
        }

        #[test]
        fn then_the_details_list_doing_and_dropped() {
            assert_eq!(
                act().json()["error"]["details"]["allowed"],
                serde_json::json!(["doing", "dropped"])
            );
        }
    }

    #[test]
    fn when_it_moves_to_doing_then_it_is_in_doing() {
        let env = setup();

        assert_eq!(
            env.write(&["entry", "status", "e1", "doing"])["data"]["entry"]["status"],
            "doing"
        );
    }

    #[test]
    fn when_its_transitions_are_listed_then_they_are_doing_and_dropped() {
        let env = setup();

        assert_eq!(
            env.json(&["entry", "transitions", "e1"])["data"]["allowed"],
            serde_json::json!(["doing", "dropped"])
        );
    }

    #[test]
    fn when_a_status_is_added_then_an_entry_in_it_can_move_to_dropped() {
        let env = setup();
        env.write(&[
            "workflow", "status", "add", "work", "parked", "--group", "waiting",
        ]);
        env.write(&["entry", "workflow", "e1", "work", "--status", "parked"]);

        let moved = env.write(&["entry", "status", "e1", "dropped", "--reason", "not needed"]);

        assert_eq!(moved["data"]["entry"]["status"], "dropped");
    }
}

mod given_entries_in_waiting {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "one",
            "--workflow",
            "work",
            "--status",
            "waiting",
        ]);
        env.write(&[
            "entry",
            "add",
            "two",
            "--workflow",
            "work",
            "--status",
            "waiting",
        ]);
        env
    }

    mod when_waiting_is_removed_moving_entries_to_doing {
        use super::*;

        fn act() -> Env {
            let env = setup();
            env.write(&[
                "workflow",
                "status",
                "remove",
                "work",
                "waiting",
                "--move-to",
                "doing",
            ]);
            env
        }

        #[test]
        fn then_every_entry_is_in_doing() {
            let env = act();
            let listed = env.json(&["entry", "list"]);
            assert!(
                listed["data"]["entries"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|e| e["status"] == "doing")
            );
        }

        #[test]
        fn then_every_entry_has_a_new_version() {
            let env = act();
            let listed = env.json(&["entry", "list"]);
            assert!(
                listed["data"]["entries"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|e| e["version"] == 2)
            );
        }
    }

    mod when_waiting_is_removed_moving_to_a_missing_status {
        use super::*;

        fn act() -> (Env, support::Run) {
            let env = setup();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "workflow",
                "status",
                "remove",
                "work",
                "waiting",
                "--move-to",
                "nowhere",
            ]);
            (env, run)
        }

        #[test]
        fn then_it_exits_1() {
            let (_, run) = act();
            assert_eq!(run.code, 1);
        }

        #[test]
        fn then_no_entry_changes() {
            let (env, _) = act();
            let listed = env.json(&["entry", "list"]);
            assert!(
                listed["data"]["entries"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|e| e["status"] == "waiting" && e["version"] == 1)
            );
        }

        #[test]
        fn then_the_status_still_exists() {
            let (env, _) = act();
            let shown = env.json(&["workflow", "show", "work"]);
            assert!(
                shown["data"]["workflow"]["statuses"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|s| s["name"] == "waiting")
            );
        }
    }
}

// The history describes each version in the same plain words as `changes`
// (issue #16), while `--json` keeps the field names.
mod given_an_entry_moved_through_doing_to_done_and_made_part_of_another {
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
        env.write(&[
            "entry",
            "add",
            "second",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.write(&["entry", "status", "e1", "doing"]);
        env.write(&["entry", "link", "e1", "--part-of", "e2"]);
        env.write(&["entry", "status", "e1", "done"]);
        env
    }

    mod when_its_history_is_read_in_text_mode {
        use super::*;

        fn act() -> String {
            setup().ok(&["entry", "history", "e1"]).stdout
        }

        #[test]
        fn then_the_first_version_says_created() {
            let text = act();
            assert!(version_line(&text, 1).contains("created"), "{text}");
        }

        #[test]
        fn then_a_status_change_names_the_status_that_version_set() {
            let text = act();
            assert!(
                version_line(&text, 2).contains("status now doing"),
                "{text}"
            );
        }

        #[test]
        fn then_a_link_change_says_the_part_of_link_changed() {
            let text = act();
            assert!(
                version_line(&text, 3).contains("part-of link changed"),
                "{text}"
            );
        }

        #[test]
        fn then_it_names_no_internal_field() {
            let text = act();
            assert_eq!(internal_fields_in(&text), Vec::<&str>::new(), "{text}");
        }
    }

    #[test]
    fn when_its_history_is_read_as_json_then_a_version_lists_the_changed_field_names() {
        let history = setup().json(&["entry", "history", "e1"]);

        let changed = history["data"]["versions"][1]["changed"]
            .as_array()
            .unwrap();

        assert!(
            changed.contains(&Value::from("status_group")),
            "{changed:?}"
        );
    }
}

mod given_an_entry_edited_twice {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "Plan",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--body",
            "line one\nline two\n",
        ]);
        env.write(&["entry", "edit", "e1", "--body", "line one\nline 2\n"]);
        env.write(&["entry", "edit", "e1", "--title", "Plan B"]);
        env
    }

    #[test]
    fn when_its_history_is_read_then_it_lists_versions_one_to_three() {
        let history = setup().json(&["entry", "history", "e1"]);

        let versions: Vec<i64> = history["data"]["versions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["version"].as_i64().unwrap())
            .collect();

        assert_eq!(versions, vec![1, 2, 3]);
    }

    #[test]
    fn when_version_one_is_shown_then_it_prints_the_original_body() {
        let run = setup().ok(&["entry", "show", "e1", "--version", "1"]);

        assert!(run.stdout.contains("line two"));
    }

    #[test]
    fn when_versions_one_and_three_are_compared_then_the_output_shows_the_title_and_body_changes() {
        let run = setup().ok(&["entry", "diff", "e1", "1", "3"]);

        assert!(
            run.stdout.contains("title")
                && run.stdout.contains("-line two")
                && run.stdout.contains("+line 2")
        );
    }
}

mod given_done_unfinished_and_deleted_entries {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "unfinished",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.write(&[
            "entry",
            "add",
            "finished",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "status", "e2", "done"]);
        env.write(&[
            "entry",
            "add",
            "asked",
            "--workflow",
            "question",
            "--status",
            "asked",
            "--human-note",
            "Please answer.",
        ]);
        env.write(&[
            "entry",
            "add",
            "removed",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.write(&["entry", "status", "e4", "dropped", "--reason", "not needed"]);
        env.write(&["entry", "delete", "e4", "--reason", "not needed"]);
        env.write(&["entry", "edit", "e1", "--append", "More."]);
        env
    }

    #[test]
    fn when_entries_are_listed_then_only_unfinished_ones_are_listed_most_recently_changed_first() {
        assert_eq!(ids(&setup().json(&["entry", "list"])), vec!["e1", "e3"]);
    }

    #[test]
    fn when_entries_are_listed_then_each_shows_its_last_change_time() {
        let listed = setup().json(&["entry", "list"]);

        assert!(
            listed["data"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .all(|e| e["updated_at"].is_string())
        );
    }

    #[test]
    fn when_entries_in_the_waiting_group_are_listed_then_only_waiting_entries_are_listed() {
        assert_eq!(
            ids(&setup().json(&["entry", "list", "--group", "waiting"])),
            vec!["e3"]
        );
    }

    #[test]
    fn when_the_deleted_entry_is_restored_then_it_is_listed_again() {
        let env = setup();
        env.write(&["entry", "restore", "e4"]);

        assert!(ids(&env.json(&["entry", "list", "--all"])).contains(&"e4".to_owned()));
    }

    #[test]
    fn when_the_deleted_entrys_history_is_read_then_its_versions_remain() {
        let history = setup().json(&["entry", "history", "e4"]);

        assert_eq!(history["data"]["versions"].as_array().unwrap().len(), 3);
    }

    // Only a finished entry can be deleted now, but older data may hold a
    // deleted unfinished one, so e1 is deleted directly.
    #[test]
    fn when_an_unfinished_entry_is_deleted_directly_then_sessions_leave_it_out_of_the_unfinished_count()
     {
        let env = setup();
        env.sql("UPDATE entries SET deleted_at = 'now' WHERE number = 1");

        let sessions = env.json(&["session", "list"]);

        assert_eq!(sessions["data"]["sessions"][0]["unfinished_count"], 1);
    }
}

/// The history line of one version.
fn version_line(history: &str, version: i64) -> &str {
    let prefix = format!("v{version} ");
    history
        .lines()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("no line for v{version} in:\n{history}"))
}
