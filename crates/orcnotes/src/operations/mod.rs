//! Operations (sync-service FR-015, [ADR 0015](../../../../docs/adr/0015-sync-operations-and-ids.md),
//! [ADR 0019](../../../../docs/adr/0019-typed-sync-operations.md)): on a
//! connected machine, every CLI write records its typed operation in the
//! outbox, in the write's own transaction, not yet sent; and an operation
//! replays through the same command code, so every machine applies it
//! through the same rules.
//!
//! [`map`] turns a command into its operation, naming every row by global
//! ID, and back. Beside what the command set, an operation carries the
//! global IDs and short-ID numbers its new rows took (`new`), what must
//! still be true to apply it as written (`expect`), and the holds it raised,
//! which the writing machine judged (`effects`).
//!
//! Replay builds the command from the operation, never from text, and runs
//! it in the operation's write scope ([`orcnotes_core::sync::scope::replay`]):
//! its time, its machine, and its recorded IDs. It then checks the holds it
//! raised against `effects` and gives a checkpoint it opened the global ID
//! the writer gave it. A replay that doesn't do what the write did fails.

pub mod map;

use crate::cli::{
    Command, EntryChangeArgs, EntryCommand, FogCommand, HumanNoteArgs, HumanNoteCommand,
    StatusCommand, WorkflowCommand,
};
use orcnotes_core::sync::operation::{
    CheckpointEffect, CheckpointItemEffect, Effects, Envelope, Expect, FrictionEffect, Operation,
    PendingEffect, Ref, Writer as WriterInfo,
};
use orcnotes_core::sync::scope::{self, Recorded};
use orcnotes_core::{Error, ErrorCode, Result};
use rusqlite::{Connection, params};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

// Inputs ------------------------------------------------------------------

thread_local! {
    static INPUTS: RefCell<VecDeque<String>> = const { RefCell::new(VecDeque::new()) };
}

/// Reads one input from a file or standard input with `read`, unless the
/// command's inputs were read already, as [`prepare`] and a replay do: then
/// it takes the next of those.
pub fn read_input(read: impl FnOnce() -> Result<String>) -> Result<String> {
    if let Some(text) = INPUTS.with(|inputs| inputs.borrow_mut().pop_front()) {
        return Ok(text);
    }
    read()
}

fn preload(text: Option<String>) {
    INPUTS.with(|inputs| {
        let mut inputs = inputs.borrow_mut();
        inputs.clear();
        inputs.extend(text);
    });
}

/// What a write read from files or standard input before it ran: its human
/// notes, which the command reads again through [`read_input`].
#[derive(Debug, Clone, Default)]
pub struct Prepared {
    pub human_notes: Option<String>,
}

/// Reads every file or standard input a write's command names, once, and
/// gives the command the text in place of the path, so its operation holds
/// what it read. `--body-file -` with `--human-note-file -` is left for the
/// command to refuse.
pub fn prepare(command: &mut Command) -> Result<Prepared> {
    use crate::commands::entry::read_text;
    let both_stdin = |body: &crate::cli::BodyArgs, note: &crate::cli::HumanNoteFlags| {
        body.body_file.as_deref() == Some("-") && note.human_note_file.as_deref() == Some("-")
    };
    let mut prepared = Prepared::default();
    let inline_body = |body: &mut crate::cli::BodyArgs| -> Result<()> {
        if let Some(path) = body.body_file.take() {
            body.body = Some(read_text(&path)?);
        }
        Ok(())
    };
    let inline_note = |note: &mut crate::cli::HumanNoteFlags| -> Result<()> {
        if let Some(path) = note.human_note_file.take() {
            note.human_note = Some(read_text(&path)?);
        }
        Ok(())
    };
    let mut notes_from = |change: &Option<String>| -> Result<()> {
        if let Some(path) = change {
            prepared.human_notes = Some(read_text(path)?);
        }
        Ok(())
    };
    match command {
        Command::Entry(EntryCommand::Add {
            body, human_note, ..
        })
        | Command::Entry(EntryCommand::Edit {
            body, human_note, ..
        }) => {
            if !both_stdin(body, human_note) {
                inline_body(body)?;
                inline_note(human_note)?;
            }
        }
        Command::Entry(
            EntryCommand::Status { human_note, .. }
            | EntryCommand::Workflow { human_note, .. }
            | EntryCommand::Restore { human_note, .. }
            | EntryCommand::Reopen { human_note, .. },
        )
        | Command::Fog(FogCommand::Promote { human_note, .. }) => inline_note(human_note)?,
        Command::Entry(EntryCommand::HumanNote(HumanNoteArgs {
            command: Some(HumanNoteCommand::Set { text, file, .. }),
            ..
        })) => {
            if let Some(path) = file.take() {
                *text = Some(read_text(&path)?);
            }
        }
        Command::Entry(EntryCommand::Checklist(crate::cli::ChecklistCommand::Add {
            texts,
            from_file,
            ..
        })) => {
            if let Some(path) = from_file.take() {
                *texts = orcnotes_core::checklist::lines(&read_text(&path)?);
            }
        }
        Command::Workflow(
            WorkflowCommand::Delete {
                change: EntryChangeArgs { human_notes, .. },
                ..
            }
            | WorkflowCommand::MoveEntries {
                change: EntryChangeArgs { human_notes, .. },
                ..
            }
            | WorkflowCommand::Status(
                StatusCommand::Merge {
                    change: EntryChangeArgs { human_notes, .. },
                    ..
                }
                | StatusCommand::Remove {
                    change: EntryChangeArgs { human_notes, .. },
                    ..
                },
            ),
        ) => notes_from(human_notes)?,
        Command::Workflow(WorkflowCommand::Status(StatusCommand::Set { change, .. })) => {
            notes_from(&change.human_notes)?
        }
        _ => {}
    }
    preload(prepared.human_notes.clone());
    Ok(prepared)
}

// Holds -------------------------------------------------------------------

/// The holds in the database before a write, so the write's own can be told
/// apart after it.
#[derive(Debug, Clone)]
pub struct Before {
    pending: BTreeSet<(i64, i64)>,
    checkpoint: i64,
    friction: BTreeMap<i64, Option<i64>>,
    /// The highest friction occurrence row: the occurrence mark of a
    /// checkpoint the write opens, as this database numbers it.
    occurrence: i64,
    workspace: i64,
    /// `sqlite_sequence`'s checkpoint and checkpoint-item counters, none
    /// before the first row, so a copy keeping the recorded holds puts them
    /// back as they were (review of PR #129).
    sequences: [Option<i64>; 2],
}

/// The tables whose `sqlite_sequence` counters [`Before`] keeps.
const SEQUENCED: [&str; 2] = ["checkpoints", "checkpoint_items"];

impl Before {
    pub fn capture(tx: &Connection) -> Result<Before> {
        let pending = {
            let mut stmt =
                tx.prepare("SELECT session_id, instruction_id FROM pending_instructions")?;
            stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?
        };
        let friction = {
            let mut stmt = tx.prepare("SELECT id, pending_session_id FROM friction_keys")?;
            stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?
        };
        Ok(Before {
            pending,
            checkpoint: tx.query_row("SELECT IFNULL(MAX(id), 0) FROM checkpoints", [], |row| {
                row.get(0)
            })?,
            friction,
            occurrence: tx.query_row(
                "SELECT IFNULL(MAX(id), 0) FROM friction_occurrences",
                [],
                |row| row.get(0),
            )?,
            workspace: tx.query_row("SELECT IFNULL(MAX(id), 0) FROM workspaces", [], |row| {
                row.get(0)
            })?,
            sequences: {
                use rusqlite::OptionalExtension;
                let mut sequences = [None; 2];
                for (slot, table) in sequences.iter_mut().zip(SEQUENCED) {
                    *slot = tx
                        .query_row(
                            "SELECT seq FROM sqlite_sequence WHERE name = ?1",
                            [table],
                            |row| row.get(0),
                        )
                        .optional()?;
                }
                sequences
            },
        })
    }

    /// The holds the write raised, as the operation's `effects` carry them.
    pub fn effects(&self, tx: &Connection) -> Result<Effects> {
        let mut pending = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT p.session_id, p.instruction_id, s.gid, s.name, i.gid, i.number,
                        p.moment, p.write_count, p.due_at
                   FROM pending_instructions p
                   JOIN sessions s ON s.id = p.session_id
                   JOIN instructions i ON i.id = p.instruction_id
                  ORDER BY s.gid, i.gid",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    (row.get::<_, i64>(0)?, row.get::<_, i64>(1)?),
                    PendingEffect {
                        session: Ref {
                            gid: row.get(2)?,
                            was: row.get(3)?,
                        },
                        instruction: Ref {
                            gid: row.get(4)?,
                            was: format!("i{}", row.get::<_, i64>(5)?),
                        },
                        moment: row.get(6)?,
                        write_count: row.get(7)?,
                        due_at: row.get(8)?,
                    },
                ))
            })?;
            for row in rows {
                let (key, effect) = row?;
                if !self.pending.contains(&key) {
                    pending.push(effect);
                }
            }
        }
        let mut checkpoints = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT c.id, c.gid, s.gid, s.name, c.number, c.opened_by, c.opened_write_count,
                        c.opened_at
                   FROM checkpoints c JOIN sessions s ON s.id = c.session_id
                  WHERE c.id > ?1 ORDER BY c.id",
            )?;
            let rows = stmt.query_map([self.checkpoint], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    CheckpointEffect {
                        gid: row.get(1)?,
                        session: Ref {
                            gid: row.get(2)?,
                            was: row.get(3)?,
                        },
                        number: row.get(4)?,
                        opened_by: row.get(5)?,
                        opened_write_count: row.get(6)?,
                        opened_at: row.get(7)?,
                        items: Vec::new(),
                    },
                ))
            })?;
            for row in rows {
                let (id, mut checkpoint) = row?;
                checkpoint.items = items(tx, id)?;
                checkpoints.push(checkpoint);
            }
        }
        let mut friction_pending = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT k.id, k.key, k.pending_session_id, s.gid, s.name
                   FROM friction_keys k LEFT JOIN sessions s ON s.id = k.pending_session_id
                  ORDER BY k.key",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            })?;
            for row in rows {
                let (id, key, pending, gid, name) = row?;
                if pending.is_some() && self.friction.get(&id) != Some(&pending) {
                    friction_pending.push(FrictionEffect {
                        key,
                        session: gid.map(|gid| Ref {
                            gid,
                            was: name.unwrap_or_default(),
                        }),
                    });
                }
            }
        }
        Ok(Effects {
            pending,
            checkpoints,
            friction_pending,
        })
    }
}

fn items(tx: &Connection, checkpoint: i64) -> Result<Vec<CheckpointItemEffect>> {
    let mut stmt = tx.prepare(
        "SELECT ci.gid, ci.number, ci.kind,
                (SELECT gid FROM entries WHERE id = ci.entry_id),
                (SELECT gid FROM fog_items WHERE id = ci.fog_id),
                (SELECT gid FROM log_lines WHERE id = ci.log_line_id),
                ci.details
           FROM checkpoint_items ci WHERE ci.checkpoint_id = ?1 ORDER BY ci.number",
    )?;
    let rows = stmt.query_map([checkpoint], |row| {
        Ok(CheckpointItemEffect {
            gid: row.get(0)?,
            number: row.get(1)?,
            kind: row.get(2)?,
            entry: row.get(3)?,
            fog: row.get(4)?,
            log_line: row.get(5)?,
            details: row.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

// Recording ---------------------------------------------------------------

/// A write's operation, named before it runs, and what it needs to finish
/// once it has.
pub struct Draft {
    pub operation: Result<Option<Operation>>,
    pub workspace: Option<String>,
    pub expect: Expect,
    pub before: Before,
}

/// Fills in what the write learned and records its operation in the
/// outbox, in the write's own transaction. A row the command named that
/// couldn't be named by global ID fails the write.
pub fn record(tx: &Connection, draft: Draft) -> Result<()> {
    let Some(mut operation) = draft.operation? else {
        return Ok(());
    };
    let Some(writer) = scope::writer() else {
        return Ok(());
    };
    // A paused machine writes while its share of the workspace is due: the
    // share carries the write, as it carries every write made away, so
    // sending the write too would make it twice (issue #279).
    if let Some(gid) = &draft.workspace
        && orcnotes_core::sync::switch::due(tx, gid)?.is_some()
    {
        return Ok(());
    }
    let Recorded { gids, numbers } = scope::recorded_so_far().unwrap_or_default();
    let effects = draft.before.effects(tx)?;
    operation.fill(
        orcnotes_core::sync::operation::New { gids, numbers },
        WriterInfo {
            name: writer.this.name.clone(),
            slot: writer.this.slot,
            known: writer
                .known
                .iter()
                .map(|machine| orcnotes_core::sync::operation::MachineInfo {
                    id: machine.gid.clone(),
                    name: machine.name.clone(),
                    slot: machine.slot,
                })
                .collect(),
        },
        draft.expect,
        effects,
    );
    // A workspace's create names the workspace it made, and its Git remote.
    let workspace = match &mut operation {
        Operation::WorkspaceCreate(body) => {
            let (gid, name, remote): (String, String, Option<String>) = tx.query_row(
                "SELECT gid, name, remote_url FROM workspaces WHERE id > ?1 ORDER BY id LIMIT 1",
                [draft.before.workspace],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            body.args.name = name;
            body.args.remote_url = remote;
            Some(gid)
        }
        _ => draft.workspace,
    };
    orcnotes_core::sync::outbox::record(tx, workspace, operation)?;
    Ok(())
}

// Replay ------------------------------------------------------------------

/// How a replayed operation turned out (sync-service FR-019, FR-020).
#[derive(Debug)]
pub enum Verdict {
    /// It applied as written.
    Applied,
    /// Its change was already so here: it applied as nothing.
    AlreadySo,
    /// It clears a hold that's gone here: it applied as nothing.
    Moot,
    /// It no longer fits, for the reason the error gives.
    Conflict(Error),
}

impl Verdict {
    /// The state `sync_applied` logs it in.
    pub fn state(&self) -> &'static str {
        match self {
            Verdict::Applied => "applied",
            Verdict::AlreadySo => "noop",
            Verdict::Moot => "moot",
            Verdict::Conflict(_) => "conflict",
        }
    }
}

/// The kinds of operation that clear a hold, each with the refusal a
/// replay meets when the hold is already gone.
const HOLD_CLEARING: [(&str, ErrorCode); 3] = [
    ("instructions.ack", ErrorCode::InstructionNotPending),
    ("checkpoint.settle", ErrorCode::CheckpointItemNotPending),
    ("friction.settle", ErrorCode::FrictionNotPending),
];

/// What a replay of an operation of `kind` that ended in `result` comes
/// to: a refusal that nothing changed means it was already so, and one
/// that a hold-clearing operation's hold isn't there means it's moot.
pub fn verdict(kind: &str, result: Result<()>) -> Verdict {
    match result {
        Ok(()) => Verdict::Applied,
        Err(error) if error.code == ErrorCode::NoChange => Verdict::AlreadySo,
        Err(error)
            if HOLD_CLEARING
                .iter()
                .any(|(clearing, code)| *clearing == kind && *code == error.code) =>
        {
            Verdict::Moot
        }
        Err(error) => Verdict::Conflict(error),
    }
}

/// How a replay that checks its holds says they differ from the recorded
/// ones. A copy stopped for it before 0.5.1 can apply again, since copies
/// keep the recorded holds as facts from then (issue #114).
pub const HOLDS_DIFFER: &str = "replaying an operation raised other holds than it recorded";

/// What a replay does with the holds an operation recorded: the pending
/// instructions, checkpoints, and pending friction its write raised.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    /// Raise them again and check they're the ones recorded, failing on any
    /// difference: for a replay that must judge what the writer judged.
    Checked,
    /// Keep the recorded ones as facts, with their global IDs, in place of
    /// any the replay raised: what a read-only copy of another machine does,
    /// since holds that depend on the clock and on the writer's own state,
    /// such as staleness, cadence checkpoints, and `every:<N>/<duration>`
    /// instructions, come out otherwise where and when the copy replays
    /// them (issue #114).
    Recorded,
}

/// What a replay checks its holds against.
#[derive(Debug, Clone)]
pub struct Replaying {
    pub effects: Effects,
    /// Whether the recorded holds are checked or kept as facts.
    pub holds: Holds,
    /// The workspace the operation acts in, by global ID.
    pub workspace_gid: Option<String>,
    /// The workspace's name and Git remote, when the operation creates it.
    pub created: Option<(String, Option<String>)>,
    /// The acting session, by global ID: a machine-level write names no
    /// workspace, but its session is found in the session's own.
    pub session_gid: Option<String>,
    /// The wake trigger's version a replayed park was written against,
    /// which the command has no flag for (ADR 0029).
    pub wake_since: Option<orcnotes_core::park::WakeSince>,
}

/// After a replayed write runs in `tx`: checks that it raised exactly the
/// holds the operation recorded, gives each checkpoint it opened the global
/// ID the writer gave it, and gives a workspace it created the writer's Git
/// remote.
pub fn reconcile(tx: &Connection, replaying: &Replaying, before: &Before) -> Result<()> {
    let mine = before.effects(tx)?;
    let recorded = &replaying.effects;
    if replaying.holds == Holds::Recorded && mine.judged() != recorded.judged() {
        keep_recorded(tx, replaying, before)?;
        return created_remote(tx, replaying, before);
    }
    if mine.judged() != recorded.judged() {
        return Err(Error::new(
            ErrorCode::Storage,
            format!(
                "{HOLDS_DIFFER}: {} instead of {}",
                serde_json::to_string(&mine).unwrap_or_default(),
                serde_json::to_string(recorded).unwrap_or_default()
            ),
        ));
    }
    for checkpoint in &recorded.checkpoints {
        let id: i64 = tx.query_row(
            "SELECT c.id FROM checkpoints c JOIN sessions s ON s.id = c.session_id
              WHERE s.gid = ?1 AND c.number = ?2",
            params![checkpoint.session.gid, checkpoint.number],
            |row| row.get(0),
        )?;
        tx.execute(
            "UPDATE checkpoints SET gid = ?2 WHERE id = ?1",
            params![id, checkpoint.gid],
        )?;
        for item in &checkpoint.items {
            tx.execute(
                "UPDATE checkpoint_items SET gid = ?3 WHERE checkpoint_id = ?1 AND number = ?2",
                params![id, item.number, item.gid],
            )?;
        }
    }
    created_remote(tx, replaying, before)
}

/// Gives a workspace the replayed write created the writer's Git remote.
fn created_remote(tx: &Connection, replaying: &Replaying, before: &Before) -> Result<()> {
    if let Some((_, remote)) = &replaying.created {
        tx.execute(
            "UPDATE workspaces SET remote_url = ?2, received_at = ?3 WHERE id > ?1",
            params![before.workspace, remote, scope::applied_at()],
        )?;
    }
    Ok(())
}

/// Replaces the holds the replayed write raised with the ones the operation
/// recorded, as facts, with the global IDs the writer gave them ([`Holds::Recorded`]).
/// A recorded hold naming a row the copy doesn't hold fails the replay.
fn keep_recorded(tx: &Connection, replaying: &Replaying, before: &Before) -> Result<()> {
    // What this replay raised goes.
    let raised = before.effects(tx)?;
    for pending in &raised.pending {
        tx.execute(
            "DELETE FROM pending_instructions
              WHERE session_id = (SELECT id FROM sessions WHERE gid = ?1)
                AND instruction_id = (SELECT id FROM instructions WHERE gid = ?2)",
            params![pending.session.gid, pending.instruction.gid],
        )?;
    }
    tx.execute(
        "DELETE FROM checkpoint_items WHERE checkpoint_id > ?1",
        [before.checkpoint],
    )?;
    tx.execute("DELETE FROM checkpoints WHERE id > ?1", [before.checkpoint])?;
    // The counters go back to what they were before the write, so the
    // recorded checkpoints take the row IDs the raised ones did.
    for (table, sequence) in SEQUENCED.iter().zip(before.sequences) {
        match sequence {
            Some(sequence) => tx.execute(
                "UPDATE sqlite_sequence SET seq = ?2 WHERE name = ?1",
                params![table, sequence],
            )?,
            None => tx.execute("DELETE FROM sqlite_sequence WHERE name = ?1", [table])?,
        };
    }
    let friction: Vec<(i64, Option<i64>)> = {
        let mut stmt = tx.prepare("SELECT id, pending_session_id FROM friction_keys")?;
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    for (id, pending) in friction {
        let was = before.friction.get(&id).copied().flatten();
        if pending.is_some() && pending != was {
            tx.execute(
                "UPDATE friction_keys SET pending_session_id = ?2 WHERE id = ?1",
                params![id, was],
            )?;
        }
    }
    // What the writer recorded comes in its place.
    let missing = |what: &str| {
        Error::new(
            ErrorCode::Storage,
            format!("an operation's recorded holds name {what} this copy doesn't hold"),
        )
    };
    let id_of = |sql: &str, gid: &str| -> Result<Option<i64>> {
        use rusqlite::OptionalExtension;
        Ok(tx.query_row(sql, [gid], |row| row.get(0)).optional()?)
    };
    let session_id = |gid: &str| {
        id_of("SELECT id FROM sessions WHERE gid = ?1", gid)?
            .ok_or_else(|| missing(&format!("the session {gid}")))
    };
    let recorded = &replaying.effects;
    for pending in &recorded.pending {
        let instruction = id_of(
            "SELECT id FROM instructions WHERE gid = ?1",
            &pending.instruction.gid,
        )?
        .ok_or_else(|| missing(&format!("the instruction {}", pending.instruction.gid)))?;
        tx.execute(
            "INSERT OR REPLACE INTO pending_instructions
                 (session_id, instruction_id, moment, write_count, due_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                session_id(&pending.session.gid)?,
                instruction,
                pending.moment,
                pending.write_count,
                pending.due_at
            ],
        )?;
    }
    for checkpoint in &recorded.checkpoints {
        // A checkpoint this database already holds, as one a share
        // brought, stays as it is; one whose number the session gave
        // another checkpoint since, as on a share that lacked the write,
        // takes the session's next number, rather than failing the write on
        // one machine and not another (round 5 of #268's review, H5).
        if id_of("SELECT id FROM checkpoints WHERE gid = ?1", &checkpoint.gid)?.is_some() {
            continue;
        }
        let session = session_id(&checkpoint.session.gid)?;
        let number: i64 = tx.query_row(
            "SELECT CASE WHEN EXISTS (
                        SELECT 1 FROM checkpoints WHERE session_id = ?1 AND number = ?2)
                    THEN (SELECT MAX(number) + 1 FROM checkpoints WHERE session_id = ?1)
                    ELSE ?2 END",
            params![session, checkpoint.number],
            |row| row.get(0),
        )?;
        tx.execute(
            "INSERT INTO checkpoints
                 (session_id, number, opened_at, opened_by, opened_write_count,
                  opened_log_mark, gid)
             VALUES (?1, ?2, ?3, ?4, ?5, (SELECT MAX(id) FROM log_lines), ?6)",
            params![
                session,
                number,
                checkpoint.opened_at,
                checkpoint.opened_by,
                checkpoint.opened_write_count,
                checkpoint.gid
            ],
        )?;
        let id = tx.last_insert_rowid();
        for item in &checkpoint.items {
            let row = |table: &str, gid: &Option<String>| -> Result<Option<i64>> {
                match gid {
                    None => Ok(None),
                    Some(gid) => id_of(&format!("SELECT id FROM {table} WHERE gid = ?1"), gid)?
                        .map(Some)
                        .ok_or_else(|| missing(&format!("the {table} row {gid}"))),
                }
            };
            tx.execute(
                "INSERT INTO checkpoint_items
                     (checkpoint_id, number, kind, entry_id, fog_id, log_line_id, details, gid)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    id,
                    item.number,
                    item.kind,
                    row("entries", &item.entry)?,
                    row("fog_items", &item.fog)?,
                    row("log_lines", &item.log_line)?,
                    // The writer's mark is a row ID of its own database.
                    orcnotes_core::checkpoint::with_occurrence_mark(
                        item.details.as_deref(),
                        Some(before.occurrence)
                    ),
                    item.gid
                ],
            )?;
        }
    }
    for friction in &recorded.friction_pending {
        let Some(session) = &friction.session else {
            continue;
        };
        let changed = tx.execute(
            "UPDATE friction_keys SET pending_session_id = ?2
              WHERE key = ?1
                AND workspace_id = (SELECT workspace_id FROM sessions WHERE id = ?2)",
            params![friction.key, session_id(&session.gid)?],
        )?;
        if changed == 0 {
            return Err(missing(&format!("the friction key {}", friction.key)));
        }
    }
    Ok(())
}

/// Replays one recorded operation into `store`, as this machine applying it
/// at `applied_at`, checking the holds it raises against the recorded ones
/// ([`Holds::Checked`]). The store comes back whatever happened.
pub fn replay(
    store: orcnotes_core::Store,
    envelope: &Envelope,
    applied_at: &str,
) -> (orcnotes_core::Store, Result<()>) {
    replay_with(store, envelope, applied_at, Holds::Checked)
}

/// [`replay`] into a read-only copy of another machine, keeping the holds
/// the operation recorded as facts ([`Holds::Recorded`], issue #114).
pub fn replay_into_copy(
    store: orcnotes_core::Store,
    envelope: &Envelope,
    applied_at: &str,
) -> (orcnotes_core::Store, Result<()>) {
    replay_with(store, envelope, applied_at, Holds::Recorded)
}

/// Replaces the workspace a snapshot, `envelope`, is of, linked here, with
/// it, keeping its checkout, as the first snapshot of it another service
/// numbered (sync-service FR-041, AC-036): what this machine held that the
/// snapshot lacks, counted first. A snapshot from an older schema is brought
/// to this one first; one that can't apply leaves the workspace as it was.
pub fn replace_linked(
    mut store: orcnotes_core::Store,
    envelope: &Envelope,
    applied_at: &str,
) -> (
    orcnotes_core::Store,
    Result<orcnotes_core::sync::snapshot::Lacked>,
) {
    let Operation::WorkspaceSnapshot(body) = &envelope.operation else {
        return (
            store,
            Err(Error::new(
                ErrorCode::Storage,
                "the operation isn't a snapshot",
            )),
        );
    };
    let mut snapshot = body.args.clone();
    if let Err(error) = orcnotes_core::sync::snapshot::migrate(&mut snapshot, envelope.schema) {
        return (store, Err(error));
    }
    if body.args.workspace_gid() != envelope.workspace.as_deref() {
        return (
            store,
            Err(Error::new(
                ErrorCode::Storage,
                "a snapshot's workspace isn't the one its operation names",
            )),
        );
    }
    let writer = scope::Writer {
        this: scope::Machine {
            gid: envelope.machine.clone(),
            name: body.writer.name.clone(),
            slot: body.writer.slot,
        },
        known: body
            .writer
            .known
            .iter()
            .map(|machine| scope::Machine {
                gid: machine.id.clone(),
                name: machine.name.clone(),
                slot: machine.slot,
            })
            .collect(),
        service: None,
    };
    let result = store.write_unscoped(|tx| {
        let lacked = scope::replay(
            envelope.op.clone(),
            envelope.written_at.clone(),
            applied_at.to_owned(),
            Some(writer),
            Recorded::default(),
            || orcnotes_core::sync::snapshot::replace(tx, &snapshot),
        )?;
        // The switches the workspace is held by from now on, in the
        // transaction that replaces it (the extra round of #268's review,
        // F5).
        if let Some(gid) = &envelope.workspace {
            orcnotes_core::sync::switch::took(tx, gid, &snapshot.prior, &envelope.op)?;
        }
        Ok(lacked)
    });
    (store, result)
}

/// Merges into the workspace here what a later share of a switch,
/// `envelope`, holds beyond it, as the `redo` of its sync conflict does
/// ([`orcnotes_core::sync::later::merge`]; the owner's decision of
/// 2026-12-17), `number` the number of that conflict, at `settled_at`, the
/// time of the settle that redoes it, so what it writes never goes back to
/// the share's time (round 6 of #268's review, L-2). A share from an older
/// schema is brought to this one first. What it left, in words.
pub fn merge_later_share(
    mut store: orcnotes_core::Store,
    envelope: &Envelope,
    applied_at: &str,
    settled_at: &str,
    number: i64,
) -> (orcnotes_core::Store, Result<Vec<String>>) {
    let Operation::WorkspaceSnapshot(body) = &envelope.operation else {
        return (
            store,
            Err(Error::new(
                ErrorCode::Storage,
                "the operation isn't a snapshot",
            )),
        );
    };
    let mut snapshot = body.args.clone();
    if let Err(error) = orcnotes_core::sync::snapshot::migrate(&mut snapshot, envelope.schema) {
        return (store, Err(error));
    }
    if body.args.workspace_gid() != envelope.workspace.as_deref() {
        return (
            store,
            Err(Error::new(
                ErrorCode::Storage,
                "a snapshot's workspace isn't the one its operation names",
            )),
        );
    }
    let machine = scope::Machine {
        gid: envelope.machine.clone(),
        name: body.writer.name.clone(),
        slot: body.writer.slot,
    };
    let writer = scope::Writer {
        this: machine.clone(),
        known: Vec::new(),
        service: None,
    };
    let result = store.write_unscoped(|tx| {
        scope::replay(
            envelope.op.clone(),
            settled_at.to_owned(),
            applied_at.to_owned(),
            Some(writer),
            Recorded::default(),
            || {
                let left = orcnotes_core::sync::later::merge(tx, &snapshot, &machine, number)?;
                // What an earlier replacement here logged as lacked may be
                // back now (round 4 of #268's review, N3).
                if let Some(gid) = &envelope.workspace {
                    orcnotes_core::sync::awaiting::recount_replaced(tx, gid)?;
                }
                Ok(left)
            },
        )
    });
    (store, result)
}

fn replay_with(
    mut store: orcnotes_core::Store,
    envelope: &Envelope,
    applied_at: &str,
    holds: Holds,
) -> (orcnotes_core::Store, Result<()>) {
    if envelope.v != orcnotes_core::sync::operation::ENVELOPE_VERSION {
        return (
            store,
            Err(Error::new(
                ErrorCode::Storage,
                format!(
                    "an operation's envelope is version {}, which this build doesn't read",
                    envelope.v
                ),
            )),
        );
    }
    let operation = &envelope.operation;
    let (writer, recorded, effects, version) = operation.common(|common| {
        let known = common
            .writer
            .known
            .iter()
            .map(|machine| scope::Machine {
                gid: machine.id.clone(),
                name: machine.name.clone(),
                slot: machine.slot,
            })
            .collect();
        (
            scope::Writer {
                this: scope::Machine {
                    gid: envelope.machine.clone(),
                    name: common.writer.name.clone(),
                    slot: common.writer.slot,
                },
                known,
                service: None,
            },
            Recorded {
                gids: common.new.gids.clone(),
                numbers: common.new.numbers.clone(),
            },
            common.effects.clone(),
            common.v,
        )
    });
    if version == 0 || version > operation.readable_body_version() {
        return (
            store,
            Err(Error::new(
                ErrorCode::Storage,
                format!("an operation's body is version {version}, which this build doesn't read"),
            )),
        );
    }
    if let Operation::WorkspaceSnapshot(body) = operation {
        // A snapshot's rows are at its writer's schema: one from an older
        // schema is brought to this one on arrival, a step per schema, and
        // one from a newer schema, or one no step reaches, is refused
        // (ADR 0019, workspace-rename FR-016).
        let mut snapshot = body.args.clone();
        if let Err(error) = orcnotes_core::sync::snapshot::migrate(&mut snapshot, envelope.schema) {
            return (store, Err(error));
        }
        // A snapshot is of the workspace its envelope names, and no other.
        if body.args.workspace_gid() != envelope.workspace.as_deref() {
            return (
                store,
                Err(Error::new(
                    ErrorCode::Storage,
                    "a snapshot's workspace isn't the one its operation names",
                )),
            );
        }
        let result = store.write_unscoped(|tx| {
            scope::replay(
                envelope.op.clone(),
                envelope.written_at.clone(),
                applied_at.to_owned(),
                Some(writer),
                Recorded::default(),
                || {
                    // A newer snapshot of a workspace received from another
                    // machine replaces it, in this one transaction, so a
                    // snapshot that can't apply leaves the old one (issue
                    // #84, review B M1 of PR #101). The sync conflicts a
                    // linked workspace's replacement keeps stay (round 14
                    // of #268's review, M-A).
                    orcnotes_core::sync::snapshot::replace_received(tx, &snapshot)?;
                    // The switches the copy holds the workspace by, in the
                    // transaction that makes it there, with the copy's
                    // cursor (the extra round of #268's review, F5).
                    if let Some(gid) = &envelope.workspace {
                        orcnotes_core::sync::switch::took(tx, gid, &snapshot.prior, &envelope.op)?;
                    }
                    Ok(())
                },
            )
        });
        return (store, result);
    }
    if let Operation::WorkspaceLocate(body) = operation {
        // Another machine's location of its workspace, set in its copy
        // through no command (workspace-locations FR-004).
        let result = store.write_unscoped(|tx| {
            scope::replay(
                envelope.op.clone(),
                envelope.written_at.clone(),
                applied_at.to_owned(),
                Some(writer),
                Recorded::default(),
                || {
                    orcnotes_core::workspace::set_location(
                        tx,
                        &body.args.workspace.gid,
                        &orcnotes_core::workspace::Location {
                            path: body.args.path.clone(),
                            kind: body.args.kind,
                        },
                    )
                },
            )
        });
        return (store, result);
    }
    if let Operation::WorkspaceLink(body) = operation {
        // Another machine links the workspace from now on (sync-service
        // FR-040), applied through no command: a database that doesn't hold
        // the workspace applies it as nothing. Its `former` identities are
        // that machine from now on, here as on every machine (FR-041, issue
        // #235).
        let result = store.write_unscoped(|tx| {
            orcnotes_core::sync::links::apply_former(
                tx,
                &envelope.machine,
                &body.args.former,
                &body.writer.known,
            )?;
            scope::replay(
                envelope.op.clone(),
                envelope.written_at.clone(),
                applied_at.to_owned(),
                Some(writer),
                Recorded::default(),
                || {
                    let gid = envelope
                        .workspace
                        .as_deref()
                        .unwrap_or(&body.args.workspace.gid);
                    orcnotes_core::sync::links::apply(
                        tx,
                        gid,
                        &envelope.machine,
                        &body.args.reason,
                        &envelope.written_at,
                        &envelope.op,
                    )
                    .map(|_| ())
                },
            )
        });
        return (store, result);
    }
    if let Operation::WorkspaceGroup(body) = operation {
        // What another machine's part is linked to, kept in its copy through
        // no command (sync-service FR-054).
        let result = store.write_unscoped(|tx| {
            scope::replay(
                envelope.op.clone(),
                envelope.written_at.clone(),
                applied_at.to_owned(),
                Some(writer),
                Recorded::default(),
                || orcnotes_core::sync::group::apply(tx, &body.args),
            )
        });
        return (store, result);
    }
    if let Operation::MachineSnapshot(body) = operation {
        // Another machine's own instructions and policies are kept as it
        // sent them, labelled with it, never applied here.
        let result = store.write_unscoped(|tx| {
            scope::replay(
                envelope.op.clone(),
                envelope.written_at.clone(),
                applied_at.to_owned(),
                Some(writer),
                Recorded::default(),
                || {
                    orcnotes_core::sync::snapshot::keep_machine_share(
                        tx,
                        &envelope.machine,
                        &body.args,
                    )
                },
            )
        });
        return (store, result);
    }
    // A scrubbed operation's session no longer exists anywhere: it applies
    // its machine-level change with no acting session, raising no holds and
    // carrying nothing out, the session it names kept as history only
    // (workspace-delete FR-010).
    let scrubbed = operation.is_scrubbed();
    // The rows an operation names must sit in its workspace: the one its
    // envelope names, or, for a machine-level write, its acting session's.
    let session_gid = operation
        .common(|common| common.session.as_ref().map(|r| r.gid.clone()))
        .filter(|_| !scrubbed);
    let workspace = match (&envelope.workspace, &session_gid) {
        (Some(gid), _) => store
            .connection()
            .query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
                row.get(0)
            })
            .ok(),
        (None, Some(session)) => store
            .connection()
            .query_row(
                "SELECT workspace_id FROM sessions WHERE gid = ?1",
                [session],
                |row| row.get(0),
            )
            .ok(),
        (None, None) => None,
    };
    let replayed = match map::command_of(store.connection(), operation, workspace) {
        Ok(Some(replayed)) => replayed,
        Ok(None) => return (store, Ok(())),
        Err(error) => return (store, Err(error)),
    };
    // The command's writes commit as one with the check that they did what
    // the operation recorded, which runs once they're done: a replay that
    // made more rows or fewer leaves nothing it wrote, in the database or
    // in an undo log being kept (#227).
    let atomic = match store.begin_atomic() {
        Ok(atomic) => atomic,
        Err(error) => return (store, Err(error)),
    };
    preload(replayed.human_notes.clone());
    let replaying = Replaying {
        effects,
        holds,
        workspace_gid: envelope.workspace.clone(),
        created: match operation {
            Operation::WorkspaceCreate(body) => {
                Some((body.args.name.clone(), body.args.remote_url.clone()))
            }
            _ => None,
        },
        session_gid,
        wake_since: match operation {
            Operation::EntryNext(body) => body.args.wake_since.clone(),
            Operation::EntryTouch(body) => body.args.wake_since.clone(),
            Operation::EntryStatus(body) => body.args.wake_since.clone(),
            _ => None,
        },
    };
    let mut ctx = crate::context::Context::replaying(
        replayed.session,
        replayed.carry_out,
        replayed.name,
        store,
        replaying,
    );
    let result = scope::replay(
        envelope.op.clone(),
        envelope.written_at.clone(),
        applied_at.to_owned(),
        Some(writer),
        recorded,
        || match crate::commands::run(&replayed.command, &mut ctx) {
            Ok(_) => Ok(()),
            // A write that commits and then reports a refusal, as a session
            // close refused over its close instructions does, replays the
            // same way.
            Err(_) if ctx.committed() => Ok(()),
            Err(failure) => Err(failure.error),
        },
    );
    preload(None);
    let mut store = ctx.into_store();
    let ended = store.end_atomic(atomic, result.is_ok());
    (store, ended.and(result))
}

/// Every operation in the store's outbox, oldest first.
pub fn outbox(tx: &Connection) -> Result<Vec<Envelope>> {
    orcnotes_core::sync::outbox::all(tx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;
    use clap::Parser;

    fn command(args: &[&str]) -> Command {
        let mut all = vec!["orcnotes"];
        all.extend_from_slice(args);
        Cli::parse_from(all).command
    }

    #[test]
    // A link records its own `workspace.link` in its write, not one mapped
    // from the command (sync-service FR-039).
    fn given_a_link_of_this_checkout_then_no_operation_is_mapped_from_it() {
        assert!(!map::records(&command(&[
            "workspace",
            "link",
            "shared",
            "--reason",
            "Shared"
        ])));
    }

    #[test]
    fn given_an_entry_add_then_it_records_an_operation() {
        assert!(map::records(&command(&[
            "entry",
            "add",
            "T",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "N",
            "--next-by",
            "agent"
        ])));
    }

    #[test]
    fn given_a_disconnect_then_it_records_no_operation() {
        assert!(!map::records(&command(&[
            "sync",
            "disconnect",
            "--reason",
            "x"
        ])));
    }

    #[test]
    fn given_a_machine_add_then_it_acts_in_no_workspace() {
        assert!(!map::in_workspace(&command(&[
            "machine", "add", "box", "--reason", "x"
        ])));
    }

    #[test]
    fn given_a_global_instruction_then_it_acts_in_no_workspace() {
        assert!(!map::in_workspace(&command(&[
            "instructions",
            "add",
            "T",
            "--layer",
            "global",
            "--cadence",
            "start"
        ])));
    }
}
