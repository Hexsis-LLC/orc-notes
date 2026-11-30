//! No command but `entry status` puts an entry in a done-group status: an
//! entry can't be added, promoted from fog, or moved to another workflow
//! straight into one (spec FR-021, FR-022).

mod support;

use orcnotes_core::entry::{self, ListFilter, NewEntry};
use orcnotes_core::session::Session;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode, fog};
use support::{TestWorkspace, add_entry, start_session};

fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    (test, workspace, session)
}

/// Every entry in the workspace, deleted or not, finished or not.
fn every_entry(test: &mut TestWorkspace, workspace: &Workspace) -> Vec<String> {
    let all = ListFilter {
        all: true,
        ..Default::default()
    };
    test.read(|tx| entry::list(tx, workspace, &all))
        .into_iter()
        .map(|summary| summary.id)
        .collect()
}

/// Adds "x" to `work` in `status`, which must be refused.
fn add_in(status: &str) -> (TestWorkspace, Workspace, Error) {
    let (mut test, workspace, session) = setup();
    let new = NewEntry {
        title: "x".into(),
        workflow: "work".into(),
        status: status.into(),
        next_step: Some(crate::support::next_step()),
        ..Default::default()
    };
    let error = test.write_err(|tx| entry::add(tx, &workspace, &session, &new));
    (test, workspace, error)
}

mod given_a_baseline_workspace {
    use super::*;

    mod when_an_entry_is_added_in_done {
        use super::*;

        #[test]
        fn then_it_is_refused_as_a_done_status() {
            assert_eq!(add_in("done").2.code, ErrorCode::StatusDoneNotAllowed);
        }

        #[test]
        fn then_the_refusal_names_the_unfinished_statuses() {
            assert!(
                add_in("done")
                    .2
                    .message
                    .contains("todo, doing, waiting, needs-human")
            );
        }

        #[test]
        fn then_no_entry_is_written() {
            let (mut test, workspace, _) = add_in("done");
            assert!(every_entry(&mut test, &workspace).is_empty());
        }
    }

    #[test]
    fn when_an_entry_is_added_in_dropped_then_it_is_refused_as_a_done_status() {
        assert_eq!(add_in("dropped").2.code, ErrorCode::StatusDoneNotAllowed);
    }

    #[test]
    fn when_an_entry_is_added_in_doing_then_it_starts_in_doing() {
        let (mut test, _, session) = setup();

        let added = add_entry(&mut test, &session, "x", "work", "doing");

        assert_eq!(added.status, "doing");
    }
}

mod given_an_entry_in_work {
    use super::*;

    fn setup_entry() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        add_entry(&mut test, &session, "ship", "work", "doing");
        (test, workspace, session)
    }

    mod when_it_moves_to_checks_done_status {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_entry();
            let error = test.write_err(|tx| {
                crate::support::set_workflow(tx, &workspace, &session, "e1", "check", "done")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_a_done_status() {
            assert_eq!(act().2.code, ErrorCode::StatusDoneNotAllowed);
        }

        #[test]
        fn then_the_refusal_says_to_finish_it_with_entry_status() {
            assert!(act().2.message.contains("orcnotes entry status e1 done"));
        }

        #[test]
        fn then_the_entry_keeps_its_workflow_status_and_version() {
            let (mut test, workspace, _) = act();
            let e1 = test.read(|tx| entry::get(tx, &workspace, "e1"));
            assert_eq!(
                (e1.workflow.as_str(), e1.status.as_str(), e1.version),
                ("work", "doing", 1)
            );
        }
    }
}

mod given_a_fog_item {
    use super::*;

    mod when_it_is_promoted_into_dropped {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            test.write(|tx| fog::add(tx, &workspace, &session, "which API?", None));
            let error = test.write_err(|tx| {
                fog::promote(
                    tx,
                    &workspace,
                    &session,
                    "f1",
                    "work",
                    "dropped",
                    &crate::support::next_step(),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_a_done_status() {
            assert_eq!(act().2.code, ErrorCode::StatusDoneNotAllowed);
        }

        #[test]
        fn then_the_fog_item_stays() {
            let (mut test, workspace, _) = act();
            assert_eq!(test.read(|tx| fog::get(tx, &workspace, "f1")).id, "f1");
        }

        #[test]
        fn then_no_entry_is_written() {
            let (mut test, workspace, _) = act();
            assert!(every_entry(&mut test, &workspace).is_empty());
        }
    }
}
