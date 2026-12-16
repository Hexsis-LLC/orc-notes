//! A session's retro read and its recorded retros (retro-findings FR-050,
//! FR-051, FR-053, FR-055, FR-056, AC-015): each section of the report with
//! and without data, the window it reads, and the checks a recorded retro's
//! links meet.

mod support;

use orcnotes_core::entry::{self, ChangeNotes, NewEntry};
use orcnotes_core::friction::{self, FrictionKey};
use orcnotes_core::instruction::{self, Cadence, Layer};
use orcnotes_core::next_step::NextStep;
use orcnotes_core::retro::{self, NewLinks, Report, Retro};
use orcnotes_core::session::{self, Session};
use orcnotes_core::{Error, ErrorCode};
use support::{
    TestWorkspace, ack_all, add_done_entry, add_entry, reason, set_status, set_status_because,
};

/// A workspace with the session s1 started and acknowledged, which has
/// opened no checkpoint: the tests write through the core directly.
fn setup() -> (TestWorkspace, Session) {
    let mut test = TestWorkspace::new();
    let workspace = test.workspace.clone();
    let s1 = test.write(|tx| session::start(tx, &workspace, "s1", "claude-code"));
    ack_all(&mut test, "s1");
    (test, s1)
}

/// The report of `session` from its default window, read as the session
/// stands now, since a test may have moved its start.
fn report(test: &mut TestWorkspace, session: &Session) -> Report {
    let workspace = test.workspace.clone();
    test.read(|tx| {
        let session = session::find(tx, &workspace, &session.name)?;
        retro::report(tx, &workspace, &session, None)
    })
}

/// Runs SQL in a write, such as to age rows.
fn sql(test: &mut TestWorkspace, sql: &str) {
    test.write(|tx| Ok(tx.execute_batch(sql)?));
}

/// Moves the session's start a day back, so aged versions fall in its window.
fn start_a_day_ago(test: &mut TestWorkspace) {
    sql(
        test,
        "UPDATE sessions SET created_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-1 day');",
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

/// Moves version `version` of entry `number` to `offset` from now.
fn age_version(test: &mut TestWorkspace, number: i64, version: i64, offset: &str) {
    sql(
        test,
        &format!(
            "UPDATE entry_versions SET written_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{offset}')
              WHERE version = {version}
                AND entry_id = (SELECT id FROM entries WHERE number = {number});"
        ),
    );
}

fn within_a_minute(actual: i64, expected: i64) -> bool {
    (actual - expected).abs() < 60
}

fn record(
    test: &mut TestWorkspace,
    session: &Session,
    summary: &str,
    links: &NewLinks,
) -> Result<Retro, Error> {
    let workspace = test.workspace.clone();
    test.test
        .store
        .write(|tx| retro::record(tx, &workspace, session, summary, links))
}

mod given_a_session_that_has_done_nothing {
    use super::*;

    #[test]
    fn when_its_retro_is_read_then_every_section_is_empty() {
        let (mut test, s1) = setup();
        let read = report(&mut test, &s1);
        assert_eq!(
            (
                read.friction.len(),
                read.refusals.len(),
                read.refusals_without_session,
                read.context_checks.held,
                read.reopened.len(),
                read.corrected.len(),
                read.checkpoints.opened,
                read.instructions_added.len(),
                read.overdue.total_secs,
                read.human_waits.total_secs,
            ),
            (0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
        );
    }

    #[test]
    fn when_its_retro_is_read_then_the_window_starts_when_it_started() {
        let (mut test, s1) = setup();
        let read = report(&mut test, &s1);
        assert_eq!(
            (read.since, read.since_retro),
            (s1.created_at.clone(), None)
        );
    }
}

mod given_a_session_that_recorded_friction_twice {
    use super::*;

    #[test]
    fn when_its_retro_is_read_then_it_reports_the_key_with_both_occurrences() {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();
        for _ in 0..2 {
            test.write(|tx| {
                let key = FrictionKey::new("shell:quote")?;
                friction::add(tx, &workspace, &s1, "shell".parse()?, &key, None)
            });
        }
        let read = report(&mut test, &s1);
        assert_eq!(
            (
                read.friction[0].key.as_str(),
                read.friction[0].kind.as_str(),
                read.friction[0].occurrences,
                read.friction[0].count
            ),
            ("shell:quote", "shell", 2, 2)
        );
    }
}

mod given_refusals_in_the_refusal_log {
    use super::*;

    /// A refusal group as `(code, count, [(command, count)])`.
    type Group = (String, i64, Vec<(String, i64)>);

    /// Two `entry status` refusals and a usage error naming s1, one
    /// refusal naming another session, and one naming none.
    fn setup_refused() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        let id = test.workspace.id;
        sql(
            &mut test,
            &format!(
                "INSERT INTO refusals (code, command, workspace_id, session, refused_at) VALUES
                   ('ENTRY_NOT_FOUND', 'entry status', {id}, 's1', strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                   ('ENTRY_NOT_FOUND', 'entry status', {id}, 's1', strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                   ('USAGE', 'entry next', {id}, 's1', strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                   ('USAGE', 'entry next', {id}, 's2', strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                   ('USAGE', 'entry', {id}, NULL, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));"
            ),
        );
        (test, s1)
    }

    #[test]
    fn when_its_retro_is_read_then_it_groups_the_sessions_refusals_by_code_and_command() {
        let (mut test, s1) = setup_refused();
        let grouped: Vec<Group> = report(&mut test, &s1)
            .refusals
            .into_iter()
            .map(|group| {
                (
                    group.code,
                    group.count,
                    group
                        .commands
                        .into_iter()
                        .map(|command| (command.command, command.count))
                        .collect(),
                )
            })
            .collect();
        assert_eq!(
            grouped,
            vec![
                (
                    "ENTRY_NOT_FOUND".to_owned(),
                    2,
                    vec![("entry status".to_owned(), 2)]
                ),
                ("USAGE".to_owned(), 1, vec![("entry next".to_owned(), 1)]),
            ]
        );
    }

    #[test]
    fn when_its_retro_is_read_then_it_counts_the_refusals_naming_no_session() {
        let (mut test, s1) = setup_refused();
        assert_eq!(report(&mut test, &s1).refusals_without_session, 1);
    }
}

mod given_a_finished_entry {
    use super::*;

    fn setup_done() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        add_done_entry(&mut test, &s1, "build", "work");
        (test, s1)
    }

    #[test]
    fn when_it_is_reopened_then_the_retro_reports_it_with_its_reason() {
        let (mut test, s1) = setup_done();
        let workspace = test.workspace.clone();
        let why = reason("Tests failed.");
        let next = support::next_step();
        test.write(|tx| {
            entry::reopen(
                tx,
                &workspace,
                &s1,
                "e1",
                ChangeNotes::reason(&why).with_next_step(&next),
            )
        });
        let read = report(&mut test, &s1);
        assert_eq!(
            (
                read.reopened[0].entry.as_str(),
                read.reopened[0].reason.as_deref()
            ),
            ("e1", Some("Tests failed."))
        );
    }

    #[test]
    fn when_it_is_moved_back_to_todo_by_entry_status_then_the_retro_reports_it_reopened() {
        let (mut test, s1) = setup_done();
        let workspace = test.workspace.clone();
        test.write(|tx| set_status_because(tx, &workspace, &s1, "e1", "todo", "Tests failed."));
        assert_eq!(report(&mut test, &s1).reopened[0].entry, "e1");
    }

    #[test]
    fn when_it_is_reopened_then_the_retro_reports_no_correction() {
        let (mut test, s1) = setup_done();
        let workspace = test.workspace.clone();
        test.write(|tx| set_status_because(tx, &workspace, &s1, "e1", "todo", "Tests failed."));
        assert!(report(&mut test, &s1).corrected.is_empty());
    }
}

mod given_an_entry_in_doing {
    use super::*;

    fn setup_doing() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        add_entry(&mut test, &s1, "build", "work", "doing");
        (test, s1)
    }

    #[test]
    fn when_it_moves_on_to_waiting_then_the_retro_reports_no_correction() {
        let (mut test, s1) = setup_doing();
        let workspace = test.workspace.clone();
        test.write(|tx| set_status(tx, &workspace, &s1, "e1", "waiting"));
        assert!(report(&mut test, &s1).corrected.is_empty());
    }

    #[test]
    fn when_it_moves_to_waiting_and_back_to_doing_then_the_retro_reports_its_status_moved_back() {
        let (mut test, s1) = setup_doing();
        let workspace = test.workspace.clone();
        test.write(|tx| set_status(tx, &workspace, &s1, "e1", "waiting"));
        test.write(|tx| set_status(tx, &workspace, &s1, "e1", "doing"));
        let read = report(&mut test, &s1);
        assert_eq!(
            (
                read.corrected[0].kind.as_str(),
                read.corrected[0].detail.as_str()
            ),
            (
                "status_moved_back",
                "status moved back from waiting to doing"
            )
        );
    }

    #[test]
    fn when_another_session_takes_it_over_and_replaces_its_next_step_then_the_retro_reports_it() {
        let (mut test, s1) = setup_doing();
        let workspace = test.workspace.clone();
        let s2 = test.write(|tx| session::start(tx, &workspace, "s2", "claude-code"));
        ack_all(&mut test, "s2");
        let why = reason("s2 takes it over.");
        test.write(|tx| entry::move_to_session(tx, &workspace, &s1, "e1", "s2", &why));
        let next = NextStep::new("Ship it.", "agent").unwrap();
        test.write(|tx| {
            entry::set_next_step_with(
                tx,
                &workspace,
                &s2,
                "e1",
                &next,
                orcnotes_core::park::ParkGiven::default(),
            )
        });
        let read = report(&mut test, &s2);
        assert_eq!(
            (
                read.corrected[0].kind.as_str(),
                read.corrected[0].detail.as_str()
            ),
            ("next_step_replaced", "next step replaced by session s2")
        );
    }

    #[test]
    fn when_its_own_session_replaces_its_next_step_then_the_retro_reports_no_correction() {
        let (mut test, s1) = setup_doing();
        let workspace = test.workspace.clone();
        let next = NextStep::new("Ship it.", "agent").unwrap();
        test.write(|tx| {
            entry::set_next_step_with(
                tx,
                &workspace,
                &s1,
                "e1",
                &next,
                orcnotes_core::park::ParkGiven::default(),
            )
        });
        assert!(report(&mut test, &s1).corrected.is_empty());
    }
}

mod given_a_checkpoint_opened_and_settled {
    use super::*;

    #[test]
    fn when_its_retro_is_read_then_it_counts_each_outcome_by_kind() {
        let (mut test, s1) = setup();
        support::settle_first_checkpoint(&mut test, &s1);
        let read = report(&mut test, &s1);
        assert_eq!(
            (
                read.checkpoints.opened,
                read.checkpoints.settled,
                read.checkpoints.outcomes["friction"]["none"]
            ),
            (1, 1, 1)
        );
    }
}

mod given_instructions_added_while_the_session_ran {
    use super::*;

    #[test]
    fn when_its_retro_is_read_then_it_lists_those_that_apply_to_it() {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();
        test.write(|tx| {
            instruction::add(
                tx,
                Layer::Workspace,
                None,
                Some(&workspace),
                "every:150".parse::<Cadence>()?,
                "Run a retro.",
                Some(&s1),
            )
        });
        test.write(|tx| {
            instruction::add(
                tx,
                Layer::Harness,
                Some("codex"),
                None,
                Cadence::Start,
                "Only for Codex.",
                Some(&s1),
            )
        });
        let added: Vec<(String, String, String)> = report(&mut test, &s1)
            .instructions_added
            .into_iter()
            .map(|added| (added.layer, added.cadence, added.text))
            .collect();
        assert_eq!(
            added,
            vec![(
                "workspace".to_owned(),
                "every:150".to_owned(),
                "Run a retro.".to_owned()
            )]
        );
    }
}

mod given_an_entry_in_doing_under_a_one_hour_rule_since_three_hours_ago {
    use super::*;

    fn setup_overdue() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        add_entry(&mut test, &s1, "build", "work", "doing");
        sql(
            &mut test,
            "UPDATE statuses SET check_within_secs = 3600
              WHERE name = 'doing' AND workflow_id = (SELECT id FROM workflows WHERE name = 'work');",
        );
        start_a_day_ago(&mut test);
        age_versions(&mut test, 1, "-3 hours");
        (test, s1)
    }

    #[test]
    fn when_its_retro_is_read_then_its_overdue_time_is_two_hours() {
        let (mut test, s1) = setup_overdue();
        let total = report(&mut test, &s1).overdue.total_secs;
        assert!(within_a_minute(total, 7_200), "{total}");
    }

    #[test]
    fn when_its_retro_is_read_then_it_is_listed_as_still_overdue() {
        let (mut test, s1) = setup_overdue();
        assert!(report(&mut test, &s1).overdue.longest[0].ongoing);
    }
}

mod given_an_entry_under_a_one_hour_rule_parked_until_another_since_three_hours_ago {
    use super::*;

    fn setup_parked() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        add_entry(&mut test, &s1, "build", "work", "doing");
        add_entry(&mut test, &s1, "review", "work", "doing");
        let workspace = test.workspace.clone();
        let park = orcnotes_core::park::ParkGiven {
            wake_on: Some("e2"),
            reason: Some("Waits on the review."),
            ..Default::default()
        };
        let next = NextStep::new("Ship it after the review.", "agent").unwrap();
        test.write(|tx| entry::set_next_step_with(tx, &workspace, &s1, "e1", &next, park));
        sql(
            &mut test,
            "UPDATE statuses SET check_within_secs = 3600
              WHERE name = 'doing' AND workflow_id = (SELECT id FROM workflows WHERE name = 'work');",
        );
        start_a_day_ago(&mut test);
        age_versions(&mut test, 1, "-3 hours");
        (test, s1)
    }

    #[test]
    fn when_its_retro_is_read_while_the_other_is_unfinished_then_its_overdue_time_is_none() {
        let (mut test, s1) = setup_parked();
        assert_eq!(report(&mut test, &s1).overdue.total_secs, 0);
    }

    #[test]
    fn when_the_other_finished_two_hours_ago_then_its_overdue_time_is_one_hour() {
        let (mut test, s1) = setup_parked();
        let workspace = test.workspace.clone();
        test.write(|tx| set_status(tx, &workspace, &s1, "e2", "done"));
        age_versions(&mut test, 2, "-2 hours");
        let total = report(&mut test, &s1).overdue.total_secs;
        assert!(within_a_minute(total, 3_600), "{total}");
    }

    #[test]
    fn when_the_other_finished_two_hours_ago_and_was_reopened_then_its_overdue_time_is_still_one_hour()
     {
        let (mut test, s1) = setup_parked();
        let workspace = test.workspace.clone();
        test.write(|tx| set_status(tx, &workspace, &s1, "e2", "done"));
        age_versions(&mut test, 2, "-2 hours");
        test.write(|tx| {
            set_status_because(tx, &workspace, &s1, "e2", "doing", "The review found more.")
        });
        let total = report(&mut test, &s1).overdue.total_secs;
        assert!(within_a_minute(total, 3_600), "{total}");
    }
}

// A park with a trigger and a revisit time ends at whichever comes first,
// and the rule then counts only the times that had passed, as checkpoints
// and `entry list --overdue` do (review cycle 1, BUG-001).
mod given_an_entry_under_a_one_hour_rule_parked_on_another_with_a_revisit_time_checked_three_hours_ago {
    use super::*;

    /// e1 parked on e2 with a revisit time a day ahead, under a one-hour
    /// rule, and every version of e1 moved three hours back.
    fn setup_parked() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        add_entry(&mut test, &s1, "build", "work", "doing");
        add_entry(&mut test, &s1, "review", "work", "doing");
        let workspace = test.workspace.clone();
        let park = orcnotes_core::park::ParkGiven {
            wake_on: Some("e2"),
            revisit: Some("1d"),
            reason: Some("Waits on the review, or tomorrow."),
            ..Default::default()
        };
        let next = NextStep::new("Ship it after the review.", "agent").unwrap();
        test.write(|tx| entry::set_next_step_with(tx, &workspace, &s1, "e1", &next, park));
        sql(
            &mut test,
            "UPDATE statuses SET check_within_secs = 3600
              WHERE name = 'doing' AND workflow_id = (SELECT id FROM workflows WHERE name = 'work');",
        );
        start_a_day_ago(&mut test);
        age_versions(&mut test, 1, "-3 hours");
        (test, s1)
    }

    /// Finishes e2 and moves its versions to `offset` from now.
    fn finish_e2(test: &mut TestWorkspace, s1: &Session, offset: &str) {
        let workspace = test.workspace.clone();
        test.write(|tx| set_status(tx, &workspace, s1, "e2", "done"));
        age_versions(test, 2, offset);
    }

    #[test]
    fn when_the_other_finished_two_hours_ago_then_its_overdue_time_is_one_hour() {
        let (mut test, s1) = setup_parked();
        finish_e2(&mut test, &s1, "-2 hours");

        let total = report(&mut test, &s1).overdue.total_secs;

        assert!(within_a_minute(total, 3_600), "{total}");
    }

    #[test]
    fn when_the_other_finished_two_hours_ago_then_it_is_listed_as_still_overdue() {
        let (mut test, s1) = setup_parked();
        finish_e2(&mut test, &s1, "-2 hours");

        let report = report(&mut test, &s1);

        assert!(report.overdue.longest[0].ongoing);
    }

    #[test]
    fn when_its_revisit_time_passed_three_hours_ago_and_the_other_finished_an_hour_ago_then_its_overdue_time_is_one_hour()
     {
        let (mut test, s1) = setup_parked();
        sql(
            &mut test,
            "UPDATE entries SET revisit_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-3 hours')
              WHERE number = 1;
             UPDATE entry_versions
                SET snapshot = json_set(snapshot, '$.revisit_at',
                                        strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-3 hours'))
              WHERE entry_id = (SELECT id FROM entries WHERE number = 1)
                AND json_extract(snapshot, '$.revisit_at') IS NOT NULL;",
        );
        finish_e2(&mut test, &s1, "-1 hours");

        let total = report(&mut test, &s1).overdue.total_secs;

        // Overdue from the revisit time plus the rule, two hours ago, until
        // e2 finished an hour ago; then from the finish plus the rule, now.
        assert!(within_a_minute(total, 3_600), "{total}");
    }
}

// An earlier park on the trigger ended when the trigger finished; parking
// on it again after it was reopened leaves that span overdue (review round 2
// of #228, L5).
mod given_an_entry_under_a_one_hour_rule_parked_on_another_five_hours_ago {
    use super::*;

    /// e1 parked on e2 with the same step and reason, as a write of `test`.
    fn park_e1_on_e2(test: &mut TestWorkspace, s1: &Session) {
        let workspace = test.workspace.clone();
        let park = orcnotes_core::park::ParkGiven {
            wake_on: Some("e2"),
            reason: Some("Waits on the review."),
            ..Default::default()
        };
        let next = NextStep::new("Ship it after the review.", "agent").unwrap();
        test.write(|tx| entry::set_next_step_with(tx, &workspace, s1, "e1", &next, park));
    }

    #[test]
    fn when_the_other_finished_four_hours_ago_was_reopened_and_e1_parked_on_it_again_two_hours_ago_then_e1s_overdue_time_is_one_hour()
     {
        let (mut test, s1) = setup();
        add_entry(&mut test, &s1, "build", "work", "doing");
        add_entry(&mut test, &s1, "review", "work", "doing");
        park_e1_on_e2(&mut test, &s1);
        sql(
            &mut test,
            "UPDATE statuses SET check_within_secs = 3600
              WHERE name = 'doing' AND workflow_id = (SELECT id FROM workflows WHERE name = 'work');",
        );
        start_a_day_ago(&mut test);
        age_versions(&mut test, 1, "-5 hours");
        age_versions(&mut test, 2, "-5 hours");
        let workspace = test.workspace.clone();
        test.write(|tx| set_status(tx, &workspace, &s1, "e2", "done"));
        age_version(&mut test, 2, 2, "-4 hours");
        test.write(|tx| {
            set_status_because(tx, &workspace, &s1, "e2", "doing", "The review found more.")
        });
        age_version(&mut test, 2, 3, "-3 hours");
        park_e1_on_e2(&mut test, &s1);
        age_version(&mut test, 1, 3, "-2 hours");

        let e1 = report(&mut test, &s1)
            .overdue
            .longest
            .iter()
            .find(|time| time.entry == "e1")
            .map_or(0, |time| time.secs);

        assert!(within_a_minute(e1, 3_600), "{e1}");
    }
}

/// Gives `doing` in the `work` workflow a one-hour staleness rule.
fn one_hour_rule_on_doing(test: &mut TestWorkspace) {
    sql(
        test,
        "UPDATE statuses SET check_within_secs = 3600
          WHERE name = 'doing' AND workflow_id = (SELECT id FROM workflows WHERE name = 'work');",
    );
}

/// Moves entry `number`'s last check to `offset` from now.
fn age_check(test: &mut TestWorkspace, number: i64, offset: &str) {
    sql(
        test,
        &format!(
            "UPDATE entries SET checked_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{offset}')
              WHERE number = {number};"
        ),
    );
}

/// The entries `entry list --overdue` lists, with how long each is overdue.
fn listed_overdue(test: &mut TestWorkspace) -> Vec<(String, i64)> {
    let workspace = test.workspace.clone();
    test.read(|tx| {
        orcnotes_core::staleness::list_overdue(tx, &workspace, &entry::ListFilter::default())
    })
    .into_iter()
    .map(|item| (item.entry.id, item.overdue_by))
    .collect()
}

/// The entries the retro lists as still overdue.
fn still_overdue(report: &Report) -> Vec<String> {
    report
        .overdue
        .longest
        .iter()
        .filter(|time| time.ongoing)
        .map(|time| time.entry.clone())
        .collect()
}

// A deadline write records a version but isn't a check, so the retro counts
// the rule from the last check before it, as `entry list --overdue` does
// (review cycle 2, BUG-001).
mod given_an_entry_under_a_one_hour_rule_checked_ninety_minutes_ago_whose_deadline_was_set_forty_minutes_ago {
    use super::*;

    /// e1 in `doing` under a one-hour rule, checked 90 minutes ago, with a
    /// deadline set 40 minutes ago.
    fn setup_deadline() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        add_entry(&mut test, &s1, "build", "work", "doing");
        one_hour_rule_on_doing(&mut test);
        start_a_day_ago(&mut test);
        age_versions(&mut test, 1, "-90 minutes");
        age_check(&mut test, 1, "-90 minutes");
        let workspace = test.workspace.clone();
        test.write(|tx| {
            orcnotes_core::deadline::set(
                tx,
                &workspace,
                &s1,
                "e1",
                "3d",
                orcnotes_core::deadline::Given::default(),
            )
        });
        age_version(&mut test, 1, 2, "-40 minutes");
        (test, s1)
    }

    #[test]
    fn when_its_retro_is_read_then_its_overdue_time_is_how_long_entry_list_overdue_has_listed_it() {
        let (mut test, s1) = setup_deadline();

        let total = report(&mut test, &s1).overdue.total_secs;
        let listed = listed_overdue(&mut test);

        // Overdue from the check plus the rule, 30 minutes ago.
        assert!(
            listed.len() == 1 && within_a_minute(total, listed[0].1),
            "retro {total}, listed {listed:?}"
        );
    }

    #[test]
    fn when_its_retro_is_read_then_it_is_listed_as_still_overdue_as_entry_list_overdue_lists_it() {
        let (mut test, s1) = setup_deadline();

        let report = report(&mut test, &s1);
        let listed: Vec<String> = listed_overdue(&mut test)
            .into_iter()
            .map(|(id, _)| id)
            .collect();

        assert_eq!(
            (still_overdue(&report), listed),
            (vec!["e1".to_owned()], vec!["e1".to_owned()])
        );
    }
}

// A link write records a version but isn't a check (ADR 0005, amended).
mod given_an_entry_under_a_one_hour_rule_checked_ninety_minutes_ago_and_linked_forty_minutes_ago {
    use super::*;

    /// e1 in `doing` under a one-hour rule, checked 90 minutes ago, blocked
    /// by e2 since 40 minutes ago.
    fn setup_linked() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        add_entry(&mut test, &s1, "build", "work", "doing");
        add_entry(&mut test, &s1, "review", "work", "doing");
        one_hour_rule_on_doing(&mut test);
        start_a_day_ago(&mut test);
        age_versions(&mut test, 1, "-90 minutes");
        age_check(&mut test, 1, "-90 minutes");
        let workspace = test.workspace.clone();
        test.write(|tx| {
            orcnotes_core::link::link(
                tx,
                &workspace,
                &s1,
                "e1",
                orcnotes_core::link::LinkKind::BlockedBy,
                "e2",
            )
        });
        age_version(&mut test, 1, 2, "-40 minutes");
        (test, s1)
    }

    #[test]
    fn when_its_retro_is_read_then_its_overdue_time_is_how_long_entry_list_overdue_has_listed_it() {
        let (mut test, s1) = setup_linked();

        let total = report(&mut test, &s1).overdue.total_secs;
        let listed = listed_overdue(&mut test);

        assert!(
            listed.len() == 1 && within_a_minute(total, listed[0].1),
            "retro {total}, listed {listed:?}"
        );
    }
}

// Unlinking an entry's trigger ends its park without a check, so the entry
// is overdue at once when its last check is older than its rule (review
// cycle 2, BUG-001).
mod given_an_entry_under_a_one_hour_rule_parked_on_another_checked_three_hours_ago_and_unlinked_from_it_half_an_hour_ago {
    use super::*;

    /// e1 parked on e2 with no revisit time, under a one-hour rule, checked
    /// three hours ago, and unlinked from e2 half an hour ago.
    fn setup_unlinked() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        add_entry(&mut test, &s1, "build", "work", "doing");
        add_entry(&mut test, &s1, "review", "work", "doing");
        let workspace = test.workspace.clone();
        let park = orcnotes_core::park::ParkGiven {
            wake_on: Some("e2"),
            reason: Some("Waits on the review."),
            ..Default::default()
        };
        let next = NextStep::new("Ship it after the review.", "agent").unwrap();
        test.write(|tx| entry::set_next_step_with(tx, &workspace, &s1, "e1", &next, park));
        one_hour_rule_on_doing(&mut test);
        start_a_day_ago(&mut test);
        age_versions(&mut test, 1, "-3 hours");
        age_check(&mut test, 1, "-3 hours");
        test.write(|tx| {
            orcnotes_core::link::unlink(
                tx,
                &workspace,
                &s1,
                "e1",
                orcnotes_core::link::LinkKind::BlockedBy,
                Some("e2"),
                &reason("The review isn't needed."),
            )
        });
        age_version(&mut test, 1, 3, "-30 minutes");
        (test, s1)
    }

    #[test]
    fn when_its_retro_is_read_then_its_overdue_time_runs_from_the_unlink() {
        let (mut test, s1) = setup_unlinked();

        let total = report(&mut test, &s1).overdue.total_secs;

        // The retro agrees with `entry list --overdue` on the span the
        // session was held overdue, which starts at the unlink: e1 was
        // parked before it, and FR-010 counts no parked time. The list's two
        // hours are how long ago the rule ran out, counted from the check.
        assert!(within_a_minute(total, 1_800), "{total}");
    }

    #[test]
    fn when_its_retro_is_read_then_it_is_listed_as_still_overdue_as_entry_list_overdue_lists_it() {
        let (mut test, s1) = setup_unlinked();

        let report = report(&mut test, &s1);
        let listed: Vec<String> = listed_overdue(&mut test)
            .into_iter()
            .map(|(id, _)| id)
            .collect();

        assert_eq!(
            (still_overdue(&report), listed),
            (vec!["e1".to_owned()], vec!["e1".to_owned()])
        );
    }
}

// A deadline write on a parked entry keeps its trigger and isn't a check, so
// the unlink after it still counts from the check before both (round 1 of
// #254, probe P2).
mod given_an_entry_under_a_one_hour_rule_parked_on_another_and_checked_three_hours_ago_whose_deadline_was_set_fifty_minutes_ago {
    use super::*;

    /// e1 parked on e2 with no revisit time, under a one-hour rule, checked
    /// three hours ago, with a deadline set 50 minutes ago.
    fn setup_deadline() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        add_entry(&mut test, &s1, "build", "work", "doing");
        add_entry(&mut test, &s1, "review", "work", "doing");
        let workspace = test.workspace.clone();
        let park = orcnotes_core::park::ParkGiven {
            wake_on: Some("e2"),
            reason: Some("Waits on the review."),
            ..Default::default()
        };
        let next = NextStep::new("Ship it after the review.", "agent").unwrap();
        test.write(|tx| entry::set_next_step_with(tx, &workspace, &s1, "e1", &next, park));
        one_hour_rule_on_doing(&mut test);
        start_a_day_ago(&mut test);
        age_versions(&mut test, 1, "-3 hours");
        age_check(&mut test, 1, "-3 hours");
        test.write(|tx| {
            orcnotes_core::deadline::set(
                tx,
                &workspace,
                &s1,
                "e1",
                "3d",
                orcnotes_core::deadline::Given::default(),
            )
        });
        age_version(&mut test, 1, 3, "-50 minutes");
        (test, s1)
    }

    /// Unlinks e1 from e2 and moves that version half an hour back.
    fn unlink_half_an_hour_ago(test: &mut TestWorkspace, s1: &Session) {
        let workspace = test.workspace.clone();
        test.write(|tx| {
            orcnotes_core::link::unlink(
                tx,
                &workspace,
                s1,
                "e1",
                orcnotes_core::link::LinkKind::BlockedBy,
                Some("e2"),
                &reason("The review isn't needed."),
            )
        });
        age_version(test, 1, 4, "-30 minutes");
    }

    #[test]
    fn when_it_was_unlinked_from_the_other_half_an_hour_ago_then_its_overdue_time_runs_from_the_unlink()
     {
        let (mut test, s1) = setup_deadline();
        unlink_half_an_hour_ago(&mut test, &s1);

        let total = report(&mut test, &s1).overdue.total_secs;

        // The span the session was held overdue starts at the unlink: e1 was
        // parked before it, and FR-010 counts no parked time.
        assert!(within_a_minute(total, 1_800), "{total}");
    }

    #[test]
    fn when_it_was_unlinked_from_the_other_half_an_hour_ago_then_it_is_listed_as_still_overdue_as_entry_list_overdue_lists_it()
     {
        let (mut test, s1) = setup_deadline();
        unlink_half_an_hour_ago(&mut test, &s1);

        let report = report(&mut test, &s1);
        let listed: Vec<String> = listed_overdue(&mut test)
            .into_iter()
            .map(|(id, _)| id)
            .collect();

        assert_eq!(
            (still_overdue(&report), listed),
            (vec!["e1".to_owned()], vec!["e1".to_owned()])
        );
    }
}

// A park written with the next step the entry has is a check, even when it
// adds the trigger's "blocked by" link, and so is clearing it that way: the
// retro restarts the rule at each, as the last check does.
mod given_an_entry_under_a_one_hour_rule_added_a_hundred_minutes_ago_and_parked_on_another_with_its_next_step_eighty_minutes_ago {
    use super::*;

    /// Writes e1's next step again with `park`, as a write of `test`.
    fn next_again(test: &mut TestWorkspace, s1: &Session, park: orcnotes_core::park::ParkGiven) {
        let workspace = test.workspace.clone();
        let next = support::next_step();
        test.write(|tx| entry::set_next_step_with(tx, &workspace, s1, "e1", &next, park));
    }

    /// e1 added 100 minutes ago under a one-hour rule, and parked on e2 80
    /// minutes ago by a write of the next step it has.
    fn setup_parked() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        add_entry(&mut test, &s1, "build", "work", "doing");
        add_entry(&mut test, &s1, "review", "work", "doing");
        one_hour_rule_on_doing(&mut test);
        start_a_day_ago(&mut test);
        age_versions(&mut test, 1, "-100 minutes");
        let park = orcnotes_core::park::ParkGiven {
            wake_on: Some("e2"),
            reason: Some("Waits on the review."),
            ..Default::default()
        };
        next_again(&mut test, &s1, park);
        age_version(&mut test, 1, 2, "-80 minutes");
        age_check(&mut test, 1, "-80 minutes");
        (test, s1)
    }

    #[test]
    fn when_it_was_unlinked_from_the_other_half_an_hour_ago_then_its_overdue_time_is_how_long_entry_list_overdue_has_listed_it()
     {
        let (mut test, s1) = setup_parked();
        let workspace = test.workspace.clone();
        test.write(|tx| {
            orcnotes_core::link::unlink(
                tx,
                &workspace,
                &s1,
                "e1",
                orcnotes_core::link::LinkKind::BlockedBy,
                Some("e2"),
                &reason("The review isn't needed."),
            )
        });
        age_version(&mut test, 1, 3, "-30 minutes");

        let total = report(&mut test, &s1).overdue.total_secs;
        let listed = listed_overdue(&mut test);

        // Overdue from the park plus the rule, 20 minutes ago.
        assert!(
            listed.len() == 1 && within_a_minute(total, listed[0].1),
            "retro {total}, listed {listed:?}"
        );
    }

    #[test]
    fn when_its_next_step_cleared_its_park_half_an_hour_ago_then_its_overdue_time_is_none_as_entry_list_overdue_lists_none()
     {
        let (mut test, s1) = setup_parked();
        next_again(&mut test, &s1, orcnotes_core::park::ParkGiven::default());
        age_version(&mut test, 1, 3, "-30 minutes");
        age_check(&mut test, 1, "-30 minutes");

        let total = report(&mut test, &s1).overdue.total_secs;
        let listed = listed_overdue(&mut test);

        assert_eq!((total, listed), (0, vec![]));
    }
}

mod given_an_entry_waiting_on_the_human_since_two_hours_ago {
    use super::*;

    fn setup_waiting() -> (TestWorkspace, Session) {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();
        let new = NewEntry {
            title: "approve".to_owned(),
            workflow: "work".to_owned(),
            status: "needs-human".to_owned(),
            next_step: Some(NextStep::new("Approve the plan.", "human").unwrap()),
            human_note: Some(support::human_note("Approve the plan.")),
            ..Default::default()
        };
        test.write(|tx| entry::add(tx, &workspace, &s1, &new));
        start_a_day_ago(&mut test);
        age_versions(&mut test, 1, "-2 hours");
        (test, s1)
    }

    #[test]
    fn when_its_retro_is_read_then_the_human_waited_two_hours() {
        let (mut test, s1) = setup_waiting();
        let total = report(&mut test, &s1).human_waits.total_secs;
        assert!(within_a_minute(total, 7_200), "{total}");
    }

    #[test]
    fn when_its_retro_is_read_then_it_still_waits() {
        let (mut test, s1) = setup_waiting();
        assert!(report(&mut test, &s1).human_waits.longest[0].ongoing);
    }

    #[test]
    fn when_the_agent_takes_its_step_back_then_it_no_longer_waits() {
        let (mut test, s1) = setup_waiting();
        let workspace = test.workspace.clone();
        test.write(|tx| set_status(tx, &workspace, &s1, "e1", "doing"));
        assert!(!report(&mut test, &s1).human_waits.longest[0].ongoing);
    }
}

mod given_a_recorded_retro {
    use super::*;

    fn setup_recorded() -> (TestWorkspace, Session, Retro) {
        let (mut test, s1) = setup();
        add_entry(&mut test, &s1, "build", "work", "doing");
        let links = NewLinks {
            issues: vec!["https://github.com/o/r/issues/1".to_owned()],
            entries: vec!["e1".to_owned()],
            ..Default::default()
        };
        let recorded = record(&mut test, &s1, "Found the quoting slip.", &links).unwrap();
        (test, s1, recorded)
    }

    #[test]
    fn when_it_is_recorded_then_it_is_r1() {
        assert_eq!(setup_recorded().2.id, "r1");
    }

    #[test]
    fn when_it_is_recorded_then_it_covers_the_window_from_the_sessions_start() {
        let (_, s1, recorded) = setup_recorded();
        assert_eq!(recorded.since, s1.created_at);
    }

    #[test]
    fn when_the_retro_is_read_next_then_it_starts_from_the_recorded_retro() {
        let (mut test, s1, recorded) = setup_recorded();
        let read = report(&mut test, &s1);
        assert_eq!(
            (read.since, read.since_retro),
            (recorded.recorded_at, Some("r1".to_owned()))
        );
    }

    #[test]
    fn when_the_retros_are_listed_then_it_carries_its_links() {
        let (mut test, s1, _) = setup_recorded();
        let listed = test.read(|tx| retro::list(tx, &s1));
        assert_eq!(
            (
                listed[0].links.issues.clone(),
                listed[0].links.entries.clone()
            ),
            (
                vec!["https://github.com/o/r/issues/1".to_owned()],
                vec!["e1".to_owned()]
            )
        );
    }

    #[test]
    fn when_another_is_recorded_then_it_is_r2() {
        let (mut test, s1, _) = setup_recorded();
        let again = record(&mut test, &s1, "Nothing more.", &NewLinks::default()).unwrap();
        assert_eq!(again.id, "r2");
    }
}

mod given_a_session_recording_a_retro {
    use super::*;

    fn refused(summary: &str, links: NewLinks) -> ErrorCode {
        let (mut test, s1) = setup();
        record(&mut test, &s1, summary, &links).unwrap_err().code
    }

    #[test]
    fn when_its_summary_is_blank_then_it_is_refused_as_invalid_input() {
        assert_eq!(refused("  ", NewLinks::default()), ErrorCode::InvalidInput);
    }

    #[test]
    fn when_its_summary_is_2001_characters_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            refused(&"a".repeat(2001), NewLinks::default()),
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_an_issue_isnt_an_https_url_then_it_is_refused_as_invalid_input() {
        let links = NewLinks {
            issues: vec!["http://github.com/o/r/issues/1".to_owned()],
            ..Default::default()
        };
        assert_eq!(refused("Found it.", links), ErrorCode::InvalidInput);
    }

    #[test]
    fn when_an_issue_is_named_twice_then_it_is_refused_as_invalid_input() {
        let issue = "https://github.com/o/r/issues/1".to_owned();
        let links = NewLinks {
            issues: vec![issue.clone(), issue],
            ..Default::default()
        };
        assert_eq!(refused("Found it.", links), ErrorCode::InvalidInput);
    }

    #[test]
    fn when_an_entry_doesnt_exist_then_it_is_refused_as_entry_not_found() {
        let links = NewLinks {
            entries: vec!["e9".to_owned()],
            ..Default::default()
        };
        assert_eq!(refused("Found it.", links), ErrorCode::EntryNotFound);
    }

    #[test]
    fn when_an_instruction_applies_only_to_another_harness_then_it_is_refused_as_not_found() {
        let (mut test, s1) = setup();
        let codex = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Harness,
                Some("codex"),
                None,
                Cadence::Start,
                "Only for Codex.",
                None,
            )
        });
        let links = NewLinks {
            instructions: vec![codex.id],
            ..Default::default()
        };
        let code = record(&mut test, &s1, "Found it.", &links)
            .unwrap_err()
            .code;
        assert_eq!(code, ErrorCode::InstructionNotFound);
    }

    #[test]
    fn when_an_entry_belongs_to_another_session_then_it_is_refused() {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();
        let s2 = test.write(|tx| session::start(tx, &workspace, "s2", "claude-code"));
        ack_all(&mut test, "s2");
        add_entry(&mut test, &s2, "theirs", "work", "doing");
        let links = NewLinks {
            entries: vec!["e1".to_owned()],
            ..Default::default()
        };
        assert!(record(&mut test, &s1, "Found it.", &links).is_err());
    }
}
