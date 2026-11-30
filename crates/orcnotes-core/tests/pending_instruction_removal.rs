//! An instruction pending in an open session, of any layer, can't be
//! removed or edited instead of acknowledged: the change is refused with
//! `INSTRUCTIONS_PENDING`, naming the sessions, and changes nothing (spec
//! FR-016, FR-019, review finding `pending-instruction-removable`).

mod support;

use orcnotes_core::instruction::{self, Cadence, Instruction, Layer};
use orcnotes_core::session::{self, Session};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode};
use support::{TestWorkspace, reason_of, start_session};

/// The global start instruction the setup adds, after the baseline's i1 to
/// i2.
const GLOBAL: &str = "i3";

/// A baseline workspace with a global start instruction (i3), then the
/// session s1 started, so i3 is pending in s1.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    test.write(|tx| {
        instruction::add(
            tx,
            Layer::Global,
            None,
            None,
            Cadence::Start,
            "Read the notes.",
            None,
        )
    });
    let started = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    (test, workspace, started)
}

/// The IDs of the instructions pending in `session`.
fn pending_ids(test: &mut TestWorkspace, session: &Session) -> Vec<String> {
    test.read(|tx| instruction::pending(tx, session))
        .into_iter()
        .map(|pending| pending.instruction.id)
        .collect()
}

/// The instruction `id` as it stands.
fn current(test: &mut TestWorkspace, id: &str) -> Instruction {
    test.read(|tx| instruction::get(tx, id, None))
}

/// How many events instruction `id` has.
fn event_count(test: &mut TestWorkspace, id: &str) -> i64 {
    let row = current(test, id).row_id;
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT COUNT(*) FROM instruction_events WHERE instruction_id = ?1",
            [row],
            |r| r.get(0),
        )?)
    })
}

mod given_a_global_instruction_pending_in_an_open_session {
    use super::*;

    mod when_it_is_removed_without_a_session {
        use super::*;

        fn act() -> (TestWorkspace, Session, Error) {
            let (mut test, _, started) = setup();
            let error = test
                .write_err(|tx| instruction::remove(tx, GLOBAL, None, &reason_of("noise"), None));
            (test, started, error)
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(act().2.code, ErrorCode::InstructionsPending);
        }

        #[test]
        fn then_the_refusal_names_the_session() {
            assert_eq!(
                act().2.details.unwrap()["sessions"][0]["name"],
                serde_json::json!("s1")
            );
        }

        #[test]
        fn then_it_is_not_removed() {
            let (mut test, _, _) = act();
            assert!(current(&mut test, GLOBAL).removal.is_none());
        }

        #[test]
        fn then_it_is_still_pending_in_the_session() {
            let (mut test, started, _) = act();
            assert!(pending_ids(&mut test, &started).contains(&GLOBAL.to_owned()));
        }

        #[test]
        fn then_no_event_is_recorded() {
            let (mut test, _, _) = act();
            assert_eq!(event_count(&mut test, GLOBAL), 1);
        }
    }

    mod when_it_is_removed_in_the_session {
        use super::*;

        fn act() -> (TestWorkspace, Session, Error) {
            let (mut test, workspace, started) = setup();
            let error = test.write_err(|tx| {
                instruction::remove(
                    tx,
                    GLOBAL,
                    Some(&workspace),
                    &reason_of("noise"),
                    Some(&started),
                )
            });
            (test, started, error)
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(act().2.code, ErrorCode::InstructionsPending);
        }

        #[test]
        fn then_it_is_still_pending_in_the_session() {
            let (mut test, started, _) = act();
            assert!(pending_ids(&mut test, &started).contains(&GLOBAL.to_owned()));
        }
    }

    mod when_its_text_is_edited {
        use super::*;

        fn act() -> (TestWorkspace, Error) {
            let (mut test, _, _) = setup();
            let error = test.write_err(|tx| {
                instruction::edit(tx, GLOBAL, None, Some("Skip the notes."), None, None)
            });
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(act().1.code, ErrorCode::InstructionsPending);
        }

        #[test]
        fn then_its_text_is_unchanged() {
            let (mut test, _) = act();
            assert_eq!(current(&mut test, GLOBAL).text, "Read the notes.");
        }

        #[test]
        fn then_no_event_is_recorded() {
            let (mut test, _) = act();
            assert_eq!(event_count(&mut test, GLOBAL), 1);
        }
    }

    mod when_it_is_acknowledged_and_then_removed_in_the_session {
        use super::*;

        fn act() -> (TestWorkspace, Instruction) {
            let (mut test, workspace, started) = setup();
            let removed = test.write(|tx| {
                instruction::ack(tx, &workspace, &started, GLOBAL, None)?;
                let started = session::find(tx, &workspace, "s1")?;
                instruction::remove(
                    tx,
                    GLOBAL,
                    Some(&workspace),
                    &reason_of("covered by the skill"),
                    Some(&started),
                )
            });
            (test, removed)
        }

        #[test]
        fn then_it_names_the_session_that_removed_it() {
            let (_, removed) = act();
            assert_eq!(
                removed.removal.unwrap().removed_session.as_deref(),
                Some("s1")
            );
        }

        #[test]
        fn then_its_removed_event_lists_no_session_where_it_was_pending() {
            let (mut test, removed) = act();
            let details: String = test.read(|tx| {
                Ok(tx.query_row(
                    "SELECT details FROM instruction_events WHERE instruction_id = ?1 AND kind = 'removed'",
                    [removed.row_id],
                    |r| r.get(0),
                )?)
            });
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&details).unwrap()["sessions"],
                serde_json::json!([])
            );
        }

        #[test]
        fn then_its_removed_event_names_the_session() {
            let (mut test, removed) = act();
            let session: Option<String> = test.read(|tx| {
                Ok(tx.query_row(
                    "SELECT s.name FROM instruction_events e LEFT JOIN sessions s ON s.id = e.session_id
                      WHERE e.instruction_id = ?1 AND e.kind = 'removed'",
                    [removed.row_id],
                    |r| r.get(0),
                )?)
            });
            assert_eq!(session.as_deref(), Some("s1"));
        }
    }
}

mod given_a_harness_instruction_pending_in_an_open_session {
    use super::*;

    #[test]
    fn when_it_is_removed_then_it_is_refused_as_instructions_pending() {
        let mut test = TestWorkspace::new();
        test.write(|tx| {
            instruction::add(
                tx,
                Layer::Harness,
                Some("claude-code"),
                None,
                Cadence::Start,
                "Use the plan mode.",
                None,
            )
        });
        start_session(&mut test, "s1");

        let error =
            test.write_err(|tx| instruction::remove(tx, "i3", None, &reason_of("noise"), None));

        assert_eq!(error.code, ErrorCode::InstructionsPending);
    }
}
