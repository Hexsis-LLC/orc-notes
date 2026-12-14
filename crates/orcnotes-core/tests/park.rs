//! An entry's park until another entry finishes, with a revisit time as its
//! fallback: the trigger's checks, the "blocked by" link the park adds, the
//! park's reason, what clears the park, and the derived parked state that
//! staleness and checkpoints read (wake-triggers-deadlines FR-001 to FR-010,
//! ADR 0029). Tests write through the core and age rows with SQL.

mod support;

use orcnotes_core::checkpoint::{self, Checkpoint, ItemKind};
use orcnotes_core::entry::{self, ChangeNotes, Entry, ListFilter};
use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::park::{ParkGiven, WakeOn};
use orcnotes_core::session::{self, Session};
use orcnotes_core::{Error, ErrorCode, staleness};
use support::{
    TestWorkspace, ack_all, add_entry, next_step, reason, set_status, set_status_with, set_workflow,
};

/// A workspace with the session s1 started and acknowledged, which has
/// opened no checkpoint, and two entries in `doing` of `work`: e1, which
/// the tests park, and e2, its trigger.
fn setup() -> (TestWorkspace, Session) {
    let mut test = TestWorkspace::new();
    let workspace = test.workspace.clone();
    let s1 = test.write(|tx| session::start(tx, &workspace, "s1", "claude-code"));
    ack_all(&mut test, "s1");
    add_entry(&mut test, &s1, "Ship the parser", "work", "doing");
    add_entry(&mut test, &s1, "Review the parser", "work", "doing");
    (test, s1)
}

/// `entry next` on `id` with the next step [`next_step`] and `park`.
fn next(test: &mut TestWorkspace, s1: &Session, id: &str, park: ParkGiven<'_>) -> Entry {
    let workspace = test.workspace.clone();
    test.write(|tx| entry::set_next_step_with(tx, &workspace, s1, id, &next_step(), park))
}

/// [`next`] that must fail.
fn next_err(test: &mut TestWorkspace, s1: &Session, id: &str, park: ParkGiven<'_>) -> Error {
    let workspace = test.workspace.clone();
    test.write_err(|tx| entry::set_next_step_with(tx, &workspace, s1, id, &next_step(), park))
}

/// A park until `trigger` finishes, with a reason.
fn until(trigger: &str) -> ParkGiven<'_> {
    ParkGiven {
        wake_on: Some(trigger),
        reason: Some("Waits on the review."),
        ..ParkGiven::default()
    }
}

/// A park until `trigger` finishes or three days pass, with a reason.
fn until_or_3d(trigger: &str) -> ParkGiven<'_> {
    ParkGiven {
        revisit: Some("3d"),
        ..until(trigger)
    }
}

/// Parks e1 until e2 finishes.
fn parked() -> (TestWorkspace, Session) {
    let (mut test, s1) = setup();
    next(&mut test, &s1, "e1", until("e2"));
    (test, s1)
}

fn show(test: &mut TestWorkspace, id: &str) -> Entry {
    let workspace = test.workspace.clone();
    test.read(|tx| entry::get(tx, &workspace, id))
}

fn listed(test: &mut TestWorkspace, id: &str) -> entry::EntrySummary {
    let workspace = test.workspace.clone();
    test.read(|tx| entry::list(tx, &workspace, &ListFilter::default()))
        .into_iter()
        .find(|summary| summary.id == id)
        .unwrap()
}

fn finish(test: &mut TestWorkspace, s1: &Session, id: &str) {
    let workspace = test.workspace.clone();
    test.write(|tx| set_status(tx, &workspace, s1, id, "done"));
}

/// Marks entry `number` deleted in the tables while unfinished, as data
/// from before deletion required a finished entry may hold it: a trigger
/// deleted through `entry delete` has finished first.
fn mark_deleted(test: &mut TestWorkspace, number: i64) {
    sql(
        test,
        &format!(
            "UPDATE entries SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
              WHERE number = {number};"
        ),
    );
}

fn versions(test: &mut TestWorkspace, id: &str) -> i64 {
    show(test, id).version
}

/// Runs SQL in a write, such as to age rows.
fn sql(test: &mut TestWorkspace, sql: &str) {
    test.write(|tx| Ok(tx.execute_batch(sql)?));
}

/// Gives `doing` of `work` a one-hour check-within rule, and moves e1's
/// staleness clock three hours back.
fn stale_e1(test: &mut TestWorkspace) {
    sql(
        test,
        "UPDATE statuses SET check_within_secs = 3600
          WHERE name = 'doing' AND workflow_id = (SELECT id FROM workflows WHERE name = 'work');
         UPDATE entries SET checked_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-3 hours')
          WHERE number = 1;",
    );
}

/// Moves every version of entry `number` to `offset` from now.
fn age_versions(test: &mut TestWorkspace, number: i64, offset: &str) {
    sql(
        test,
        &format!(
            "UPDATE entry_versions SET written_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{offset}')
              WHERE entry_id = (SELECT id FROM entries WHERE number = {number});"
        ),
    );
}

fn overdue(test: &mut TestWorkspace) -> Vec<String> {
    let workspace = test.workspace.clone();
    test.read(|tx| staleness::list_overdue(tx, &workspace, &ListFilter::default()))
        .into_iter()
        .map(|item| item.entry.id)
        .collect()
}

fn run_checkpoint(test: &mut TestWorkspace, s1: &Session) -> Checkpoint {
    let workspace = test.workspace.clone();
    test.write(|tx| checkpoint::run(tx, &workspace, s1))
}

fn kind_in(checkpoint: &Checkpoint, subject: &str) -> Option<ItemKind> {
    checkpoint
        .items
        .iter()
        .find(|item| item.subject.as_deref() == Some(subject))
        .map(|item| item.kind)
}

/// Settles every pending checkpoint item of `s1` in the tables.
fn settle_all(test: &mut TestWorkspace, s1: &Session) {
    support::settle_checkpoints_by_sql(test, s1, 0);
}

mod given_an_entry_parked_until_another_finishes {
    use super::*;

    #[test]
    fn then_it_is_parked() {
        let (mut test, _) = parked();
        assert!(show(&mut test, "e1").parked);
    }

    #[test]
    fn then_its_trigger_is_the_other_entry_unfinished() {
        let (mut test, _) = parked();
        assert_eq!(
            show(&mut test, "e1").wake_on,
            Some(WakeOn {
                entry: "e2".to_owned(),
                title: "Review the parser".to_owned(),
                finished: false,
            })
        );
    }

    #[test]
    fn then_it_is_blocked_by_its_trigger() {
        let (mut test, _) = parked();
        assert_eq!(show(&mut test, "e1").blocked_by, vec!["e2".to_owned()]);
    }

    #[test]
    fn then_its_park_reason_is_kept() {
        let (mut test, _) = parked();
        assert_eq!(
            show(&mut test, "e1").park_reason.as_deref(),
            Some("Waits on the review.")
        );
    }

    #[test]
    fn then_its_version_names_the_link_and_the_trigger() {
        let (mut test, _) = parked();
        let workspace = test.workspace.clone();
        let latest = test
            .read(|tx| entry::history(tx, &workspace, "e1"))
            .pop()
            .unwrap();
        assert!(
            ["blocked_by", "wake_on", "park_reason"]
                .iter()
                .all(|field| latest.changed.iter().any(|changed| changed == field)),
            "{:?}",
            latest.changed
        );
    }

    #[test]
    fn then_a_list_shows_it_parked() {
        let (mut test, _) = parked();
        assert!(listed(&mut test, "e1").parked);
    }

    #[test]
    fn then_it_isnt_overdue_past_its_rule() {
        let (mut test, _) = parked();
        stale_e1(&mut test);
        assert_eq!(overdue(&mut test), Vec::<String>::new());
    }

    #[test]
    fn then_a_checkpoint_raises_no_item_for_it_past_its_rule() {
        let (mut test, s1) = parked();
        stale_e1(&mut test);
        assert_eq!(kind_in(&run_checkpoint(&mut test, &s1), "e1"), None);
    }

    mod when_its_trigger_finishes {
        use super::*;

        fn act() -> (TestWorkspace, Session) {
            let (mut test, s1) = parked();
            finish(&mut test, &s1, "e2");
            (test, s1)
        }

        #[test]
        fn then_it_is_no_longer_parked() {
            let (mut test, _) = act();
            assert!(!show(&mut test, "e1").parked);
        }

        #[test]
        fn then_no_version_of_it_is_written() {
            let (mut test, s1) = parked();
            let before = versions(&mut test, "e1");
            finish(&mut test, &s1, "e2");
            assert_eq!(versions(&mut test, "e1"), before);
        }

        #[test]
        fn then_its_trigger_shows_finished() {
            let (mut test, _) = act();
            assert!(show(&mut test, "e1").wake_on.unwrap().finished);
        }

        #[test]
        fn then_a_list_shows_it_no_longer_parked() {
            let (mut test, _) = act();
            assert!(!listed(&mut test, "e1").parked);
        }

        #[test]
        fn then_the_next_checkpoint_raises_blocker_finished_for_it() {
            let (mut test, s1) = act();
            assert_eq!(
                kind_in(&run_checkpoint(&mut test, &s1), "e1"),
                Some(ItemKind::BlockerFinished)
            );
        }

        #[test]
        fn then_its_rule_counts_from_the_finish_so_it_isnt_overdue_yet() {
            let (mut test, _) = act();
            stale_e1(&mut test);
            assert_eq!(overdue(&mut test), Vec::<String>::new());
        }

        #[test]
        fn then_it_is_overdue_once_its_rule_passes_after_the_finish() {
            let (mut test, _) = act();
            stale_e1(&mut test);
            age_versions(&mut test, 2, "-2 hours");
            assert_eq!(overdue(&mut test), vec!["e1".to_owned()]);
        }
    }

    #[test]
    fn when_its_trigger_is_deleted_then_it_is_no_longer_parked() {
        let (mut test, _) = parked();
        mark_deleted(&mut test, 2);
        assert!(!show(&mut test, "e1").parked);
    }

    mod when_its_next_step_changes_without_a_park {
        use super::*;

        fn act() -> TestWorkspace {
            let (mut test, s1) = parked();
            let workspace = test.workspace.clone();
            let other = orcnotes_core::next_step::NextStep::new("Do it now.", "agent").unwrap();
            test.write(|tx| {
                entry::set_next_step_with(tx, &workspace, &s1, "e1", &other, ParkGiven::default())
            });
            test
        }

        #[test]
        fn then_its_trigger_is_cleared() {
            assert_eq!(show(&mut act(), "e1").wake_on, None);
        }

        #[test]
        fn then_its_park_reason_is_cleared() {
            assert_eq!(show(&mut act(), "e1").park_reason, None);
        }

        #[test]
        fn then_it_stays_blocked_by_the_other_entry() {
            assert_eq!(show(&mut act(), "e1").blocked_by, vec!["e2".to_owned()]);
        }
    }

    #[test]
    fn when_it_is_touched_without_a_park_then_its_trigger_is_cleared() {
        let (mut test, s1) = parked();
        let workspace = test.workspace.clone();
        test.write(|tx| entry::touch(tx, &workspace, &s1, "e1", &reason("Still waiting.")));
        assert_eq!(show(&mut test, "e1").wake_on, None);
    }

    #[test]
    fn when_it_moves_to_another_status_without_a_park_then_its_trigger_is_cleared() {
        let (mut test, s1) = parked();
        let workspace = test.workspace.clone();
        test.write(|tx| set_status(tx, &workspace, &s1, "e1", "waiting"));
        assert_eq!(show(&mut test, "e1").wake_on, None);
    }

    #[test]
    fn when_it_moves_to_another_workflow_then_its_trigger_is_cleared() {
        let (mut test, s1) = parked();
        let workspace = test.workspace.clone();
        test.write(|tx| set_workflow(tx, &workspace, &s1, "e1", "check", "doing"));
        assert_eq!(show(&mut test, "e1").wake_on, None);
    }

    #[test]
    fn when_it_finishes_then_its_trigger_is_cleared() {
        let (mut test, s1) = parked();
        // Its blocker finishes first, as a finished entry can't be blocked by
        // an unfinished one.
        finish(&mut test, &s1, "e2");
        finish(&mut test, &s1, "e1");
        assert_eq!(show(&mut test, "e1").wake_on, None);
    }

    #[test]
    fn when_it_is_edited_then_its_trigger_is_kept() {
        let (mut test, s1) = parked();
        let workspace = test.workspace.clone();
        let edit = entry::EntryEdit {
            title: Some("Ship the new parser".to_owned()),
            ..Default::default()
        };
        test.write(|tx| entry::edit(tx, &workspace, &s1, "e1", &edit));
        assert_eq!(show(&mut test, "e1").wake_on.unwrap().entry, "e2");
    }

    mod when_it_is_unlinked_from_its_trigger {
        use super::*;

        fn act() -> TestWorkspace {
            let (mut test, s1) = parked();
            let workspace = test.workspace.clone();
            test.write(|tx| {
                link::unlink(
                    tx,
                    &workspace,
                    &s1,
                    "e1",
                    LinkKind::BlockedBy,
                    Some("e2"),
                    &reason("Not waiting on it any more."),
                )
            });
            test
        }

        #[test]
        fn then_its_trigger_is_cleared() {
            assert_eq!(show(&mut act(), "e1").wake_on, None);
        }

        #[test]
        fn then_its_park_reason_is_cleared() {
            assert_eq!(show(&mut act(), "e1").park_reason, None);
        }

        #[test]
        fn then_it_is_no_longer_parked() {
            assert!(!show(&mut act(), "e1").parked);
        }
    }

    #[test]
    fn when_its_status_is_given_again_without_the_park_then_it_is_refused_as_no_change() {
        let (mut test, s1) = parked();
        let workspace = test.workspace.clone();
        let error = test.write_err(|tx| {
            set_status_with(tx, &workspace, &s1, "e1", "doing", ChangeNotes::default())
        });
        assert_eq!(error.code, ErrorCode::NoChange);
    }
}

mod given_an_entry_already_blocked_by_its_trigger {
    use super::*;

    #[test]
    fn when_it_is_parked_until_it_finishes_then_no_second_link_is_added() {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();
        test.write(|tx| link::link(tx, &workspace, &s1, "e1", LinkKind::BlockedBy, "e2"));
        next(&mut test, &s1, "e1", until("e2"));
        assert_eq!(show(&mut test, "e1").blocked_by, vec!["e2".to_owned()]);
    }
}

mod given_an_entry_parked_until_another_finishes_or_a_time {
    use super::*;

    fn setup_both() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        next(&mut test, &s1, "e1", until_or_3d("e2"));
        (test, s1)
    }

    /// Moves e1's revisit time an hour into the past.
    fn pass_revisit(test: &mut TestWorkspace) {
        sql(
            test,
            "UPDATE entries SET revisit_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-1 hour')
              WHERE number = 1;",
        );
    }

    #[test]
    fn then_it_is_parked() {
        let (mut test, _) = setup_both();
        assert!(show(&mut test, "e1").parked);
    }

    #[test]
    fn when_its_revisit_time_passes_first_then_it_is_no_longer_parked() {
        let (mut test, _) = setup_both();
        pass_revisit(&mut test);
        assert!(!show(&mut test, "e1").parked);
    }

    #[test]
    fn when_its_revisit_time_passes_first_then_the_next_checkpoint_raises_revisit_due() {
        let (mut test, s1) = setup_both();
        pass_revisit(&mut test);
        assert_eq!(
            kind_in(&run_checkpoint(&mut test, &s1), "e1"),
            Some(ItemKind::RevisitDue)
        );
    }

    #[test]
    fn when_its_trigger_finishes_first_then_it_is_no_longer_parked() {
        let (mut test, s1) = setup_both();
        finish(&mut test, &s1, "e2");
        assert!(!show(&mut test, "e1").parked);
    }

    #[test]
    fn when_its_trigger_finished_first_and_its_revisit_time_passes_then_no_revisit_due_is_raised() {
        let (mut test, s1) = setup_both();
        finish(&mut test, &s1, "e2");
        age_versions(&mut test, 2, "-2 hours");
        run_checkpoint(&mut test, &s1);
        settle_all(&mut test, &s1);
        pass_revisit(&mut test);
        assert_ne!(
            kind_in(&run_checkpoint(&mut test, &s1), "e1"),
            Some(ItemKind::RevisitDue)
        );
    }

    mod when_it_is_unlinked_from_its_trigger {
        use super::*;

        fn act() -> TestWorkspace {
            let (mut test, s1) = setup_both();
            let workspace = test.workspace.clone();
            test.write(|tx| {
                link::unlink(
                    tx,
                    &workspace,
                    &s1,
                    "e1",
                    LinkKind::BlockedBy,
                    Some("e2"),
                    &reason("Not waiting on it any more."),
                )
            });
            test
        }

        #[test]
        fn then_its_revisit_time_still_parks_it() {
            assert!(show(&mut act(), "e1").parked);
        }

        #[test]
        fn then_its_park_reason_is_kept() {
            assert_eq!(
                show(&mut act(), "e1").park_reason.as_deref(),
                Some("Waits on the review.")
            );
        }
    }
}

mod given_a_trigger_that_is_already_finished {
    use super::*;

    fn setup_finished() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        finish(&mut test, &s1, "e2");
        (test, s1)
    }

    #[test]
    fn when_an_entry_is_parked_until_it_finishes_then_it_is_refused_as_wake_on_finished() {
        let (mut test, s1) = setup_finished();
        assert_eq!(
            next_err(&mut test, &s1, "e1", until("e2")).code,
            ErrorCode::WakeOnFinished
        );
    }

    #[test]
    fn when_an_entry_is_parked_until_it_finishes_then_the_advice_parks_it_until_a_time() {
        let (mut test, s1) = setup_finished();
        assert!(
            next_err(&mut test, &s1, "e1", until("e2"))
                .message
                .contains("`orcnotes entry next e1 --next-step <text> --next-by <owner> --revisit <when> --reason <text> --session s1`")
        );
    }

    #[test]
    fn when_an_entry_is_parked_until_it_finishes_then_nothing_changes() {
        let (mut test, s1) = setup_finished();
        let before = versions(&mut test, "e1");
        next_err(&mut test, &s1, "e1", until("e2"));
        assert_eq!(versions(&mut test, "e1"), before);
    }

    mod when_a_replayed_park_names_it {
        use super::*;

        fn act() -> (TestWorkspace, Session) {
            let (mut test, s1) = setup_finished();
            let replayed = ParkGiven {
                replaying: true,
                ..until("e2")
            };
            next(&mut test, &s1, "e1", replayed);
            (test, s1)
        }

        #[test]
        fn then_the_park_applies_with_its_trigger() {
            let (mut test, _) = act();
            assert_eq!(show(&mut test, "e1").wake_on.unwrap().entry, "e2");
        }

        #[test]
        fn then_the_park_has_already_ended() {
            let (mut test, _) = act();
            assert!(!show(&mut test, "e1").parked);
        }

        #[test]
        fn then_the_next_checkpoint_raises_blocker_finished_for_it() {
            let (mut test, s1) = act();
            assert_eq!(
                kind_in(&run_checkpoint(&mut test, &s1), "e1"),
                Some(ItemKind::BlockerFinished)
            );
        }
    }
}

#[test]
fn given_a_deleted_trigger_when_an_entry_is_parked_until_it_finishes_then_it_is_refused_as_wake_on_finished()
 {
    let (mut test, s1) = setup();
    mark_deleted(&mut test, 2);
    assert_eq!(
        next_err(&mut test, &s1, "e1", until("e2")).code,
        ErrorCode::WakeOnFinished
    );
}

#[test]
fn given_an_entry_when_it_is_parked_until_it_finishes_itself_then_it_is_refused_as_link_self() {
    let (mut test, s1) = setup();
    assert_eq!(
        next_err(&mut test, &s1, "e1", until("e1")).code,
        ErrorCode::LinkSelf
    );
}

#[test]
fn given_no_entry_e9_when_an_entry_is_parked_until_it_finishes_then_it_is_refused_as_entry_not_found()
 {
    let (mut test, s1) = setup();
    assert_eq!(
        next_err(&mut test, &s1, "e1", until("e9")).code,
        ErrorCode::EntryNotFound
    );
}

mod given_a_trigger_blocked_by_the_entry {
    use super::*;

    fn setup_loop() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();
        test.write(|tx| link::link(tx, &workspace, &s1, "e2", LinkKind::BlockedBy, "e1"));
        (test, s1)
    }

    #[test]
    fn when_the_entry_is_parked_until_it_finishes_then_it_is_refused_as_link_loop() {
        let (mut test, s1) = setup_loop();
        assert_eq!(
            next_err(&mut test, &s1, "e1", until("e2")).code,
            ErrorCode::LinkLoop
        );
    }

    #[test]
    fn when_the_entry_is_parked_until_it_finishes_then_nothing_changes() {
        let (mut test, s1) = setup_loop();
        let before = versions(&mut test, "e1");
        next_err(&mut test, &s1, "e1", until("e2"));
        assert_eq!(versions(&mut test, "e1"), before);
    }
}

#[test]
fn given_an_entry_when_it_finishes_with_a_trigger_then_it_is_refused_as_invalid_input() {
    let (mut test, s1) = setup();
    let workspace = test.workspace.clone();
    let notes = ChangeNotes {
        park: until("e2"),
        ..ChangeNotes::default()
    };
    let error = test.write_err(|tx| set_status_with(tx, &workspace, &s1, "e1", "done", notes));
    assert_eq!(error.code, ErrorCode::InvalidInput);
}

mod given_an_entry_parked_by_its_status_until_another_finishes {
    use super::*;

    fn act() -> TestWorkspace {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();
        let why = reason("Waits on the review.");
        let notes = ChangeNotes {
            reason: Some(&why),
            park: ParkGiven {
                wake_on: Some("e2"),
                ..ParkGiven::default()
            },
            ..ChangeNotes::default()
        };
        test.write(|tx| set_status_with(tx, &workspace, &s1, "e1", "waiting", notes));
        test
    }

    #[test]
    fn then_it_is_parked() {
        assert!(show(&mut act(), "e1").parked);
    }

    #[test]
    fn then_the_change_reason_is_its_park_reason() {
        assert_eq!(
            show(&mut act(), "e1").park_reason.as_deref(),
            Some("Waits on the review.")
        );
    }
}

mod given_an_entry_parked_by_a_touch_until_another_finishes {
    use super::*;

    fn act() -> TestWorkspace {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();
        let park = ParkGiven {
            wake_on: Some("e2"),
            ..ParkGiven::default()
        };
        test.write(|tx| {
            entry::touch_with(tx, &workspace, &s1, "e1", &reason("Waits on e2."), park)
        });
        test
    }

    #[test]
    fn then_it_is_parked() {
        assert!(show(&mut act(), "e1").parked);
    }

    #[test]
    fn then_its_note_is_its_park_reason() {
        assert_eq!(
            show(&mut act(), "e1").park_reason.as_deref(),
            Some("Waits on e2.")
        );
    }
}
