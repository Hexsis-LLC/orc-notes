//! Unlinking a wake trigger that finished or was deleted leaves the entry's
//! staleness clock where the end of its park put it: the last check becomes
//! the later of itself and the trigger's end (agent-paper-cuts FR-046,
//! #256). `entry list --overdue` and the retro are both held to one expected
//! time, which comes from [`Model`], the rule in plain words, over every
//! order of the events. Times are hours after the entry was added.

mod support;

use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::next_step::NextStep;
use orcnotes_core::park::ParkGiven;
use orcnotes_core::session::Session;
use orcnotes_core::sync::scope::{self, Machine, Recorded, Writer};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{
    Error, ErrorCode, Result, checkpoint, clock, entry, log, removal, retro, staleness, version,
};
use rusqlite::Connection;
use std::sync::OnceLock;
use support::{TestWorkspace, reason, session_without_checkpoint};

use Event::{Check, Delete, Finish, Park, Undo, Unlink};

/// One thing that happens to e1 or to e2, which blocks it from the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    /// e1 is touched, which clears its park.
    Check,
    /// e1 is parked on e2, until `RUN`'s revisit time too, if it has one.
    Park,
    /// e2 finishes.
    Finish,
    /// e2 is deleted.
    Delete,
    /// e2 is reopened, or restored.
    Undo,
    /// e1 is unlinked from e2.
    Unlink,
}

/// The entry's rule: longer than the two hours between events, so it can run
/// out after the next one, and an unlink that moved the clock shows.
const RULE: i64 = 3;

/// When everything is read.
const NOW: i64 = 16;

/// A revisit time beside the trigger: none, one between each two events,
/// one that passed after them all, and one ahead.
const REVISITS: [Option<i64>; 7] = [None, Some(3), Some(5), Some(7), Some(9), Some(11), Some(17)];

mod given_every_order_of_a_check_a_park_the_triggers_end_and_the_unlink {
    use super::*;

    fn act() -> &'static [Outcome] {
        static WALKED: OnceLock<Vec<Outcome>> = OnceLock::new();
        WALKED.get_or_init(|| {
            let finish = orders(&[Check, Park, Finish, Unlink]);
            let delete = orders(&[Check, Park, Delete, Unlink]);
            walk(&[finish, delete].concat())
        })
    }

    #[test]
    fn then_the_overdue_list_gives_the_expected_time() {
        let wrong = wrong(act(), |outcome| outcome.listed == outcome.model.listed);
        assert_eq!(wrong, Vec::<String>::new());
    }

    #[test]
    fn then_the_retro_counts_the_expected_time_in_all() {
        let wrong = wrong(act(), |outcome| {
            outcome.retro_in_all == outcome.model.in_all
        });
        assert_eq!(wrong, Vec::<String>::new());
    }
}

// A trigger that was deleted and restored holds its park again, so what an
// unlink left can't be read from how the trigger stands now.
mod given_every_order_with_the_trigger_reopened_or_restored_after_its_end {
    use super::*;

    fn act() -> &'static [Outcome] {
        static WALKED: OnceLock<Vec<Outcome>> = OnceLock::new();
        WALKED.get_or_init(|| {
            let finish = orders(&[Check, Park, Finish, Undo, Unlink]);
            let delete = orders(&[Check, Park, Delete, Undo, Unlink]);
            walk(&[finish, delete].concat())
        })
    }

    #[test]
    fn then_the_overdue_list_gives_the_expected_time() {
        let wrong = wrong(act(), |outcome| outcome.listed == outcome.model.listed);
        assert_eq!(wrong, Vec::<String>::new());
    }

    #[test]
    fn then_the_retro_counts_the_expected_time_since_the_unlink() {
        let wrong = wrong(act(), |outcome| {
            outcome.retro_since_settled == outcome.model.since_settled
        });
        assert_eq!(wrong, Vec::<String>::new());
    }
}

// The unlink is written after the finish and carries the earlier time. The
// last check becomes the finish all the same. The retro finds no finish by
// the unlink's time, so it counts from the park at 2 (ADR 0029).
mod given_a_clock_set_back_between_the_triggers_finish_and_the_unlink {
    use super::*;

    /// What `read` gives after a park at 2, a finish at 6, and an unlink at 5.
    fn act(read: impl Fn(&Run) -> Result<i64>) -> i64 {
        let (mut test, session) = setup();
        undone(&mut test, |tx, workspace| {
            let run = Run::new(tx, workspace, &session, None);
            run.start()?;
            for (event, hour) in [(Park, 2), (Finish, 6), (Unlink, 5)] {
                run.event(event, hour)?;
            }
            read(&run)
        })
    }

    #[test]
    fn then_the_overdue_list_counts_from_the_finish() {
        assert_eq!(act(|run| run.listed()), NOW - 6 - RULE);
    }

    #[test]
    fn then_the_retro_counts_from_the_last_check_before_it() {
        assert_eq!(act(|run| run.retro(0)), NOW - 2 - RULE);
    }
}

// A removal keeps one version of the trigger, its last, and gives it the time
// the trigger finished. That version was written after the unlink.
mod given_an_entry_unlinked_from_its_finished_trigger_which_is_then_deleted {
    use super::*;

    #[test]
    fn when_the_trigger_is_removed_for_good_then_the_retro_counts_what_it_did_before() {
        let (mut test, session) = setup();
        let (before, after) = undone(&mut test, |tx, workspace| {
            let run = Run::new(tx, workspace, &session, None);
            run.start()?;
            for (event, hour) in [(Park, 2), (Finish, 6), (Unlink, 7), (Check, 8), (Delete, 9)] {
                run.event(event, hour)?;
            }
            let before = run.retro(0)?;
            let due = 9 + (removal::AFTER_DAYS + 1) * 24;
            let removed = run.at(due, || removal::remove_due(tx))?;
            assert_eq!(removed.entries, 1);
            Ok((before, run.retro(0)?))
        });
        assert_eq!(after, before);
    }
}

mod given_an_entry_unlinked_from_its_finished_trigger {
    use super::*;

    /// The kind of the item a checkpoint raises on e1, checked at 2, named by
    /// a line at 3, and unlinked at 5 from its trigger, which finished at 4.
    fn asked() -> Option<checkpoint::ItemKind> {
        let (mut test, session) = setup();
        undone(&mut test, |tx, workspace| {
            let run = Run::new(tx, workspace, &session, None);
            run.start()?;
            run.event(Park, 2)?;
            run.at(3, || {
                log::add(tx, workspace, &session, "Looked.", &["e1".to_owned()])
            })?;
            run.event(Finish, 4)?;
            run.event(Unlink, 5)?;
            let opened = run.at(5, || checkpoint::run(tx, workspace, &session))?;
            Ok(opened
                .items
                .iter()
                .find(|item| item.subject.as_deref() == Some("e1"))
                .map(|item| item.kind))
        })
    }

    // The line came before the last check now, so it's asked about as the
    // next step the unlink left behind.
    #[test]
    fn when_a_line_named_it_before_the_finish_then_a_checkpoint_asks_about_its_next_step() {
        assert_eq!(asked(), Some(checkpoint::ItemKind::NextStepStale));
    }
}

// The unlink leaves only the revisit time, and moved the last check past the
// line, so the question the line would raise waits for that time (ADR 0029).
mod given_an_entry_with_a_revisit_time_unlinked_from_its_finished_trigger {
    use super::*;

    /// The kind of the item a checkpoint at `hour` raises on e1, whose step is
    /// from before the checkpoint at 1: parked at 2 until 7, named by a line
    /// at 3, and unlinked at 5 from its trigger, which finished at 4.
    fn asked(hour: i64) -> Option<checkpoint::ItemKind> {
        let (mut test, session) = setup();
        undone(&mut test, |tx, workspace| {
            // The checkpoint opens now: `revisit_due` compares the revisit
            // time with the system's.
            let run = Run {
                started: clock::seconds_ago(hour * 3600),
                ..Run::new(tx, workspace, &session, Some(7))
            };
            run.start()?;
            run.at(1, || {
                checkpoint::run(tx, workspace, &session)?;
                for settled in [
                    "UPDATE checkpoint_items SET outcome = 'none', settled_at = ?1",
                    "UPDATE checkpoints SET settled_at = ?1",
                ] {
                    tx.execute(settled, [clock::now()])?;
                }
                Ok(())
            })?;
            run.event(Park, 2)?;
            run.at(3, || {
                log::add(tx, workspace, &session, "Looked.", &["e1".to_owned()])
            })?;
            run.event(Finish, 4)?;
            run.event(Unlink, 5)?;
            let opened = run.at(hour, || checkpoint::run(tx, workspace, &session))?;
            Ok(opened
                .items
                .iter()
                .find(|item| item.subject.as_deref() == Some("e1"))
                .map(|item| item.kind))
        })
    }

    #[test]
    fn when_a_checkpoint_opens_before_the_revisit_time_then_it_asks_nothing_about_the_entry() {
        assert_eq!(asked(6), None);
    }

    #[test]
    fn when_a_checkpoint_opens_after_the_revisit_time_then_it_asks_about_the_revisit() {
        assert_eq!(asked(8), Some(checkpoint::ItemKind::RevisitDue));
    }
}

// What releases to 0.11.0 recorded: there, the unlink left the clock at the
// last check, so the entry was overdue, and a repeat of its next step counted
// as a check of it. Here it isn't overdue, and the copy keeps the check.
mod given_a_copy_where_an_entry_isnt_overdue {
    use super::*;

    /// The changed fields of e1's latest version after `write`, replayed an
    /// hour after e1's next step was set.
    fn latest_after(
        write: impl Fn(&Connection, &Workspace, &Session) -> Result<entry::Entry>,
    ) -> String {
        let (mut test, session) = setup();
        undone(&mut test, |tx, workspace| {
            let run = Run::new(tx, workspace, &session, None);
            run.start()?;
            run.at(1, || {
                entry::set_next_step(tx, workspace, &session, "e1", &step())
            })?;
            replay(run.time(2), || write(tx, workspace, &session))?;
            Ok(tx.query_row(
                "SELECT v.changed FROM entry_versions v JOIN entries e ON e.id = v.entry_id
                  WHERE e.number = 1 ORDER BY v.version DESC LIMIT 1",
                [],
                |row| row.get(0),
            )?)
        })
    }

    fn step() -> NextStep {
        NextStep::new("Another step.", "agent").unwrap()
    }

    const CHECK: &str = r#"["touched"]"#;

    #[test]
    fn when_a_repeat_of_its_next_step_is_replayed_then_it_is_kept_as_a_check() {
        let latest = latest_after(|tx, workspace, session| {
            entry::set_next_step(tx, workspace, session, "e1", &step())
        });
        assert_eq!(latest, CHECK);
    }

    #[test]
    fn when_a_repeat_of_its_status_is_replayed_then_it_is_kept_as_a_check() {
        let latest = latest_after(|tx, workspace, session| {
            entry::set_status(tx, workspace, session, "e1", "doing")
        });
        assert_eq!(latest, CHECK);
    }

    #[test]
    fn when_a_confirmation_with_nothing_to_confirm_is_replayed_then_it_is_kept_as_a_check() {
        let latest = latest_after(|tx, workspace, session| {
            entry::confirm_next_step(tx, workspace, session, "e1", &reason("Still right."))
        });
        assert_eq!(latest, CHECK);
    }
}

/// The rule, in plain words: an entry waits until its revisit time passes or
/// its trigger ends, and is overdue [`RULE`] hours after the latest of its last
/// check, the revisit time that passed, and the end of its trigger.
#[derive(Debug, Clone, Copy, Default)]
struct Model {
    checked: i64,
    /// Whether it has a trigger, and when that one ended since the park.
    on_trigger: bool,
    ended: Option<i64>,
    revisit: Option<i64>,
    /// Whether e2 is finished, and whether it's deleted.
    finished: bool,
    deleted: bool,
}

impl Model {
    /// What `event` at `at` leaves, or `None` when nothing could do it: a
    /// park on a trigger that has ended, or until a time that has passed.
    fn after(mut self, event: Event, at: i64, revisit: Option<i64>) -> Option<Model> {
        match event {
            Check => {
                self.checked = at;
                self.on_trigger = false;
                self.revisit = None;
            }
            Park => {
                if self.finished || self.deleted || revisit.is_some_and(|time| time < at) {
                    return None;
                }
                self.checked = at;
                self.on_trigger = true;
                self.ended = None;
                self.revisit = revisit;
            }
            Finish => {
                self.finished = true;
                self.ended = self.ended.or(Some(at));
            }
            Delete => {
                self.deleted = true;
                self.ended = self.ended.or(Some(at));
            }
            // A restored trigger holds its park again; a reopened one doesn't.
            Undo => {
                if self.deleted {
                    self.ended = None;
                }
                self.finished = false;
                self.deleted = false;
            }
            Unlink => {
                if self.on_trigger {
                    self.checked = self.checked.max(self.ended.unwrap_or(self.checked));
                }
                self.on_trigger = false;
            }
        }
        Some(self)
    }

    /// How long e1 is overdue at `at`, in hours, 0 when it isn't.
    fn overdue(&self, at: f64) -> f64 {
        let passed = self.revisit.filter(|time| (*time as f64) <= at);
        let ended = self.ended.filter(|_| self.on_trigger);
        let waits = (self.on_trigger || self.revisit.is_some())
            && self.revisit.is_none_or(|_| passed.is_none())
            && (!self.on_trigger || ended.is_none());
        if waits {
            return 0.0;
        }
        let from = [Some(self.checked), passed, ended].into_iter().flatten();
        (at - from.max().unwrap() as f64 - RULE as f64).max(0.0)
    }
}

/// What [`Model`] expects of one order, in hours.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Expected {
    listed: i64,
    in_all: i64,
    since_settled: i64,
}

fn expected(order: &[Event], revisit: Option<i64>) -> Option<Expected> {
    let mut model = Model::default();
    let (mut in_all, mut since_settled) = (0, 0);
    for hour in 0..NOW {
        if let Some((_, event)) = order.iter().enumerate().find(|(nth, _)| at(*nth) == hour) {
            model = model.after(*event, hour, revisit)?;
        }
        if hour == settled(order) {
            since_settled = 0;
        }
        // Everything happens on the hour, so an hour is overdue throughout
        // or not at all.
        if model.overdue(hour as f64 + 0.5) > 0.0 {
            in_all += 1;
            since_settled += 1;
        }
    }
    Some(Expected {
        listed: model.overdue(NOW as f64) as i64,
        in_all,
        since_settled,
    })
}

/// From when the retro can be held to the model in every order. It reads a
/// trigger that's still on an entry as it stands now, so an hour between a
/// trigger's deletion and its restoring counts as parked: from the unlink
/// once the trigger ended, and otherwise from the last event.
fn settled(order: &[Event]) -> i64 {
    let place = |found: fn(&Event) -> bool| order.iter().position(found);
    let ended = place(|event| matches!(event, Finish | Delete));
    let unlinked = place(|event| *event == Unlink);
    at(unlinked
        .filter(|_| unlinked > ended)
        .unwrap_or(order.len() - 1))
}

/// When the event at place `nth` of an order happens.
fn at(nth: usize) -> i64 {
    2 * (nth as i64 + 1)
}

/// Every order of `events` where the trigger's end comes before its undoing.
fn orders(events: &[Event]) -> Vec<Vec<Event>> {
    if events.is_empty() {
        return vec![Vec::new()];
    }
    let mut all = Vec::new();
    for (index, first) in events.iter().enumerate() {
        let mut rest = events.to_vec();
        rest.remove(index);
        if *first == Undo && (rest.contains(&Finish) || rest.contains(&Delete)) {
            continue;
        }
        for order in orders(&rest) {
            all.push([vec![*first], order].concat());
        }
    }
    all
}

/// What one order gave, in whole hours, and what the model expects.
#[derive(Debug)]
#[allow(dead_code)] // `order` is read in the text of a failure.
struct Outcome {
    order: String,
    model: Expected,
    listed: i64,
    retro_in_all: i64,
    retro_since_settled: i64,
}

/// Runs every order with every revisit time that can happen.
fn walk(orders: &[Vec<Event>]) -> Vec<Outcome> {
    let (mut test, session) = setup();
    // Every order rolls back, which costs a file for each unless the
    // journals stay in memory.
    let connection = test.test.store.connection();
    connection
        .pragma_update(None, "temp_store", "MEMORY")
        .unwrap();
    let mut outcomes = Vec::new();
    for order in orders {
        for revisit in REVISITS {
            let Some(model) = expected(order, revisit) else {
                continue;
            };
            outcomes.push(undone(&mut test, |tx, workspace| {
                let run = Run::new(tx, workspace, &session, revisit);
                run.start()?;
                for (nth, event) in order.iter().enumerate() {
                    run.event(*event, at(nth))?;
                }
                Ok(Outcome {
                    order: format!("{order:?}, revisit {revisit:?}"),
                    model,
                    listed: run.listed()?,
                    retro_in_all: run.retro(0)?,
                    retro_since_settled: run.retro(settled(order))?,
                })
            }));
        }
    }
    assert!(outcomes.len() > 100, "only {} ran", outcomes.len());
    outcomes
}

/// The first of `outcomes` that aren't `right`, and how many.
fn wrong(outcomes: &[Outcome], right: impl Fn(&Outcome) -> bool) -> Vec<String> {
    let mut wrong: Vec<String> = outcomes
        .iter()
        .filter(|outcome| !right(outcome))
        .map(|outcome| format!("{outcome:?}"))
        .collect();
    let count = wrong.len();
    wrong.truncate(5);
    if count > 5 {
        wrong.push(format!("and {} more", count - 5));
    }
    wrong
}

struct Run<'a> {
    conn: &'a Connection,
    workspace: &'a Workspace,
    session: &'a Session,
    revisit: Option<i64>,
    started: String,
}

impl<'a> Run<'a> {
    fn new(
        conn: &'a Connection,
        workspace: &'a Workspace,
        session: &'a Session,
        revisit: Option<i64>,
    ) -> Run<'a> {
        Run {
            conn,
            workspace,
            session,
            revisit,
            started: clock::system_now(),
        }
    }

    fn time(&self, hour: i64) -> String {
        clock::later(&self.started, 3600 * hour).unwrap()
    }

    fn at<T>(&self, hour: i64, f: impl FnOnce() -> Result<T>) -> Result<T> {
        scope::record(self.time(hour), None, f).0
    }

    /// Adds e1, blocked by e2, both in `doing`.
    fn start(&self) -> Result<()> {
        self.at(0, || {
            for title in ["Ship the build", "Review it"] {
                let new = entry::NewEntry {
                    title: title.to_owned(),
                    workflow: "work".to_owned(),
                    status: "doing".to_owned(),
                    next_step: Some(support::next_step()),
                    ..Default::default()
                };
                entry::add(self.conn, self.workspace, self.session, &new)?;
            }
            let (kind, target) = (LinkKind::BlockedBy, "e2");
            link::link(self.conn, self.workspace, self.session, "e1", kind, target).map(|_| ())
        })
    }

    fn event(&self, event: Event, hour: i64) -> Result<()> {
        let (conn, workspace, session) = (self.conn, self.workspace, self.session);
        let why = reason("It's time.");
        let revisit = self.revisit.map(|hour| self.time(hour));
        self.at(hour, || {
            match event {
                Check => entry::touch(conn, workspace, session, "e1", &why)?,
                Park => {
                    let park = ParkGiven {
                        revisit: revisit.as_deref(),
                        wake_on: Some("e2"),
                        ..ParkGiven::default()
                    };
                    entry::touch_with(conn, workspace, session, "e1", &why, park)?
                }
                Finish => entry::set_status(conn, workspace, session, "e2", "done")?,
                // As releases that deleted unfinished entries did.
                Delete => {
                    let e2 = entry::get(conn, workspace, "e2")?;
                    let deleted = "UPDATE entries SET deleted_at = ?2 WHERE id = ?1";
                    conn.execute(deleted, rusqlite::params![e2.row, clock::now()])?;
                    version::write_entry_version(conn, e2.row, session.id, Default::default())?;
                    e2
                }
                Undo => {
                    let deleted = entry::get(conn, workspace, "e2")?.deleted;
                    let notes = entry::ChangeNotes {
                        reason: Some(&why),
                        ..Default::default()
                    };
                    let step = support::next_step();
                    let notes = entry::ChangeNotes {
                        next_step: Some(&step),
                        ..notes
                    };
                    if deleted {
                        entry::restore_with(conn, workspace, session, "e2", notes)?
                    } else {
                        entry::reopen(conn, workspace, session, "e2", notes)?
                    }
                }
                Unlink => {
                    let (kind, target) = (LinkKind::BlockedBy, Some("e2"));
                    link::unlink(conn, workspace, session, "e1", kind, target, &why)?
                }
            };
            Ok(())
        })
    }

    /// How long `entry list --overdue` says e1 is overdue.
    fn listed(&self) -> Result<i64> {
        let listed = self.at(NOW, || {
            staleness::list_overdue(self.conn, self.workspace, &entry::ListFilter::default())
        })?;
        let e1 = listed.iter().find(|item| item.entry.id == "e1");
        Ok(hours(e1.map_or(0, |item| item.overdue_by)))
    }

    /// The overdue time the retro counts for e1 since `hour`.
    fn retro(&self, hour: i64) -> Result<i64> {
        let since = Some(self.time(hour));
        let report = self.at(NOW, || {
            retro::report(self.conn, self.workspace, self.session, since)
        })?;
        let longest = &report.overdue.longest;
        let e1 = longest.iter().find(|time| time.entry == "e1");
        Ok(hours(e1.map_or(0, |time| time.secs)))
    }
}

fn hours(secs: i64) -> i64 {
    assert_eq!(secs % 3600, 0, "{secs}s isn't whole hours");
    secs / 3600
}

/// `s1`, in a workspace where work in `doing` is checked every [`RULE`] hours.
fn setup() -> (TestWorkspace, Session) {
    let (mut test, session) = session_without_checkpoint("s1");
    test.write(|tx| {
        tx.execute(
            "UPDATE statuses SET check_within_secs = ?1 WHERE name = 'doing'",
            [RULE * 3600],
        )?;
        Ok(())
    });
    (test, session)
}

/// What `body` gives, with whatever it wrote undone.
fn undone<T>(
    test: &mut TestWorkspace,
    body: impl FnOnce(&Connection, &Workspace) -> Result<T>,
) -> T {
    let workspace = test.workspace.clone();
    let mut given = None;
    let _: Result<()> = test.test.store.write_unscoped(|tx| {
        given = Some(body(tx, &workspace));
        Err(Error::new(ErrorCode::InvalidInput, "undone"))
    });
    given.unwrap().unwrap()
}

/// Runs `body` as the replay of another machine's operation, written at
/// `time`.
fn replay<T>(time: String, body: impl FnOnce() -> Result<T>) -> Result<T> {
    let this = Machine {
        gid: "0193a1b2-0000-7000-8000-000000000001".to_owned(),
        name: "mac".to_owned(),
        slot: 1,
    };
    let writer = Writer {
        known: vec![this.clone()],
        service: None,
        this,
    };
    let at = time.clone();
    scope::replay(
        "op".to_owned(),
        time,
        at,
        Some(writer),
        Recorded::default(),
        body,
    )
}
