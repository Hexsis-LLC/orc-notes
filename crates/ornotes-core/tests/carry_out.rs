mod support;

use ornotes_core::carry_out::{self, CarryOut};
use ornotes_core::instruction::{self, Cadence, Layer};
use ornotes_core::session::Session;
use ornotes_core::workspace::Workspace;
use ornotes_core::{Error, ErrorCode, fog, log};
use serde_json::{Value, json};
use support::{TestWorkspace, start_session};

/// The baseline's start instruction, pending in a session that just started.
const START: &str = "i1";

/// The baseline's every:10 instruction, not pending in a new session.
const EVERY_10: &str = "i2";

/// The start instruction [`given_a_session_with_two_start_instructions_pending`]
/// adds.
const SECOND_START: &str = "i4";

mod given_a_session_with_its_start_instruction_pending {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let started = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        (test, workspace, started)
    }

    mod when_a_log_line_is_written_for_it {
        use super::*;

        fn act() -> (TestWorkspace, Session) {
            let (mut test, workspace, started) = setup();
            test.write(|tx| {
                carry_out::session_write_for(
                    tx,
                    &workspace,
                    &started,
                    &ornotes_core::session_work::WriteOptions::default(),
                    &CarryOut::new("log add", &[START]),
                    || log::add(tx, &workspace, &started, "DB is 4 MB", &[]),
                )
            });
            (test, started)
        }

        #[test]
        fn then_the_line_is_written() {
            let (mut test, started) = act();
            assert_eq!(log_texts(&mut test, &started), ["DB is 4 MB"]);
        }

        #[test]
        fn then_the_start_instruction_is_no_longer_pending() {
            let (mut test, started) = act();
            assert!(pending_ids(&mut test, &started).is_empty());
        }

        #[test]
        fn then_its_acknowledgement_names_the_command_as_evidence() {
            let (mut test, started) = act();
            assert_eq!(evidence(&mut test, &started)["command"], "log add");
        }

        #[test]
        fn then_its_acknowledgement_names_the_line_as_evidence() {
            let (mut test, started) = act();
            assert_eq!(
                evidence(&mut test, &started)["log_lines"][0]["text"],
                "DB is 4 MB"
            );
        }

        #[test]
        fn then_the_write_is_counted() {
            let (mut test, started) = act();
            assert_eq!(write_count(&mut test, &started), 1);
        }
    }

    #[test]
    fn when_a_fog_item_is_added_for_it_then_its_acknowledgement_names_the_fog_item_as_evidence() {
        let (mut test, workspace, started) = setup();
        test.write(|tx| {
            carry_out::session_write_for(
                tx,
                &workspace,
                &started,
                &ornotes_core::session_work::WriteOptions::default(),
                &CarryOut::new("fog add", &[START]),
                || fog::add(tx, &workspace, &started, "Which DB?", None),
            )
        });

        assert_eq!(
            evidence(&mut test, &started)["fog"],
            json!([{"fog": "f1", "event": "added"}])
        );
    }

    mod when_a_log_line_is_written_for_it_and_an_instruction_that_isnt_pending {
        use super::*;

        fn act() -> (TestWorkspace, Session, Error) {
            let (mut test, workspace, started) = setup();
            let error = test.write_err(|tx| {
                carry_out::session_write_for(
                    tx,
                    &workspace,
                    &started,
                    &ornotes_core::session_work::WriteOptions::default(),
                    &CarryOut::new("log add", &[START, EVERY_10]),
                    || log::add(tx, &workspace, &started, "DB is 4 MB", &[]),
                )
            });
            (test, started, error)
        }

        #[test]
        fn then_it_is_refused_as_not_pending() {
            assert_eq!(act().2.code, ErrorCode::InstructionNotPending);
        }

        #[test]
        fn then_the_refusal_lists_the_instruction_that_isnt_pending() {
            assert_eq!(act().2.details.unwrap()["not_pending"], json!([EVERY_10]));
        }

        #[test]
        fn then_no_line_is_written() {
            let (mut test, started, _) = act();
            assert!(log_texts(&mut test, &started).is_empty());
        }

        #[test]
        fn then_the_start_instruction_stays_pending() {
            let (mut test, started, _) = act();
            assert_eq!(pending_ids(&mut test, &started), [START]);
        }
    }

    mod when_a_write_for_it_fails_its_own_rules {
        use super::*;

        fn act() -> (TestWorkspace, Session, Error) {
            let (mut test, workspace, started) = setup();
            let error = test.write_err(|tx| {
                carry_out::session_write_for(
                    tx,
                    &workspace,
                    &started,
                    &ornotes_core::session_work::WriteOptions::default(),
                    &CarryOut::new("log add", &[START]),
                    || log::add(tx, &workspace, &started, " ", &[]),
                )
            });
            (test, started, error)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().2.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_no_acknowledgement_is_stored() {
            let (mut test, started, _) = act();
            assert_eq!(ack_count(&mut test, &started), 0);
        }

        #[test]
        fn then_the_start_instruction_stays_pending() {
            let (mut test, started, _) = act();
            assert_eq!(pending_ids(&mut test, &started), [START]);
        }
    }
}

mod given_a_session_with_two_start_instructions_pending {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        test.write(|tx| {
            instruction::add(
                tx,
                Layer::Global,
                None,
                None,
                Cadence::Start,
                "Read the plan.",
                None,
            )
        });
        let started = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        (test, workspace, started)
    }

    mod when_a_log_line_is_written_for_only_one_of_them {
        use super::*;

        fn act() -> (TestWorkspace, Session, Error) {
            let (mut test, workspace, started) = setup();
            let error = test.write_err(|tx| {
                carry_out::session_write_for(
                    tx,
                    &workspace,
                    &started,
                    &ornotes_core::session_work::WriteOptions::default(),
                    &CarryOut::new("log add", &[START]),
                    || log::add(tx, &workspace, &started, "DB is 4 MB", &[]),
                )
            });
            (test, started, error)
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(act().2.code, ErrorCode::InstructionsPending);
        }

        #[test]
        fn then_the_refusal_lists_the_instruction_it_didnt_name() {
            assert_eq!(
                act().2.details.unwrap()["instructions"][0]["id"],
                SECOND_START
            );
        }

        #[test]
        fn then_no_line_is_written() {
            let (mut test, started, _) = act();
            assert!(log_texts(&mut test, &started).is_empty());
        }

        #[test]
        fn then_no_acknowledgement_is_stored() {
            let (mut test, started, _) = act();
            assert_eq!(ack_count(&mut test, &started), 0);
        }
    }

    #[test]
    fn when_a_log_line_is_written_for_both_then_nothing_is_pending() {
        let (mut test, workspace, started) = setup();
        test.write(|tx| {
            carry_out::session_write_for(
                tx,
                &workspace,
                &started,
                &ornotes_core::session_work::WriteOptions::default(),
                &CarryOut::new("log add", &[START, SECOND_START]),
                || log::add(tx, &workspace, &started, "Did both.", &[]),
            )
        });

        assert!(pending_ids(&mut test, &started).is_empty());
    }
}

fn pending_ids(test: &mut TestWorkspace, session: &Session) -> Vec<String> {
    test.read(|tx| instruction::pending(tx, session))
        .into_iter()
        .map(|pending| pending.instruction.id)
        .collect()
}

fn log_texts(test: &mut TestWorkspace, session: &Session) -> Vec<String> {
    test.read(|tx| log::recent(tx, session, 10))
        .into_iter()
        .map(|line| line.text)
        .collect()
}

fn write_count(test: &mut TestWorkspace, session: &Session) -> i64 {
    test.read(|tx| Ok(ornotes_core::session::get(tx, session.id)?.write_count))
}

fn ack_count(test: &mut TestWorkspace, session: &Session) -> i64 {
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT COUNT(*) FROM instruction_acks WHERE session_id = ?1",
            [session.id],
            |row| row.get(0),
        )?)
    })
}

/// The evidence of the session's latest acknowledgement.
fn evidence(test: &mut TestWorkspace, session: &Session) -> Value {
    let text: String = test.read(|tx| {
        Ok(tx.query_row(
            "SELECT evidence FROM instruction_acks WHERE session_id = ?1 ORDER BY id DESC LIMIT 1",
            [session.id],
            |row| row.get(0),
        )?)
    });
    serde_json::from_str(&text).unwrap()
}
