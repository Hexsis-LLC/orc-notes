//! Checkpoints open on the combined cadence, at the first session write that
//! brings one due, or at once with `checkpoint run`, and raise one item per
//! thing that may have slipped: one per entry in FR-034's priority, each
//! open fog item, each covered log line without a follow-up, and the
//! friction question (spec FR-032 to FR-034, AC-031 to AC-033, AC-039,
//! AC-043; ADR 0010). Tests age rows with SQL rather than a clock.

mod support;

use orcnotes_core::checkpoint::{self, Checkpoint, CheckpointDue, ItemKind, OpenedBy};
use orcnotes_core::entry::{self, EntryEdit};
use orcnotes_core::session::Session;
use orcnotes_core::session_work::{self, WriteOptions, Written};
use orcnotes_core::types::StalenessRule;
use orcnotes_core::workflow::{self, StatusChange};
use orcnotes_core::{ErrorCode, clock, fog, log};
use support::{
    TestWorkspace, add_entry, log_write, session_without_checkpoint, settle_checkpoints_by_sql,
};

const MINUTE: i64 = 60;

mod given_a_new_session {
    use super::*;

    mod when_it_makes_its_first_session_write {
        use super::*;

        fn act() -> (Written<()>, TestWorkspace) {
            let (mut test, s1) = fresh("s1");
            let written = log_line(&mut test, &s1, "first line", &[]);
            (written, test)
        }

        #[test]
        fn then_it_opens_c1() {
            assert_eq!(act().0.checkpoint.map(|due| due.id), Some("c1".to_owned()));
        }

        #[test]
        fn then_c1_opened_on_the_cadence() {
            assert_eq!(
                act().0.checkpoint.map(|due| due.opened_reason),
                Some(OpenedBy::Cadence)
            );
        }

        #[test]
        fn then_the_write_itself_succeeds() {
            let (_, mut test) = act();
            assert_eq!(line_count(&mut test), 1);
        }

        #[test]
        fn then_the_write_is_counted() {
            let (_, mut test) = act();
            assert_eq!(write_count(&mut test, "s1"), 1);
        }

        #[test]
        fn then_its_items_are_stored_as_pending() {
            let (_, mut test) = act();
            let open = open_checkpoint(&mut test, "s1").unwrap();
            assert_eq!(open.pending().count(), open.items.len());
        }
    }
}

mod given_a_session_whose_last_checkpoint_was_settled_25_minutes_ago {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = fresh("s1");
        log_line(&mut test, &s1, "opens c1", &[]);
        settle_all_by_sql(&mut test, &s1, 25 * MINUTE);
        (test, s1)
    }

    #[test]
    fn when_it_makes_its_ninth_write_since_c1_opened_then_none_opens() {
        let (mut test, s1) = setup();
        let opened = writes(&mut test, &s1, 9);

        assert_eq!(opened.last().unwrap().clone(), None);
    }

    mod when_it_makes_its_tenth_write_since_c1_opened {
        use super::*;

        fn act() -> Vec<Option<CheckpointDue>> {
            let (mut test, s1) = setup();
            writes(&mut test, &s1, 10)
        }

        #[test]
        fn then_the_tenth_opens_c2() {
            assert_eq!(
                act().last().unwrap().as_ref().map(|due| due.id.as_str()),
                Some("c2")
            );
        }

        #[test]
        fn then_c2_lists_its_items() {
            let due = act().pop().unwrap().unwrap();
            assert!(
                due.items.iter().any(|item| item.kind == ItemKind::Friction),
                "{due:?}"
            );
        }
    }
}

mod given_a_session_whose_last_checkpoint_was_settled_5_minutes_ago {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = fresh("s1");
        log_line(&mut test, &s1, "opens c1", &[]);
        settle_all_by_sql(&mut test, &s1, 5 * MINUTE);
        (test, s1)
    }

    #[test]
    fn when_it_makes_its_tenth_write_since_c1_opened_then_none_opens() {
        let (mut test, s1) = setup();
        let opened = writes(&mut test, &s1, 10);

        assert_eq!(opened.last().unwrap().clone(), None);
    }

    #[test]
    fn when_20_minutes_have_passed_then_its_next_write_opens_c2() {
        let (mut test, s1) = setup();
        writes(&mut test, &s1, 10);
        age_settlement(&mut test, &s1, 20 * MINUTE);

        let opened = writes(&mut test, &s1, 1);

        assert_eq!(opened[0].as_ref().map(|due| due.id.as_str()), Some("c2"));
    }
}

mod given_a_session_with_a_checkpoint_open {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = fresh("s1");
        log_line(&mut test, &s1, "opens c1", &[]);
        (test, s1)
    }

    #[test]
    fn when_it_records_friction_ten_times_then_none_opens() {
        let (mut test, s1) = setup();
        test.write(|tx| {
            tx.execute(
                "UPDATE checkpoints SET opened_at = ?1",
                [clock::seconds_ago(DAY)],
            )?;
            Ok(())
        });
        let workspace = test.workspace.clone();

        let opened: Vec<Option<CheckpointDue>> = (0..10)
            .map(|n| {
                test.write(|tx| {
                    let key = orcnotes_core::friction::FrictionKey::new(&format!("tool-gap:{n}"))?;
                    session_work::session_write(
                        tx,
                        &workspace,
                        &s1,
                        &WriteOptions::skipping_checkpoint(),
                        || {
                            orcnotes_core::friction::add(
                                tx,
                                &workspace,
                                &s1,
                                orcnotes_core::friction::FrictionKind::ToolGap,
                                &key,
                                None,
                            )
                        },
                    )
                })
                .checkpoint
            })
            .collect();

        assert!(opened.iter().all(Option::is_none), "{opened:?}");
    }

    mod when_checkpoint_run_runs {
        use super::*;

        fn act() -> (orcnotes_core::Error, TestWorkspace) {
            let (mut test, s1) = setup();
            let workspace = test.workspace.clone();
            let error = test.write_err(|tx| checkpoint::run(tx, &workspace, &s1));
            (error, test)
        }

        #[test]
        fn then_it_is_refused_as_checkpoint_pending() {
            assert_eq!(act().0.code, ErrorCode::CheckpointPending);
        }

        #[test]
        fn then_the_message_gives_each_items_settle_command() {
            let message = act().0.message;
            assert!(
                message.contains("`orcnotes checkpoint settle c1.2 --outcome none --session s1`"),
                "{message}"
            );
        }

        #[test]
        fn then_no_checkpoint_opens() {
            let (_, mut test) = act();
            assert_eq!(checkpoint_count(&mut test), 1);
        }
    }
}

mod given_a_session_ten_writes_past_its_settled_checkpoint {
    use super::*;

    /// c1 opened at s1's first write and was settled a minute ago, too
    /// recently for the nine writes since to open another.
    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = fresh("s1");
        log_line(&mut test, &s1, "opens c1", &[]);
        settle_all_by_sql(&mut test, &s1, MINUTE);
        writes(&mut test, &s1, 9);
        (test, s1)
    }

    mod when_checkpoint_run_runs {
        use super::*;

        fn act() -> (Checkpoint, TestWorkspace, Session) {
            let (mut test, s1) = setup();
            let workspace = test.workspace.clone();
            let opened = test.write(|tx| checkpoint::run(tx, &workspace, &s1));
            (opened, test, s1)
        }

        #[test]
        fn then_it_opens_c2_at_once() {
            assert_eq!(act().0.id, "c2");
        }

        #[test]
        fn then_c2_opened_by_run() {
            assert_eq!(act().0.opened_reason, OpenedBy::Run);
        }

        #[test]
        fn then_it_isnt_counted_as_a_write() {
            let (_, mut test, _) = act();
            assert_eq!(write_count(&mut test, "s1"), 10);
        }

        #[test]
        fn then_it_restarts_the_cadence() {
            let (_, mut test, s1) = act();
            settle_all_by_sql(&mut test, &s1, DAY);

            let opened = writes(&mut test, &s1, 9);

            assert!(opened.iter().all(Option::is_none), "{opened:?}");
        }
    }
}

mod given_a_session_with_an_entry_named_by_a_new_line_open_fog_and_a_bare_line {
    use super::*;

    /// s1 holds e1, settled c1, then one line naming e1 written after the
    /// entry last changed, an open fog item, and a line with no follow-up;
    /// the next checkpoint is due.
    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = fresh("s1");
        add_entry(&mut test, &s1, "ship", "work", "todo");
        log_line(&mut test, &s1, "opens c1", &[]);
        settle_all_by_sql(&mut test, &s1, DAY);
        age_entry(&mut test, 1, MINUTE);
        let workspace = test.workspace.clone();
        test.write(|tx| fog::add(tx, &workspace, &s1, "Which DB?", None));
        log_line(&mut test, &s1, "Looked at e1", &["e1"]);
        writes(&mut test, &s1, 8);
        (test, s1)
    }

    mod when_its_next_write_opens_c2 {
        use super::*;

        fn act() -> CheckpointDue {
            let (mut test, s1) = setup();
            log_line(&mut test, &s1, "Will check CI later", &[])
                .checkpoint
                .unwrap()
        }

        #[test]
        fn then_it_raises_entry_not_updated_for_e1() {
            assert_eq!(kind_of(&act(), Some("e1")), Some(ItemKind::EntryNotUpdated));
        }

        #[test]
        fn then_it_raises_open_fog_for_the_fog_item() {
            assert_eq!(kind_of(&act(), Some("f1")), Some(ItemKind::OpenFog));
        }

        #[test]
        fn then_it_raises_a_log_line_item_for_each_line_since_c1() {
            let texts: Vec<String> = act()
                .items
                .into_iter()
                .filter(|item| item.kind == ItemKind::LogLine)
                .map(|item| item.text)
                .collect();
            assert!(
                texts.contains(&"Looked at e1".to_owned())
                    && texts.contains(&"Will check CI later".to_owned())
                    && !texts.contains(&"opens c1".to_owned()),
                "{texts:?}"
            );
        }

        #[test]
        fn then_it_raises_exactly_one_friction_item() {
            let friction = act()
                .items
                .iter()
                .filter(|item| item.kind == ItemKind::Friction)
                .count();
            assert_eq!(friction, 1);
        }
    }
}

mod given_a_drifting_entry_named_by_a_new_line {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = fresh("s1");
        add_entry(&mut test, &s1, "ship", "work", "todo");
        log_line(&mut test, &s1, "opens c1", &[]);
        settle_all_by_sql(&mut test, &s1, DAY);
        age_entry(&mut test, 1, MINUTE);
        for text in ["one", "two", "three"] {
            log_line(&mut test, &s1, text, &["e1"]);
        }
        writes(&mut test, &s1, 6);
        (test, s1)
    }

    #[test]
    fn when_the_next_write_opens_c2_then_e1_gets_one_item_of_kind_drifting() {
        let (mut test, s1) = setup();

        let due = log_line(&mut test, &s1, "opens c2", &[])
            .checkpoint
            .unwrap();

        let kinds: Vec<ItemKind> = due
            .items
            .iter()
            .filter(|item| item.subject.as_deref() == Some("e1"))
            .map(|item| item.kind)
            .collect();
        assert_eq!(kinds, vec![ItemKind::Drifting]);
    }
}

mod given_entries_that_each_qualify_for_a_different_kind {
    use super::*;

    /// `doing` is checked within a day. s1 holds e1 in `doing` last checked
    /// two days ago (overdue, and named by a new line), e2 with no next step,
    /// e3 whose body changed after its next step, and e4, which nothing
    /// raises.
    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = fresh("s1");
        let workspace = test.workspace.clone();
        test.write(|tx| {
            let change = StatusChange {
                check_within: Some(StalenessRule::from_secs(DAY)?),
                ..Default::default()
            };
            workflow::set_status(tx, &workspace, &s1, "work", "doing", change)
        });
        for title in ["overdue", "missing", "stale", "fine"] {
            let status = if title == "overdue" { "doing" } else { "todo" };
            add_entry(&mut test, &s1, title, "work", status);
        }
        test.write(|tx| {
            entry::edit(
                tx,
                &workspace,
                &s1,
                "e3",
                &EntryEdit {
                    body: Some("more detail".to_owned()),
                    ..Default::default()
                },
            )
        });
        log_line(&mut test, &s1, "opens c1", &[]);
        settle_all_by_sql(&mut test, &s1, DAY);
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET next_step = NULL, next_by = NULL WHERE number = 2",
                [],
            )?;
            tx.execute(
                "UPDATE entries SET checked_at = ?1 WHERE number = 1",
                [clock::seconds_ago(2 * DAY)],
            )?;
            Ok(())
        });
        test.write(|tx| log::add(tx, &workspace, &s1, "Looked at e1", &["e1".to_owned()]));
        (test, s1)
    }

    mod when_checkpoint_run_opens_c2 {
        use super::*;

        fn act() -> Checkpoint {
            let (mut test, s1) = setup();
            let workspace = test.workspace.clone();
            test.write(|tx| checkpoint::run(tx, &workspace, &s1))
        }

        #[test]
        fn then_the_overdue_entry_gets_overdue_first() {
            assert_eq!(kind_in(&act(), "e1"), Some(ItemKind::Overdue));
        }

        #[test]
        fn then_the_entry_with_no_next_step_gets_next_step_missing() {
            assert_eq!(kind_in(&act(), "e2"), Some(ItemKind::NextStepMissing));
        }

        #[test]
        fn then_the_entry_changed_since_its_next_step_gets_next_step_stale() {
            assert_eq!(kind_in(&act(), "e3"), Some(ItemKind::NextStepStale));
        }

        #[test]
        fn then_an_entry_nothing_raises_gets_no_item() {
            assert_eq!(kind_in(&act(), "e4"), None);
        }
    }
}

mod given_a_session_from_before_schema_version_5 {
    use super::*;

    /// s1 was started and wrote a line naming e1 before the upgrade, and e1
    /// has no next step, as migration leaves it; s1 has no checkpoint.
    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = fresh("s1");
        add_entry(&mut test, &s1, "old", "work", "todo");
        let workspace = test.workspace.clone();
        test.write(|tx| {
            log::add(
                tx,
                &workspace,
                &s1,
                "Before the upgrade",
                &["e1".to_owned()],
            )?;
            tx.execute("UPDATE entries SET next_step = NULL, next_by = NULL", [])?;
            Ok(())
        });
        (test, s1)
    }

    mod when_its_first_write_after_the_upgrade_opens_c1 {
        use super::*;

        fn act() -> CheckpointDue {
            let (mut test, s1) = setup();
            log_line(&mut test, &s1, "After the upgrade", &[])
                .checkpoint
                .unwrap()
        }

        #[test]
        fn then_its_log_line_items_cover_only_lines_after_the_upgrade() {
            let texts: Vec<String> = act()
                .items
                .into_iter()
                .filter(|item| item.kind == ItemKind::LogLine)
                .map(|item| item.text)
                .collect();
            assert_eq!(texts, vec!["After the upgrade".to_owned()]);
        }

        #[test]
        fn then_it_raises_next_step_missing_for_the_unfinished_entry() {
            assert_eq!(kind_of(&act(), Some("e1")), Some(ItemKind::NextStepMissing));
        }
    }
}

const DAY: i64 = 86_400;

mod given_checkpoints_labelled_by_how_they_opened {
    use super::*;

    /// s1's c1, opened by its first write, then settled 25 minutes ago;
    /// ten more writes open c2 on the cadence; once that is settled,
    /// `checkpoint run` opens c3.
    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = fresh("s1");
        log_line(&mut test, &s1, "opens c1", &[]);
        settle_all_by_sql(&mut test, &s1, 25 * MINUTE);
        writes(&mut test, &s1, 10);
        settle_all_by_sql(&mut test, &s1, 25 * MINUTE);
        let workspace = test.workspace.clone();
        test.write(|tx| checkpoint::run(tx, &workspace, &s1));
        (test, s1)
    }

    #[test]
    fn then_each_summary_is_labelled_by_how_it_opened() {
        let (mut test, s1) = setup();

        let labels: Vec<&str> = test
            .read(|tx| checkpoint::list(tx, &s1))
            .iter()
            .map(|summary| summary.opened_label())
            .collect();

        assert_eq!(
            labels,
            vec![
                "on the session's first write",
                "on the cadence",
                "by checkpoint run"
            ]
        );
    }

    #[test]
    fn then_the_first_checkpoint_is_labelled_as_its_summary_is() {
        let (mut test, s1) = setup();

        let label = test.read(|tx| checkpoint::get(tx, &s1, 1)).opened_label();

        assert_eq!(label, "on the session's first write");
    }

    #[test]
    fn then_the_first_checkpoint_still_reads_as_opened_by_the_cadence() {
        let (mut test, s1) = setup();

        let reason = test.read(|tx| checkpoint::get(tx, &s1, 1)).opened_reason;

        assert_eq!(reason, OpenedBy::Cadence);
    }
}

#[test]
fn given_a_first_checkpoint_opened_at_write_42_then_it_is_labelled_as_opened_since_0_3_0() {
    let (mut test, s1) = fresh("s1");
    log_line(&mut test, &s1, "opens c1", &[]);
    test.write(|tx| {
        tx.execute("UPDATE checkpoints SET opened_write_count = 42", [])?;
        Ok(())
    });

    let label = test.read(|tx| checkpoint::list(tx, &s1))[0].opened_label();

    assert_eq!(label, "on its first write since 0.3.0");
}

fn fresh(name: &str) -> (TestWorkspace, Session) {
    session_without_checkpoint(name)
}

fn log_line(
    test: &mut TestWorkspace,
    session: &Session,
    text: &str,
    entries: &[&str],
) -> Written<()> {
    log_write(test, session, text, entries)
}

/// Makes `count` session writes in `session`, each a log line, returning
/// the checkpoint each opened.
fn writes(test: &mut TestWorkspace, session: &Session, count: usize) -> Vec<Option<CheckpointDue>> {
    (0..count)
        .map(|n| log_line(test, session, &format!("write {n}"), &[]).checkpoint)
        .collect()
}

fn settle_all_by_sql(test: &mut TestWorkspace, session: &Session, ago: i64) {
    settle_checkpoints_by_sql(test, session, ago);
}

/// Moves the settlement of `session`'s latest checkpoint `ago` seconds back.
fn age_settlement(test: &mut TestWorkspace, session: &Session, ago: i64) {
    test.write(|tx| {
        tx.execute(
            "UPDATE checkpoints SET settled_at = ?2 WHERE session_id = ?1",
            rusqlite::params![session.id, clock::seconds_ago(ago)],
        )?;
        Ok(())
    });
}

/// Moves entry `number`'s last change, and its staleness clock, `ago`
/// seconds back.
fn age_entry(test: &mut TestWorkspace, number: i64, ago: i64) {
    test.write(|tx| {
        tx.execute(
            "UPDATE entries SET checked_at = ?2, updated_at = ?2 WHERE number = ?1",
            rusqlite::params![number, clock::seconds_ago(ago)],
        )?;
        Ok(())
    });
}

fn open_checkpoint(test: &mut TestWorkspace, name: &str) -> Option<Checkpoint> {
    let workspace = test.workspace.clone();
    test.read(|tx| {
        let found = orcnotes_core::session::find(tx, &workspace, name)?;
        checkpoint::open_checkpoint(tx, &found)
    })
}

/// The kind of the item about `subject` in a due checkpoint.
fn kind_of(due: &CheckpointDue, subject: Option<&str>) -> Option<ItemKind> {
    due.items
        .iter()
        .find(|item| item.subject.as_deref() == subject)
        .map(|item| item.kind)
}

/// The kind of the item about `subject` in a checkpoint.
fn kind_in(checkpoint: &Checkpoint, subject: &str) -> Option<ItemKind> {
    checkpoint
        .items
        .iter()
        .find(|item| item.subject.as_deref() == Some(subject))
        .map(|item| item.kind)
}

fn write_count(test: &mut TestWorkspace, name: &str) -> i64 {
    let workspace = test.workspace.clone();
    test.read(|tx| Ok(orcnotes_core::session::find(tx, &workspace, name)?.write_count))
}

fn line_count(test: &mut TestWorkspace) -> i64 {
    test.read(|tx| Ok(tx.query_row("SELECT COUNT(*) FROM log_lines", [], |row| row.get(0))?))
}

fn checkpoint_count(test: &mut TestWorkspace) -> i64 {
    test.read(|tx| Ok(tx.query_row("SELECT COUNT(*) FROM checkpoints", [], |row| row.get(0))?))
}

mod given_an_open_checkpoint_with_an_item_of_every_settled_kind {
    use super::*;

    /// c2 raises e1 as entry_not_updated, e2 as next_step_stale, the open
    /// fog item f1, the line naming e1, and the friction question.
    fn setup() -> Checkpoint {
        let (mut test, s1) = fresh("s1");
        add_entry(&mut test, &s1, "not updated", "work", "todo");
        add_entry(&mut test, &s1, "stale", "work", "todo");
        let workspace = test.workspace.clone();
        test.write(|tx| {
            entry::edit(
                tx,
                &workspace,
                &s1,
                "e2",
                &EntryEdit {
                    body: Some("more detail".to_owned()),
                    ..Default::default()
                },
            )
        });
        log_line(&mut test, &s1, "opens c1", &[]);
        settle_all_by_sql(&mut test, &s1, DAY);
        age_entry(&mut test, 1, MINUTE);
        test.write(|tx| {
            fog::add(tx, &workspace, &s1, "Which DB?", None)?;
            log::add(
                tx,
                &workspace,
                &s1,
                "Will follow up on docs",
                &["e1".to_owned()],
            )?;
            checkpoint::run(tx, &workspace, &s1)
        })
    }

    #[test]
    fn then_a_log_line_item_says_to_create_its_follow_up_first_or_settle_it_as_no_promise() {
        let line = ways_of(&setup(), ItemKind::LogLine);
        assert_eq!(
            line,
            (
                "orcnotes checkpoint settle c2.4 --outcome follow-up --follow-up <title> --follow-up-next <text> --follow-up-by <owner> --follow-up-workflow <workflow> --follow-up-status <status> --session s1".to_owned(),
                vec!["orcnotes checkpoint settle c2.4 --outcome no-promise --session s1".to_owned()]
            )
        );
    }

    #[test]
    fn then_an_entry_not_updated_item_says_to_update_the_entry_first_or_settle_it_as_no_update_needed()
     {
        assert_eq!(
            ways_of(&setup(), ItemKind::EntryNotUpdated),
            (
                "orcnotes entry edit e1 --append <text> --session s1".to_owned(),
                vec![
                    "orcnotes checkpoint settle c2.1 --outcome no-update-needed --note <text> --session s1"
                        .to_owned()
                ]
            )
        );
    }

    #[test]
    fn then_a_next_step_stale_item_says_to_give_a_new_next_step_first_settle_it_as_still_current_or_park_it()
     {
        assert_eq!(
            ways_of(&setup(), ItemKind::NextStepStale),
            (
                "orcnotes entry next e2 --next-step <text> --next-by <owner> --session s1"
                    .to_owned(),
                vec![
                    "orcnotes checkpoint settle c2.2 --outcome still-current --session s1"
                        .to_owned(),
                    "orcnotes entry touch e2 --note <text> --revisit <when> --session s1"
                        .to_owned()
                ]
            )
        );
    }

    #[test]
    fn then_an_open_fog_item_says_to_promote_or_dismiss_it_first_or_settle_it_as_still_open() {
        assert_eq!(
            ways_of(&setup(), ItemKind::OpenFog),
            (
                "orcnotes fog promote f1 --workflow <workflow> --status <status> --next-step <text> --next-by <owner> --session s1".to_owned(),
                vec![
                    "orcnotes fog dismiss f1 --reason <text> --session s1".to_owned(),
                    "orcnotes checkpoint settle c2.3 --outcome still-open --note <text> --session s1"
                        .to_owned()
                ]
            )
        );
    }

    // agent-friction FR-005: recording the friction in the settle comes
    // after `--outcome none`, before the plain `--outcome recorded`.
    #[test]
    fn then_the_friction_item_says_none_then_recorded_with_its_friction_then_recorded() {
        assert_eq!(
            ways_of(&setup(), ItemKind::Friction),
            (
                "orcnotes checkpoint settle c2.5 --outcome none --session s1".to_owned(),
                vec![
                    "orcnotes checkpoint settle c2.5 --outcome recorded --friction-kind <kind> --friction-key <key> --session s1"
                        .to_owned(),
                    "orcnotes checkpoint settle c2.5 --outcome recorded --session s1".to_owned()
                ]
            )
        );
    }

    #[test]
    fn then_its_ways_say_to_record_friction_before_settling_it_as_recorded() {
        let open = setup();
        let question = open
            .items
            .iter()
            .find(|item| item.kind == ItemKind::Friction)
            .unwrap();
        let message = checkpoint::ways_text(
            question.kind,
            question.settle.as_deref().unwrap(),
            &question.alternatives,
            "s1",
        );
        assert!(
            message.contains("`orcnotes friction add <kind> --key <key> --session s1`"),
            "{message}"
        );
    }
}

mod given_an_open_checkpoint_with_a_next_step_missing_item {
    use super::*;

    #[test]
    fn then_it_says_to_give_a_next_step_first_or_finish_the_entry() {
        let (mut test, s1) = fresh("s1");
        add_entry(&mut test, &s1, "missing", "work", "todo");
        log_line(&mut test, &s1, "opens c1", &[]);
        settle_all_by_sql(&mut test, &s1, DAY);
        let workspace = test.workspace.clone();
        let open = test.write(|tx| {
            tx.execute("UPDATE entries SET next_step = NULL, next_by = NULL", [])?;
            checkpoint::run(tx, &workspace, &s1)
        });

        assert_eq!(
            ways_of(&open, ItemKind::NextStepMissing),
            (
                "orcnotes entry next e1 --next-step <text> --next-by <owner> --session s1"
                    .to_owned(),
                vec!["orcnotes entry status e1 <done-status> --session s1".to_owned()]
            )
        );
    }
}

/// The settle command and the alternatives of the first item of `kind`.
fn ways_of(checkpoint: &Checkpoint, kind: ItemKind) -> (String, Vec<String>) {
    let item = checkpoint
        .items
        .iter()
        .find(|item| item.kind == kind)
        .unwrap_or_else(|| panic!("no {kind} item in {checkpoint:?}"));
    (item.settle.clone().unwrap(), item.alternatives.clone())
}
