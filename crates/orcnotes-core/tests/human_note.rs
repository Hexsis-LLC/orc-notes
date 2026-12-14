//! An entry's human note is a versioned field outside the snapshot: commands
//! write it, every version keeps it, only `entry::human_note` reads its
//! text, and the other views say only whether there is one (spec FR-045,
//! FR-046, FR-049).

mod support;

use orcnotes_core::entry::{self, ChangeNotes, EntryEdit, NewEntry, Since};
use orcnotes_core::fog;
use orcnotes_core::map::{self, MapScope};
use orcnotes_core::session::Session;
use orcnotes_core::types::HumanNote;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode};
use support::{TestWorkspace, add_entry, noted, reason, start_session};

/// Session s1 holding e1 in `work`/`doing`.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "ship", "work", "doing");
    (test, workspace, session)
}

fn note(summary: &str) -> HumanNote {
    support::human_note(summary)
}

/// e1's human note now, or at `version`.
fn note_of(
    test: &mut TestWorkspace,
    workspace: &Workspace,
    version: Option<i64>,
) -> Option<String> {
    test.read(|tx| entry::human_note(tx, workspace, "e1", version))
        .human_note
}

mod given_an_entry_without_a_human_note {
    use super::*;

    mod when_its_note_is_set_twice {
        use super::*;

        /// The note "first" (v2), then "second" (v3).
        fn act() -> (TestWorkspace, Workspace, Session) {
            let (mut test, workspace, session) = setup();
            for text in ["first", "second"] {
                test.write(|tx| entry::set_human_note(tx, &workspace, &session, "e1", &note(text)));
            }
            (test, workspace, session)
        }

        #[test]
        fn then_each_set_writes_a_version_whose_changed_fields_include_the_human_note() {
            let (mut test, workspace, _) = act();
            let history = test.read(|tx| entry::history(tx, &workspace, "e1"));
            let changed: Vec<Vec<String>> =
                history[1..].iter().map(|v| v.changed.clone()).collect();
            assert_eq!(changed, [vec!["human_note"], vec!["human_note"]]);
        }

        #[test]
        fn then_the_note_is_the_second() {
            let (mut test, workspace, _) = act();
            assert_eq!(note_of(&mut test, &workspace, None), Some(noted("second")));
        }

        #[test]
        fn then_the_first_notes_version_keeps_the_first() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                note_of(&mut test, &workspace, Some(2)),
                Some(noted("first"))
            );
        }

        #[test]
        fn then_setting_the_second_again_is_refused_as_no_change() {
            let (mut test, workspace, session) = act();
            let error = test.write_err(|tx| {
                entry::set_human_note(tx, &workspace, &session, "e1", &note("second"))
            });
            assert_eq!(error.code, ErrorCode::NoChange);
        }

        #[test]
        fn then_setting_the_second_again_writes_no_version() {
            let (mut test, workspace, session) = act();
            let _: Error = test.write_err(|tx| {
                entry::set_human_note(tx, &workspace, &session, "e1", &note("second"))
            });
            assert_eq!(test.read(|tx| entry::get(tx, &workspace, "e1")).version, 3);
        }
    }

    #[test]
    fn when_its_note_is_read_then_there_is_none() {
        let (mut test, workspace, _) = setup();

        assert_eq!(note_of(&mut test, &workspace, None), None);
    }

    #[test]
    fn when_it_is_read_then_it_has_no_human_note() {
        let (mut test, workspace, _) = setup();

        assert!(
            !test
                .read(|tx| entry::get(tx, &workspace, "e1"))
                .has_human_note
        );
    }

    #[test]
    fn when_a_version_it_doesnt_have_is_read_then_it_is_refused_as_version_not_found() {
        let (mut test, workspace, _) = setup();

        let error = test
            .test
            .store
            .read(|tx| entry::human_note(tx, &workspace, "e1", Some(9)))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::VersionNotFound);
    }

    #[test]
    fn when_it_moves_with_a_note_then_one_version_changes_its_status_and_note() {
        let (mut test, workspace, session) = setup();
        let written = note("please decide");

        test.write(|tx| {
            crate::support::set_status_with(
                tx,
                &workspace,
                &session,
                "e1",
                "waiting",
                ChangeNotes::human_note(&written),
            )
        });

        let history = test.read(|tx| entry::history(tx, &workspace, "e1"));
        assert_eq!(
            history.last().unwrap().changed,
            ["status", "status_group", "human_note"]
        );
    }

    #[test]
    fn when_its_body_and_note_are_edited_together_then_one_version_changes_both() {
        let (mut test, workspace, session) = setup();
        let edit = EntryEdit {
            body: Some("new body".into()),
            human_note: Some(note("context for a person")),
            ..Default::default()
        };

        test.write(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));

        let history = test.read(|tx| entry::history(tx, &workspace, "e1"));
        assert_eq!(history.last().unwrap().changed, ["body", "human_note"]);
    }
}

mod given_a_blank_note {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            HumanNote::new("  \n").unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }
}

mod given_an_entry_added_with_a_human_note {
    use super::*;

    fn setup_added() -> (TestWorkspace, Workspace) {
        let (mut test, workspace, session) = setup();
        let new = NewEntry {
            title: "ask".into(),
            workflow: "work".into(),
            status: "todo".into(),
            human_note: Some(note("SECRET-NOTE-TEXT")),
            next_step: Some(crate::support::next_step()),
            ..Default::default()
        };
        test.write(|tx| entry::add(tx, &workspace, &session, &new));
        (test, workspace)
    }

    #[test]
    fn then_its_first_version_keeps_the_note() {
        let (mut test, workspace) = setup_added();

        let view = test.read(|tx| entry::human_note(tx, &workspace, "e2", Some(1)));

        assert_eq!(view.human_note, Some(noted("SECRET-NOTE-TEXT")));
    }

    #[test]
    fn then_the_entry_list_says_it_has_a_human_note() {
        let (mut test, workspace) = setup_added();

        let listed = test.read(|tx| entry::list(tx, &workspace, &Default::default()));

        assert!(listed.iter().any(|e| e.id == "e2" && e.has_human_note));
    }

    #[test]
    fn then_its_history_says_its_version_has_a_human_note() {
        let (mut test, workspace) = setup_added();

        let history = test.read(|tx| entry::history(tx, &workspace, "e2"));

        assert!(history[0].has_human_note);
    }

    #[test]
    fn then_the_map_says_it_has_a_human_note() {
        let (mut test, workspace) = setup_added();

        let built = test.read(|tx| map::map(tx, &workspace, MapScope::Entry("e2")));

        assert!(built.entry.unwrap().has_human_note);
    }

    #[test]
    fn then_the_changes_say_it_has_a_human_note() {
        let (mut test, workspace) = setup_added();
        let since = Since::Time("2000-01-01T00:00:00.000Z".into());

        let changes = test.read(|tx| entry::changes_since(tx, &workspace, &since, None));

        assert!(changes.iter().any(|c| c.id == "e2" && c.has_human_note));
    }
}

mod given_an_entry_whose_note_changed_between_versions {
    use super::*;

    #[test]
    fn when_the_versions_are_compared_then_the_diff_says_the_note_changed() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| entry::set_human_note(tx, &workspace, &session, "e1", &note("a")));

        let diff = test.read(|tx| entry::diff(tx, &workspace, "e1", 1, Some(2)));

        assert!(diff.human_note_changed && diff.has_human_note);
    }
}

mod given_a_deleted_entry {
    use super::*;

    #[test]
    fn when_it_is_restored_with_a_note_then_it_has_the_note() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| crate::support::set_status(tx, &workspace, &session, "e1", "done"));
        test.write(|tx| entry::delete(tx, &workspace, &session, "e1", &support::reason("done")));
        let written = note("restored for a person");

        test.write(|tx| {
            entry::restore_with(
                tx,
                &workspace,
                &session,
                "e1",
                ChangeNotes {
                    reason: Some(&reason("still needed")),
                    human_note: Some(&written),
                    next_step: None,
                    park: orcnotes_core::park::ParkGiven::default(),
                },
            )
        });

        assert_eq!(
            note_of(&mut test, &workspace, None),
            Some(noted("restored for a person"))
        );
    }
}

mod given_a_fog_item {
    use super::*;

    #[test]
    fn when_it_is_promoted_with_a_note_then_the_new_entry_has_the_note() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| fog::add(tx, &workspace, &session, "which host?", None));
        let written = note("a person should pick");

        let promoted = test.write(|tx| {
            fog::promote_with(
                tx,
                &workspace,
                &session,
                "f1",
                "work",
                "todo",
                &crate::support::next_step(),
                Some(&written),
            )
        });

        assert!(promoted.has_human_note);
    }
}
