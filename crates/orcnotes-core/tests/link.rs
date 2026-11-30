mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::entry::{self, NewEntry};
use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::session::Session;
use orcnotes_core::workspace::Workspace;
use support::{TestWorkspace, add_entry, reason, start_session};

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

        fn act() -> (TestWorkspace, Workspace, orcnotes_core::Error) {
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
                &reason("no longer blocked"),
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

    mod when_e2_is_linked_as_part_of_e3 {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, orcnotes_core::Error) {
            let (mut test, workspace, session) = setup_parent();
            let error = test
                .write_err(|tx| link::link(tx, &workspace, &session, "e2", LinkKind::PartOf, "e3"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_link_exists() {
            assert_eq!(act().2.code, ErrorCode::LinkExists);
        }

        #[test]
        fn then_the_refusal_names_the_current_parent() {
            assert!(act().2.message.contains("already part of e1"));
        }

        #[test]
        fn then_the_refusal_says_to_replace_it_with_a_reason() {
            assert!(act().2.message.contains("--replace --reason <text>"));
        }

        #[test]
        fn then_e2_keeps_its_parent_and_version() {
            let (mut test, workspace, _) = act();
            let e2 = test.read(|tx| entry::get(tx, &workspace, "e2"));
            assert_eq!((e2.parent.as_deref(), e2.version), (Some("e1"), 2));
        }
    }

    mod when_e2s_parent_is_replaced_by_e3_with_a_reason {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, entry::Entry) {
            let (mut test, workspace, session) = setup_parent();
            let replaced = test.write(|tx| {
                link::replace_parent(tx, &workspace, &session, "e2", "e3", &reason("moved"))
            });
            (test, workspace, replaced)
        }

        #[test]
        fn then_its_one_parent_becomes_e3() {
            assert_eq!(act().2.parent.as_deref(), Some("e3"));
        }

        #[test]
        fn then_its_new_version_keeps_the_reason() {
            let (mut test, workspace, _) = act();
            let history = test.read(|tx| entry::history(tx, &workspace, "e2"));
            assert_eq!(history.last().unwrap().reason.as_deref(), Some("moved"));
        }
    }

    #[test]
    fn when_e2s_parent_is_replaced_by_e1_then_it_is_refused_as_link_exists() {
        let (mut test, workspace, session) = setup_parent();

        let error = test.write_err(|tx| {
            link::replace_parent(tx, &workspace, &session, "e2", "e1", &reason("same"))
        });

        assert_eq!(error.code, ErrorCode::LinkExists);
    }

    #[test]
    fn when_e1s_parent_is_replaced_by_e2_then_it_is_refused_as_a_loop() {
        let (mut test, workspace, session) = setup_parent();
        test.write(|tx| link::link(tx, &workspace, &session, "e1", LinkKind::PartOf, "e3"));

        let error = test.write_err(|tx| {
            link::replace_parent(tx, &workspace, &session, "e1", "e2", &reason("loop"))
        });

        assert_eq!(error.code, ErrorCode::LinkLoop);
    }

    mod when_e2_is_unlinked_from_its_parent_with_a_reason {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, entry::Entry) {
            let (mut test, workspace, session) = setup_parent();
            let e2 = test.write(|tx| {
                link::unlink(
                    tx,
                    &workspace,
                    &session,
                    "e2",
                    LinkKind::PartOf,
                    None,
                    &reason("stands alone"),
                )
            });
            (test, workspace, e2)
        }

        #[test]
        fn then_it_has_no_parent() {
            assert_eq!(act().2.parent, None);
        }

        #[test]
        fn then_its_new_version_keeps_the_reason() {
            let (mut test, workspace, _) = act();
            let history = test.read(|tx| entry::history(tx, &workspace, "e2"));
            assert_eq!(
                history.last().unwrap().reason.as_deref(),
                Some("stands alone")
            );
        }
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

    #[test]
    fn when_an_entry_with_no_parent_has_its_parent_replaced_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| {
            link::replace_parent(tx, &workspace, &session, "e1", "e2", &reason("move"))
        });

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_a_related_link_is_removed_with_a_reason_then_the_other_entrys_version_keeps_it() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| link::link(tx, &workspace, &session, "e1", LinkKind::RelatedTo, "e3"));

        test.write(|tx| {
            link::unlink(
                tx,
                &workspace,
                &session,
                "e1",
                LinkKind::RelatedTo,
                Some("e3"),
                &reason("unrelated"),
            )
        });

        let history = test.read(|tx| entry::history(tx, &workspace, "e3"));
        assert_eq!(history.last().unwrap().reason.as_deref(), Some("unrelated"));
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
            let session = test.read(|tx| orcnotes_core::session::find(tx, &workspace, "s1"));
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
                next_step: Some(crate::support::next_step()),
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
