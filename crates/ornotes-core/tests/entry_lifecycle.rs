mod support;

use ornotes_core::entry::{self, ListFilter, NewEntry};
use ornotes_core::session::{self, Session};
use ornotes_core::workspace::Workspace;
use ornotes_core::{ErrorCode, fog};
use support::{TestWorkspace, add_entry, start_session};

fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "keep", "work", None);
    add_entry(&mut test, &session, "remove", "work", None);
    (test, workspace, session)
}

mod given_an_unfinished_entry {
    use super::*;

    mod when_it_is_deleted {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Session) {
            let (mut test, workspace, session) = setup();
            test.write(|tx| entry::delete(tx, &workspace, &session, "e2"));
            (test, workspace, session)
        }

        #[test]
        fn then_it_is_left_out_of_the_entry_list() {
            let (mut test, workspace, _) = act();
            let ids: Vec<String> = test
                .read(|tx| entry::list(tx, &workspace, &ListFilter::default()))
                .into_iter()
                .map(|e| e.id)
                .collect();
            assert!(!ids.contains(&"e2".to_owned()));
        }

        #[test]
        fn then_it_is_left_out_of_the_sessions_unfinished_count() {
            let (mut test, workspace, _) = act();
            let found = test.read(|tx| session::find(tx, &workspace, "s1"));
            assert_eq!(found.unfinished_count, 1);
        }

        #[test]
        fn then_its_history_still_lists_its_versions() {
            let (mut test, workspace, _) = act();
            let history = test.read(|tx| entry::history(tx, &workspace, "e2"));
            assert_eq!(history.len(), 2);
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
            let error =
                test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e2", "doing"));
            assert_eq!(error.code, ErrorCode::EntryDeleted);
        }

        #[test]
        fn then_restoring_it_lists_it_again() {
            let (mut test, workspace, session) = act();
            test.write(|tx| entry::restore(tx, &workspace, &session, "e2"));
            let ids: Vec<String> = test
                .read(|tx| entry::list(tx, &workspace, &ListFilter::default()))
                .into_iter()
                .map(|e| e.id)
                .collect();
            assert!(ids.contains(&"e2".to_owned()));
        }
    }

    #[test]
    fn when_it_is_restored_without_being_deleted_then_it_is_refused() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| entry::restore(tx, &workspace, &session, "e1"));

        assert_eq!(error.code, ErrorCode::EntryNotDeleted);
    }
}

mod given_an_entry_with_children_and_attached_fog {
    use super::*;

    fn setup_map() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        let child = NewEntry {
            title: "child".into(),
            workflow: "work".into(),
            parent: Some("e1".into()),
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
                entry::move_to_session(tx, &workspace, &session, "e1", "s2", &reason())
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
            entry::move_to_session(tx, &workspace, &session, "e1", "nowhere", &reason())
        });

        let fog_item = test.read(|tx| fog::get(tx, &workspace, "f1"));

        assert_eq!(fog_item.session, "s1");
    }
}

fn reason() -> ornotes_core::types::Reason {
    ornotes_core::types::Reason::new("handing over", "reason").unwrap()
}
