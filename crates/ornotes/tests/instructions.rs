mod support;

use support::{Env, instruction_texts};

/// A session s1 in claude-code with a global every:2 instruction, a
/// claude-code start instruction, and a codex start instruction.
fn setup() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    env.ok(&[
        "instructions",
        "add",
        "Every second write.",
        "--layer",
        "global",
        "--cadence",
        "every:2",
    ]);
    env.ok(&[
        "instructions",
        "add",
        "Claude Code chore.",
        "--layer",
        "harness",
        "--harness",
        "claude-code",
        "--cadence",
        "start",
    ]);
    env.ok(&[
        "instructions",
        "add",
        "Codex chore.",
        "--layer",
        "harness",
        "--harness",
        "codex",
        "--cadence",
        "start",
    ]);
    env
}

mod given_global_and_harness_instructions {
    use super::*;

    mod when_a_claude_code_session_starts_and_makes_two_writes {
        use super::*;

        fn act() -> [serde_json::Value; 3] {
            let env = setup();
            let start = env.json(&["session", "start", "s1", "--harness", "claude-code"]);
            env.ack_pending("s1");
            let first = env.write(&["instructions", "edit", "i1", "--text", "First."]);
            let second = env.write(&["instructions", "edit", "i1", "--text", "Second."]);
            [start, first, second]
        }

        #[test]
        fn then_the_start_output_includes_the_claude_code_instruction() {
            assert!(instruction_texts(&act()[0]).contains(&"Claude Code chore.".to_owned()));
        }

        #[test]
        fn then_the_start_output_leaves_out_the_codex_instruction() {
            assert!(!instruction_texts(&act()[0]).contains(&"Codex chore.".to_owned()));
        }

        #[test]
        fn then_the_first_write_has_no_every_2_instruction() {
            assert!(!instruction_texts(&act()[1]).contains(&"Every second write.".to_owned()));
        }

        #[test]
        fn then_the_second_write_has_the_every_2_instruction() {
            assert!(instruction_texts(&act()[2]).contains(&"Every second write.".to_owned()));
        }
    }

    mod when_the_instructions_are_printed_for_the_session {
        use super::*;

        fn act() -> String {
            let env = setup();
            env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
            env.ok(&["--session", "s1", "instructions"]).stdout
        }

        #[test]
        fn then_they_include_the_global_instruction() {
            assert!(act().contains("Every second write."));
        }

        #[test]
        fn then_they_include_the_sessions_harness_instruction() {
            assert!(act().contains("Claude Code chore."));
        }

        #[test]
        fn then_they_include_the_workspace_instructions() {
            assert!(
                act().contains("List the unfinished entries and the open fog, and pick up anything that has slipped.")
            );
        }

        #[test]
        fn then_the_reference_names_each_workflow_status_group_and_transition() {
            let text = act();
            assert!(
                text.contains("work")
                    && text.contains("needs-human (waiting, needs the human)")
                    && text.contains("any -> dropped")
            );
        }
    }
}

mod given_a_workspace {
    use super::*;

    mod when_the_instructions_are_printed_with_neither_a_session_nor_a_harness {
        use super::*;

        fn act() -> serde_json::Value {
            let env = Env::new();
            env.ok(&["init"]);
            env.json(&["instructions"])
        }

        #[test]
        fn then_it_is_refused_as_session_required() {
            assert_eq!(act()["error"]["code"], "SESSION_REQUIRED");
        }

        #[test]
        fn then_the_refusal_names_both_flags() {
            let message = act()["error"]["message"].as_str().unwrap().to_owned();
            assert!(message.contains("--session") && message.contains("--harness"));
        }
    }

    #[test]
    fn when_the_instructions_are_printed_for_a_harness_then_it_succeeds() {
        let env = Env::new();
        env.ok(&["init"]);

        assert_eq!(env.run(&["instructions", "--harness", "codex"]).code, 0);
    }
}

mod given_a_malformed_cadence {
    use super::*;

    #[test]
    fn when_an_instruction_is_added_with_every_0_then_it_exits_2_naming_the_cadences() {
        let env = Env::new();

        let run = env.run(&[
            "instructions",
            "add",
            "x",
            "--layer",
            "global",
            "--cadence",
            "every:0",
        ]);

        assert!(run.code == 2 && run.stderr.contains("every:<N>"));
    }

    #[test]
    fn when_an_instruction_is_added_with_an_unknown_cadence_then_it_exits_2() {
        let env = Env::new();

        assert_eq!(
            env.run(&[
                "instructions",
                "add",
                "x",
                "--layer",
                "global",
                "--cadence",
                "weekly"
            ])
            .code,
            2
        );
    }

    #[test]
    fn when_a_malformed_add_is_refused_then_no_instruction_is_added() {
        let env = Env::new();
        env.run(&[
            "instructions",
            "add",
            "x",
            "--layer",
            "global",
            "--cadence",
            "weekly",
        ]);

        let listed = env
            .run_with(&env.outside(), &["--json", "instructions", "list"], &[])
            .json();

        assert!(
            listed["data"]["instructions"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}

mod given_a_repository_without_instructions {
    use super::*;

    #[test]
    fn when_a_global_instruction_is_added_in_text_mode_then_it_prints_the_id_layer_cadence_and_text()
     {
        let env = Env::new();

        let run = env.ok(&[
            "instructions",
            "add",
            "Say hi",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);

        assert_eq!(
            run.stdout.lines().next(),
            Some("Added i1 [global, start] Say hi")
        );
    }
}

mod given_a_global_instruction {
    use super::*;

    #[test]
    fn when_it_is_removed_then_it_is_no_longer_listed() {
        let env = Env::new();
        env.ok(&[
            "instructions",
            "add",
            "Gone soon.",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        env.ok(&["instructions", "remove", "i1"]);

        let listed = env
            .run_with(&env.outside(), &["--json", "instructions", "list"], &[])
            .json();

        assert!(
            listed["data"]["instructions"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}
