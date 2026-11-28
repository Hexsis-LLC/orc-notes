mod support;

use ornotes_core::ErrorCode;
use ornotes_core::entry::{self, NewEntry};
use ornotes_core::fog;
use ornotes_core::map::{self, MapScope};
use ornotes_core::session::Session;
use ornotes_core::workspace::Workspace;
use support::{TestWorkspace, add_entry, start_session};

/// A workspace with session s1 holding e1, which has child e2, and a leaf e3.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "map", "work", "todo");
    let child = NewEntry {
        title: "child".into(),
        workflow: "work".into(),
        status: "todo".into(),
        parent: Some("e1".into()),
        ..Default::default()
    };
    test.write(|tx| entry::add(tx, &workspace, &session, &child));
    add_entry(&mut test, &session, "leaf", "work", "todo");
    (test, workspace, session)
}

mod given_an_entry_with_children {
    use super::*;

    mod when_a_fog_item_is_attached_to_it {
        use super::*;

        fn act() -> fog::FogItem {
            let (mut test, workspace, session) = setup();
            test.write(|tx| fog::add(tx, &workspace, &session, "who reviews?", Some("e1")))
        }

        #[test]
        fn then_it_gets_the_first_fog_id() {
            assert_eq!(act().id, "f1");
        }

        #[test]
        fn then_it_is_attached_to_the_entry() {
            assert_eq!(act().entry.as_deref(), Some("e1"));
        }
    }

    mod when_its_fog_item_is_promoted_to_a_check {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, entry::Entry) {
            let (mut test, workspace, session) = setup();
            test.write(|tx| fog::add(tx, &workspace, &session, "who reviews?", Some("e1")));
            let promoted =
                test.write(|tx| fog::promote(tx, &workspace, &session, "f1", "check", "todo"));
            (test, workspace, promoted)
        }

        #[test]
        fn then_the_new_entry_is_part_of_the_entry() {
            let (_, _, promoted) = act();
            assert_eq!(promoted.parent.as_deref(), Some("e1"));
        }

        #[test]
        fn then_the_new_entry_is_in_the_workflow_and_status_given() {
            let (_, _, promoted) = act();
            assert_eq!(
                (promoted.workflow.as_str(), promoted.status.as_str()),
                ("check", "todo")
            );
        }

        #[test]
        fn then_the_new_entry_is_in_the_same_session() {
            let (_, _, promoted) = act();
            assert_eq!(promoted.session, "s1");
        }

        #[test]
        fn then_the_fog_item_is_gone() {
            let (mut test, workspace, _) = act();
            let error = test
                .test
                .store
                .read(|tx| fog::get(tx, &workspace, "f1"))
                .unwrap_err();
            assert_eq!(error.code, ErrorCode::FogNotFound);
        }
    }
}

mod given_an_entry_without_children {
    use super::*;

    mod when_a_fog_item_is_attached_to_it {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, fog::FogItem) {
            let (mut test, workspace, session) = setup();
            let added = test.write(|tx| fog::add(tx, &workspace, &session, "unknown", Some("e3")));
            (test, workspace, added)
        }

        #[test]
        fn then_it_is_attached_to_the_entry() {
            let (_, _, added) = act();
            assert_eq!(added.entry.as_deref(), Some("e3"));
        }

        #[test]
        fn then_the_entry_map_shows_it_under_the_entry() {
            let (mut test, workspace, _) = act();
            let map = test.read(|tx| map::map(tx, &workspace, MapScope::Entry("e3")));
            let fog: Vec<String> = map.entry.unwrap().fog.into_iter().map(|f| f.id).collect();
            assert_eq!(fog, vec!["f1"]);
        }

        #[test]
        fn then_the_session_map_shows_it_under_the_entry() {
            let (mut test, workspace, _) = act();
            let map = test.read(|tx| map::map(tx, &workspace, MapScope::Session("s1")));
            let leaf = map.sessions[0]
                .entries
                .iter()
                .find(|node| node.id == "e3")
                .unwrap();
            assert_eq!(leaf.fog[0].id, "f1");
        }
    }

    #[test]
    fn when_its_fog_item_is_promoted_then_the_new_entry_is_its_child() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| fog::add(tx, &workspace, &session, "unknown", Some("e3")));

        let promoted =
            test.write(|tx| fog::promote(tx, &workspace, &session, "f1", "check", "todo"));

        assert_eq!(promoted.parent.as_deref(), Some("e3"));
    }

    #[test]
    fn when_a_fog_item_moves_onto_it_then_it_is_attached_to_the_entry() {
        let (mut test, workspace, _) = setup();
        let other = start_session(&mut test, "s2");
        test.write(|tx| fog::add(tx, &workspace, &other, "unknown", None));

        let moved = test.write(|tx| fog::move_to(tx, &workspace, "f1", "s1", Some("e3")));

        assert_eq!(
            (moved.session.as_str(), moved.entry.as_deref()),
            ("s1", Some("e3"))
        );
    }
}

mod given_a_fog_item_attached_to_an_entry_without_children {
    use super::*;

    fn setup_fog() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| fog::add(tx, &workspace, &session, "unknown", Some("e3")));
        (test, workspace, session)
    }

    mod when_the_entry_is_deleted {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, entry::Deletion) {
            let (mut test, workspace, session) = setup_fog();
            let deletion = test.write(|tx| entry::delete(tx, &workspace, &session, "e3"));
            (test, workspace, deletion)
        }

        #[test]
        fn then_the_deletion_names_the_moved_fog_item() {
            let (_, _, deletion) = act();
            assert_eq!(deletion.moved_fog, vec!["f1"]);
        }

        #[test]
        fn then_the_fog_item_is_at_its_sessions_top_level() {
            let (mut test, workspace, _) = act();
            let moved = test.read(|tx| fog::get(tx, &workspace, "f1"));
            assert_eq!(
                (moved.session.as_str(), moved.entry.as_deref()),
                ("s1", None)
            );
        }

        #[test]
        fn then_the_session_map_shows_it_at_the_top_level() {
            let (mut test, workspace, _) = act();
            let map = test.read(|tx| map::map(tx, &workspace, MapScope::Session("s1")));
            assert!(map.sessions[0].fog.iter().any(|f| f.id == "f1"));
        }
    }

    #[test]
    fn when_the_entry_is_deleted_and_restored_then_the_fog_item_stays_at_the_top_level() {
        let (mut test, workspace, session) = setup_fog();
        test.write(|tx| entry::delete(tx, &workspace, &session, "e3"));
        test.write(|tx| entry::restore(tx, &workspace, &session, "e3"));

        let fog_item = test.read(|tx| fog::get(tx, &workspace, "f1"));

        assert_eq!(fog_item.entry, None);
    }
}

mod given_a_top_level_fog_item {
    use super::*;

    fn setup_fog() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| fog::add(tx, &workspace, &session, "unknown", None));
        start_session(&mut test, "s2");
        (test, workspace, session)
    }

    #[test]
    fn when_it_moves_to_another_session_then_it_belongs_there() {
        let (mut test, workspace, _) = setup_fog();

        let moved = test.write(|tx| fog::move_to(tx, &workspace, "f1", "s2", None));

        assert_eq!(
            (moved.session.as_str(), moved.entry.as_deref()),
            ("s2", None)
        );
    }

    #[test]
    fn when_it_is_retitled_then_it_has_the_new_title() {
        let (mut test, workspace, _) = setup_fog();

        let edited = test.write(|tx| fog::edit(tx, &workspace, "known now", "f1"));

        assert_eq!(edited.title, "known now");
    }

    #[test]
    fn when_it_is_removed_then_the_session_lists_no_fog() {
        let (mut test, workspace, _) = setup_fog();
        test.write(|tx| fog::remove(tx, &workspace, "f1"));

        let listed = test.read(|tx| fog::list(tx, &workspace, Some("s1"), None));

        assert!(listed.is_empty());
    }
}
