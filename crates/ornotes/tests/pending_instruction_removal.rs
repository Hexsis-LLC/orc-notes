//! The CLI refuses to remove or edit an instruction pending in an open
//! session, and runs a global or harness change given `--session` as a write
//! in that session, recording it as the actor (spec FR-016, FR-019, review
//! finding `pending-instruction-removable`).

mod support;

use serde_json::Value;
use support::{Env, Run};

/// The global start instruction the setup adds, after the baseline's i1 to
/// i3.
const GLOBAL: &str = "i4";

/// A baseline workspace with a global start instruction (i4), then the
/// session s1 started, so i1 and i4 are pending in s1.
fn setup() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    env.ok(&[
        "instructions",
        "add",
        "Read the notes.",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env
}

/// Runs a command with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json"];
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

mod given_a_global_instruction_pending_in_s1 {
    use super::*;

    #[test]
    fn when_it_is_removed_without_a_session_then_it_exits_1_as_instructions_pending() {
        let env = setup();

        let run = attempt(
            &env,
            &["instructions", "remove", GLOBAL, "--reason", "noise"],
        );

        assert_eq!(refusal(&run), (1, "INSTRUCTIONS_PENDING".to_owned()));
    }

    #[test]
    fn when_s1_removes_it_then_it_exits_1_as_instructions_pending() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "--session",
                "s1",
                "instructions",
                "remove",
                GLOBAL,
                "--reason",
                "noise",
            ],
        );

        assert_eq!(refusal(&run), (1, "INSTRUCTIONS_PENDING".to_owned()));
    }

    #[test]
    fn when_it_is_edited_then_it_exits_1_as_instructions_pending() {
        let env = setup();

        let run = attempt(
            &env,
            &["instructions", "edit", GLOBAL, "--text", "Skip the notes."],
        );

        assert_eq!(refusal(&run), (1, "INSTRUCTIONS_PENDING".to_owned()));
    }

    #[test]
    fn when_s1_adds_another_global_instruction_then_it_exits_1_as_instructions_pending() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "--session",
                "s1",
                "instructions",
                "add",
                "Say hello.",
                "--layer",
                "global",
                "--cadence",
                "start",
            ],
        );

        assert_eq!(refusal(&run), (1, "INSTRUCTIONS_PENDING".to_owned()));
    }
}

mod given_the_global_instruction_acknowledged_in_s1 {
    use super::*;

    fn setup_acked() -> Env {
        let env = setup();
        env.ack_pending("s1");
        env
    }

    mod when_s1_removes_it {
        use super::*;

        fn act() -> Value {
            let env = setup_acked();
            attempt(
                &env,
                &[
                    "--session",
                    "s1",
                    "instructions",
                    "remove",
                    GLOBAL,
                    "--reason",
                    "covered by the skill",
                ],
            )
            .json()
        }

        #[test]
        fn then_the_envelope_names_s1_as_the_session() {
            assert_eq!(act()["session"], "s1");
        }

        #[test]
        fn then_the_instruction_names_s1_as_the_session_that_removed_it() {
            assert_eq!(act()["data"]["instruction"]["removed_session"], "s1");
        }
    }

    #[test]
    fn when_s1_adds_a_global_instruction_then_the_envelope_names_s1_as_the_session() {
        let env = setup_acked();

        let envelope = attempt(
            &env,
            &[
                "--session",
                "s1",
                "instructions",
                "add",
                "Say hello.",
                "--layer",
                "global",
                "--cadence",
                "close",
            ],
        )
        .json();

        assert_eq!(envelope["session"], "s1");
    }

    #[test]
    fn when_a_global_instruction_is_added_without_a_session_then_it_is_added() {
        let env = setup_acked();

        let run = attempt(
            &env,
            &[
                "instructions",
                "add",
                "Say hello.",
                "--layer",
                "global",
                "--cadence",
                "close",
            ],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}
