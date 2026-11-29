//! A write whose subject is a live unfinished entry with no next step, such
//! as one from before schema version 5, is refused with
//! `NEXT_STEP_REQUIRED`, unless the same command sets its next step or
//! finishes it (spec FR-012, AC-012).

mod support;

use ornotes_core::entry::{self, ChangeNotes, Entry, EntryEdit};
use ornotes_core::link::{self, LinkKind};
use ornotes_core::session::Session;
use ornotes_core::workspace::Workspace;
use ornotes_core::{Error, ErrorCode, fog, log, workflow};
use support::{
    TestWorkspace, add_entry, human_note, insert_entry, reason, set_status_because, start_session,
};

/// Session s1 holding e1 "migrated" in `work`/`doing` with no next step, as
/// a database migrated to version 5 holds it, and e2 "other" in
/// `work`/`doing` with a next step, related to e1; the link left each at
/// version 2.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    test.write(|tx| insert_entry(tx, &workspace, &session, "work", "doing", "migrated"));
    add_entry(&mut test, &session, "other", "work", "doing");
    test.write(|tx| link::link(tx, &workspace, &session, "e2", LinkKind::RelatedTo, "e1"));
    (test, workspace, session)
}

mod given_an_unfinished_entry_with_no_next_step {
    use super::*;

    mod when_its_title_is_edited {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let edit = EntryEdit {
                title: Some("renamed".to_owned()),
                ..Default::default()
            };
            let error = test.write_err(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(act().2.code, ErrorCode::NextStepRequired);
        }

        #[test]
        fn then_the_advice_gives_the_entry_next_command() {
            let message = act().2.message;
            assert!(
                message.contains(
                    "`ornotes entry next e1 --next-step <text> --next-by <owner> --session s1`"
                ),
                "{message}"
            );
        }

        #[test]
        fn then_the_details_name_the_entry() {
            let details = act().2.details.unwrap();
            assert_eq!(details["entries"][0]["id"], "e1");
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").version, 2);
        }
    }

    #[test]
    fn when_its_title_is_edited_with_a_next_step_then_it_is_changed() {
        let (mut test, workspace, session) = setup();
        let edit = EntryEdit {
            title: Some("renamed".to_owned()),
            next_step: Some(support::next_step()),
            ..Default::default()
        };

        let edited = test.write(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));

        assert_eq!(edited.title, "renamed");
    }

    #[test]
    fn when_it_is_given_a_next_step_with_entry_next_then_it_has_one() {
        let (mut test, workspace, session) = setup();

        let changed = test.write(|tx| {
            entry::set_next_step(tx, &workspace, &session, "e1", &support::next_step())
        });

        assert_eq!(changed.next_step.as_deref(), Some(support::NEXT_STEP));
    }

    #[test]
    fn when_its_title_is_edited_after_entry_next_then_it_is_changed() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            entry::set_next_step(tx, &workspace, &session, "e1", &support::next_step())
        });
        let edit = EntryEdit {
            title: Some("renamed".to_owned()),
            ..Default::default()
        };

        let edited = test.write(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));

        assert_eq!(edited.title, "renamed");
    }

    #[test]
    fn when_it_moves_to_an_unfinished_status_with_a_next_step_then_it_moves() {
        let (mut test, workspace, session) = setup();
        let next = support::next_step();

        let moved = test.write(|tx| {
            entry::set_status_with(
                tx,
                &workspace,
                &session,
                "e1",
                "waiting",
                ChangeNotes::next_step(&next),
            )
        });

        assert_eq!(moved.status, "waiting");
    }

    #[test]
    fn when_it_finishes_then_it_is_finished() {
        let (mut test, workspace, session) = setup();

        let done = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));

        assert_eq!(done.status, "done");
    }

    mod when_it_is_touched {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                entry::touch(tx, &workspace, &session, "e1", &reason("still going"))
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(act().2.code, ErrorCode::NextStepRequired);
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").version, 2);
        }
    }

    mod when_its_human_note_is_set {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let note = human_note("For you.");
            let error =
                test.write_err(|tx| entry::set_human_note(tx, &workspace, &session, "e1", &note));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(act().2.code, ErrorCode::NextStepRequired);
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").version, 2);
        }
    }

    mod when_it_is_linked_to_another_entry {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                link::link(tx, &workspace, &session, "e1", LinkKind::BlockedBy, "e2")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(act().2.code, ErrorCode::NextStepRequired);
        }

        #[test]
        fn then_the_other_entry_gets_no_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e2").version, 2);
        }
    }

    mod when_it_is_unlinked {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                link::unlink(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    LinkKind::RelatedTo,
                    Some("e2"),
                    &reason("unrelated"),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(act().2.code, ErrorCode::NextStepRequired);
        }

        #[test]
        fn then_the_link_stays() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").related_to, vec!["e2"]);
        }
    }

    mod when_it_moves_to_another_session {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            start_session(&mut test, "s2");
            let error = test.write_err(|tx| {
                entry::move_to_session(tx, &workspace, &session, "e1", "s2", &reason("hand over"))
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(act().2.code, ErrorCode::NextStepRequired);
        }

        #[test]
        fn then_it_stays_in_its_session() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").session, "s1");
        }
    }

    mod when_a_fog_item_is_added_on_it {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error =
                test.write_err(|tx| fog::add(tx, &workspace, &session, "Which API?", Some("e1")));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(act().2.code, ErrorCode::NextStepRequired);
        }

        #[test]
        fn then_no_fog_item_is_added() {
            let (mut test, workspace, _) = act();
            assert!(
                test.read(|tx| fog::list(tx, &workspace, None, None))
                    .is_empty()
            );
        }
    }

    mod when_a_log_line_names_it {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                log::add(
                    tx,
                    &workspace,
                    &session,
                    "Talked about it.",
                    &["e1".to_owned()],
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(act().2.code, ErrorCode::NextStepRequired);
        }

        #[test]
        fn then_no_log_line_is_written() {
            let (mut test, _, _) = act();
            assert!(log_lines(&mut test).is_empty());
        }
    }

    #[test]
    fn when_a_log_line_names_only_another_entry_then_it_is_written() {
        let (mut test, workspace, session) = setup();

        let line =
            test.write(|tx| log::add(tx, &workspace, &session, "About e2.", &["e2".to_owned()]));

        assert_eq!(line.entries, vec!["e2"]);
    }
}

mod given_two_unfinished_entries_with_no_next_step {
    use super::*;

    #[test]
    fn when_a_log_line_names_both_then_the_details_name_each() {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        test.write(|tx| insert_entry(tx, &workspace, &session, "work", "doing", "one"));
        test.write(|tx| insert_entry(tx, &workspace, &session, "work", "doing", "two"));

        let error = test.write_err(|tx| {
            log::add(
                tx,
                &workspace,
                &session,
                "Both.",
                &["e1".to_owned(), "e2".to_owned()],
            )
        });

        let details = error.details.unwrap();
        let ids: Vec<&str> = details["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, vec!["e1", "e2"]);
    }
}

mod given_a_finished_entry_with_no_next_step {
    use super::*;

    #[test]
    fn when_a_log_line_names_it_then_it_is_written() {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        test.write(|tx| insert_entry(tx, &workspace, &session, "work", "done", "finished"));

        let line =
            test.write(|tx| log::add(tx, &workspace, &session, "It shipped.", &["e1".to_owned()]));

        assert_eq!(line.entries, vec!["e1"]);
    }
}

mod given_an_entry_a_workflow_level_change_reopened {
    use super::*;

    /// s1 holding e1 "ship", finished in `work`/`done`, then moved back to
    /// `doing` by `workflow move-entries`, which gives it no next step.
    fn setup_reopened() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "ship", "work", "doing");
        test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));
        test.write(|tx| {
            workflow::move_entries(
                tx,
                &workspace,
                &session,
                ("work", "done"),
                ("work", "doing"),
                &reason("reopening"),
            )
        });
        (test, workspace, session)
    }

    #[test]
    fn when_it_is_touched_then_it_is_refused_as_next_step_required() {
        let (mut test, workspace, session) = setup_reopened();

        let error =
            test.write_err(|tx| entry::touch(tx, &workspace, &session, "e1", &reason("going")));

        assert_eq!(error.code, ErrorCode::NextStepRequired);
    }

    #[test]
    fn when_it_is_reopened_again_along_a_transition_then_the_move_gives_it_a_next_step() {
        let (mut test, workspace, session) = setup_reopened();
        test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));

        let reopened = test
            .write(|tx| set_status_because(tx, &workspace, &session, "e1", "doing", "more to do"));

        assert_eq!(reopened.next_step.as_deref(), Some(support::NEXT_STEP));
    }
}

/// Entry `id` as it is now.
fn get(test: &mut TestWorkspace, workspace: &Workspace, id: &str) -> Entry {
    test.read(|tx| entry::get(tx, workspace, id))
}

/// The texts of every log line in the database.
fn log_lines(test: &mut TestWorkspace) -> Vec<String> {
    test.read(|tx| {
        let mut stmt = tx.prepare("SELECT text FROM log_lines")?;
        let texts = stmt
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(texts)
    })
}
