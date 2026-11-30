//! `--move-to` on `status remove` and `workflow delete` must name a status
//! that exists even when nothing moves, or the change is refused and nothing
//! changes (PR #27 round 1, review 6101207078 Low 3).

mod support;

use orcnotes_core::session::Session;
use orcnotes_core::workflow::{self, ChangeOptions};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode};
use support::{TestWorkspace, reason, start_session};

/// The baseline with the session s1 and no entries, so `work`'s `waiting`
/// and the whole `question` workflow are empty.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    (test, workspace, session)
}

mod given_an_empty_status_and_an_empty_workflow {
    use super::*;

    mod when_the_empty_status_is_removed_moving_to_a_status_that_does_not_exist {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let why = reason("unused");
            let error = test.write_err(|tx| {
                workflow::remove_status_with(
                    tx,
                    &workspace,
                    &session,
                    "work",
                    "waiting",
                    Some("no-such-status"),
                    ChangeOptions::reason(&why),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_status_not_found() {
            assert_eq!(act().2.code, ErrorCode::StatusNotFound);
        }

        #[test]
        fn then_the_status_still_exists() {
            let (mut test, workspace, _) = act();
            let work = test.read(|tx| workflow::get(tx, &workspace, "work"));
            assert!(work.status("waiting").is_ok());
        }
    }

    mod when_the_empty_workflow_is_deleted_moving_to_a_workflow_that_does_not_exist {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let why = reason("unused");
            let error = test.write_err(|tx| {
                workflow::delete_with(
                    tx,
                    &workspace,
                    &session,
                    "question",
                    Some(("nope", "nothing")),
                    ChangeOptions::reason(&why),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_workflow_not_found() {
            assert_eq!(act().2.code, ErrorCode::WorkflowNotFound);
        }

        #[test]
        fn then_the_workflow_still_exists() {
            let (mut test, workspace, _) = act();
            let listed = test.read(|tx| workflow::list(tx, &workspace));
            assert!(listed.iter().any(|found| found.name == "question"));
        }
    }

    #[test]
    fn when_the_empty_workflow_is_deleted_moving_to_a_status_that_does_not_exist_then_it_is_refused_as_status_not_found()
     {
        let (mut test, workspace, session) = setup();
        let why = reason("unused");

        let error = test.write_err(|tx| {
            workflow::delete_with(
                tx,
                &workspace,
                &session,
                "question",
                Some(("work", "nothing")),
                ChangeOptions::reason(&why),
            )
        });

        assert_eq!(error.code, ErrorCode::StatusNotFound);
    }
}
