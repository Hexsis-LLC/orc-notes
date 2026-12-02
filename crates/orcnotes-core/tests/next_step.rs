//! Every unfinished entry carries a next step and who takes it: required
//! when an entry is added, promoted, or changed into an unfinished status,
//! cleared when it finishes on any path, changed with `entry next` or `entry
//! edit`, and kept by workflow-level changes and session moves (spec FR-007
//! to FR-010, FR-013, AC-006 to AC-011).

mod support;

use orcnotes_core::entry::{self, ChangeNotes, Entry, EntryEdit, NewEntry};
use orcnotes_core::next_step::{NextBy, NextStep};
use orcnotes_core::session::Session;
use orcnotes_core::workflow::{self, ChangeOptions};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode, clock, fog, log, staleness};
use support::{TestWorkspace, add_entry, mark_deleted, reason, start_session};

/// Session s1 holding e1 "ship" in `work`/`doing` with the next step
/// "Carry on." taken by the agent (version 1).
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "ship", "work", "doing");
    (test, workspace, session)
}

mod given_a_next_step {
    use super::*;

    #[test]
    fn when_it_has_200_characters_then_it_is_accepted() {
        assert!(NextStep::new(&"a".repeat(200), "agent").is_ok());
    }

    #[test]
    fn when_it_has_201_characters_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            code(NextStep::new(&"a".repeat(201), "agent")),
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_it_is_blank_then_it_is_refused_as_invalid_input() {
        assert_eq!(code(NextStep::new("   ", "agent")), ErrorCode::InvalidInput);
    }

    #[test]
    fn when_it_holds_a_line_break_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            code(NextStep::new("one\ntwo", "agent")),
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_its_owner_is_outside_the_closed_set_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            code(NextStep::new("Ship it.", "robot")),
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_its_owner_is_subagent_then_it_is_taken_by_a_subagent() {
        assert_eq!(
            NextStep::new("Ship it.", "subagent").unwrap().by(),
            NextBy::Subagent
        );
    }
}

mod given_a_session {
    use super::*;

    mod when_an_entry_is_added_with_a_next_step {
        use super::*;

        fn act() -> Entry {
            let (mut test, workspace, session) = setup();
            let new = NewEntry {
                title: "plan".to_owned(),
                workflow: "work".to_owned(),
                status: "todo".to_owned(),
                next_step: Some(NextStep::new("Draft the plan.", "subagent").unwrap()),
                ..Default::default()
            };
            test.write(|tx| entry::add(tx, &workspace, &session, &new))
        }

        #[test]
        fn then_it_has_that_next_step() {
            assert_eq!(act().next_step.as_deref(), Some("Draft the plan."));
        }

        #[test]
        fn then_it_is_taken_by_that_owner() {
            assert_eq!(act().next_by, Some(NextBy::Subagent));
        }

        #[test]
        fn then_its_next_step_has_a_change_time() {
            assert!(act().next_step_changed_at.is_some());
        }

        #[test]
        fn then_its_first_version_keeps_the_next_step() {
            let (mut test, workspace, session) = setup();
            let new = NewEntry {
                title: "plan".to_owned(),
                workflow: "work".to_owned(),
                status: "todo".to_owned(),
                next_step: Some(NextStep::new("Draft the plan.", "subagent").unwrap()),
                ..Default::default()
            };
            test.write(|tx| entry::add(tx, &workspace, &session, &new));
            let first = test.read(|tx| entry::show_version(tx, &workspace, "e2", 1));
            assert_eq!(first.snapshot.next_step.as_deref(), Some("Draft the plan."));
        }
    }

    mod when_an_entry_is_added_without_a_next_step {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let new = NewEntry {
                title: "plan".to_owned(),
                workflow: "work".to_owned(),
                status: "todo".to_owned(),
                ..Default::default()
            };
            let error = test.write_err(|tx| entry::add(tx, &workspace, &session, &new));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(act().2.code, ErrorCode::NextStepRequired);
        }

        #[test]
        fn then_no_entry_is_written() {
            let (mut test, workspace, _) = act();
            let read = test.test.store.read(|tx| entry::get(tx, &workspace, "e2"));
            assert_eq!(read.unwrap_err().code, ErrorCode::EntryNotFound);
        }
    }

    #[test]
    fn when_a_fog_item_is_promoted_then_the_entry_has_the_next_step_given() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| fog::add(tx, &workspace, &session, "Which API?", None));
        let next = NextStep::new("Pick the API.", "agent").unwrap();

        let promoted =
            test.write(|tx| fog::promote(tx, &workspace, &session, "f1", "work", "todo", &next));

        assert_eq!(promoted.next_step.as_deref(), Some("Pick the API."));
    }
}

mod given_an_unfinished_entry_with_a_next_step {
    use super::*;

    mod when_it_moves_to_an_unfinished_status_without_a_next_step {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error =
                test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e1", "waiting"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(act().2.code, ErrorCode::NextStepRequired);
        }

        #[test]
        fn then_the_advice_gives_the_same_command_with_both_flags() {
            assert!(
                act().2.message.contains(
                    "`orcnotes entry status e1 waiting --next-step <text> --next-by <owner> --session s1`"
                ),
                "{}",
                act().2.message
            );
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").version, 1);
        }
    }

    mod when_it_moves_to_an_unfinished_status_with_a_next_step {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Entry) {
            let (mut test, workspace, session) = setup();
            let next = NextStep::new("Write the tests.", "subagent").unwrap();
            let moved = test.write(|tx| {
                entry::set_status_with(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    "waiting",
                    ChangeNotes::next_step(&next),
                )
            });
            (test, workspace, moved)
        }

        #[test]
        fn then_it_has_the_new_next_step() {
            assert_eq!(act().2.next_step.as_deref(), Some("Write the tests."));
        }

        #[test]
        fn then_its_version_names_the_next_step_as_changed() {
            let (mut test, workspace, _) = act();
            assert!(changed(&mut test, &workspace, "e1", 2).contains(&"next_step".to_owned()));
        }
    }

    mod when_it_finishes {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Entry) {
            let (mut test, workspace, session) = setup();
            let done = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));
            (test, workspace, done)
        }

        #[test]
        fn then_its_next_step_is_cleared() {
            assert_eq!(act().2.next_step, None);
        }

        #[test]
        fn then_its_owner_is_cleared() {
            assert_eq!(act().2.next_by, None);
        }

        #[test]
        fn then_the_finishing_version_names_the_next_step_as_changed() {
            let (mut test, workspace, _) = act();
            assert!(changed(&mut test, &workspace, "e1", 2).contains(&"next_step".to_owned()));
        }
    }

    mod when_it_finishes_with_a_next_step {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let next = NextStep::new("x", "agent").unwrap();
            let error = test.write_err(|tx| {
                entry::set_status_with(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    "done",
                    ChangeNotes::next_step(&next),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().2.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").version, 1);
        }
    }

    mod when_it_moves_to_another_workflow_without_a_next_step {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                entry::set_workflow(tx, &workspace, &session, "e1", "check", "todo")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(act().2.code, ErrorCode::NextStepRequired);
        }

        #[test]
        fn then_the_advice_gives_the_same_command_with_both_flags() {
            assert!(
                act().2.message.contains(
                    "`orcnotes entry workflow e1 check --status todo --next-step <text> --next-by <owner> --session s1`"
                ),
                "{}",
                act().2.message
            );
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").version, 1);
        }
    }

    #[test]
    fn when_it_moves_to_another_workflow_with_a_next_step_then_it_has_that_next_step() {
        let (mut test, workspace, session) = setup();
        let next = NextStep::new("Check it.", "agent").unwrap();

        let moved = test.write(|tx| {
            entry::set_workflow_with(
                tx,
                &workspace,
                &session,
                "e1",
                "check",
                "todo",
                ChangeNotes::next_step(&next),
            )
        });

        assert_eq!(moved.next_step.as_deref(), Some("Check it."));
    }

    #[test]
    fn when_it_moves_to_another_session_then_it_keeps_its_next_step() {
        let (mut test, workspace, session) = setup();
        start_session(&mut test, "s2");

        let moved = test.write(|tx| {
            entry::move_to_session(tx, &workspace, &session, "e1", "s2", &reason("hand over"))
        });

        assert_eq!(moved.next_step.as_deref(), Some(support::NEXT_STEP));
    }

    mod when_the_workflow_moves_its_entries_to_another_unfinished_status {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Entry) {
            let (mut test, workspace, session) = setup();
            test.write(|tx| {
                workflow::move_entries(
                    tx,
                    &workspace,
                    &session,
                    ("work", "doing"),
                    ("work", "waiting"),
                    &reason("reshaping"),
                )
            });
            let moved = get(&mut test, &workspace, "e1");
            (test, workspace, moved)
        }

        #[test]
        fn then_it_lands_in_the_new_status() {
            assert_eq!(act().2.status, "waiting");
        }

        #[test]
        fn then_it_keeps_its_next_step() {
            assert_eq!(act().2.next_step.as_deref(), Some(support::NEXT_STEP));
        }

        #[test]
        fn then_its_next_step_change_time_stays() {
            let (mut test, workspace, session) = setup();
            let before = get(&mut test, &workspace, "e1").next_step_changed_at;
            test.write(|tx| {
                workflow::move_entries(
                    tx,
                    &workspace,
                    &session,
                    ("work", "doing"),
                    ("work", "waiting"),
                    &reason("reshaping"),
                )
            });
            assert_eq!(
                get(&mut test, &workspace, "e1").next_step_changed_at,
                before
            );
        }
    }

    #[test]
    fn when_a_status_merge_finishes_it_then_its_next_step_is_cleared() {
        let (mut test, workspace, session) = setup();
        let why = reason("reshaping");

        test.write(|tx| {
            workflow::merge_status_with(
                tx,
                &workspace,
                &session,
                "work",
                "doing",
                "done",
                ChangeOptions::reason(&why),
            )
        });

        assert_eq!(get(&mut test, &workspace, "e1").next_step, None);
    }
}

mod given_a_finished_entry {
    use super::*;

    /// e1 of [`setup`] finished in `done` (version 2).
    fn setup_done() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));
        (test, workspace, session)
    }

    #[test]
    fn when_a_workflow_level_change_reopens_it_then_it_has_no_next_step() {
        let (mut test, workspace, session) = setup_done();

        test.write(|tx| {
            workflow::move_entries(
                tx,
                &workspace,
                &session,
                ("work", "done"),
                ("work", "doing"),
                &reason("reopening"),
            )
        });

        assert_eq!(get(&mut test, &workspace, "e1").next_step, None);
    }

    mod when_it_is_given_a_next_step {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_done();
            let next = NextStep::new("Ship again.", "agent").unwrap();
            let error =
                test.write_err(|tx| entry::set_next_step(tx, &workspace, &session, "e1", &next));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().2.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_advice_says_to_reopen_it_with_one() {
            assert!(
                act().2.message.contains(
                    "`orcnotes entry status e1 <status> --reason <text> --next-step <text> --next-by <owner>`"
                ),
                "{}",
                act().2.message
            );
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").version, 2);
        }
    }

    #[test]
    fn when_it_is_edited_with_a_next_step_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup_done();
        let edit = EntryEdit {
            next_step: Some(NextStep::new("Ship again.", "agent").unwrap()),
            ..Default::default()
        };

        let error = test.write_err(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    mod when_it_is_deleted_and_restored_with_a_next_step {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_done();
            test.write(|tx| entry::delete(tx, &workspace, &session, "e1", &reason("gone")));
            let why = reason("back");
            let next = NextStep::new("x", "agent").unwrap();
            let error = test.write_err(|tx| {
                entry::restore_with(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    ChangeNotes::reason(&why).with_next_step(&next),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().2.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_it_stays_deleted() {
            let (mut test, workspace, _) = act();
            assert!(get(&mut test, &workspace, "e1").deleted);
        }
    }
}

mod given_a_deleted_unfinished_entry {
    use super::*;

    /// e1 of [`setup`] marked deleted directly in the tables, as data from
    /// before deletion was guarded may hold.
    fn setup_deleted() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        mark_deleted(&mut test, 1);
        (test, workspace, session)
    }

    mod when_it_is_restored_without_a_next_step {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_deleted();
            let error = test
                .write_err(|tx| entry::restore(tx, &workspace, &session, "e1", &reason("back")));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(act().2.code, ErrorCode::NextStepRequired);
        }

        #[test]
        fn then_the_advice_gives_the_same_command_with_both_flags() {
            assert!(
                act().2.message.contains(
                    "`orcnotes entry restore e1 --reason <text> --next-step <text> --next-by <owner> --session s1`"
                ),
                "{}",
                act().2.message
            );
        }

        #[test]
        fn then_it_stays_deleted() {
            let (mut test, workspace, _) = act();
            assert!(get(&mut test, &workspace, "e1").deleted);
        }
    }

    #[test]
    fn when_it_is_restored_with_a_next_step_then_it_has_that_next_step() {
        let (mut test, workspace, session) = setup_deleted();
        let why = reason("back");
        let next = NextStep::new("Pick it up.", "agent").unwrap();

        let restored = test.write(|tx| {
            entry::restore_with(
                tx,
                &workspace,
                &session,
                "e1",
                ChangeNotes::reason(&why).with_next_step(&next),
            )
        });

        assert_eq!(restored.next_step.as_deref(), Some("Pick it up."));
    }
}

mod given_an_unfinished_entry_whose_next_step_changes {
    use super::*;

    mod when_entry_next_gives_a_new_next_step {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Entry) {
            let (mut test, workspace, session) = setup();
            let next = NextStep::new("Ask for review.", "subagent").unwrap();
            let changed =
                test.write(|tx| entry::set_next_step(tx, &workspace, &session, "e1", &next));
            (test, workspace, changed)
        }

        #[test]
        fn then_it_has_the_new_next_step() {
            assert_eq!(act().2.next_step.as_deref(), Some("Ask for review."));
        }

        #[test]
        fn then_it_writes_a_version() {
            assert_eq!(act().2.version, 2);
        }

        #[test]
        fn then_the_version_names_the_next_step_as_changed() {
            let (mut test, workspace, _) = act();
            assert!(changed(&mut test, &workspace, "e1", 2).contains(&"next_step".to_owned()));
        }

        #[test]
        fn then_the_version_names_the_owner_as_changed() {
            let (mut test, workspace, _) = act();
            assert!(changed(&mut test, &workspace, "e1", 2).contains(&"next_by".to_owned()));
        }
    }

    #[test]
    fn when_only_its_owner_changes_then_the_version_names_the_next_step_as_changed() {
        let (mut test, workspace, session) = setup();
        let next = NextStep::new(support::NEXT_STEP, "subagent").unwrap();

        test.write(|tx| entry::set_next_step(tx, &workspace, &session, "e1", &next));

        assert!(changed(&mut test, &workspace, "e1", 2).contains(&"next_step".to_owned()));
    }

    mod when_entry_next_gives_the_next_step_it_has {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let next = support::next_step();
            let error =
                test.write_err(|tx| entry::set_next_step(tx, &workspace, &session, "e1", &next));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_no_change() {
            assert_eq!(act().2.code, ErrorCode::NoChange);
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").version, 1);
        }
    }

    #[test]
    fn when_entry_next_runs_after_a_log_line_then_the_log_mark_is_that_line() {
        let (mut test, workspace, session) = setup();
        let line = test.write(|tx| log::add(tx, &workspace, &session, "Talked about e1.", &[]));
        let next = NextStep::new("Ask for review.", "subagent").unwrap();

        test.write(|tx| entry::set_next_step(tx, &workspace, &session, "e1", &next));

        let mark: Option<i64> = test.read(|tx| {
            Ok(tx.query_row(
                "SELECT next_step_log_mark FROM entries WHERE number = 1",
                [],
                |row| row.get(0),
            )?)
        });
        assert_eq!(mark, Some(line.row));
    }

    #[test]
    fn when_entry_next_runs_on_an_overdue_entry_then_it_is_no_longer_overdue() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            let change = workflow::StatusChange {
                check_within: Some(orcnotes_core::types::StalenessRule::from_secs(60)?),
                ..Default::default()
            };
            workflow::set_status(tx, &workspace, &session, "work", "doing", change)
        });
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET updated_at = ?1, checked_at = ?1 WHERE number = 1",
                [clock::seconds_ago(3_600)],
            )?;
            Ok(())
        });
        let next = NextStep::new("Ask for review.", "subagent").unwrap();

        test.write(|tx| entry::set_next_step(tx, &workspace, &session, "e1", &next));

        let overdue =
            test.read(|tx| staleness::list_overdue(tx, &workspace, &entry::ListFilter::default()));
        assert!(overdue.is_empty());
    }

    #[test]
    fn when_it_is_edited_with_a_new_next_step_then_it_has_that_next_step() {
        let (mut test, workspace, session) = setup();
        let edit = EntryEdit {
            next_step: Some(NextStep::new("Ask for review.", "subagent").unwrap()),
            ..Default::default()
        };

        let edited = test.write(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));

        assert_eq!(edited.next_step.as_deref(), Some("Ask for review."));
    }

    #[test]
    fn when_it_is_edited_with_only_the_next_step_it_has_then_it_is_refused_as_no_change() {
        let (mut test, workspace, session) = setup();
        let edit = EntryEdit {
            next_step: Some(support::next_step()),
            ..Default::default()
        };

        let error = test.write_err(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));

        assert_eq!(error.code, ErrorCode::NoChange);
    }
}

/// The error code of a next step that must be refused.
fn code(result: orcnotes_core::Result<NextStep>) -> ErrorCode {
    result.unwrap_err().code
}

/// Entry `id` as it is now.
fn get(test: &mut TestWorkspace, workspace: &Workspace, id: &str) -> Entry {
    test.read(|tx| entry::get(tx, workspace, id))
}

/// The changed fields of version `version` of entry `id`.
fn changed(test: &mut TestWorkspace, workspace: &Workspace, id: &str, version: i64) -> Vec<String> {
    test.read(|tx| entry::show_version(tx, workspace, id, version))
        .changed
}
