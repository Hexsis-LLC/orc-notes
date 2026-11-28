//! An entry can't be finished while a live unfinished entry blocks it or it
//! has a live unfinished child: every change that would put it in a
//! done-group status is refused and rolled back (spec FR-020).

mod support;

use ornotes_core::entry;
use ornotes_core::link::{self, LinkKind};
use ornotes_core::session::Session;
use ornotes_core::workspace::Workspace;
use ornotes_core::{Error, ErrorCode};
use serde_json::json;
use support::{TestWorkspace, add_entry, start_session};

/// Session s1 holding e1 "ship" and e2 "review", both in `work`/`doing`.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "ship", "work", Some("doing"));
    add_entry(&mut test, &session, "review", "work", Some("doing"));
    (test, workspace, session)
}

/// An entry's status and latest version.
fn state(test: &mut TestWorkspace, workspace: &Workspace, id: &str) -> (String, i64) {
    let found = test.read(|tx| entry::get(tx, workspace, id));
    (found.status, found.version)
}

mod given_an_entry_blocked_by_an_unfinished_entry {
    use super::*;

    /// e1 blocked by e2, so e1 is at version 2.
    fn setup_blocked() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| link::link(tx, &workspace, &session, "e1", LinkKind::BlockedBy, "e2"));
        (test, workspace, session)
    }

    mod when_it_moves_to_done {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_blocked();
            let error =
                test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_blocked() {
            assert_eq!(act().2.code, ErrorCode::EntryBlocked);
        }

        #[test]
        fn then_the_refusal_names_the_blocker() {
            assert!(act().2.message.contains("blocked by e2"));
        }

        #[test]
        fn then_the_details_list_the_blocker() {
            assert_eq!(
                act().2.details.unwrap()["blocked_by"],
                json!([{"id": "e2", "title": "review"}])
            );
        }

        #[test]
        fn then_the_entry_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1"), ("doing".to_owned(), 2));
        }
    }

    #[test]
    fn when_it_moves_to_dropped_then_it_is_refused_as_blocked() {
        let (mut test, workspace, session) = setup_blocked();

        let error =
            test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e1", "dropped"));

        assert_eq!(error.code, ErrorCode::EntryBlocked);
    }

    #[test]
    fn when_it_moves_to_an_unfinished_status_then_it_is_allowed() {
        let (mut test, workspace, session) = setup_blocked();

        let moved = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "waiting"));

        assert_eq!(moved.status, "waiting");
    }

    #[test]
    fn when_its_blocker_is_finished_and_it_moves_to_done_then_it_is_allowed() {
        let (mut test, workspace, session) = setup_blocked();
        test.write(|tx| entry::set_status(tx, &workspace, &session, "e2", "done"));

        let moved = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));

        assert_eq!(moved.status, "done");
    }

    #[test]
    fn when_its_blocker_is_deleted_unfinished_and_it_moves_to_done_then_it_is_allowed() {
        let (mut test, workspace, session) = setup_blocked();
        mark_deleted(&mut test, 2);

        let moved = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));

        assert_eq!(moved.status, "done");
    }
}

mod given_an_entry_with_an_unfinished_child {
    use super::*;

    /// e2 part of e1; the link changes only e2, so e1 stays at version 1.
    fn setup_parent() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| link::link(tx, &workspace, &session, "e2", LinkKind::PartOf, "e1"));
        (test, workspace, session)
    }

    mod when_it_moves_to_dropped {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_parent();
            let error =
                test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e1", "dropped"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_having_unfinished_children() {
            assert_eq!(act().2.code, ErrorCode::EntryHasUnfinishedChildren);
        }

        #[test]
        fn then_the_refusal_names_the_child() {
            assert!(act().2.message.contains("unfinished child e2"));
        }

        #[test]
        fn then_the_details_list_the_child() {
            assert_eq!(
                act().2.details.unwrap()["children"],
                json!([{"id": "e2", "title": "review"}])
            );
        }

        #[test]
        fn then_the_entry_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1"), ("doing".to_owned(), 1));
        }
    }

    #[test]
    fn when_it_moves_to_done_then_it_is_refused_as_having_unfinished_children() {
        let (mut test, workspace, session) = setup_parent();

        let error = test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));

        assert_eq!(error.code, ErrorCode::EntryHasUnfinishedChildren);
    }

    #[test]
    fn when_its_child_is_finished_and_it_moves_to_done_then_it_is_allowed() {
        let (mut test, workspace, session) = setup_parent();
        test.write(|tx| entry::set_status(tx, &workspace, &session, "e2", "done"));

        let moved = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));

        assert_eq!(moved.status, "done");
    }

    #[test]
    fn when_its_child_is_deleted_unfinished_and_it_moves_to_done_then_it_is_allowed() {
        let (mut test, workspace, session) = setup_parent();
        mark_deleted(&mut test, 2);

        let moved = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));

        assert_eq!(moved.status, "done");
    }
}

mod given_a_deleted_finished_entry_blocked_by_an_unfinished_entry {
    use super::*;

    /// e1 finished (v2), then linked as blocked by e2 (v3), then deleted (v4).
    fn setup_deleted() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));
        test.write(|tx| link::link(tx, &workspace, &session, "e1", LinkKind::BlockedBy, "e2"));
        test.write(|tx| entry::delete(tx, &workspace, &session, "e1"));
        (test, workspace, session)
    }

    mod when_it_is_restored {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_deleted();
            let error = test.write_err(|tx| entry::restore(tx, &workspace, &session, "e1"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_blocked() {
            assert_eq!(act().2.code, ErrorCode::EntryBlocked);
        }

        #[test]
        fn then_it_stays_deleted_without_a_new_version() {
            let (mut test, workspace, _) = act();
            let e1 = test.read(|tx| entry::get(tx, &workspace, "e1"));
            assert_eq!((e1.deleted, e1.version), (true, 4));
        }
    }
}

mod given_a_deleted_finished_entry_with_an_unfinished_child {
    use super::*;

    /// e2 part of e1; both finished and deleted (e1 at v3), then e2 restored
    /// and moved back to `doing`, so e1's only child is live and unfinished.
    fn setup_deleted() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| link::link(tx, &workspace, &session, "e2", LinkKind::PartOf, "e1"));
        test.write(|tx| entry::set_status(tx, &workspace, &session, "e2", "done"));
        test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));
        test.write(|tx| entry::delete(tx, &workspace, &session, "e2"));
        test.write(|tx| entry::delete(tx, &workspace, &session, "e1"));
        test.write(|tx| entry::restore(tx, &workspace, &session, "e2"));
        test.write(|tx| entry::set_status(tx, &workspace, &session, "e2", "doing"));
        (test, workspace, session)
    }

    mod when_it_is_restored {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_deleted();
            let error = test.write_err(|tx| entry::restore(tx, &workspace, &session, "e1"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_having_unfinished_children() {
            assert_eq!(act().2.code, ErrorCode::EntryHasUnfinishedChildren);
        }

        #[test]
        fn then_it_stays_deleted_without_a_new_version() {
            let (mut test, workspace, _) = act();
            let e1 = test.read(|tx| entry::get(tx, &workspace, "e1"));
            assert_eq!((e1.deleted, e1.version), (true, 3));
        }
    }
}

/// Marks entry number `number` deleted directly in the tables, without a
/// version, so a test doesn't depend on how deletion itself is guarded.
fn mark_deleted(test: &mut TestWorkspace, number: i64) {
    test.write(|tx| {
        tx.execute(
            "UPDATE entries SET deleted_at = 'now' WHERE number = ?1",
            [number],
        )?;
        Ok(())
    });
}
