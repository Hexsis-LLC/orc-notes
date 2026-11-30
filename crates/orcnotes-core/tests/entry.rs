mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::entry::{self, EntryEdit, ListFilter, Since, parse_since};
use orcnotes_core::session::Session;
use orcnotes_core::types::StatusGroup;
use orcnotes_core::workspace::Workspace;
use support::{
    TestWorkspace, add_done_entry, add_entry, add_entry_noted, human_note, start_session,
};

fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    (test, workspace, session)
}

mod given_a_baseline_workspace {
    use super::*;

    mod when_an_entry_is_added {
        use super::*;

        fn act() -> entry::Entry {
            let (mut test, _, session) = setup();
            add_entry(&mut test, &session, "Ship the CLI", "work", "todo")
        }

        #[test]
        fn then_it_gets_the_first_id() {
            assert_eq!(act().id, "e1");
        }

        #[test]
        fn then_it_belongs_to_the_acting_session() {
            assert_eq!(act().session, "s1");
        }

        #[test]
        fn then_it_has_version_one() {
            assert_eq!(act().version, 1);
        }
    }

    #[test]
    fn when_an_entry_is_added_to_a_missing_workflow_then_it_is_refused() {
        let (mut test, workspace, session) = setup();
        let new = entry::NewEntry {
            title: "x".into(),
            workflow: "nope".into(),
            status: "todo".into(),
            next_step: Some(crate::support::next_step()),
            ..Default::default()
        };

        let error = test.write_err(|tx| entry::add(tx, &workspace, &session, &new));

        assert_eq!(error.code, ErrorCode::WorkflowNotFound);
    }

    #[test]
    fn when_an_entry_is_added_with_a_blank_title_then_it_is_refused() {
        let (mut test, workspace, session) = setup();
        let new = entry::NewEntry {
            title: "  ".into(),
            workflow: "work".into(),
            status: "todo".into(),
            next_step: Some(crate::support::next_step()),
            ..Default::default()
        };

        let error = test.write_err(|tx| entry::add(tx, &workspace, &session, &new));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}

mod given_an_entry_in_todo {
    use super::*;

    fn setup_entry() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        add_entry(&mut test, &session, "Ship", "work", "todo");
        (test, workspace, session)
    }

    mod when_it_moves_to_done {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let (mut test, workspace, session) = setup_entry();
            test.write_err(|tx| crate::support::set_status(tx, &workspace, &session, "e1", "done"))
        }

        #[test]
        fn then_it_is_refused_as_not_allowed() {
            assert_eq!(act().code, ErrorCode::TransitionNotAllowed);
        }

        #[test]
        fn then_the_refusal_lists_doing_and_dropped() {
            let details = act().details.unwrap();
            assert_eq!(details["allowed"], serde_json::json!(["doing", "dropped"]));
        }
    }

    #[test]
    fn when_it_moves_to_doing_then_it_is_in_doing() {
        let (mut test, workspace, session) = setup_entry();

        let moved =
            test.write(|tx| crate::support::set_status(tx, &workspace, &session, "e1", "doing"));

        assert_eq!(moved.status, "doing");
    }

    #[test]
    fn when_asked_for_its_transitions_then_they_are_doing_and_dropped() {
        let (mut test, workspace, _) = setup_entry();

        let allowed = test.read(|tx| entry::transitions(tx, &workspace, "e1"));

        assert_eq!(allowed, vec!["doing", "dropped"]);
    }

    #[test]
    fn when_it_moves_to_the_question_workflow_then_it_is_in_the_status_named() {
        let (mut test, workspace, session) = setup_entry();

        let note = human_note("Please answer.");
        let moved = test.write(|tx| {
            crate::support::set_workflow_with(
                tx,
                &workspace,
                &session,
                "e1",
                "question",
                "asked",
                entry::ChangeNotes::human_note(&note),
            )
        });

        assert_eq!(
            (moved.workflow.as_str(), moved.status.as_str()),
            ("question", "asked")
        );
    }

    #[test]
    fn when_text_is_appended_then_the_body_ends_with_it() {
        let (mut test, workspace, session) = setup_entry();
        let edit = EntryEdit {
            body: Some("First.".into()),
            ..Default::default()
        };
        test.write(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));

        let appended = test.write(|tx| {
            entry::edit(
                tx,
                &workspace,
                &session,
                "e1",
                &EntryEdit {
                    append: Some("Second.".into()),
                    ..Default::default()
                },
            )
        });

        assert_eq!(appended.body, "First.\n\nSecond.");
    }
}

mod given_an_entry_edited_twice {
    use super::*;

    fn setup_edits() -> (TestWorkspace, Workspace) {
        let (mut test, workspace, session) = setup();
        let new = entry::NewEntry {
            title: "Plan".into(),
            workflow: "work".into(),
            status: "todo".into(),
            body: Some("line one\nline two\n".into()),
            next_step: Some(crate::support::next_step()),
            ..Default::default()
        };
        test.write(|tx| entry::add(tx, &workspace, &session, &new));
        test.write(|tx| {
            entry::edit(
                tx,
                &workspace,
                &session,
                "e1",
                &EntryEdit {
                    body: Some("line one\nline 2\n".into()),
                    ..Default::default()
                },
            )
        });
        test.write(|tx| {
            entry::edit(
                tx,
                &workspace,
                &session,
                "e1",
                &EntryEdit {
                    title: Some("Plan B".into()),
                    ..Default::default()
                },
            )
        });
        (test, workspace)
    }

    #[test]
    fn when_its_history_is_read_then_it_lists_versions_one_to_three() {
        let (mut test, workspace) = setup_edits();

        let versions: Vec<i64> = test
            .read(|tx| entry::history(tx, &workspace, "e1"))
            .iter()
            .map(|v| v.version)
            .collect();

        assert_eq!(versions, vec![1, 2, 3]);
    }

    #[test]
    fn when_version_one_is_read_then_it_has_the_original_body() {
        let (mut test, workspace) = setup_edits();

        let version = test.read(|tx| entry::show_version(tx, &workspace, "e1", 1));

        assert_eq!(version.snapshot.body, "line one\nline two\n");
    }

    mod when_versions_one_and_three_are_compared {
        use super::*;

        fn act() -> entry::Diff {
            let (mut test, workspace) = setup_edits();
            test.read(|tx| entry::diff(tx, &workspace, "e1", 1, Some(3)))
        }

        #[test]
        fn then_the_title_change_is_listed() {
            assert!(
                act()
                    .fields
                    .iter()
                    .any(|change| change.field == "title" && change.after == "Plan B")
            );
        }

        #[test]
        fn then_the_body_diff_shows_the_changed_lines() {
            let body_diff = act().body_diff.unwrap();
            assert!(body_diff.contains("-line two") && body_diff.contains("+line 2"));
        }
    }

    #[test]
    fn when_a_missing_version_is_read_then_it_is_not_found() {
        let (mut test, workspace) = setup_edits();

        let error = test
            .test
            .store
            .read(|tx| entry::show_version(tx, &workspace, "e1", 9))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::VersionNotFound);
    }
}

mod given_entries_changed_before_and_after_a_version {
    use super::*;

    fn setup_changes() -> (TestWorkspace, Workspace) {
        let (mut test, workspace, session) = setup();
        add_entry(&mut test, &session, "first", "work", "todo");
        test.write(|tx| crate::support::set_status(tx, &workspace, &session, "e1", "doing"));
        add_entry(&mut test, &session, "second", "work", "todo");
        add_entry(&mut test, &session, "third", "check", "todo");
        (test, workspace)
    }

    #[test]
    fn when_changes_since_e1_at_2_are_listed_then_only_later_entries_are_listed() {
        let (mut test, workspace) = setup_changes();
        let since = parse_since("e1@2").unwrap();

        let ids: Vec<String> = test
            .read(|tx| entry::changes_since(tx, &workspace, &since, None))
            .into_iter()
            .map(|c| c.id)
            .collect();

        assert_eq!(ids, vec!["e3", "e2"]);
    }

    #[test]
    fn when_changes_in_the_last_hour_are_listed_then_every_entry_is_listed() {
        let (mut test, workspace) = setup_changes();
        let since = parse_since("1h").unwrap();

        let changes = test.read(|tx| entry::changes_since(tx, &workspace, &since, None));

        assert_eq!(changes.len(), 3);
    }

    #[test]
    fn when_changes_since_a_future_time_are_listed_then_none_are_listed() {
        let (mut test, workspace) = setup_changes();
        let since = Since::Time("2999-01-01T00:00:00.000Z".into());

        let changes = test.read(|tx| entry::changes_since(tx, &workspace, &since, None));

        assert!(changes.is_empty());
    }
}

mod given_a_malformed_since_point {
    use super::*;

    #[test]
    fn when_parsed_then_it_is_refused() {
        assert_eq!(
            parse_since("yesterday").unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_a_duration_reaching_before_the_earliest_time_is_parsed_then_it_is_refused() {
        assert_eq!(
            parse_since("99999999d").unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_a_duration_overflowing_seconds_is_parsed_then_it_is_refused() {
        assert_eq!(
            parse_since("9999999999999999d").unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_a_duration_ending_in_a_multibyte_character_is_parsed_then_it_is_refused() {
        assert_eq!(parse_since("2é").unwrap_err().code, ErrorCode::InvalidInput);
    }
}

mod given_done_and_unfinished_entries {
    use super::*;

    fn setup_list() -> (TestWorkspace, Workspace) {
        let (mut test, workspace, session) = setup();
        add_entry(&mut test, &session, "unfinished", "work", "todo");
        add_done_entry(&mut test, &session, "finished", "work");
        add_entry_noted(
            &mut test,
            &session,
            "asked",
            "question",
            "asked",
            "Please answer.",
        );
        test.write(|tx| {
            entry::edit(
                tx,
                &workspace,
                &session,
                "e1",
                &EntryEdit {
                    title: Some("still unfinished".into()),
                    ..Default::default()
                },
            )
        });
        (test, workspace)
    }

    #[test]
    fn when_listed_then_only_unfinished_entries_are_listed_most_recently_changed_first() {
        let (mut test, workspace) = setup_list();

        let ids: Vec<String> = test
            .read(|tx| entry::list(tx, &workspace, &ListFilter::default()))
            .into_iter()
            .map(|e| e.id)
            .collect();

        assert_eq!(ids, vec!["e1", "e3"]);
    }

    #[test]
    fn when_listed_by_the_waiting_group_then_only_waiting_entries_are_listed() {
        let (mut test, workspace) = setup_list();
        let filter = ListFilter {
            group: Some(StatusGroup::Waiting),
            ..Default::default()
        };

        let listed = test.read(|tx| entry::list(tx, &workspace, &filter));

        assert!(
            listed
                .iter()
                .all(|entry| entry.status_group == StatusGroup::Waiting)
                && !listed.is_empty()
        );
    }

    #[test]
    fn when_listed_with_all_then_done_entries_are_included() {
        let (mut test, workspace) = setup_list();
        let filter = ListFilter {
            all: true,
            ..Default::default()
        };

        let ids: Vec<String> = test
            .read(|tx| entry::list(tx, &workspace, &filter))
            .into_iter()
            .map(|e| e.id)
            .collect();

        assert!(ids.contains(&"e2".to_owned()));
    }

    #[test]
    fn when_listed_by_text_then_only_matching_entries_are_listed() {
        let (mut test, workspace) = setup_list();
        let filter = ListFilter {
            text: Some("ASKED".into()),
            ..Default::default()
        };

        let ids: Vec<String> = test
            .read(|tx| entry::list(tx, &workspace, &filter))
            .into_iter()
            .map(|e| e.id)
            .collect();

        assert_eq!(ids, vec!["e3"]);
    }
}
