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
                serde_json::json!(["claude-code", "codex", "t3-code"])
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
        fn then_it_is_refused_as_an_unknown_harness() {
            assert_eq!(act()["error"]["code"], "HARNESS_UNKNOWN");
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
