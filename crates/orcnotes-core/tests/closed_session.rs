mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::entry::{self, NewEntry};
use orcnotes_core::session::Session;
use orcnotes_core::types::StatusGroup;
use orcnotes_core::workflow::{self, StatusChange};
use orcnotes_core::workspace::Workspace;
use support::{
    MOVE_REASON, TestWorkspace, ack_all, add_done_entry, add_entry, delete_moving, human_notes,
    mark_deleted, reason, remove_status_moving, start_session,
};

/// Session s1, closed, holding done entries e1 (with done child e2) and e4
/// (in `check`) and a deleted, unfinished e3; session s2 open and acting.
/// Each done entry was added in `doing` and finished at version 2.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let s1 = start_session(&mut test, "s1");
    let s2 = start_session(&mut test, "s2");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &s1, "parent", "work", "doing");
    let child = NewEntry {
        title: "child".into(),
        workflow: "work".into(),
        status: "doing".into(),
        parent: Some("e1".into()),
        next_step: Some(crate::support::next_step()),
        ..Default::default()
    };
    test.write(|tx| entry::add(tx, &workspace, &s1, &child));
    for id in ["e2", "e1"] {
        test.write(|tx| crate::support::set_status(tx, &workspace, &s1, id, "done"));
    }
    add_entry(&mut test, &s1, "deleted", "work", "todo");
    // Deleting an unfinished entry is refused, so it is deleted directly, as
    // data written before that may hold it.
    mark_deleted(&mut test, 3);
    add_done_entry(&mut test, &s1, "checked", "check");
    ack_all(&mut test, "s1");
    support::close_session(&mut test, "s1").unwrap();
    (test, workspace, s2)
}

mod given_a_closed_session_and_a_workflow_change {
    use super::*;

    mod when_its_done_status_is_regrouped_as_in_progress {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, orcnotes_core::Error) {
            let (mut test, workspace, s2) = setup();
            let change = StatusChange {
                group: Some(StatusGroup::InProgress),
                ..Default::default()
            };
            let error = test
                .write_err(|tx| workflow::set_status(tx, &workspace, &s2, "work", "done", change));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_closed_listing_the_entries() {
            let (_, _, error) = act();
            assert_eq!(
                (error.code, error.details.unwrap()["entries"].clone()),
                (ErrorCode::SessionClosed, serde_json::json!(["e1", "e2"]))
            );
        }

        #[test]
        fn then_the_status_stays_in_the_done_group() {
            let (mut test, workspace, _) = act();
            let work = test.read(|tx| workflow::get(tx, &workspace, "work"));
            assert_eq!(work.status("done").unwrap().group, StatusGroup::Done);
        }
    }

    #[test]
    fn when_its_done_status_is_marked_as_needing_the_human_then_it_is_allowed() {
        let (mut test, workspace, s2) = setup();
        let change = StatusChange {
            group: Some(StatusGroup::Done),
            needs_human: Some(true),
            ..Default::default()
        };

        let notes = human_notes(r#"{"e1": "For a person.", "e2": "For a person."}"#);
        let options = workflow::ChangeOptions {
            human_notes: Some(&notes),
            ..Default::default()
        };

        let work = test.write(|tx| {
            workflow::set_status_with(tx, &workspace, &s2, "work", "done", change, options)
        });

        assert!(work.workflow.status("done").unwrap().needs_human);
    }

    #[test]
    fn when_its_done_status_is_removed_moving_entries_to_doing_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let error =
            test.write_err(|tx| remove_status_moving(tx, &workspace, &s2, "work", "done", "doing"));

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_its_done_status_is_merged_into_doing_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let error = test.write_err(|tx| {
            workflow::merge_status(
                tx,
                &workspace,
                &s2,
                "work",
                "done",
                "doing",
                &reason(MOVE_REASON),
            )
        });

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_its_done_entries_move_to_doing_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let error = test.write_err(|tx| {
            workflow::move_entries(
                tx,
                &workspace,
                &s2,
                ("work", "done"),
                ("work", "doing"),
                &reason(MOVE_REASON),
            )
        });

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_its_entrys_workflow_is_deleted_moving_entries_to_todo_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let error =
            test.write_err(|tx| delete_moving(tx, &workspace, &s2, "check", ("work", "todo")));

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_a_refused_move_rolls_back_then_no_entry_gets_a_version() {
        let (mut test, workspace, s2) = setup();
        test.write_err(|tx| {
            workflow::move_entries(
                tx,
                &workspace,
                &s2,
                ("work", "done"),
                ("work", "doing"),
                &reason(MOVE_REASON),
            )
        });

        let e1 = test.read(|tx| entry::get(tx, &workspace, "e1"));

        assert_eq!((e1.status.as_str(), e1.version), ("done", 2));
    }
}

mod given_a_deleted_session_holding_a_done_entry {
    use super::*;

    mod when_its_done_status_is_regrouped_as_to_do {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let (mut test, workspace, s2) = setup();
            test.write(|tx| {
                orcnotes_core::session::delete(
                    tx,
                    &workspace,
                    "s1",
                    &support::reason_of("tidying up"),
                    Some(&support::words("Yes, delete it.")),
                )
            });
            let change = StatusChange {
                group: Some(StatusGroup::Todo),
                ..Default::default()
            };
            test.write_err(|tx| workflow::set_status(tx, &workspace, &s2, "work", "done", change))
        }

        #[test]
        fn then_the_details_mark_the_session_as_deleted() {
            assert_eq!(
                act().details.unwrap()["deleted_sessions"][0]["session"],
                "s1"
            );
        }

        #[test]
        fn then_the_message_says_to_restore_the_session_first() {
            assert!(act().message.contains("orcnotes session restore s1"));
        }
    }
}
