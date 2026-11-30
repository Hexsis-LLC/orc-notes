mod support;

use orcnotes_core::entry::{self, NewEntry};
use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::map::{self, MapScope};
use orcnotes_core::session::{self, Session, SessionState};
use orcnotes_core::session_work;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{ErrorCode, fog};
use support::{TestWorkspace, ack_all, add_entry, reason, set_status_because, start_session};

/// Session s1, its instructions acknowledged, with one unfinished entry e1
/// and one top-level fog item f1.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    ack_all(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "unfinished", "work", "todo");
    test.write(|tx| fog::add(tx, &workspace, &session, "unknown", None));
    (test, workspace, session)
}

mod given_a_session_with_an_unfinished_entry_and_a_fog_item {
    use super::*;

    mod when_it_is_closed {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, orcnotes_core::Error) {
            let (mut test, workspace, _) = setup();
            let error = support::close_session(&mut test, "s1").unwrap_err();
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_not_empty() {
            let (_, _, error) = act();
            assert_eq!(error.code, ErrorCode::SessionNotEmpty);
        }

        #[test]
        fn then_the_refusal_names_the_entry_and_the_fog_item() {
            let (_, _, error) = act();
            assert!(error.message.contains("e1") && error.message.contains("f1"));
        }

        #[test]
        fn then_the_session_stays_open() {
            let (mut test, workspace, _) = act();
            let found = test.read(|tx| session::find(tx, &workspace, "s1"));
            assert_eq!(found.state, SessionState::Open);
        }
    }

    mod when_the_entry_is_dropped_and_the_fog_item_dismissed {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Session) {
            let (mut test, workspace, session) = setup();
            test.write(|tx| {
                set_status_because(tx, &workspace, &session, "e1", "dropped", "not needed")
            });
            test.write(|tx| fog::dismiss(tx, &workspace, &session, "f1", &reason("answered")));
            let closed = support::close_session(&mut test, "s1").unwrap();
            (test, workspace, closed)
        }

        #[test]
        fn then_the_session_closes() {
            let (_, _, closed) = act();
            assert_eq!(closed.state, SessionState::Closed);
        }

        #[test]
        fn then_the_session_can_be_reopened() {
            let (mut test, workspace, _) = act();
            let reopened = test.write(|tx| {
                session::reopen(tx, &workspace, "s1", &support::reason_of("tidying up"))
            });
            assert_eq!(reopened.state, SessionState::Open);
        }
    }

    mod when_its_summary_is_read {
        use super::*;

        fn act() -> session_work::SessionSummary {
            let (mut test, workspace, session) = setup();
            test.read(|tx| session_work::summary(tx, &workspace, &session))
        }

        #[test]
        fn then_it_lists_the_unfinished_entry() {
            assert!(act().unfinished.iter().any(|entry| entry.id == "e1"));
        }

        #[test]
        fn then_it_lists_the_fog_item() {
            assert!(act().fog.iter().any(|item| item.id == "f1"));
        }

        #[test]
        fn then_it_lists_the_entrys_recent_version() {
            assert!(
                act()
                    .recent
                    .iter()
                    .any(|version| version.entry == "e1" && version.version == 1)
            );
        }
    }
}

mod given_a_session_with_nested_entries_a_blocker_and_fog {
    use super::*;

    fn setup_map() -> (TestWorkspace, Workspace) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "parent", "work", "todo");
        for title in ["child a", "child b"] {
            let child = NewEntry {
                title: title.into(),
                workflow: "work".into(),
                status: "todo".into(),
                parent: Some("e1".into()),
                next_step: Some(crate::support::next_step()),
                ..Default::default()
            };
            test.write(|tx| entry::add(tx, &workspace, &session, &child));
        }
        test.write(|tx| link::link(tx, &workspace, &session, "e3", LinkKind::BlockedBy, "e2"));
        test.write(|tx| fog::add(tx, &workspace, &session, "unknown", Some("e1")));
        (test, workspace)
    }

    mod when_the_session_map_is_built {
        use super::*;

        fn act() -> map::Map {
            let (mut test, workspace) = setup_map();
            test.read(|tx| map::map(tx, &workspace, MapScope::Session("s1")))
        }

        #[test]
        fn then_each_child_is_under_its_parent() {
            let children: Vec<String> = act().sessions[0].entries[0]
                .children
                .iter()
                .map(|c| c.id.clone())
                .collect();
            assert_eq!(children, vec!["e2", "e3"]);
        }

        #[test]
        fn then_the_blocking_link_is_shown() {
            let map = act();
            assert_eq!(
                map.sessions[0].entries[0].children[1].blocked_by,
                vec!["e2"]
            );
        }

        #[test]
        fn then_the_fog_item_is_on_its_entry() {
            let map = act();
            assert_eq!(map.sessions[0].entries[0].fog[0].id, "f1");
        }
    }

    #[test]
    fn when_the_entry_map_is_built_then_its_root_is_the_entry() {
        let (mut test, workspace) = setup_map();

        let map = test.read(|tx| map::map(tx, &workspace, MapScope::Entry("e1")));

        assert_eq!(map.entry.unwrap().id, "e1");
    }
}

mod given_an_entry_whose_parent_is_in_another_session {
    use super::*;

    fn setup_cross() -> (TestWorkspace, Workspace) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        start_session(&mut test, "s2");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "parent", "work", "todo");
        let child = NewEntry {
            title: "child".into(),
            workflow: "work".into(),
            status: "todo".into(),
            parent: Some("e1".into()),
            next_step: Some(crate::support::next_step()),
            ..Default::default()
        };
        test.write(|tx| entry::add(tx, &workspace, &session, &child));
        test.write(|tx| {
            entry::move_to_session(
                tx,
                &workspace,
                &session,
                "e2",
                "s2",
                &reason("handing over"),
            )
        });
        (test, workspace)
    }

    #[test]
    fn when_its_sessions_map_is_built_then_it_is_a_top_level_entry() {
        let (mut test, workspace) = setup_cross();

        let map = test.read(|tx| map::map(tx, &workspace, MapScope::Session("s2")));

        assert_eq!(map.sessions[0].entries[0].id, "e2");
    }

    #[test]
    fn when_the_workspace_map_is_built_then_it_is_under_its_parent() {
        let (mut test, workspace) = setup_cross();

        let map = test.read(|tx| map::map(tx, &workspace, MapScope::Workspace));

        let s1 = map
            .sessions
            .iter()
            .find(|session| session.session == "s1")
            .unwrap();
        assert_eq!(s1.entries[0].children[0].id, "e2");
    }
}
