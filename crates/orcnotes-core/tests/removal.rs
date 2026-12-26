//! Removing deleted work for good (prune-old-work FR-013, FR-017, AC-009):
//! a deleted entry or session goes after 14 days, leaving a row that says
//! nothing, and what stays reads as before.
//!
//! Every text of the entries that go holds the word `zebra`, every text of
//! the session that goes the word `giraffe`, and no text that stays either,
//! so a search of every table finds any that was missed.

mod support;

use orcnotes_core::entry::{self, ListFilter, Since};
use orcnotes_core::instruction::{self, Layer};
use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::removal::{self, Removed};
use orcnotes_core::session::{self, Session};
use orcnotes_core::space;
use orcnotes_core::sync::settings::Files;
use orcnotes_core::{
    Error, ErrorCode, Result, checkpoint, clock, fog, log, overview, retro, session_work,
};
use rusqlite::Connection;
use rusqlite::types::Value;
use serde_json::json;
use support::{
    TestWorkspace, ack_all, add_done_entry, add_entry, human_note, reason, set_status,
    set_status_because, start_session, times_in_files, words,
};

const DAY: i64 = 86_400;

mod given_an_entry_deleted_just_under_14_days_ago {
    use super::*;

    fn setup() -> Work {
        let mut work = Work::new();
        work.delete_entries(14 * DAY - 60);
        work
    }

    #[test]
    fn then_nothing_is_due() {
        assert!(!setup().test.read(removal::is_due));
    }

    #[test]
    fn when_what_is_due_is_removed_then_it_can_still_be_restored() {
        let mut work = setup();
        work.remove();

        let restored = work.restore(GOES);

        assert_eq!(restored.unwrap().title, "zebra one");
    }
}

mod given_a_machine_on_no_sync_service_and_an_entry_due {
    use super::*;

    fn setup() -> Work {
        let mut work = Work::new();
        work.delete_entries(14 * DAY);
        work
    }

    #[test]
    fn when_it_looks_for_the_first_time_then_the_entry_is_removed() {
        let mut work = setup();
        work.remove_daily();
        assert_eq!(work.entry(GOES).unwrap_err().code, ErrorCode::EntryRemoved);
    }

    #[test]
    fn when_it_removes_the_entry_then_its_files_hold_none_of_its_words() {
        let mut work = setup();
        work.remove_daily();
        assert_eq!(times_in_files(work.test.test.dir.path(), "zebra"), 0);
    }

    #[test]
    fn when_it_was_once_connected_as_a_machine_removed_since_then_neither_does_its_outbox() {
        let mut work = setup();
        work.sql(
            "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
             VALUES ('op-1', 'mac-id', 1, 'w', 'entry.add',
                     '{\"op\":\"op-1\",\"machine\":\"mac-id\",\"machine_seq\":1,\"workspace\":\"w\",\"schema\":16,\"kind\":\"entry.add\",\"body\":{\"title\":\"zebra one\"}}', 't')",
        );
        work.remove_daily();
        assert_eq!(times_in_files(work.test.test.dir.path(), "zebra"), 0);
    }

    #[test]
    fn when_it_looked_a_minute_less_than_a_day_ago_then_the_entry_stays() {
        let mut work = setup();
        work.looked(DAY - 60);
        assert_eq!(work.remove_daily(), Removed::default());
    }

    #[test]
    fn when_it_looked_a_day_ago_then_the_entry_is_removed() {
        let mut work = setup();
        work.looked(DAY);
        assert_eq!(work.remove_daily().entries, 3);
    }

    /// One that ended between the removal and the clearing of its space.
    #[test]
    fn when_it_was_killed_before_the_space_was_cleared_then_its_next_look_clears_it() {
        let mut work = setup();
        work.remove();
        work.looked(DAY);
        work.remove_daily();
        assert_eq!(times_in_files(work.test.test.dir.path(), "zebra"), 0);
    }

    #[test]
    fn when_it_was_connected_since_then_the_entry_waits_for_a_round() {
        let mut work = setup();
        work.sync_settings(json!({ "connection": connection() }));
        assert_eq!(work.remove_daily(), Removed::default());
    }

    #[test]
    fn when_its_sync_is_paused_then_the_entry_waits_for_a_round() {
        let mut work = setup();
        work.sync_settings(json!({ "last_disconnect": {
            "at": "2026-01-01T00:00:00.000Z", "reason": "away",
            "service_url": "https://sync.example", "machine_name": "mac",
            "paused": connection(),
        } }));
        assert_eq!(work.remove_daily(), Removed::default());
    }

    /// What `sync.json` holds of a connected machine.
    fn connection() -> serde_json::Value {
        let machine = json!({"id": "mac-id", "name": "mac", "slot": 1});
        json!({
            "service": {"url": "https://sync.example", "id": "service-a"},
            "machine": machine, "machines": [machine],
            "connected_at": "2026-01-01T00:00:00.000Z",
        })
    }
}

mod given_a_removal {
    use super::*;

    fn act() -> Work {
        let mut work = Work::new();
        work.delete_entries(14 * DAY);
        work.delete_lane(14 * DAY);
        work.remove();
        work
    }

    #[test]
    fn when_the_space_is_cleared_then_the_files_hold_none_of_its_words() {
        let work = act();
        space::clear(&work.test.test.store).unwrap();
        let dir = work.test.test.dir.path();
        assert_eq!(
            (times_in_files(dir, "zebra"), times_in_files(dir, "giraffe")),
            (0, 0)
        );
    }

    #[test]
    fn when_the_space_is_cleared_then_nothing_is_owed() {
        let mut work = act();
        space::clear(&work.test.test.store).unwrap();
        assert_eq!(work.owed(), 0);
    }

    #[test]
    fn when_another_process_still_reads_then_the_clearing_stays_owed() {
        let mut work = act();
        let reader = Connection::open(work.test.test.store.path()).unwrap();
        reader
            .execute_batch("BEGIN; SELECT COUNT(*) FROM entries;")
            .unwrap();

        let cleared = space::clear(&work.test.test.store).unwrap();

        assert_eq!((cleared, work.owed()), (false, 1));
    }

    #[test]
    fn when_another_process_writes_then_the_clearing_stays_owed() {
        let mut work = act();
        let writer = Connection::open(work.test.test.store.path()).unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();

        space::clear(&work.test.test.store).unwrap_err();

        writer.execute_batch("ROLLBACK").unwrap();
        assert_eq!(work.owed(), 1);
    }

    #[test]
    fn then_the_schema_is_as_it_was() {
        let mut work = Work::new();
        work.delete_entries(14 * DAY);
        let schema =
            "SELECT GROUP_CONCAT(name) FROM (SELECT name FROM sqlite_schema ORDER BY name)";
        let read = |work: &mut Work| -> String {
            work.test
                .read(|tx| Ok(tx.query_row(schema, [], |row| row.get(0))?))
        };
        let before = read(&mut work);

        work.remove();

        assert_eq!(read(&mut work), before);
    }
}

mod given_an_entry_due_and_restored_before_the_removal_runs {
    use super::*;

    fn setup() -> Work {
        let mut work = Work::new();
        work.delete_entries(15 * DAY);
        work.restore(GOES).unwrap();
        work
    }

    #[test]
    fn when_what_is_due_is_removed_then_it_stays() {
        let mut work = setup();
        work.remove();
        assert_eq!(work.entry(GOES).unwrap().title, "zebra one");
    }

    #[test]
    fn when_it_is_deleted_again_then_its_14_days_start_again() {
        let mut work = setup();
        let (workspace, stays) = (work.test.workspace.clone(), work.stays.clone());
        work.test
            .write(|tx| entry::delete(tx, &workspace, &stays, GOES, &reason("zebra again")));

        work.remove();

        assert!(work.entry(GOES).unwrap().deleted);
    }
}

mod given_entries_deleted_14_days_ago {
    use super::*;

    fn setup() -> Work {
        let mut work = Work::new();
        work.delete_entries(14 * DAY);
        work
    }

    #[test]
    fn then_they_are_due() {
        assert!(setup().test.read(removal::is_due));
    }

    #[test]
    fn then_every_column_of_an_entry_and_a_version_has_a_place() {
        let mut work = setup();
        work.fill_columns();
        let empty: Vec<String> = ["entries", "entry_versions"]
            .iter()
            .flat_map(|table| cleared(&mut work, table))
            .filter(|(_, value)| is_empty(value))
            .map(|(column, _)| column)
            .collect();

        assert!(
            empty.is_empty(),
            "`fill_columns` leaves {empty:?} empty: place each new column there, or among the kept ones"
        );
    }

    mod when_they_are_removed {
        use super::*;

        fn act() -> (Work, Removed) {
            let mut work = setup();
            let removed = work.remove();
            (work, removed)
        }

        #[test]
        fn then_the_removal_counts_them() {
            assert_eq!(act().1.entries, 3);
        }

        #[test]
        fn then_no_table_holds_their_words() {
            let (mut work, _) = act();
            assert_eq!(work.holding("zebra"), Vec::<String>::new());
        }

        #[test]
        fn then_nothing_is_due() {
            assert!(!act().0.test.read(removal::is_due));
        }

        #[test]
        fn then_showing_one_says_when_it_was_deleted_and_that_it_is_gone() {
            let (mut work, _) = act();
            let deleted_at = clock::seconds_ago(14 * DAY);
            let error = work.entry(GOES).unwrap_err();

            assert_eq!(
                (error.code, error.message),
                (
                    ErrorCode::EntryRemoved,
                    format!(
                        "{GOES} was deleted on {} and has been removed for good",
                        clock::date(&deleted_at)
                    )
                )
            );
        }

        #[test]
        fn then_its_history_is_refused_as_removed() {
            let (mut work, _) = act();
            let workspace = work.test.workspace.clone();
            let error = work.err(|tx| entry::history(tx, &workspace, GOES));
            assert_eq!(error.code, ErrorCode::EntryRemoved);
        }

        #[test]
        fn then_restoring_one_is_refused_as_removed() {
            assert_eq!(
                act().0.restore(GOES).unwrap_err().code,
                ErrorCode::EntryRemoved
            );
        }

        #[test]
        fn then_linking_to_one_is_refused_as_removed() {
            let (mut work, _) = act();
            let (workspace, stays) = (work.test.workspace.clone(), work.stays.clone());
            let error = work.err(|tx| {
                link::link(
                    tx,
                    &workspace,
                    &stays,
                    STAYS,
                    LinkKind::RelatedTo,
                    ALSO_GOES,
                )
            });
            assert_eq!(error.code, ErrorCode::EntryRemoved);
        }

        #[test]
        fn then_an_entry_that_stays_still_names_the_one_that_blocked_it() {
            assert_eq!(act().0.entry(STAYS).unwrap().blocked_by, vec![GOES]);
        }

        #[test]
        fn then_an_entry_that_stays_can_be_unlinked_from_one() {
            let (mut work, _) = act();
            let (workspace, stays) = (work.test.workspace.clone(), work.stays.clone());
            let unlinked = work.test.write(|tx| {
                link::unlink(
                    tx,
                    &workspace,
                    &stays,
                    STAYS,
                    LinkKind::BlockedBy,
                    Some(GOES),
                    &reason("it's gone"),
                )
            });
            assert!(unlinked.blocked_by.is_empty());
        }

        #[test]
        fn then_the_list_of_deleted_entries_leaves_them_out() {
            let (mut work, _) = act();
            assert_eq!(
                work.list(ListFilter {
                    deleted: true,
                    ..Default::default()
                }),
                Vec::<String>::new()
            );
        }

        #[test]
        fn then_the_changes_since_before_leave_them_out() {
            let (mut work, _) = act();
            let workspace = work.test.workspace.clone();
            let since = Since::Time(clock::seconds_ago(30 * DAY));
            let changes = work
                .test
                .read(|tx| entry::changes_since(tx, &workspace, &since, None));
            assert!(changes.iter().all(|change| !ALL_GO.contains(&&*change.id)));
        }

        #[test]
        fn then_the_changes_count_them_as_removed() {
            let (mut work, _) = act();
            assert_eq!(work.removed_since(60), 3);
        }

        #[test]
        fn then_the_activity_leaves_them_out() {
            let (mut work, _) = act();
            let workspace = work.test.workspace.clone();
            let page = work
                .test
                .read(|tx| overview::activity(tx, &workspace, None, None));
            assert!(
                page.items
                    .iter()
                    .all(|item| !ALL_GO.contains(&&*item.entry))
            );
        }

        #[test]
        fn then_the_sessions_recent_versions_leave_them_out() {
            let (mut work, _) = act();
            let (workspace, stays) = (work.test.workspace.clone(), work.stays.clone());
            let summary = work
                .test
                .read(|tx| session_work::summary(tx, &workspace, &stays));
            assert!(summary.recent.iter().all(|version| version.entry == STAYS));
        }

        #[test]
        fn then_the_sessions_retro_leaves_them_out() {
            let (mut work, _) = act();
            let (workspace, stays) = (work.test.workspace.clone(), work.stays.clone());
            let since = clock::seconds_ago(30 * DAY);
            let report = work
                .test
                .read(|tx| retro::report(tx, &workspace, &stays, Some(since)));
            let report = serde_json::to_string(&report).unwrap();
            assert!(!report.contains(removal::TITLE), "{report}");
        }

        #[test]
        fn then_the_sessions_log_lines_still_name_them() {
            let (mut work, _) = act();
            let workspace = work.test.workspace.clone();
            let page = work
                .test
                .read(|tx| log::list(tx, &workspace, &Default::default()));
            assert!(
                page.log_lines
                    .iter()
                    .any(|line| line.text == "the first one is out" && line.entries == vec![GOES])
            );
        }
    }

    #[test]
    fn when_they_are_removed_then_only_what_a_row_needs_is_left_of_one() {
        let mut work = setup();
        work.fill_columns();
        work.remove();

        let left: Vec<(String, Value)> = ["entries", "entry_versions"]
            .iter()
            .flat_map(|table| cleared(&mut work, table))
            .filter(|(_, value)| !is_empty(value))
            .collect();

        assert_eq!(left, Vec::new());
    }

    #[test]
    fn when_they_are_removed_then_an_entry_that_stays_reads_as_before() {
        let mut work = setup();
        let before = work.reads();

        work.remove();

        assert_eq!(work.reads(), before);
    }

    #[test]
    fn when_they_are_removed_then_a_checkpoint_that_stays_names_a_blocker_without_its_title() {
        let mut work = setup();
        work.remove();
        let stays = work.stays.clone();

        let texts: Vec<String> = work
            .test
            .read(|tx| checkpoint::for_session(tx, &stays))
            .checkpoint
            .unwrap()
            .items
            .into_iter()
            .map(|item| item.text)
            .collect();

        assert!(
            texts
                .iter()
                .any(|text| text.contains("e2 (removed) finished")),
            "{texts:?}"
        );
    }

    #[test]
    fn when_a_status_they_have_is_renamed_after_then_none_reads_as_removed_again() {
        let mut work = setup();
        work.remove();
        work.sql(&format!(
            "UPDATE entries SET updated_at = '{0}' WHERE title = '(removed)';
             UPDATE entry_versions SET applied_at = '{0}' WHERE changed = '[\"removed\"]'",
            clock::seconds_ago(3 * DAY)
        ));
        let (workspace, stays) = (work.test.workspace.clone(), work.stays.clone());

        work.test.write(|tx| {
            orcnotes_core::workflow::rename_status(
                tx, &workspace, &stays, "work", "done", "shipped",
            )
        });

        assert_eq!(work.removed_since(DAY), 0);
    }

    #[test]
    fn when_they_are_removed_then_one_still_tells_when_it_finished() {
        let mut work = setup();
        let finished = clock::seconds_ago(20 * DAY);
        work.sql(&format!(
            "UPDATE entry_versions SET written_at = '{finished}'
              WHERE entry_id = (SELECT id FROM entries WHERE number = 2)
                AND changed LIKE '%\"status\"%'"
        ));

        work.remove();

        assert_eq!(
            work.count(&format!(
                "SELECT written_at = '{finished}' FROM entry_versions
                  WHERE entry_id = (SELECT id FROM entries WHERE number = 2)"
            )),
            1
        );
    }

    #[test]
    fn when_another_removal_runs_then_it_removes_nothing() {
        let mut work = setup();
        work.remove();

        assert_eq!(work.remove(), Removed::default());
    }
}

mod given_an_entry_linked_to_one_removed_before {
    use super::*;

    /// `ALSO_GOES` is related to `GOES`, and only `GOES` has gone.
    fn setup() -> Work {
        let mut work = Work::new();
        work.delete_entries(14 * DAY);
        work.sql(&format!(
            "UPDATE entries SET deleted_at = '{}' WHERE title = 'zebra two'",
            clock::seconds_ago(DAY)
        ));
        work.remove();
        work.sql(&format!(
            "UPDATE entries SET deleted_at = '{}' WHERE title = 'zebra two'",
            clock::seconds_ago(15 * DAY)
        ));
        work
    }

    #[test]
    fn when_it_goes_too_then_the_link_goes() {
        let mut work = setup();
        work.remove();
        assert_eq!(
            work.count("SELECT COUNT(*) FROM links WHERE kind = 'related_to'"),
            0
        );
    }

    #[test]
    fn when_it_goes_too_then_a_change_to_the_workflow_writes_no_version_of_either() {
        let mut work = setup();
        work.remove();
        let session = work.stays.id;

        let written = work.test.write(|tx| {
            let workflow =
                tx.query_row("SELECT id FROM workflows WHERE name = 'work'", [], |r| {
                    r.get(0)
                })?;
            orcnotes_core::version::sweep_workflow(tx, workflow, session)
        });

        assert_eq!(written, 0);
    }
}

mod given_a_session_deleted_just_under_14_days_ago {
    use super::*;

    #[test]
    fn when_what_is_due_is_removed_then_it_can_still_be_restored() {
        let mut work = Work::new();
        work.delete_lane(14 * DAY - 60);
        work.remove();

        let workspace = work.test.workspace.clone();
        let restored = work
            .test
            .write(|tx| session::restore(tx, &workspace, LANE, None, &reason("back")));

        assert_eq!(restored.name, LANE);
    }
}

mod given_a_session_deleted_14_days_ago {
    use super::*;

    fn setup() -> Work {
        let mut work = Work::new();
        work.delete_lane(14 * DAY);
        work
    }

    #[test]
    fn then_it_is_due() {
        assert!(setup().test.read(removal::is_due));
    }

    #[test]
    fn when_it_is_removed_then_an_entry_that_stays_reads_as_before() {
        let mut work = setup();
        let before = work.reads();

        work.remove();

        assert_eq!(work.reads(), before);
    }

    mod when_it_is_removed {
        use super::*;

        fn act() -> (Work, Removed) {
            let mut work = setup();
            let removed = work.remove();
            (work, removed)
        }

        #[test]
        fn then_the_removal_counts_it_and_its_entry() {
            let removed = act().1;
            assert_eq!((removed.sessions, removed.entries), (1, 1));
        }

        #[test]
        fn then_no_table_holds_its_words() {
            let (mut work, _) = act();
            assert_eq!(work.holding("giraffe"), Vec::<String>::new());
        }

        #[test]
        fn then_its_entry_is_refused_as_removed() {
            assert_eq!(
                act().0.entry(IN_LANE).unwrap_err().code,
                ErrorCode::EntryRemoved
            );
        }

        #[test]
        fn then_its_name_reads_as_one_that_never_existed() {
            let (mut work, _) = act();
            let workspace = work.test.workspace.clone();
            let error = work.err(|tx| session::find(tx, &workspace, LANE));
            assert_eq!(
                (error.code, error.message.contains("restore")),
                (ErrorCode::SessionNotFound, false)
            );
        }

        #[test]
        fn then_the_name_it_left_reads_as_one_that_never_existed() {
            let (mut work, _) = act();
            let workspace = work.test.workspace.clone();
            let error = work.err(|tx| session::find(tx, &workspace, removal::TITLE));
            assert!(!error.message.contains("restore"), "{}", error.message);
        }

        #[test]
        fn then_the_name_it_left_cant_be_restored() {
            let (mut work, _) = act();
            let workspace = work.test.workspace.clone();
            let error = work
                .err(|tx| session::restore(tx, &workspace, removal::TITLE, None, &reason("back")));
            assert_eq!(error.code, ErrorCode::SessionNotFound);
        }

        #[test]
        fn then_a_new_session_can_have_its_name() {
            let (mut work, _) = act();
            let workspace = work.test.workspace.clone();
            let started = work
                .test
                .write(|tx| session::start(tx, &workspace, LANE, "claude-code"));
            assert_eq!(started.name, LANE);
        }

        #[test]
        fn then_the_changes_say_nothing_about_it() {
            let (mut work, _) = act();
            let workspace = work.test.workspace.clone();
            let after = clock::seconds_ago(30 * DAY);
            let events = work
                .test
                .read(|tx| session::events_after(tx, &workspace, &after, None));
            assert!(events.iter().all(|event| event.session == "stays"));
        }
    }

    #[test]
    fn when_two_are_removed_then_a_third_can_be_too() {
        let mut work = setup();
        work.remove();
        for name in ["giraffe-second", "giraffe-third"] {
            let lane = start_session(&mut work.test, name);
            work.delete_session(&lane.name, 14 * DAY);
        }

        assert_eq!(work.remove().sessions, 2);
    }
}

/// No list shows a removed entry, but its status still needs one to go to.
mod given_a_workflow_whose_only_entry_was_removed {
    use super::*;
    use orcnotes_core::workflow;

    fn setup() -> Work {
        let mut work = Work::new();
        let (workspace, stays) = (work.test.workspace.clone(), work.stays.clone());
        let entry = add_done_entry(&mut work.test, &stays, "Look again", "check");
        work.test
            .write(|tx| entry::delete(tx, &workspace, &stays, &entry.id, &reason("Old")));
        work.sql(&format!(
            "UPDATE entries SET deleted_at = '{}' WHERE title = 'Look again'",
            clock::seconds_ago(14 * DAY)
        ));
        assert_eq!(work.remove().entries, 1);
        work
    }

    fn delete_workflow(work: &mut Work) -> String {
        let (workspace, stays) = (work.test.workspace.clone(), work.stays.clone());
        work.test
            .write_err(|tx| workflow::delete(tx, &workspace, &stays, "check", None))
            .message
    }

    #[test]
    fn when_the_workflow_is_deleted_without_a_target_then_the_refusal_says_the_entry_was_removed() {
        assert_eq!(
            delete_workflow(&mut setup()),
            "the workflow 'check' has 1 entry, removed for good; \
             give --move-to <workflow>:<status> for it"
        );
    }

    #[test]
    fn when_its_status_is_removed_without_a_target_then_the_refusal_says_the_entry_was_removed() {
        let mut work = setup();
        let (workspace, stays) = (work.test.workspace.clone(), work.stays.clone());
        let refused = work
            .test
            .write_err(|tx| workflow::remove_status(tx, &workspace, &stays, "check", "done", None));
        assert_eq!(
            refused.message,
            "the status 'done' has 1 entry, removed for good; give --move-to <status> for it"
        );
    }

    #[test]
    fn when_the_workflow_is_deleted_with_two_more_entries_then_the_refusal_counts_the_removed_one()
    {
        let mut work = setup();
        let stays = work.stays.clone();
        for title in ["Look", "Look twice"] {
            add_entry(&mut work.test, &stays, title, "check", "doing");
        }
        assert_eq!(
            delete_workflow(&mut work),
            "the workflow 'check' has 3 entries, 1 of them removed for good; \
             give --move-to <workflow>:<status> for them"
        );
    }
}

/// What stays can name the session that goes.
mod given_records_that_stay_naming_a_session_deleted_14_days_ago {
    use super::*;

    /// Removes the session once `named` has written what names it, and gives
    /// every cell that still holds its name, but for the history of an entry
    /// that moved out of it, which keeps it.
    fn left(named: impl FnOnce(&mut Work)) -> Vec<String> {
        let mut work = Work::new();
        named(&mut work);
        work.delete_lane(14 * DAY);
        work.remove();
        let mut held = work.holding("giraffe");
        held.retain(|cell| !cell.starts_with("entry_versions."));
        held
    }

    /// An entry added in the lane and moved out of it, with its open fog.
    fn moved_out(work: &mut Work) {
        let workspace = work.test.workspace.clone();
        let lane = work.test.read(|tx| session::find(tx, &workspace, LANE));
        let moved = add_entry(&mut work.test, &lane, "Moves out", "work", "doing");
        work.test.write(|tx| {
            fog::add(tx, &workspace, &lane, "Which port?", Some(&moved.id))?;
            entry::move_to_session(tx, &workspace, &lane, &moved.id, "stays", &reason("theirs"))
        });
    }

    #[test]
    fn when_it_is_removed_then_the_open_fog_of_an_entry_moved_out_of_it_doesnt_name_it() {
        assert_eq!(left(moved_out), Vec::<String>::new());
    }

    #[test]
    fn when_it_is_removed_then_a_global_instructions_history_doesnt_name_it() {
        let left = left(|work| instruction_removed(work, Layer::Global));
        assert_eq!(left, Vec::<String>::new());
    }

    #[test]
    fn when_it_is_removed_then_a_workspaces_instructions_history_doesnt_name_it() {
        let left = left(|work| instruction_removed(work, Layer::Workspace));
        assert_eq!(left, Vec::<String>::new());
    }

    /// The refusal log keeps a name as it was typed.
    #[test]
    fn when_it_is_removed_then_a_refusal_that_named_it_in_another_case_goes() {
        assert_eq!(left(refused_in_another_case), Vec::<String>::new());
    }

    #[test]
    fn when_it_is_removed_then_a_refusal_outside_any_workspace_that_named_it_goes() {
        assert_eq!(left(refused_outside), Vec::<String>::new());
    }
}

/// A refusal outside any workspace can be of either one.
#[test]
fn given_a_live_session_of_another_workspace_with_a_deleted_ones_name_when_that_one_is_removed_then_a_refusal_outside_any_workspace_stays()
 {
    let mut work = Work::new();
    work.delete_lane(14 * DAY);
    work.sql(&format!(
        "INSERT INTO workspaces (name, created_at) VALUES ('other', '2026-01-01');
         INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at)
         SELECT MAX(id), '{LANE}', 'codex', '2026-01-01', '2026-01-01' FROM workspaces"
    ));
    refused_outside(&mut work);

    assert_eq!(work.remove().sessions, 1);

    let refusals = "SELECT COUNT(*) FROM refusals WHERE session = 'giraffe-LANE'";
    assert_eq!(work.count(refusals), 1);
}

/// Only an older database holds the two: `session start` refuses a deleted
/// session's name since.
mod given_a_live_session_with_the_name_of_one_deleted_14_days_ago {
    use super::*;

    /// Removes the deleted one once `named` has written what names the live
    /// one, and gives what `sql` then reads.
    fn left(named: impl FnOnce(&mut Work), sql: &str) -> Vec<String> {
        let mut work = Work::new();
        work.delete_lane(14 * DAY);
        let live = start_session(&mut work.test, "live");
        ack_all(&mut work.test, "live");
        work.sql(&format!(
            "UPDATE sessions SET name = '{LANE}' WHERE id = {}",
            live.id
        ));
        named(&mut work);
        assert_eq!(work.remove().sessions, 1);
        work.test.read(|tx| {
            let mut stmt = tx.prepare(sql)?;
            let rows = stmt.query_map([], |row| row.get(0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    #[test]
    fn when_the_deleted_one_is_removed_then_fog_moved_out_of_the_live_one_still_names_it() {
        let named = left(
            |work| {
                let workspace = work.test.workspace.clone();
                let live = work.test.read(|tx| session::find(tx, &workspace, LANE));
                work.test.write(|tx| {
                    let added = fog::add(tx, &workspace, &live, "Which port?", None)?;
                    let why = reason("theirs");
                    fog::move_to(tx, &workspace, &live, &added.id, "stays", None, &why)
                });
            },
            "SELECT json_extract(details, '$.from.session') FROM fog_events WHERE kind = 'moved'",
        );
        assert_eq!(named, [LANE]);
    }

    #[test]
    fn when_the_deleted_one_is_removed_then_an_instruction_pending_in_the_live_one_still_names_it()
    {
        let named = left(
            |work| instruction_removed(work, Layer::Workspace),
            "SELECT value FROM instruction_events, json_each(details, '$.sessions')
              WHERE kind = 'removed'",
        );
        assert_eq!(named, [LANE, "stays"]);
    }

    /// As the live one's name was typed.
    #[test]
    fn when_the_deleted_one_is_removed_then_the_refusals_of_the_live_one_stay() {
        let refusals = "SELECT session FROM refusals WHERE session = 'giraffe-LANE'";
        assert_eq!(left(refused_in_another_case, refusals), ["giraffe-LANE"]);
    }
}

mod given_an_entry_removed_and_changed_by_its_workflow_before_its_session_was_deleted {
    use super::*;

    fn act() -> (Work, Removed) {
        let mut work = Work::new();
        work.sql(&format!(
            "UPDATE entries SET deleted_at = '{}' WHERE number = 5",
            clock::seconds_ago(14 * DAY)
        ));
        work.remove();
        let (workspace, stays) = (work.test.workspace.clone(), work.stays.clone());
        work.test.write(|tx| {
            orcnotes_core::workflow::rename_status(
                tx, &workspace, &stays, "work", "done", "shipped",
            )
        });
        work.delete_lane(14 * DAY);
        let removed = work.remove();
        (work, removed)
    }

    #[test]
    fn when_the_session_is_removed_then_no_table_holds_its_name() {
        assert_eq!(act().0.holding("giraffe"), Vec::<String>::new());
    }

    #[test]
    fn when_the_session_is_removed_then_the_entry_isnt_counted_again() {
        assert_eq!(act().1.entries, 0);
    }
}

mod given_a_mark_on_a_log_line_of_a_session_deleted_14_days_ago {
    use super::*;

    #[test]
    fn when_the_session_is_removed_then_the_mark_is_the_last_line_before_it_that_stays() {
        let mut work = Work::new();
        work.sql(
            "UPDATE entries SET next_step_log_mark = (SELECT MAX(l.id) FROM log_lines l
                 JOIN sessions s ON s.id = l.session_id WHERE s.name = 'giraffe-lane')
              WHERE title = 'Keep me'",
        );
        work.delete_lane(14 * DAY);

        work.remove();

        assert_eq!(
            work.count(
                "SELECT l.text = 'the first one is out' FROM entries e
                   JOIN log_lines l ON l.id = e.next_step_log_mark WHERE e.title = 'Keep me'"
            ),
            1
        );
    }
}

mod given_deleted_work_of_another_machine {
    use super::*;

    fn setup() -> Work {
        let mut work = Work::new();
        work.delete_entries(20 * DAY);
        work.delete_lane(20 * DAY);
        work.sql("UPDATE workspaces SET received_at = '2026-01-01T00:00:00.000Z'");
        work
    }

    #[test]
    fn then_nothing_is_due() {
        assert!(!setup().test.read(removal::is_due));
    }

    #[test]
    fn when_what_is_due_is_removed_then_nothing_is() {
        assert_eq!(setup().remove(), Removed::default());
    }
}

/// The entry that stays, blocked by the first that goes.
const STAYS: &str = "e1";
/// Finished, with everything an entry can hold.
const GOES: &str = "e2";
/// Related to [`GOES`].
const ALSO_GOES: &str = "e3";
/// The entries of `stays` that go, the last one promoted from fog.
const ALL_GO: [&str; 3] = [GOES, ALSO_GOES, "e4"];
/// The entry of [`LANE`].
const IN_LANE: &str = "e5";
const LANE: &str = "giraffe-lane";

/// A workspace with the session `stays`, holding one entry that stays and
/// three that go, and the session [`LANE`], which goes.
struct Work {
    test: TestWorkspace,
    stays: Session,
}

impl Work {
    fn new() -> Work {
        let mut test = TestWorkspace::new();
        let stays = start_session(&mut test, "stays");
        ack_all(&mut test, "stays");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &stays, "Keep me", "work", "doing");
        add_entry(&mut test, &stays, "zebra one", "work", "doing");
        add_entry(&mut test, &stays, "zebra two", "work", "doing");
        test.write(|tx| {
            link::link(tx, &workspace, &stays, STAYS, LinkKind::BlockedBy, GOES)?;
            link::link(tx, &workspace, &stays, GOES, LinkKind::RelatedTo, ALSO_GOES)?;
            orcnotes_core::checklist::add(tx, &workspace, &stays, GOES, &["zebra item".into()])?;
            orcnotes_core::checklist::tick(tx, &workspace, &stays, GOES, 1, &reason("zebra seen"))?;
            entry::edit(
                tx,
                &workspace,
                &stays,
                GOES,
                &entry::EntryEdit {
                    body: Some("zebra body".into()),
                    human_note: Some(human_note("zebra note")),
                    next_step: Some(orcnotes_core::next_step::NextStep::new("zebra", "agent")?),
                    ..Default::default()
                },
            )?;
            fog::add(tx, &workspace, &stays, "zebra question", Some(GOES))?;
            fog::dismiss(tx, &workspace, &stays, "f1", &reason("zebra answer"))?;
            fog::add(tx, &workspace, &stays, "zebra guess", None)?;
            fog::add(tx, &workspace, &stays, "still open", None)?;
            fog::promote(
                tx,
                &workspace,
                &stays,
                "f2",
                "work",
                "todo",
                &support::next_step(),
            )
        });
        test.write(|tx| {
            log::add(
                tx,
                &workspace,
                &stays,
                "the first one is out",
                &[GOES.into()],
            )
        });

        let lane = start_session(&mut test, LANE);
        ack_all(&mut test, LANE);
        add_done_entry(&mut test, &lane, "giraffe in the lane", "work");
        test.write(|tx| {
            log::add(tx, &workspace, &lane, "giraffe line", &[STAYS.into()])?;
            log::add(tx, &workspace, &lane, "giraffe again", &[])?;
            fog::add(tx, &workspace, &lane, "giraffe lane fog", None)?;
            fog::dismiss(tx, &workspace, &lane, "f4", &reason("giraffe lane answer"))?;
            tx.execute(
                "INSERT INTO retros (session_id, number, summary, since, recorded_at)
                 VALUES (?1, 1, 'giraffe retro', '2026-01-01', '2026-01-01')",
                [lane.id],
            )?;
            tx.execute_batch(&format!(
                "INSERT INTO retro_links (retro_id, kind, entry_id)
                     SELECT MAX(r.id), 'entry', (SELECT id FROM entries WHERE number = 1) FROM retros r;
                 INSERT INTO refusals (code, command, workspace_id, session, refused_at)
                     VALUES ('NO_CHANGE', 'entry edit', {}, '{LANE}', '2026-01-01');
                 INSERT INTO session_check_prints (session_id, printed_at) VALUES ({}, '2026-01-01');",
                workspace.id, lane.id
            ))?;
            Ok(())
        });
        Work { test, stays }
    }

    /// Finishes and deletes the three entries of `stays` that go, `ago`
    /// seconds ago, with a checkpoint that asked about one and another that
    /// lists it as a finished blocker.
    fn delete_entries(&mut self, ago: i64) {
        let (workspace, stays) = (self.test.workspace.clone(), self.stays.clone());
        self.test.write(|tx| {
            set_status(tx, &workspace, &stays, GOES, "done")?;
            set_status(tx, &workspace, &stays, ALSO_GOES, "done")?;
            set_status_because(tx, &workspace, &stays, "e4", "dropped", "zebra dropped")?;
            // An unfinished entry keeps what blocks it from being deleted.
            set_status(tx, &workspace, &stays, STAYS, "done")?;
            tx.execute(
                "INSERT INTO checkpoint_items
                     (checkpoint_id, number, kind, entry_id, outcome, note, settled_at, settled_version_id)
                 SELECT c.id, 2, 'overdue', e.id, 'still-current', 'zebra kept', '2026-01-01',
                        (SELECT MIN(id) FROM entry_versions WHERE entry_id = e.id)
                   FROM checkpoints c, entries e WHERE c.session_id = ?1 AND e.title = 'zebra one'",
                [stays.id],
            )?;
            // Another item, settled by a version of an entry that goes.
            tx.execute(
                "INSERT INTO checkpoint_items
                     (checkpoint_id, number, kind, log_line_id, outcome, settled_at, settled_version_id)
                 SELECT c.id, 3, 'log_line', (SELECT MIN(id) FROM log_lines), 'resolved', '2026-01-01',
                        (SELECT MIN(v.id) FROM entry_versions v JOIN entries e ON e.id = v.entry_id
                          WHERE e.title = 'zebra one')
                   FROM checkpoints c WHERE c.session_id = ?1",
                [stays.id],
            )?;
            tx.execute_batch(&format!(
                "INSERT INTO checkpoints (session_id, number, opened_at, opened_by, opened_write_count)
                     VALUES ({}, 2, '2026-01-02', 'run', 1);
                 INSERT INTO checkpoint_items (checkpoint_id, number, kind, entry_id, details)
                     SELECT (SELECT MAX(id) FROM checkpoints), 1, 'blocker_finished', id,
                            '{}' FROM entries WHERE title = 'Keep me';",
                stays.id,
                json!({"blockers": [{"entry": GOES, "title": "zebra one", "finished_at": clock::now()}]})
            ))?;
            for id in ALL_GO {
                entry::delete(tx, &workspace, &stays, id, &reason("zebra reason"))?;
            }
            tx.execute(
                "UPDATE entries SET deleted_at = ?1 WHERE deleted_at IS NOT NULL",
                [clock::seconds_ago(ago)],
            )?;
            Ok(())
        });
    }

    fn delete_lane(&mut self, ago: i64) {
        self.delete_session(LANE, ago);
    }

    /// Closes and deletes the session `name`, `ago` seconds ago.
    fn delete_session(&mut self, name: &str, ago: i64) {
        ack_all(&mut self.test, name);
        support::close_session(&mut self.test, name).unwrap();
        let workspace = self.test.workspace.clone();
        self.test.write(|tx| {
            session::delete(
                tx,
                &workspace,
                name,
                &reason("giraffe reason"),
                Some(&words("giraffe, delete it")),
            )?;
            tx.execute(
                "UPDATE sessions SET deleted_at = ?2 WHERE name = ?1",
                [name, &clock::seconds_ago(ago)],
            )?;
            Ok(())
        });
    }

    fn remove(&mut self) -> Removed {
        self.test.write(removal::remove_due)
    }

    /// As after a write on a machine whose `sync.json` is as it is.
    fn remove_daily(&mut self) -> Removed {
        let files = Files::in_dir(self.test.test.dir.path());
        removal::remove_daily(&mut self.test.test.store, &files).unwrap()
    }

    /// Has the machine have looked for what is due `ago` seconds ago.
    fn looked(&mut self, ago: i64) {
        self.sql(&format!(
            "INSERT INTO sync_state (key, value) VALUES ('removal_looked_at', '{}')",
            clock::seconds_ago(ago)
        ));
    }

    /// How many clearings of its space the database owes.
    fn owed(&mut self) -> i64 {
        self.count("SELECT COUNT(*) FROM sync_state WHERE key = 'space_owed'")
    }

    fn sync_settings(&mut self, settings: serde_json::Value) {
        let path = Files::in_dir(self.test.test.dir.path()).settings_path();
        std::fs::write(path, settings.to_string()).unwrap();
    }

    fn entry(&mut self, id: &str) -> Result<entry::Entry> {
        let workspace = self.test.workspace.clone();
        self.test
            .test
            .store
            .read(|tx| entry::get(tx, &workspace, id))
    }

    fn restore(&mut self, id: &str) -> Result<entry::Entry> {
        let (workspace, stays) = (self.test.workspace.clone(), self.stays.clone());
        self.test
            .test
            .store
            .write(|tx| entry::restore(tx, &workspace, &stays, id, &reason("needed again")))
    }

    fn list(&mut self, filter: ListFilter) -> Vec<String> {
        let workspace = self.test.workspace.clone();
        self.test
            .read(|tx| entry::list(tx, &workspace, &filter))
            .into_iter()
            .map(|entry| entry.id)
            .collect()
    }

    fn removed_since(&mut self, ago: i64) -> i64 {
        let workspace = self.test.workspace.clone();
        let since = clock::seconds_ago(ago);
        self.test
            .read(|tx| entry::removed_since(tx, &workspace, &since, None))
    }

    /// What reads of the entry that stays, its history, and the open fog
    /// give.
    fn reads(&mut self) -> serde_json::Value {
        let workspace = self.test.workspace.clone();
        self.test.read(|tx| {
            Ok(json!({
                "entry": entry::get(tx, &workspace, STAYS)?,
                "history": entry::history(tx, &workspace, STAYS)?,
                "fog": fog::list(tx, &workspace, Some("stays"), None)?
                    .into_iter()
                    .filter(|fog| fog.title == "still open")
                    .collect::<Vec<_>>(),
            }))
        })
    }

    fn err<T: std::fmt::Debug>(&mut self, f: impl FnOnce(&Connection) -> Result<T>) -> Error {
        self.test.write_err(f)
    }

    fn sql(&mut self, sql: &str) {
        self.test.write(|tx| Ok(tx.execute_batch(sql)?));
    }

    fn count(&mut self, sql: &str) -> i64 {
        self.test
            .read(|tx| Ok(tx.query_row(sql, [], |row| row.get(0))?))
    }

    /// Gives every column of the first entry that goes and its versions a
    /// value, those already set included.
    fn fill_columns(&mut self) {
        self.sql(
            "INSERT INTO machines (id, name, slot, kind, added_at)
                 VALUES (9, 'laptop', 9, 'connected', '2026-01-01');
             UPDATE entries SET body = 'zebra', human_note = 'zebra', next_step = 'zebra',
                    next_by = 'agent', next_step_changed_at = 'zebra', park_reason = 'zebra',
                    next_step_log_mark = (SELECT MIN(id) FROM log_lines), parent_id = 1,
                    revisit_at = 'zebra', deadline_at = 'zebra', wake_on_id = 1,
                    wake_on_version = 1, runs_on = 9
              WHERE number = 2",
        );
        self.sql(
            "UPDATE entry_versions SET reason = 'zebra', human_note = 'zebra',
                    human_note_unchanged = 1, wake_on_version = 1
              WHERE entry_id = (SELECT id FROM entries WHERE number = 2)",
        );
    }

    /// Every cell of every table that holds `word`, as `table.column: text`.
    fn holding(&mut self, word: &str) -> Vec<String> {
        self.test.read(|tx| {
            let tables: Vec<String> = tx
                .prepare("SELECT name FROM sqlite_schema WHERE type = 'table'")?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut found = Vec::new();
            for table in tables {
                let mut stmt = tx.prepare(&format!("SELECT * FROM {table}"))?;
                let columns: Vec<String> = stmt.column_names().map(str::to_owned).collect();
                let mut rows = stmt.query([])?;
                while let Some(row) = rows.next()? {
                    for (at, column) in columns.iter().enumerate() {
                        if let Value::Text(text) = row.get(at)?
                            && text.contains(word)
                        {
                            found.push(format!("{table}.{column}: {text}"));
                        }
                    }
                }
            }
            Ok(found)
        })
    }
}

/// The columns a removed entry keeps, and its one version (design: "A
/// stub"). A column added later is cleared, or gets its place here.
const KEPT: &[(&str, &[&str])] = &[
    (
        "entries",
        &[
            "id",
            "workspace_id",
            "number",
            "session_id",
            "workflow_id",
            "status_id",
            "version",
            "created_at",
            "updated_at",
            "checked_at",
            "deleted_at",
            "gid",
        ],
    ),
    (
        "entry_versions",
        &[
            "id",
            "entry_id",
            "version",
            "session_id",
            "written_at",
            "changed",
            "snapshot",
            "op",
            "written_on",
            "applied_at",
        ],
    ),
];

/// An instruction of `layer`, removed while it was pending in the lane.
fn instruction_removed(work: &mut Work, layer: Layer) {
    let workspace = work.test.workspace.clone();
    let place = (layer == Layer::Workspace).then_some(&workspace);
    work.test.write(|tx| {
        let cadence = "every:5".parse()?;
        instruction::add(tx, layer, None, place, cadence, "Say why.", None)?;
        tx.execute(
            "INSERT INTO instruction_events (instruction_id, kind, details, at)
             SELECT MAX(id), 'removed', ?1, '2026-01-01' FROM instructions",
            [json!({"sessions": [LANE, "stays"]}).to_string()],
        )?;
        Ok(())
    });
}

/// A refusal in the lane, logged as its name was typed.
fn refused_in_another_case(work: &mut Work) {
    refused(work, &work.test.workspace.id.to_string());
}

/// A refusal in a folder that belongs to no workspace.
fn refused_outside(work: &mut Work) {
    refused(work, "NULL");
}

fn refused(work: &mut Work, workspace: &str) {
    work.sql(&format!(
        "INSERT INTO refusals (code, command, workspace_id, session, refused_at)
         VALUES ('NO_CHANGE', 'entry edit', {workspace}, 'giraffe-LANE', '2026-01-01')"
    ));
}

/// The columns of the first entry that goes, or its latest version, that
/// aren't among the [`KEPT`] ones, with their values.
fn cleared(work: &mut Work, table: &str) -> Vec<(String, Value)> {
    let kept = KEPT.iter().find(|(name, _)| *name == table).unwrap().1;
    let row = match table {
        "entries" => "number = 2 LIMIT 1",
        _ => "entry_id = (SELECT id FROM entries WHERE number = 2) ORDER BY version DESC LIMIT 1",
    };
    work.test.read(|tx| {
        let mut stmt = tx.prepare(&format!("SELECT * FROM {table} WHERE {row}"))?;
        let columns: Vec<String> = stmt.column_names().map(str::to_owned).collect();
        Ok(stmt.query_row([], |row| {
            columns
                .iter()
                .enumerate()
                .filter(|(_, column)| !kept.contains(&column.as_str()))
                .map(|(at, column)| Ok((format!("{table}.{column}"), row.get(at)?)))
                .collect::<rusqlite::Result<_>>()
        })?)
    })
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null | Value::Integer(0) => true,
        Value::Text(text) => text.is_empty() || text == removal::TITLE,
        _ => false,
    }
}
