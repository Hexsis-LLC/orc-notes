mod support;

use support::Env;

mod given_a_workspace {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env
    }

    mod when_a_session_starts_with_a_harness_outside_the_set {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = setup();
            let envelope = env.json(&["session", "start", "s1", "--harness", "claude"]);
            (env, envelope)
        }

        #[test]
        fn then_it_is_refused_as_an_unknown_harness() {
            let (_, envelope) = act();
            assert_eq!(envelope["error"]["code"], "HARNESS_UNKNOWN");
        }

        #[test]
        fn then_the_refusal_lists_the_harness_set() {
            let (_, envelope) = act();
            assert_eq!(
                envelope["error"]["details"]["harnesses"],
                serde_json::json!([
                    "claude-code",
                    "codex",
                    "antigravity",
                    "grok-build",
                    "t3-code"
                ])
            );
        }

        #[test]
        fn then_no_session_is_started() {
            let (env, _) = act();
            let listed = env.json(&["session", "list", "--all"]);
            assert!(listed["data"]["sessions"].as_array().unwrap().is_empty());
        }
    }

    #[test]
    fn when_instructions_are_printed_for_a_harness_outside_the_set_then_it_is_refused() {
        let env = setup();

        let envelope = env.json(&["instructions", "--harness", "claude"]);

        assert_eq!(envelope["error"]["code"], "HARNESS_UNKNOWN");
    }

    #[test]
    fn when_instructions_are_listed_for_a_harness_outside_the_set_then_it_is_refused() {
        let env = setup();

        let envelope = env.json(&["instructions", "list", "--harness", "claude"]);

        assert_eq!(envelope["error"]["code"], "HARNESS_UNKNOWN");
    }

    #[test]
    fn when_a_harness_instruction_is_added_for_a_harness_outside_the_set_then_it_is_refused() {
        let env = setup();

        let envelope = env.json(&[
            "instructions",
            "add",
            "Chore.",
            "--layer",
            "harness",
            "--harness",
            "claude",
            "--cadence",
            "start",
        ]);

        assert_eq!(envelope["error"]["code"], "HARNESS_UNKNOWN");
    }
}

mod given_a_workspace_and_no_registered_harness {
    use super::*;

    #[test]
    fn when_a_session_starts_in_antigravity_or_grok_build_then_it_records_that_harness() {
        for harness in ["antigravity", "grok-build"] {
            let env = Env::new();
            env.ok(&["init"]);

            let started = env.json(&["session", "start", "s1", "--harness", harness]);

            assert_eq!(started["data"]["session"]["harness"], harness, "{started}");
        }
    }
}

mod given_an_open_session {
    use super::*;

    #[test]
    fn when_it_is_resumed_with_a_harness_outside_the_set_then_it_is_refused() {
        let env = Env::with_session();

        let envelope = env.json(&["session", "resume", "s1", "--harness", "claude"]);

        assert_eq!(envelope["error"]["code"], "HARNESS_UNKNOWN");
    }
}

mod given_a_session_whose_stored_harness_is_outside_the_set {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.sql("UPDATE sessions SET harness = 'claude' WHERE name = 's1'");
        env
    }

    mod when_it_is_resumed_without_a_harness {
        use super::*;

        fn act() -> serde_json::Value {
            setup().json(&["session", "resume", "s1"])
        }

        #[test]
        fn then_it_is_refused_as_needing_a_harness() {
            assert_eq!(act()["error"]["code"], "HARNESS_REQUIRED");
        }

        #[test]
        fn then_the_refusal_says_to_pass_a_harness() {
            let message = act()["error"]["message"].as_str().unwrap().to_owned();
            assert!(message.contains("--harness"), "{message}");
        }
    }

    #[test]
    fn when_it_is_resumed_with_a_harness_from_the_set_then_it_records_that_harness() {
        let env = setup();

        let envelope = env.json(&["session", "resume", "s1", "--harness", "t3-code"]);

        assert_eq!(envelope["data"]["session"]["harness"], "t3-code");
    }
}

mod given_a_workspace_without_a_session {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env
    }

    mod when_a_harness_is_registered {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = setup();
            let envelope = env.json(&["harness", "add", "pi", "--name", "Pi"]);
            (env, envelope)
        }

        #[test]
        fn then_it_is_added() {
            let (_, envelope) = act();
            assert_eq!(envelope["data"]["added"], true, "{envelope}");
        }

        #[test]
        fn then_it_is_this_machines_own() {
            let (_, envelope) = act();
            assert_eq!(
                envelope["data"]["harness"],
                serde_json::json!({"id": "pi", "name": "Pi", "built_in": false, "machine": null})
            );
        }

        #[test]
        fn then_harness_list_shows_it_after_the_built_in_ones() {
            let (env, _) = act();
            let listed = env.json(&["harness", "list"]);
            let ids: Vec<&str> = listed["data"]["harnesses"]
                .as_array()
                .unwrap()
                .iter()
                .map(|harness| harness["id"].as_str().unwrap())
                .collect();
            assert_eq!(
                ids,
                [
                    "claude-code",
                    "codex",
                    "antigravity",
                    "grok-build",
                    "t3-code",
                    "pi"
                ]
            );
        }

        #[test]
        fn then_a_session_starts_in_it() {
            let (env, _) = act();
            let started = env.json(&["session", "start", "s2", "--harness", "pi"]);
            assert_eq!(started["data"]["session"]["harness"], "pi", "{started}");
        }

        #[test]
        fn then_a_harness_instruction_is_added_for_it() {
            let (env, _) = act();
            let added = env.json(&[
                "instructions",
                "add",
                "Read the notes.",
                "--layer",
                "harness",
                "--harness",
                "pi",
                "--cadence",
                "start",
            ]);
            assert_eq!(added["ok"], true, "{added}");
        }

        #[test]
        fn then_its_instructions_print() {
            let (env, _) = act();
            let printed = env.json(&["instructions", "--harness", "pi"]);
            assert_eq!(printed["ok"], true, "{printed}");
        }
    }

    mod when_a_harness_is_registered_again_with_the_same_name {
        use super::*;

        fn act() -> serde_json::Value {
            let env = setup();
            env.ok(&["harness", "add", "pi", "--name", "Pi"]);
            env.json(&["harness", "add", "pi", "--name", "Pi"])
        }

        #[test]
        fn then_it_succeeds() {
            assert_eq!(act()["ok"], true);
        }

        #[test]
        fn then_it_says_nothing_was_added() {
            assert_eq!(act()["data"]["added"], false);
        }
    }

    #[test]
    fn when_a_built_in_harness_is_registered_then_it_says_nothing_was_added() {
        let env = setup();

        let envelope = env.json(&["harness", "add", "codex", "--name", "Codex"]);

        assert_eq!(envelope["data"]["added"], false, "{envelope}");
    }

    #[test]
    fn when_a_harness_is_registered_again_with_another_name_then_it_is_refused_as_existing() {
        let env = setup();
        env.ok(&["harness", "add", "pi", "--name", "Pi"]);

        let envelope = env.json(&["harness", "add", "pi", "--name", "Pi Agent"]);

        assert_eq!(envelope["error"]["code"], "HARNESS_EXISTS");
    }

    #[test]
    fn when_a_harness_id_isnt_kebab_case_then_it_is_refused_as_an_invalid_name() {
        let env = setup();

        let envelope = env.json(&["harness", "add", "Pi", "--name", "Pi"]);

        assert_eq!(envelope["error"]["code"], "INVALID_NAME");
    }

    #[test]
    fn when_a_harness_is_named_with_two_lines_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let envelope = env.json(&["harness", "add", "pi", "--name", "Pi\nAgent"]);

        assert_eq!(envelope["error"]["code"], "INVALID_INPUT");
    }

    mod when_a_session_starts_in_an_unregistered_harness {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = setup();
            let envelope = env.json(&["session", "start", "s3", "--harness", "pie"]);
            (env, envelope)
        }

        #[test]
        fn then_it_is_refused_as_an_unknown_harness() {
            let (_, envelope) = act();
            assert_eq!(envelope["error"]["code"], "HARNESS_UNKNOWN");
        }

        #[test]
        fn then_its_advice_run_as_written_registers_the_harness() {
            let (env, envelope) = act();
            let message = envelope["error"]["message"].as_str().unwrap();
            let advice = message
                .split('`')
                .find(|part| part.starts_with("orcnotes harness add"))
                .unwrap()
                .replace("<display name>", "Pie");
            let args: Vec<&str> = advice.split(' ').skip(1).collect();
            let registered = env.json(&args);
            assert_eq!(registered["data"]["added"], true, "{registered}");
        }
    }
}

mod given_no_acknowledged_skill {
    use super::*;

    #[test]
    fn when_a_harness_is_registered_then_it_is_held_by_the_skill_gate() {
        let env = Env::without_skill();

        let envelope = env.json(&["harness", "add", "pi", "--name", "Pi"]);

        assert_eq!(envelope["error"]["code"], "SKILL_MISSING");
    }
}

/// `session resume` needs the harness it runs in (FR-001, FR-004, AC-001).
mod given_a_session_in_codex {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&["session", "start", "s1", "--harness", "codex"]);
        env.ack_pending("s1");
        env
    }

    mod when_it_is_resumed_without_a_harness {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = setup();
            let envelope = env.json(&["session", "resume", "s1"]);
            (env, envelope)
        }

        #[test]
        fn then_it_is_refused_as_needing_a_harness() {
            let (_, envelope) = act();
            assert_eq!(envelope["error"]["code"], "HARNESS_REQUIRED");
        }

        #[test]
        fn then_its_details_name_the_session_its_harness_and_the_set() {
            let (_, envelope) = act();
            assert_eq!(
                envelope["error"]["details"],
                serde_json::json!({
                    "session": "s1",
                    "recorded": "codex",
                    "harnesses": ["claude-code", "codex", "antigravity", "grok-build", "t3-code"],
                })
            );
        }

        #[test]
        fn then_no_resume_is_recorded() {
            let (env, _) = act();
            let shown = env.json(&["session", "show", "s1"]);
            let resumed = shown["data"]["events"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|event| event["kind"] == "resumed")
                .count();
            assert_eq!(resumed, 0, "{shown}");
        }

        #[test]
        fn then_its_advice_run_as_written_resumes_it() {
            let (env, envelope) = act();
            let message = envelope["error"]["message"].as_str().unwrap();
            let advice = message
                .split('`')
                .find(|part| part.starts_with("orcnotes session resume"))
                .unwrap();
            let args: Vec<&str> = advice.split(' ').skip(1).collect();
            let resumed = env.json(&args);
            assert_eq!(resumed["ok"], true, "{resumed}");
        }
    }

    #[test]
    fn when_another_session_starts_under_its_name_then_the_advice_resumes_it_with_a_harness() {
        let env = setup();

        let envelope = env.json(&["session", "start", "S1", "--harness", "t3-code"]);

        let message = envelope["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("`orcnotes session resume s1 --harness t3-code`"),
            "{message}"
        );
    }

    #[test]
    fn when_its_context_check_is_answered_then_the_advice_resumes_it_with_its_harness() {
        let env = setup();

        let text = env
            .ok(&["--session", "s1", "session", "check", "--reload"])
            .stdout;

        assert!(
            text.contains("`orcnotes session resume s1 --harness codex`"),
            "{text}"
        );
    }

    #[test]
    fn when_its_context_check_is_printed_then_the_advice_resumes_it_with_its_harness() {
        let env = setup();

        let text = env.ok(&["--session", "s1", "session", "check"]).stdout;

        assert!(
            text.contains("`orcnotes session resume s1 --harness codex`"),
            "{text}"
        );
    }
}
