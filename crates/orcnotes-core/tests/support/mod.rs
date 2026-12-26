//! Shared helpers for the core's integration tests.
#![allow(dead_code)]

pub mod git;

use orcnotes_core::detect::Locator;
use orcnotes_core::workspace::{self, InitSource, Workspace};
use orcnotes_core::{Error, Result, Store};
use rusqlite::Connection;
use tempfile::TempDir;

/// A store in its own temporary data folder, removed when dropped.
pub struct TestStore {
    pub dir: TempDir,
    pub store: Store,
}

impl TestStore {
    pub fn new() -> TestStore {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        TestStore { dir, store }
    }
}

/// A store holding one workspace created from the Baseline.
pub struct TestWorkspace {
    pub test: TestStore,
    pub workspace: Workspace,
}

impl TestWorkspace {
    pub fn new() -> TestWorkspace {
        TestWorkspace::with_source(InitSource::Baseline)
    }

    pub fn with_source(source: InitSource) -> TestWorkspace {
        let mut test = TestStore::new();
        let workspace = test
            .store
            .write(|tx| {
                workspace::init(
                    tx,
                    &Locator::Repository("/repos/test".into()),
                    None,
                    &source,
                )
            })
            .unwrap();
        TestWorkspace { test, workspace }
    }

    /// Runs a write that must succeed.
    pub fn write<T>(&mut self, f: impl FnOnce(&Connection) -> Result<T>) -> T {
        self.test.store.write(f).unwrap()
    }

    /// Runs a write that must fail, returning its error.
    pub fn write_err<T: std::fmt::Debug>(
        &mut self,
        f: impl FnOnce(&Connection) -> Result<T>,
    ) -> Error {
        self.test.store.write(f).unwrap_err()
    }

    /// Runs a read that must succeed.
    pub fn read<T>(&mut self, f: impl FnOnce(&Connection) -> Result<T>) -> T {
        self.test.store.read(f).unwrap()
    }
}

/// Starts a session `name` in the workspace with the `claude-code` harness,
/// then opens and settles its first checkpoint, so its session writes in a
/// test, which runs well within the checkpoint's minimum interval, never
/// bring one due. The tests of checkpoints use
/// [`session_without_checkpoint`] instead.
pub fn start_session(test: &mut TestWorkspace, name: &str) -> orcnotes_core::session::Session {
    let workspace = test.workspace.clone();
    let session =
        test.write(|tx| orcnotes_core::session::start(tx, &workspace, name, "claude-code"));
    settle_first_checkpoint(test, &session);
    session
}

/// Opens `session`'s first checkpoint with `checkpoint run` and settles its
/// one item, the friction question of a session that has done nothing yet,
/// as `none`.
pub fn settle_first_checkpoint(
    test: &mut TestWorkspace,
    session: &orcnotes_core::session::Session,
) {
    use orcnotes_core::checkpoint::{self, ItemId, Outcome, Settle};
    let workspace = test.workspace.clone();
    test.write(|tx| {
        let opened = checkpoint::run(tx, &workspace, session)?;
        let ids = opened
            .pending()
            .map(|item| ItemId::parse(&item.id))
            .collect::<Result<Vec<_>>>()?;
        let settle = Settle {
            outcome: Outcome::NoFriction,
            note: None,
            follow_ups: None,
        };
        checkpoint::settle(tx, &workspace, session, &ids, &settle)
    });
}

/// Runs `session close` on the session `name` in its own transaction, as
/// the CLI does, keeping whatever the attempt commits, and returns the
/// closed session or the refusal.
pub fn close_session(
    test: &mut TestWorkspace,
    name: &str,
) -> Result<orcnotes_core::session::Session> {
    let workspace = test.workspace.clone();
    test.test
        .store
        .write(|tx| orcnotes_core::session_work::close(tx, &workspace, name))?
        .into_result()
}

/// Acknowledges every instruction pending in the session `name`, and every
/// close instruction it has yet to acknowledge, so it can write and close.
/// A close instruction is pending only once a close is refused over it, so
/// when any is due this attempts a close, which the session, empty by then,
/// refuses over them, then acknowledges each.
pub fn ack_all(test: &mut TestWorkspace, name: &str) {
    use orcnotes_core::ErrorCode;
    use orcnotes_core::instruction;
    ack_pending(test, name);
    let workspace = test.workspace.clone();
    let close_due = test.read(|tx| {
        let found = orcnotes_core::session::find(tx, &workspace, name)?;
        instruction::close_due(tx, &workspace, &found)
    });
    if close_due.is_empty() {
        return;
    }
    let refused = close_session(test, name).expect_err("the close wasn't refused");
    assert_eq!(
        refused.code,
        ErrorCode::InstructionsPending,
        "the close of {name} wasn't refused over its close instructions: {}",
        refused.message
    );
    ack_pending(test, name);
}

/// Acknowledges every instruction pending in the session `name`.
fn ack_pending(test: &mut TestWorkspace, name: &str) {
    use orcnotes_core::instruction;
    let workspace = test.workspace.clone();
    test.write(|tx| {
        let found = orcnotes_core::session::find(tx, &workspace, name)?;
        for pending in instruction::pending(tx, &found)? {
            instruction::ack(tx, &workspace, &found, &pending.instruction.id, None)?;
        }
        Ok(())
    });
}

/// Inserts an entry directly into the tables, with its first version, and
/// returns its row ID. For tests that predate the entry API.
pub fn insert_entry(
    tx: &Connection,
    workspace: &Workspace,
    session: &orcnotes_core::session::Session,
    workflow: &str,
    status: &str,
    title: &str,
) -> Result<i64> {
    let workflow = orcnotes_core::workflow::get(tx, workspace, workflow)?;
    let status = workflow.status(status)?.id;
    let number: i64 = tx.query_row(
        "UPDATE workspaces SET next_entry_number = next_entry_number + 1 WHERE id = ?1
         RETURNING next_entry_number - 1",
        [workspace.id],
        |row| row.get(0),
    )?;
    tx.execute(
        "INSERT INTO entries (workspace_id, number, session_id, workflow_id, status_id, title, version, created_at, updated_at, checked_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, 'now', 'now', 'now')",
        rusqlite::params![workspace.id, number, session.id, workflow.id, status, title],
    )?;
    let row = tx.last_insert_rowid();
    orcnotes_core::version::write_version(tx, row, session.id)?;
    Ok(row)
}

/// The status name and latest version of an entry row.
pub fn entry_state(conn: &rusqlite::Connection, row: i64) -> (String, i64) {
    conn.query_row(
        "SELECT s.name, e.version FROM entries e JOIN statuses s ON s.id = e.status_id WHERE e.id = ?1",
        [row],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .unwrap()
}

/// The next step the helpers give an entry that needs one.
pub const NEXT_STEP: &str = "Carry on.";

/// The next step [`NEXT_STEP`], taken by the agent, for commands that
/// require one.
pub fn next_step() -> orcnotes_core::next_step::NextStep {
    orcnotes_core::next_step::NextStep::new(NEXT_STEP, "agent").unwrap()
}

/// Whether `status` is in the done group of the workflow of entry `id`.
fn finishes(
    tx: &Connection,
    workspace: &Workspace,
    id: &str,
    workflow: Option<&str>,
    status: &str,
) -> Result<bool> {
    let workflow = match workflow {
        Some(name) => name.to_owned(),
        None => orcnotes_core::entry::get(tx, workspace, id)?.workflow,
    };
    let workflow = orcnotes_core::workflow::get(tx, workspace, &workflow)?;
    Ok(workflow
        .status(status)
        .is_ok_and(|found| found.group == orcnotes_core::types::StatusGroup::Done))
}

/// `notes` with the next step [`next_step`] when the entry lands in an
/// unfinished `status` of `workflow` (its own when `None`), which needs one,
/// and as they are when it finishes, which takes none.
pub fn with_next_step<'a>(
    tx: &Connection,
    workspace: &Workspace,
    id: &str,
    workflow: Option<&str>,
    status: &str,
    notes: orcnotes_core::entry::ChangeNotes<'a>,
    next: &'a orcnotes_core::next_step::NextStep,
) -> Result<orcnotes_core::entry::ChangeNotes<'a>> {
    Ok(if finishes(tx, workspace, id, workflow, status)? {
        notes
    } else {
        notes.with_next_step(next)
    })
}

/// Moves an entry to `status`, giving it the next step [`next_step`] when
/// `status` is unfinished, as a move there needs.
pub fn set_status(
    tx: &Connection,
    workspace: &Workspace,
    session: &orcnotes_core::session::Session,
    id: &str,
    status: &str,
) -> Result<orcnotes_core::entry::Entry> {
    set_status_with(tx, workspace, session, id, status, Default::default())
}

/// [`set_status`] with `notes`.
pub fn set_status_with(
    tx: &Connection,
    workspace: &Workspace,
    session: &orcnotes_core::session::Session,
    id: &str,
    status: &str,
    notes: orcnotes_core::entry::ChangeNotes<'_>,
) -> Result<orcnotes_core::entry::Entry> {
    let next = next_step();
    let notes = with_next_step(tx, workspace, id, None, status, notes, &next)?;
    orcnotes_core::entry::set_status_with(tx, workspace, session, id, status, notes)
}

/// Moves an entry to `status` of `workflow` with `notes` and the next step
/// [`next_step`], which a move to another workflow always needs.
pub fn set_workflow_with(
    tx: &Connection,
    workspace: &Workspace,
    session: &orcnotes_core::session::Session,
    id: &str,
    workflow: &str,
    status: &str,
    notes: orcnotes_core::entry::ChangeNotes<'_>,
) -> Result<orcnotes_core::entry::Entry> {
    let next = next_step();
    orcnotes_core::entry::set_workflow_with(
        tx,
        workspace,
        session,
        id,
        workflow,
        status,
        notes.with_next_step(&next),
    )
}

/// Restores an entry with the reason `why`, giving it the next step
/// [`next_step`] when it comes back unfinished, as only data from before
/// deletion was guarded can.
pub fn restore(
    tx: &Connection,
    workspace: &Workspace,
    session: &orcnotes_core::session::Session,
    id: &str,
    why: &orcnotes_core::types::Reason,
) -> Result<orcnotes_core::entry::Entry> {
    let next = next_step();
    let status = orcnotes_core::entry::get(tx, workspace, id)?.status;
    let notes = orcnotes_core::entry::ChangeNotes::reason(why);
    let notes = with_next_step(tx, workspace, id, None, &status, notes, &next)?;
    orcnotes_core::entry::restore_with(tx, workspace, session, id, notes)
}

/// [`set_workflow_with`] with no other notes.
pub fn set_workflow(
    tx: &Connection,
    workspace: &Workspace,
    session: &orcnotes_core::session::Session,
    id: &str,
    workflow: &str,
    status: &str,
) -> Result<orcnotes_core::entry::Entry> {
    set_workflow_with(
        tx,
        workspace,
        session,
        id,
        workflow,
        status,
        Default::default(),
    )
}

/// Adds an entry through the entry API in the acting session, in `status`.
pub fn add_entry(
    test: &mut TestWorkspace,
    session: &orcnotes_core::session::Session,
    title: &str,
    workflow: &str,
    status: &str,
) -> orcnotes_core::entry::Entry {
    let workspace = test.workspace.clone();
    let new = orcnotes_core::entry::NewEntry {
        title: title.to_owned(),
        workflow: workflow.to_owned(),
        status: status.to_owned(),
        next_step: Some(next_step()),
        ..Default::default()
    };
    test.write(|tx| orcnotes_core::entry::add(tx, &workspace, session, &new))
}

/// Adds an entry in `doing` of `workflow` (`work` or `check`) and finishes
/// it along the transition to `done`, since no entry starts finished.
pub fn add_done_entry(
    test: &mut TestWorkspace,
    session: &orcnotes_core::session::Session,
    title: &str,
    workflow: &str,
) -> orcnotes_core::entry::Entry {
    let added = add_entry(test, session, title, workflow, "doing");
    let workspace = test.workspace.clone();
    test.write(|tx| set_status(tx, &workspace, session, &added.id, "done"))
}

/// A reason, for commands that require one.
pub fn reason(text: &str) -> orcnotes_core::types::Reason {
    orcnotes_core::types::Reason::new(text, "reason").unwrap()
}

/// The user's words, as `session delete` takes them.
pub fn words(text: &str) -> orcnotes_core::types::UserSaid {
    orcnotes_core::types::UserSaid::new(text).unwrap()
}

/// Marks entry number `number` deleted directly in the tables, without a
/// version, as data written before deletion was guarded may hold it.
pub fn mark_deleted(test: &mut TestWorkspace, number: i64) {
    test.write(|tx| {
        tx.execute(
            "UPDATE entries SET deleted_at = 'now' WHERE number = ?1",
            [number],
        )?;
        Ok(())
    });
}
/// A reason with this text, for the changes that require one.
pub fn reason_of(text: &str) -> orcnotes_core::types::Reason {
    orcnotes_core::types::Reason::new(text, "reason").unwrap()
}

/// Moves an entry to `status` with the reason `why`, for a move that needs
/// one, such as into `dropped` or reopening `done`.
pub fn set_status_because(
    tx: &Connection,
    workspace: &Workspace,
    session: &orcnotes_core::session::Session,
    id: &str,
    status: &str,
    why: &str,
) -> Result<orcnotes_core::entry::Entry> {
    let reason = reason(why);
    set_status_with(
        tx,
        workspace,
        session,
        id,
        status,
        orcnotes_core::entry::ChangeNotes::reason(&reason),
    )
}

/// A human note in the required shape, with `summary` under `## What this
/// is`, so notes written from different summaries differ.
pub fn noted(summary: &str) -> String {
    format!(
        "## What this is\n\n{summary}\n\n## What I need from you\n\nAn answer.\n\n## Why it needs you\n\nOnly a person can give it.\n\n## Options\n\n1. Yes.\n2. No.\n\n## My recommendation\n\nOption 1.\n\n## How to answer\n\nTell me in the chat.\n"
    )
}

/// A human note in the required shape around `summary`, for commands that
/// write one.
pub fn human_note(summary: &str) -> orcnotes_core::types::HumanNote {
    orcnotes_core::types::HumanNote::new(&noted(summary)).unwrap()
}

/// The human notes of a workflow-level change, from JSON such as
/// `{"e1": "..."}` mapping each entry to a summary, each note in the
/// required shape around its summary.
pub fn human_notes(json: &str) -> orcnotes_core::workflow::HumanNotes {
    orcnotes_core::workflow::HumanNotes::parse(&noted_json(json)).unwrap()
}

/// `--human-notes` JSON such as `{"e1": "..."}` with each summary made a
/// note in the required shape.
pub fn noted_json(json: &str) -> String {
    let summaries: serde_json::Map<String, serde_json::Value> = serde_json::from_str(json).unwrap();
    let notes: serde_json::Map<String, serde_json::Value> = summaries
        .into_iter()
        .map(|(id, summary)| (id, noted(summary.as_str().unwrap()).into()))
        .collect();
    serde_json::Value::Object(notes).to_string()
}

/// Moves an entry to `status` writing the human note `note`, for a move into
/// a status that needs the human.
pub fn set_status_noted(
    tx: &Connection,
    workspace: &Workspace,
    session: &orcnotes_core::session::Session,
    id: &str,
    status: &str,
    note: &str,
) -> Result<orcnotes_core::entry::Entry> {
    let note = human_note(note);
    set_status_with(
        tx,
        workspace,
        session,
        id,
        status,
        orcnotes_core::entry::ChangeNotes::human_note(&note),
    )
}

/// Adds an entry in `status` with the human note `note`, for a status that
/// needs the human.
pub fn add_entry_noted(
    test: &mut TestWorkspace,
    session: &orcnotes_core::session::Session,
    title: &str,
    workflow: &str,
    status: &str,
    note: &str,
) -> orcnotes_core::entry::Entry {
    let workspace = test.workspace.clone();
    let new = orcnotes_core::entry::NewEntry {
        title: title.to_owned(),
        workflow: workflow.to_owned(),
        status: status.to_owned(),
        human_note: Some(human_note(note)),
        next_step: Some(next_step()),
        ..Default::default()
    };
    test.write(|tx| orcnotes_core::entry::add(tx, &workspace, session, &new))
}

/// Creates the workflow `name` with `statuses`, in order, and
/// `transitions` (a `from` of `None` means from any status), building it in
/// the order a workflow must be built so no unfinished status is ever left
/// without a path to done: its done statuses first, then a transition from
/// any status to the first of them, then the other statuses and the
/// transitions, then the statuses moved into order and the from-any
/// transition removed unless `transitions` holds it.
pub fn build_workflow(
    tx: &Connection,
    workspace: &Workspace,
    session: &orcnotes_core::session::Session,
    name: &str,
    statuses: &[(&str, orcnotes_core::types::StatusGroup)],
    transitions: &[(Option<&str>, &str)],
) -> Result<orcnotes_core::workflow::Workflow> {
    use orcnotes_core::types::StatusGroup;
    use orcnotes_core::workflow::{self, NewStatus, StatusChange};
    workflow::create(tx, workspace, session, name)?;
    let (done, unfinished): (Vec<_>, Vec<_>) = statuses
        .iter()
        .partition(|(_, group)| *group == StatusGroup::Done);
    for (status, group) in done.iter().chain(unfinished.iter()) {
        let new = NewStatus {
            name: status,
            group: Some(*group),
            ..Default::default()
        };
        workflow::add_status(tx, workspace, session, name, new)?;
        if status == &done[0].0 {
            workflow::add_transition(tx, workspace, session, name, None, done[0].0, false)?;
        }
    }
    for (from, to) in transitions {
        if (*from, *to) != (None, done[0].0) {
            workflow::add_transition(tx, workspace, session, name, *from, to, false)?;
        }
    }
    for (index, (status, _)) in statuses.iter().enumerate() {
        let current = workflow::get(tx, workspace, name)?;
        if current.status_names()[index] != *status {
            let change = StatusChange {
                position: Some(index + 1),
                ..Default::default()
            };
            workflow::set_status(tx, workspace, session, name, status, change)?;
        }
    }
    if !transitions.contains(&(None, done[0].0)) {
        workflow::remove_transition(tx, workspace, session, name, None, done[0].0)?;
    }
    workflow::get(tx, workspace, name)
}

/// The reason the helpers below give for a workflow change that moves
/// entries, which needs one.
pub const MOVE_REASON: &str = "reshaping the workflow";

/// Removes the status `status` of `workflow`, moving its entries to `to`
/// with the reason [`MOVE_REASON`].
pub fn remove_status_moving(
    tx: &Connection,
    workspace: &Workspace,
    session: &orcnotes_core::session::Session,
    workflow: &str,
    status: &str,
    to: &str,
) -> Result<orcnotes_core::workflow::Workflow> {
    let why = reason(MOVE_REASON);
    orcnotes_core::workflow::remove_status_with(
        tx,
        workspace,
        session,
        workflow,
        status,
        Some(to),
        orcnotes_core::workflow::ChangeOptions::reason(&why),
    )
    .map(|changed| changed.workflow)
}

/// Deletes the workflow `workflow`, moving its entries to `to` with the
/// reason [`MOVE_REASON`].
pub fn delete_moving(
    tx: &Connection,
    workspace: &Workspace,
    session: &orcnotes_core::session::Session,
    workflow: &str,
    to: (&str, &str),
) -> Result<orcnotes_core::workflow::Workflow> {
    let why = reason(MOVE_REASON);
    orcnotes_core::workflow::delete_with(
        tx,
        workspace,
        session,
        workflow,
        Some(to),
        orcnotes_core::workflow::ChangeOptions::reason(&why),
    )
    .map(|changed| changed.workflow)
}

/// Records one occurrence of `kind` under `key` in `session` as `friction
/// add` does, a session write, requiring success.
pub fn record_friction(
    test: &mut TestWorkspace,
    session: &orcnotes_core::session::Session,
    kind: &str,
    key: &str,
) -> orcnotes_core::friction::Recorded {
    let workspace = test.workspace.clone();
    test.write(|tx| {
        let kind = kind.parse()?;
        let key = orcnotes_core::friction::FrictionKey::new(key)?;
        let recorded = orcnotes_core::session_work::session_write(
            tx,
            &workspace,
            session,
            &orcnotes_core::session_work::WriteOptions::skipping_checkpoint(),
            || orcnotes_core::friction::add(tx, &workspace, session, kind, &key, None),
        )?
        .value;
        Ok(recorded)
    })
}

/// Settles `key` in `session` with `outcome` as `friction settle` does,
/// returning the settlement or the refusal.
pub fn settle_friction(
    test: &mut TestWorkspace,
    session: &orcnotes_core::session::Session,
    key: &str,
    outcome: &orcnotes_core::friction::Outcome,
) -> Result<orcnotes_core::friction::Settled> {
    let workspace = test.workspace.clone();
    test.test.store.write(|tx| {
        let key = orcnotes_core::friction::FrictionKey::new(key)?;
        orcnotes_core::session_work::settle_friction(tx, session, || {
            orcnotes_core::friction::settle(tx, &workspace, session, &key, outcome)
        })
    })
}

/// Sets, or with `None` clears, a friction policy for `kind` (`None` for
/// every kind) in `scope`, with the user's words `words`, returning the
/// policy event or the refusal.
pub fn set_friction_policy(
    test: &mut TestWorkspace,
    scope: orcnotes_core::friction::Scope,
    kind: Option<&str>,
    mode: Option<&str>,
    words: &str,
) -> Result<orcnotes_core::friction::PolicyEvent> {
    let workspace = test.workspace.clone();
    test.test.store.write(|tx| {
        let kind = kind.map(str::parse).transpose()?;
        let mode = mode.map(str::parse).transpose()?;
        let words = orcnotes_core::types::UserSaid::new(words)?;
        orcnotes_core::friction::set_policy(tx, scope, Some(&workspace), kind, mode, &words, None)
    })
}

/// The number of rows in each friction table, in the order keys,
/// occurrences, settlements, policies, policy events, plus the number of
/// instructions.
pub fn friction_tables(test: &mut TestWorkspace) -> [i64; 6] {
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT (SELECT COUNT(*) FROM friction_keys),
                    (SELECT COUNT(*) FROM friction_occurrences),
                    (SELECT COUNT(*) FROM friction_settlements),
                    (SELECT COUNT(*) FROM friction_policies),
                    (SELECT COUNT(*) FROM friction_policy_events),
                    (SELECT COUNT(*) FROM instructions)",
            [],
            |row| {
                Ok([
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ])
            },
        )?)
    })
}

/// The baseline with the session `name`, its start instructions
/// acknowledged and no checkpoint, so its first session write opens one,
/// and no `every:<N>` instruction, so no instruction holds its writes. For
/// the tests of checkpoints.
pub fn session_without_checkpoint(name: &str) -> (TestWorkspace, orcnotes_core::session::Session) {
    let mut test = TestWorkspace::new();
    let workspace = test.workspace.clone();
    test.write(|tx| {
        tx.execute(
            "UPDATE instructions SET removed_at = 'now' WHERE cadence LIKE 'every:%'",
            [],
        )?;
        Ok(())
    });
    let session =
        test.write(|tx| orcnotes_core::session::start(tx, &workspace, name, "claude-code"));
    ack_all(&mut test, name);
    (test, session)
}

/// Writes a log line naming `entries` in `session`, a session write.
pub fn log_write(
    test: &mut TestWorkspace,
    session: &orcnotes_core::session::Session,
    text: &str,
    entries: &[&str],
) -> orcnotes_core::session_work::Written<()> {
    let workspace = test.workspace.clone();
    let entries: Vec<String> = entries.iter().map(|id| (*id).to_owned()).collect();
    test.write(|tx| {
        orcnotes_core::session_work::session_write(
            tx,
            &workspace,
            session,
            &orcnotes_core::session_work::WriteOptions::default(),
            || orcnotes_core::log::add(tx, &workspace, session, text, &entries).map(|_| ()),
        )
    })
}

/// Settles every pending item of `session`'s checkpoints directly in the
/// tables, `ago` seconds ago, as the settle commands would.
pub fn settle_checkpoints_by_sql(
    test: &mut TestWorkspace,
    session: &orcnotes_core::session::Session,
    ago: i64,
) {
    let at = orcnotes_core::clock::seconds_ago(ago);
    test.write(|tx| {
        tx.execute(
            "UPDATE checkpoint_items SET outcome = 'none', settled_at = ?2
              WHERE outcome IS NULL
                AND checkpoint_id IN (SELECT id FROM checkpoints WHERE session_id = ?1)",
            rusqlite::params![session.id, at],
        )?;
        tx.execute(
            "UPDATE checkpoints SET settled_at = ?2 WHERE session_id = ?1 AND settled_at IS NULL",
            rusqlite::params![session.id, at],
        )?;
        Ok(())
    });
}

/// Every cell of every table that holds `word`, as `table.column: text`.
pub fn cells_holding(test: &mut TestWorkspace, word: &str) -> Vec<String> {
    test.read(|tx| {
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
                    if let rusqlite::types::Value::Text(text) = row.get(at)?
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

/// How many times the database files in `dir` hold `text`, wherever SQLite
/// left it.
pub fn times_in_files(dir: &std::path::Path, text: &str) -> usize {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|file| file.unwrap().path())
        // SQLite's lock on the shared-memory file keeps Windows from reading
        // it; it holds page numbers only.
        .filter(|path| path.is_file() && !path.to_string_lossy().ends_with("-shm"))
        .map(|path| {
            let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
            let found = bytes.windows(text.len());
            found.filter(|bytes| *bytes == text.as_bytes()).count()
        })
        .sum()
}
