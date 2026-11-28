//! An entry can't be finished while it holds open fog items: every change
//! that would put such an entry in the done group is refused and rolled back.

mod support;

use ornotes_core::entry;
use ornotes_core::session::Session;
use ornotes_core::types::StatusGroup;
use ornotes_core::workflow::{self, StatusChange};
use ornotes_core::workspace::Workspace;
use ornotes_core::{Error, ErrorCode, fog};
use serde_json::json;
use support::{TestWorkspace, add_entry, start_session};

/// Session s1 holding e1 and e2 in `work`/`doing` with fog items f1 and f2
/// attached, e3 in `check`/`doing` with fog item f3, and e4 in `work`/`done`
/// with no fog.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "first", "work", Some("doing"));
    add_entry(&mut test, &session, "second", "work", Some("doing"));
    add_entry(&mut test, &session, "checked", "check", Some("doing"));
    add_entry(&mut test, &session, "finished", "work", Some("done"));
    for (title, id) in [("who reviews?", "e1"), ("which API?", "e2"), ("how?", "e3")] {
        test.write(|tx| fog::add(tx, &workspace, &session, title, Some(id)));
    }
    (test, workspace, session)
}

/// An entry's status and latest version.
fn state(test: &mut TestWorkspace, workspace: &Workspace, id: &str) -> (String, i64) {
    let found = test.read(|tx| entry::get(tx, workspace, id));
    (found.status, found.version)
}

mod given_an_entry_holding_fog {
    use super::*;

    mod when_it_moves_to_done {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error =
                test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_holding_fog() {
            assert_eq!(act().2.code, ErrorCode::EntryHoldsFog);
        }

        #[test]
        fn then_the_refusal_names_the_fog_item() {
            assert!(act().2.message.contains("f1"));
        }

        #[test]
        fn then_the_details_list_the_fog_item_on_its_entry() {
            let error = act().2;
            assert_eq!(
                error.details.unwrap()["fog"],
                json!([{"id": "f1", "title": "who reviews?", "entry": "e1"}])
            );
        }

        #[test]
        fn then_the_entry_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1"), ("doing".to_owned(), 1));
        }
    }

    #[test]
    fn when_it_moves_to_dropped_then_it_is_refused_as_holding_fog() {
        let (mut test, workspace, session) = setup();

        let error =
            test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e1", "dropped"));

        assert_eq!(error.code, ErrorCode::EntryHoldsFog);
    }

    #[test]
    fn when_it_moves_to_an_unfinished_status_then_it_is_allowed() {
        let (mut test, workspace, session) = setup();

        let moved = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "waiting"));

        assert_eq!(moved.status, "waiting");
    }

    #[test]
    fn when_its_fog_item_is_promoted_and_answered_and_it_moves_to_done_then_it_is_allowed() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| fog::promote(tx, &workspace, &session, "f1", "question", None));
        // The promoted entry e5 is e1's child, which must be finished too.
        test.write(|tx| entry::set_status(tx, &workspace, &session, "e5", "answered"));

        let moved = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));

        assert_eq!(moved.status, "done");
    }

    mod when_it_moves_to_another_workflows_done_status {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                entry::set_workflow(tx, &workspace, &session, "e1", "check", "done")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_holding_fog() {
            assert_eq!(act().2.code, ErrorCode::EntryHoldsFog);
        }

        #[test]
        fn then_the_entry_keeps_its_workflow_and_version() {
            let (mut test, workspace, _) = act();
            let e1 = test.read(|tx| entry::get(tx, &workspace, "e1"));
            assert_eq!((e1.workflow.as_str(), e1.version), ("work", 1));
        }
    }
}

mod given_entries_holding_fog_and_a_workflow_change {
    use super::*;

    mod when_their_status_is_regrouped_as_done {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let change = StatusChange {
                group: Some(StatusGroup::Done),
                ..Default::default()
            };
            let error = test.write_err(|tx| {
                workflow::set_status(tx, &workspace, &session, "work", "doing", change)
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_holding_fog() {
            assert_eq!(act().2.code, ErrorCode::EntryHoldsFog);
        }

        #[test]
        fn then_the_details_list_every_blocked_entry() {
            let error = act().2;
            let entries: Vec<&str> = error.details.as_ref().unwrap()["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| entry["id"].as_str().unwrap())
                .collect();
            assert_eq!(entries, ["e1", "e2"]);
        }

        #[test]
        fn then_the_status_stays_in_progress() {
            let (mut test, workspace, _) = act();
            let work = test.read(|tx| workflow::get(tx, &workspace, "work"));
            assert_eq!(work.status("doing").unwrap().group, StatusGroup::InProgress);
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1").1, 1);
        }
    }

    #[test]
    fn when_their_status_is_marked_as_needing_the_human_then_it_is_allowed() {
        let (mut test, workspace, session) = setup();
        let change = StatusChange {
            needs_human: Some(true),
            ..Default::default()
        };

        let work = test
            .write(|tx| workflow::set_status(tx, &workspace, &session, "work", "doing", change));

        assert!(work.status("doing").unwrap().needs_human);
    }

    mod when_their_status_is_merged_into_done {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                workflow::merge_status(tx, &workspace, &session, "work", "doing", "done")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_holding_fog() {
            assert_eq!(act().2.code, ErrorCode::EntryHoldsFog);
        }

        #[test]
        fn then_the_entry_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1"), ("doing".to_owned(), 1));
        }
    }

    mod when_their_status_is_removed_moving_entries_to_done {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                workflow::remove_status(tx, &workspace, &session, "work", "doing", Some("done"))
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_holding_fog() {
            assert_eq!(act().2.code, ErrorCode::EntryHoldsFog);
        }

        #[test]
        fn then_the_entry_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1"), ("doing".to_owned(), 1));
        }
    }

    mod when_their_entries_move_to_done {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                workflow::move_entries(
                    tx,
                    &workspace,
                    &session,
                    ("work", "doing"),
                    ("work", "done"),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_holding_fog() {
            assert_eq!(act().2.code, ErrorCode::EntryHoldsFog);
        }

        #[test]
        fn then_the_entry_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1"), ("doing".to_owned(), 1));
        }
    }

    mod when_their_workflow_is_deleted_moving_entries_to_done {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                workflow::delete(tx, &workspace, &session, "check", Some(("work", "done")))
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_holding_fog() {
            assert_eq!(act().2.code, ErrorCode::EntryHoldsFog);
        }

        #[test]
        fn then_the_entry_keeps_its_workflow_and_version() {
            let (mut test, workspace, _) = act();
            let e3 = test.read(|tx| entry::get(tx, &workspace, "e3"));
            assert_eq!((e3.workflow.as_str(), e3.version), ("check", 1));
        }
    }
}

mod given_a_finished_entry {
    use super::*;

    mod when_fog_is_added_to_it {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error =
                test.write_err(|tx| fog::add(tx, &workspace, &session, "late?", Some("e4")));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_holding_fog() {
            assert_eq!(act().2.code, ErrorCode::EntryHoldsFog);
        }

        #[test]
        fn then_no_fog_item_is_attached_to_it() {
            let (mut test, workspace, _) = act();
            let held = test.read(|tx| fog::list(tx, &workspace, None, Some("e4")));
            assert!(held.is_empty());
        }
    }

    mod when_a_fog_item_is_moved_onto_it {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, _) = setup();
            let error = test.write_err(|tx| fog::move_to(tx, &workspace, "f1", "s1", Some("e4")));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_holding_fog() {
            assert_eq!(act().2.code, ErrorCode::EntryHoldsFog);
        }

        #[test]
        fn then_the_fog_item_stays_on_its_entry() {
            let (mut test, workspace, _) = act();
            let f1 = test.read(|tx| fog::get(tx, &workspace, "f1"));
            assert_eq!(f1.entry.as_deref(), Some("e1"));
        }
    }

    #[test]
    fn when_fog_is_added_at_the_top_level_then_it_is_allowed() {
        let (mut test, workspace, session) = setup();

        let added = test.write(|tx| fog::add(tx, &workspace, &session, "late?", None));

        assert_eq!(added.entry, None);
    }
}

mod given_a_deleted_finished_entry_still_holding_fog {
    use super::*;

    /// Deleting an entry now moves its fog to the top level, so this state
    /// only exists in data written before that; it is set up directly.
    fn setup_deleted() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| entry::delete(tx, &workspace, &session, "e4"));
        test.write(|tx| {
            tx.execute(
                "UPDATE fog_items SET entry_id = (SELECT id FROM entries WHERE number = 4)
                  WHERE number = 1",
                [],
            )?;
            Ok(())
        });
        (test, workspace, session)
    }

    mod when_it_is_restored {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_deleted();
            let error = test.write_err(|tx| entry::restore(tx, &workspace, &session, "e4"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_holding_fog() {
            assert_eq!(act().2.code, ErrorCode::EntryHoldsFog);
        }

        #[test]
        fn then_it_stays_deleted_without_a_new_version() {
            let (mut test, workspace, _) = act();
            let e4 = test.read(|tx| entry::get(tx, &workspace, "e4"));
            assert_eq!((e4.deleted, e4.version), (true, 2));
        }
    }
}
