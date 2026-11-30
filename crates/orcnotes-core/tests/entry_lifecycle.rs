mod support;

use orcnotes_core::entry::{self, ChangeNotes, ListFilter, NewEntry};
use orcnotes_core::session::{self, Session};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{ErrorCode, fog};
use support::{TestWorkspace, add_entry, mark_deleted, reason, set_status_because, start_session};

fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "keep", "work", "todo");
    add_entry(&mut test, &session, "remove", "work", "todo");
    (test, workspace, session)
}

/// Every entry in the workspace that isn't deleted, finished or not.
fn live_ids(test: &mut TestWorkspace, workspace: &Workspace) -> Vec<String> {
    let all = ListFilter {
        all: true,
        ..Default::default()
    };
    test.read(|tx| entry::list(tx, workspace, &all))
        .into_iter()
        .map(|e| e.id)
        .collect()
}

mod given_a_dropped_entry {
    use super::*;

    /// e2 dropped, at version 2.
    fn setup_dropped() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            set_status_because(tx, &workspace, &session, "e2", "dropped", "not needed")
        });
        (test, workspace, session)
    }

    mod when_it_is_deleted {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Session) {
            let (mut test, workspace, session) = setup_dropped();
            test.write(|tx| entry::delete(tx, &workspace, &session, "e2", &reason("not needed")));
            (test, workspace, session)
        }

        #[test]
        fn then_it_is_left_out_of_the_entry_list() {
            let (mut test, workspace, _) = act();
            assert!(!live_ids(&mut test, &workspace).contains(&"e2".to_owned()));
        }

        #[test]
        fn then_its_history_still_lists_its_versions() {
            let (mut test, workspace, _) = act();
            let history = test.read(|tx| entry::history(tx, &workspace, "e2"));
            assert_eq!(history.len(), 3);
        }

        #[test]
        fn then_it_is_listed_among_deleted_entries() {
            let (mut test, workspace, _) = act();
            let filter = ListFilter {
                deleted: true,
                ..Default::default()
            };
            let ids: Vec<String> = test
                .read(|tx| entry::list(tx, &workspace, &filter))
                .into_iter()
                .map(|e| e.id)
                .collect();
            assert_eq!(ids, vec!["e2"]);
        }

        #[test]
        fn then_changing_its_status_is_refused_as_deleted() {
            let (mut test, workspace, session) = act();
            let error = test.write_err(|tx| {
                crate::support::set_status(tx, &workspace, &session, "e2", "doing")
            });
            assert_eq!(error.code, ErrorCode::EntryDeleted);
        }

        #[test]
        fn then_restoring_it_lists_it_again() {
            let (mut test, workspace, session) = act();
            test.write(|tx| {
                entry::restore(tx, &workspace, &session, "e2", &reason("still needed"))
            });
            assert!(live_ids(&mut test, &workspace).contains(&"e2".to_owned()));
        }

        #[test]
        fn then_restoring_it_without_a_reason_is_refused_as_reason_required() {
            let (mut test, workspace, session) = act();
            let error = test.write_err(|tx| {
                entry::restore_with(tx, &workspace, &session, "e2", ChangeNotes::default())
            });
            assert_eq!(error.code, ErrorCode::ReasonRequired);
        }
    }

    #[test]
    fn when_it_is_restored_without_being_deleted_then_it_is_refused() {
        let (mut test, workspace, session) = setup_dropped();

        let error = test.write_err(|tx| {
            entry::restore(tx, &workspace, &session, "e2", &reason("still needed"))
        });

        assert_eq!(error.code, ErrorCode::EntryNotDeleted);
    }
}

mod given_a_deleted_unfinished_entry_from_older_data {
    use super::*;

    #[test]
    fn when_the_session_is_found_then_the_entry_is_left_out_of_its_unfinished_count() {
        let (mut test, workspace, _) = setup();
        mark_deleted(&mut test, 2);

        let found = test.read(|tx| session::find(tx, &workspace, "s1"));

        assert_eq!(found.unfinished_count, 1);
    }
}

mod given_an_entry_with_children_and_attached_fog {
    use super::*;

    fn setup_map() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        let child = NewEntry {
            title: "child".into(),
            workflow: "work".into(),
            status: "todo".into(),
            parent: Some("e1".into()),
            next_step: Some(crate::support::next_step()),
            ..Default::default()
        };
        test.write(|tx| entry::add(tx, &workspace, &session, &child));
        test.write(|tx| fog::add(tx, &workspace, &session, "unknown", Some("e1")));
        start_session(&mut test, "s2");
        (test, workspace, session)
    }

    mod when_the_entry_moves_to_another_session {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, entry::Entry) {
            let (mut test, workspace, session) = setup_map();
            let moved = test.write(|tx| {
                entry::move_to_session(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    "s2",
                    &reason("handing over"),
                )
            });
            (test, workspace, moved)
        }

        #[test]
        fn then_the_entry_belongs_to_that_session() {
            let (_, _, moved) = act();
            assert_eq!(moved.session, "s2");
        }

        #[test]
        fn then_its_fog_item_belongs_to_that_session_too() {
            let (mut test, workspace, _) = act();
            let fog_item = test.read(|tx| fog::get(tx, &workspace, "f1"));
            assert_eq!(fog_item.session, "s2");
        }
    }

    #[test]
    fn when_the_entry_moves_to_a_missing_session_then_its_fog_stays() {
        let (mut test, workspace, session) = setup_map();
        test.write_err(|tx| {
            entry::move_to_session(
                tx,
                &workspace,
                &session,
                "e1",
                "nowhere",
                &reason("handing over"),
            )
        });

        let fog_item = test.read(|tx| fog::get(tx, &workspace, "f1"));

        assert_eq!(fog_item.session, "s1");
    }
}
