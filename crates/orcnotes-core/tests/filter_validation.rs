//! The core refuses a filter value that names nothing, so every adapter
//! does (spec FR-031, AC-039).

mod support;

use orcnotes_core::entry::{self, ListFilter, Since};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{ErrorCode, fog, session};
use support::{TestWorkspace, ack_all, add_entry, reason, start_session};

/// Session s1 holding e1 in `work`/`todo`.
fn setup() -> (TestWorkspace, Workspace) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "Ship it", "work", "todo");
    (test, workspace)
}

fn an_hour_ago() -> Since {
    entry::parse_since("1h").unwrap()
}

/// The error code of an entry list with `filter`.
fn list_code(filter: ListFilter) -> ErrorCode {
    let (mut test, workspace) = setup();
    test.test
        .store
        .read(|tx| entry::list(tx, &workspace, &filter))
        .unwrap_err()
        .code
}

mod given_no_session_named_typo {
    use super::*;

    #[test]
    fn when_entries_are_listed_in_it_then_it_is_refused_with_session_not_found() {
        let filter = ListFilter {
            session: Some("typo".to_owned()),
            ..Default::default()
        };

        assert_eq!(list_code(filter), ErrorCode::SessionNotFound);
    }

    #[test]
    fn when_fog_is_listed_in_it_then_it_is_refused_with_session_not_found() {
        let (mut test, workspace) = setup();

        let error = test
            .test
            .store
            .read(|tx| fog::list(tx, &workspace, Some("typo"), None))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::SessionNotFound);
    }

    #[test]
    fn when_entry_changes_are_listed_in_it_then_it_is_refused_with_session_not_found() {
        let (mut test, workspace) = setup();

        let error = test
            .test
            .store
            .read(|tx| entry::changes_since(tx, &workspace, &an_hour_ago(), Some("typo")))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::SessionNotFound);
    }

    #[test]
    fn when_fog_events_are_listed_in_it_then_it_is_refused_with_session_not_found() {
        let (mut test, workspace) = setup();

        let error = test
            .test
            .store
            .read(|tx| fog::events_since(tx, &workspace, &an_hour_ago(), Some("typo")))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::SessionNotFound);
    }

    #[test]
    fn when_session_events_are_listed_for_it_then_it_is_refused_with_session_not_found() {
        let (mut test, workspace) = setup();

        let error = test
            .test
            .store
            .read(|tx| session::events_after(tx, &workspace, "2000-01-01T00:00:00Z", Some("typo")))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::SessionNotFound);
    }
}

mod given_the_baseline_workflows {
    use super::*;

    #[test]
    fn when_entries_are_listed_in_an_unknown_workflow_then_it_is_refused_with_workflow_not_found() {
        let filter = ListFilter {
            workflow: Some("typo".to_owned()),
            ..Default::default()
        };

        assert_eq!(list_code(filter), ErrorCode::WorkflowNotFound);
    }

    #[test]
    fn when_entries_are_listed_in_a_status_no_workflow_has_then_it_is_refused_with_status_not_found()
     {
        let filter = ListFilter {
            status: Some("typo".to_owned()),
            ..Default::default()
        };

        assert_eq!(list_code(filter), ErrorCode::StatusNotFound);
    }

    #[test]
    fn when_entries_are_listed_in_a_status_outside_the_workflow_then_it_is_refused_with_status_not_found()
     {
        let filter = ListFilter {
            workflow: Some("work".to_owned()),
            status: Some("answered".to_owned()),
            ..Default::default()
        };

        assert_eq!(list_code(filter), ErrorCode::StatusNotFound);
    }

    #[test]
    fn when_entries_are_listed_under_an_unknown_parent_then_it_is_refused_with_entry_not_found() {
        let filter = ListFilter {
            parent: Some("e99".to_owned()),
            ..Default::default()
        };

        assert_eq!(list_code(filter), ErrorCode::EntryNotFound);
    }
}

mod given_a_deleted_session {
    use super::*;

    /// s2, closed and deleted.
    fn setup() -> (TestWorkspace, Workspace) {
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
        (test, workspace)
    }

    #[test]
    fn when_it_is_found_by_name_then_it_is_refused_with_session_not_found() {
        let (mut test, workspace) = setup();

        let error = test
            .test
            .store
            .read(|tx| session::find(tx, &workspace, "s2"))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::SessionNotFound);
    }

    #[test]
    fn when_it_is_found_by_name_then_the_refusal_says_it_is_deleted() {
        let (mut test, workspace) = setup();

        let error = test
            .test
            .store
            .read(|tx| session::find(tx, &workspace, "s2"))
            .unwrap_err();

        assert_eq!(error.details.unwrap()["deleted"], true);
    }
}
