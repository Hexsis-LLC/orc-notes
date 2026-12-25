//! Workflow, status, and session names match exactly, including case; a
//! name that differs only in case is refused naming the stored spelling,
//! and uniqueness stays case-insensitive (spec FR-034, AC-042, ADR 0002).

mod support;

use orcnotes_core::entry::{self, ListFilter};
use orcnotes_core::session::{self, Session};
use orcnotes_core::workflow::{self, NewStatus};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode};
use support::{TestWorkspace, ack_all, add_entry, reason, start_session};

/// Session s1 holding e1 in `work`/`todo`.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "Ship it", "work", "todo");
    (test, workspace, session)
}

mod given_the_baseline {
    use super::*;

    mod when_an_entry_moves_to_a_status_in_another_case {
        use super::*;

        fn act() -> Error {
            let (mut test, workspace, session) = setup();
            test.write_err(|tx| crate::support::set_status(tx, &workspace, &session, "e1", "Doing"))
        }

        #[test]
        fn then_it_is_refused_with_status_not_found() {
            assert_eq!(act().code, ErrorCode::StatusNotFound);
        }

        #[test]
        fn then_the_details_name_the_stored_spelling() {
            assert_eq!(act().details.unwrap()["did_you_mean"], "doing");
        }

        #[test]
        fn then_the_message_names_the_stored_spelling() {
            assert!(act().message.contains("'doing'"));
        }
    }

    mod when_a_workflow_is_named_in_another_case {
        use super::*;

        fn act() -> Error {
            let (mut test, workspace, _) = setup();
            test.test
                .store
                .read(|tx| workflow::get(tx, &workspace, "Work"))
                .unwrap_err()
        }

        #[test]
        fn then_it_is_refused_with_workflow_not_found() {
            assert_eq!(act().code, ErrorCode::WorkflowNotFound);
        }

        #[test]
        fn then_the_details_name_the_stored_spelling() {
            assert_eq!(act().details.unwrap()["did_you_mean"], "work");
        }
    }

    mod when_entries_are_listed_in_a_status_in_another_case {
        use super::*;

        fn act() -> Error {
            let (mut test, workspace, _) = setup();
            let filter = ListFilter {
                status: Some("DOING".to_owned()),
                ..Default::default()
            };
            test.test
                .store
                .read(|tx| entry::list(tx, &workspace, &filter))
                .unwrap_err()
        }

        #[test]
        fn then_it_is_refused_with_status_not_found() {
            assert_eq!(act().code, ErrorCode::StatusNotFound);
        }

        #[test]
        fn then_the_details_name_the_stored_spelling() {
            assert_eq!(act().details.unwrap()["did_you_mean"], "doing");
        }
    }

    #[test]
    fn when_a_status_differing_only_in_case_is_added_then_it_is_refused_with_status_exists() {
        let (mut test, workspace, session) = setup();
        let new = NewStatus {
            name: "Doing",
            group: Some(orcnotes_core::types::StatusGroup::InProgress),
            ..Default::default()
        };

        let error =
            test.write_err(|tx| workflow::add_status(tx, &workspace, &session, "work", new));

        assert_eq!(error.code, ErrorCode::StatusExists);
    }

    #[test]
    fn when_a_workflow_is_renamed_to_another_ones_name_in_another_case_then_it_is_refused_with_workflow_exists()
     {
        let (mut test, workspace, session) = setup();

        let error =
            test.write_err(|tx| workflow::rename(tx, &workspace, &session, "check", "Question"));

        assert_eq!(error.code, ErrorCode::WorkflowExists);
    }
}

mod given_a_session_s1 {
    use super::*;

    mod when_it_is_named_in_another_case {
        use super::*;

        fn act() -> Error {
            let (mut test, workspace, _) = setup();
            test.test
                .store
                .read(|tx| session::find(tx, &workspace, "S1"))
                .unwrap_err()
        }

        #[test]
        fn then_it_is_refused_with_session_not_found() {
            assert_eq!(act().code, ErrorCode::SessionNotFound);
        }

        #[test]
        fn then_the_details_name_the_stored_spelling() {
            assert_eq!(act().details.unwrap()["did_you_mean"], "s1");
        }
    }

    #[test]
    fn when_it_acts_by_a_name_in_another_case_then_it_is_refused_with_session_not_found() {
        let (mut test, workspace, _) = setup();

        let error = test
            .test
            .store
            .read(|tx| session::acting(tx, &workspace, "S1"))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::SessionNotFound);
    }
}

mod given_a_deleted_session_s2 {
    use super::*;

    #[test]
    fn when_it_is_restored_by_a_name_in_another_case_then_the_details_name_the_stored_spelling() {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        start_session(&mut test, "s2");
        ack_all(&mut test, "s2");
        support::close_session(&mut test, "s2").unwrap();
        test.write(|tx| {
            session::delete(
                tx,
                &workspace,
                "s2",
                &reason("tidying up"),
                Some(&support::words("Yes, delete it.")),
            )
        });

        let error =
            test.write_err(|tx| session::restore(tx, &workspace, "S2", None, &reason("back")));

        assert_eq!(error.details.unwrap()["did_you_mean"], "s2");
    }
}
