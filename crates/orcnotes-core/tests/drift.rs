//! An entry the session log has named `drift_after` times (3 by default)
//! since its next step last changed is drifting, and every write whose
//! subject it is is refused with `ENTRY_DRIFTING` until the same command
//! changes its next step or finishes it (spec FR-014, FR-015, FR-017,
//! FR-043, AC-014 to AC-018).

mod support;

use orcnotes_core::entry::{self, ChangeNotes, Entry, EntryEdit, ListFilter};
use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::map::{self, MapScope};
use orcnotes_core::session::Session;
use orcnotes_core::types::{StalenessRule, UserSaid};
use orcnotes_core::workflow::{self, StatusChange};
use orcnotes_core::workspace::{self, SettingsChange, Threshold, ThresholdChange, Workspace};
use orcnotes_core::{Error, ErrorCode, clock, fog, log, session_work, staleness};
use support::{
    TestWorkspace, add_entry, human_note, insert_entry, reason, set_status, start_session,
};

/// Session s1 holding e1 "ship" and e2 "other", each in `work`/`doing` with
/// the next step "Carry on.", with e2 related to e1.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "ship", "work", "doing");
    add_entry(&mut test, &session, "other", "work", "doing");
    test.write(|tx| link::link(tx, &workspace, &session, "e2", LinkKind::RelatedTo, "e1"));
    (test, workspace, session)
}

/// [`setup`] with three log lines naming e1, which makes it drift at the
/// default threshold.
fn setup_drifting() -> (TestWorkspace, Workspace, Session) {
    let (mut test, workspace, session) = setup();
    name_in_log(&mut test, &session, "e1", 3);
    (test, workspace, session)
}

mod given_an_entry_the_log_named_twice_since_its_next_step_changed {
    use super::*;

    fn setup_twice() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        name_in_log(&mut test, &session, "e1", 2);
        (test, workspace, session)
    }

    #[test]
    fn then_it_is_not_drifting() {
        let (mut test, workspace, _) = setup_twice();
        assert!(!get(&mut test, &workspace, "e1").drifting);
    }

    #[test]
    fn when_a_third_line_names_it_then_the_line_is_written() {
        let (mut test, workspace, session) = setup_twice();

        let line = test.write(|tx| log::add(tx, &workspace, &session, "Third.", &ids(&["e1"])));

        assert_eq!(line.entries, vec!["e1"]);
    }

    // A workflow-level change that moves entries keeps each one's drift
    // count (spec AC-011).
    #[test]
    fn when_the_workflow_moves_its_entries_to_another_status_then_its_drift_count_stays_2() {
        let (mut test, workspace, session) = setup_twice();

        test.write(|tx| {
            workflow::move_entries(
                tx,
                &workspace,
                &session,
                ("work", "doing"),
                ("work", "waiting"),
                &reason("reshaping"),
            )
        });

        assert_eq!(get(&mut test, &workspace, "e1").drift_count, 2);
    }
}

mod given_an_entry_the_log_named_three_times_since_its_next_step_changed {
    use super::*;

    #[test]
    fn then_it_is_drifting() {
        let (mut test, workspace, _) = setup_drifting();
        assert!(get(&mut test, &workspace, "e1").drifting);
    }

    #[test]
    fn then_its_drift_count_is_3() {
        let (mut test, workspace, _) = setup_drifting();
        assert_eq!(get(&mut test, &workspace, "e1").drift_count, 3);
    }

    #[test]
    fn then_the_entry_list_marks_it_drifting() {
        let (mut test, workspace, _) = setup_drifting();

        let listed = test.read(|tx| entry::list(tx, &workspace, &ListFilter::default()));

        let e1 = listed.iter().find(|summary| summary.id == "e1").unwrap();
        assert!(e1.drifting);
    }

    #[test]
    fn then_the_entry_list_leaves_the_other_entry_not_drifting() {
        let (mut test, workspace, _) = setup_drifting();

        let listed = test.read(|tx| entry::list(tx, &workspace, &ListFilter::default()));

        let e2 = listed.iter().find(|summary| summary.id == "e2").unwrap();
        assert!(!e2.drifting);
    }

    #[test]
    fn then_the_map_marks_it_drifting() {
        let (mut test, workspace, _) = setup_drifting();

        let drawn = test.read(|tx| map::map(tx, &workspace, MapScope::Entry("e1")));

        assert!(drawn.entry.unwrap().drifting);
    }

    #[test]
    fn then_the_changes_since_mark_it_drifting() {
        let (mut test, workspace, _) = setup_drifting();

        let changes = test.read(|tx| {
            let since = entry::parse_since("1d")?;
            entry::changes_since(tx, &workspace, &since, None)
        });

        let e1 = changes.iter().find(|change| change.id == "e1").unwrap();
        assert!(e1.drifting);
    }

    mod when_its_title_is_edited {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_drifting();
            let edit = EntryEdit {
                title: Some("renamed".to_owned()),
                ..Default::default()
            };
            let error = test.write_err(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().2.code, ErrorCode::EntryDrifting);
        }

        #[test]
        fn then_the_advice_gives_the_entry_next_command() {
            let message = act().2.message;
            assert!(
                message.contains(
                    "`orcnotes entry next e1 --next-step <text> --next-by <owner> --session s1`"
                ),
                "{message}"
            );
        }

        #[test]
        fn then_the_details_list_the_three_lines() {
            let details = act().2.details.unwrap();
            let texts: Vec<&str> = details["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|line| line["text"].as_str().unwrap())
                .collect();
            assert_eq!(texts, vec!["About e1, 1.", "About e1, 2.", "About e1, 3."]);
        }

        #[test]
        fn then_the_details_give_the_drift_count() {
            assert_eq!(act().2.details.unwrap()["drift_count"], 3);
        }

        #[test]
        fn then_the_details_give_the_threshold() {
            assert_eq!(act().2.details.unwrap()["threshold"], 3);
        }

        #[test]
        fn then_the_details_give_the_next_step() {
            assert_eq!(act().2.details.unwrap()["next_step"], support::NEXT_STEP);
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").version, 2);
        }
    }

    mod when_a_log_line_names_it {
        use super::*;

        fn act() -> (TestWorkspace, Error) {
            let (mut test, workspace, session) = setup_drifting();
            let error =
                test.write_err(|tx| log::add(tx, &workspace, &session, "Again.", &ids(&["e1"])));
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().1.code, ErrorCode::EntryDrifting);
        }

        #[test]
        fn then_no_log_line_is_written() {
            let (mut test, _) = act();
            assert_eq!(log_line_count(&mut test), 3);
        }
    }

    mod when_it_is_touched {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_drifting();
            let error = test.write_err(|tx| {
                entry::touch(tx, &workspace, &session, "e1", &reason("still going"))
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().2.code, ErrorCode::EntryDrifting);
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").version, 2);
        }
    }

    mod when_a_fog_item_is_added_on_it {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_drifting();
            let error =
                test.write_err(|tx| fog::add(tx, &workspace, &session, "Which API?", Some("e1")));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().2.code, ErrorCode::EntryDrifting);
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

    mod when_a_fog_item_moves_onto_it {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_drifting();
            test.write(|tx| fog::add(tx, &workspace, &session, "Which API?", None));
            let error = test.write_err(|tx| {
                fog::move_to(
                    tx,
                    &workspace,
                    &session,
                    "f1",
                    "s1",
                    Some("e1"),
                    &reason("it belongs to e1"),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().2.code, ErrorCode::EntryDrifting);
        }

        #[test]
        fn then_the_fog_item_stays_at_the_top_level() {
            let (mut test, workspace, _) = act();
            assert_eq!(test.read(|tx| fog::get(tx, &workspace, "f1")).entry, None);
        }
    }

    mod when_its_human_note_is_set {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_drifting();
            let note = human_note("For you.");
            let error =
                test.write_err(|tx| entry::set_human_note(tx, &workspace, &session, "e1", &note));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().2.code, ErrorCode::EntryDrifting);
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
            let (mut test, workspace, session) = setup_drifting();
            let error = test.write_err(|tx| {
                link::link(tx, &workspace, &session, "e1", LinkKind::BlockedBy, "e2")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().2.code, ErrorCode::EntryDrifting);
        }

        #[test]
        fn then_the_other_entry_gets_no_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e2").version, 2);
        }
    }

    mod when_its_parent_is_replaced {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            add_entry(&mut test, &session, "parent", "work", "doing");
            add_entry(&mut test, &session, "new parent", "work", "doing");
            test.write(|tx| link::link(tx, &workspace, &session, "e1", LinkKind::PartOf, "e3"));
            name_in_log(&mut test, &session, "e1", 3);
            let error = test.write_err(|tx| {
                link::replace_parent(tx, &workspace, &session, "e1", "e4", &reason("regroup"))
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().2.code, ErrorCode::EntryDrifting);
        }

        #[test]
        fn then_its_parent_stays() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                get(&mut test, &workspace, "e1").parent.as_deref(),
                Some("e3")
            );
        }
    }

    mod when_it_is_unlinked {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_drifting();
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
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().2.code, ErrorCode::EntryDrifting);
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
            let (mut test, workspace, session) = setup_drifting();
            start_session(&mut test, "s2");
            let error = test.write_err(|tx| {
                entry::move_to_session(tx, &workspace, &session, "e1", "s2", &reason("hand over"))
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().2.code, ErrorCode::EntryDrifting);
        }

        #[test]
        fn then_it_stays_in_its_session() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").session, "s1");
        }
    }

    #[test]
    fn when_another_session_takes_it_over_then_the_advice_names_its_own_session() {
        let (mut test, workspace, _) = setup_drifting();
        let s2 = start_session(&mut test, "s2");

        let error = test.write_err(|tx| {
            entry::move_to_session(tx, &workspace, &s2, "e1", "s2", &reason("take over"))
        });

        assert!(error.message.contains("--session s1`"), "{}", error.message);
    }

    #[test]
    fn when_its_title_is_edited_with_the_next_step_it_has_then_it_is_refused_as_entry_drifting() {
        let (mut test, workspace, session) = setup_drifting();
        let edit = EntryEdit {
            title: Some("renamed".to_owned()),
            next_step: Some(support::next_step()),
            ..Default::default()
        };

        let error = test.write_err(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));

        assert_eq!(error.code, ErrorCode::EntryDrifting);
    }

    #[test]
    fn when_a_log_line_names_only_another_entry_then_it_is_written() {
        let (mut test, workspace, session) = setup_drifting();

        let line = test.write(|tx| log::add(tx, &workspace, &session, "About e2.", &ids(&["e2"])));

        assert_eq!(line.entries, vec!["e2"]);
    }

    mod when_its_next_step_changes_with_entry_next {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Session) {
            let (mut test, workspace, session) = setup_drifting();
            test.write(|tx| {
                entry::set_next_step(tx, &workspace, &session, "e1", &next_step("Ship it."))
            });
            (test, workspace, session)
        }

        #[test]
        fn then_it_is_no_longer_drifting() {
            let (mut test, workspace, _) = act();
            assert!(!get(&mut test, &workspace, "e1").drifting);
        }

        #[test]
        fn then_its_title_can_be_edited() {
            let (mut test, workspace, session) = act();
            let edit = EntryEdit {
                title: Some("renamed".to_owned()),
                ..Default::default()
            };

            let edited = test.write(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));

            assert_eq!(edited.title, "renamed");
        }

        #[test]
        fn then_two_more_lines_naming_it_leave_it_not_drifting() {
            let (mut test, workspace, session) = act();

            name_in_log(&mut test, &session, "e1", 2);

            assert!(!get(&mut test, &workspace, "e1").drifting);
        }
    }

    mod when_its_title_is_edited_with_a_new_next_step {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Entry) {
            let (mut test, workspace, session) = setup_drifting();
            let edit = EntryEdit {
                title: Some("renamed".to_owned()),
                next_step: Some(next_step("Ship it.")),
                ..Default::default()
            };
            let edited = test.write(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));
            (test, workspace, edited)
        }

        #[test]
        fn then_the_title_changes() {
            assert_eq!(act().2.title, "renamed");
        }

        #[test]
        fn then_it_is_no_longer_drifting() {
            assert!(!act().2.drifting);
        }
    }

    #[test]
    fn when_it_moves_to_an_unfinished_status_with_a_next_step_then_it_is_no_longer_drifting() {
        let (mut test, workspace, session) = setup_drifting();
        let next = next_step("Wait for review.");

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

        assert!(!moved.drifting);
    }

    #[test]
    fn when_it_finishes_then_it_is_finished() {
        let (mut test, workspace, session) = setup_drifting();

        let done = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));

        assert_eq!(done.status, "done");
    }

    mod when_it_moves_to_an_unfinished_status_with_the_next_step_it_has {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_drifting();
            let same = support::next_step();
            let error = test.write_err(|tx| {
                entry::set_status_with(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    "waiting",
                    ChangeNotes::next_step(&same),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().2.code, ErrorCode::EntryDrifting);
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").version, 2);
        }

        #[test]
        fn then_it_stays_in_its_status() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").status, "doing");
        }

        #[test]
        fn then_the_refusal_says_a_new_next_step_goes_through() {
            let message = act().2.message;
            assert!(
                message.contains("A change that gives a new `--next-step`"),
                "{message}"
            );
        }
    }

    mod when_it_moves_to_another_workflow_with_the_next_step_it_has {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_drifting();
            let same = support::next_step();
            let error = test.write_err(|tx| {
                entry::set_workflow_with(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    "check",
                    "doing",
                    ChangeNotes::next_step(&same),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().2.code, ErrorCode::EntryDrifting);
        }

        #[test]
        fn then_it_stays_in_its_workflow() {
            let (mut test, workspace, _) = act();
            assert_eq!(get(&mut test, &workspace, "e1").workflow, "work");
        }
    }

    mod when_it_is_restored_with_the_next_step_it_has {
        use super::*;

        /// [`setup_drifting`] with e1 marked deleted in the tables while it
        /// keeps its unfinished status and next step, which no command
        /// leaves, so a restore that repeats the pair meets its drift.
        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_drifting();
            test.write(|tx| {
                tx.execute(
                    "UPDATE entries SET deleted_at = ?1 WHERE number = 1",
                    [clock::now()],
                )?;
                Ok(())
            });
            let same = support::next_step();
            let why = reason("back");
            let error = test.write_err(|tx| {
                entry::restore_with(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    ChangeNotes::reason(&why).with_next_step(&same),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().2.code, ErrorCode::EntryDrifting);
        }

        #[test]
        fn then_it_stays_deleted() {
            let (mut test, workspace, _) = act();
            assert!(get(&mut test, &workspace, "e1").deleted);
        }
    }

    #[test]
    fn when_it_moves_to_another_workflow_with_a_new_next_step_then_it_is_no_longer_drifting() {
        let (mut test, workspace, session) = setup_drifting();
        let next = next_step("Check it.");

        let moved = test.write(|tx| {
            entry::set_workflow_with(
                tx,
                &workspace,
                &session,
                "e1",
                "check",
                "doing",
                ChangeNotes::next_step(&next),
            )
        });

        assert!(!moved.drifting);
    }
}

mod given_an_entry_whose_next_step_changed_before_a_log_line_named_it {
    use super::*;

    /// [`setup`] with e1's next step dated a day ago and one log line naming
    /// it since, so a rewrite of the next step would move both its date and
    /// its log mark.
    fn setup_named_once() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET next_step_changed_at = ?1 WHERE number = 1",
                [clock::seconds_ago(86_400)],
            )?;
            Ok(())
        });
        name_in_log(&mut test, &session, "e1", 1);
        (test, workspace, session)
    }

    mod when_it_moves_to_an_unfinished_status_with_the_next_step_it_has {
        use super::*;

        /// Returns e1's `next_step_changed_at` and `next_step_log_mark`
        /// before and after the move.
        fn act() -> (Marks, Marks) {
            let (mut test, workspace, session) = setup_named_once();
            let before = next_step_marks(&mut test);
            let same = support::next_step();
            test.write(|tx| {
                entry::set_status_with(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    "waiting",
                    ChangeNotes::next_step(&same),
                )
            });
            (before, next_step_marks(&mut test))
        }

        #[test]
        fn then_its_next_step_changed_at_stays() {
            let (before, after) = act();
            assert_eq!(after.0, before.0);
        }

        #[test]
        fn then_its_next_step_log_mark_stays() {
            let (before, after) = act();
            assert_eq!(after.1, before.1);
        }
    }
}

mod given_two_drifting_entries {
    use super::*;

    fn act() -> Error {
        let (mut test, workspace, session) = setup_drifting();
        name_in_log(&mut test, &session, "e2", 3);
        test.write_err(|tx| log::add(tx, &workspace, &session, "Both.", &ids(&["e1", "e2"])))
    }

    #[test]
    fn when_a_log_line_names_both_then_the_details_list_each() {
        let details = act().details.unwrap();
        let listed: Vec<&str> = details["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect();
        assert_eq!(listed, vec!["e1", "e2"]);
    }
}

mod given_drift_after_set_to_5 {
    use super::*;

    /// [`setup`] with the workspace's drift after set to 5 and three lines
    /// naming e1.
    fn setup_five() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            let change = SettingsChange {
                idle_after: None,
                thresholds: vec![ThresholdChange::new(Threshold::DriftAfter, Some(5))],
                user_said: Some(UserSaid::new("let entries drift for five lines").unwrap()),
            };
            workspace::set_settings(tx, &workspace, &session, &change)
        });
        name_in_log(&mut test, &session, "e1", 3);
        (test, workspace, session)
    }

    #[test]
    fn then_an_entry_three_lines_named_is_not_drifting() {
        let (mut test, workspace, _) = setup_five();
        assert!(!get(&mut test, &workspace, "e1").drifting);
    }

    #[test]
    fn when_two_more_lines_name_it_then_it_is_drifting() {
        let (mut test, workspace, session) = setup_five();

        name_in_log(&mut test, &session, "e1", 2);

        assert!(get(&mut test, &workspace, "e1").drifting);
    }
}

mod given_a_drifting_entry_that_is_also_overdue {
    use super::*;

    /// [`setup_drifting`] with `doing` checked within 1d, e1 last checked
    /// two days ago, and the start instructions of s1 acknowledged, so it
    /// can make session writes.
    fn setup_overdue() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup_drifting();
        ack_pending(&mut test, &session);
        test.write(|tx| {
            let change = StatusChange {
                check_within: Some(StalenessRule::from_secs(86_400)?),
                ..Default::default()
            };
            workflow::set_status(tx, &workspace, &session, "work", "doing", change)
        });
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET checked_at = ?1 WHERE number = 1",
                [clock::seconds_ago(2 * 86_400)],
            )?;
            Ok(())
        });
        (test, workspace, session)
    }

    mod when_entry_next_runs_on_it_as_a_session_write {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace, session) = setup_overdue();
            test.write(|tx| {
                session_work::session_write(
                    tx,
                    &workspace,
                    &session,
                    &orcnotes_core::session_work::WriteOptions::resolving("e1"),
                    || entry::set_next_step(tx, &workspace, &session, "e1", &next_step("Ship it.")),
                )
            });
            (test, workspace)
        }

        #[test]
        fn then_it_is_no_longer_drifting() {
            let (mut test, workspace) = act();
            assert!(!get(&mut test, &workspace, "e1").drifting);
        }

        #[test]
        fn then_it_is_no_longer_overdue() {
            let (mut test, workspace) = act();
            let overdue =
                test.read(|tx| staleness::list_overdue(tx, &workspace, &ListFilter::default()));
            assert!(overdue.is_empty());
        }
    }
}

mod given_a_finished_entry_the_log_named_three_times {
    use super::*;

    fn setup_finished() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| set_status(tx, &workspace, &session, "e1", "done"));
        name_in_log(&mut test, &session, "e1", 3);
        (test, workspace, session)
    }

    #[test]
    fn then_it_is_not_drifting() {
        let (mut test, workspace, _) = setup_finished();
        assert!(!get(&mut test, &workspace, "e1").drifting);
    }

    #[test]
    fn when_a_fourth_line_names_it_then_the_line_is_written() {
        let (mut test, workspace, session) = setup_finished();

        let line = test.write(|tx| log::add(tx, &workspace, &session, "Fourth.", &ids(&["e1"])));

        assert_eq!(line.entries, vec!["e1"]);
    }

    #[test]
    fn when_it_is_deleted_then_it_is_not_drifting() {
        let (mut test, workspace, session) = setup_finished();

        let deleted =
            test.write(|tx| entry::delete(tx, &workspace, &session, "e1", &reason("shipped")));

        assert!(!deleted.drifting);
    }
}

mod given_an_unfinished_entry_with_no_next_step_the_log_named_three_times {
    use super::*;

    /// Session s1 holding e1 "migrated" in `work`/`doing` with no next step,
    /// as a database migrated to version 5 holds it, and three log lines
    /// naming it, written to the tables as data from before version 5 was.
    fn setup_migrated() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        let row = test.write(|tx| insert_entry(tx, &workspace, &session, "work", "doing", "x"));
        test.write(|tx| {
            for n in 1..=3 {
                tx.execute(
                    "INSERT INTO log_lines (session_id, text, written_at) VALUES (?1, ?2, 'now')",
                    rusqlite::params![session.id, format!("Line {n}.")],
                )?;
                tx.execute(
                    "INSERT INTO log_line_entries (log_line_id, entry_id) VALUES (?1, ?2)",
                    rusqlite::params![tx.last_insert_rowid(), row],
                )?;
            }
            Ok(())
        });
        (test, workspace, session)
    }

    #[test]
    fn then_it_is_not_drifting() {
        let (mut test, workspace, _) = setup_migrated();
        assert!(!get(&mut test, &workspace, "e1").drifting);
    }

    #[test]
    fn when_a_fog_item_moves_onto_it_then_it_is_refused_as_next_step_required() {
        let (mut test, workspace, session) = setup_migrated();
        test.write(|tx| fog::add(tx, &workspace, &session, "Which API?", None));

        let error = test.write_err(|tx| {
            fog::move_to(
                tx,
                &workspace,
                &session,
                "f1",
                "s1",
                Some("e1"),
                &reason("it belongs to e1"),
            )
        });

        assert_eq!(error.code, ErrorCode::NextStepRequired);
    }

    #[test]
    fn when_it_is_touched_then_it_is_refused_as_next_step_required() {
        let (mut test, workspace, session) = setup_migrated();

        let error =
            test.write_err(|tx| entry::touch(tx, &workspace, &session, "e1", &reason("going")));

        assert_eq!(error.code, ErrorCode::NextStepRequired);
    }
}

/// Writes `count` log lines in `session` naming `id`, each "About <id>,
/// <n>.".
fn name_in_log(test: &mut TestWorkspace, session: &Session, id: &str, count: usize) {
    let workspace = test.workspace.clone();
    let before = log_line_count(test);
    for n in 1..=count {
        let text = format!("About {id}, {}.", before + n);
        test.write(|tx| log::add(tx, &workspace, session, &text, &ids(&[id])));
    }
}

/// Acknowledges every instruction pending in `session`.
fn ack_pending(test: &mut TestWorkspace, session: &Session) {
    let workspace = test.workspace.clone();
    test.write(|tx| {
        for pending in orcnotes_core::instruction::pending(tx, session)? {
            orcnotes_core::instruction::ack(
                tx,
                &workspace,
                session,
                &pending.instruction.id,
                None,
            )?;
        }
        Ok(())
    });
}

/// The entry IDs `names` as owned strings, as `log::add` takes them.
fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// A next step `text` taken by the agent.
fn next_step(text: &str) -> orcnotes_core::next_step::NextStep {
    orcnotes_core::next_step::NextStep::new(text, "agent").unwrap()
}

/// Entry `id` as it is now.
fn get(test: &mut TestWorkspace, workspace: &Workspace, id: &str) -> Entry {
    test.read(|tx| entry::get(tx, workspace, id))
}

/// An entry's `next_step_changed_at` and `next_step_log_mark`.
type Marks = (Option<String>, Option<i64>);

/// Entry e1's `next_step_changed_at` and `next_step_log_mark`.
fn next_step_marks(test: &mut TestWorkspace) -> Marks {
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT next_step_changed_at, next_step_log_mark FROM entries WHERE number = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    })
}

/// How many log lines the database holds.
fn log_line_count(test: &mut TestWorkspace) -> usize {
    test.read(|tx| {
        let count: i64 = tx.query_row("SELECT COUNT(*) FROM log_lines", [], |r| r.get(0))?;
        Ok(count as usize)
    })
}
