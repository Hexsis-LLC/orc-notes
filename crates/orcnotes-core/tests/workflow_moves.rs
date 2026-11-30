//! `entry workflow` moves an entry to another workflow only: a move within
//! its own workflow goes through `entry status`, which checks transitions,
//! and a move into a status that requires a reason needs one (spec FR-013,
//! FR-024, review finding `entry-workflow-skips-transitions`).

mod support;

use orcnotes_core::entry::{self, ChangeNotes};
use orcnotes_core::session::Session;
use orcnotes_core::types::StatusGroup;
use orcnotes_core::workspace::{InitSource, Workspace};
use orcnotes_core::{Error, ErrorCode};
use support::{TestWorkspace, add_entry, build_workflow, reason, start_session};

/// An empty workspace with the workflow `flow` (`todo`, `doing`, `blocked`
/// in waiting and requiring a reason, `done`; todo -> doing, doing ->
/// blocked, blocked -> doing, doing -> done) and the workflow `other`
/// (`open`, `held` in waiting and requiring a reason, `closed`; from any
/// status to closed); session s1 holds e1 in `flow`'s `todo`, at version 1.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::with_source(InitSource::Empty);
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    test.write(|tx| {
        build_workflow(
            tx,
            &workspace,
            &session,
            "flow",
            &[
                ("todo", StatusGroup::Todo),
                ("doing", StatusGroup::InProgress),
                ("blocked", StatusGroup::Waiting),
                ("done", StatusGroup::Done),
            ],
            &[
                (Some("todo"), "doing"),
                (Some("doing"), "blocked"),
                (Some("blocked"), "doing"),
                (Some("doing"), "done"),
            ],
        )?;
        build_workflow(
            tx,
            &workspace,
            &session,
            "other",
            &[
                ("open", StatusGroup::Todo),
                ("held", StatusGroup::Waiting),
                ("closed", StatusGroup::Done),
            ],
            &[(None, "closed")],
        )?;
        for (workflow, status) in [("flow", "blocked"), ("other", "held")] {
            orcnotes_core::workflow::set_status(
                tx,
                &workspace,
                &session,
                workflow,
                status,
                orcnotes_core::workflow::StatusChange {
                    requires_reason: Some(true),
                    ..Default::default()
                },
            )?;
        }
        Ok(())
    });
    add_entry(&mut test, &session, "ship", "flow", "todo");
    (test, workspace, session)
}

/// An entry's workflow, status, and latest version.
fn state(test: &mut TestWorkspace, workspace: &Workspace) -> (String, String, i64) {
    let found = test.read(|tx| entry::get(tx, workspace, "e1"));
    (found.workflow, found.status, found.version)
}

mod given_an_entry_in_todo {
    use super::*;

    mod when_it_moves_to_its_own_workflow_in_another_status {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let why = reason("skipping ahead");
            let error = test.write_err(|tx| {
                crate::support::set_workflow_with(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    "flow",
                    "blocked",
                    ChangeNotes::reason(&why),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().2.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_refusal_points_to_entry_status() {
            assert!(act().2.message.contains("orcnotes entry status e1 blocked"));
        }

        #[test]
        fn then_the_entry_keeps_its_workflow_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                state(&mut test, &workspace),
                ("flow".to_owned(), "todo".to_owned(), 1)
            );
        }
    }

    mod when_it_moves_to_another_workflow_in_a_status_requiring_a_reason_without_one {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                crate::support::set_workflow(tx, &workspace, &session, "e1", "other", "held")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_reason_required() {
            assert_eq!(act().2.code, ErrorCode::ReasonRequired);
        }

        #[test]
        fn then_the_entry_keeps_its_workflow_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                state(&mut test, &workspace),
                ("flow".to_owned(), "todo".to_owned(), 1)
            );
        }
    }

    #[test]
    fn when_it_moves_to_another_workflow_in_a_status_requiring_a_reason_with_one_then_it_moves() {
        let (mut test, workspace, session) = setup();
        let why = reason("waiting on the vendor");

        let moved = test.write(|tx| {
            crate::support::set_workflow_with(
                tx,
                &workspace,
                &session,
                "e1",
                "other",
                "held",
                ChangeNotes::reason(&why),
            )
        });

        assert_eq!(
            (moved.workflow.as_str(), moved.status.as_str()),
            ("other", "held")
        );
    }
}

mod given_a_finished_entry {
    use super::*;

    /// e1 moved todo -> doing -> done, at version 3.
    fn setup_finished() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            crate::support::set_status(tx, &workspace, &session, "e1", "doing")?;
            crate::support::set_status(tx, &workspace, &session, "e1", "done")
        });
        (test, workspace, session)
    }

    mod when_it_moves_to_its_own_workflow_with_a_reason {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_finished();
            let why = reason("back to the start");
            let error = test.write_err(|tx| {
                crate::support::set_workflow_with(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    "flow",
                    "todo",
                    ChangeNotes::reason(&why),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().2.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_entry_keeps_its_workflow_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                state(&mut test, &workspace),
                ("flow".to_owned(), "done".to_owned(), 3)
            );
        }
    }
}
