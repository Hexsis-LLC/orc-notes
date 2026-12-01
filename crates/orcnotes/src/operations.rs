//! Operations (sync-service FR-015, ADR 0015): on a connected machine,
//! every CLI write records what it meant in the outbox, in the write's own
//! transaction, not yet sent; and a recorded operation replays through the
//! same command code, so every machine applies it through the same rules.
//!
//! An operation's body is the command as it was given: its words, with
//! `--json`, `--verbose`, and `--workspace` left out, and the text it read
//! from files or standard input. Beside them it carries the global IDs and
//! short-ID numbers its new rows took, in the order it made them (`new`);
//! the global IDs of the rows its words name (`refs`); what must still be
//! true to apply it as written (`expect`); and the holds it raised, which
//! the writing machine judged (`effects`): instructions it made pending,
//! checkpoints it opened, and friction it made pending.
//!
//! Replay parses the words again and runs the command in the write scope of
//! the operation ([`orcnotes_core::sync::scope::replay`]): its time, its
//! machine, and its recorded IDs. It then checks the holds it raised against
//! `effects` and gives a checkpoint it opened the global ID the writer gave
//! it. A replay that doesn't do what the write did fails.

use orcnotes_core::sync::scope::{self, Recorded};
use orcnotes_core::{Error, ErrorCode, Result};
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// The envelope's version (ADR 0015).
pub const ENVELOPE_VERSION: i64 = 1;

/// The body's version, for every kind so far.
pub const BODY_VERSION: i64 = 1;

/// The commands that write only what stays on this machine, and so record
/// no operation (FR-022). `workspace link` sets this machine's checkout.
const LOCAL_KINDS: &[&str] = &["workspace.link"];

/// The operation's kind from the command's name: `entry add` is
/// `entry.add`.
pub fn kind_of(command: &str) -> String {
    command.split_whitespace().collect::<Vec<_>>().join(".")
}

/// Whether a write of this kind records an operation.
pub fn records(kind: &str) -> bool {
    !LOCAL_KINDS.contains(&kind)
}

/// The words an operation keeps of a command line: all but the program,
/// `--json`, `--verbose`, and `--workspace` with its value, which a replay
/// gives by the workspace's global ID instead.
pub fn words(args: &[std::ffi::OsString]) -> Vec<String> {
    let mut words = Vec::new();
    let mut skip_next = false;
    for arg in args.iter().skip(1) {
        let arg = arg.to_string_lossy().into_owned();
        if skip_next {
            skip_next = false;
            continue;
        }
        match arg.as_str() {
            "--json" | "--verbose" => {}
            "--workspace" => skip_next = true,
            _ if arg.starts_with("--workspace=") => {}
            _ => words.push(arg),
        }
    }
    words
}

// Inputs ------------------------------------------------------------------

enum Inputs {
    Off,
    Record(Vec<String>),
    Replay(VecDeque<String>),
}

thread_local! {
    static INPUTS: RefCell<Inputs> = const { RefCell::new(Inputs::Off) };
}

/// Reads one input from a file or standard input with `read`, recording the
/// text while a command records, or handing back the recorded text while one
/// replays, so a replay never reads a file.
pub fn read_input(read: impl FnOnce() -> Result<String>) -> Result<String> {
    let replayed = INPUTS.with(|inputs| match &mut *inputs.borrow_mut() {
        Inputs::Replay(queue) => Some(queue.pop_front().ok_or_else(|| {
            Error::new(
                ErrorCode::Storage,
                "replaying an operation read more input than it recorded",
            )
        })),
        _ => None,
    });
    if let Some(text) = replayed {
        return text;
    }
    let text = read()?;
    INPUTS.with(|inputs| {
        if let Inputs::Record(recorded) = &mut *inputs.borrow_mut() {
            recorded.push(text.clone());
        }
    });
    Ok(text)
}

/// Starts recording the inputs a command reads.
pub fn record_inputs() {
    INPUTS.with(|inputs| *inputs.borrow_mut() = Inputs::Record(Vec::new()));
}

fn recorded_inputs() -> Vec<String> {
    INPUTS.with(|inputs| match &*inputs.borrow() {
        Inputs::Record(recorded) => recorded.clone(),
        _ => Vec::new(),
    })
}

fn replay_inputs(inputs: Vec<String>) {
    INPUTS.with(|cell| *cell.borrow_mut() = Inputs::Replay(inputs.into()));
}

fn stop_inputs() {
    INPUTS.with(|inputs| *inputs.borrow_mut() = Inputs::Off);
}

// Holds -------------------------------------------------------------------

/// The holds in the database before a write, so the write's own can be told
/// apart after it.
#[derive(Debug, Clone)]
pub struct Before {
    pending: BTreeSet<(i64, i64)>,
    checkpoint: i64,
    friction: BTreeMap<i64, Option<i64>>,
    workspace: i64,
}

impl Before {
    pub fn capture(tx: &Transaction<'_>) -> Result<Before> {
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
            workspace: tx.query_row("SELECT IFNULL(MAX(id), 0) FROM workspaces", [], |row| {
                row.get(0)
            })?,
        })
    }

    /// The holds the write raised, as the operation's `effects` carry them.
    pub fn effects(&self, tx: &Transaction<'_>) -> Result<Value> {
        let mut pending = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT p.session_id, p.instruction_id, s.gid, i.number, p.moment, p.write_count, p.due_at
                   FROM pending_instructions p
                   JOIN sessions s ON s.id = p.session_id
                   JOIN instructions i ON i.id = p.instruction_id
                  ORDER BY s.gid, i.number",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    (row.get::<_, i64>(0)?, row.get::<_, i64>(1)?),
                    json!({
                        "session": row.get::<_, String>(2)?,
                        "instruction": format!("i{}", row.get::<_, i64>(3)?),
                        "moment": row.get::<_, String>(4)?,
                        "write_count": row.get::<_, i64>(5)?,
                        "due_at": row.get::<_, String>(6)?,
                    }),
                ))
            })?;
            for row in rows {
                let (key, value) = row?;
                if !self.pending.contains(&key) {
                    pending.push(value);
                }
            }
        }
        let mut checkpoints = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT c.id, c.gid, s.gid, c.number, c.opened_by, c.opened_write_count, c.opened_at
                   FROM checkpoints c JOIN sessions s ON s.id = c.session_id
                  WHERE c.id > ?1 ORDER BY c.id",
            )?;
            let rows = stmt.query_map([self.checkpoint], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    json!({
                        "gid": row.get::<_, String>(1)?,
                        "session": row.get::<_, String>(2)?,
                        "number": row.get::<_, i64>(3)?,
                        "opened_by": row.get::<_, String>(4)?,
                        "opened_write_count": row.get::<_, i64>(5)?,
                        "opened_at": row.get::<_, String>(6)?,
                    }),
                ))
            })?;
            for row in rows {
                let (id, mut checkpoint) = row?;
                checkpoint["items"] = Value::Array(items(tx, id)?);
                checkpoints.push(checkpoint);
            }
        }
        let mut friction = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT k.id, k.key, k.pending_session_id, s.gid
                   FROM friction_keys k LEFT JOIN sessions s ON s.id = k.pending_session_id
                  ORDER BY k.key",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })?;
            for row in rows {
                let (id, key, pending, session) = row?;
                if pending.is_some() && self.friction.get(&id) != Some(&pending) {
                    friction.push(json!({"key": key, "session": session}));
                }
            }
        }
        Ok(json!({
            "pending": pending,
            "checkpoints": checkpoints,
            "friction_pending": friction,
        }))
    }
}

fn items(tx: &Transaction<'_>, checkpoint: i64) -> Result<Vec<Value>> {
    let mut stmt = tx.prepare(
        "SELECT ci.gid, ci.number, ci.kind,
                (SELECT gid FROM entries WHERE id = ci.entry_id),
                (SELECT gid FROM fog_items WHERE id = ci.fog_id),
                (SELECT gid FROM log_lines WHERE id = ci.log_line_id),
                ci.details
           FROM checkpoint_items ci WHERE ci.checkpoint_id = ?1 ORDER BY ci.number",
    )?;
    let rows = stmt.query_map([checkpoint], |row| {
        Ok(json!({
            "gid": row.get::<_, String>(0)?,
            "number": row.get::<_, i64>(1)?,
            "kind": row.get::<_, String>(2)?,
            "entry": row.get::<_, Option<String>>(3)?,
            "fog": row.get::<_, Option<String>>(4)?,
            "log_line": row.get::<_, Option<String>>(5)?,
            "details": row.get::<_, Option<String>>(6)?,
        }))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

// Recording ---------------------------------------------------------------

/// A command that records its operation in its first write that commits.
#[derive(Debug, Clone)]
pub struct Recording {
    pub kind: String,
    pub words: Vec<String>,
    /// What must still be true to apply it as written, read before it ran.
    pub expect: Value,
}

/// The global IDs of what the command's words name: entries, fog items,
/// and instructions by short ID, and sessions by name.
fn refs(tx: &Transaction<'_>, workspace: Option<i64>, words: &[String]) -> Result<Value> {
    let mut refs = serde_json::Map::new();
    let numbered = |word: &str, prefix: char| -> Option<i64> {
        word.strip_prefix(prefix)
            .filter(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|rest| rest.parse().ok())
    };
    for word in words {
        for part in word.split(',') {
            let gid: Option<String> = if let (Some(n), Some(ws)) = (numbered(part, 'e'), workspace)
            {
                tx.query_row(
                    "SELECT gid FROM entries WHERE workspace_id = ?1 AND number = ?2",
                    params![ws, n],
                    |row| row.get(0),
                )
                .optional()?
            } else if let (Some(n), Some(ws)) = (numbered(part, 'f'), workspace) {
                tx.query_row(
                    "SELECT gid FROM fog_items WHERE workspace_id = ?1 AND number = ?2",
                    params![ws, n],
                    |row| row.get(0),
                )
                .optional()?
            } else if let Some(n) = numbered(part, 'i') {
                tx.query_row(
                    "SELECT gid FROM instructions WHERE number = ?1",
                    [n],
                    |row| row.get(0),
                )
                .optional()?
            } else if let Some(ws) = workspace {
                tx.query_row(
                    "SELECT gid FROM sessions WHERE workspace_id = ?1 AND name = ?2 AND deleted_at IS NULL",
                    params![ws, part],
                    |row| row.get(0),
                )
                .optional()?
            } else {
                None
            };
            if let Some(gid) = gid {
                refs.insert(part.to_owned(), Value::String(gid));
            }
        }
    }
    Ok(Value::Object(refs))
}

/// A workspace as an operation names it: its row, global ID, name, and
/// Git remote.
type Named = (i64, String, String, Option<String>);

/// The workspace a write acted in: the one it created, or the one its
/// command located.
fn workspace_of(
    tx: &Transaction<'_>,
    before: &Before,
    located: Option<i64>,
) -> Result<Option<Named>> {
    let created: Option<i64> = tx
        .query_row(
            "SELECT id FROM workspaces WHERE id > ?1 ORDER BY id LIMIT 1",
            [before.workspace],
            |row| row.get(0),
        )
        .optional()?;
    let Some(id) = created.or(located) else {
        return Ok(None);
    };
    Ok(Some(tx.query_row(
        "SELECT id, gid, name, remote_url FROM workspaces WHERE id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?))
}

/// Records the operation of a write that has just run in `tx`, on the
/// connected machine `writer`, in the outbox, not yet sent.
pub fn record(
    tx: &Transaction<'_>,
    recording: &Recording,
    before: &Before,
    located: Option<i64>,
) -> Result<()> {
    let (Some(writer), Some(op), Some(written_at)) = (scope::writer(), scope::op(), scope::time())
    else {
        return Ok(());
    };
    let Recorded { gids, numbers } = scope::recorded_so_far().unwrap_or_default();
    let workspace = workspace_of(tx, before, located)?;
    let created = workspace
        .as_ref()
        .is_some_and(|(id, ..)| *id > before.workspace);
    let machine_seq: i64 = tx
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = 'machine_seq'",
            [],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0)
        + 1;
    tx.execute(
        "INSERT INTO sync_state (key, value) VALUES ('machine_seq', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [machine_seq.to_string()],
    )?;
    let base_seq: i64 = tx
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = 'cursor'",
            [],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);
    let mut body = json!({
        "v": BODY_VERSION,
        "words": recording.words,
        "inputs": recorded_inputs(),
        "writer": {
            "name": writer.this.name,
            "slot": writer.this.slot,
            "known": writer.known.iter().map(|machine| json!({
                "id": machine.gid, "name": machine.name, "slot": machine.slot,
            })).collect::<Vec<_>>(),
        },
        "new": {"gids": gids, "numbers": numbers},
        "refs": refs(tx, workspace.as_ref().map(|(id, ..)| *id), &recording.words)?,
        "expect": recording.expect,
        "effects": before.effects(tx)?,
    });
    // Only a workspace's create carries its name, and its Git remote, which
    // the other machines' checkouts link by (ADR 0015).
    if created && let Some((_, _, name, remote)) = &workspace {
        body["workspace"] = json!({"name": name, "remote_url": remote});
    }
    let envelope = json!({
        "v": ENVELOPE_VERSION,
        "op": op,
        "machine": writer.this.gid,
        "machine_seq": machine_seq,
        "workspace": workspace.as_ref().map(|(_, gid, ..)| gid.clone()),
        "schema": orcnotes_core::schema::SCHEMA_VERSION,
        "written_by": orcnotes_core::VERSION,
        "written_at": written_at,
        "base_seq": base_seq,
        "kind": recording.kind,
        "body": body,
    });
    tx.execute(
        "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            envelope["op"].as_str(),
            writer.this.gid,
            machine_seq,
            envelope["workspace"].as_str(),
            recording.kind,
            envelope.to_string(),
            written_at
        ],
    )?;
    Ok(())
}

// Replay ------------------------------------------------------------------

/// What a replay checks its holds against.
#[derive(Debug, Clone)]
pub struct Replaying {
    pub effects: Value,
    /// The workspace's name and Git remote, when the operation created it.
    pub created: Option<(String, Option<String>)>,
    pub workspace_gid: Option<String>,
}

/// After a replayed write runs in `tx`: checks that it raised exactly the
/// holds the operation recorded, gives each checkpoint it opened the global
/// ID the writer gave it, and gives a workspace it created the writer's Git
/// remote.
pub fn reconcile(tx: &Transaction<'_>, replaying: &Replaying, before: &Before) -> Result<()> {
    let mine = before.effects(tx)?;
    let recorded = &replaying.effects;
    let without_gids = |effects: &Value| -> Value {
        let mut effects = effects.clone();
        if let Some(checkpoints) = effects["checkpoints"].as_array_mut() {
            for checkpoint in checkpoints {
                checkpoint["gid"] = Value::Null;
                if let Some(items) = checkpoint["items"].as_array_mut() {
                    for item in items {
                        item["gid"] = Value::Null;
                    }
                }
            }
        }
        effects
    };
    if without_gids(&mine) != without_gids(recorded) {
        return Err(Error::new(
            ErrorCode::Storage,
            format!(
                "replaying an operation raised other holds than it recorded: {mine} instead of {recorded}"
            ),
        ));
    }
    for checkpoint in recorded["checkpoints"].as_array().into_iter().flatten() {
        let id: i64 = tx.query_row(
            "SELECT c.id FROM checkpoints c JOIN sessions s ON s.id = c.session_id
              WHERE s.gid = ?1 AND c.number = ?2",
            params![
                checkpoint["session"].as_str(),
                checkpoint["number"].as_i64()
            ],
            |row| row.get(0),
        )?;
        tx.execute(
            "UPDATE checkpoints SET gid = ?2 WHERE id = ?1",
            params![id, checkpoint["gid"].as_str()],
        )?;
        for item in checkpoint["items"].as_array().into_iter().flatten() {
            tx.execute(
                "UPDATE checkpoint_items SET gid = ?3 WHERE checkpoint_id = ?1 AND number = ?2",
                params![id, item["number"].as_i64(), item["gid"].as_str()],
            )?;
        }
    }
    if let Some((name, remote)) = &replaying.created {
        tx.execute(
            "UPDATE workspaces SET remote_url = ?2 WHERE name = ?1",
            params![name, remote],
        )?;
    }
    Ok(())
}

/// Replays one recorded operation, `envelope`, into `store`, as this machine
/// applying it at `applied_at`. The store comes back whatever happened.
pub fn replay(
    store: orcnotes_core::Store,
    envelope: &Value,
    applied_at: &str,
) -> (orcnotes_core::Store, Result<()>) {
    let parsed = parse(envelope);
    let (op, written_at, body, words, writer, replaying) = match parsed {
        Ok(parsed) => parsed,
        Err(error) => return (store, Err(error)),
    };
    let cli = {
        use clap::{CommandFactory, FromArgMatches};
        let mut args = vec![orcnotes_core::names::CLI.to_owned()];
        args.extend(words);
        match crate::cli::Cli::command()
            .try_get_matches_from(&args)
            .and_then(|matches| Ok((crate::cli::Cli::from_arg_matches(&matches)?, matches)))
        {
            Ok(parsed) => parsed,
            Err(error) => {
                return (
                    store,
                    Err(Error::new(
                        ErrorCode::Storage,
                        format!("an operation's words don't parse: {error}"),
                    )),
                );
            }
        }
    };
    let (cli, matches) = cli;
    let recorded = Recorded {
        gids: strings(&body["new"]["gids"]),
        numbers: body["new"]["numbers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64)
            .collect(),
    };
    replay_inputs(strings(&body["inputs"]));
    let mut ctx = crate::context::Context::replaying(
        &cli,
        crate::cli::command_name(&matches),
        store,
        replaying,
    );
    let result = scope::replay(
        op,
        written_at,
        applied_at.to_owned(),
        writer,
        recorded,
        || {
            let ran = crate::commands::run(&cli.command, &mut ctx);
            match ran {
                Ok(_) => Ok(()),
                // A write that commits and then reports a refusal, as a session
                // close refused over its close instructions does, replays the
                // same way.
                Err(_) if ctx.committed() => Ok(()),
                Err(failure) => Err(failure.error),
            }
        },
    );
    stop_inputs();
    (ctx.into_store(), result)
}

type Parsed = (
    String,
    String,
    Value,
    Vec<String>,
    Option<scope::Writer>,
    Replaying,
);

fn parse(envelope: &Value) -> Result<Parsed> {
    let invalid = |what: &str| {
        Error::new(
            ErrorCode::Storage,
            format!("an operation's envelope has no valid {what}"),
        )
    };
    if envelope["v"].as_i64() != Some(ENVELOPE_VERSION) {
        return Err(invalid("version"));
    }
    let body = envelope["body"].clone();
    if body["v"].as_i64() != Some(BODY_VERSION) {
        return Err(invalid("body version"));
    }
    let op = envelope["op"]
        .as_str()
        .ok_or_else(|| invalid("op"))?
        .to_owned();
    let written_at = envelope["written_at"]
        .as_str()
        .ok_or_else(|| invalid("written_at"))?
        .to_owned();
    let words = strings(&body["words"]);
    let writer = match (
        envelope["machine"].as_str(),
        body["writer"]["name"].as_str(),
        body["writer"]["slot"].as_u64(),
    ) {
        (Some(gid), Some(name), Some(slot)) => {
            let this = scope::Machine {
                gid: gid.to_owned(),
                name: name.to_owned(),
                slot: slot as u8,
            };
            let known = body["writer"]["known"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|machine| {
                    Some(scope::Machine {
                        gid: machine["id"].as_str()?.to_owned(),
                        name: machine["name"].as_str()?.to_owned(),
                        slot: machine["slot"].as_u64()? as u8,
                    })
                })
                .collect();
            Some(scope::Writer { known, this })
        }
        _ => None,
    };
    let replaying = Replaying {
        effects: body["effects"].clone(),
        created: body["workspace"]["name"].as_str().map(|name| {
            (
                name.to_owned(),
                body["workspace"]["remote_url"].as_str().map(str::to_owned),
            )
        }),
        workspace_gid: envelope["workspace"].as_str().map(str::to_owned),
    };
    Ok((op, written_at, body, words, writer, replaying))
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect()
}

/// The operations waiting in the outbox, oldest first, as envelopes.
pub fn outbox(tx: &Transaction<'_>) -> Result<Vec<Value>> {
    let mut stmt = tx.prepare("SELECT envelope FROM sync_outbox ORDER BY id")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_a_link_of_this_checkout_then_it_records_no_operation() {
        assert!(!records("workspace.link"));
    }

    #[test]
    fn given_an_entry_add_then_it_records_an_operation() {
        assert!(records("entry.add"));
    }

    #[test]
    fn given_a_command_line_then_its_words_leave_out_json_verbose_and_workspace() {
        let args: Vec<std::ffi::OsString> = [
            "orcnotes",
            "--json",
            "--workspace",
            "w",
            "entry",
            "list",
            "--verbose",
            "--workspace=x",
        ]
        .iter()
        .map(Into::into)
        .collect();
        assert_eq!(words(&args), ["entry", "list"]);
    }
}
