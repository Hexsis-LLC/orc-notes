//! A body is never set to empty or whitespace-only text: an empty body is
//! written only by clearing it, which the human-note guard also covers
//! (spec FR-030, FR-048, AC-038).

mod support;

use orcnotes_core::entry::{self, EntryEdit, NewEntry};
use orcnotes_core::session::Session;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode};
use support::{TestWorkspace, add_entry, add_entry_noted, human_note, start_session};

/// Session s1 holding e1 "Ship it" in `work`/`todo` with the body "Notes."
/// (version 2).
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "Ship it", "work", "todo");
    edit_e1(&mut test, &workspace, &session, body("Notes.")).unwrap();
    (test, workspace, session)
}

mod given_an_entry_with_a_body {
    use super::*;

    mod when_it_is_edited_with_a_whitespace_only_body {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = edit_e1(&mut test, &workspace, &session, body(" \n\t")).unwrap_err();
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().2.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_refusal_names_clear_body() {
            assert!(act().2.message.contains("--clear-body"));
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(e1(&mut test, &workspace).version, 2);
        }
    }

    #[test]
    fn when_it_is_edited_with_an_empty_body_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup();

        let error = edit_e1(&mut test, &workspace, &session, body("")).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_whitespace_only_text_is_appended_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup();
        let edit = EntryEdit {
            append: Some("  ".to_owned()),
            ..Default::default()
        };

        let error = edit_e1(&mut test, &workspace, &session, edit).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    mod when_its_body_is_cleared {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace, session) = setup();
            edit_e1(&mut test, &workspace, &session, clear()).unwrap();
            (test, workspace)
        }

        #[test]
        fn then_the_body_is_empty() {
            let (mut test, workspace) = act();
            assert_eq!(e1(&mut test, &workspace).body, "");
        }

        #[test]
        fn then_a_version_is_written() {
            let (mut test, workspace) = act();
            assert_eq!(e1(&mut test, &workspace).version, 3);
        }
    }

    #[test]
    fn when_its_body_is_cleared_and_replaced_at_once_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup();
        let edit = EntryEdit {
            body: Some("New.".to_owned()),
            clear_body: true,
            ..Default::default()
        };

        let error = edit_e1(&mut test, &workspace, &session, edit).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}

mod given_an_entry_with_an_empty_body {
    use super::*;

    #[test]
    fn when_its_body_is_cleared_then_it_is_refused_with_no_change() {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "Ship it", "work", "todo");

        let error = edit_e1(&mut test, &workspace, &session, clear()).unwrap_err();

        assert_eq!(error.code, ErrorCode::NoChange);
    }
}

mod given_an_entry_with_a_body_in_a_status_that_needs_the_human {
    use super::*;

    /// e1 in `work`/`needs-human` with the body "Notes." and a human note.
    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry_noted(
            &mut test,
            &session,
            "Ship it",
            "work",
            "needs-human",
            "Why.",
        );
        let edit = EntryEdit {
            body: Some("Notes.".to_owned()),
            human_note: Some(human_note("Why, still.")),
            ..Default::default()
        };
        edit_e1(&mut test, &workspace, &session, edit).unwrap();
        (test, workspace, session)
    }

    #[test]
    fn when_its_body_is_cleared_without_a_human_note_then_it_is_refused_as_human_note_required() {
        let (mut test, workspace, session) = setup();

        let error = edit_e1(&mut test, &workspace, &session, clear()).unwrap_err();

        assert_eq!(error.code, ErrorCode::HumanNoteRequired);
    }

    #[test]
    fn when_its_body_is_cleared_with_a_new_human_note_then_the_body_is_empty() {
        let (mut test, workspace, session) = setup();
        let edit = EntryEdit {
            clear_body: true,
            human_note: Some(human_note("Nothing left to read.")),
            ..Default::default()
        };

        edit_e1(&mut test, &workspace, &session, edit).unwrap();

        assert_eq!(e1(&mut test, &workspace).body, "");
    }
}

mod given_a_session {
    use super::*;

    #[test]
    fn when_an_entry_is_added_with_a_whitespace_only_body_then_it_is_refused_as_invalid_input() {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        let new = NewEntry {
            title: "Ship it".to_owned(),
            workflow: "work".to_owned(),
            status: "todo".to_owned(),
            body: Some("   ".to_owned()),
            next_step: Some(crate::support::next_step()),
            ..Default::default()
        };

        let error = test.write_err(|tx| entry::add(tx, &workspace, &session, &new));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}

fn body(text: &str) -> EntryEdit {
    EntryEdit {
        body: Some(text.to_owned()),
        ..Default::default()
    }
}

fn clear() -> EntryEdit {
    EntryEdit {
        clear_body: true,
        ..Default::default()
    }
}

/// Runs `edit` on e1 in its own transaction.
fn edit_e1(
    test: &mut TestWorkspace,
    workspace: &Workspace,
    session: &Session,
    edit: EntryEdit,
) -> orcnotes_core::Result<entry::Entry> {
    test.test
        .store
        .write(|tx| entry::edit(tx, workspace, session, "e1", &edit))
}

fn e1(test: &mut TestWorkspace, workspace: &Workspace) -> entry::Entry {
    test.read(|tx| entry::get(tx, workspace, "e1"))
}
