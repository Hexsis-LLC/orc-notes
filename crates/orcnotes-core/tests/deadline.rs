//! An entry's deadline: setting, moving, and clearing it, its state, the
//! workspace's deadline warning, the `deadline_near` and `deadline_passed`
//! checkpoint items, and the `deadlines` a session summary lists
//! (wake-triggers-deadlines FR-012 to FR-018, AC-006 to AC-008). Tests write
//! through the core and shift the clock with the write's own time, never a
//! sleep.

mod support;

use orcnotes_core::checkpoint::{
    self, Checkpoint, Item, ItemId, ItemKind, Outcome, Settle, Settled,
};
use orcnotes_core::deadline::{self, DeadlineState, Given};
use orcnotes_core::entry::{self, Entry, NewEntry};
use orcnotes_core::park::ParkGiven;
use orcnotes_core::session::Session;
use orcnotes_core::session_work::{self, WriteOptions};
use orcnotes_core::sync::scope;
use orcnotes_core::types::UserSaid;
use orcnotes_core::workspace::{self, SettingsChange, Threshold, ThresholdChange};
use orcnotes_core::{Error, ErrorCode, Result, clock};
use support::{TestWorkspace, ack_all, add_entry, next_step, reason, set_status, start_session};
use time::{Duration, OffsetDateTime};

/// A workspace with the session s1 started, its first checkpoint settled
/// and its instructions acknowledged, and the entry e1 in `doing` of `work`, with no deadline.
fn setup() -> (TestWorkspace, Session) {
    let mut test = TestWorkspace::new();
    let s1 = start_session(&mut test, "s1");
    ack_all(&mut test, "s1");
    add_entry(&mut test, &s1, "Ship the parser", "work", "doing");
    (test, s1)
}

/// The stored time `offset` from `base`.
fn shifted(base: OffsetDateTime, offset: Duration) -> String {
    clock::format(base + offset)
}

/// Runs `f` with the clock at `at`, the write's own time, as a replayed
/// write runs at its writer's: the shifted clock of these tests.
fn at<T>(at: &str, f: impl FnOnce() -> T) -> T {
    let (value, _) = scope::record(at.to_owned(), None, || Ok(f()));
    value.unwrap()
}

/// Runs `f` with the clock `offset` from now.
fn after<T>(offset: Duration, f: impl FnOnce() -> T) -> T {
    at(&shifted(OffsetDateTime::now_utc(), offset), f)
}

/// [`deadline::set`] on `id` to `when`, with `reason`, as its writer.
fn set(test: &mut TestWorkspace, s1: &Session, id: &str, when: &str, why: Option<&str>) -> Entry {
    try_set(test, s1, id, when, why, false).unwrap()
}

fn try_set(
    test: &mut TestWorkspace,
    s1: &Session,
    id: &str,
    when: &str,
    why: Option<&str>,
    replaying: bool,
) -> Result<Entry> {
    let workspace = test.workspace.clone();
    let why = why.map(reason);
    test.test.store.write(|tx| {
        deadline::set(
            tx,
            &workspace,
            s1,
            id,
            when,
            Given {
                reason: why.as_ref(),
                replaying,
            },
        )
    })
}

fn set_err(
    test: &mut TestWorkspace,
    s1: &Session,
    id: &str,
    when: &str,
    why: Option<&str>,
) -> Error {
    try_set(test, s1, id, when, why, false).unwrap_err()
}

fn try_clear(test: &mut TestWorkspace, s1: &Session, id: &str) -> Result<Entry> {
    let workspace = test.workspace.clone();
    let why = reason("The launch moved.");
    test.test
        .store
        .write(|tx| deadline::clear(tx, &workspace, s1, id, &why))
}

fn show(test: &mut TestWorkspace, id: &str) -> Entry {
    let workspace = test.workspace.clone();
    test.read(|tx| entry::get(tx, &workspace, id))
}

fn finish(test: &mut TestWorkspace, s1: &Session, id: &str) {
    let workspace = test.workspace.clone();
    test.write(|tx| set_status(tx, &workspace, s1, id, "done"));
}

fn run_checkpoint(test: &mut TestWorkspace, s1: &Session) -> Checkpoint {
    let workspace = test.workspace.clone();
    test.write(|tx| checkpoint::run(tx, &workspace, s1))
}

/// The kinds of `checkpoint`'s items about `subject`, in order.
fn kinds_of(checkpoint: &Checkpoint, subject: &str) -> Vec<ItemKind> {
    checkpoint
        .items
        .iter()
        .filter(|item| item.subject.as_deref() == Some(subject))
        .map(|item| item.kind)
        .collect()
}

/// The item of `kind` in `checkpoint`.
fn item_of(checkpoint: &Checkpoint, kind: ItemKind) -> Item {
    checkpoint
        .items
        .iter()
        .find(|item| item.kind == kind)
        .cloned()
        .expect("the checkpoint raised the item")
}

/// Settles every pending checkpoint item of `s1` in the tables.
fn settle_all(test: &mut TestWorkspace, s1: &Session) {
    support::settle_checkpoints_by_sql(test, s1, 0);
}

fn settle(
    test: &mut TestWorkspace,
    s1: &Session,
    item: &str,
    outcome: Outcome,
    note: Option<&str>,
) -> Result<Settled> {
    let workspace = test.workspace.clone();
    let note = note.map(reason);
    test.test.store.write(|tx| {
        let ids = [ItemId::parse(item)?];
        session_work::settle_checkpoint(tx, &workspace, s1, || {
            checkpoint::settle(
                tx,
                &workspace,
                s1,
                &ids,
                &Settle {
                    outcome,
                    note: note.as_ref(),
                    follow_ups: None,
                },
            )
        })
    })
}

/// The item `id` of `s1`'s checkpoints, as it stands now.
fn item_now(test: &mut TestWorkspace, s1: &Session, id: &str) -> Item {
    let number: i64 = id[1..id.find('.').unwrap()].parse().unwrap();
    let s1 = s1.clone();
    test.read(|tx| checkpoint::get(tx, &s1, number))
        .items
        .into_iter()
        .find(|item| item.id == id)
        .expect("the item is in the checkpoint")
}

/// Runs `work` as a session write of `s1` about `subject`, so the items it
/// resolves are settled.
fn write_on(
    test: &mut TestWorkspace,
    s1: &Session,
    subject: &str,
    work: impl FnOnce(&rusqlite::Connection, &workspace::Workspace) -> Result<Entry>,
) {
    let workspace = test.workspace.clone();
    test.write(|tx| {
        session_work::session_write(tx, &workspace, s1, &WriteOptions::on_entry(subject), || {
            work(tx, &workspace)
        })
    });
}

/// Changes the workspace's deadline warning to `value` with the user's
/// words.
fn set_warning(test: &mut TestWorkspace, s1: &Session, value: Option<i64>) -> Result<()> {
    let workspace = test.workspace.clone();
    let change = SettingsChange {
        thresholds: vec![ThresholdChange::new(Threshold::DeadlineWarning, value)],
        user_said: Some(UserSaid::new("warn me a day before").unwrap()),
        ..SettingsChange::default()
    };
    test.test
        .store
        .write(|tx| workspace::set_settings(tx, &workspace, s1, &change))
        .map(|_| ())
}

mod given_an_entry_without_a_deadline {
    use super::*;

    #[test]
    fn when_a_deadline_of_3d_is_set_then_it_is_three_days_after_the_write() {
        let (mut test, s1) = setup();
        let now = OffsetDateTime::now_utc();
        let written = shifted(now, Duration::ZERO);

        let entry = at(&written, || set(&mut test, &s1, "e1", "3d", None));

        assert_eq!(entry.deadline_at, Some(shifted(now, Duration::days(3))));
    }

    #[test]
    fn when_a_deadline_is_set_then_a_version_records_the_change() {
        let (mut test, s1) = setup();
        let before = show(&mut test, "e1").version;

        let entry = set(&mut test, &s1, "e1", "3d", None);

        assert_eq!(entry.version, before + 1);
    }

    #[test]
    fn when_a_past_deadline_is_set_then_it_is_refused_as_invalid_input() {
        let (mut test, s1) = setup();

        let error = set_err(&mut test, &s1, "e1", "2020-01-01", None);

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_text_that_isnt_a_time_is_set_then_it_is_refused_as_invalid_input() {
        let (mut test, s1) = setup();

        let error = set_err(&mut test, &s1, "e1", "soon", None);

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_it_is_cleared_then_it_is_refused_as_no_change() {
        let (mut test, s1) = setup();

        let error = try_clear(&mut test, &s1, "e1").unwrap_err();

        assert_eq!(error.code, ErrorCode::NoChange);
    }

    #[test]
    fn then_its_deadline_state_is_null() {
        let (mut test, _s1) = setup();

        assert_eq!(show(&mut test, "e1").deadline_state, None);
    }
}

mod given_an_entry_with_a_deadline {
    use super::*;

    /// The deadline every test in this module starts from.
    fn deadline() -> String {
        shifted(OffsetDateTime::now_utc(), Duration::days(5))
    }

    fn setup_with() -> (TestWorkspace, Session, String) {
        let (mut test, s1) = setup();
        let at = deadline();
        set(&mut test, &s1, "e1", &at, None);
        (test, s1, at)
    }

    #[test]
    fn when_it_is_moved_without_a_reason_then_it_is_refused_as_reason_required() {
        let (mut test, s1, _) = setup_with();

        let error = set_err(&mut test, &s1, "e1", "7d", None);

        assert_eq!(error.code, ErrorCode::ReasonRequired);
    }

    #[test]
    fn when_it_is_moved_with_a_reason_then_it_has_the_new_deadline() {
        let (mut test, s1, _) = setup_with();
        let later = shifted(OffsetDateTime::now_utc(), Duration::days(9));

        let entry = set(&mut test, &s1, "e1", &later, Some("The launch moved."));

        assert_eq!(entry.deadline_at, Some(later));
    }

    #[test]
    fn when_a_move_without_a_reason_is_replayed_then_it_has_the_new_deadline() {
        let (mut test, s1, _) = setup_with();
        let later = shifted(OffsetDateTime::now_utc(), Duration::days(9));

        let entry = try_set(&mut test, &s1, "e1", &later, None, true).unwrap();

        assert_eq!(entry.deadline_at, Some(later));
    }

    #[test]
    fn when_the_same_deadline_is_set_again_then_it_is_refused_as_no_change() {
        let (mut test, s1, at) = setup_with();

        let error = set_err(&mut test, &s1, "e1", &at, Some("Again."));

        assert_eq!(error.code, ErrorCode::NoChange);
    }

    #[test]
    fn when_it_is_cleared_with_a_reason_then_it_has_no_deadline() {
        let (mut test, s1, _) = setup_with();

        let entry = try_clear(&mut test, &s1, "e1").unwrap();

        assert_eq!(entry.deadline_at, None);
    }

    #[test]
    fn when_it_is_cleared_then_its_version_keeps_the_reason() {
        let (mut test, s1, _) = setup_with();
        try_clear(&mut test, &s1, "e1").unwrap();
        let workspace = test.workspace.clone();

        let history = test.read(|tx| entry::history(tx, &workspace, "e1"));

        assert_eq!(
            history.last().and_then(|version| version.reason.clone()),
            Some("The launch moved.".to_owned())
        );
    }

    #[test]
    fn when_a_checkpoint_runs_then_the_deadline_change_leaves_its_next_step_current() {
        let (mut test, s1, _) = setup_with();

        let checkpoint = run_checkpoint(&mut test, &s1);

        assert_eq!(kinds_of(&checkpoint, "e1"), []);
    }

    #[test]
    fn when_it_is_more_than_the_warning_away_then_its_state_is_later() {
        let (mut test, _s1, _) = setup_with();

        assert_eq!(
            show(&mut test, "e1").deadline_state,
            Some(DeadlineState::Later)
        );
    }

    #[test]
    fn when_it_is_within_the_warning_then_its_state_is_near() {
        let (mut test, _s1, _) = setup_with();

        let state = after(Duration::days(4), || show(&mut test, "e1").deadline_state);

        assert_eq!(state, Some(DeadlineState::Near));
    }

    #[test]
    fn when_it_has_passed_then_its_state_is_passed() {
        let (mut test, _s1, _) = setup_with();

        let state = after(Duration::days(6), || show(&mut test, "e1").deadline_state);

        assert_eq!(state, Some(DeadlineState::Passed));
    }

    #[test]
    fn when_the_warning_is_one_day_then_four_days_before_it_its_state_is_later() {
        let (mut test, s1, _) = setup_with();
        set_warning(&mut test, &s1, Some(86_400)).unwrap();

        let state = after(Duration::hours(84), || show(&mut test, "e1").deadline_state);

        assert_eq!(state, Some(DeadlineState::Later));
    }

    #[test]
    fn when_it_is_listed_then_the_list_carries_its_state() {
        let (mut test, _s1, _) = setup_with();
        let workspace = test.workspace.clone();

        let listed = after(Duration::days(4), || {
            test.read(|tx| entry::list(tx, &workspace, &entry::ListFilter::default()))
        });

        assert_eq!(listed[0].deadline_state, Some(DeadlineState::Near));
    }

    #[test]
    fn when_it_finishes_then_it_keeps_its_deadline() {
        let (mut test, s1, at) = setup_with();

        finish(&mut test, &s1, "e1");

        assert_eq!(show(&mut test, "e1").deadline_at, Some(at));
    }

    #[test]
    fn when_it_finishes_before_its_deadline_then_its_state_is_met() {
        let (mut test, s1, _) = setup_with();

        finish(&mut test, &s1, "e1");

        assert_eq!(
            show(&mut test, "e1").deadline_state,
            Some(DeadlineState::Met)
        );
    }

    #[test]
    fn when_it_finishes_after_its_deadline_then_its_state_is_missed() {
        let (mut test, s1, _) = setup_with();

        after(Duration::days(6), || finish(&mut test, &s1, "e1"));

        assert_eq!(
            show(&mut test, "e1").deadline_state,
            Some(DeadlineState::Missed)
        );
    }
}

mod given_a_finished_entry {
    use super::*;

    #[test]
    fn when_a_deadline_is_set_then_it_is_refused_as_invalid_input_naming_entry_reopen() {
        let (mut test, s1) = setup();
        finish(&mut test, &s1, "e1");

        let error = set_err(&mut test, &s1, "e1", "3d", None);

        assert_eq!(
            (
                error.code,
                error.message.contains("orcnotes entry reopen e1")
            ),
            (ErrorCode::InvalidInput, true)
        );
    }

    #[test]
    fn when_a_deadline_set_is_replayed_then_it_is_refused_as_invalid_input() {
        let (mut test, s1) = setup();
        finish(&mut test, &s1, "e1");

        let error = try_set(&mut test, &s1, "e1", "3d", None, true).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}

mod given_an_entry_of_another_session {
    use super::*;

    #[test]
    fn when_a_deadline_is_set_then_it_is_refused_as_not_in_acting_session() {
        let (mut test, _s1) = setup();
        let s2 = start_session(&mut test, "s2");
        ack_all(&mut test, "s2");

        let error = set_err(&mut test, &s2, "e1", "3d", None);

        assert_eq!(error.code, ErrorCode::NotInActingSession);
    }

    #[test]
    fn when_its_deadline_is_cleared_then_it_is_refused_as_not_in_acting_session() {
        let (mut test, s1) = setup();
        set(&mut test, &s1, "e1", "3d", None);
        let s2 = start_session(&mut test, "s2");
        ack_all(&mut test, "s2");

        let error = try_clear(&mut test, &s2, "e1").unwrap_err();

        assert_eq!(error.code, ErrorCode::NotInActingSession);
    }
}

mod given_an_entry_without_a_next_step {
    use super::*;

    #[test]
    fn when_a_deadline_is_set_then_it_is_refused_as_next_step_required() {
        let (mut test, s1) = setup();
        test.write(|tx| {
            Ok(tx.execute_batch(
                "UPDATE entries SET next_step = NULL, next_by = NULL WHERE number = 1;",
            )?)
        });

        let error = set_err(&mut test, &s1, "e1", "3d", None);

        assert_eq!(error.code, ErrorCode::NextStepRequired);
    }
}

mod given_a_new_entry {
    use super::*;

    fn add(test: &mut TestWorkspace, s1: &Session, deadline: &str) -> Result<Entry> {
        let workspace = test.workspace.clone();
        let new = NewEntry {
            title: "Write the release notes".to_owned(),
            workflow: "work".to_owned(),
            status: "doing".to_owned(),
            next_step: Some(next_step()),
            deadline: Some(deadline.to_owned()),
            ..Default::default()
        };
        test.test
            .store
            .write(|tx| entry::add(tx, &workspace, s1, &new))
    }

    #[test]
    fn when_it_is_added_with_a_deadline_then_it_has_it() {
        let (mut test, s1) = setup();
        let at = shifted(OffsetDateTime::now_utc(), Duration::days(3));

        let entry = add(&mut test, &s1, &at).unwrap();

        assert_eq!(entry.deadline_at, Some(at));
    }

    #[test]
    fn when_it_is_added_with_a_past_deadline_then_it_is_refused_as_invalid_input() {
        let (mut test, s1) = setup();

        let error = add(&mut test, &s1, "2020-01-01").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}

mod given_the_deadline_warning {
    use super::*;

    #[test]
    fn when_the_workspace_never_set_it_then_it_is_two_days() {
        let (mut test, _s1) = setup();
        let workspace = test.workspace.clone();

        let settings = test.read(|tx| workspace::settings(tx, &workspace));

        assert_eq!(settings.get(Threshold::DeadlineWarning), 172_800);
    }

    #[test]
    fn when_it_is_set_to_one_day_then_it_is_one_day() {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();

        set_warning(&mut test, &s1, Some(86_400)).unwrap();

        let settings = test.read(|tx| workspace::settings(tx, &workspace));
        assert_eq!(settings.get(Threshold::DeadlineWarning), 86_400);
    }

    #[test]
    fn when_it_is_set_to_its_default_then_it_is_refused_as_no_change() {
        let (mut test, s1) = setup();

        let error = set_warning(&mut test, &s1, Some(172_800)).unwrap_err();

        assert_eq!(error.code, ErrorCode::NoChange);
    }

    #[test]
    fn when_it_is_set_then_its_change_keeps_the_users_words() {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();
        set_warning(&mut test, &s1, Some(86_400)).unwrap();

        let views = test.read(|tx| workspace::threshold_views(tx, &workspace));

        let view = views
            .iter()
            .find(|view| view.threshold == Threshold::DeadlineWarning)
            .unwrap();
        assert_eq!(
            view.last_change
                .as_ref()
                .map(|change| change.user_said.as_str()),
            Some("warn me a day before")
        );
    }

    #[test]
    fn when_it_is_parsed_then_it_takes_a_duration() {
        assert_eq!(Threshold::DeadlineWarning.parse("1d").unwrap(), 86_400);
    }
}

mod given_a_deadline_inside_the_warning {
    use super::*;

    /// e1 with a deadline a day away, inside the two-day warning.
    fn setup_near() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        set(&mut test, &s1, "e1", "1d", None);
        (test, s1)
    }

    #[test]
    fn when_a_checkpoint_runs_then_it_raises_deadline_near() {
        let (mut test, s1) = setup_near();

        let checkpoint = run_checkpoint(&mut test, &s1);

        assert_eq!(kinds_of(&checkpoint, "e1"), [ItemKind::DeadlineNear]);
    }

    #[test]
    fn when_the_entry_is_parked_then_a_checkpoint_still_raises_deadline_near() {
        let (mut test, s1) = setup_near();
        let workspace = test.workspace.clone();
        let note = reason("Waiting on the review.");
        test.write(|tx| {
            entry::touch_with(
                tx,
                &workspace,
                &s1,
                "e1",
                &note,
                ParkGiven {
                    revisit: Some("5d"),
                    reason: Some("Waits on the review."),
                    ..ParkGiven::default()
                },
            )
        });

        let checkpoint = run_checkpoint(&mut test, &s1);

        assert_eq!(kinds_of(&checkpoint, "e1"), [ItemKind::DeadlineNear]);
    }

    #[test]
    fn when_the_entry_has_another_item_then_deadline_near_is_raised_beside_it() {
        let (mut test, s1) = setup_near();
        test.write(|tx| {
            Ok(tx.execute_batch(
                "UPDATE statuses SET check_within_secs = 3600
                  WHERE name = 'doing'
                    AND workflow_id = (SELECT id FROM workflows WHERE name = 'work');
                 UPDATE entries SET checked_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-3 hours')
                  WHERE number = 1;",
            )?)
        });

        let checkpoint = run_checkpoint(&mut test, &s1);

        assert_eq!(
            kinds_of(&checkpoint, "e1"),
            [ItemKind::Overdue, ItemKind::DeadlineNear]
        );
    }

    #[test]
    fn when_a_second_checkpoint_runs_then_it_raises_no_deadline_near_again() {
        let (mut test, s1) = setup_near();
        run_checkpoint(&mut test, &s1);
        settle_all(&mut test, &s1);

        let checkpoint = run_checkpoint(&mut test, &s1);

        assert_eq!(kinds_of(&checkpoint, "e1"), []);
    }

    #[test]
    fn when_the_deadline_moves_then_the_next_checkpoint_raises_deadline_near_again() {
        let (mut test, s1) = setup_near();
        run_checkpoint(&mut test, &s1);
        settle_all(&mut test, &s1);
        set(&mut test, &s1, "e1", "20h", Some("The review moved."));

        let checkpoint = run_checkpoint(&mut test, &s1);

        assert_eq!(kinds_of(&checkpoint, "e1"), [ItemKind::DeadlineNear]);
    }

    #[test]
    fn when_the_item_is_raised_then_it_settles_on_track_with_a_note() {
        let (mut test, s1) = setup_near();

        let item = item_of(&run_checkpoint(&mut test, &s1), ItemKind::DeadlineNear);

        assert_eq!(
            item.settle.as_deref(),
            Some(
                format!(
                    "orcnotes checkpoint settle {} --outcome on-track --note <text> --session s1",
                    item.id
                )
                .as_str()
            )
        );
    }

    #[test]
    fn when_the_item_is_raised_then_its_alternatives_move_clear_or_finish_it() {
        let (mut test, s1) = setup_near();

        let item = item_of(&run_checkpoint(&mut test, &s1), ItemKind::DeadlineNear);

        assert_eq!(
            item.alternatives,
            [
                "orcnotes entry deadline set e1 <when> --reason <text> --session s1",
                "orcnotes entry deadline clear e1 --reason <text> --session s1",
                "orcnotes entry status e1 <done-status> --session s1",
            ]
        );
    }

    #[test]
    fn when_the_item_is_settled_on_track_with_a_note_then_it_is_settled_on_track() {
        let (mut test, s1) = setup_near();
        let item = item_of(&run_checkpoint(&mut test, &s1), ItemKind::DeadlineNear);

        let settled = settle(&mut test, &s1, &item.id, Outcome::OnTrack, Some("On plan.")).unwrap();

        assert_eq!(settled.items[0].outcome, Some(Outcome::OnTrack));
    }

    #[test]
    fn when_the_item_is_settled_on_track_without_a_note_then_it_is_refused_as_invalid_input() {
        let (mut test, s1) = setup_near();
        let item = item_of(&run_checkpoint(&mut test, &s1), ItemKind::DeadlineNear);

        let error = settle(&mut test, &s1, &item.id, Outcome::OnTrack, None).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_the_item_is_settled_still_needed_then_it_is_refused_as_invalid_input() {
        let (mut test, s1) = setup_near();
        let item = item_of(&run_checkpoint(&mut test, &s1), ItemKind::DeadlineNear);

        let error = settle(
            &mut test,
            &s1,
            &item.id,
            Outcome::StillNeeded,
            Some("Later."),
        )
        .unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_the_deadline_is_moved_then_the_item_is_resolved() {
        let (mut test, s1) = setup_near();
        let item = item_of(&run_checkpoint(&mut test, &s1), ItemKind::DeadlineNear);
        let why = reason("The review moved.");

        write_on(&mut test, &s1, "e1", |tx, workspace| {
            deadline::set(
                tx,
                workspace,
                &s1,
                "e1",
                "5d",
                Given {
                    reason: Some(&why),
                    replaying: false,
                },
            )
        });

        assert_eq!(
            item_now(&mut test, &s1, &item.id).outcome,
            Some(Outcome::Resolved)
        );
    }

    #[test]
    fn when_the_deadline_is_cleared_then_the_item_is_resolved() {
        let (mut test, s1) = setup_near();
        let item = item_of(&run_checkpoint(&mut test, &s1), ItemKind::DeadlineNear);
        let why = reason("No longer needed by then.");

        write_on(&mut test, &s1, "e1", |tx, workspace| {
            deadline::clear(tx, workspace, &s1, "e1", &why)
        });

        assert_eq!(
            item_now(&mut test, &s1, &item.id).outcome,
            Some(Outcome::Resolved)
        );
    }

    #[test]
    fn when_the_entry_finishes_then_the_item_is_resolved() {
        let (mut test, s1) = setup_near();
        let item = item_of(&run_checkpoint(&mut test, &s1), ItemKind::DeadlineNear);

        write_on(&mut test, &s1, "e1", |tx, workspace| {
            set_status(tx, workspace, &s1, "e1", "done")
        });

        assert_eq!(
            item_now(&mut test, &s1, &item.id).outcome,
            Some(Outcome::Resolved)
        );
    }

    #[test]
    fn when_the_entry_is_touched_then_the_item_stays_pending() {
        let (mut test, s1) = setup_near();
        let item = item_of(&run_checkpoint(&mut test, &s1), ItemKind::DeadlineNear);
        let note = reason("Still on it.");

        write_on(&mut test, &s1, "e1", |tx, workspace| {
            entry::touch_with(tx, workspace, &s1, "e1", &note, ParkGiven::default())
        });

        assert_eq!(item_now(&mut test, &s1, &item.id).outcome, None);
    }
}

mod given_a_deadline_that_has_passed {
    use super::*;

    /// e1 with a deadline an hour away, read two hours later.
    fn setup_passed() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        set(&mut test, &s1, "e1", "1h", None);
        (test, s1)
    }

    #[test]
    fn when_a_checkpoint_runs_then_it_raises_deadline_passed() {
        let (mut test, s1) = setup_passed();

        let checkpoint = after(Duration::hours(2), || run_checkpoint(&mut test, &s1));

        assert_eq!(kinds_of(&checkpoint, "e1"), [ItemKind::DeadlinePassed]);
    }

    #[test]
    fn when_a_checkpoint_raised_deadline_near_before_then_it_raises_deadline_passed_too() {
        let (mut test, s1) = setup_passed();
        run_checkpoint(&mut test, &s1);
        settle_all(&mut test, &s1);

        let checkpoint = after(Duration::hours(2), || run_checkpoint(&mut test, &s1));

        assert_eq!(kinds_of(&checkpoint, "e1"), [ItemKind::DeadlinePassed]);
    }

    #[test]
    fn when_a_second_checkpoint_runs_then_it_raises_no_deadline_passed_again() {
        let (mut test, s1) = setup_passed();
        after(Duration::hours(2), || run_checkpoint(&mut test, &s1));
        after(Duration::hours(2), || settle_all(&mut test, &s1));

        let checkpoint = after(Duration::hours(3), || run_checkpoint(&mut test, &s1));

        assert_eq!(kinds_of(&checkpoint, "e1"), []);
    }

    #[test]
    fn when_the_item_is_raised_then_it_settles_by_moving_the_deadline() {
        let (mut test, s1) = setup_passed();

        let checkpoint = after(Duration::hours(2), || run_checkpoint(&mut test, &s1));

        assert_eq!(
            item_of(&checkpoint, ItemKind::DeadlinePassed)
                .settle
                .as_deref(),
            Some("orcnotes entry deadline set e1 <when> --reason <text> --session s1")
        );
    }

    #[test]
    fn when_the_item_is_raised_then_its_alternatives_are_still_needed_clear_or_finish() {
        let (mut test, s1) = setup_passed();

        let checkpoint = after(Duration::hours(2), || run_checkpoint(&mut test, &s1));

        let item = item_of(&checkpoint, ItemKind::DeadlinePassed);
        assert_eq!(
            item.alternatives,
            [
                format!(
                    "orcnotes checkpoint settle {} --outcome still-needed --note <text> --session s1",
                    item.id
                ),
                "orcnotes entry deadline clear e1 --reason <text> --session s1".to_owned(),
                "orcnotes entry status e1 <done-status> --session s1".to_owned(),
            ]
        );
    }

    #[test]
    fn when_the_item_is_settled_still_needed_with_a_note_then_it_is_settled_still_needed() {
        let (mut test, s1) = setup_passed();
        let checkpoint = after(Duration::hours(2), || run_checkpoint(&mut test, &s1));
        let item = item_of(&checkpoint, ItemKind::DeadlinePassed);

        let settled = after(Duration::hours(2), || {
            settle(
                &mut test,
                &s1,
                &item.id,
                Outcome::StillNeeded,
                Some("Ship it tomorrow."),
            )
        })
        .unwrap();

        assert_eq!(settled.items[0].outcome, Some(Outcome::StillNeeded));
    }

    #[test]
    fn when_the_item_is_settled_on_track_then_it_is_refused_as_invalid_input() {
        let (mut test, s1) = setup_passed();
        let checkpoint = after(Duration::hours(2), || run_checkpoint(&mut test, &s1));
        let item = item_of(&checkpoint, ItemKind::DeadlinePassed);

        let error = after(Duration::hours(2), || {
            settle(&mut test, &s1, &item.id, Outcome::OnTrack, Some("Fine."))
        })
        .unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}

mod given_a_session_with_deadlines {
    use super::*;

    /// e1 due in a day (near), e2 in ten days (later), e3 an hour ago
    /// (passed), and e4 finished with a deadline a day away.
    fn setup_deadlines() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        for title in ["Plan the launch", "Write the notes", "Ship the build"] {
            add_entry(&mut test, &s1, title, "work", "doing");
        }
        set(&mut test, &s1, "e1", "1d", None);
        set(&mut test, &s1, "e2", "10d", None);
        set(&mut test, &s1, "e3", "1h", None);
        set(&mut test, &s1, "e4", "1d", None);
        finish(&mut test, &s1, "e4");
        (test, s1)
    }

    #[test]
    fn when_it_is_shown_then_it_lists_its_near_and_passed_deadlines_soonest_first() {
        let (mut test, _s1) = setup_deadlines();
        let workspace = test.workspace.clone();

        let view = after(Duration::hours(2), || {
            test.read(|tx| session_work::show(tx, &workspace, "s1"))
        });

        let listed: Vec<(&str, Option<DeadlineState>)> = view
            .summary
            .deadlines
            .iter()
            .map(|item| (item.entry.as_str(), item.deadline_state))
            .collect();
        assert_eq!(
            listed,
            [
                ("e3", Some(DeadlineState::Passed)),
                ("e1", Some(DeadlineState::Near))
            ]
        );
    }
}
