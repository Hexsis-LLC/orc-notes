//! What a checkpoint asks about one entry's next step and about whether the
//! entry was updated, over every order of up to five events
//! (agent-paper-cuts FR-001 to FR-003, FR-008, AC-001 to AC-003). The
//! expected items come from [`Model`], which follows the spec's words, and
//! not from the code under test. Each event runs at its own time, a minute
//! after the one before.

mod support;

use orcnotes_core::checkpoint::{self, Checkpoint, ItemKind, ItemState};
use orcnotes_core::entry::{self, EntryEdit};
use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::next_step::NextStep;
use orcnotes_core::session::Session;
use orcnotes_core::session_work::{self, WriteOptions};
use orcnotes_core::sync::scope;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{ErrorCode, Result, checklist, clock, deadline, log};
use rusqlite::Connection;
use std::sync::OnceLock;
use support::{TestWorkspace, add_entry, reason, session_without_checkpoint};

use Event::{BlockerFinishes, Checklist, Confirm, Deadline, Edit, Name, Open, SetStep, Touch};

/// One thing that can happen to the entry or its session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    /// Its next step changes.
    SetStep,
    /// Its next step is confirmed.
    Confirm,
    /// Its body changes.
    Edit,
    Touch,
    /// A checklist item is added.
    Checklist,
    /// Its deadline moves.
    Deadline,
    /// A log line names it.
    Name,
    /// One of its [`BLOCKERS`] finishes.
    BlockerFinishes,
    /// A checkpoint opens, once every item of the one before is settled.
    Open,
}

impl Event {
    const ALL: [Event; 9] = [
        SetStep,
        Confirm,
        Edit,
        Touch,
        Checklist,
        Deadline,
        Name,
        BlockerFinishes,
        Open,
    ];
}

/// The unfinished entries that block e1 at the start. The walk leaves out
/// an order in which more finish.
const BLOCKERS: [&str; 2] = ["e2", "e3"];

mod given_an_entry_with_a_next_step_and_every_order_of_five_events {
    use super::*;

    /// Walked once for the tests here: from a session whose first
    /// checkpoint opened after the entry was added, and, one event shorter,
    /// from one with no checkpoint yet.
    fn walked() -> &'static Walk {
        static WALK: OnceLock<Walk> = OnceLock::new();
        WALK.get_or_init(Walk::of_every_order)
    }

    #[test]
    fn then_each_checkpoint_raises_what_the_spec_says() {
        assert_eq!(first(&walked().wrong_items), Vec::<String>::new());
    }

    #[test]
    fn then_an_event_is_refused_exactly_when_three_lines_made_the_entry_drift() {
        assert_eq!(first(&walked().wrong_refusals), Vec::<String>::new());
    }

    #[test]
    fn then_a_confirmation_settles_every_next_step_stale_item() {
        assert_eq!(first(&walked().unsettled), Vec::<String>::new());
    }

    #[test]
    fn then_the_walk_met_every_kind_it_checks() {
        let met = &walked().met;
        let missing: Vec<Option<ItemKind>> = [
            None,
            Some(ItemKind::Drifting),
            Some(ItemKind::BlockerFinished),
            Some(ItemKind::EntryNotUpdated),
            Some(ItemKind::NextStepStale),
        ]
        .into_iter()
        .filter(|kind| !met.contains(kind))
        .collect();
        assert_eq!(missing, vec![]);
    }
}

mod given_an_entry_whose_next_step_was_just_set {
    use super::*;

    #[test]
    fn when_one_line_names_it_then_no_checkpoint_asks_whether_its_step_is_stale() {
        let asked = raised(&[SetStep, Name, Open, Open, Open]);

        assert!(!asked.contains(&Some(ItemKind::NextStepStale)), "{asked:?}");
    }

    #[test]
    fn when_two_lines_name_it_then_no_checkpoint_asks_whether_its_step_is_stale() {
        let asked = raised(&[SetStep, Name, Name, Open, Open, Open]);

        assert!(!asked.contains(&Some(ItemKind::NextStepStale)), "{asked:?}");
    }

    #[test]
    fn when_a_line_names_it_then_only_the_second_checkpoint_asks_whether_it_was_updated() {
        assert_eq!(
            raised(&[SetStep, Name, Open, Open, Open]),
            vec![None, Some(ItemKind::EntryNotUpdated), None]
        );
    }

    #[test]
    fn when_a_line_names_it_and_then_its_checklist_changes_then_the_next_checkpoint_asks_about_its_step()
     {
        assert_eq!(
            raised(&[SetStep, Name, Checklist, Open]),
            vec![Some(ItemKind::NextStepStale)]
        );
    }

    #[test]
    fn when_only_its_checklist_changes_then_nothing_asks_about_its_step() {
        assert_eq!(raised(&[SetStep, Checklist, Open]), vec![None]);
    }

    #[test]
    fn when_a_line_names_it_and_then_its_deadline_moves_then_the_second_checkpoint_asks_whether_it_was_updated()
     {
        assert_eq!(
            raised(&[SetStep, Name, Deadline, Open, Open]),
            vec![None, Some(ItemKind::EntryNotUpdated)]
        );
    }

    #[test]
    fn when_it_is_edited_then_the_next_checkpoint_asks_about_its_step() {
        assert_eq!(
            raised(&[SetStep, Edit, Open]),
            vec![Some(ItemKind::NextStepStale)]
        );
    }

    #[test]
    fn when_it_is_edited_and_confirmed_then_nothing_asks_until_it_is_edited_again() {
        assert_eq!(
            raised(&[SetStep, Edit, Confirm, Open, Open, Edit, Open]),
            vec![None, None, Some(ItemKind::NextStepStale)]
        );
    }

    #[test]
    fn when_it_is_only_touched_then_nothing_asks_about_its_step() {
        assert_eq!(raised(&[SetStep, Touch, Open]), vec![None]);
    }

    #[test]
    fn when_three_lines_name_it_then_the_next_checkpoint_says_it_drifts() {
        assert_eq!(
            raised(&[SetStep, Name, Name, Name, Open]),
            vec![Some(ItemKind::Drifting)]
        );
    }
}

mod given_an_entry_whose_next_step_is_older_than_the_last_checkpoint {
    use super::*;

    #[test]
    fn when_a_line_names_it_then_the_next_checkpoint_asks_whether_it_was_updated() {
        assert_eq!(
            raised(&[SetStep, Open, Name, Open, Open]),
            vec![None, Some(ItemKind::EntryNotUpdated), None]
        );
    }
}

mod given_a_line_whose_question_a_finished_blocker_takes_the_place_of {
    use super::*;

    #[test]
    fn when_the_step_was_just_set_then_the_checkpoint_after_the_blockers_asks_whether_it_was_updated()
     {
        assert_eq!(
            raised(&[SetStep, Name, Open, BlockerFinishes, Open, Open, Open]),
            vec![
                None,
                Some(ItemKind::BlockerFinished),
                Some(ItemKind::EntryNotUpdated),
                None
            ]
        );
    }

    #[test]
    fn when_the_step_is_older_then_the_checkpoint_after_the_blockers_asks_whether_it_was_updated() {
        assert_eq!(
            raised(&[SetStep, Open, Name, BlockerFinishes, Open, Open, Open]),
            vec![
                None,
                Some(ItemKind::BlockerFinished),
                Some(ItemKind::EntryNotUpdated),
                None
            ]
        );
    }

    #[test]
    fn when_a_second_blocker_finishes_before_the_next_then_the_one_after_both_asks_whether_it_was_updated()
     {
        assert_eq!(
            raised(&[
                SetStep,
                Name,
                Open,
                BlockerFinishes,
                Open,
                BlockerFinishes,
                Open,
                Open,
            ]),
            vec![
                None,
                Some(ItemKind::BlockerFinished),
                Some(ItemKind::BlockerFinished),
                Some(ItemKind::EntryNotUpdated)
            ]
        );
    }
}

mod given_a_line_already_asked_about {
    use super::*;

    #[test]
    fn when_a_blocker_finishes_then_the_checkpoint_after_the_blockers_doesnt_ask_again() {
        assert_eq!(
            raised(&[SetStep, Name, Open, Open, BlockerFinishes, Open, Open]),
            vec![
                None,
                Some(ItemKind::EntryNotUpdated),
                Some(ItemKind::BlockerFinished),
                None
            ]
        );
    }

    #[test]
    fn when_a_new_line_names_it_and_a_blocker_finishes_then_the_checkpoint_after_the_blockers_asks_about_the_new_line()
     {
        assert_eq!(
            raised(&[SetStep, Open, Name, Open, Name, BlockerFinishes, Open, Open]),
            vec![
                None,
                Some(ItemKind::EntryNotUpdated),
                Some(ItemKind::BlockerFinished),
                Some(ItemKind::EntryNotUpdated)
            ]
        );
    }
}

mod given_a_next_step_set_and_an_edit_in_the_same_moment {
    use super::*;

    #[test]
    fn when_a_checkpoint_opens_then_it_asks_about_the_step() {
        let asked = after_a_first_checkpoint(|run| {
            run.event(SetStep)?;
            run.now -= 1;
            run.event(Edit)?;
            Ok(run.event(Open)?.map(|opened| asked(&opened)))
        });

        assert_eq!(asked, Some(Some(ItemKind::NextStepStale)));
    }
}

mod given_a_question_that_waits_and_the_checkpoint_before_its_checkpoint_removed {
    use super::*;

    #[test]
    fn when_the_next_checkpoint_opens_then_it_asks_whether_the_entry_was_updated() {
        let asked = after_a_first_checkpoint(|run| {
            for event in [SetStep, Name, Open] {
                run.event(event)?;
            }
            run.conn.execute_batch(
                "DELETE FROM checkpoint_items
                  WHERE checkpoint_id = (SELECT id FROM checkpoints WHERE number = 1);
                 DELETE FROM checkpoints WHERE number = 1;",
            )?;
            Ok(run.event(Open)?.map(|opened| asked(&opened)))
        });

        assert_eq!(asked, Some(Some(ItemKind::EntryNotUpdated)));
    }
}

mod given_a_next_step_stale_item_an_older_release_raised_over_a_line {
    use super::*;

    #[test]
    fn when_the_step_is_confirmed_then_the_item_is_settled() {
        let (mut test, session) = entry_without_checkpoint();
        let workspace = test.workspace.clone();

        let states = test.write(|tx| {
            let mut run = Run::new(tx, &workspace, &session);
            for event in [Open, Name, Open] {
                run.event(event)?;
            }
            tx.execute(
                "INSERT INTO checkpoint_items (checkpoint_id, number, kind, entry_id)
                 SELECT (SELECT MAX(id) FROM checkpoints), 99, 'next_step_stale', id
                   FROM entries WHERE number = 1",
                [],
            )?;
            tx.execute(
                "UPDATE checkpoints SET settled_at = NULL
                  WHERE id = (SELECT MAX(id) FROM checkpoints)",
                [],
            )?;
            run.confirm_as_a_session_write()?;
            Ok(step_items(&checkpoint::get(tx, &session, 2)?))
        });

        assert_eq!(states, vec![ItemState::Settled]);
    }
}

/// What the spec says a checkpoint asks about the entry, in its own words.
#[derive(Debug, Clone, Default)]
struct Model {
    now: usize,
    /// When it was last updated, a deadline aside.
    updated: usize,
    edited_since_step: bool,
    checklist_changed_since_step: bool,
    touched_since_step: bool,
    /// Lines that named it since its step was set or confirmed.
    lines_since_step: usize,
    /// When each of those no checkpoint has covered yet was written.
    unasked: Vec<usize>,
    /// Whether the step was set or confirmed since the last checkpoint.
    step_is_fresh: bool,
    /// Whether a blocker finished since the step last changed, with no
    /// checkpoint having said so.
    blocker_finished: bool,
    has_checkpoint: bool,
}

impl Model {
    fn new() -> Model {
        Model {
            step_is_fresh: true,
            ..Model::default()
        }
    }

    fn drifts(&self) -> bool {
        self.lines_since_step >= 3
    }

    /// Whether `event` is refused over the entry's drift: every write to it
    /// but the ones that look at its step.
    fn refuses(&self, event: Event) -> bool {
        self.drifts() && !matches!(event, SetStep | Confirm | BlockerFinishes | Open)
    }

    /// Whether a confirmation has anything to confirm: a line, or a change
    /// other than to the checklist or the deadline (FR-002).
    fn has_something_to_confirm(&self) -> bool {
        self.lines_since_step > 0 || self.edited_since_step || self.touched_since_step
    }

    /// Applies `event`, returning, for a checkpoint, the item it raises
    /// about the entry.
    fn apply(&mut self, event: Event) -> Option<ItemKind> {
        self.now += 1;
        match event {
            Confirm if !self.has_something_to_confirm() => {}
            SetStep | Confirm => {
                *self = Model {
                    now: self.now,
                    updated: self.now,
                    step_is_fresh: true,
                    // A confirmation leaves the step as it was.
                    blocker_finished: self.blocker_finished && event == Confirm,
                    has_checkpoint: self.has_checkpoint,
                    ..Model::default()
                };
            }
            Edit => {
                self.edited_since_step = true;
                self.updated = self.now;
            }
            Touch => {
                self.touched_since_step = true;
                self.updated = self.now;
            }
            Checklist => {
                self.checklist_changed_since_step = true;
                self.updated = self.now;
            }
            Deadline => {}
            Name => {
                self.lines_since_step += 1;
                self.unasked.push(self.now);
            }
            BlockerFinishes => self.blocker_finished = true,
            Open => return self.open(),
        }
        None
    }

    fn open(&mut self) -> Option<ItemKind> {
        let says_blocker_finished = self.blocker_finished && !self.drifts();
        // A fresh step, a first checkpoint, or one that says a blocker
        // finished leaves the question whether the entry was updated to the
        // next one (FR-003).
        let covered = if self.step_is_fresh || !self.has_checkpoint || says_blocker_finished {
            Vec::new()
        } else {
            std::mem::take(&mut self.unasked)
        };
        self.step_is_fresh = false;
        self.has_checkpoint = true;
        if self.drifts() {
            Some(ItemKind::Drifting)
        } else if says_blocker_finished {
            self.blocker_finished = false;
            Some(ItemKind::BlockerFinished)
        } else if covered.iter().any(|line| *line > self.updated) {
            Some(ItemKind::EntryNotUpdated)
        } else if self.edited_since_step
            || (self.checklist_changed_since_step && self.lines_since_step > 0)
        {
            Some(ItemKind::NextStepStale)
        } else {
            None
        }
    }
}

/// The events run against the real rules, each at its own time.
struct Run<'a> {
    conn: &'a Connection,
    workspace: &'a Workspace,
    session: &'a Session,
    started: String,
    now: usize,
    /// How many of e1's blockers finished.
    finished: usize,
}

impl<'a> Run<'a> {
    fn new(conn: &'a Connection, workspace: &'a Workspace, session: &'a Session) -> Run<'a> {
        Run {
            conn,
            workspace,
            session,
            started: clock::system_now(),
            now: 0,
            finished: 0,
        }
    }

    fn at(&self) -> String {
        clock::later(&self.started, 60 * self.now as i64).unwrap()
    }

    /// Runs `event`, returning the checkpoint it opened. A confirmation
    /// with nothing to confirm changes nothing.
    fn event(&mut self, event: Event) -> Result<Option<Checkpoint>> {
        self.now += 1;
        let (conn, workspace, session) = (self.conn, self.workspace, self.session);
        let step = self.now;
        let at = self.at();
        scope::record(at.clone(), None, || match event {
            SetStep => {
                let next = NextStep::new(&format!("Step {step}."), "agent")?;
                entry::set_next_step(conn, workspace, session, "e1", &next).map(|_| None)
            }
            Confirm => {
                let why = reason("still right");
                match entry::confirm_next_step(conn, workspace, session, "e1", &why) {
                    Err(error) if error.code == ErrorCode::NoChange => Ok(None),
                    confirmed => confirmed.map(|_| None),
                }
            }
            Edit => {
                let edit = EntryEdit {
                    body: Some(format!("Body {step}.")),
                    ..Default::default()
                };
                entry::edit(conn, workspace, session, "e1", &edit).map(|_| None)
            }
            Touch => entry::touch(conn, workspace, session, "e1", &reason("looked")).map(|_| None),
            Checklist => {
                let item = [format!("Item {step}")];
                checklist::add(conn, workspace, session, "e1", &item).map(|_| None)
            }
            Deadline => {
                let when = clock::later(&at, 30 * 86_400).unwrap();
                let why = reason("moved");
                let given = deadline::Given {
                    reason: Some(&why),
                    ..Default::default()
                };
                deadline::set(conn, workspace, session, "e1", &when, given).map(|_| None)
            }
            Name => log::add(conn, workspace, session, "Named", &["e1".to_owned()]).map(|_| None),
            BlockerFinishes => {
                let blocker = BLOCKERS[self.finished];
                self.finished += 1;
                entry::set_status(conn, workspace, session, blocker, "done").map(|_| None)
            }
            Open => {
                settle_pending(conn, &at)?;
                checkpoint::run(conn, workspace, session).map(Some)
            }
        })
        .0
    }

    /// Confirms the step as `entry next --still-current` does, through the
    /// session write that settles what it resolves.
    fn confirm_as_a_session_write(&mut self) -> Result<()> {
        self.now += 1;
        let (conn, workspace, session) = (self.conn, self.workspace, self.session);
        scope::record(self.at(), None, || {
            session_work::session_write(
                conn,
                workspace,
                session,
                &WriteOptions::confirming_next_step("e1"),
                || entry::confirm_next_step(conn, workspace, session, "e1", &reason("still right")),
            )
            .map(|_| ())
        })
        .0
    }
}

/// Every order of events walked, with what differed from the model.
#[derive(Default)]
struct Walk {
    wrong_items: Vec<String>,
    wrong_refusals: Vec<String>,
    unsettled: Vec<String>,
    met: Vec<Option<ItemKind>>,
}

impl Walk {
    /// Walks every order, in three threads with a database each, split by
    /// the first event.
    fn of_every_order() -> Walk {
        let parts: Vec<Walk> = std::thread::scope(|threads| {
            let started: Vec<_> = Event::ALL
                .chunks(3)
                .map(|firsts| {
                    threads.spawn(move || {
                        let mut walk = Walk::default();
                        walk.run(&[Open], firsts, 5);
                        walk.run(&[], firsts, 4);
                        walk
                    })
                })
                .collect();
            started
                .into_iter()
                .map(|part| part.join().unwrap())
                .collect()
        });
        let mut walk = Walk::default();
        for part in parts {
            walk.wrong_items.extend(part.wrong_items);
            walk.wrong_refusals.extend(part.wrong_refusals);
            walk.unsettled.extend(part.unsettled);
            walk.met.extend(part.met);
        }
        walk
    }

    /// Walks every order of up to `depth` events after `before` that starts
    /// with one of `firsts`, each branch in a savepoint it rolls back.
    fn run(&mut self, before: &[Event], firsts: &[Event], depth: usize) {
        let (mut test, session) = entry_without_checkpoint();
        // Every branch rolls back, which costs a file for each unless the
        // savepoints' journals stay in memory.
        let connection = test.test.store.connection();
        connection
            .pragma_update(None, "temp_store", "MEMORY")
            .unwrap();
        let workspace = test.workspace.clone();
        test.write(|tx| {
            let mut run = Run::new(tx, &workspace, &session);
            let mut model = Model::new();
            for event in before {
                run.event(*event)?;
                model.apply(*event);
            }
            self.branch(&mut run, &model, &mut before.to_vec(), firsts, depth)
        });
    }

    fn branch(
        &mut self,
        run: &mut Run<'_>,
        model: &Model,
        path: &mut Vec<Event>,
        next: &[Event],
        depth: usize,
    ) -> Result<()> {
        for event in next.iter().copied() {
            // Only a checkpoint is checked, so no order ends in anything else.
            if depth == 1 && event != Open {
                continue;
            }
            if event == BlockerFinishes && run.finished == BLOCKERS.len() {
                continue;
            }
            path.push(event);
            let started = (run.now, run.finished);
            run.conn.execute_batch(&format!("SAVEPOINT walk{depth}"))?;
            let mut after = model.clone();
            let refused = model.refuses(event);
            match run.event(event) {
                Err(error) if error.code == ErrorCode::EntryDrifting => {
                    if !refused {
                        self.wrong_refusals.push(format!("{path:?}: refused"));
                    }
                }
                Err(error) => return Err(error),
                Ok(_) if refused => self.wrong_refusals.push(format!("{path:?}: not refused")),
                Ok(opened) => {
                    let expected = after.apply(event);
                    if let Some(opened) = opened {
                        self.check(run, path, expected, &opened)?;
                    }
                    if depth > 1 {
                        self.branch(run, &after, path, &Event::ALL, depth - 1)?;
                    }
                }
            }
            run.conn
                .execute_batch(&format!("ROLLBACK TO walk{depth}; RELEASE walk{depth}"))?;
            (run.now, run.finished) = started;
            path.pop();
        }
        Ok(())
    }

    fn check(
        &mut self,
        run: &mut Run<'_>,
        path: &[Event],
        expected: Option<ItemKind>,
        opened: &Checkpoint,
    ) -> Result<()> {
        let found = asked(opened);
        if !self.met.contains(&found) {
            self.met.push(found);
        }
        if found != expected {
            self.wrong_items
                .push(format!("{path:?}: {found:?}, not {expected:?}"));
        }
        if found == Some(ItemKind::NextStepStale) {
            let started = run.now;
            run.conn.execute_batch("SAVEPOINT confirmed")?;
            let confirmed = run.confirm_as_a_session_write();
            let number = checkpoint::parse_id(&opened.id)?;
            let states = step_items(&checkpoint::get(run.conn, run.session, number)?);
            if confirmed.is_err() || states != [ItemState::Settled] {
                self.unsettled
                    .push(format!("{path:?}: {confirmed:?}, {states:?}"));
            }
            run.conn
                .execute_batch("ROLLBACK TO confirmed; RELEASE confirmed")?;
            run.now = started;
        }
        Ok(())
    }
}

/// What each checkpoint among `events` asks about the entry, after a first
/// checkpoint that opened before them.
fn raised(events: &[Event]) -> Vec<Option<ItemKind>> {
    after_a_first_checkpoint(|run| {
        let mut raised = Vec::new();
        for event in events {
            if let Some(opened) = run.event(*event)? {
                raised.push(asked(&opened));
            }
        }
        Ok(raised)
    })
}

/// What `act` returns, run after a first checkpoint opened.
fn after_a_first_checkpoint<T>(act: impl FnOnce(&mut Run<'_>) -> Result<T>) -> T {
    let (mut test, session) = entry_without_checkpoint();
    let workspace = test.workspace.clone();
    test.write(|tx| {
        let mut run = Run::new(tx, &workspace, &session);
        run.event(Open)?;
        act(&mut run)
    })
}

/// The kind of the item `checkpoint` raises about e1's step or whether it
/// was updated: its one entry item, leaving out the checklist's and the
/// deadline's, which come beside it.
fn asked(checkpoint: &Checkpoint) -> Option<ItemKind> {
    checkpoint
        .items
        .iter()
        .filter(|item| item.subject.as_deref() == Some("e1"))
        .map(|item| item.kind)
        .find(|kind| {
            !matches!(
                kind,
                ItemKind::ChecklistOpen | ItemKind::DeadlineNear | ItemKind::DeadlinePassed
            )
        })
}

/// The state of each `next_step_stale` item of `checkpoint`.
fn step_items(checkpoint: &Checkpoint) -> Vec<ItemState> {
    checkpoint
        .items
        .iter()
        .filter(|item| item.kind == ItemKind::NextStepStale)
        .map(|item| item.state)
        .collect()
}

/// A session with no checkpoint yet, holding e1 and its [`BLOCKERS`]. Its
/// next step was set a second after they were linked, so the links aren't
/// changes since.
fn entry_without_checkpoint() -> (TestWorkspace, Session) {
    let (mut test, session) = session_without_checkpoint("s1");
    add_entry(&mut test, &session, "ship", "work", "todo");
    for blocker in BLOCKERS {
        add_entry(&mut test, &session, blocker, "work", "doing");
    }
    let workspace = test.workspace.clone();
    test.write(|tx| {
        for blocker in BLOCKERS {
            link::link(tx, &workspace, &session, "e1", LinkKind::BlockedBy, blocker)?;
        }
        let at = clock::later(&clock::system_now(), 1).unwrap();
        let next = NextStep::new("Start.", "agent")?;
        scope::record(at, None, || {
            entry::set_next_step(tx, &workspace, &session, "e1", &next)
        })
        .0
    });
    (test, session)
}

/// Settles what is pending in every checkpoint at `at`, leaving the entry
/// as it is: a finished blocker as `still-current`, and the rest whatever
/// they ask.
fn settle_pending(conn: &Connection, at: &str) -> Result<()> {
    conn.execute(
        "UPDATE checkpoint_items SET settled_at = ?1,
                outcome = CASE kind WHEN 'blocker_finished' THEN 'still-current' ELSE 'none' END
          WHERE outcome IS NULL",
        [at],
    )?;
    conn.execute(
        "UPDATE checkpoints SET settled_at = ?1 WHERE settled_at IS NULL",
        [at],
    )?;
    Ok(())
}

/// The first few of `found`, enough to see what is wrong.
fn first(found: &[String]) -> Vec<String> {
    found.iter().take(10).cloned().collect()
}
