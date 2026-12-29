mod support;

use support::{Env, instruction_texts};

/// Session s1 with entries e1, e2, e3 in the work workflow.
fn setup() -> Env {
    let env = Env::with_session();
    for title in ["one", "two", "three"] {
        env.write(&[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
    }
    env
}

mod given_e2_blocked_by_e1 {
    use super::*;

    fn setup_blocked() -> Env {
        let env = setup();
        env.write(&["entry", "link", "e2", "--blocked-by", "e1"]);
        env
    }

    mod when_e1_is_linked_as_blocked_by_e2 {
        use super::*;

        fn act() -> (Env, support::Run) {
            let env = setup_blocked();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "entry",
                "link",
                "e1",
                "--blocked-by",
                "e2",
            ]);
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_a_loop() {
            let (_, run) = act();
            assert_eq!(
                (run.code, run.json()["error"]["code"].clone()),
                (1, "LINK_LOOP".into())
            );
        }

        #[test]
        fn then_nothing_is_written() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["entry", "show", "e1"])["data"]["entry"]["version"],
                1
            );
        }
    }

    #[test]
    fn when_the_link_is_removed_then_e2_is_not_blocked() {
        let env = setup_blocked();

        let envelope = env.write(&[
            "entry",
            "unlink",
            "e2",
            "--blocked-by",
            "e1",
            "--reason",
            "not blocked",
        ]);

        assert!(
            envelope["data"]["entry"]["blocked_by"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn when_e1_is_finished_then_the_map_prints_no_blocker_for_e2() {
        let env = setup_blocked();
        env.write(&["entry", "status", "e1", "dropped", "--reason", "not needed"]);

        let text = env.ok(&["map"]).stdout;

        assert!(text.contains("e2 [todo] two\n"), "{text}");
    }

    #[test]
    fn when_e2_is_also_blocked_by_the_finished_e3_then_the_map_prints_only_e1() {
        let env = setup_blocked();
        env.write(&["entry", "link", "e2", "--blocked-by", "e3"]);
        env.write(&["entry", "status", "e3", "dropped", "--reason", "not needed"]);

        let text = env.ok(&["map"]).stdout;

        assert!(text.contains("e2 [todo] two  (blocked by e1)\n"), "{text}");
    }

    #[test]
    fn when_both_are_dropped_and_e1_is_deleted_then_showing_e2_marks_it_as_deleted() {
        let env = setup_blocked();
        env.write(&["entry", "status", "e1", "dropped", "--reason", "not needed"]);
        env.write(&["entry", "status", "e2", "dropped", "--reason", "not needed"]);
        env.write(&["entry", "delete", "e1", "--reason", "not needed"]);

        let run = env.ok(&["entry", "show", "e2"]);

        assert!(run.stdout.contains("e1 (deleted)"));
    }
}

mod given_e2_part_of_e1 {
    use super::*;

    #[test]
    fn when_e1_is_linked_as_part_of_e2_then_it_exits_1_as_a_loop() {
        let env = setup();
        env.write(&["entry", "link", "e2", "--part-of", "e1"]);

        let run = env.run(&[
            "--json",
            "--session",
            "s1",
            "entry",
            "link",
            "e1",
            "--part-of",
            "e2",
        ]);

        assert_eq!(
            (run.code, run.json()["error"]["code"].clone()),
            (1, "LINK_LOOP".into())
        );
    }
}

mod given_a_fog_item_attached_to_an_entry_with_children {
    use super::*;

    fn setup_fog() -> Env {
        let env = setup();
        env.write(&["entry", "link", "e2", "--part-of", "e1"]);
        env.write(&["fog", "add", "who reviews?", "--entry", "e1"]);
        env
    }

    mod when_it_is_promoted_to_a_check {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = setup_fog();
            let envelope = env.write(&[
                "fog",
                "promote",
                "f1",
                "--workflow",
                "check",
                "--status",
                "todo",
            ]);
            (env, envelope)
        }

        #[test]
        fn then_the_new_entry_is_part_of_the_entry() {
            let (_, envelope) = act();
            assert_eq!(envelope["data"]["entry"]["parent"], "e1");
        }

        #[test]
        fn then_the_new_entry_is_in_the_status_given_in_the_same_session() {
            let (_, envelope) = act();
            let entry = &envelope["data"]["entry"];
            assert_eq!(
                (entry["status"].clone(), entry["session"].clone()),
                ("todo".into(), "s1".into())
            );
        }

        #[test]
        fn then_the_fog_item_is_gone() {
            let (env, _) = act();
            assert!(
                env.json(&["fog", "list"])["data"]["fog"]
                    .as_array()
                    .unwrap()
                    .is_empty()
            );
        }
    }

    mod when_the_entry_moves_to_another_session {
        use super::*;

        fn act() -> Env {
            let env = setup_fog();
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
            env
        }

        #[test]
        fn then_the_entry_belongs_to_that_session() {
            assert_eq!(
                act().json(&["entry", "show", "e1"])["data"]["entry"]["session"],
                "s2"
            );
        }

        #[test]
        fn then_the_fog_item_belongs_to_that_session_too() {
            assert_eq!(
                act().json(&["fog", "list"])["data"]["fog"][0]["session"],
                "s2"
            );
        }
    }

    #[test]
    fn when_the_session_map_is_printed_then_it_shows_the_child_under_its_parent_and_the_fog() {
        let env = setup_fog();
        env.write(&["entry", "link", "e3", "--part-of", "e1"]);
        env.write(&["entry", "link", "e3", "--blocked-by", "e2"]);

        let text = env.ok(&["--session", "s1", "map"]).stdout;

        // e1's line ends in its roll-up, which `map_rollups.rs` covers.
        let lines: Vec<&str> = text.lines().collect();
        let parent = lines
            .iter()
            .position(|line| line.starts_with("  e1 [todo] one"))
            .unwrap_or_else(|| panic!("{text}"));
        assert_eq!(
            lines[parent + 1..parent + 4],
            [
                "    e2 [todo] two",
                "    e3 [todo] three  (blocked by e2)",
                "    ? f1 who reviews?"
            ],
            "{text}"
        );
    }
}

mod given_an_entry_without_children {
    use super::*;

    #[test]
    fn when_a_fog_item_is_attached_to_it_then_it_is_attached_to_the_entry() {
        let env = setup();

        let envelope = env.write(&["fog", "add", "unknown", "--entry", "e3"]);

        assert_eq!(envelope["data"]["fog_item"]["entry"], "e3");
    }

    #[test]
    fn when_a_fog_item_moves_onto_it_then_it_is_attached_to_the_entry() {
        let env = setup();
        env.write(&["fog", "add", "unknown"]);

        let envelope = env.write(&[
            "fog",
            "move",
            "f1",
            "--to-session",
            "s1",
            "--entry",
            "e3",
            "--reason",
            "belongs to e3",
        ]);

        assert_eq!(envelope["data"]["fog_item"]["entry"], "e3");
    }
}

mod given_a_fog_item_attached_to_an_entry_without_children {
    use super::*;

    fn setup_fog() -> Env {
        let env = setup();
        env.write(&["fog", "add", "unknown", "--entry", "e3"]);
        env
    }

    #[test]
    fn when_it_is_promoted_then_the_new_entry_is_part_of_the_entry() {
        let env = setup_fog();

        let envelope = env.write(&[
            "fog",
            "promote",
            "f1",
            "--workflow",
            "check",
            "--status",
            "todo",
        ]);

        assert_eq!(envelope["data"]["entry"]["parent"], "e3");
    }

    #[test]
    fn when_the_entry_map_is_printed_then_it_shows_the_fog_under_the_entry() {
        let env = setup_fog();

        let text = env.ok(&["map", "--entry", "e3"]).stdout;

        assert!(text.contains("e3 [todo] three\n  ? f1 unknown"));
    }

    #[test]
    fn when_the_workspace_map_is_printed_then_it_shows_the_fog_under_the_entry() {
        let env = setup_fog();

        let text = env.ok(&["map"]).stdout;

        assert!(text.contains("  e3 [todo] three\n    ? f1 unknown"));
    }
}

mod given_a_session_with_an_unfinished_entry_and_a_fog_item {
    use super::*;

    fn setup_session() -> Env {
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
        env.write(&["fog", "add", "unknown"]);
        env
    }

    mod when_it_is_resumed {
        use super::*;

        fn act() -> serde_json::Value {
            setup_session().json(&["session", "resume", "s1", "--harness", "claude-code"])
        }

        #[test]
        fn then_it_lists_the_entry() {
            assert_eq!(act()["data"]["unfinished"][0]["id"], "e1");
        }

        #[test]
        fn then_it_lists_the_fog_item() {
            assert_eq!(act()["data"]["fog"][0]["id"], "f1");
        }

        #[test]
        fn then_it_lists_the_recent_versions() {
            assert_eq!(act()["data"]["recent"][0]["entry"], "e1");
        }
    }

    mod when_it_is_closed {
        use super::*;

        fn act() -> support::Run {
            setup_session().run(&["--json", "session", "close", "s1"])
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().code, 1);
        }

        #[test]
        fn then_the_refusal_names_the_entry_and_the_fog_item() {
            let message = act().json()["error"]["message"]
                .as_str()
                .unwrap()
                .to_owned();
            assert!(message.contains("e1") && message.contains("f1"));
        }

        #[test]
        fn then_the_close_instructions_are_due() {
            assert!(!instruction_texts(&act().json()).is_empty());
        }
    }

    mod when_the_entry_is_dropped_the_fog_dismissed_and_the_session_closed {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = setup_session();
            env.write(&["entry", "status", "e1", "dropped", "--reason", "not needed"]);
            env.write(&["fog", "dismiss", "f1", "--reason", "answered"]);
            env.ack_close("s1");
            let closed = env.json(&["session", "close", "s1"]);
            (env, closed)
        }

        #[test]
        fn then_the_session_closes() {
            let (_, closed) = act();
            assert_eq!(closed["data"]["session"]["state"], "closed");
        }

        #[test]
        fn then_it_can_be_reopened() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["session", "reopen", "s1", "--reason", "tidying up"])["data"]["session"]
                    ["state"],
                "open"
            );
        }
    }
}

mod given_an_entry_holding_a_fog_item {
    use super::*;

    fn setup_held() -> Env {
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
        env.write(&["fog", "add", "who reviews?", "--entry", "e1"]);
        env
    }

    mod when_it_moves_to_done {
        use super::*;

        fn act() -> support::Run {
            setup_held().run(&["--session", "s1", "entry", "status", "e1", "done"])
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().code, 1);
        }

        #[test]
        fn then_the_error_names_the_fog_item() {
            assert!(act().stderr.contains("holds the open fog item f1"));
        }

        #[test]
        fn then_the_error_says_to_promote_move_or_dismiss_it() {
            let stderr = act().stderr;
            assert!(
                stderr.contains("orcnotes fog promote")
                    && stderr.contains("orcnotes fog move")
                    && stderr.contains("orcnotes fog dismiss <fog> --reason <text>")
            );
        }
    }

    mod when_it_moves_to_done_with_json {
        use super::*;

        fn act() -> serde_json::Value {
            setup_held()
                .run(&["--json", "--session", "s1", "entry", "status", "e1", "done"])
                .json()
        }

        #[test]
        fn then_the_error_code_is_entry_holds_fog() {
            assert_eq!(act()["error"]["code"], "ENTRY_HOLDS_FOG");
        }

        #[test]
        fn then_the_details_list_the_fog_item_on_its_entry() {
            let fog = act()["error"]["details"]["fog"][0].clone();
            assert_eq!(
                (fog["id"].clone(), fog["entry"].clone()),
                ("f1".into(), "e1".into())
            );
        }
    }

    mod when_entries_are_listed {
        use super::*;

        #[test]
        fn then_the_text_lists_the_fog_item_under_open_fog() {
            let stdout = setup_held().ok(&["entry", "list"]).stdout;
            assert!(stdout.contains("Open fog:\n  f1  who reviews?  (session s1, on e1)"));
        }

        #[test]
        fn then_the_json_lists_the_fog_item() {
            let envelope = setup_held().json(&["entry", "list"]);
            assert_eq!(envelope["data"]["fog"][0]["id"], "f1");
        }
    }

    #[test]
    fn when_another_sessions_entries_are_listed_then_its_fog_is_left_out() {
        let env = setup_held();
        env.ok(&["session", "start", "s2", "--harness", "codex"]);

        let envelope = env.json(&["--session", "s2", "entry", "list"]);

        assert!(envelope["data"]["fog"].as_array().unwrap().is_empty());
    }
}

mod given_a_finished_entry_and_an_open_fog_item {
    use super::*;

    #[test]
    fn when_entries_are_listed_then_the_text_still_shows_the_fog() {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "shipped",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "status", "e1", "done"]);
        env.write(&["fog", "add", "who reviews?"]);

        let stdout = env.ok(&["entry", "list"]).stdout;

        assert!(stdout.contains("No entries match.") && stdout.contains("Open fog:\n  f1"));
    }

    #[test]
    fn when_fog_is_added_to_the_finished_entry_then_it_exits_1_as_holding_fog() {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "shipped",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "status", "e1", "done"]);

        let run = env.run(&[
            "--json",
            "--session",
            "s1",
            "fog",
            "add",
            "late?",
            "--entry",
            "e1",
        ]);

        assert_eq!(
            (run.code, run.json()["error"]["code"].clone()),
            (1, "ENTRY_HOLDS_FOG".into())
        );
    }
}

#[test]
fn given_no_fog_when_entries_are_listed_then_the_text_has_no_fog_section() {
    let env = setup();

    let stdout = env.ok(&["entry", "list"]).stdout;

    assert!(!stdout.contains("Open fog"));
}
