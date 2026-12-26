//! Removing old log lines and settled checkpoints from an open session
//! (prune-old-work FR-014, AC-006, AC-009): they go after 30 days, up to its
//! last retro, and what a checkpoint, an entry, or a restore still needs
//! stays.
//!
//! Unless a test says otherwise, a session has one line, `zebra line`, that
//! its first checkpoint covered, both 31 days old, a second checkpoint a day
//! old, and a retro an hour ago, so the line and the first checkpoint go.

mod support;

use orcnotes_core::checkpoint::{self, ItemKind};
use orcnotes_core::entry;
use orcnotes_core::log;
use orcnotes_core::next_step::NextStep;
use orcnotes_core::removal;
use orcnotes_core::session::{self, Session};
use orcnotes_core::{clock, retro};
use rusqlite::params;
use serde_json::json;
use support::{TestWorkspace, ack_all, add_entry, cells_holding, reason, set_status, words};

const DAY: i64 = 86_400;
const HOUR: i64 = 3_600;
/// The age at which a line or a settled checkpoint goes.
const OLD: i64 = 30 * DAY;

mod given_a_line_and_a_checkpoint_over_30_days_old_and_a_later_retro {
    use super::*;

    fn act() -> Work {
        let mut work = Work::with_old_log();
        work.remove();
        work
    }

    #[test]
    fn then_they_are_due() {
        assert!(Work::with_old_log().is_due());
    }

    #[test]
    fn when_what_is_due_is_removed_then_no_table_holds_their_words() {
        assert_eq!(
            cells_holding(&mut act().test, "zebra"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn when_what_is_due_is_removed_then_only_the_latest_checkpoint_stays() {
        assert_eq!(act().checkpoints(), ["c2"]);
    }

    #[test]
    fn when_what_is_due_is_removed_then_nothing_more_is_due() {
        assert!(!act().is_due());
    }

    #[test]
    fn when_what_is_due_is_removed_then_the_workspace_is_one_it_changed() {
        let mut work = Work::with_old_log();
        let removed = work.test.write(removal::remove_due);
        assert!(removed.workspaces.contains(&work.test.workspace.id));
    }

    #[test]
    fn when_the_next_checkpoint_opens_after_the_removal_then_it_has_the_next_number() {
        let mut work = act();
        work.run_checkpoint();
        assert_eq!(work.checkpoints(), ["c2", "c3"]);
    }

    #[test]
    fn when_the_next_checkpoint_opens_after_the_removal_then_it_asks_what_it_would_have() {
        let asks = |removed: bool| {
            let mut work = Work::with_old_log();
            work.line("a new line", 0, &[]);
            if removed {
                work.remove();
            }
            work.run_checkpoint()
        };
        assert_eq!(asks(true), asks(false));
    }

    #[test]
    fn when_what_is_due_is_removed_then_a_retro_reports_what_it_did() {
        let report = |work: &mut Work| {
            let (workspace, lane) = (work.test.workspace.clone(), work.lane.clone());
            let mut report = work
                .test
                .read(|tx| retro::report(tx, &workspace, &lane, None));
            report.until.clear();
            report
        };
        let mut work = Work::with_old_log();
        let before = report(&mut work);

        work.remove();

        assert_eq!(report(&mut work), before);
    }
}

mod given_a_line_covered_by_a_checkpoint_and_a_retro {
    use super::*;

    fn stays_at(ago: i64) -> bool {
        let mut work = Work::new();
        work.line("zebra line", ago, &[]);
        work.settled_checkpoint(DAY);
        work.retro(HOUR);
        work.remove();
        work.holds_line()
    }

    #[test]
    fn when_it_is_just_under_30_days_old_then_it_stays() {
        assert!(stays_at(OLD - 60));
    }

    #[test]
    fn when_it_is_30_days_old_then_it_goes() {
        assert!(!stays_at(OLD));
    }
}

mod given_a_settled_checkpoint_before_the_latest {
    use super::*;

    fn stays_at(settled: i64) -> bool {
        let mut work = Work::new();
        work.settled_checkpoint(settled);
        work.settled_checkpoint(DAY);
        work.retro(HOUR);
        work.remove();
        work.checkpoints().contains(&"c1".to_owned())
    }

    #[test]
    fn when_it_was_settled_just_under_30_days_ago_then_it_stays() {
        assert!(stays_at(OLD - 60));
    }

    #[test]
    fn when_it_was_settled_30_days_ago_then_it_goes() {
        assert!(!stays_at(OLD));
    }
}

mod given_a_last_retro_40_days_ago {
    use super::*;

    const RETRO: i64 = 40 * DAY;

    /// The line and the first checkpoint, both from `ago`, after a removal.
    fn act(ago: i64) -> Work {
        let mut work = Work::new();
        work.retro(RETRO + 10 * DAY);
        work.retro(RETRO);
        work.line("zebra line", ago, &[]);
        work.settled_checkpoint(ago);
        work.settled_checkpoint(DAY);
        work.remove();
        work
    }

    #[test]
    fn when_a_line_is_newer_than_the_retro_then_it_stays() {
        assert!(act(RETRO - 60).holds_line());
    }

    #[test]
    fn when_a_line_is_older_than_the_retro_then_it_goes() {
        assert!(!act(RETRO + 60).holds_line());
    }

    #[test]
    fn when_a_checkpoint_was_settled_after_the_retro_then_it_stays() {
        assert_eq!(act(RETRO - 60).checkpoints(), ["c1", "c2"]);
    }

    #[test]
    fn when_a_checkpoint_was_settled_before_the_retro_then_it_goes() {
        assert_eq!(act(RETRO + 60).checkpoints(), ["c2"]);
    }
}

/// What makes a session keep the whole log that [`Work::with_old_log`] would
/// lose.
mod given_an_old_log_in_a_session_that_keeps_it {
    use super::*;

    fn assert_kept(mut work: Work) {
        work.remove();
        assert_eq!(
            (work.holds_line(), work.checkpoints().len()),
            (true, 2),
            "the line, and the checkpoints"
        );
    }

    #[test]
    fn when_it_never_had_a_retro_then_all_of_it_stays() {
        let mut work = Work::with_old_log();
        work.sql("DELETE FROM retros");
        assert_kept(work);
    }

    #[test]
    fn when_it_is_closed_then_all_of_it_stays() {
        let mut work = Work::with_old_log();
        work.close();
        assert_kept(work);
    }

    #[test]
    fn when_it_is_deleted_and_can_be_restored_then_all_of_it_stays() {
        let mut work = Work::with_old_log();
        work.close();
        work.delete();
        assert_kept(work);
    }

    #[test]
    fn when_it_is_another_machines_then_all_of_it_stays() {
        let mut work = Work::with_old_log();
        work.sql("UPDATE workspaces SET received_at = '2026-01-01T00:00:00.000Z'");
        assert_kept(work);
    }

    #[test]
    fn when_nothing_is_due_then_no_space_is_owed() {
        let mut work = Work::with_old_log();
        work.close();
        work.remove();
        assert_eq!(
            work.count("SELECT COUNT(*) FROM sync_state WHERE key = 'space_owed'"),
            0
        );
    }
}

mod given_a_closed_session_with_an_old_log {
    use super::*;

    #[test]
    fn when_it_is_reopened_then_the_log_goes() {
        let mut work = Work::with_old_log();
        work.close();
        let workspace = work.test.workspace.clone();
        work.test
            .write(|tx| session::reopen(tx, &workspace, "lane", &reason("more to do")));

        work.remove();

        assert!(!work.holds_line());
    }
}

mod given_old_lines_a_checkpoint_or_an_entry_still_needs {
    use super::*;

    #[test]
    fn when_no_checkpoint_has_covered_a_line_then_it_stays() {
        let mut work = Work::new();
        work.settled_checkpoint(DAY);
        work.line("zebra line", OLD + DAY, &[]);
        work.retro(HOUR);

        work.remove();

        assert!(work.holds_line());
    }

    #[test]
    fn when_the_session_has_no_checkpoint_then_a_line_stays() {
        let mut work = Work::new();
        work.line("zebra line", OLD + DAY, &[]);
        work.retro(HOUR);

        work.remove();

        assert!(work.holds_line());
    }

    #[test]
    fn when_an_item_of_the_latest_checkpoint_names_a_line_then_it_stays() {
        let mut work = Work::new();
        let line = work.line("zebra line", OLD + DAY, &[]);
        let latest = work.settled_checkpoint(OLD + DAY);
        work.item(latest, "log_line", Subject::Line(line), None);
        work.retro(HOUR);

        work.remove();

        assert!(work.holds_line());
    }

    #[test]
    fn when_only_an_old_checkpoints_item_names_a_line_then_it_goes() {
        let mut work = Work::new();
        let line = work.line("zebra line", OLD + DAY, &[]);
        let first = work.settled_checkpoint(OLD + DAY);
        work.item(first, "log_line", Subject::Line(line), None);
        work.settled_checkpoint(DAY);
        work.retro(HOUR);

        work.remove();

        assert!(!work.holds_line());
    }

    /// An old line naming an entry, which `then` changes, after a removal.
    fn naming_an_entry(then: impl FnOnce(&mut Work)) -> Work {
        let mut work = Work::new();
        work.entry("Open");
        work.line("zebra line", OLD + DAY, &["e1"]);
        work.settled_checkpoint(OLD + DAY);
        work.settled_checkpoint(DAY);
        work.retro(HOUR);
        then(&mut work);
        work.remove();
        work
    }

    #[test]
    fn when_a_line_counts_toward_an_unfinished_entrys_drift_then_it_stays() {
        assert!(naming_an_entry(|_| ()).holds_line());
    }

    #[test]
    fn when_a_line_counts_toward_an_unfinished_entrys_drift_then_the_count_stays() {
        assert_eq!(naming_an_entry(|_| ()).drift(), 1);
    }

    #[test]
    fn when_the_entry_has_a_new_next_step_since_then_the_line_goes() {
        assert!(!naming_an_entry(Work::new_next_step).holds_line());
    }

    #[test]
    fn when_the_entry_has_no_next_step_then_the_line_goes() {
        assert!(!naming_an_entry(Work::no_next_step).holds_line());
    }

    #[test]
    fn when_the_entry_is_finished_then_the_line_goes() {
        assert!(!naming_an_entry(|work| work.finish("e1")).holds_line());
    }

    #[test]
    fn when_the_entry_was_deleted_unfinished_and_is_restored_then_its_drift_is_as_before() {
        let mut work = naming_an_entry(|work| support::mark_deleted(&mut work.test, 1));
        work.sql("UPDATE entries SET deleted_at = NULL");
        assert_eq!(work.drift(), 1);
    }

    #[test]
    fn when_the_entry_goes_in_the_same_removal_then_the_line_goes_with_it() {
        assert!(!naming_an_entry(Work::delete_the_entry_long_ago).holds_line());
    }

    #[test]
    fn when_the_entrys_session_goes_in_the_same_removal_then_the_line_goes_with_it() {
        let mut work = naming_an_entry(|work| {
            work.sql(&format!(
                "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at,
                                       closed_at, deleted_at)
                 SELECT workspace_id, 'gone', harness, created_at, created_at, '{0}', '{0}'
                   FROM sessions WHERE name = 'lane';
                 UPDATE entries SET session_id = last_insert_rowid()",
                clock::seconds_ago(removal::AFTER_DAYS * DAY)
            ));
        });
        assert!(!work.holds_line());
    }

    #[test]
    fn when_a_mark_was_on_a_line_that_goes_then_later_lines_still_count() {
        let mut work = Work::with_old_log();
        work.entry("Open");
        work.line("a new line", 0, &["e1"]);

        work.remove();

        assert_eq!(work.drift(), 1);
    }
}

/// Opened 31 days ago, and it still asks what an old line promised.
mod given_an_unsettled_old_checkpoint {
    use super::*;

    fn setup() -> Work {
        let mut work = Work::new();
        let line = work.line("zebra line", OLD + DAY, &[]);
        let open = work.settled_checkpoint(OLD + DAY);
        work.item(open, "log_line", Subject::Line(line), None);
        work.sql(
            "UPDATE checkpoint_items SET outcome = NULL, settled_at = NULL
              WHERE log_line_id IS NOT NULL;
             UPDATE checkpoints SET settled_at = NULL",
        );
        work
    }

    fn assert_kept(mut work: Work) {
        work.retro(HOUR);
        work.remove();
        let kept = (work.items_of(1), work.holds_line());
        let both = vec![ItemKind::Friction, ItemKind::LogLine];
        assert_eq!(kept, (both, true), "c1's items, and the line");
    }

    #[test]
    fn when_it_is_the_latest_then_it_stays_with_its_items_and_the_line() {
        assert_kept(setup());
    }

    #[test]
    fn when_a_later_one_was_settled_then_it_stays_with_its_items_and_the_line() {
        let mut work = setup();
        work.settled_checkpoint(DAY);
        assert_kept(work);
    }
}

mod given_an_old_checkpoint_with_an_item_about_an_entry {
    use super::*;

    /// A checkpoint settled 31 days ago that asked about the entry `e1`,
    /// which `then` changes, after a removal.
    fn act(then: impl FnOnce(&mut Work)) -> Work {
        let mut work = Work::new();
        work.entry("Open");
        let first = work.settled_checkpoint(OLD + DAY);
        work.item(first, "overdue", Subject::Entry(1), Some("zebra note"));
        work.settled_checkpoint(DAY);
        work.retro(HOUR);
        then(&mut work);
        work.remove();
        work
    }

    #[test]
    fn when_the_entry_is_unfinished_then_only_that_item_of_the_checkpoint_stays() {
        assert_eq!(act(|_| ()).items_of(1), [ItemKind::Overdue]);
    }

    #[test]
    fn when_the_entry_is_unfinished_then_nothing_more_is_due() {
        assert!(!act(|_| ()).is_due());
    }

    #[test]
    fn when_the_entry_was_deleted_unfinished_and_can_be_restored_then_the_item_stays() {
        let mut work = act(|work| support::mark_deleted(&mut work.test, 1));
        assert_eq!(work.items_of(1), [ItemKind::Overdue]);
    }

    #[test]
    fn when_the_entry_is_finished_then_the_checkpoint_goes() {
        assert_eq!(act(|work| work.finish("e1")).checkpoints(), ["c2"]);
    }

    #[test]
    fn when_the_entry_finishes_after_a_removal_then_the_next_one_takes_the_checkpoint() {
        let mut work = act(|_| ());
        work.finish("e1");

        work.remove();

        assert_eq!(work.checkpoints(), ["c2"]);
    }

    fn remove_the_entry(work: &mut Work) {
        work.delete_the_entry_long_ago();
        work.remove();
    }

    #[test]
    fn when_the_entry_is_removed_for_good_then_the_checkpoint_goes_with_it() {
        let mut work = act(|_| ());
        remove_the_entry(&mut work);
        assert_eq!(work.checkpoints(), ["c2"]);
    }

    /// The entry is removed for good while the session is closed, which
    /// leaves the checkpoint with no item, and the session is open again.
    fn an_empty_checkpoint() -> Work {
        let mut work = act(|_| ());
        work.sql("UPDATE sessions SET closed_at = '2026-01-01T00:00:00.000Z'");
        remove_the_entry(&mut work);
        work.sql("UPDATE sessions SET closed_at = NULL");
        work
    }

    #[test]
    fn when_the_checkpoint_lost_its_last_item_in_a_closed_session_then_it_is_due_once_open() {
        assert!(an_empty_checkpoint().is_due());
    }

    #[test]
    fn when_a_removal_takes_only_an_empty_checkpoint_then_its_workspace_is_one_it_changed() {
        let mut work = an_empty_checkpoint();
        let removed = work.test.write(removal::remove_due);
        assert!(removed.workspaces.contains(&work.test.workspace.id));
    }
}

mod given_an_unfinished_entry_an_old_checkpoint_asked_about_once {
    use super::*;

    #[test]
    fn when_the_checkpoint_after_the_removal_opens_then_it_doesnt_ask_again() {
        let deadline = clock::seconds_ago(OLD + 2 * DAY);
        let mut work = Work::new();
        work.entry("Late");
        work.sql(&format!("UPDATE entries SET deadline_at = '{deadline}'"));
        let first = work.settled_checkpoint(OLD + DAY);
        work.item(first, "deadline_passed", Subject::Entry(1), None);
        work.sql(&format!(
            "UPDATE checkpoint_items SET details = '{}' WHERE kind = 'deadline_passed'",
            json!({ "deadline_at": deadline })
        ));
        work.settled_checkpoint(DAY);
        work.retro(HOUR);
        work.remove();

        let asked = work.run_checkpoint();

        assert!(
            !asked
                .iter()
                .any(|(kind, _)| *kind == ItemKind::DeadlinePassed),
            "{asked:?}"
        );
    }
}

/// What an item is about.
enum Subject {
    Nothing,
    Entry(i64),
    Line(i64),
}

/// A workspace with the open session `lane`, which has no checkpoint yet.
struct Work {
    test: TestWorkspace,
    lane: Session,
}

impl Work {
    fn new() -> Work {
        let (test, lane) = support::session_without_checkpoint("lane");
        Work { test, lane }
    }

    fn with_old_log() -> Work {
        let mut work = Work::new();
        let line = work.line("zebra line", OLD + DAY, &[]);
        let first = work.settled_checkpoint(OLD + DAY);
        work.item(first, "log_line", Subject::Line(line), Some("zebra note"));
        work.settled_checkpoint(DAY);
        work.retro(HOUR);
        work
    }

    /// Logs `text`, naming `entries`, as `ago` seconds ago.
    fn line(&mut self, text: &str, ago: i64, entries: &[&str]) -> i64 {
        let (workspace, lane) = (self.test.workspace.clone(), self.lane.clone());
        let entries: Vec<String> = entries.iter().map(|id| (*id).to_owned()).collect();
        self.test.write(|tx| {
            let line = log::add(tx, &workspace, &lane, text, &entries)?;
            tx.execute(
                "UPDATE log_lines SET written_at = ?2 WHERE id = ?1",
                params![line.row, clock::seconds_ago(ago)],
            )?;
            Ok(line.row)
        })
    }

    /// Opens the next checkpoint, covering every line so far, with only its
    /// friction question, and settles it `ago` seconds ago. Returns its row.
    fn settled_checkpoint(&mut self, ago: i64) -> i64 {
        let (session, at) = (self.lane.id, clock::seconds_ago(ago));
        let row = self.test.write(|tx| {
            tx.execute(
                "INSERT INTO checkpoints (session_id, number, opened_at, opened_by,
                                          opened_write_count, opened_log_mark, settled_at)
                 VALUES (?1, (SELECT COUNT(*) + 1 FROM checkpoints WHERE session_id = ?1), ?2,
                         'run', 0, (SELECT MAX(id) FROM log_lines), ?2)",
                params![session, at],
            )?;
            Ok(tx.last_insert_rowid())
        });
        self.item(row, "friction", Subject::Nothing, None);
        row
    }

    /// Adds an item settled with the checkpoint `checkpoint`.
    fn item(&mut self, checkpoint: i64, kind: &str, about: Subject, note: Option<&str>) {
        let (entry, line) = match about {
            Subject::Nothing => (None, None),
            Subject::Entry(number) => (Some(number), None),
            Subject::Line(line) => (None, Some(line)),
        };
        self.test.write(|tx| {
            Ok(tx.execute(
                "INSERT INTO checkpoint_items
                     (checkpoint_id, number, kind, entry_id, log_line_id, outcome, note, settled_at)
                 SELECT id, (SELECT COUNT(*) + 1 FROM checkpoint_items WHERE checkpoint_id = ?1),
                        ?2, (SELECT id FROM entries WHERE number = ?3), ?4, 'none', ?5, settled_at
                   FROM checkpoints WHERE id = ?1",
                params![checkpoint, kind, entry, line, note],
            )?)
        });
    }

    /// Records a retro, as `ago` seconds ago.
    fn retro(&mut self, ago: i64) {
        let (session, at) = (self.lane.id, clock::seconds_ago(ago));
        self.test.write(|tx| {
            Ok(tx.execute(
                "INSERT INTO retros (session_id, number, summary, since, recorded_at)
                 VALUES (?1, (SELECT COUNT(*) + 1 FROM retros WHERE session_id = ?1), 'learned',
                         ?2, ?2)",
                params![session, at],
            )?)
        });
    }

    /// Adds an unfinished entry, whose next step marks the latest line.
    fn entry(&mut self, title: &str) {
        let lane = self.lane.clone();
        add_entry(&mut self.test, &lane, title, "work", "doing");
    }

    fn finish(&mut self, id: &str) {
        let (workspace, lane) = (self.test.workspace.clone(), self.lane.clone());
        self.test
            .write(|tx| set_status(tx, &workspace, &lane, id, "done"));
    }

    /// Deletes `e1`, as long enough ago to be removed for good.
    fn delete_the_entry_long_ago(&mut self) {
        support::mark_deleted(&mut self.test, 1);
        self.sql(&format!(
            "UPDATE entries SET deleted_at = '{}'",
            clock::seconds_ago(removal::AFTER_DAYS * DAY)
        ));
    }

    fn new_next_step(&mut self) {
        let (workspace, lane) = (self.test.workspace.clone(), self.lane.clone());
        let next = NextStep::new("Something else", "agent").unwrap();
        self.test
            .write(|tx| entry::set_next_step(tx, &workspace, &lane, "e1", &next));
    }

    fn no_next_step(&mut self) {
        self.sql("UPDATE entries SET next_step = NULL");
    }

    fn close(&mut self) {
        ack_all(&mut self.test, "lane");
        support::close_session(&mut self.test, "lane").unwrap();
    }

    fn delete(&mut self) {
        let workspace = self.test.workspace.clone();
        self.test.write(|tx| {
            session::delete(
                tx,
                &workspace,
                "lane",
                &reason("done with it"),
                Some(&words("delete it")),
            )
        });
    }

    fn is_due(&mut self) -> bool {
        self.test.read(removal::is_due)
    }

    fn remove(&mut self) {
        self.test.write(removal::remove_due);
    }

    /// Opens a checkpoint, and returns what each of its items asks about.
    fn run_checkpoint(&mut self) -> Vec<(ItemKind, String)> {
        let (workspace, lane) = (self.test.workspace.clone(), self.lane.clone());
        let opened = self.test.write(|tx| checkpoint::run(tx, &workspace, &lane));
        opened
            .items
            .into_iter()
            .map(|item| (item.kind, item.text))
            .collect()
    }

    fn checkpoints(&mut self) -> Vec<String> {
        let lane = self.lane.clone();
        self.test
            .read(|tx| checkpoint::list(tx, &lane))
            .into_iter()
            .map(|checkpoint| checkpoint.id)
            .collect()
    }

    fn items_of(&mut self, number: i64) -> Vec<ItemKind> {
        let lane = self.lane.clone();
        self.test
            .read(|tx| checkpoint::get(tx, &lane, number))
            .items
            .into_iter()
            .map(|item| item.kind)
            .collect()
    }

    fn holds_line(&mut self) -> bool {
        self.count("SELECT COUNT(*) FROM log_lines WHERE text = 'zebra line'") == 1
    }

    /// How many lines count toward the drift of `e1`.
    fn drift(&mut self) -> i64 {
        let workspace = self.test.workspace.clone();
        self.test
            .read(|tx| entry::get(tx, &workspace, "e1"))
            .drift_count
    }

    fn sql(&mut self, sql: &str) {
        self.test.write(|tx| Ok(tx.execute_batch(sql)?));
    }

    fn count(&mut self, sql: &str) -> i64 {
        self.test
            .read(|tx| Ok(tx.query_row(sql, [], |row| row.get(0))?))
    }
}
