//! Every session write follows one protocol in the core: refused while
//! instructions are pending, then while the session holds an overdue entry
//! it doesn't resolve, and counted only once its work succeeds; a refusal
//! rolls the whole write back (ADR 0006, spec FR-016, FR-029, FR-040,
//! NFR-002).

mod support;

use orcnotes_core::entry::{self, EntryEdit, NewEntry};
use orcnotes_core::session::{self, Session};
use orcnotes_core::session_work;
use orcnotes_core::types::StalenessRule;
use orcnotes_core::workflow::{self, StatusChange};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{ErrorCode, clock};
use support::{TestWorkspace, ack_all, add_entry, reason, start_session};

const DAY: i64 = 86_400;

mod given_a_session_with_its_start_instruction_pending {
    use super::*;

    /// The baseline with the session s1 just started, so the baseline's
    /// start instruction is pending in it.
    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        (test, workspace, session)
    }

    mod when_an_entry_is_added {
        use super::*;

        /// The refusal, the workspace's entry count, and s1's write count.
        fn act() -> (orcnotes_core::Error, i64, i64) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                session_work::session_write(
                    tx,
                    &workspace,
                    &session,
                    &orcnotes_core::session_work::WriteOptions::default(),
                    || entry::add(tx, &workspace, &session, &new_entry()),
                )
            });
            let entries = entry_count(&mut test);
            (error, entries, write_count(&mut test, &workspace))
        }

        #[test]
        fn then_it_is_refused_as_instructions_pending() {
            assert_eq!(act().0.code, ErrorCode::InstructionsPending);
        }

        #[test]
        fn then_no_entry_is_written() {
            assert_eq!(act().1, 0);
        }

        #[test]
        fn then_the_write_isnt_counted() {
            assert_eq!(act().2, 0);
        }
    }
}

mod given_s1_holding_e1_overdue_and_e2_in_todo {
    use super::*;

    /// The baseline with `doing` checked within 1d; session s1, its
    /// instructions acknowledged, holds e1 in `doing` last changed two days
    /// ago and e2 in `todo`.
    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        ack_all(&mut test, "s1");
        let workspace = test.workspace.clone();
        test.write(|tx| {
            let change = StatusChange {
                check_within: Some(StalenessRule::from_secs(DAY)?),
                ..Default::default()
            };
            workflow::set_status(tx, &workspace, &session, "work", "doing", change)
        });
        add_entry(&mut test, &session, "ship", "work", "doing");
        add_entry(&mut test, &session, "other", "work", "todo");
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET updated_at = ?1, checked_at = ?1 WHERE number = 1",
                [clock::seconds_ago(2 * DAY)],
            )?;
            Ok(())
        });
        (test, workspace, session)
    }

    mod when_e2_is_retitled {
        use super::*;

        /// The refusal, e2's version before and after, and s1's write count
        /// before and after.
        fn act() -> (orcnotes_core::Error, (i64, i64), (i64, i64)) {
            let (mut test, workspace, session) = setup();
            let version_before = version_of(&mut test, &workspace, "e2");
            let count_before = write_count(&mut test, &workspace);
            let error = test.write_err(|tx| {
                session_work::session_write(
                    tx,
                    &workspace,
                    &session,
                    &orcnotes_core::session_work::WriteOptions::default(),
                    || {
                        let edit = EntryEdit {
                            title: Some("renamed".to_owned()),
                            ..Default::default()
                        };
                        entry::edit(tx, &workspace, &session, "e2", &edit)
                    },
                )
            });
            let versions = (version_before, version_of(&mut test, &workspace, "e2"));
            let counts = (count_before, write_count(&mut test, &workspace));
            (error, versions, counts)
        }

        #[test]
        fn then_it_is_refused_as_entries_overdue() {
            assert_eq!(act().0.code, ErrorCode::EntriesOverdue);
        }

        #[test]
        fn then_e2_keeps_its_version() {
            let (_, (before, after), _) = act();
            assert_eq!(after, before);
        }

        #[test]
        fn then_the_write_isnt_counted() {
            let (_, _, (before, after)) = act();
            assert_eq!(after, before);
        }
    }

    mod when_e1_is_touched_as_the_entry_it_resolves {
        use super::*;

        /// e1's version before and after, and s1's write count before and
        /// after.
        fn act() -> ((i64, i64), (i64, i64)) {
            let (mut test, workspace, session) = setup();
            let version_before = version_of(&mut test, &workspace, "e1");
            let count_before = write_count(&mut test, &workspace);
            test.write(|tx| {
                session_work::session_write(
                    tx,
                    &workspace,
                    &session,
                    &orcnotes_core::session_work::WriteOptions::resolving("e1"),
                    || entry::touch(tx, &workspace, &session, "e1", &reason("still going")),
                )
            });
            let versions = (version_before, version_of(&mut test, &workspace, "e1"));
            let counts = (count_before, write_count(&mut test, &workspace));
            (versions, counts)
        }

        #[test]
        fn then_e1_gets_a_new_version() {
            let ((before, after), _) = act();
            assert_eq!(after, before + 1);
        }

        #[test]
        fn then_the_write_is_counted() {
            let (_, (before, after)) = act();
            assert_eq!(after, before + 1);
        }
    }
}

mod given_a_session_able_to_write {
    use super::*;

    #[test]
    fn when_its_work_is_refused_then_the_write_isnt_counted() {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        ack_all(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "ship", "work", "todo");
        let before = write_count(&mut test, &workspace);

        test.write_err(|tx| {
            session_work::session_write(
                tx,
                &workspace,
                &session,
                &orcnotes_core::session_work::WriteOptions::resolving("e1"),
                || crate::support::set_status(tx, &workspace, &session, "e1", "todo"),
            )
        });

        assert_eq!(write_count(&mut test, &workspace), before);
    }
}

/// A new entry in `todo` of `work`.
fn new_entry() -> NewEntry {
    NewEntry {
        title: "ship".to_owned(),
        workflow: "work".to_owned(),
        status: "todo".to_owned(),
        next_step: Some(crate::support::next_step()),
        ..Default::default()
    }
}

/// The number of entries in the store.
fn entry_count(test: &mut TestWorkspace) -> i64 {
    test.read(|tx| Ok(tx.query_row("SELECT COUNT(*) FROM entries", [], |row| row.get(0))?))
}

/// The session s1's write count.
fn write_count(test: &mut TestWorkspace, workspace: &Workspace) -> i64 {
    test.read(|tx| Ok(session::find(tx, workspace, "s1")?.write_count))
}

/// An entry's latest version.
fn version_of(test: &mut TestWorkspace, workspace: &Workspace, id: &str) -> i64 {
    test.read(|tx| Ok(entry::get(tx, workspace, id)?.version))
}
