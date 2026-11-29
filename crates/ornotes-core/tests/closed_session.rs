mod support;

use ornotes_core::entry::{self, NewEntry};
use ornotes_core::session::Session;
use ornotes_core::types::StatusGroup;
use ornotes_core::workflow::{self, StatusChange};
use ornotes_core::workspace::Workspace;
use ornotes_core::{ErrorCode, fog, session_work};
use support::{
    TestWorkspace, add_done_entry, add_entry, human_notes, mark_deleted, reason,
    set_status_because, start_session,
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
        ..Default::default()
    };
    test.write(|tx| entry::add(tx, &workspace, &s1, &child));
    for id in ["e2", "e1"] {
        test.write(|tx| entry::set_status(tx, &workspace, &s1, id, "done"));
    }
    add_entry(&mut test, &s1, "deleted", "work", "todo");
    // Deleting an unfinished entry is refused, so it is deleted directly, as
    // data written before that may hold it.
    mark_deleted(&mut test, 3);
    add_done_entry(&mut test, &s1, "checked", "check");
    test.write(|tx| session_work::close(tx, &workspace, "s1"));
    (test, workspace, s2)
}

mod given_a_closed_session_holding_done_entries {
    use super::*;

    mod when_one_of_its_entries_moves_back_to_doing {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, ornotes_core::Error) {
            let (mut test, workspace, s2) = setup();
            let error = test
                .write_err(|tx| set_status_because(tx, &workspace, &s2, "e1", "doing", "reopened"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_closed() {
            let (_, _, error) = act();
            assert_eq!(error.code, ErrorCode::SessionClosed);
        }

        #[test]
        fn then_the_entry_stays_done() {
            let (mut test, workspace, _) = act();
            let e1 = test.read(|tx| entry::get(tx, &workspace, "e1"));
            assert_eq!((e1.status.as_str(), e1.version), ("done", 2));
        }
    }

    #[test]
    fn when_one_of_its_entries_moves_to_dropped_then_it_is_allowed() {
        let (mut test, workspace, s2) = setup();

        let moved =
            test.write(|tx| set_status_because(tx, &workspace, &s2, "e1", "dropped", "not needed"));

        assert_eq!(moved.status, "dropped");
    }

    #[test]
    fn when_one_of_its_entries_moves_to_another_workflows_unfinished_status_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let why = reason("reopened as a check");

        let error = test.write_err(|tx| {
            entry::set_workflow_with(
                tx,
                &workspace,
                &s2,
                "e1",
                "check",
                "todo",
                entry::ChangeNotes::reason(&why),
            )
        });

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_its_deleted_unfinished_entry_is_restored_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let error = test.write_err(|tx| entry::restore(tx, &workspace, &s2, "e3"));

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_fog_is_added_to_one_of_its_entries_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let error = test.write_err(|tx| fog::add(tx, &workspace, &s2, "unknown", Some("e1")));

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }
}

mod given_a_closed_session_and_a_workflow_change {
    use super::*;

    mod when_its_done_status_is_regrouped_as_in_progress {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, ornotes_core::Error) {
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
        };

        let work = test.write(|tx| {
            workflow::set_status_with(tx, &workspace, &s2, "work", "done", change, options)
        });

        assert!(work.status("done").unwrap().needs_human);
    }

    #[test]
    fn when_its_done_status_is_removed_moving_entries_to_doing_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let error = test.write_err(|tx| {
            workflow::remove_status(tx, &workspace, &s2, "work", "done", Some("doing"))
        });

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_its_done_status_is_merged_into_doing_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let error = test
            .write_err(|tx| workflow::merge_status(tx, &workspace, &s2, "work", "done", "doing"));

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_its_done_entries_move_to_doing_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let error = test.write_err(|tx| {
            workflow::move_entries(tx, &workspace, &s2, ("work", "done"), ("work", "doing"))
        });

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_its_entrys_workflow_is_deleted_moving_entries_to_todo_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let error = test
            .write_err(|tx| workflow::delete(tx, &workspace, &s2, "check", Some(("work", "todo"))));

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_a_refused_move_rolls_back_then_no_entry_gets_a_version() {
        let (mut test, workspace, s2) = setup();
        test.write_err(|tx| {
            workflow::move_entries(tx, &workspace, &s2, ("work", "done"), ("work", "doing"))
        });

        let e1 = test.read(|tx| entry::get(tx, &workspace, "e1"));

        assert_eq!((e1.status.as_str(), e1.version), ("done", 2));
    }
}

mod given_a_deleted_session_holding_a_done_entry {
    use super::*;

    mod when_its_done_status_is_regrouped_as_to_do {
        use super::*;

        fn act() -> ornotes_core::Error {
            let (mut test, workspace, s2) = setup();
            test.write(|tx| ornotes_core::session::delete(tx, &workspace, "s1"));
            let change = StatusChange {
                group: Some(StatusGroup::Todo),
                ..Default::default()
            };
            test.write_err(|tx| workflow::set_status(tx, &workspace, &s2, "work", "done", change))
        }

        #[test]
        fn then_the_details_mark_the_session_as_deleted() {
            assert_eq!(
                act().details.unwrap()["deleted_sessions"],
                serde_json::json!(["s1"])
            );
        }

        #[test]
        fn then_the_message_says_to_restore_the_session_first() {
            assert!(act().message.contains("ornotes session restore s1"));
        }
    }
}
