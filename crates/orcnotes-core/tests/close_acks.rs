mod support;

use orcnotes_core::instruction::{self, Cadence, Layer};
use orcnotes_core::session::{self, Session, SessionState};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode, clock};
use support::{TestWorkspace, add_entry, start_session};

/// The baseline's start instruction.
const START: &str = "i1";

/// The baseline's close instruction.
const CLOSE: &str = "i2";

/// A baseline workspace with the session s1 just started: its start
/// instruction pending, its close instruction not yet acknowledged.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let started = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    (test, workspace, started)
}

/// [`setup`] with the start instruction acknowledged.
fn setup_started() -> (TestWorkspace, Workspace, Session) {
    let (mut test, workspace, started) = setup();
    ack(&mut test, &workspace, &started, START);
    (test, workspace, started)
}

mod given_a_session_with_its_start_instruction_pending_and_an_unfinished_entry {
    use super::*;

    #[test]
    fn when_it_is_closed_then_it_is_refused_as_instructions_pending_before_not_empty() {
        let (mut test, _, started) = setup();
        add_entry(&mut test, &started, "unfinished", "work", "todo");

        let error = close_err(&mut test);

        assert_eq!(error.code, ErrorCode::InstructionsPending);
    }
}

mod given_a_started_session_with_an_unfinished_entry_and_its_close_instruction_unacknowledged {
    use super::*;

    /// [`setup_started`] with the entry `e1` in `doing`.
    fn setup() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, started) = setup_started();
        add_entry(&mut test, &started, "unfinished", "work", "doing");
        (test, workspace, started)
    }

    #[test]
    fn when_it_is_closed_then_it_is_refused_as_not_empty_before_the_close_instruction() {
        let (mut test, _, _) = setup();

        let error = close_err(&mut test);

        assert_eq!(error.code, ErrorCode::SessionNotEmpty);
    }

    #[test]
    fn when_the_close_instruction_is_acknowledged_after_a_close_refused_as_not_empty_then_it_is_refused_as_not_pending()
     {
        let (mut test, workspace, started) = setup();
        close_err(&mut test);

        let error = test.write_err(|tx| instruction::ack(tx, &workspace, &started, CLOSE, None));

        assert_eq!(error.code, ErrorCode::InstructionNotPending);
    }

    mod when_it_is_emptied_after_a_close_refused_as_not_empty_and_closed_again {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Session, Error) {
            let (mut test, workspace, started) = setup();
            close_err(&mut test);
            test.write(|tx| crate::support::set_status(tx, &workspace, &started, "e1", "done"));
            let error = close_err(&mut test);
            (test, workspace, started, error)
        }

        #[test]
        fn then_it_is_refused_over_the_close_instruction() {
            let (_, _, _, error) = act();
            assert_eq!(error.details.unwrap()["instructions"][0]["id"], CLOSE);
        }

        #[test]
        fn then_acknowledging_the_close_instruction_lets_the_next_close_succeed() {
            let (mut test, workspace, started, _) = act();
            ack(&mut test, &workspace, &started, CLOSE);
            let closed = support::close_session(&mut test, "s1").unwrap();
            assert_eq!(closed.state, SessionState::Closed);
        }
    }
}

mod given_an_empty_started_session_with_its_close_instruction_unacknowledged {
    use super::*;

    mod when_it_is_closed {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Session, Error) {
            let (mut test, workspace, started) = setup_started();
            let error = close_err(&mut test);
            (test, workspace, started, error)
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            let (_, _, _, error) = act();
            assert_eq!(error.code, ErrorCode::InstructionsPending);
        }

        #[test]
        fn then_the_refusal_lists_the_close_instruction() {
            let (_, _, _, error) = act();
            assert_eq!(error.details.unwrap()["instructions"][0]["id"], CLOSE);
        }

        #[test]
        fn then_the_session_stays_open() {
            let (mut test, workspace, _, _) = act();
            let found = test.read(|tx| session::find(tx, &workspace, "s1"));
            assert_eq!(found.state, SessionState::Open);
        }

        #[test]
        fn then_no_closed_event_is_recorded() {
            let (mut test, _, started, _) = act();
            let closed: i64 = test.read(|tx| {
                Ok(tx.query_row(
                    "SELECT COUNT(*) FROM session_events WHERE session_id = ?1 AND kind = 'closed'",
                    [started.id],
                    |row| row.get(0),
                )?)
            });
            assert_eq!(closed, 0);
        }
    }

    mod when_the_close_instruction_is_acknowledged_before_any_close {
        use super::*;

        fn act() -> Error {
            let (mut test, workspace, started) = setup_started();
            test.write_err(|tx| instruction::ack(tx, &workspace, &started, CLOSE, None))
        }

        #[test]
        fn then_it_is_refused_as_not_pending() {
            assert_eq!(act().code, ErrorCode::InstructionNotPending);
        }

        #[test]
        fn then_the_refusal_says_to_close_the_session_first() {
            let error = act();
            assert!(
                error
                    .message
                    .contains("run `orcnotes session close s1` first"),
                "{}",
                error.message
            );
        }
    }

    mod when_a_close_is_refused_over_the_close_instruction_and_it_is_acknowledged {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Session, String) {
            let (mut test, workspace, started) = setup_started();
            close_err(&mut test);
            let moment = ack(&mut test, &workspace, &started, CLOSE);
            (test, workspace, started, moment)
        }

        #[test]
        fn then_the_acknowledgement_is_for_the_close() {
            let (_, _, _, moment) = act();
            assert_eq!(moment, "close");
        }

        #[test]
        fn then_the_session_closes() {
            let (mut test, _, _, _) = act();
            let closed = support::close_session(&mut test, "s1").unwrap();
            assert_eq!(closed.state, SessionState::Closed);
        }

        #[test]
        fn then_acknowledging_it_again_is_refused_as_not_pending() {
            let (mut test, workspace, started, _) = act();
            let error =
                test.write_err(|tx| instruction::ack(tx, &workspace, &started, CLOSE, None));
            assert_eq!(error.code, ErrorCode::InstructionNotPending);
        }
    }

    #[test]
    fn when_a_close_instruction_of_another_harness_is_acknowledged_then_it_is_refused_as_not_pending()
     {
        let (mut test, workspace, started) = setup_started();
        let codex = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Harness,
                Some("codex"),
                None,
                Cadence::Close,
                "Wrap up the Codex plan",
                None,
            )
        });

        let error =
            test.write_err(|tx| instruction::ack(tx, &workspace, &started, &codex.id, None));

        assert_eq!(error.code, ErrorCode::InstructionNotPending);
    }
}

mod given_a_close_instruction_acknowledged_before_the_session_resumed {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, started) = setup_started();
        close_err(&mut test);
        ack(&mut test, &workspace, &started, CLOSE);
        // The acknowledgement came well before the resume.
        test.write(|tx| {
            tx.execute(
                "UPDATE instruction_acks SET acked_at = ?1",
                [clock::seconds_ago(60)],
            )?;
            Ok(())
        });
        test.write(|tx| session::resume(tx, &workspace, "s1", Some("claude-code")));
        ack(&mut test, &workspace, &started, START);
        (test, workspace, started)
    }

    #[test]
    fn when_the_close_instructions_due_are_found_then_it_is_due_again() {
        let (mut test, workspace, started) = setup();

        let due = test.read(|tx| instruction::close_due(tx, &workspace, &started));

        assert!(due.iter().any(|instruction| instruction.id == CLOSE));
    }
}

/// Acknowledges `id` in `session`, returning the moment it was due at.
fn ack(test: &mut TestWorkspace, workspace: &Workspace, session: &Session, id: &str) -> String {
    test.write(|tx| instruction::ack(tx, workspace, session, id, None))
        .moment
}

fn close_err(test: &mut TestWorkspace) -> Error {
    support::close_session(test, "s1").unwrap_err()
}
