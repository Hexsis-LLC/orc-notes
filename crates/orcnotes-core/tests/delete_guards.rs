//! Only a finished entry with no live child, no unfinished entry blocked by
//! it, and no open fog can be deleted, so deleting can't get around the
//! rule that a session closes only when its work is finished; the reason is
//! kept on the version the deletion writes (spec FR-023).

mod support;

use orcnotes_core::entry;
use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::session::Session;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode, fog};
use serde_json::json;
use support::{TestWorkspace, add_entry, reason, set_status_because, start_session};

/// Session s1 holding e1 "ship" and e2 "review", both in `work`/`doing`.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "ship", "work", "doing");
    add_entry(&mut test, &session, "review", "work", "doing");
    (test, workspace, session)
}

/// Moves `id` to `status` along a transition.
fn move_to(
    test: &mut TestWorkspace,
    workspace: &Workspace,
    session: &Session,
    id: &str,
    status: &str,
) {
    test.write(|tx| set_status_because(tx, workspace, session, id, status, "for the test"));
}

/// Deletes e1, which must be refused.
fn delete_e1(
    mut test: TestWorkspace,
    workspace: Workspace,
    session: Session,
) -> (TestWorkspace, Workspace, Error) {
    let error =
        test.write_err(|tx| entry::delete(tx, &workspace, &session, "e1", &reason("tidy up")));
    (test, workspace, error)
}

/// Whether e1 is deleted, and its latest version.
fn e1_state(test: &mut TestWorkspace, workspace: &Workspace) -> (bool, i64) {
    let e1 = test.read(|tx| entry::get(tx, workspace, "e1"));
    (e1.deleted, e1.version)
}

mod given_an_unfinished_entry {
    use super::*;

    mod when_it_is_deleted {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (test, workspace, session) = setup();
            delete_e1(test, workspace, session)
        }

        #[test]
        fn then_it_is_refused_as_unfinished() {
            assert_eq!(act().2.code, ErrorCode::EntryUnfinished);
        }

        #[test]
        fn then_the_refusal_names_the_done_group_statuses_to_drop_it_to() {
            assert!(act().2.message.contains("(done, dropped)"));
        }

        #[test]
        fn then_it_stays_live_without_a_new_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(e1_state(&mut test, &workspace), (false, 1));
        }
    }
}

mod given_a_finished_entry_with_a_live_child {
    use super::*;

    /// e2 part of e1, both finished; e1 is at version 2.
    fn setup_parent() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| link::link(tx, &workspace, &session, "e2", LinkKind::PartOf, "e1"));
        move_to(&mut test, &workspace, &session, "e2", "done");
        move_to(&mut test, &workspace, &session, "e1", "done");
        (test, workspace, session)
    }

    mod when_it_is_deleted {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (test, workspace, session) = setup_parent();
            delete_e1(test, workspace, session)
        }

        #[test]
        fn then_it_is_refused_as_having_children() {
            assert_eq!(act().2.code, ErrorCode::EntryHasChildren);
        }

        #[test]
        fn then_the_details_list_the_child() {
            assert_eq!(
                act().2.details.unwrap()["children"],
                json!([{"id": "e2", "title": "review"}])
            );
        }

        #[test]
        fn then_it_stays_live_without_a_new_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(e1_state(&mut test, &workspace), (false, 2));
        }
    }

    #[test]
    fn when_its_child_is_deleted_first_then_it_can_be_deleted() {
        let (mut test, workspace, session) = setup_parent();
        test.write(|tx| entry::delete(tx, &workspace, &session, "e2", &reason("done")));

        let deleted =
            test.write(|tx| entry::delete(tx, &workspace, &session, "e1", &reason("done")));

        assert!(deleted.deleted);
    }
}

mod given_a_finished_entry_that_an_unfinished_entry_is_blocked_by {
    use super::*;

    /// e2 blocked by e1, and e1 finished at version 2.
    fn setup_blocking() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| link::link(tx, &workspace, &session, "e2", LinkKind::BlockedBy, "e1"));
        move_to(&mut test, &workspace, &session, "e1", "done");
        (test, workspace, session)
    }

    mod when_it_is_deleted {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (test, workspace, session) = setup_blocking();
            delete_e1(test, workspace, session)
        }

        #[test]
        fn then_it_is_refused_as_having_dependents() {
            assert_eq!(act().2.code, ErrorCode::EntryHasDependents);
        }

        #[test]
        fn then_the_details_list_the_dependent() {
            assert_eq!(
                act().2.details.unwrap()["dependents"],
                json!([{"id": "e2", "title": "review"}])
            );
        }

        #[test]
        fn then_it_stays_live_without_a_new_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(e1_state(&mut test, &workspace), (false, 2));
        }
    }

    #[test]
    fn when_its_dependent_is_finished_then_it_can_be_deleted() {
        let (mut test, workspace, session) = setup_blocking();
        move_to(&mut test, &workspace, &session, "e2", "done");

        let deleted =
            test.write(|tx| entry::delete(tx, &workspace, &session, "e1", &reason("done")));

        assert!(deleted.deleted);
    }
}

mod given_a_finished_entry_holding_open_fog {
    use super::*;

    /// e1 finished at version 2, holding f1. Fog can't be added to a
    /// finished entry or let one finish, so f1 is attached directly, as data
    /// written before those guards may hold it.
    fn setup_fog() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        move_to(&mut test, &workspace, &session, "e1", "done");
        test.write(|tx| fog::add(tx, &workspace, &session, "who reviews?", None));
        test.write(|tx| {
            tx.execute(
                "UPDATE fog_items SET entry_id = (SELECT id FROM entries WHERE number = 1)",
                [],
            )?;
            Ok(())
        });
        (test, workspace, session)
    }

    mod when_it_is_deleted {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (test, workspace, session) = setup_fog();
            delete_e1(test, workspace, session)
        }

        #[test]
        fn then_it_is_refused_as_holding_fog() {
            assert_eq!(act().2.code, ErrorCode::EntryHoldsFog);
        }

        #[test]
        fn then_the_details_list_the_fog_item() {
            assert_eq!(
                act().2.details.unwrap()["fog"],
                json!([{"id": "f1", "title": "who reviews?"}])
            );
        }

        #[test]
        fn then_it_stays_live_without_a_new_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(e1_state(&mut test, &workspace), (false, 2));
        }

        #[test]
        fn then_the_fog_item_stays_on_it() {
            let (mut test, workspace, _) = act();
            let f1 = test.read(|tx| fog::get(tx, &workspace, "f1"));
            assert_eq!(f1.entry.as_deref(), Some("e1"));
        }
    }

    #[test]
    fn when_its_fog_item_is_resolved_then_it_can_be_deleted() {
        let (mut test, workspace, session) = setup_fog();
        test.write(|tx| {
            tx.execute("UPDATE fog_items SET resolution = 'dismissed'", [])?;
            Ok(())
        });

        let deleted =
            test.write(|tx| entry::delete(tx, &workspace, &session, "e1", &reason("done")));

        assert!(deleted.deleted);
    }
}

mod given_a_finished_entry_with_nothing_holding_it {
    use super::*;

    mod when_it_is_deleted_with_a_reason {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, entry::Entry) {
            let (mut test, workspace, session) = setup();
            move_to(&mut test, &workspace, &session, "e1", "dropped");
            let deleted = test.write(|tx| {
                entry::delete(tx, &workspace, &session, "e1", &reason("duplicate of e2"))
            });
            (test, workspace, deleted)
        }

        #[test]
        fn then_it_is_deleted() {
            assert!(act().2.deleted);
        }

        #[test]
        fn then_its_new_version_keeps_the_reason() {
            let (mut test, _, deleted) = act();
            let kept: Option<String> = test.read(|tx| {
                Ok(tx.query_row(
                    "SELECT v.reason FROM entry_versions v
                       JOIN entries e ON e.id = v.entry_id
                      WHERE e.number = 1 AND v.version = ?1",
                    [deleted.version],
                    |r| r.get(0),
                )?)
            });
            assert_eq!(kept.as_deref(), Some("duplicate of e2"));
        }
    }
}
