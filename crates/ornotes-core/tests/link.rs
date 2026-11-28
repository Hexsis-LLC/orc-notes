mod support;

use ornotes_core::ErrorCode;
use ornotes_core::entry::{self, NewEntry};
use ornotes_core::link::{self, LinkKind};
use ornotes_core::session::Session;
use ornotes_core::workspace::Workspace;
use support::{TestWorkspace, add_entry, start_session};

fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    for title in ["one", "two", "three"] {
        add_entry(&mut test, &session, title, "work", "todo");
    }
    let workspace = test.workspace.clone();
    (test, workspace, session)
}

mod given_e2_blocked_by_e1 {
    use super::*;

    fn setup_blocked() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| link::link(tx, &workspace, &session, "e2", LinkKind::BlockedBy, "e1"));
        (test, workspace, session)
    }

    mod when_e1_is_linked_as_blocked_by_e2 {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, ornotes_core::Error) {
            let (mut test, workspace, session) = setup_blocked();
            let error = test.write_err(|tx| {
                link::link(tx, &workspace, &session, "e1", LinkKind::BlockedBy, "e2")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_a_loop() {
            let (_, _, error) = act();
            assert_eq!(error.code, ErrorCode::LinkLoop);
        }

        #[test]
        fn then_nothing_is_written() {
            let (mut test, workspace, _) = act();
            let e1 = test.read(|tx| entry::get(tx, &workspace, "e1"));
            assert!(e1.blocked_by.is_empty() && e1.version == 1);
        }
    }

    #[test]
    fn when_e1_is_linked_as_blocked_by_e3_blocked_by_e2_then_the_longer_loop_is_refused() {
        let (mut test, workspace, session) = setup_blocked();
        test.write(|tx| link::link(tx, &workspace, &session, "e3", LinkKind::BlockedBy, "e2"));

        let error = test
            .write_err(|tx| link::link(tx, &workspace, &session, "e1", LinkKind::BlockedBy, "e3"));

        assert_eq!(error.code, ErrorCode::LinkLoop);
    }

    #[test]
    fn when_e2_is_read_then_it_lists_e1_as_blocking_it() {
        let (mut test, workspace, _) = setup_blocked();

        let e2 = test.read(|tx| entry::get(tx, &workspace, "e2"));

        assert_eq!(e2.blocked_by, vec!["e1"]);
    }

    #[test]
    fn when_the_link_is_removed_then_e2_is_no_longer_blocked() {
        let (mut test, workspace, session) = setup_blocked();

        let e2 = test.write(|tx| {
            link::unlink(
                tx,
                &workspace,
                &session,
                "e2",
                LinkKind::BlockedBy,
                Some("e1"),
            )
        });

        assert!(e2.blocked_by.is_empty());
    }
}

mod given_e2_part_of_e1 {
    use super::*;

    fn setup_parent() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| link::link(tx, &workspace, &session, "e2", LinkKind::PartOf, "e1"));
        (test, workspace, session)
    }

    #[test]
    fn when_e1_is_linked_as_part_of_e2_then_it_is_refused_as_a_loop() {
        let (mut test, workspace, session) = setup_parent();

        let error =
            test.write_err(|tx| link::link(tx, &workspace, &session, "e1", LinkKind::PartOf, "e2"));

        assert_eq!(error.code, ErrorCode::LinkLoop);
    }

    #[test]
    fn when_e2_is_linked_as_part_of_e3_then_its_one_parent_becomes_e3() {
        let (mut test, workspace, session) = setup_parent();

        let e2 =
            test.write(|tx| link::link(tx, &workspace, &session, "e2", LinkKind::PartOf, "e3"));

        assert_eq!(e2.parent.as_deref(), Some("e3"));
    }

    #[test]
    fn when_e2_is_unlinked_from_its_parent_then_it_has_none() {
        let (mut test, workspace, session) = setup_parent();

        let e2 =
            test.write(|tx| link::unlink(tx, &workspace, &session, "e2", LinkKind::PartOf, None));

        assert_eq!(e2.parent, None);
    }

    #[test]
    fn when_e2_history_is_read_then_the_link_made_a_version() {
        let (mut test, workspace, _) = setup_parent();

        let history = test.read(|tx| entry::history(tx, &workspace, "e2"));

        assert_eq!(history.last().unwrap().changed, vec!["parent"]);
    }
}

mod given_three_entries {
    use super::*;

    #[test]
    fn when_an_entry_is_linked_to_itself_then_it_is_refused() {
        let (mut test, workspace, session) = setup();

        let error = test
            .write_err(|tx| link::link(tx, &workspace, &session, "e1", LinkKind::RelatedTo, "e1"));

        assert_eq!(error.code, ErrorCode::LinkSelf);
    }

    mod when_e1_is_related_to_e3 {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace, session) = setup();
            test.write(|tx| link::link(tx, &workspace, &session, "e1", LinkKind::RelatedTo, "e3"));
            (test, workspace)
        }

        #[test]
        fn then_e3_lists_e1_as_related() {
            let (mut test, workspace) = act();
            let e3 = test.read(|tx| entry::get(tx, &workspace, "e3"));
            assert_eq!(e3.related_to, vec!["e1"]);
        }

        #[test]
        fn then_relating_e3_to_e1_again_is_refused() {
            let (mut test, workspace) = act();
            let session = test.read(|tx| ornotes_core::session::find(tx, &workspace, "s1"));
            let error = test.write_err(|tx| {
                link::link(tx, &workspace, &session, "e3", LinkKind::RelatedTo, "e1")
            });
            assert_eq!(error.code, ErrorCode::LinkExists);
        }
    }

    mod when_an_entry_is_added_with_links {
        use super::*;

        fn act() -> entry::Entry {
            let (mut test, workspace, session) = setup();
            let new = NewEntry {
                title: "four".into(),
                workflow: "work".into(),
                status: "todo".into(),
                parent: Some("e1".into()),
                blocked_by: vec!["e2".into()],
                related_to: vec!["e3".into()],
                ..Default::default()
            };
            test.write(|tx| entry::add(tx, &workspace, &session, &new))
        }

        #[test]
        fn then_it_is_part_of_its_parent() {
            assert_eq!(act().parent.as_deref(), Some("e1"));
        }

        #[test]
        fn then_it_is_blocked_by_the_blocker() {
            assert_eq!(act().blocked_by, vec!["e2"]);
        }

        #[test]
        fn then_its_links_are_in_its_first_version() {
            assert_eq!(act().version, 1);
        }
    }
}
