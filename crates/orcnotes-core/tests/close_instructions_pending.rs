//! A `session close` refused over close instructions stores them as pending
//! in the session, and stores nothing else, so they hold its next close,
//! though not its other writes, and can't be removed or edited instead of
//! acknowledged (spec FR-016, FR-017, FR-019, AC-023, review finding
//! `close-instructions-dodge`, PR #27 round 3 Low 2).

mod support;

use orcnotes_core::instruction::{self, Cadence, Instruction, Layer};
use orcnotes_core::session::{self, Session, SessionState};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode, session_work};
use std::collections::BTreeMap;
use support::{TestWorkspace, add_entry, close_session, reason_of, start_session};

/// The baseline's start instruction.
const START: &str = "i1";

/// The baseline's workspace close instruction.
const CLOSE: &str = "i2";

/// The global close instruction the setup adds.
const GLOBAL_CLOSE: &str = "i3";

/// A baseline workspace with a global close instruction (i3) and the empty
/// session s1, its start instruction acknowledged: the close instructions
/// i2 and i3 apply to it, and neither is acknowledged.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    test.write(|tx| {
        instruction::add(
            tx,
            Layer::Global,
            None,
            None,
            Cadence::Close,
            "Write the hand-off note.",
            None,
        )
    });
    let started = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    test.write(|tx| instruction::ack(tx, &workspace, &started, START, None));
    (test, workspace, started)
}

/// [`setup`], then a close of s1 refused over its close instructions.
fn setup_refused() -> (TestWorkspace, Workspace, Session) {
    let (mut test, workspace, started) = setup();
    close_session(&mut test, "s1").unwrap_err();
    (test, workspace, started)
}

mod given_an_empty_session_with_its_close_instructions_unacknowledged {
    use super::*;

    mod when_it_is_closed {
        use super::*;

        struct Outcome {
            test: TestWorkspace,
            started: Session,
            before: Session,
            counts_before: BTreeMap<String, i64>,
            error: Error,
        }

        fn act() -> Outcome {
            let (mut test, _, started) = setup();
            let before = test.read(|tx| session::get(tx, started.id));
            let counts_before = row_counts(&mut test);
            let error = close_session(&mut test, "s1").unwrap_err();
            Outcome {
                test,
                started,
                before,
                counts_before,
                error,
            }
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(act().error.code, ErrorCode::InstructionsPending);
        }

        #[test]
        fn then_each_close_instruction_is_pending_in_it_at_the_close() {
            let Outcome {
                mut test, started, ..
            } = act();
            let pending: Vec<(String, String)> = test
                .read(|tx| instruction::pending(tx, &started))
                .into_iter()
                .map(|pending| (pending.instruction.id, pending.moment))
                .collect();
            assert_eq!(
                pending,
                [
                    (GLOBAL_CLOSE.to_owned(), "close".to_owned()),
                    (CLOSE.to_owned(), "close".to_owned())
                ]
            );
        }

        #[test]
        fn then_nothing_but_the_pending_close_rows_is_stored() {
            let Outcome {
                mut test,
                counts_before,
                ..
            } = act();
            let after = row_counts(&mut test);
            let changed: BTreeMap<String, i64> = after
                .iter()
                .map(|(table, count)| (table.clone(), count - counts_before[table]))
                .filter(|(_, difference)| *difference != 0)
                .collect();
            assert_eq!(
                changed,
                BTreeMap::from([("pending_instructions".to_owned(), 2)])
            );
        }

        #[test]
        fn then_the_session_row_is_unchanged() {
            let Outcome {
                mut test,
                started,
                before,
                ..
            } = act();
            assert_eq!(test.read(|tx| session::get(tx, started.id)), before);
        }
    }
}

mod given_a_close_refused_over_the_close_instructions {
    use super::*;

    mod when_the_global_close_instruction_is_removed {
        use super::*;

        fn act() -> (TestWorkspace, Error) {
            let (mut test, _, _) = setup_refused();
            let error = test.write_err(|tx| {
                instruction::remove(tx, GLOBAL_CLOSE, None, &reason_of("dodge"), None)
            });
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(act().1.code, ErrorCode::InstructionsPending);
        }

        #[test]
        fn then_the_refusal_names_the_session() {
            assert_eq!(act().1.details.unwrap()["sessions"][0]["name"], "s1");
        }

        #[test]
        fn then_it_is_not_removed() {
            let (mut test, _) = act();
            assert!(current(&mut test, GLOBAL_CLOSE).removal.is_none());
        }

        #[test]
        fn then_no_event_is_recorded() {
            let (mut test, _) = act();
            assert_eq!(event_count(&mut test, GLOBAL_CLOSE), 1);
        }
    }

    mod when_the_global_close_instruction_is_given_another_cadence {
        use super::*;

        fn act() -> (TestWorkspace, Error) {
            let (mut test, _, _) = setup_refused();
            let error = test.write_err(|tx| {
                instruction::edit(tx, GLOBAL_CLOSE, None, None, Some(Cadence::Start), None)
            });
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(act().1.code, ErrorCode::InstructionsPending);
        }

        #[test]
        fn then_its_cadence_is_still_close() {
            let (mut test, _) = act();
            assert_eq!(current(&mut test, GLOBAL_CLOSE).cadence, Cadence::Close);
        }
    }

    #[test]
    fn when_the_global_close_instruction_is_given_new_text_then_it_is_refused_as_instructions_pending()
     {
        let (mut test, _, _) = setup_refused();

        let error = test.write_err(|tx| {
            instruction::edit(tx, GLOBAL_CLOSE, None, Some("Skip it."), None, None)
        });

        assert_eq!(error.code, ErrorCode::InstructionsPending);
    }

    #[test]
    fn when_the_session_writes_then_the_write_is_counted() {
        let (mut test, workspace, started) = setup_refused();

        test.write(|tx| {
            session_work::session_write(
                tx,
                &workspace,
                &started,
                &orcnotes_core::session_work::WriteOptions::default(),
                || Ok(()),
            )
        });

        assert_eq!(
            test.read(|tx| session::get(tx, started.id)).write_count,
            started.write_count + 1
        );
    }

    mod when_the_session_closes_again {
        use super::*;

        fn act() -> Error {
            let (mut test, _, _) = setup_refused();
            close_session(&mut test, "s1").unwrap_err()
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(act().code, ErrorCode::InstructionsPending);
        }

        #[test]
        fn then_the_refusal_lists_the_global_close_instruction() {
            let listed = act().details.unwrap()["instructions"].clone();
            assert!(
                listed
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|instruction| instruction["id"] == GLOBAL_CLOSE),
                "{listed}"
            );
        }

        #[test]
        fn then_the_refusal_says_to_acknowledge_each_and_close_again() {
            assert!(
                act()
                    .message
                    .contains("for each, then run `orcnotes session close s1` again"),
                "{}",
                act().message
            );
        }
    }

    mod when_each_pending_instruction_is_acknowledged_and_the_session_closed {
        use super::*;

        fn act() -> Session {
            let (mut test, workspace, started) = setup_refused();
            let pending = test.read(|tx| instruction::pending(tx, &started));
            for listed in pending {
                test.write(|tx| {
                    instruction::ack(tx, &workspace, &started, &listed.instruction.id, None)
                });
            }
            close_session(&mut test, "s1").unwrap()
        }

        #[test]
        fn then_the_session_closes() {
            assert_eq!(act().state, SessionState::Closed);
        }
    }
}

mod given_a_session_with_an_unfinished_entry_and_its_close_instructions_unacknowledged {
    use super::*;

    #[test]
    fn when_it_is_closed_then_no_close_instruction_is_stored_as_pending() {
        let (mut test, _, started) = setup();
        add_entry(&mut test, &started, "unfinished", "work", "todo");

        close_session(&mut test, "s1").unwrap_err();

        assert!(
            test.read(|tx| instruction::pending(tx, &started))
                .is_empty()
        );
    }
}

mod given_no_close_attempted {
    use super::*;

    #[test]
    fn when_the_global_close_instruction_is_given_new_text_then_it_changes() {
        let (mut test, _, _) = setup();

        let edited = test.write(|tx| {
            instruction::edit(
                tx,
                GLOBAL_CLOSE,
                None,
                Some("Write the summary."),
                None,
                None,
            )
        });

        assert_eq!(edited.text, "Write the summary.");
    }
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

/// The number of rows in each of the database's own tables.
fn row_counts(test: &mut TestWorkspace) -> BTreeMap<String, i64> {
    test.read(|tx| {
        let tables: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            )?;
            stmt.query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        let mut counts = BTreeMap::new();
        for table in tables {
            let count: i64 =
                tx.query_row(&format!("SELECT COUNT(*) FROM \"{table}\""), [], |row| {
                    row.get(0)
                })?;
            counts.insert(table, count);
        }
        Ok(counts)
    })
}
