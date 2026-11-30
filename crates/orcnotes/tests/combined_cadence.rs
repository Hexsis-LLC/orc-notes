mod support;

use serde_json::Value;
use support::{Env, instruction_texts};

/// The text of the `every:3/10m` instruction the scenarios add.
const TAKE_STOCK: &str = "Take stock.";

/// A session s1 that can write, with a global `every:3/10m` instruction.
fn with_combined_instruction() -> Env {
    let env = Env::with_session();
    env.ok(&[
        "instructions",
        "add",
        TAKE_STOCK,
        "--layer",
        "global",
        "--cadence",
        "every:3/10m",
    ]);
    env
}

mod given_a_workspace {
    use super::*;

    #[test]
    fn when_an_instruction_is_added_with_every_3_per_10m_then_its_cadence_reads_as_written() {
        let env = Env::with_session();

        let added = env.json(&[
            "instructions",
            "add",
            TAKE_STOCK,
            "--layer",
            "global",
            "--cadence",
            "every:3/10m",
        ]);

        assert_eq!(added["data"]["instruction"]["cadence"], "every:3/10m");
    }

    #[test]
    fn when_an_instruction_is_added_with_every_2_per_60m_then_instructions_list_shows_every_2_per_60m()
     {
        let env = Env::with_session();
        env.ok(&[
            "instructions",
            "add",
            TAKE_STOCK,
            "--layer",
            "global",
            "--cadence",
            "every:2/60m",
        ]);

        let listed = env.json(&["instructions", "list"]);

        let cadences: Vec<&Value> = listed["data"]["instructions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|instruction| instruction["text"] == TAKE_STOCK)
            .map(|instruction| &instruction["cadence"])
            .collect();
        assert_eq!(cadences, [&Value::from("every:2/60m")]);
    }

    #[test]
    fn when_an_instruction_is_added_with_every_3_per_0m_then_it_exits_2_naming_the_combined_cadence()
     {
        let env = Env::new();

        let run = env.run(&[
            "instructions",
            "add",
            "x",
            "--layer",
            "global",
            "--cadence",
            "every:3/0m",
        ]);

        assert!(
            run.code == 2 && run.stderr.contains("every:<N>/<duration>"),
            "{}",
            run.stderr
        );
    }
}

mod given_an_every_3_per_10m_instruction {
    use super::*;

    #[test]
    fn when_its_cadence_is_edited_to_every_5_per_1h_then_it_reads_every_5_per_1h() {
        let env = with_combined_instruction();

        let edited = env.json(&["instructions", "edit", "i3", "--cadence", "every:5/1h"]);

        assert_eq!(edited["data"]["instruction"]["cadence"], "every:5/1h");
    }

    #[test]
    fn when_three_log_lines_are_written_within_10_minutes_of_the_start_then_the_third_prints_no_instruction()
     {
        let env = with_combined_instruction();
        env.write(&["log", "add", "one"]);
        env.write(&["log", "add", "two"]);

        let third = env.write(&["log", "add", "three"]);

        assert!(!instruction_texts(&third).contains(&TAKE_STOCK.to_owned()));
    }

    /// The first due counts from the later of the start and the
    /// instruction's addition, so both are aged (spec FR-053).
    mod when_three_log_lines_are_written_11_minutes_after_the_start_and_the_addition {
        use super::*;

        fn act() -> (Env, Value) {
            let env = with_combined_instruction();
            env.sql(&format!(
                "UPDATE session_events SET at = '{0}'; UPDATE instruction_events SET at = '{0}';",
                orcnotes_core::clock::seconds_ago(660)
            ));
            env.write(&["log", "add", "one"]);
            env.write(&["log", "add", "two"]);
            let third = env.write(&["log", "add", "three"]);
            (env, third)
        }

        #[test]
        fn then_the_third_prints_it_as_due() {
            assert!(instruction_texts(&act().1).contains(&TAKE_STOCK.to_owned()));
        }

        #[test]
        fn then_it_is_pending_at_write_3() {
            let (env, _) = act();
            let pending = env.json(&["--session", "s1", "instructions", "pending"]);
            let found = pending["data"]["pending_instructions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|pending| pending["text"] == TAKE_STOCK)
                .cloned()
                .unwrap();
            assert_eq!(found["write_count"], 3);
        }
    }
}

/// s1 with five log lines, started eleven minutes ago (PR #38 review
/// 6103619541, `instruction.rs:868`; spec FR-053, AC-056).
mod given_a_session_with_5_writes_started_11_minutes_ago {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        for n in 1..=5 {
            env.write(&["log", "add", &format!("line {n}")]);
        }
        env.sql(&format!(
            "UPDATE session_events SET at = '{}'",
            orcnotes_core::clock::seconds_ago(660)
        ));
        env
    }

    #[test]
    fn when_s1_adds_an_every_2_per_10m_instruction_then_the_adding_write_doesnt_make_it_pending() {
        let env = setup();

        let added = env.write(&[
            "instructions",
            "add",
            TAKE_STOCK,
            "--layer",
            "workspace",
            "--cadence",
            "every:2/10m",
        ]);

        assert!(!instruction_texts(&added).contains(&TAKE_STOCK.to_owned()));
    }

    mod when_s1_adds_an_every_3_per_10m_instruction_and_it_was_added_11_minutes_ago {
        use super::*;

        /// The env after the add (write 6), with the addition aged 11
        /// minutes, so only the write count decides when it comes due.
        fn added() -> Env {
            let env = setup();
            env.write(&[
                "instructions",
                "add",
                TAKE_STOCK,
                "--layer",
                "workspace",
                "--cadence",
                "every:3/10m",
            ]);
            env.sql(&format!(
                "UPDATE instruction_events SET at = '{}'",
                orcnotes_core::clock::seconds_ago(660)
            ));
            env
        }

        #[test]
        fn then_the_second_write_after_the_add_doesnt_make_it_pending() {
            let env = added();
            env.write(&["log", "add", "write 7"]);

            let eighth = env.write(&["log", "add", "write 8"]);

            assert!(!instruction_texts(&eighth).contains(&TAKE_STOCK.to_owned()));
        }

        #[test]
        fn then_the_third_write_after_the_add_makes_it_pending() {
            let env = added();
            env.write(&["log", "add", "write 7"]);
            env.write(&["log", "add", "write 8"]);

            let ninth = env.write(&["log", "add", "write 9"]);

            assert!(instruction_texts(&ninth).contains(&TAKE_STOCK.to_owned()));
        }
    }
}
