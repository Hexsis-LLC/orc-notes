//! A pending friction key is settled once, by the outcome its effective
//! policy allows or by `dismissed`; settling records the settlement, ends
//! the pending state, restarts the count, and isn't counted as a write; the
//! `instruction` outcome adds the instruction in the same transaction; a
//! refused settlement changes nothing (spec FR-025, FR-026, AC-024 to
//! AC-027, NFR-003; ADR 0010).

mod support;

use orcnotes_core::friction::{self, KeyState, NewInstruction, Outcome, Scope, Settled};
use orcnotes_core::instruction::{self, Cadence, Layer};
use orcnotes_core::session::Session;
use orcnotes_core::types::{Reason, UserSaid};
use orcnotes_core::workspace::{self, SettingsChange, Threshold, ThresholdChange};
use orcnotes_core::{Error, ErrorCode};
use support::{
    TestWorkspace, ack_all, friction_tables, record_friction, set_friction_policy, settle_friction,
    start_session,
};

const KEY: &str = "shell:quote-in-log-text";
const WORDS: &str = "fix shell friction, don't just tell me";

mod given_a_shell_key_pending_in_s1_under_the_default_policy {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = with_s1();
        for _ in 0..3 {
            record_friction(&mut test, &s1, "shell", KEY);
        }
        (test, s1)
    }

    mod when_it_is_settled_as_filed {
        use super::*;

        fn act() -> (Error, [i64; 6], [i64; 6]) {
            let (mut test, s1) = setup();
            let before = friction_tables(&mut test);
            let error = settle_friction(&mut test, &s1, KEY, &filed()).unwrap_err();
            (error, before, friction_tables(&mut test))
        }

        #[test]
        fn then_it_is_refused_as_friction_outcome_not_allowed() {
            assert_eq!(act().0.code, ErrorCode::FrictionOutcomeNotAllowed);
        }

        #[test]
        fn then_the_refusal_names_the_surface_mode() {
            let message = act().0.message;
            assert!(message.contains("`surface`"), "{message}");
        }

        #[test]
        fn then_the_refusal_names_where_the_policy_comes_from() {
            let message = act().0.message;
            assert!(message.contains("the default"), "{message}");
        }

        #[test]
        fn then_the_refusal_gives_the_settle_command_the_policy_allows() {
            let message = act().0.message;
            assert!(
                message.contains(&format!(
                    "`orcnotes friction settle {KEY} --outcome surfaced --note <text> --session s1`"
                )),
                "{message}"
            );
        }

        #[test]
        fn then_nothing_changes() {
            let (_, before, after) = act();
            assert_eq!(after, before);
        }
    }

    mod when_it_is_settled_as_surfaced {
        use super::*;

        fn act() -> (TestWorkspace, Session, Settled) {
            let (mut test, s1) = setup();
            let settled = settle_friction(&mut test, &s1, KEY, &surfaced()).unwrap();
            (test, s1, settled)
        }

        #[test]
        fn then_the_settlement_records_its_outcome_and_note() {
            let settlement = act().2.settlement;
            assert_eq!(
                (settlement.outcome.as_str(), settlement.note.as_deref()),
                ("surfaced", Some("proposed a quoting helper"))
            );
        }

        #[test]
        fn then_the_settlement_covers_the_three_occurrences() {
            assert_eq!(act().2.settlement.count, 3);
        }

        #[test]
        fn then_the_key_is_no_longer_pending() {
            let (mut test, s1, _) = act();
            let recorded = record_friction(&mut test, &s1, "shell", KEY);
            assert_eq!(recorded.key.pending_session, None);
        }

        #[test]
        fn then_the_next_occurrence_starts_the_count_at_1() {
            let (mut test, s1, _) = act();
            let recorded = record_friction(&mut test, &s1, "shell", KEY);
            assert_eq!(recorded.key.count, 1);
        }
    }

    #[test]
    fn when_it_is_settled_then_the_settlement_isnt_counted_as_a_write() {
        let (mut test, s1) = setup();
        let before = write_count(&mut test, &s1);

        settle_friction(&mut test, &s1, KEY, &surfaced()).unwrap();

        assert_eq!(write_count(&mut test, &s1), before);
    }

    #[test]
    fn when_it_is_settled_as_dismissed_then_it_is_accepted() {
        let (mut test, s1) = setup();

        let settled = settle_friction(&mut test, &s1, KEY, &dismissed()).unwrap();

        assert_eq!(settled.settlement.outcome.as_str(), "dismissed");
    }

    mod when_s2_settles_it {
        use super::*;

        fn act() -> (Error, [i64; 6], [i64; 6]) {
            let (mut test, _) = setup();
            let s2 = start_session(&mut test, "s2");
            ack_all(&mut test, "s2");
            let before = friction_tables(&mut test);
            let error = settle_friction(&mut test, &s2, KEY, &surfaced()).unwrap_err();
            (error, before, friction_tables(&mut test))
        }

        #[test]
        fn then_it_is_refused_as_not_in_acting_session() {
            assert_eq!(act().0.code, ErrorCode::NotInActingSession);
        }

        #[test]
        fn then_the_refusal_names_the_session_holding_it() {
            let message = act().0.message;
            assert!(message.contains("--session s1"), "{message}");
        }

        #[test]
        fn then_nothing_changes() {
            let (_, before, after) = act();
            assert_eq!(after, before);
        }
    }
}

mod given_a_shell_key_recorded_twice_in_s1 {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = with_s1();
        record_friction(&mut test, &s1, "shell", KEY);
        record_friction(&mut test, &s1, "shell", KEY);
        (test, s1)
    }

    mod when_it_is_settled {
        use super::*;

        fn act() -> (Error, [i64; 6], [i64; 6]) {
            let (mut test, s1) = setup();
            let before = friction_tables(&mut test);
            let error = settle_friction(&mut test, &s1, KEY, &surfaced()).unwrap_err();
            (error, before, friction_tables(&mut test))
        }

        #[test]
        fn then_it_is_refused_as_friction_not_pending() {
            assert_eq!(act().0.code, ErrorCode::FrictionNotPending);
        }

        #[test]
        fn then_the_refusal_gives_its_count_and_threshold() {
            let details = act().0.details.unwrap();
            assert_eq!(
                (details["count"].as_i64(), details["threshold"].as_i64()),
                (Some(2), Some(3))
            );
        }

        #[test]
        fn then_nothing_changes() {
            let (_, before, after) = act();
            assert_eq!(after, before);
        }
    }
}

mod given_a_shell_key_recorded_twice_in_s1_and_friction_after_lowered_to_1 {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = with_s1();
        record_friction(&mut test, &s1, "shell", KEY);
        record_friction(&mut test, &s1, "shell", KEY);
        let workspace = test.workspace.clone();
        test.write(|tx| {
            let change = SettingsChange {
                idle_after: None,
                thresholds: vec![ThresholdChange::new(Threshold::FrictionAfter, Some(1))],
                user_said: Some(UserSaid::new("one is enough").unwrap()),
            };
            workspace::set_settings(tx, &workspace, &s1, &change)
        });
        (test, s1)
    }

    #[test]
    fn then_its_state_is_threshold_reached() {
        let (mut test, _) = setup();
        let workspace = test.workspace.clone();

        let keys = test.read(|tx| friction::list(tx, &workspace, false, None));

        assert_eq!(keys[0].state, KeyState::ThresholdReached);
    }

    #[test]
    fn when_it_is_recorded_again_then_the_occurrence_makes_it_due() {
        let (mut test, s1) = setup();

        let recorded = record_friction(&mut test, &s1, "shell", KEY);

        assert!(recorded.due.is_some());
    }

    mod when_it_is_settled {
        use super::*;

        fn act() -> (Error, [i64; 6], [i64; 6]) {
            let (mut test, s1) = setup();
            let before = friction_tables(&mut test);
            let error = settle_friction(&mut test, &s1, KEY, &surfaced()).unwrap_err();
            (error, before, friction_tables(&mut test))
        }

        #[test]
        fn then_it_is_refused_as_friction_not_pending() {
            assert_eq!(act().0.code, ErrorCode::FrictionNotPending);
        }

        #[test]
        fn then_the_refusal_says_the_next_occurrence_makes_it_pending() {
            let message = act().0.message;
            assert!(
                message.contains("the next occurrence makes it pending"),
                "{message}"
            );
        }

        #[test]
        fn then_the_refusal_doesnt_give_its_count_as_2_of_1() {
            let message = act().0.message;
            assert!(!message.contains("2 of 1"), "{message}");
        }

        #[test]
        fn then_nothing_changes() {
            let (_, before, after) = act();
            assert_eq!(after, before);
        }
    }
}

mod given_a_workspace_with_s1_and_no_friction {
    use super::*;

    #[test]
    fn when_a_key_never_recorded_is_settled_then_it_is_refused_as_friction_not_pending() {
        let (mut test, s1) = with_s1();

        let error = settle_friction(&mut test, &s1, "tool-gap:none", &surfaced()).unwrap_err();

        assert_eq!(error.code, ErrorCode::FrictionNotPending);
    }
}

mod given_a_workspace_fix_policy_for_shell_and_a_shell_key_pending_in_s1 {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = with_s1();
        set_friction_policy(
            &mut test,
            Scope::Workspace,
            Some("shell"),
            Some("fix"),
            WORDS,
        )
        .unwrap();
        for _ in 0..3 {
            record_friction(&mut test, &s1, "shell", KEY);
        }
        (test, s1)
    }

    #[test]
    fn when_it_is_settled_as_filed_then_the_settlement_records_the_link() {
        let (mut test, s1) = setup();

        let settled = settle_friction(&mut test, &s1, KEY, &filed()).unwrap();

        assert_eq!(
            settled.settlement.link.as_deref(),
            Some("https://github.com/Hexsis-LLC/orc-notes/issues/40")
        );
    }

    #[test]
    fn when_it_is_settled_as_surfaced_then_it_is_refused_as_friction_outcome_not_allowed() {
        let (mut test, s1) = setup();

        let error = settle_friction(&mut test, &s1, KEY, &surfaced()).unwrap_err();

        assert_eq!(error.code, ErrorCode::FrictionOutcomeNotAllowed);
    }

    #[test]
    fn when_it_is_settled_as_dismissed_then_it_is_accepted() {
        let (mut test, s1) = setup();

        let settled = settle_friction(&mut test, &s1, KEY, &dismissed()).unwrap();

        assert_eq!(settled.settlement.outcome.as_str(), "dismissed");
    }
}

mod given_a_global_instruct_policy_and_a_shell_key_pending_in_s1 {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = with_s1();
        set_friction_policy(&mut test, Scope::Global, None, Some("instruct"), WORDS).unwrap();
        for _ in 0..3 {
            record_friction(&mut test, &s1, "shell", KEY);
        }
        (test, s1)
    }

    mod when_it_is_settled_with_a_global_start_instruction {
        use super::*;

        fn act() -> (TestWorkspace, Settled) {
            let (mut test, s1) = setup();
            let settled = settle_friction(&mut test, &s1, KEY, &instruct(Layer::Global)).unwrap();
            (test, settled)
        }

        #[test]
        fn then_the_instruction_is_added() {
            let (mut test, settled) = act();
            let added = settled.instruction.unwrap();
            let listed = test.read(|tx| instruction::list(tx, None, None, None, false));
            assert!(listed.iter().any(|listed| listed.id == added.id));
        }

        #[test]
        fn then_the_instruction_has_the_text_layer_and_cadence() {
            let added = act().1.instruction.unwrap();
            assert_eq!(
                (added.text.as_str(), added.layer, added.cadence),
                (
                    "Quote log text with single quotes",
                    Layer::Global,
                    Cadence::Start
                )
            );
        }

        #[test]
        fn then_the_settlement_records_the_instructions_id() {
            let settled = act().1;
            assert_eq!(
                settled.settlement.instruction,
                Some(settled.instruction.unwrap().id)
            );
        }
    }

    mod when_it_is_settled_with_a_harness_instruction_that_names_no_harness {
        use super::*;

        fn act() -> (Error, [i64; 6], [i64; 6]) {
            let (mut test, s1) = setup();
            let before = friction_tables(&mut test);
            let error =
                settle_friction(&mut test, &s1, KEY, &instruct(Layer::Harness)).unwrap_err();
            (error, before, friction_tables(&mut test))
        }

        #[test]
        fn then_it_is_refused_as_instructions_add_would_refuse_it() {
            assert_eq!(act().0.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_nothing_changes() {
            let (_, before, after) = act();
            assert_eq!(after, before);
        }
    }

    // `dismissed` is accepted under every policy (spec AC-027).
    #[test]
    fn when_it_is_settled_as_dismissed_then_it_is_accepted() {
        let (mut test, s1) = setup();

        let settled = settle_friction(&mut test, &s1, KEY, &dismissed()).unwrap();

        assert_eq!(settled.settlement.outcome.as_str(), "dismissed");
    }
}

/// The baseline with the session s1, its start instructions acknowledged.
fn with_s1() -> (TestWorkspace, Session) {
    let mut test = TestWorkspace::new();
    let s1 = start_session(&mut test, "s1");
    ack_all(&mut test, "s1");
    (test, s1)
}

fn surfaced() -> Outcome {
    Outcome::Surfaced {
        note: Reason::new("proposed a quoting helper", "note").unwrap(),
    }
}

fn filed() -> Outcome {
    Outcome::Filed {
        link: Reason::new("https://github.com/Hexsis-LLC/orc-notes/issues/40", "link").unwrap(),
    }
}

fn dismissed() -> Outcome {
    Outcome::Dismissed {
        reason: Reason::new("a one-off typo", "reason").unwrap(),
    }
}

fn instruct(layer: Layer) -> Outcome {
    Outcome::Instruction(NewInstruction {
        text: "Quote log text with single quotes".to_owned(),
        layer,
        harness: None,
        cadence: Cadence::Start,
    })
}

fn write_count(test: &mut TestWorkspace, session: &Session) -> i64 {
    test.read(|tx| Ok(orcnotes_core::session::get(tx, session.id)?.write_count))
}
