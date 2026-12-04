//! Deleting a shared workspace, on the machine it belongs to
//! (workspace-delete FR-009, FR-010, FR-015): what the delete refuses, and
//! what it does to the outbox in its own transaction.
//!
//! Every outbox row of the workspace, sent or unsent, becomes an erased
//! operation, keeping its IDs and sequence numbers. Machine-level writes
//! made in one of its sessions, and a friction settlement's global
//! instruction, are kept in scrubbed form instead, so the machine's global
//! history stays. A machine-level operation sent in parts is rewritten in
//! place, reusing its parts' IDs. Then one `workspace.delete`, or several
//! numbered ones, carries what the service and every other machine need.

use crate::error::{Error, ErrorCode, Result};
use crate::sync::operation::{
    BODY_VERSION, Body, ENVELOPE_VERSION, Envelope, Nothing, Operation, WorkspaceDelete, Writer,
};
use crate::sync::outbox::{PART_TEXT, SPLIT_OVER};
use crate::sync::settings::Files;
use rusqlite::{Connection, Transaction};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Whether the workspace with global ID `gid` was ever shared with a sync
/// service: it has a `shared:` key, or any row in the outbox.
pub(crate) fn shared(conn: &Connection, gid: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sync_outbox WHERE workspace = ?1)
             OR EXISTS (SELECT 1 FROM sync_state WHERE key LIKE 'shared:%:' || ?1)",
        [gid],
        |row| row.get(0),
    )?)
}

/// Refuses deleting the shared workspace `name` (global ID `gid`) when the
/// service wouldn't erase it, before anything changes: on a machine the
/// admin removed (`SYNC_MACHINE_REMOVED`, FR-015), when this machine first
/// shared it under an earlier identity (`WORKSPACE_ON_OTHER_MACHINE`,
/// FR-015), or when a live workspace was copied from it
/// (`WORKSPACE_COPY_SOURCE`, FR-010).
pub(crate) fn ensure_deletable(
    conn: &Connection,
    files: &Files,
    name: &str,
    gid: &str,
) -> Result<()> {
    if let Some(connection) = files.connection()?
        && connection.removed_at.is_some()
    {
        return Err(crate::sync::settings::machine_removed(&connection));
    }
    if let Some((service, machine)) = crate::sync::identity::current(files)?
        && let Some(earlier) =
            crate::sync::identity::earlier_identity(conn, gid, &service, &machine)?
    {
        return Err(Error::new(
            ErrorCode::WorkspaceOnOtherMachine,
            format!(
                "The workspace '{name}' was first shared under this machine's earlier identity on the sync service, from before the admin removed this machine and added it again. The service still holds that identity as its owner, so it wouldn't erase it, and it can't be deleted until the sync service decides who owns it; ask the user what to do meanwhile."
            ),
        )
        .with_details(json!({"workspace": name, "machine": null, "earlier_identity": earlier})));
    }
    let copies = copies_of(conn, gid)?;
    if !copies.is_empty() {
        let listed = copies
            .iter()
            .map(|(workspace, machine)| format!("'{workspace}' on {machine}"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(Error::new(
            ErrorCode::WorkspaceCopySource,
            format!(
                "The workspace '{name}' is the copy source of {listed}; deleting it everywhere would break their history on other machines, so it can't be deleted yet."
            ),
        )
        .with_details(json!({
            "workspace": name,
            "copies": copies
                .iter()
                .map(|(workspace, machine)| json!({"workspace": workspace, "machine": machine}))
                .collect::<Vec<_>>(),
        })));
    }
    Ok(())
}

/// The live workspaces a `workspace.create` in this machine's outbox copied
/// from the workspace with global ID `gid`, by name, with the machine that
/// made each. Another machine's workspaces live in its read-only copy, which
/// `--copy-from` can't name, so this machine's outbox holds every copy
/// there is of its own workspace.
fn copies_of(conn: &Connection, gid: &str) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT o.envelope, w.name FROM sync_outbox o JOIN workspaces w ON w.gid = o.workspace
          WHERE o.kind = 'workspace.create' AND w.gid <> ?1 ORDER BY o.id",
    )?;
    let rows: Vec<(String, String)> = stmt
        .query_map([gid], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut copies = Vec::new();
    for (text, workspace) in rows {
        let envelope: Value = serde_json::from_str(&text)?;
        if envelope["body"]["source"]["copy_from"]["gid"].as_str() == Some(gid) {
            let machine = envelope["body"]["writer"]["name"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            copies.push((workspace, machine));
        }
    }
    Ok(copies)
}

/// Every global ID in the database, to tell, before and after a delete
/// removes a workspace's rows, which IDs were its own.
pub(crate) fn all_gids(tx: &Transaction<'_>) -> Result<BTreeSet<String>> {
    let tables: Vec<String> = tx
        .prepare(
            "SELECT m.name FROM sqlite_master m
              WHERE m.type = 'table'
                AND EXISTS (SELECT 1 FROM pragma_table_info(m.name) WHERE name = 'gid')",
        )?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut gids = BTreeSet::new();
    for table in tables {
        let mut stmt = tx.prepare(&format!(
            "SELECT gid FROM \"{table}\" WHERE gid IS NOT NULL"
        ))?;
        for gid in stmt.query_map([], |row| row.get::<_, String>(0))? {
            gids.insert(gid?);
        }
    }
    Ok(gids)
}

/// The global IDs of the sessions of the workspace with id `workspace`.
pub(crate) fn session_gids(tx: &Transaction<'_>, workspace: i64) -> Result<BTreeSet<String>> {
    let mut stmt =
        tx.prepare("SELECT gid FROM sessions WHERE workspace_id = ?1 AND gid IS NOT NULL")?;
    let gids = stmt
        .query_map([workspace], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(gids)
}

/// What the deleting machine's outbox held of the workspace, once erased.
#[derive(Debug, Default)]
struct Erasing {
    scrubbed: Vec<Value>,
    erased: Vec<String>,
    parted: BTreeSet<String>,
}

/// One outbox row as the erase reads it.
struct Row {
    id: i64,
    op: String,
    machine: String,
    machine_seq: i64,
    kind: String,
    workspace: Option<String>,
    sent: bool,
    envelope: Value,
}

/// Erases the deleted workspace with global ID `gid` from the outbox, in
/// the delete's transaction `tx`, after its rows are gone: `sessions` are
/// its sessions' global IDs, and `owned` the global IDs of the rows the
/// delete removed. Then deletes its `shared:` keys and records its
/// `workspace.delete` when this machine writes to a service.
pub(crate) fn erase(
    tx: &Transaction<'_>,
    gid: &str,
    sessions: &BTreeSet<String>,
    owned: &BTreeSet<String>,
) -> Result<()> {
    let rows = outbox_rows(tx)?;
    let mut erasing = Erasing::default();
    let mut machine_parts: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    for row in rows {
        let named_session = row.envelope["body"]["session"]["gid"]
            .as_str()
            .is_some_and(|session| sessions.contains(session));
        if row.workspace.as_deref() == Some(gid) {
            if row.kind == "operation.part" {
                if let Some(of) = row.envelope["body"]["of"].as_str() {
                    erasing.parted.insert(of.to_owned());
                }
                erase_row(tx, &row)?;
            } else if let Some(added) = global_instruction_of(&row, gid, owned) {
                let envelope = typed(&added)?;
                tx.execute(
                    "UPDATE sync_outbox SET kind = ?2, envelope = ?3, workspace = NULL WHERE id = ?1",
                    rusqlite::params![row.id, envelope.operation.kind(), added.to_string()],
                )?;
                carry(&mut erasing, &row, envelope);
            } else {
                erase_row(tx, &row)?;
            }
        } else if row.workspace.is_none() && row.kind == "operation.part" {
            if let Some(of) = row.envelope["body"]["of"].as_str() {
                machine_parts.entry(of.to_owned()).or_default().push(row);
            }
        } else if row.workspace.is_none() && named_session && scrubbable(&row.kind) {
            let mut scrubbed = row.envelope.clone();
            scrub(&mut scrubbed, gid, owned);
            let envelope = typed(&scrubbed)?;
            tx.execute(
                "UPDATE sync_outbox SET envelope = ?2 WHERE id = ?1",
                rusqlite::params![row.id, scrubbed.to_string()],
            )?;
            carry(&mut erasing, &row, envelope);
        }
    }
    for (of, mut parts) in machine_parts {
        parts.sort_by_key(|part| part.envelope["body"]["part"].as_u64().unwrap_or(0));
        rewrite_parts(tx, gid, sessions, owned, &of, &parts, &mut erasing)?;
    }
    tx.execute(
        "DELETE FROM sync_state WHERE key LIKE 'shared:%:' || ?1",
        [gid],
    )?;
    record_delete(tx, gid, erasing)
}

fn outbox_rows(tx: &Transaction<'_>) -> Result<Vec<Row>> {
    let mut stmt = tx.prepare(
        "SELECT id, op, machine, machine_seq, kind, workspace, sent_at IS NOT NULL, envelope
           FROM sync_outbox ORDER BY id",
    )?;
    let raw: Vec<(Row, String)> = stmt
        .query_map([], |row| {
            Ok((
                Row {
                    id: row.get(0)?,
                    op: row.get(1)?,
                    machine: row.get(2)?,
                    machine_seq: row.get(3)?,
                    kind: row.get(4)?,
                    workspace: row.get(5)?,
                    sent: row.get(6)?,
                    envelope: Value::Null,
                },
                row.get(7)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    raw.into_iter()
        .map(|(row, text)| {
            Ok(Row {
                envelope: serde_json::from_str(&text)?,
                ..row
            })
        })
        .collect()
}

/// The machine-level kinds a delete keeps scrubbed when written in one of
/// the workspace's sessions (FR-010).
fn scrubbable(kind: &str) -> bool {
    matches!(
        kind,
        "instructions.add"
            | "instructions.edit"
            | "instructions.remove"
            | "friction.policy.set"
            | "friction.policy.clear"
            | "machine.add"
    )
}

/// Adds a scrubbed operation to what the `workspace.delete` carries, unless
/// the service can't hold it: an unsent one over the limit for one
/// operation, which is sent in parts with new IDs, already scrubbed.
fn carry(erasing: &mut Erasing, row: &Row, envelope: Envelope) {
    let Ok(value) = serde_json::to_value(&envelope) else {
        return;
    };
    if row.sent || value.to_string().len() <= SPLIT_OVER {
        erasing.scrubbed.push(value);
    }
}

/// The envelope as this build reads it, checking a scrubbed form is one it
/// would apply.
fn typed(envelope: &Value) -> Result<Envelope> {
    Envelope::from_json(&envelope.to_string())
}

/// Turns `envelope` into its scrubbed form (FR-010): at its kind's scrubbed
/// body version, without what it carried out, without the holds it raised,
/// and with only the global IDs of rows outside the workspace in `new`,
/// marked with the workspace it was scrubbed for. It keeps its acting
/// session's ID and name, and its machine-level change.
fn scrub(envelope: &mut Value, gid: &str, owned: &BTreeSet<String>) {
    let body = &mut envelope["body"];
    body["v"] = json!(BODY_VERSION + 1);
    body["carry_out"] = json!([]);
    body["effects"] = json!({"pending": [], "checkpoints": [], "friction_pending": []});
    let kept: Vec<Value> = body["new"]["gids"]
        .as_array()
        .map(|gids| {
            gids.iter()
                .filter(|new| new.as_str().is_none_or(|new| !owned.contains(new)))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    body["new"]["gids"] = Value::Array(kept);
    body["scrubbed"] = json!({"workspace": gid});
}

/// A friction settlement that added a global or harness instruction, as
/// its scrubbed form: that instruction's add alone, as a machine-level
/// `instructions.add` naming no workspace (FR-010).
fn global_instruction_of(row: &Row, gid: &str, owned: &BTreeSet<String>) -> Option<Value> {
    if row.kind != "friction.settle" {
        return None;
    }
    let body = &row.envelope["body"];
    let text = body["add_instruction"].as_str()?;
    let layer = body["layer"].as_str()?;
    if layer == "workspace" {
        return None;
    }
    let mut added = row.envelope.clone();
    added["kind"] = json!("instructions.add");
    added["workspace"] = Value::Null;
    added["body"] = json!({
        "v": BODY_VERSION,
        "session": body["session"].clone(),
        "carry_out": [],
        "text": text,
        "layer": layer,
        "harness": body["harness"].clone(),
        "cadence": body["cadence"].clone(),
        "new": body["new"].clone(),
        "writer": body["writer"].clone(),
        "expect": {"check": "nothing"},
        "effects": {},
    });
    scrub(&mut added, gid, owned);
    Some(added)
}

/// Rewrites a machine-level operation sent in parts, `parts` in order,
/// when it names one of the workspace's sessions (FR-010): its scrubbed
/// whole is split again into parts that reuse the original parts' IDs, and
/// any part left over is erased.
fn rewrite_parts(
    tx: &Transaction<'_>,
    gid: &str,
    sessions: &BTreeSet<String>,
    owned: &BTreeSet<String>,
    of: &str,
    parts: &[Row],
    erasing: &mut Erasing,
) -> Result<()> {
    let count = parts
        .first()
        .and_then(|part| part.envelope["body"]["parts"].as_u64())
        .unwrap_or(0) as usize;
    // A whole whose parts aren't all here, as after a fresh connect dropped
    // the unsent ones, can't be read; the service never holds it whole.
    if parts.len() != count {
        return Ok(());
    }
    let text: String = parts
        .iter()
        .map(|part| part.envelope["body"]["text"].as_str().unwrap_or_default())
        .collect();
    let mut whole: Value = serde_json::from_str(&text)?;
    let names_session = whole["body"]["session"]["gid"]
        .as_str()
        .is_some_and(|session| sessions.contains(session));
    if !names_session {
        return Ok(());
    }
    scrub(&mut whole, gid, owned);
    typed(&whole)?;
    let chunks = crate::sync::outbox::chunks(&whole.to_string(), PART_TEXT);
    if chunks.len() > parts.len() {
        return Err(Error::new(
            ErrorCode::Storage,
            format!(
                "the operation {of}, sent in {} parts, needs {} once scrubbed, so it can't keep its place; nothing was deleted",
                parts.len(),
                chunks.len()
            ),
        ));
    }
    for (index, part) in parts.iter().enumerate() {
        match chunks.get(index) {
            Some(chunk) => {
                let mut rewritten = part.envelope.clone();
                let body = &mut rewritten["body"];
                body["v"] = json!(BODY_VERSION + 1);
                body["part"] = json!(index + 1);
                body["parts"] = json!(chunks.len());
                body["text"] = json!(chunk);
                body["scrubbed"] = json!({"workspace": gid});
                typed(&rewritten)?;
                tx.execute(
                    "UPDATE sync_outbox SET envelope = ?2 WHERE id = ?1",
                    rusqlite::params![part.id, rewritten.to_string()],
                )?;
                erasing.scrubbed.push(rewritten);
            }
            None => {
                erase_row(tx, part)?;
                erasing.erased.push(part.op.clone());
            }
        }
    }
    erasing.parted.insert(of.to_owned());
    Ok(())
}

/// Turns the outbox row `row` into an erased operation, keeping its `op`,
/// `machine`, `machine_seq`, `workspace`, `seq`, and `sent_at`.
fn erase_row(tx: &Transaction<'_>, row: &Row) -> Result<()> {
    let mut header = row.envelope.clone();
    header["op"] = json!(row.op);
    header["machine"] = json!(row.machine);
    header["machine_seq"] = json!(row.machine_seq);
    header["workspace"] = json!(row.workspace);
    tx.execute(
        "UPDATE sync_outbox SET kind = 'operation.erased', envelope = ?2 WHERE id = ?1",
        rusqlite::params![row.id, erased(&header).to_string()],
    )?;
    Ok(())
}

/// The erased operation of `envelope` (FR-009): its `op`, `machine`,
/// `machine_seq`, `workspace`, and its envelope's version, schema, writing
/// version, time, and base, with no body. Read from the envelope's JSON, so
/// an operation of any body version erases; the service erases with it too.
pub fn erased(envelope: &Value) -> Value {
    let erased = Envelope {
        v: ENVELOPE_VERSION,
        op: envelope["op"].as_str().unwrap_or_default().to_owned(),
        machine: envelope["machine"].as_str().unwrap_or_default().to_owned(),
        machine_seq: envelope["machine_seq"].as_i64().unwrap_or_default(),
        workspace: envelope["workspace"].as_str().map(str::to_owned),
        schema: envelope["schema"]
            .as_i64()
            .unwrap_or(crate::schema::SCHEMA_VERSION),
        written_by: envelope["written_by"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        written_at: envelope["written_at"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        base_seq: envelope["base_seq"].as_i64().unwrap_or_default(),
        operation: Operation::OperationErased(empty_body(Nothing {})),
    };
    serde_json::to_value(&erased).unwrap_or(Value::Null)
}

/// A body holding nothing but `args`.
fn empty_body<T>(args: T) -> Body<T> {
    Body {
        v: BODY_VERSION,
        session: None,
        carry_out: Vec::new(),
        args,
        new: Default::default(),
        writer: Writer {
            name: String::new(),
            slot: 0,
            known: Vec::new(),
        },
        expect: Default::default(),
        effects: Default::default(),
        scrubbed: None,
    }
}

/// The most one `workspace.delete`'s lists may take, leaving room under the
/// service's limit for its envelope.
const DELETE_SHARE: usize = SPLIT_OVER - 16 * 1024;

/// Records the workspace's `workspace.delete`, split into numbered ones
/// when its lists would pass the service's limit, after every other change
/// in the outbox. Records nothing on a machine that writes to no service.
fn record_delete(tx: &Transaction<'_>, gid: &str, erasing: Erasing) -> Result<()> {
    let Some(first) = crate::sync::scope::op() else {
        return Ok(());
    };
    let mut shares: Vec<WorkspaceDelete> = vec![share()];
    let mut size = 0;
    let next = |shares: &mut Vec<WorkspaceDelete>, size: &mut usize, adding: usize| {
        if *size + adding > DELETE_SHARE && !is_empty(shares.last().expect("one share")) {
            shares.push(share());
            *size = 0;
        }
        *size += adding;
    };
    for envelope in erasing.scrubbed {
        next(&mut shares, &mut size, envelope.to_string().len());
        shares
            .last_mut()
            .expect("one share")
            .scrubbed
            .push(envelope);
    }
    for op in erasing.erased {
        next(&mut shares, &mut size, op.len() + 3);
        shares.last_mut().expect("one share").erased.push(op);
    }
    for of in erasing.parted {
        next(&mut shares, &mut size, of.len() + 3);
        shares.last_mut().expect("one share").parted.push(of);
    }
    let parts = shares.len() as u32;
    for (index, mut args) in shares.into_iter().enumerate() {
        args.part = index as u32 + 1;
        args.parts = parts;
        let op = if index == 0 {
            first.clone()
        } else {
            crate::sync::scope::new_gid()
        };
        let mut body = empty_body(args);
        if let Some(writer) = crate::sync::scope::writer() {
            body.writer = Writer {
                name: writer.this.name,
                slot: writer.this.slot,
                known: Vec::new(),
            };
        }
        let operation = Operation::WorkspaceDelete(body);
        let recorded =
            crate::sync::outbox::record_with_op(tx, Some(gid.to_owned()), operation, op)?;
        if let Some(envelope) = recorded
            && serde_json::to_string(&envelope)?.len() > SPLIT_OVER
        {
            return Err(Error::new(
                ErrorCode::Storage,
                format!(
                    "the workspace's delete holds an operation too large for the sync service to read ({} bytes); nothing was deleted",
                    serde_json::to_string(&envelope)?.len()
                ),
            ));
        }
    }
    Ok(())
}

fn share() -> WorkspaceDelete {
    WorkspaceDelete {
        part: 1,
        parts: 1,
        scrubbed: Vec::new(),
        erased: Vec::new(),
        parted: Vec::new(),
    }
}

fn is_empty(share: &WorkspaceDelete) -> bool {
    share.scrubbed.is_empty() && share.erased.is_empty() && share.parted.is_empty()
}
