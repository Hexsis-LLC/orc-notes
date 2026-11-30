//! A change that would change nothing is refused with `NO_CHANGE` in the
//! core, before any version or event is written (spec FR-029, AC-037).

mod support;

use orcnotes_core::entry::{self, ChangeNotes, EntryEdit};
use orcnotes_core::instruction::{self, Cadence, Layer};
use orcnotes_core::session::Session;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{ErrorCode, fog};
use support::{TestWorkspace, add_entry, human_note, reason, start_session};

/// Session s1 holding e1 "Ship it" in `work`/`todo` with the body "Notes."
/// and the human note "For you." (version 2), and the fog item f1 "Which
/// API?" on e1.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "Ship it", "work", "todo");
    test.write(|tx| {
        entry::edit(
            tx,
            &workspace,
            &session,
            "e1",
            &EntryEdit {
                body: Some("Notes.".to_owned()),
                human_note: Some(human_note("For you.")),
                ..Default::default()
            },
        )
    });
    test.write(|tx| fog::add(tx, &workspace, &session, "Which API?", Some("e1")));
    (test, workspace, session)
}

mod given_an_entry_and_a_fog_item {
    use super::*;

    mod when_the_entry_is_edited_with_its_own_title_body_and_human_note {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, ErrorCode) {
            let (mut test, workspace, session) = setup();
            let edit = EntryEdit {
                title: Some("Ship it".to_owned()),
                body: Some("Notes.".to_owned()),
                human_note: Some(human_note("For you.")),
                ..Default::default()
            };
            let error = test.write_err(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));
            (test, workspace, error.code)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2, ErrorCode::NoChange);
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(version(&mut test, &workspace), 2);
        }
    }

    mod when_the_entry_moves_to_its_own_status_with_a_new_human_note {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, orcnotes_core::Error) {
            let (mut test, workspace, session) = setup();
            let note = human_note("Changed.");
            let error = test.write_err(|tx| {
                crate::support::set_status_with(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    "todo",
                    ChangeNotes::human_note(&note),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2.code, ErrorCode::NoChange);
        }

        #[test]
        fn then_the_refusal_names_the_command_that_rewrites_the_human_note() {
            assert!(act().2.message.contains("orcnotes entry human-note set e1"));
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(version(&mut test, &workspace), 2);
        }
    }

    mod when_the_entry_moves_to_its_own_workflow_and_status {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, ErrorCode) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                crate::support::set_workflow(tx, &workspace, &session, "e1", "work", "todo")
            });
            (test, workspace, error.code)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2, ErrorCode::NoChange);
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(version(&mut test, &workspace), 2);
        }
    }

    mod when_the_entry_moves_to_its_own_session {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, ErrorCode) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                entry::move_to_session(tx, &workspace, &session, "e1", "s1", &reason("x"))
            });
            (test, workspace, error.code)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2, ErrorCode::NoChange);
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(version(&mut test, &workspace), 2);
        }

        #[test]
        fn then_its_fog_item_records_no_event() {
            let (mut test, workspace, _) = act();
            assert_eq!(fog_events(&mut test, &workspace), 1);
        }
    }

    mod when_the_fog_item_is_retitled_with_its_own_title {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, ErrorCode) {
            let (mut test, workspace, session) = setup();
            let error =
                test.write_err(|tx| fog::edit(tx, &workspace, &session, "Which API?", "f1"));
            (test, workspace, error.code)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2, ErrorCode::NoChange);
        }

        #[test]
        fn then_it_records_no_event() {
            let (mut test, workspace, _) = act();
            assert_eq!(fog_events(&mut test, &workspace), 1);
        }
    }

    mod when_the_fog_item_moves_to_its_own_session_and_entry {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, ErrorCode) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                fog::move_to(
                    tx,
                    &workspace,
                    &session,
                    "f1",
                    "s1",
                    Some("e1"),
                    &reason("x"),
                )
            });
            (test, workspace, error.code)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2, ErrorCode::NoChange);
        }

        #[test]
        fn then_it_records_no_event() {
            let (mut test, workspace, _) = act();
            assert_eq!(fog_events(&mut test, &workspace), 1);
        }
    }
}

mod given_a_workspace_instruction {
    use super::*;

    /// The workspace instruction "Check the map." at every:5, and its ID.
    fn setup() -> (TestWorkspace, Workspace, String) {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        let added = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Workspace,
                None,
                Some(&workspace),
                Cadence::Every(5),
                "Check the map.",
                None,
            )
        });
        (test, workspace, added.id)
    }

    mod when_it_is_edited_with_its_own_text_and_cadence {
        use super::*;

        fn act() -> (TestWorkspace, String, ErrorCode) {
            let (mut test, workspace, id) = setup();
            let error = test.write_err(|tx| {
                instruction::edit(
                    tx,
                    &id,
                    Some(&workspace),
                    Some("Check the map."),
                    Some(Cadence::Every(5)),
                    None,
                )
            });
            (test, id, error.code)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2, ErrorCode::NoChange);
        }

        #[test]
        fn then_it_records_no_event() {
            let (mut test, id, _) = act();
            assert_eq!(instruction_events(&mut test, &id), 1);
        }
    }

    #[test]
    fn when_it_is_edited_with_its_own_text_padded_then_it_is_refused_with_no_change() {
        let (mut test, workspace, id) = setup();

        let error = test.write_err(|tx| {
            instruction::edit(
                tx,
                &id,
                Some(&workspace),
                Some(" Check the map. "),
                None,
                None,
            )
        });

        assert_eq!(error.code, ErrorCode::NoChange);
    }
}

/// e1's latest version.
fn version(test: &mut TestWorkspace, workspace: &Workspace) -> i64 {
    test.read(|tx| entry::get(tx, workspace, "e1")).version
}

/// How many events f1 has.
fn fog_events(test: &mut TestWorkspace, workspace: &Workspace) -> usize {
    test.read(|tx| fog::history(tx, workspace, "f1")).len()
}

/// How many events the instruction `id` has.
fn instruction_events(test: &mut TestWorkspace, id: &str) -> i64 {
    let row = instruction::parse_id(id).unwrap();
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT COUNT(*) FROM instruction_events WHERE instruction_id = ?1",
            [row],
            |r| r.get(0),
        )?)
    })
}
