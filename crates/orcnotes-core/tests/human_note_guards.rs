//! Every path that puts an entry into a status that needs the human, one
//! entry at a time or through a workflow change, is refused unless the same
//! command writes that entry's human note; and a body edit of an entry
//! waiting there must rewrite the note. A refusal moves nothing and writes
//! no version (spec FR-047, FR-048, NFR-002).

mod support;

use orcnotes_core::entry::{self, ChangeNotes, EntryEdit, NewEntry};
use orcnotes_core::fog::{self, Resolution};
use orcnotes_core::session::Session;
use orcnotes_core::types::{Reason, StatusGroup};
use orcnotes_core::workflow::{self, ChangeOptions, HumanNotes, StatusChange};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode};
use std::sync::LazyLock;
use support::{
    MOVE_REASON, TestWorkspace, add_entry, delete_moving, human_note, human_notes, mark_deleted,
    noted, reason, remove_status_moving, set_status_noted, start_session,
};

/// Session s1 holding e1 in `work`/`doing`.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "ship", "work", "doing");
    (test, workspace, session)
}

/// An entry's status and latest version.
fn state(test: &mut TestWorkspace, workspace: &Workspace, id: &str) -> (String, i64) {
    let found = test.read(|tx| entry::get(tx, workspace, id));
    (found.status, found.version)
}

/// An entry's human note now.
fn note_of(test: &mut TestWorkspace, workspace: &Workspace, id: &str) -> Option<String> {
    test.read(|tx| entry::human_note(tx, workspace, id, None))
        .human_note
}

/// The number of entry versions written in the workspace.
fn version_count(test: &mut TestWorkspace) -> i64 {
    test.read(|tx| Ok(tx.query_row("SELECT COUNT(*) FROM entry_versions", [], |r| r.get(0))?))
}

/// The reason the workflow changes here give, for those that move entries.
static WHY: LazyLock<Reason> = LazyLock::new(|| reason(MOVE_REASON));

/// Options carrying `notes`, and a reason for a change that moves entries.
fn with_notes(notes: &HumanNotes) -> ChangeOptions<'_> {
    ChangeOptions {
        human_notes: Some(notes),
        reason: Some(&WHY),
    }
}

/// The required headings, as `## <heading>` lines, that a refusal's
/// message doesn't name, so following it can't lead to `HUMAN_NOTE_INVALID`.
fn headings_missing_from(message: &str) -> Vec<String> {
    orcnotes_core::note_shape::HEADINGS
        .iter()
        .map(|heading| format!("## {heading}"))
        .filter(|line| !message.contains(line.as_str()))
        .collect()
}

mod given_an_entry_in_doing {
    use super::*;

    mod when_it_moves_to_needs_human_without_a_note {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                crate::support::set_status(tx, &workspace, &session, "e1", "needs-human")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_human_note_required() {
            assert_eq!(act().2.code, ErrorCode::HumanNoteRequired);
        }

        #[test]
        fn then_the_refusal_says_how_to_write_the_note() {
            assert!(act().2.message.contains("--human-note <text>"));
        }

        #[test]
        fn then_the_refusal_names_every_required_heading() {
            let missing = headings_missing_from(&act().2.message);
            assert!(missing.is_empty(), "{missing:?}");
        }

        #[test]
        fn then_it_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1"), ("doing".to_owned(), 1));
        }
    }

    mod when_it_moves_to_needs_human_with_a_note {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace, session) = setup();
            test.write(|tx| {
                set_status_noted(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    "needs-human",
                    "Please decide.",
                )
            });
            (test, workspace)
        }

        #[test]
        fn then_it_is_in_needs_human() {
            let (mut test, workspace) = act();
            assert_eq!(state(&mut test, &workspace, "e1").0, "needs-human");
        }

        #[test]
        fn then_it_has_the_note() {
            let (mut test, workspace) = act();
            assert_eq!(
                note_of(&mut test, &workspace, "e1"),
                Some(noted("Please decide."))
            );
        }
    }

    #[test]
    fn when_it_already_has_a_note_and_moves_to_needs_human_without_one_then_it_is_refused() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            entry::set_human_note(tx, &workspace, &session, "e1", &human_note("Old note."))
        });

        let error = test.write_err(|tx| {
            crate::support::set_status(tx, &workspace, &session, "e1", "needs-human")
        });

        assert_eq!(error.code, ErrorCode::HumanNoteRequired);
    }

    #[test]
    fn when_it_moves_to_waiting_without_a_note_then_it_moves() {
        let (mut test, workspace, session) = setup();

        let moved =
            test.write(|tx| crate::support::set_status(tx, &workspace, &session, "e1", "waiting"));

        assert_eq!(moved.status, "waiting");
    }
}

mod given_an_entry_waiting_on_the_human {
    use super::*;

    /// e1 moved to `needs-human` with a note (v2).
    fn setup_waiting() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            set_status_noted(
                tx,
                &workspace,
                &session,
                "e1",
                "needs-human",
                "Please decide.",
            )
        });
        (test, workspace, session)
    }

    fn edit_e1(edit: EntryEdit) -> (TestWorkspace, Workspace, Result<entry::Entry, Error>) {
        let (mut test, workspace, session) = setup_waiting();
        let result = test
            .test
            .store
            .write(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));
        (test, workspace, result)
    }

    mod when_its_body_is_replaced_without_a_note {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (test, workspace, result) = edit_e1(EntryEdit {
                body: Some("new".into()),
                ..Default::default()
            });
            (test, workspace, result.unwrap_err())
        }

        #[test]
        fn then_it_is_refused_as_human_note_required() {
            assert_eq!(act().2.code, ErrorCode::HumanNoteRequired);
        }

        #[test]
        fn then_the_refusal_names_every_required_heading() {
            let missing = headings_missing_from(&act().2.message);
            assert!(missing.is_empty(), "{missing:?}");
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1").1, 2);
        }
    }

    #[test]
    fn when_text_is_appended_to_its_body_without_a_note_then_it_is_refused() {
        let (_, _, result) = edit_e1(EntryEdit {
            append: Some("more".into()),
            ..Default::default()
        });

        assert_eq!(result.unwrap_err().code, ErrorCode::HumanNoteRequired);
    }

    #[test]
    fn when_its_body_and_note_are_edited_together_then_one_version_changes_both() {
        let (mut test, workspace, result) = edit_e1(EntryEdit {
            body: Some("new".into()),
            human_note: Some(human_note("Still waiting on you.")),
            ..Default::default()
        });
        result.unwrap();

        let history = test.read(|tx| entry::history(tx, &workspace, "e1"));

        assert_eq!(history.last().unwrap().changed, ["body", "human_note"]);
    }

    #[test]
    fn when_only_its_title_is_edited_then_it_is_allowed() {
        let (_, _, result) = edit_e1(EntryEdit {
            title: Some("Renamed".into()),
            ..Default::default()
        });

        assert_eq!(result.unwrap().title, "Renamed");
    }

    #[test]
    fn when_it_moves_back_to_doing_without_a_note_then_it_moves() {
        let (mut test, workspace, session) = setup_waiting();

        let moved =
            test.write(|tx| crate::support::set_status(tx, &workspace, &session, "e1", "doing"));

        assert_eq!(moved.status, "doing");
    }
}

mod given_the_baseline {
    use super::*;

    fn new_entry(note: Option<&str>) -> NewEntry {
        NewEntry {
            title: "x".into(),
            workflow: "work".into(),
            status: "needs-human".into(),
            human_note: note.map(human_note),
            next_step: Some(crate::support::next_step()),
            ..Default::default()
        }
    }

    mod when_an_entry_is_added_in_needs_human_without_a_note {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let mut test = TestWorkspace::new();
            let session = start_session(&mut test, "s1");
            let workspace = test.workspace.clone();
            let error = test.write_err(|tx| entry::add(tx, &workspace, &session, &new_entry(None)));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_human_note_required() {
            assert_eq!(act().2.code, ErrorCode::HumanNoteRequired);
        }

        #[test]
        fn then_no_entry_exists() {
            let (mut test, workspace, _) = act();
            let listed = test.read(|tx| entry::list(tx, &workspace, &Default::default()));
            assert!(listed.is_empty());
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, _, _) = act();
            assert_eq!(version_count(&mut test), 0);
        }
    }

    #[test]
    fn when_an_entry_is_added_in_needs_human_with_a_note_then_it_has_the_note() {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();

        test.write(|tx| entry::add(tx, &workspace, &session, &new_entry(Some("Decide."))));

        assert_eq!(note_of(&mut test, &workspace, "e1"), Some(noted("Decide.")));
    }
}

mod given_an_entry_in_check {
    use super::*;

    /// Session s1 holding e1 in `check`/`todo`.
    fn setup_check() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "verify", "check", "todo");
        (test, workspace, session)
    }

    mod when_it_moves_to_question_asked_without_a_note {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_check();
            let error = test.write_err(|tx| {
                crate::support::set_workflow(tx, &workspace, &session, "e1", "question", "asked")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_human_note_required() {
            assert_eq!(act().2.code, ErrorCode::HumanNoteRequired);
        }

        #[test]
        fn then_it_keeps_its_workflow_and_version() {
            let (mut test, workspace, _) = act();
            let e1 = test.read(|tx| entry::get(tx, &workspace, "e1"));
            assert_eq!((e1.workflow.as_str(), e1.version), ("check", 1));
        }
    }

    #[test]
    fn when_it_moves_to_question_asked_with_a_note_then_it_is_asked() {
        let (mut test, workspace, session) = setup_check();
        let note = human_note("Is this right?");

        let moved = test.write(|tx| {
            crate::support::set_workflow_with(
                tx,
                &workspace,
                &session,
                "e1",
                "question",
                "asked",
                ChangeNotes::human_note(&note),
            )
        });

        assert_eq!(moved.status, "asked");
    }
}

mod given_an_open_fog_item {
    use super::*;

    mod when_it_is_promoted_to_question_asked_without_a_note {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            test.write(|tx| fog::add(tx, &workspace, &session, "which host?", None));
            let error = test.write_err(|tx| {
                fog::promote(
                    tx,
                    &workspace,
                    &session,
                    "f1",
                    "question",
                    "asked",
                    &crate::support::next_step(),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_human_note_required() {
            assert_eq!(act().2.code, ErrorCode::HumanNoteRequired);
        }

        #[test]
        fn then_the_fog_item_stays_open() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                test.read(|tx| fog::get(tx, &workspace, "f1")).resolution,
                None
            );
        }
    }

    #[test]
    fn when_it_is_promoted_to_question_asked_with_a_note_then_it_is_promoted() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| fog::add(tx, &workspace, &session, "which host?", None));
        let note = human_note("Pick a host.");

        test.write(|tx| {
            fog::promote_with(
                tx,
                &workspace,
                &session,
                "f1",
                "question",
                "asked",
                &crate::support::next_step(),
                Some(&note),
            )
        });

        let f1 = test.read(|tx| fog::get(tx, &workspace, "f1"));
        assert_eq!(f1.resolution, Some(Resolution::Promoted));
    }
}

mod given_an_entry_deleted_while_waiting_on_the_human {
    use super::*;

    /// e1 moved to `needs-human` with a note (v2), then marked deleted
    /// directly, as an unfinished entry can't be deleted otherwise.
    fn setup_deleted() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            set_status_noted(
                tx,
                &workspace,
                &session,
                "e1",
                "needs-human",
                "Please decide.",
            )
        });
        mark_deleted(&mut test, 1);
        (test, workspace, session)
    }

    mod when_it_is_restored_without_a_note {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_deleted();
            let error = test.write_err(|tx| {
                crate::support::restore(tx, &workspace, &session, "e1", &reason("still needed"))
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_human_note_required() {
            assert_eq!(act().2.code, ErrorCode::HumanNoteRequired);
        }

        #[test]
        fn then_it_stays_deleted_without_a_new_version() {
            let (mut test, workspace, _) = act();
            let e1 = test.read(|tx| entry::get(tx, &workspace, "e1"));
            assert_eq!((e1.deleted, e1.version), (true, 2));
        }
    }

    #[test]
    fn when_it_is_restored_with_a_note_then_it_is_live() {
        let (mut test, workspace, session) = setup_deleted();
        let note = human_note("Back, and still waiting on you.");

        let restored = test.write(|tx| {
            entry::restore_with(
                tx,
                &workspace,
                &session,
                "e1",
                ChangeNotes {
                    reason: Some(&reason("still needed")),
                    human_note: Some(&note),
                    next_step: Some(&support::next_step()),
                    revisit: None,
                },
            )
        });

        assert!(!restored.deleted);
    }
}

mod given_entries_in_waiting {
    use super::*;

    /// e1 and e2 in `work`/`waiting`, and e3 in `work`/`todo`.
    fn setup_waiting() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "one", "work", "waiting");
        add_entry(&mut test, &session, "two", "work", "waiting");
        add_entry(&mut test, &session, "three", "work", "todo");
        (test, workspace, session)
    }

    fn mark(
        options: ChangeOptions<'_>,
    ) -> impl FnOnce(
        &rusqlite::Transaction<'_>,
        &Workspace,
        &Session,
    ) -> orcnotes_core::Result<workflow::Workflow> {
        move |tx, workspace, session| {
            let change = StatusChange {
                needs_human: Some(true),
                ..Default::default()
            };
            workflow::set_status_with(tx, workspace, session, "work", "waiting", change, options)
                .map(|changed| changed.workflow)
        }
    }

    mod when_waiting_is_marked_as_needing_the_human_without_notes {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_waiting();
            let error =
                test.write_err(|tx| mark(ChangeOptions::default())(tx, &workspace, &session));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_human_note_required() {
            assert_eq!(act().2.code, ErrorCode::HumanNoteRequired);
        }

        #[test]
        fn then_the_refusal_names_every_required_heading() {
            let missing = headings_missing_from(&act().2.message);
            assert!(missing.is_empty(), "{missing:?}");
        }

        #[test]
        fn then_the_details_list_every_affected_entry() {
            let details = act().2.details.unwrap();
            let ids: Vec<&str> = details["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| entry["id"].as_str().unwrap())
                .collect();
            assert_eq!(ids, ["e1", "e2"]);
        }

        #[test]
        fn then_the_status_is_unchanged() {
            let (mut test, workspace, _) = act();
            let work = test.read(|tx| workflow::get(tx, &workspace, "work"));
            assert!(!work.status("waiting").unwrap().needs_human);
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, _, _) = act();
            assert_eq!(version_count(&mut test), 3);
        }
    }

    #[test]
    fn when_waiting_is_marked_and_regrouped_without_notes_then_it_is_refused() {
        let (mut test, workspace, session) = setup_waiting();
        let change = StatusChange {
            group: Some(StatusGroup::InProgress),
            needs_human: Some(true),
            ..Default::default()
        };

        let error = test.write_err(|tx| {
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

        assert_eq!(error.code, ErrorCode::HumanNoteRequired);
    }

    #[test]
    fn when_waiting_is_marked_with_notes_for_only_e1_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup_waiting();
        let notes = human_notes(r#"{"e1": "One."}"#);

        let error = test.write_err(|tx| mark(with_notes(&notes))(tx, &workspace, &session));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_waiting_is_marked_with_notes_naming_e3_too_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup_waiting();
        let notes = human_notes(r#"{"e1": "One.", "e2": "Two.", "e3": "Three."}"#);

        let error = test.write_err(|tx| mark(with_notes(&notes))(tx, &workspace, &session));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    mod when_waiting_is_marked_with_notes_for_exactly_e1_and_e2 {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace, session) = setup_waiting();
            let notes = human_notes(r#"{"e1": "One.", "e2": "Two."}"#);
            test.write(|tx| mark(with_notes(&notes))(tx, &workspace, &session));
            (test, workspace)
        }

        #[test]
        fn then_the_status_needs_the_human() {
            let (mut test, workspace) = act();
            let work = test.read(|tx| workflow::get(tx, &workspace, "work"));
            assert!(work.status("waiting").unwrap().needs_human);
        }

        #[test]
        fn then_each_entry_has_its_own_note() {
            let (mut test, workspace) = act();
            let notes = (
                note_of(&mut test, &workspace, "e1"),
                note_of(&mut test, &workspace, "e2"),
            );
            assert_eq!(notes, (Some(noted("One.")), Some(noted("Two."))));
        }

        #[test]
        fn then_each_entrys_new_version_carries_its_note() {
            let (mut test, workspace) = act();
            let view = test.read(|tx| entry::human_note(tx, &workspace, "e2", Some(2)));
            assert_eq!(view.human_note, Some(noted("Two.")));
        }
    }

    #[test]
    fn when_a_deleted_entry_is_in_waiting_then_marking_it_needs_no_note_for_that_entry() {
        let (mut test, workspace, session) = setup_waiting();
        mark_deleted(&mut test, 2);
        let notes = human_notes(r#"{"e1": "One."}"#);

        let work = test.write(|tx| mark(with_notes(&notes))(tx, &workspace, &session));

        assert!(work.status("waiting").unwrap().needs_human);
    }
}

mod given_entries_in_doing {
    use super::*;

    /// e1 and e2 in `work`/`doing`, and e3 in `check`/`doing`.
    fn setup_doing() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "one", "work", "doing");
        add_entry(&mut test, &session, "two", "work", "doing");
        add_entry(&mut test, &session, "three", "check", "doing");
        (test, workspace, session)
    }

    /// Runs a refused workflow change and returns its error with the
    /// statuses of e1 to e3 and the version count after it.
    fn refused(
        change: impl FnOnce(
            &rusqlite::Transaction<'_>,
            &Workspace,
            &Session,
        ) -> orcnotes_core::Result<()>,
    ) -> (Error, Vec<String>, i64) {
        let (mut test, workspace, session) = setup_doing();
        let error = test.write_err(|tx| change(tx, &workspace, &session));
        let statuses = ["e1", "e2", "e3"]
            .iter()
            .map(|id| state(&mut test, &workspace, id).0)
            .collect();
        (error, statuses, version_count(&mut test))
    }

    /// The statuses of e1 to e3 before any change, and the versions written.
    fn unchanged() -> (Vec<String>, i64) {
        (vec!["doing".into(), "doing".into(), "doing".into()], 3)
    }

    mod when_doing_is_merged_into_needs_human_without_notes {
        use super::*;

        fn act() -> (Error, Vec<String>, i64) {
            refused(|tx, workspace, session| {
                workflow::merge_status(
                    tx,
                    workspace,
                    session,
                    "work",
                    "doing",
                    "needs-human",
                    &reason(MOVE_REASON),
                )
                .map(|_| ())
            })
        }

        #[test]
        fn then_it_is_refused_as_human_note_required() {
            assert_eq!(act().0.code, ErrorCode::HumanNoteRequired);
        }

        #[test]
        fn then_nothing_moves_and_no_version_is_written() {
            let (_, statuses, versions) = act();
            assert_eq!((statuses, versions), unchanged());
        }
    }

    mod when_doing_is_removed_moving_its_entries_to_needs_human_without_notes {
        use super::*;

        fn act() -> (Error, Vec<String>, i64) {
            refused(|tx, workspace, session| {
                remove_status_moving(tx, workspace, session, "work", "doing", "needs-human")
                    .map(|_| ())
            })
        }

        #[test]
        fn then_it_is_refused_as_human_note_required() {
            assert_eq!(act().0.code, ErrorCode::HumanNoteRequired);
        }

        #[test]
        fn then_nothing_moves_and_no_version_is_written() {
            let (_, statuses, versions) = act();
            assert_eq!((statuses, versions), unchanged());
        }
    }

    mod when_its_entries_move_to_question_asked_without_notes {
        use super::*;

        fn act() -> (Error, Vec<String>, i64) {
            refused(|tx, workspace, session| {
                workflow::move_entries(
                    tx,
                    workspace,
                    session,
                    ("work", "doing"),
                    ("question", "asked"),
                    &reason(MOVE_REASON),
                )
                .map(|_| ())
            })
        }

        #[test]
        fn then_it_is_refused_as_human_note_required() {
            assert_eq!(act().0.code, ErrorCode::HumanNoteRequired);
        }

        #[test]
        fn then_nothing_moves_and_no_version_is_written() {
            let (_, statuses, versions) = act();
            assert_eq!((statuses, versions), unchanged());
        }
    }

    mod when_check_is_deleted_moving_its_entries_to_question_asked_without_notes {
        use super::*;

        fn act() -> (Error, Vec<String>, i64) {
            refused(|tx, workspace, session| {
                delete_moving(tx, workspace, session, "check", ("question", "asked")).map(|_| ())
            })
        }

        #[test]
        fn then_it_is_refused_as_human_note_required() {
            assert_eq!(act().0.code, ErrorCode::HumanNoteRequired);
        }

        #[test]
        fn then_nothing_moves_and_no_version_is_written() {
            let (_, statuses, versions) = act();
            assert_eq!((statuses, versions), unchanged());
        }
    }

    #[test]
    fn when_its_entries_move_to_question_asked_with_their_notes_then_each_has_its_note() {
        let (mut test, workspace, session) = setup_doing();
        let notes = human_notes(r#"{"e1": "One.", "e2": "Two."}"#);

        test.write(|tx| {
            workflow::move_entries_with(
                tx,
                &workspace,
                &session,
                ("work", "doing"),
                ("question", "asked"),
                with_notes(&notes),
            )
        });

        assert_eq!(note_of(&mut test, &workspace, "e2"), Some(noted("Two.")));
    }

    #[test]
    fn when_its_entries_move_to_waiting_with_notes_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup_doing();
        let notes = human_notes(r#"{"e1": "One."}"#);

        let error = test.write_err(|tx| {
            workflow::move_entries_with(
                tx,
                &workspace,
                &session,
                ("work", "doing"),
                ("work", "waiting"),
                with_notes(&notes),
            )
        });

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}

mod given_human_notes_text {
    use super::*;

    #[test]
    fn when_a_note_is_blank_then_it_is_refused_as_invalid_input() {
        let error = HumanNotes::parse(r#"{"e1": "  "}"#).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_it_is_an_empty_object_then_it_is_refused_as_invalid_input() {
        let error = HumanNotes::parse("{}").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_it_isnt_an_object_then_it_is_refused_as_invalid_input() {
        let error = HumanNotes::parse(r#"["e1"]"#).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_a_key_isnt_an_entry_id_then_it_is_refused_as_invalid_input() {
        let error = HumanNotes::parse(r#"{"one": "note"}"#).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    mod when_a_key_is_given_twice {
        use super::*;

        fn act() -> orcnotes_core::Error {
            HumanNotes::parse(r#"{"e1": "draft", "e1": "final"}"#).unwrap_err()
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_message_names_the_key() {
            assert!(act().message.contains("\"e1\""), "{}", act().message);
        }
    }
}
