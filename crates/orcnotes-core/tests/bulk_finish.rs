//! Workflow-level changes that move or regroup entries run every finish
//! check on each entry they finish, refuse a regroup that would change
//! whether an entry is finished, and list each live entry they affect
//! (spec FR-035).

mod support;

use orcnotes_core::entry::{self, NewEntry};
use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::session::Session;
use orcnotes_core::types::{Reason, StatusGroup};
use orcnotes_core::workflow::{self, AffectedEntry, ChangeOptions, StatusChange};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode};
use std::sync::LazyLock;
use support::{
    MOVE_REASON, TestWorkspace, add_done_entry, add_entry, mark_deleted, reason, start_session,
};

/// Session s1 in a fresh workspace.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    (test, workspace, session)
}

/// An entry's status and latest version.
fn state(test: &mut TestWorkspace, workspace: &Workspace, id: &str) -> (String, i64) {
    let found = test.read(|tx| entry::get(tx, workspace, id));
    (found.status, found.version)
}

/// The IDs of the entries a refusal lists in `details.entries`.
fn listed(error: &Error) -> Vec<String> {
    error.details.as_ref().unwrap()["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_str().unwrap().to_owned())
        .collect()
}

/// The IDs of affected entries.
fn ids(affected: &[AffectedEntry]) -> Vec<&str> {
    affected.iter().map(|entry| entry.id.as_str()).collect()
}

/// The group of a status of `work`.
fn group_of(test: &mut TestWorkspace, workspace: &Workspace, status: &str) -> StatusGroup {
    let work = test.read(|tx| workflow::get(tx, workspace, "work"));
    work.status(status).unwrap().group
}

fn regroup(group: StatusGroup) -> StatusChange {
    StatusChange {
        group: Some(group),
        ..Default::default()
    }
}

mod given_entries_in_doing_blocked_by_unfinished_entries {
    use super::*;

    /// e1 "ship" and e2 "review" in `work`/`doing`, blocked by e3 and e4 in
    /// `work`/`todo`, so e1 and e2 are at version 2.
    fn setup_blocked() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        add_entry(&mut test, &session, "ship", "work", "doing");
        add_entry(&mut test, &session, "review", "work", "doing");
        add_entry(&mut test, &session, "blocker", "work", "todo");
        add_entry(&mut test, &session, "other blocker", "work", "todo");
        for (id, blocker) in [("e1", "e3"), ("e2", "e4")] {
            test.write(|tx| link::link(tx, &workspace, &session, id, LinkKind::BlockedBy, blocker));
        }
        (test, workspace, session)
    }

    mod when_doing_is_merged_into_done {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_blocked();
            let error = test.write_err(|tx| {
                workflow::merge_status_with(
                    tx,
                    &workspace,
                    &session,
                    "work",
                    "doing",
                    "done",
                    moving(),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_blocked() {
            assert_eq!(act().2.code, ErrorCode::EntryBlocked);
        }

        #[test]
        fn then_the_details_list_each_blocked_entry() {
            assert_eq!(listed(&act().2), ["e1", "e2"]);
        }

        #[test]
        fn then_the_refusal_names_each_blocker() {
            let message = act().2.message;
            assert!(message.contains("e1: e3") && message.contains("e2: e4"));
        }

        #[test]
        fn then_the_entry_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1"), ("doing".to_owned(), 2));
        }
    }

    mod when_doing_is_removed_moving_entries_to_done {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_blocked();
            let error = test.write_err(|tx| {
                workflow::remove_status_with(
                    tx,
                    &workspace,
                    &session,
                    "work",
                    "doing",
                    Some("done"),
                    moving(),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_blocked() {
            assert_eq!(act().2.code, ErrorCode::EntryBlocked);
        }

        #[test]
        fn then_the_entry_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e2"), ("doing".to_owned(), 2));
        }
    }

    mod when_their_entries_move_to_done {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_blocked();
            let error = test.write_err(|tx| {
                workflow::move_entries_with(
                    tx,
                    &workspace,
                    &session,
                    ("work", "doing"),
                    ("work", "done"),
                    moving(),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_blocked() {
            assert_eq!(act().2.code, ErrorCode::EntryBlocked);
        }

        #[test]
        fn then_the_entry_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1"), ("doing".to_owned(), 2));
        }
    }
}

mod given_an_entry_in_check_blocked_by_an_unfinished_entry {
    use super::*;

    /// e1 in `check`/`doing`, blocked by e2 in `work`/`todo`, so e1 is at
    /// version 2.
    fn setup_check() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        add_entry(&mut test, &session, "checked", "check", "doing");
        add_entry(&mut test, &session, "blocker", "work", "todo");
        test.write(|tx| link::link(tx, &workspace, &session, "e1", LinkKind::BlockedBy, "e2"));
        (test, workspace, session)
    }

    mod when_check_is_deleted_moving_entries_to_done {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_check();
            let error = test.write_err(|tx| {
                workflow::delete_with(
                    tx,
                    &workspace,
                    &session,
                    "check",
                    Some(("work", "done")),
                    moving(),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_blocked() {
            assert_eq!(act().2.code, ErrorCode::EntryBlocked);
        }

        #[test]
        fn then_the_entry_keeps_its_workflow_and_version() {
            let (mut test, workspace, _) = act();
            let e1 = test.read(|tx| entry::get(tx, &workspace, "e1"));
            assert_eq!((e1.workflow.as_str(), e1.version), ("check", 2));
        }
    }
}

mod given_a_parent_in_doing_with_an_unfinished_child {
    use super::*;

    /// e1 "parent" in `work`/`doing` with e2 "child" in `work`/`todo`.
    fn setup_parent(child_status: &str) -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        add_entry(&mut test, &session, "parent", "work", "doing");
        let child = NewEntry {
            title: "child".into(),
            workflow: "work".into(),
            status: child_status.into(),
            parent: Some("e1".into()),
            next_step: Some(crate::support::next_step()),
            ..Default::default()
        };
        test.write(|tx| entry::add(tx, &workspace, &session, &child));
        (test, workspace, session)
    }

    fn move_doing_to_done(
        test: &mut TestWorkspace,
        workspace: &Workspace,
        session: &Session,
    ) -> orcnotes_core::Result<Vec<AffectedEntry>> {
        test.test.store.write(|tx| {
            workflow::move_entries_with(
                tx,
                workspace,
                session,
                ("work", "doing"),
                ("work", "done"),
                moving(),
            )
        })
    }

    mod when_doing_moves_to_done {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_parent("todo");
            let error = move_doing_to_done(&mut test, &workspace, &session).unwrap_err();
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_having_unfinished_children() {
            assert_eq!(act().2.code, ErrorCode::EntryHasUnfinishedChildren);
        }

        #[test]
        fn then_the_parent_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1"), ("doing".to_owned(), 1));
        }
    }

    #[test]
    fn when_the_parent_and_its_child_move_to_done_together_then_both_are_finished() {
        let (mut test, workspace, session) = setup_parent("doing");

        let moved = move_doing_to_done(&mut test, &workspace, &session).unwrap();

        assert_eq!(ids(&moved), ["e1", "e2"]);
    }
}

mod given_waiting_holding_entries {
    use super::*;

    /// e1 "one" and e2 "two" in `work`/`waiting`, and e3, deleted, in it too.
    fn setup_waiting() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        add_entry(&mut test, &session, "one", "work", "waiting");
        add_entry(&mut test, &session, "two", "work", "waiting");
        add_entry(&mut test, &session, "gone", "work", "waiting");
        mark_deleted(&mut test, 3);
        (test, workspace, session)
    }

    mod when_waiting_is_regrouped_as_done {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_waiting();
            let error = test.write_err(|tx| {
                workflow::set_status(
                    tx,
                    &workspace,
                    &session,
                    "work",
                    "waiting",
                    regroup(StatusGroup::Done),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_changing_done() {
            assert_eq!(act().2.code, ErrorCode::RegroupChangesDone);
        }

        #[test]
        fn then_the_details_list_each_live_entry_in_it() {
            assert_eq!(listed(&act().2), ["e1", "e2"]);
        }

        #[test]
        fn then_the_status_stays_waiting() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                group_of(&mut test, &workspace, "waiting"),
                StatusGroup::Waiting
            );
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1").1, 1);
        }
    }

    #[test]
    fn when_waiting_is_regrouped_as_in_progress_then_its_live_entries_are_affected() {
        let (mut test, workspace, session) = setup_waiting();

        let changed = test.write(|tx| {
            workflow::set_status_with(
                tx,
                &workspace,
                &session,
                "work",
                "waiting",
                regroup(StatusGroup::InProgress),
                ChangeOptions::default(),
            )
        });

        assert_eq!(ids(&changed.affected), ["e1", "e2"]);
    }

    #[test]
    fn when_waiting_is_moved_to_another_position_then_no_entry_is_affected() {
        let (mut test, workspace, session) = setup_waiting();
        let change = StatusChange {
            position: Some(1),
            ..Default::default()
        };

        let changed = test.write(|tx| {
            workflow::set_status_with(
                tx,
                &workspace,
                &session,
                "work",
                "waiting",
                change,
                ChangeOptions::default(),
            )
        });

        assert!(changed.affected.is_empty());
    }

    #[test]
    fn when_waiting_is_merged_into_doing_then_its_live_entries_are_affected() {
        let (mut test, workspace, session) = setup_waiting();

        let changed = test.write(|tx| {
            workflow::merge_status_with(
                tx,
                &workspace,
                &session,
                "work",
                "waiting",
                "doing",
                moving(),
            )
        });

        assert_eq!(ids(&changed.affected), ["e1", "e2"]);
    }

    #[test]
    fn when_waiting_is_removed_moving_entries_to_doing_then_its_live_entries_are_affected() {
        let (mut test, workspace, session) = setup_waiting();

        let changed = test.write(|tx| {
            workflow::remove_status_with(
                tx,
                &workspace,
                &session,
                "work",
                "waiting",
                Some("doing"),
                moving(),
            )
        });

        assert_eq!(ids(&changed.affected), ["e1", "e2"]);
    }

    #[test]
    fn when_its_entries_move_to_check_then_each_live_entry_is_listed_with_its_title() {
        let (mut test, workspace, session) = setup_waiting();

        let moved = test.write(|tx| {
            workflow::move_entries_with(
                tx,
                &workspace,
                &session,
                ("work", "waiting"),
                ("check", "doing"),
                moving(),
            )
        });

        assert_eq!(
            moved,
            [
                AffectedEntry {
                    id: "e1".into(),
                    title: "one".into()
                },
                AffectedEntry {
                    id: "e2".into(),
                    title: "two".into()
                },
            ]
        );
    }

    #[test]
    fn when_work_is_deleted_moving_entries_to_check_then_its_live_entries_are_affected() {
        let (mut test, workspace, session) = setup_waiting();

        let changed = test.write(|tx| {
            workflow::delete_with(
                tx,
                &workspace,
                &session,
                "work",
                Some(("check", "todo")),
                moving(),
            )
        });

        assert_eq!(ids(&changed.affected), ["e1", "e2"]);
    }
}

mod given_done_holding_a_finished_entry {
    use super::*;

    fn setup_done() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        add_done_entry(&mut test, &session, "shipped", "work");
        (test, workspace, session)
    }

    mod when_done_is_regrouped_as_in_progress {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_done();
            let error = test.write_err(|tx| {
                workflow::set_status(
                    tx,
                    &workspace,
                    &session,
                    "work",
                    "done",
                    regroup(StatusGroup::InProgress),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_changing_done() {
            assert_eq!(act().2.code, ErrorCode::RegroupChangesDone);
        }

        #[test]
        fn then_the_entry_keeps_its_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1").1, 2);
        }
    }
}

mod given_an_empty_waiting_status {
    use super::*;

    #[test]
    fn when_it_is_regrouped_as_done_then_it_is_in_the_done_group() {
        let (mut test, workspace, session) = setup();

        test.write(|tx| {
            workflow::set_status(
                tx,
                &workspace,
                &session,
                "work",
                "waiting",
                regroup(StatusGroup::Done),
            )
        });

        assert_eq!(
            group_of(&mut test, &workspace, "waiting"),
            StatusGroup::Done
        );
    }
}

/// The reason the workflow changes here give, for those that move entries.
static WHY: LazyLock<Reason> = LazyLock::new(|| reason(MOVE_REASON));

/// Options carrying a reason, for a change that moves entries.
fn moving() -> ChangeOptions<'static> {
    ChangeOptions::reason(&WHY)
}
