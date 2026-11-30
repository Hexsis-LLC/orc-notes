//! A finished entry never sits under unfinished work: it has no live
//! unfinished blocker and no live unfinished child, on every path, not only
//! when it finishes. Linking, adding, promoting, reopening, restoring, and
//! moving to another workflow are refused when they would break that, and
//! change nothing (review finding `finished-entry-under-unfinished-work`).

mod support;

use orcnotes_core::entry::{self, ChangeNotes, NewEntry};
use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::session::Session;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode, fog, workflow};
use support::{
    TestWorkspace, add_done_entry, add_entry, mark_deleted, reason, set_status_because,
    start_session,
};

/// An entry's status, parent, and latest version.
fn state(
    test: &mut TestWorkspace,
    workspace: &Workspace,
    id: &str,
) -> (String, Option<String>, i64) {
    let found = test.read(|tx| entry::get(tx, workspace, id));
    (found.status, found.parent, found.version)
}

/// How many entries the workspace has, deleted ones included.
fn entry_count(test: &mut TestWorkspace) -> i64 {
    test.read(|tx| Ok(tx.query_row("SELECT COUNT(*) FROM entries", [], |r| r.get(0))?))
}

mod given_a_finished_entry_and_an_unfinished_one {
    use super::*;

    /// Session s1 holding e1 "ship" finished in `done` (v2) and e2 "review"
    /// in `doing` (v1).
    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_done_entry(&mut test, &session, "ship", "work");
        add_entry(&mut test, &session, "review", "work", "doing");
        (test, workspace, session)
    }

    mod when_the_finished_entry_is_linked_as_blocked_by_the_unfinished_one {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                link::link(tx, &workspace, &session, "e1", LinkKind::BlockedBy, "e2")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_blocked() {
            assert_eq!(act().2.code, ErrorCode::EntryBlocked);
        }

        #[test]
        fn then_the_refusal_names_the_finished_entry() {
            assert!(act().2.message.contains("e1 is finished"));
        }

        #[test]
        fn then_the_finished_entry_has_no_blocker_and_no_new_version() {
            let (mut test, workspace, _) = act();
            let e1 = test.read(|tx| entry::get(tx, &workspace, "e1"));
            assert_eq!((e1.blocked_by.len(), e1.version), (0, 2));
        }
    }

    mod when_the_unfinished_one_is_linked_as_part_of_the_finished_entry {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test
                .write_err(|tx| link::link(tx, &workspace, &session, "e2", LinkKind::PartOf, "e1"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_having_unfinished_children() {
            assert_eq!(act().2.code, ErrorCode::EntryHasUnfinishedChildren);
        }

        #[test]
        fn then_the_refusal_names_the_finished_entry() {
            assert!(act().2.message.contains("e1 is finished"));
        }

        #[test]
        fn then_the_unfinished_one_keeps_no_parent_and_its_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                state(&mut test, &workspace, "e2"),
                ("doing".to_owned(), None, 1)
            );
        }
    }

    mod when_an_unfinished_entry_is_added_as_part_of_the_finished_entry {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let new = NewEntry {
                title: "child".into(),
                workflow: "work".into(),
                status: "todo".into(),
                parent: Some("e1".into()),
                next_step: Some(crate::support::next_step()),
                ..Default::default()
            };
            let error = test.write_err(|tx| entry::add(tx, &workspace, &session, &new));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_having_unfinished_children() {
            assert_eq!(act().2.code, ErrorCode::EntryHasUnfinishedChildren);
        }

        #[test]
        fn then_no_entry_is_added() {
            let (mut test, _, _) = act();
            assert_eq!(entry_count(&mut test), 2);
        }

        #[test]
        fn then_the_finished_entry_has_no_new_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1").2, 2);
        }
    }

    mod when_the_unfinished_one_replaces_its_parent_with_the_finished_entry {
        use super::*;

        /// e3 "epic" in `doing` holds e2 (v2) as its child.
        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            add_entry(&mut test, &session, "epic", "work", "doing");
            test.write(|tx| link::link(tx, &workspace, &session, "e2", LinkKind::PartOf, "e3"));
            let error = test.write_err(|tx| {
                link::replace_parent(tx, &workspace, &session, "e2", "e1", &reason("moved"))
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_having_unfinished_children() {
            assert_eq!(act().2.code, ErrorCode::EntryHasUnfinishedChildren);
        }

        #[test]
        fn then_the_unfinished_one_keeps_its_parent_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                state(&mut test, &workspace, "e2"),
                ("doing".to_owned(), Some("e3".to_owned()), 2)
            );
        }
    }
}

mod given_a_fog_item_on_an_entry_finished_before_the_guard {
    use super::*;

    /// e1 in `doing` holds the fog item f1; e1 is then put in `done` directly
    /// in the tables, as data written before fog blocked finishing may hold.
    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "ship", "work", "doing");
        test.write(|tx| fog::add(tx, &workspace, &session, "unknowns", Some("e1")));
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET status_id =
                    (SELECT id FROM statuses WHERE name = 'done' AND workflow_id = entries.workflow_id)
                  WHERE number = 1",
                [],
            )?;
            Ok(())
        });
        (test, workspace, session)
    }

    mod when_the_fog_item_is_promoted_into_an_unfinished_status {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                fog::promote(
                    tx,
                    &workspace,
                    &session,
                    "f1",
                    "work",
                    "todo",
                    &crate::support::next_step(),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_having_unfinished_children() {
            assert_eq!(act().2.code, ErrorCode::EntryHasUnfinishedChildren);
        }

        #[test]
        fn then_the_fog_item_stays_open_and_no_entry_is_added() {
            let (mut test, workspace, _) = act();
            let open = test.read(|tx| fog::get_open(tx, &workspace, "f1")).id;
            assert_eq!((open, entry_count(&mut test)), ("f1".to_owned(), 1));
        }
    }
}

mod given_a_finished_entry_with_a_finished_child {
    use super::*;

    /// e2 part of e1; e2 finished (v3), then e1 finished (v2); `other` has
    /// the status `open`.
    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "ship", "work", "doing");
        add_entry(&mut test, &session, "part", "work", "doing");
        test.write(|tx| {
            link::link(tx, &workspace, &session, "e2", LinkKind::PartOf, "e1")?;
            crate::support::set_status(tx, &workspace, &session, "e2", "done")?;
            crate::support::set_status(tx, &workspace, &session, "e1", "done")
        });
        (test, workspace, session)
    }

    mod when_the_child_is_reopened {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                set_status_because(tx, &workspace, &session, "e2", "doing", "more to do")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_having_unfinished_children() {
            assert_eq!(act().2.code, ErrorCode::EntryHasUnfinishedChildren);
        }

        #[test]
        fn then_the_refusal_says_to_reopen_the_finished_parent_first() {
            assert!(act().2.message.contains("reopen e1 first"));
        }

        #[test]
        fn then_the_child_stays_done_without_a_new_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                state(&mut test, &workspace, "e2"),
                ("done".to_owned(), Some("e1".to_owned()), 3)
            );
        }
    }

    mod when_the_child_moves_to_another_workflow {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let why = reason("more to check");
            let error = test.write_err(|tx| {
                crate::support::set_workflow_with(
                    tx,
                    &workspace,
                    &session,
                    "e2",
                    "check",
                    "todo",
                    ChangeNotes::reason(&why),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_having_unfinished_children() {
            assert_eq!(act().2.code, ErrorCode::EntryHasUnfinishedChildren);
        }

        #[test]
        fn then_the_child_stays_done_without_a_new_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                state(&mut test, &workspace, "e2"),
                ("done".to_owned(), Some("e1".to_owned()), 3)
            );
        }
    }

    mod when_its_child_is_moved_out_of_done_with_move_entries {
        use super::*;

        /// e1 is first dropped instead of done, so only e2 is in `done`.
        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            test.write(|tx| {
                set_status_because(tx, &workspace, &session, "e1", "doing", "one more")?;
                set_status_because(tx, &workspace, &session, "e1", "dropped", "not needed")
            });
            let error = test.write_err(|tx| {
                workflow::move_entries(
                    tx,
                    &workspace,
                    &session,
                    ("work", "done"),
                    ("work", "todo"),
                    &reason("restart"),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_having_unfinished_children() {
            assert_eq!(act().2.code, ErrorCode::EntryHasUnfinishedChildren);
        }

        #[test]
        fn then_the_child_stays_done_without_a_new_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                state(&mut test, &workspace, "e2"),
                ("done".to_owned(), Some("e1".to_owned()), 3)
            );
        }
    }

    #[test]
    fn when_the_parent_is_reopened_first_then_the_child_can_be_reopened() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| set_status_because(tx, &workspace, &session, "e1", "doing", "more"));

        let reopened = test
            .write(|tx| set_status_because(tx, &workspace, &session, "e2", "doing", "more to do"));

        assert_eq!(reopened.status, "doing");
    }
}

mod given_a_finished_entry_with_a_deleted_unfinished_child {
    use super::*;

    /// e2 part of e1, both in `doing`; e2 marked deleted directly in the
    /// tables (as data from before deletion was guarded may hold), then e1
    /// finished (v3).
    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "ship", "work", "doing");
        add_entry(&mut test, &session, "part", "work", "doing");
        test.write(|tx| link::link(tx, &workspace, &session, "e2", LinkKind::PartOf, "e1"));
        mark_deleted(&mut test, 2);
        test.write(|tx| crate::support::set_status(tx, &workspace, &session, "e1", "done"));
        (test, workspace, session)
    }

    mod when_the_child_is_restored {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                crate::support::restore(tx, &workspace, &session, "e2", &reason("still needed"))
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_having_unfinished_children() {
            assert_eq!(act().2.code, ErrorCode::EntryHasUnfinishedChildren);
        }

        #[test]
        fn then_the_child_stays_deleted_without_a_new_version() {
            let (mut test, workspace, _) = act();
            let e2 = test.read(|tx| entry::get(tx, &workspace, "e2"));
            assert_eq!((e2.deleted, e2.version), (true, 2));
        }
    }
}

mod given_a_finished_entry_blocked_by_a_finished_one {
    use super::*;

    /// e1 blocked by e2 (v2); e2 finished (v2), then e1 finished (v3).
    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "ship", "work", "doing");
        add_entry(&mut test, &session, "review", "work", "doing");
        test.write(|tx| {
            link::link(tx, &workspace, &session, "e1", LinkKind::BlockedBy, "e2")?;
            crate::support::set_status(tx, &workspace, &session, "e2", "done")?;
            crate::support::set_status(tx, &workspace, &session, "e1", "done")
        });
        (test, workspace, session)
    }

    mod when_the_blocker_is_reopened {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                set_status_because(tx, &workspace, &session, "e2", "doing", "regressed")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_blocked() {
            assert_eq!(act().2.code, ErrorCode::EntryBlocked);
        }

        #[test]
        fn then_the_refusal_says_to_reopen_the_finished_entry_first() {
            assert!(act().2.message.contains("reopen e1 first"));
        }

        #[test]
        fn then_the_blocker_stays_done_without_a_new_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                state(&mut test, &workspace, "e2"),
                ("done".to_owned(), None, 2)
            );
        }
    }

    mod when_the_blocker_moves_to_another_workflow {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let why = reason("needs checking");
            let error = test.write_err(|tx| {
                crate::support::set_workflow_with(
                    tx,
                    &workspace,
                    &session,
                    "e2",
                    "check",
                    "todo",
                    ChangeNotes::reason(&why),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_blocked() {
            assert_eq!(act().2.code, ErrorCode::EntryBlocked);
        }

        #[test]
        fn then_the_blocker_stays_done_without_a_new_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                state(&mut test, &workspace, "e2"),
                ("done".to_owned(), None, 2)
            );
        }
    }
}
