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
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Whether the workspace with global ID `gid` was ever shared with a sync
/// service: it has a `shared:` key, or any row in the outbox.
pub fn shared(conn: &Connection, gid: &str) -> Result<bool> {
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
            crate::sync::identity::earlier_identity(conn, gid, &machine, &service)?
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
/// `init --from` can't name, and `init` refuses to copy from one linked
/// here (`workspace::refuse_received_source`), so this machine's outbox
/// holds every copy there is of its own workspace.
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
pub(crate) fn all_gids(tx: &Connection) -> Result<BTreeSet<String>> {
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

/// The names of the sessions of the workspace with id `workspace` that no
/// session of any other workspace has: the names a delete may remove from
/// `details`, which names sessions without their workspace. A name another
/// workspace's session shares stays, since the delete never changes what
/// belongs to another workspace.
pub(crate) fn session_names(tx: &Connection, workspace: i64) -> Result<BTreeSet<String>> {
    let mut stmt = tx.prepare(
        "SELECT DISTINCT name FROM sessions WHERE workspace_id = ?1
            AND name NOT IN (SELECT name FROM sessions WHERE workspace_id <> ?1)",
    )?;
    let names = stmt
        .query_map([workspace], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(names)
}

/// Removes the names in `names` from the `details` of the events of the
/// instructions of `workspace`, or, with none, of the global ones, which list
/// the sessions an instruction was pending in when it was removed (FR-005).
/// For the global ones `names` holds only names no other workspace's session
/// has, so nothing of another workspace changes.
pub(crate) fn strip_local_names(
    tx: &Connection,
    workspace: Option<i64>,
    names: &BTreeSet<String>,
) -> Result<()> {
    let rows: Vec<(i64, String)> = tx
        .prepare(
            "SELECT id, details FROM instruction_events
              WHERE details IS NOT NULL
                AND instruction_id IN (SELECT id FROM instructions WHERE workspace_id IS ?1)",
        )?
        .query_map([workspace], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, details) in rows {
        if let Some(stripped) = without_names(&details, names) {
            tx.execute(
                "UPDATE instruction_events SET details = ?2 WHERE id = ?1",
                rusqlite::params![id, stripped],
            )?;
        }
    }
    Ok(())
}

/// The global IDs of the sessions of the workspace with id `workspace`.
pub(crate) fn session_gids(tx: &Connection, workspace: i64) -> Result<BTreeSet<String>> {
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
    /// The op IDs of the rows kept scrubbed, in the order kept; what the
    /// delete carries is read from them once the outbox is final.
    carried: Vec<String>,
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
    envelope: Value,
}

/// Erases the deleted workspace with global ID `gid` from the outbox, in
/// the delete's transaction `tx`, after its rows are gone: `sessions` are
/// its sessions' global IDs, `names` their names, and `owned` the global
/// IDs of the rows the delete removed. Then deletes its `shared:` keys and
/// records its `workspace.delete` when this machine writes to a service.
/// Returns whether it recorded one.
pub(crate) fn erase(
    tx: &Connection,
    gid: &str,
    sessions: &BTreeSet<String>,
    names: &BTreeSet<String>,
    owned: &BTreeSet<String>,
) -> Result<bool> {
    // An unsent row already past the limit, as a paused machine records
    // one, was never sendable whole, so the service never held it, nor any
    // row after it, which a send reaches only past it: splitting it now, as
    // a send would, renumbers nothing the service may hold. It runs before
    // scrubbing, on the rows as written; after it, nothing in the delete
    // splits or renumbers a row (FR-010).
    if let Some(writer) = crate::sync::scope::writer() {
        crate::sync::outbox::split_oversized(tx, &writer.this.gid)?;
    }
    let rows = outbox_rows(tx)?;
    let mut erasing = Erasing::default();
    let mut workspace_parts: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    let mut machine_parts: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    for row in rows {
        let named_session = names_session(&row.envelope, sessions);
        let ours = row.workspace.as_deref() == Some(gid);
        if row.kind == "operation.part" {
            let Some(of) = row.envelope["body"]["of"].as_str().map(str::to_owned) else {
                continue;
            };
            if ours {
                workspace_parts.entry(of).or_default().push(row);
            } else if row.workspace.is_none() {
                machine_parts.entry(of).or_default().push(row);
            }
        } else if ours {
            match global_instruction_of(&row.envelope, gid, owned) {
                Some(added) => {
                    let envelope = typed(&added)?;
                    tx.execute(
                        "UPDATE sync_outbox SET kind = ?2, envelope = ?3, workspace = NULL WHERE id = ?1",
                        rusqlite::params![row.id, envelope.operation.kind(), added.to_string()],
                    )?;
                    carry(&mut erasing, &row);
                }
                None => erase_row(tx, &row)?,
            }
        } else if row.workspace.is_none() && row.kind == "machine.snapshot" {
            let mut snapshot = row.envelope.clone();
            if strip_names(&mut snapshot, names) {
                mark_scrubbed(&mut snapshot, gid);
                typed(&snapshot)?;
                tx.execute(
                    "UPDATE sync_outbox SET envelope = ?2 WHERE id = ?1",
                    rusqlite::params![row.id, snapshot.to_string()],
                )?;
                carry(&mut erasing, &row);
            }
        } else if row.workspace.is_none() && named_session && scrubbable(&row.kind) {
            let mut scrubbed = row.envelope.clone();
            scrub(&mut scrubbed, gid, owned);
            typed(&scrubbed)?;
            tx.execute(
                "UPDATE sync_outbox SET envelope = ?2 WHERE id = ?1",
                rusqlite::params![row.id, scrubbed.to_string()],
            )?;
            carry(&mut erasing, &row);
        }
    }
    for (of, parts) in workspace_parts {
        let parts = in_order(parts);
        // A friction settlement's global instruction sent in parts is kept,
        // as its scrubbed `instructions.add`, in the parts' place (FR-010).
        let added = whole_of(&parts).and_then(|whole| global_instruction_of(&whole, gid, owned));
        match added {
            Some(added) => rewrite_parts(tx, gid, &of, &parts, &added, &mut erasing)?,
            None => {
                for part in &parts {
                    erase_row(tx, part)?;
                }
                erasing.parted.insert(of);
            }
        }
    }
    for (of, parts) in machine_parts {
        let parts = in_order(parts);
        let Some(mut whole) = whole_of(&parts) else {
            // Parts left without the rest, as after a fresh connect dropped
            // the unsent ones, can't be read whole; when their slices name
            // one of the workspace's sessions they're erased (FR-010).
            let text: String = parts.iter().map(part_text).collect();
            if sessions
                .iter()
                .any(|session| text.contains(session.as_str()))
            {
                for part in &parts {
                    erase_row(tx, part)?;
                    erasing.erased.push(part.op.clone());
                }
                erasing.parted.insert(of);
            }
            continue;
        };
        if names_session(&whole, sessions) {
            scrub(&mut whole, gid, owned);
        } else if whole["kind"] == "machine.snapshot" && strip_names(&mut whole, names) {
            mark_scrubbed(&mut whole, gid);
        } else {
            continue;
        }
        rewrite_parts(tx, gid, &of, &parts, &whole, &mut erasing)?;
    }
    tx.execute(
        "DELETE FROM sync_state WHERE key LIKE 'shared:%:' || ?1",
        [gid],
    )?;
    // The delete never renumbers a row: the service may hold an unsent one
    // after a send that timed out. A row the marker took past the limit
    // stays whole, at its own op ID and `machine_seq`; the service takes it
    // from its own machine within the lone allowance, as a repeat of the one
    // it holds or at the next `machine_seq` it expects, and the delete
    // carries it in a share of its own (FR-010, FR-012).
    erasing.scrubbed = carried(tx, &erasing.carried)?;
    record_delete(tx, gid, erasing)
}

/// Whether `envelope`'s acting session is one of `sessions`.
fn names_session(envelope: &Value, sessions: &BTreeSet<String>) -> bool {
    envelope["body"]["session"]["gid"]
        .as_str()
        .is_some_and(|session| sessions.contains(session))
}

fn in_order(mut parts: Vec<Row>) -> Vec<Row> {
    parts.sort_by_key(|part| part.envelope["body"]["part"].as_u64().unwrap_or(0));
    parts
}

fn part_text(part: &Row) -> &str {
    part.envelope["body"]["text"].as_str().unwrap_or_default()
}

/// The whole operation `parts` hold, when they're all here.
fn whole_of(parts: &[Row]) -> Option<Value> {
    let count = parts.first()?.envelope["body"]["parts"].as_u64()? as usize;
    if parts.len() != count {
        return None;
    }
    let text: String = parts.iter().map(part_text).collect();
    serde_json::from_str(&text).ok()
}

/// Removes the workspace's session names from a `machine.snapshot`'s
/// instruction events, whose `details` list the sessions an instruction was
/// pending in when it was removed. Returns whether it removed any.
fn strip_names(snapshot: &mut Value, names: &BTreeSet<String>) -> bool {
    let mut changed = false;
    let Some(tables) = snapshot["body"]["tables"].as_array_mut() else {
        return false;
    };
    for table in tables {
        if table["table"] != "instruction_events" {
            continue;
        }
        let Some(at) = table["columns"]
            .as_array()
            .and_then(|columns| columns.iter().position(|column| column == "details"))
        else {
            continue;
        };
        let Some(rows) = table["rows"].as_array_mut() else {
            continue;
        };
        for row in rows {
            let Some(text) = row.get(at).and_then(Value::as_str) else {
                continue;
            };
            if let Some(stripped) = without_names(text, names) {
                row[at] = Value::String(stripped);
                changed = true;
            }
        }
    }
    changed
}

/// `details` without the session names in `names`, when it listed any.
pub(crate) fn without_names(details: &str, names: &BTreeSet<String>) -> Option<String> {
    let mut parsed: Value = serde_json::from_str(details).ok()?;
    let sessions = parsed["sessions"].as_array()?;
    let kept: Vec<Value> = sessions
        .iter()
        .filter(|name| name.as_str().is_none_or(|name| !names.contains(name)))
        .cloned()
        .collect();
    if kept.len() == sessions.len() {
        return None;
    }
    parsed["sessions"] = Value::Array(kept);
    Some(parsed.to_string())
}

/// Marks `envelope` scrubbed for the workspace `gid`, at its kind's
/// scrubbed body version.
fn mark_scrubbed(envelope: &mut Value, gid: &str) {
    envelope["body"]["v"] = json!(scrubbed_version(envelope));
    envelope["body"]["scrubbed"] = json!({"workspace": gid});
}

fn outbox_rows(tx: &Connection) -> Result<Vec<Row>> {
    let mut stmt = tx.prepare(
        "SELECT id, op, machine, machine_seq, kind, workspace, envelope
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
                    envelope: Value::Null,
                },
                row.get(6)?,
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

/// Adds a row kept scrubbed to what the `workspace.delete` carries, when
/// this machine writes it as the identity that wrote the row: the service
/// takes a scrubbed form only from the machine that sent it, so one an
/// earlier identity wrote, as before a switch of service, is kept scrubbed
/// here and not carried (FR-010).
fn carry(erasing: &mut Erasing, row: &Row) {
    if crate::sync::scope::writer().is_some_and(|writer| writer.this.gid == row.machine) {
        erasing.carried.push(row.op.clone());
    }
}

/// The envelopes the delete carries: each row kept scrubbed as the outbox
/// holds it once final. An unsent one the split replaced with parts is
/// gone, since the service never held it and its parts go already
/// scrubbed.
fn carried(tx: &Connection, ops: &[String]) -> Result<Vec<Value>> {
    let mut envelopes = Vec::new();
    for op in ops {
        let text: Option<String> = tx
            .query_row(
                "SELECT envelope FROM sync_outbox WHERE op = ?1",
                [op],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(text) = text {
            envelopes.push(serde_json::from_str(&text)?);
        }
    }
    Ok(envelopes)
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
    let version = scrubbed_version(envelope);
    let body = &mut envelope["body"];
    body["v"] = json!(version);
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

/// The body version of the scrubbed form of `envelope`'s kind, one past the
/// kind's own, read from its `kind` alone (review of #184): a body built
/// here, as a friction settlement's `instructions.add`, may not parse until
/// it's scrubbed. Every kind a delete scrubs has one; any other would get
/// one past the first version.
fn scrubbed_version(envelope: &Value) -> u32 {
    envelope["kind"]
        .as_str()
        .and_then(Operation::scrubbed_body_version_of)
        .unwrap_or(BODY_VERSION + 1)
}

/// A friction settlement that added a global or harness instruction, as
/// its scrubbed form: that instruction's add alone, as a machine-level
/// `instructions.add` naming no workspace (FR-010).
fn global_instruction_of(envelope: &Value, gid: &str, owned: &BTreeSet<String>) -> Option<Value> {
    if envelope["kind"] != "friction.settle" {
        return None;
    }
    let body = &envelope["body"];
    let text = body["add_instruction"].as_str()?;
    let layer = body["layer"].as_str()?;
    if layer == "workspace" {
        return None;
    }
    let mut added = envelope.clone();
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

/// Rewrites an operation sent in parts, `parts` in order, in place as
/// `whole`, its scrubbed form (FR-010): `whole` is split again into parts
/// that reuse the original parts' IDs, each naming the workspace `whole`
/// names, if any, and any part left over is erased and listed.
fn rewrite_parts(
    tx: &Connection,
    gid: &str,
    of: &str,
    parts: &[Row],
    whole: &Value,
    erasing: &mut Erasing,
) -> Result<()> {
    typed(whole)?;
    let workspace = whole["workspace"].clone();
    let overhead = {
        let mut empty = parts[0].envelope.clone();
        empty["body"]["text"] = json!("");
        empty["workspace"] = workspace.clone();
        mark_scrubbed(&mut empty, gid);
        empty.to_string().len()
    };
    let chunks = fit(&whole.to_string(), parts.len(), overhead).ok_or_else(|| {
        Error::new(
            ErrorCode::Storage,
            format!(
                "the operation {of}, sent in {} parts, can't fit them once scrubbed, so it can't keep its place; nothing was deleted",
                parts.len()
            ),
        )
    })?;
    for (index, part) in parts.iter().enumerate() {
        match chunks.get(index) {
            Some(chunk) => {
                let mut rewritten = part.envelope.clone();
                rewritten["workspace"] = workspace.clone();
                let body = &mut rewritten["body"];
                body["part"] = json!(index + 1);
                body["parts"] = json!(chunks.len());
                body["text"] = json!(chunk);
                if workspace.is_null() {
                    body["workspace_name"] = Value::Null;
                }
                mark_scrubbed(&mut rewritten, gid);
                typed(&rewritten)?;
                tx.execute(
                    "UPDATE sync_outbox SET envelope = ?2, workspace = ?3 WHERE id = ?1",
                    rusqlite::params![part.id, rewritten.to_string(), workspace.as_str()],
                )?;
                carry(erasing, part);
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

/// `text` cut into at most `pieces` slices, each a part whose envelope,
/// `overhead` bytes without its slice, fits inside a `workspace.delete`
/// that carries it: at the usual slice size when that's few enough, else in
/// even slices of about the whole divided by `pieces`, none past
/// [`DELETE_SHARE`] with its envelope. `None` when even that needs more.
pub(crate) fn fit(text: &str, pieces: usize, overhead: usize) -> Option<Vec<String>> {
    let usual = crate::sync::outbox::chunks(text, PART_TEXT);
    if usual.len() <= pieces {
        return Some(usual);
    }
    let cap = DELETE_SHARE.checked_sub(overhead)?;
    // The JSON string's length, escapes counted, as `chunks` measures it,
    // shared evenly, with room for a character that doesn't split.
    let escaped = serde_json::to_string(text).ok()?.len();
    let even = (escaped / pieces.max(1) + 16).min(cap);
    let slices = crate::sync::outbox::chunks(text, even);
    (slices.len() <= pieces).then_some(slices)
}

/// Turns the outbox row `row` into an erased operation, keeping its `op`,
/// `machine`, `machine_seq`, `workspace`, `seq`, and `sent_at`.
fn erase_row(tx: &Connection, row: &Row) -> Result<()> {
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

/// The most a `workspace.delete` holding one scrubbed envelope and nothing
/// else may be: a sent operation kept whole near the limit can't share, and
/// is no larger than what the service already stored, so its share may pass
/// the limit by its own envelope (revision 9's option 1). The service reads
/// the same bound.
pub const LONE_DELETE_OVER: usize = SPLIT_OVER + 16 * 1024;

/// Records the workspace's `workspace.delete`, split into numbered ones
/// when its lists would pass the service's limit, after every other change
/// in the outbox. Records nothing on a machine that writes to no service.
fn record_delete(tx: &Connection, gid: &str, erasing: Erasing) -> Result<bool> {
    let Some(first) = crate::sync::scope::op() else {
        return Ok(false);
    };
    let mut shares: Vec<WorkspaceDelete> = vec![share()];
    let mut size = 0;
    // After an envelope that holds a share alone, the next item starts
    // another.
    let mut alone = false;
    let mut next = |shares: &mut Vec<WorkspaceDelete>, size: &mut usize, adding: usize| {
        let full = *size + adding > DELETE_SHARE || adding > DELETE_SHARE || alone;
        if full && !is_empty(shares.last().expect("one share")) {
            shares.push(share());
            *size = 0;
        }
        alone = adding > DELETE_SHARE;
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
        let lone = args.scrubbed.len() == 1 && args.erased.is_empty() && args.parted.is_empty();
        let limit = if lone { LONE_DELETE_OVER } else { SPLIT_OVER };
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
            && serde_json::to_string(&envelope)?.len() > limit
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
    Ok(true)
}

/// The global IDs of the workspaces whose `workspace.delete` waits unsent in
/// the outbox, oldest first (workspace-delete FR-014, FR-015).
pub fn unsent(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT workspace FROM sync_outbox
          WHERE kind = 'workspace.delete' AND sent_at IS NULL AND workspace IS NOT NULL
          GROUP BY workspace ORDER BY MIN(id)",
    )?;
    let gids = stmt
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(gids)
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

#[cfg(test)]
mod tests {
    use super::*;

    mod given_a_scrubbed_whole_70_bytes_too_long_for_its_two_parts_at_the_usual_size {
        use super::*;

        /// Two usual slices' worth of text, plus a marker's 70 bytes.
        fn text() -> String {
            "a".repeat(2 * (PART_TEXT - 2) + 70)
        }

        #[test]
        fn then_the_usual_size_needs_three() {
            assert_eq!(crate::sync::outbox::chunks(&text(), PART_TEXT).len(), 3);
        }

        #[test]
        fn when_it_is_fitted_then_it_takes_two() {
            assert_eq!(fit(&text(), 2, 1024).map(|pieces| pieces.len()), Some(2));
        }

        #[test]
        fn when_it_is_fitted_then_each_part_fits_inside_a_delete_carrying_it() {
            let pieces = fit(&text(), 2, 1024).unwrap();
            assert!(
                pieces
                    .iter()
                    .all(|piece| piece.len() + 2 + 1024 <= DELETE_SHARE)
            );
        }
    }

    #[test]
    fn given_a_whole_too_long_even_at_the_largest_size_when_it_is_fitted_then_it_is_refused() {
        assert_eq!(fit(&"a".repeat(3 * SPLIT_OVER), 2, 1024), None);
    }
}
