mod support;

use orcnotes_core::instruction::{self, Acknowledgement, Cadence, Instruction, Layer};
use orcnotes_core::session::{self, Session};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode};
use support::{TestWorkspace, reason_of, start_session};

/// The baseline's start instruction, the first instruction a baseline
/// workspace holds.
const START: &str = "i1";

/// The baseline's close instruction, never pending in a session that only
/// started.
const CLOSE: &str = "i2";

mod given_a_baseline_workspace {
    use super::*;

    mod when_a_session_starts {
        use super::*;

        fn act() -> Vec<String> {
            let mut test = TestWorkspace::new();
            let started = start_session(&mut test, "s1");
            pending_ids(&mut test, &started)
        }

        #[test]
        fn then_the_start_instruction_is_pending() {
            assert!(act().contains(&START.to_owned()));
        }

        #[test]
        fn then_the_close_instruction_is_not_pending() {
            assert!(!act().contains(&CLOSE.to_owned()));
        }
    }
}

mod given_a_session_with_its_start_instruction_pending {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let started = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        (test, workspace, started)
    }

    mod when_a_session_write_meets_the_pending_check {
        use super::*;

        fn act() -> Error {
            let (mut test, _, started) = setup();
            test.write_err(|tx| instruction::ensure_none_pending(tx, &started))
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(act().code, ErrorCode::InstructionsPending);
        }

        #[test]
        fn then_the_refusal_lists_the_start_instruction() {
            assert_eq!(act().details.unwrap()["instructions"][0]["id"], START);
        }

        #[test]
        fn then_the_refusal_says_how_to_acknowledge_it() {
            assert!(
                act()
                    .message
                    .contains("orcnotes instructions ack <id> --session s1")
            );
        }
    }

    mod when_the_start_instruction_is_acknowledged_with_a_note {
        use super::*;

        fn act() -> (TestWorkspace, Session, Acknowledgement) {
            let (mut test, workspace, started) = setup();
            let note = reason_of("Recorded the plan.");
            let acknowledged =
                test.write(|tx| instruction::ack(tx, &workspace, &started, START, Some(&note)));
            (test, started, acknowledged)
        }

        #[test]
        fn then_nothing_is_pending() {
            let (mut test, started, _) = act();
            assert!(pending_ids(&mut test, &started).is_empty());
        }

        #[test]
        fn then_the_acknowledgement_keeps_the_note() {
            let (_, _, acknowledged) = act();
            assert_eq!(acknowledged.note.as_deref(), Some("Recorded the plan."));
        }

        #[test]
        fn then_the_acknowledgement_is_stored_with_its_moment() {
            let (mut test, started, _) = act();
            let moment: String = test.read(|tx| {
                Ok(tx.query_row(
                    "SELECT moment FROM instruction_acks WHERE session_id = ?1",
                    [started.id],
                    |row| row.get(0),
                )?)
            });
            assert_eq!(moment, "start");
        }

        #[test]
        fn then_the_write_count_is_unchanged() {
            let (mut test, started, _) = act();
            assert_eq!(write_count(&mut test, &started), started.write_count);
        }

        #[test]
        fn then_a_session_write_passes_the_pending_check() {
            let (mut test, started, _) = act();
            test.write(|tx| instruction::ensure_none_pending(tx, &started));
        }
    }

    mod when_it_resumes {
        use super::*;

        fn act() -> (TestWorkspace, Session) {
            let (mut test, workspace, started) = setup();
            test.write(|tx| session::resume(tx, &workspace, "s1", Some("claude-code")));
            (test, started)
        }

        #[test]
        fn then_the_start_instruction_stays_one_pending_row() {
            let (mut test, started) = act();
            let rows: i64 = test.read(|tx| {
                Ok(tx.query_row(
                    "SELECT COUNT(*) FROM pending_instructions WHERE session_id = ?1",
                    [started.id],
                    |row| row.get(0),
                )?)
            });
            assert_eq!(rows, 1);
        }
    }

    #[test]
    fn when_an_instruction_that_isnt_pending_is_acknowledged_then_it_is_refused_as_not_pending() {
        let (mut test, workspace, started) = setup();

        let error = test.write_err(|tx| instruction::ack(tx, &workspace, &started, CLOSE, None));

        assert_eq!(error.code, ErrorCode::InstructionNotPending);
    }

    #[test]
    fn when_a_refused_acknowledgement_runs_then_no_acknowledgement_is_stored() {
        let (mut test, workspace, started) = setup();
        test.write_err(|tx| instruction::ack(tx, &workspace, &started, CLOSE, None));

        let acks: i64 = test.read(|tx| {
            Ok(
                tx.query_row("SELECT COUNT(*) FROM instruction_acks", [], |row| {
                    row.get(0)
                })?,
            )
        });

        assert_eq!(acks, 0);
    }
}

mod given_a_session_and_an_every_2_instruction {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session, Instruction) {
        let mut test = TestWorkspace::new();
        let every_2 = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Global,
                None,
                None,
                Cadence::Every(2),
                "Review",
                None,
            )
        });
        let started = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        (test, workspace, started, every_2)
    }

    #[test]
    fn when_one_write_is_counted_then_the_every_2_instruction_is_not_pending() {
        let (mut test, workspace, started, every_2) = setup();
        test.write(|tx| instruction::count_write(tx, &workspace, &started));

        assert!(!pending_ids(&mut test, &started).contains(&every_2.id));
    }

    mod when_two_writes_are_counted {
        use super::*;

        fn act() -> (TestWorkspace, Session, Instruction, Vec<Instruction>) {
            let (mut test, workspace, started, every_2) = setup();
            test.write(|tx| instruction::count_write(tx, &workspace, &started));
            let due = test.write(|tx| instruction::count_write(tx, &workspace, &started));
            (test, started, every_2, due)
        }

        #[test]
        fn then_the_second_returns_the_every_2_instruction() {
            let (_, _, every_2, due) = act();
            assert!(ids(&due).contains(&every_2.id));
        }

        #[test]
        fn then_the_every_2_instruction_is_pending_at_write_2() {
            let (mut test, started, every_2, _) = act();
            let pending = test.read(|tx| instruction::pending(tx, &started));
            let found = pending
                .iter()
                .find(|pending| pending.instruction.id == every_2.id)
                .unwrap();
            assert_eq!((found.moment.as_str(), found.write_count), ("write", 2));
        }
    }
}

mod given_a_closed_session_with_no_pending_instruction {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let started = start_session(&mut test, "s1");
        test.write(|tx| {
            tx.execute(
                "DELETE FROM pending_instructions WHERE session_id = ?1",
                [started.id],
            )?;
            tx.execute(
                "UPDATE sessions SET closed_at = 'then' WHERE id = ?1",
                [started.id],
            )?;
            Ok(())
        });
        let workspace = test.workspace.clone();
        (test, workspace, started)
    }

    #[test]
    fn when_it_is_reopened_then_its_start_instruction_is_pending() {
        let (mut test, workspace, started) = setup();
        test.write(|tx| session::reopen(tx, &workspace, "s1", &reason_of("More to do")));

        assert!(pending_ids(&mut test, &started).contains(&START.to_owned()));
    }
}

mod given_a_session_with_two_start_instructions_pending {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session, Instruction) {
        let mut test = TestWorkspace::new();
        let second = test.write(|tx| {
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
        (test, workspace, started, second)
    }

    mod when_both_are_acknowledged_at_once_with_a_note {
        use super::*;

        fn act() -> (TestWorkspace, Session, Vec<Acknowledgement>) {
            let (mut test, workspace, started, second) = setup();
            let note = reason_of("Did both.");
            let acknowledged = test.write(|tx| {
                instruction::ack_many(tx, &workspace, &started, &[START, &second.id], Some(&note))
            });
            (test, started, acknowledged)
        }

        #[test]
        fn then_nothing_is_pending() {
            let (mut test, started, _) = act();
            assert!(pending_ids(&mut test, &started).is_empty());
        }

        #[test]
        fn then_one_acknowledgement_is_stored_per_instruction() {
            let (mut test, started, _) = act();
            assert_eq!(ack_count(&mut test, &started), 2);
        }

        #[test]
        fn then_each_acknowledgement_keeps_the_shared_note() {
            let (_, _, acknowledged) = act();
            assert!(
                acknowledged
                    .iter()
                    .all(|ack| ack.note.as_deref() == Some("Did both."))
            );
        }
    }

    mod when_one_of_them_and_an_instruction_that_isnt_pending_are_acknowledged {
        use super::*;

        fn act() -> (TestWorkspace, Session, Error) {
            let (mut test, workspace, started, _) = setup();
            let error = test.write_err(|tx| {
                instruction::ack_many(tx, &workspace, &started, &[START, CLOSE], None)
            });
            (test, started, error)
        }

        #[test]
        fn then_it_is_refused_as_not_pending() {
            assert_eq!(act().2.code, ErrorCode::InstructionNotPending);
        }

        #[test]
        fn then_the_refusal_lists_the_instruction_that_isnt_pending() {
            assert_eq!(
                act().2.details.unwrap()["not_pending"],
                serde_json::json!([CLOSE])
            );
        }

        #[test]
        fn then_no_acknowledgement_is_stored() {
            let (mut test, started, _) = act();
            assert_eq!(ack_count(&mut test, &started), 0);
        }

        #[test]
        fn then_the_pending_one_stays_pending() {
            let (mut test, started, _) = act();
            assert!(pending_ids(&mut test, &started).contains(&START.to_owned()));
        }
    }

    mod when_one_of_them_is_named_twice {
        use super::*;

        fn act() -> (TestWorkspace, Session, Error) {
            let (mut test, workspace, started, _) = setup();
            let error = test.write_err(|tx| {
                instruction::ack_many(tx, &workspace, &started, &[START, START], None)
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
    }
}

fn ids(instructions: &[Instruction]) -> Vec<String> {
    instructions
        .iter()
        .map(|instruction| instruction.id.clone())
        .collect()
}

fn pending_ids(test: &mut TestWorkspace, session: &Session) -> Vec<String> {
    test.read(|tx| instruction::pending(tx, session))
        .into_iter()
        .map(|pending| pending.instruction.id)
        .collect()
}

fn write_count(test: &mut TestWorkspace, session: &Session) -> i64 {
    test.read(|tx| Ok(session::get(tx, session.id)?.write_count))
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
