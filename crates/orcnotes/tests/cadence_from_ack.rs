//! An `every:<N>` or `every:<N>/<duration>` instruction counts from its
//! latest acknowledgement in the session and never comes due on the write
//! that acknowledges it (the owner's "Count from the ack"; issue #43;
//! retro-findings FR-044, AC-011).

mod support;

use serde_json::Value;
use support::{Env, instruction_texts};

const CHECK_IN: &str = "Check in with the user.";

/// Session s1 with a global instruction of `cadence`.
fn with_instruction(cadence: &str) -> Env {
    let env = Env::with_session();
    env.ok(&[
        "instructions",
        "add",
        CHECK_IN,
        "--layer",
        "global",
        "--cadence",
        cadence,
    ]);
    env
}

/// Writes a log line in s1, giving `extra` flags, and returns the envelope.
fn write(env: &Env, line: &str, extra: &[&str]) -> Value {
    let mut args = vec!["log", "add", line];
    args.extend_from_slice(extra);
    env.write(&args)
}

/// Whether the write's envelope made the instruction due.
fn brought_due(envelope: &Value) -> bool {
    instruction_texts(envelope)
        .iter()
        .any(|text| text == CHECK_IN)
}

/// The ID of the pending instruction.
fn pending_id(env: &Env) -> String {
    env.json(&["--session", "s1", "instructions", "pending"])["data"]["pending_instructions"][0]
        ["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Writes until the instruction comes due, at most `limit` writes.
fn bring_due(env: &Env, limit: usize) {
    for n in 1..=limit {
        if brought_due(&write(env, &format!("Line {n}."), &[])) {
            return;
        }
    }
    panic!("the instruction never came due");
}

mod given_an_every_3_instruction_that_is_due {
    use super::*;

    fn setup() -> (Env, String) {
        let env = with_instruction("every:3");
        bring_due(&env, 3);
        let id = pending_id(&env);
        (env, id)
    }

    mod when_a_write_carries_it_out_with_for {
        use super::*;

        fn act() -> (Env, Value) {
            let (env, id) = setup();
            let carried = write(&env, "Checked in.", &["--for", &id]);
            (env, carried)
        }

        #[test]
        fn then_that_write_doesnt_bring_it_due_again() {
            assert!(!brought_due(&act().1));
        }

        #[test]
        fn then_the_second_write_after_doesnt_bring_it_due() {
            let (env, _) = act();
            write(&env, "One.", &[]);
            assert!(!brought_due(&write(&env, "Two.", &[])));
        }

        #[test]
        fn then_the_third_write_after_brings_it_due() {
            let (env, _) = act();
            write(&env, "One.", &[]);
            write(&env, "Two.", &[]);
            assert!(brought_due(&write(&env, "Three.", &[])));
        }
    }

    mod when_it_is_acknowledged_with_instructions_ack {
        use super::*;

        fn act() -> Env {
            let (env, id) = setup();
            env.ok(&["--session", "s1", "instructions", "ack", &id]);
            env
        }

        #[test]
        fn then_the_second_write_after_doesnt_bring_it_due() {
            let env = act();
            write(&env, "One.", &[]);
            assert!(!brought_due(&write(&env, "Two.", &[])));
        }

        #[test]
        fn then_the_third_write_after_brings_it_due() {
            let env = act();
            write(&env, "One.", &[]);
            write(&env, "Two.", &[]);
            assert!(brought_due(&write(&env, "Three.", &[])));
        }
    }
}

mod given_an_every_1_instruction_that_is_due {
    use super::*;

    #[test]
    fn when_a_write_carries_it_out_with_for_then_that_write_doesnt_bring_it_due_again() {
        let env = with_instruction("every:1");
        bring_due(&env, 1);
        let id = pending_id(&env);
        let carried = write(&env, "Checked in.", &["--for", &id]);
        assert!(!brought_due(&carried));
    }
}

mod given_an_every_3_per_30m_instruction_carried_out_with_for {
    use super::*;

    /// The instruction due, carried out, and every row aged an hour, so
    /// only the acknowledgement's own time can hold it back.
    fn setup() -> Env {
        let env = with_instruction("every:3/30m");
        env.relax_context_check();
        env.sql(
            "UPDATE session_events SET at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-1 hour');
             UPDATE instruction_events SET at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-1 hour');",
        );
        bring_due(&env, 3);
        let id = pending_id(&env);
        write(&env, "Checked in.", &["--for", &id]);
        env
    }

    #[test]
    fn when_three_more_writes_come_within_30_minutes_then_it_isnt_due() {
        let env = setup();
        write(&env, "One.", &[]);
        write(&env, "Two.", &[]);
        assert!(!brought_due(&write(&env, "Three.", &[])));
    }

    #[test]
    fn when_three_more_writes_come_after_30_minutes_then_the_third_brings_it_due() {
        let env = setup();
        env.sql(
            "UPDATE instruction_acks SET acked_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-31 minutes');",
        );
        write(&env, "One.", &[]);
        write(&env, "Two.", &[]);
        assert!(brought_due(&write(&env, "Three.", &[])));
    }
}
