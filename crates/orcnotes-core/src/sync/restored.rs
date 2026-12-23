//! A machine whose database was restored from an earlier backup (issue
//! #287). The sync service holds operations this machine sent after the
//! backup, so its next one repeats a `machine_seq` and is refused. The
//! machine shares its own part again, whole, numbered after what the service
//! holds: the newest share of a part wins, so the other machines' copies end
//! as this machine is. What they held that it no longer has is worked out
//! first, and said ([`Restored`]).
//!
//! This is for workspaces only this machine writes. While any workspace
//! here is linked, nothing is shared again ([`links_any`]).

use crate::error::Result;
use crate::instruction::{Copied, Renumbered};
use crate::sync::operation::Operation;
use crate::sync::scope::Writer;
use crate::sync::{outbox, scope, snapshot, switch};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The `sync_state` key of what no `sync now` or `sync connect` has said yet.
const UNSAID: &str = "restored";

/// The `sync_state` key a connect sets while what this machine sent under an
/// earlier identity is still to be compared ([`Compare::Earlier`]).
const TO_COMPARE: &str = "restored_compare";

/// Why a lost machine-level instruction is kept as removed.
const REMOVED: &str =
    "This machine's database was restored from a backup taken before it was added.";

/// The most characters of a change's words that are said.
const WORDS: usize = 200;

/// One change this machine had sent and no longer has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// The workspace, by name; `None` for a machine-level change.
    pub workspace: Option<String>,
    /// The operation's kind, or the table of a row a share held.
    pub kind: String,
    /// What it was about, such as the line it logged.
    pub text: String,
    pub written_at: String,
}

/// What the other machines held of this one that it no longer has.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Restored {
    /// The workspaces shared again, by name.
    pub shared: Vec<String>,
    /// What the other machines' copies drop.
    pub changes: Vec<Change>,
    /// The workspaces no longer here, which the other machines keep.
    pub kept_by_others: Vec<String>,
    /// The workspaces deleted after the backup, which are only here again.
    pub deleted: Vec<String>,
    /// The machine-level instructions kept here as removed, by short ID.
    pub removed_instructions: Vec<String>,
    /// The instructions given new numbers again, when the backup is from
    /// before the machine first connected.
    pub renumbered: Vec<Renumbered>,
    /// All of it, as sentences.
    pub summary: String,
}

impl Restored {
    fn is_empty(&self) -> bool {
        self.shared.is_empty()
            && self.changes.is_empty()
            && self.kept_by_others.is_empty()
            && self.deleted.is_empty()
    }

    /// Adds `later`, found before this was said.
    fn add(&mut self, later: Restored) {
        for name in later.shared {
            if !self.shared.contains(&name) {
                self.shared.push(name);
            }
        }
        self.changes.extend(later.changes);
        self.kept_by_others.extend(later.kept_by_others);
        self.deleted.extend(later.deleted);
        self.removed_instructions.extend(later.removed_instructions);
        self.renumbered.extend(later.renumbered);
    }

    fn summarise(&mut self) {
        let mut text = "This machine's database lacks changes it had sent to the sync service, as after it's restored from an earlier backup.".to_owned();
        if !self.shared.is_empty() {
            text.push_str(&format!(
                " It shares these workspaces again, whole, as they are here: {}.",
                self.shared.join(", ")
            ));
        }
        if !self.changes.is_empty() {
            let changes: Vec<String> = self
                .changes
                .iter()
                .map(|change| {
                    let place = change
                        .workspace
                        .as_ref()
                        .map(|name| format!(" in {name}"))
                        .unwrap_or_default();
                    let words = if change.text.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", change.text)
                    };
                    format!("{}{place} at {}{words}", change.kind, change.written_at)
                })
                .collect();
            text.push_str(&format!(
                " The other machines' copies drop these changes, which this machine no longer has ({}): {}.",
                changes.len(),
                changes.join("; ")
            ));
        }
        if !self.removed_instructions.is_empty() {
            text.push_str(&format!(
                " Instructions added after the backup are kept here as removed, so they stop applying on every machine; add again any that still apply: {}.",
                self.removed_instructions.join(", ")
            ));
        }
        if !self.renumbered.is_empty() {
            let moves = self.renumbered.iter();
            let moves: Vec<String> = moves
                .map(|moved| format!("{} is now {}", moved.from, moved.to))
                .collect();
            text.push_str(&format!(
                " It renumbered these instructions, as its first connect had, after backing the database up: {}.",
                moves.join(", ")
            ));
        }
        if !self.kept_by_others.is_empty() {
            text.push_str(&format!(
                " These workspaces aren't here any more, and the other machines keep their copies as they were: {}.",
                self.kept_by_others.join(", ")
            ));
        }
        if !self.deleted.is_empty() {
            text.push_str(&format!(
                " These workspaces were deleted after the backup, so they're back, on this machine only; ask the user whether to delete them again: {}.",
                self.deleted.join(", ")
            ));
        }
        self.summary = text;
    }
}

/// Whose operations are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compare {
    /// Those of every identity this machine had on the service.
    All,
    /// Those of its earlier identities, once the service took it back as a
    /// new machine, whose own share replaces what they sent.
    Earlier,
}

/// Which of the service's operations are this machine's.
pub struct Own {
    machine: String,
    identities: BTreeSet<String>,
    /// The workspaces here, which only this machine writes: an identity the
    /// backup doesn't know is known by them.
    workspaces: BTreeSet<String>,
    /// The service's `seq` after which it holds what this machine may lack:
    /// that of the newest operation the backup knows it sent.
    pub after: i64,
    /// The highest `machine_seq` of this machine the service said it holds.
    held: i64,
}

impl Own {
    pub fn read(
        conn: &Connection,
        service: &str,
        machine: &str,
        held: i64,
        which: Compare,
    ) -> Result<Own> {
        let earlier = crate::sync::identity::former_on(conn, service, machine)?;
        let mut identities: BTreeSet<String> = earlier.into_iter().collect();
        if which == Compare::All {
            identities.insert(machine.to_owned());
        }
        let mut after = 0;
        for identity in &identities {
            after = after.max(conn.query_row(
                "SELECT IFNULL(MAX(seq), 0) FROM sync_outbox WHERE machine = ?1",
                [identity],
                |row| row.get(0),
            )?);
        }
        Ok(Own {
            machine: machine.to_owned(),
            identities,
            workspaces: strings(conn, "SELECT gid FROM workspaces WHERE received_at IS NULL")?,
            after,
            held,
        })
    }

    /// Whether this machine wrote `envelope`.
    pub fn wrote(&self, envelope: &Value) -> bool {
        let is_in = |field: &str, set: &BTreeSet<String>| {
            envelope[field]
                .as_str()
                .is_some_and(|gid| set.contains(gid))
        };
        is_in("machine", &self.identities) || is_in("workspace", &self.workspaces)
    }
}

fn strings(conn: &Connection, sql: &str) -> Result<BTreeSet<String>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Whether any workspace here is linked.
pub fn links_any(conn: &Connection) -> Result<bool> {
    Ok(
        conn.query_row("SELECT EXISTS (SELECT 1 FROM workspace_links)", [], |row| {
            row.get(0)
        })?,
    )
}

/// Whether the service, which holds `machine`'s operations up to the
/// `machine_seq` `held`, holds more of them than this database counted.
pub fn is_behind(conn: &Connection, machine: &str, held: i64) -> Result<bool> {
    let counted: Option<i64> = conn
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = ?1",
            [outbox::count_key(machine)],
            |row| row.get(0),
        )
        .optional()?;
    Ok(counted.unwrap_or(0) < held)
}

/// What the service holds of this machine that its database lacks.
pub struct Found {
    restored: Restored,
    /// The machine-level instructions among it, by global ID.
    instructions: BTreeMap<String, Copied>,
    /// The workspaces deleted after the backup, by global ID.
    deleted: BTreeSet<String>,
    /// The highest `machine_seq` of this machine the service holds.
    held: i64,
    /// The operations the service holds, by ID.
    ops: BTreeSet<String>,
}

/// What this database holds: the operations in its outbox and history, and
/// its rows, by global ID.
struct Here {
    ops: BTreeSet<String>,
    rows: BTreeSet<String>,
}

impl Here {
    fn read(conn: &Connection) -> Result<Here> {
        let union = |column: &str, tables: &[&str]| {
            let selects: Vec<String> = tables
                .iter()
                .map(|table| format!("SELECT {column} FROM {table} WHERE {column} IS NOT NULL"))
                .collect();
            strings(conn, &selects.join(" UNION "))
        };
        let mut ops = union("op", crate::schema::HISTORY_TABLES)?;
        ops.append(&mut strings(conn, "SELECT op FROM sync_outbox")?);
        Ok(Here {
            ops,
            rows: union("gid", crate::schema::GLOBAL_ID_TABLES)?,
        })
    }

    /// Whether the operation `op`, which made the rows `new`, is here.
    fn holds(&self, op: &str, new: &Value) -> bool {
        let mut made = new.as_array().into_iter().flatten();
        self.ops.contains(op)
            || made.any(|gid| gid.as_str().is_some_and(|gid| self.rows.contains(gid)))
    }
}

fn cut(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(WORDS) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}

/// What the operation with the body `body` was about: the row it changed,
/// and its first words.
fn words(body: &Value) -> String {
    let named = ["entry", "fog", "instruction", "status"]
        .iter()
        .filter_map(|field| body[field]["was"].as_str());
    let said = ["text", "title", "name", "to", "reason", "note"]
        .iter()
        .filter_map(|field| body[field].as_str())
        .chain(body["next_step"]["text"].as_str())
        .take(1);
    cut(&named.chain(said).collect::<Vec<_>>().join(" "))
}

/// The tables whose rows a share's comparison names: the column that says
/// which row it is, and what the row is called.
const NAMED: [(&str, &str, &str); 6] = [
    ("workflows", "name", "workflow"),
    ("sessions", "name", "session"),
    ("instructions", "text", "instruction"),
    ("log_lines", "text", "log line"),
    ("entries", "title", "entry"),
    ("fog_items", "title", "fog item"),
];

/// The rows of the share `body` that aren't `here`: each named one, then how
/// many others, such as an entry's versions.
fn lacked_rows(here: &Here, body: &Value, at: &str) -> Vec<Change> {
    let change = |kind: &str, text: String| Change {
        workspace: None,
        kind: kind.to_owned(),
        text,
        written_at: at.to_owned(),
    };
    let mut found = Vec::new();
    let mut others = 0;
    for table in body["tables"].as_array().into_iter().flatten() {
        let name = table["table"].as_str().unwrap_or_default();
        let (column, held) = if crate::schema::HISTORY_TABLES.contains(&name) {
            ("op", &here.ops)
        } else if name != "machines" && crate::schema::GLOBAL_ID_TABLES.contains(&name) {
            ("gid", &here.rows)
        } else {
            continue;
        };
        for row in rows_of(table) {
            // An instruction the machine had removed is said to be gone by
            // whatever removed it.
            if row(column).as_str().is_none_or(|id| held.contains(id))
                || name == "instructions" && !row("removed_at").is_null()
            {
                continue;
            }
            match NAMED.iter().find(|(table, _, _)| *table == name) {
                Some((_, words, kind)) => {
                    found.push(change(kind, cut(row(words).as_str().unwrap_or_default())))
                }
                None => others += 1,
            }
        }
    }
    if others > 0 {
        found.push(change("history", format!("{others} more rows")));
    }
    found
}

/// Each row of a share's `table`, as a lookup by column.
fn rows_of(table: &Value) -> impl Iterator<Item = impl Fn(&str) -> Value + '_> + '_ {
    let columns = table["columns"].as_array().into_iter().flatten();
    let columns: Vec<&str> = columns.filter_map(Value::as_str).collect();
    let rows = table["rows"].as_array().into_iter().flatten();
    rows.map(move |row| {
        let columns = columns.clone();
        move |column: &str| {
            let index = columns.iter().position(|name| *name == column);
            index.map_or(Value::Null, |index| row[index].clone())
        }
    })
}

/// The machine-level instructions `envelope` made or shared.
fn instructions_of(envelope: &Value) -> Vec<Copied> {
    let body = &envelope["body"];
    let text = |value: Value| value.as_str().map(str::to_owned);
    match envelope["kind"].as_str() {
        Some("instructions.add") if body["layer"] != "workspace" => {
            let at = text(envelope["written_at"].clone()).unwrap_or_default();
            vec![Copied {
                gid: text(body["new"]["gids"][0].clone()).unwrap_or_default(),
                number: body["new"]["numbers"][0].as_i64().unwrap_or_default(),
                layer: if body["harness"].is_null() {
                    "global"
                } else {
                    "harness"
                }
                .to_owned(),
                harness: text(body["harness"].clone()),
                scope_machine: text(body["machine"]["gid"].clone()),
                cadence: text(body["cadence"].clone()).unwrap_or_default(),
                text: text(body["text"].clone()).unwrap_or_default(),
                created_at: at.clone(),
                updated_at: at,
                removed_at: None,
                removed_reason: None,
            }]
        }
        Some("machine.snapshot") => body["tables"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|table| table["table"] == "instructions")
            .flat_map(rows_of)
            .map(|row| Copied {
                gid: text(row("gid")).unwrap_or_default(),
                number: row("number").as_i64().unwrap_or_default(),
                layer: text(row("layer")).unwrap_or_default(),
                harness: text(row("harness")),
                scope_machine: text(row("scope_machine")),
                cadence: text(row("cadence")).unwrap_or_default(),
                text: text(row("text")).unwrap_or_default(),
                created_at: text(row("created_at")).unwrap_or_default(),
                updated_at: text(row("updated_at")).unwrap_or_default(),
                removed_at: text(row("removed_at")),
                removed_reason: text(row("removed_reason")),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Compares `envelopes`, every operation the service holds after
/// [`Own::after`] that this machine wrote ([`Own::wrote`]), oldest first,
/// with this database.
pub fn compare(conn: &Connection, own: &Own, envelopes: &[Value]) -> Result<Found> {
    let mut found = Found {
        restored: Restored::default(),
        instructions: BTreeMap::new(),
        deleted: BTreeSet::new(),
        held: own.held,
        ops: BTreeSet::new(),
    };
    let here = Here::read(conn)?;
    let names: BTreeMap<String, String> = {
        let mut stmt = conn.prepare("SELECT gid, name FROM workspaces")?;
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    // By workspace, or `None` for machine-level ones. A share holds what
    // came before it, so only what it holds counts from then on.
    let mut changes: BTreeMap<Option<String>, Vec<Change>> = BTreeMap::new();
    let mut elsewhere: BTreeMap<String, String> = BTreeMap::new();
    let mut parts: BTreeMap<String, String> = BTreeMap::new();
    for envelope in envelopes {
        let id = envelope["op"].as_str().unwrap_or_default();
        found.ops.insert(id.to_owned());
        if envelope["machine"].as_str() == Some(&own.machine) {
            let seq = envelope["machine_seq"].as_i64().unwrap_or_default();
            found.held = found.held.max(seq);
        }
        let mut whole = envelope.clone();
        if envelope["kind"] == "operation.part" {
            let body = &envelope["body"];
            let text = parts
                .entry(body["of"].as_str().unwrap_or_default().to_owned())
                .or_default();
            text.push_str(body["text"].as_str().unwrap_or_default());
            if body["part"] != body["parts"] {
                continue;
            }
            let Ok(joined) = serde_json::from_str(text) else {
                continue;
            };
            whole = joined;
        }
        let kind = whole["kind"].as_str().unwrap_or_default().to_owned();
        let body = &whole["body"];
        let gid = whole["workspace"].as_str().map(str::to_owned);
        if kind == "workspace.delete" {
            found.deleted.extend(gid);
            continue;
        }
        if ["operation.erased", "workspace.locate"].contains(&kind.as_str())
            || here.holds(whole["op"].as_str().unwrap_or(id), &body["new"]["gids"])
        {
            continue;
        }
        if let Some(gid) = &gid
            && !names.contains_key(gid)
        {
            let name = elsewhere.entry(gid.clone()).or_insert_with(|| gid.clone());
            if let ("workspace.create" | "workspace.snapshot", Some(named)) =
                (kind.as_str(), body["name"].as_str())
            {
                *name = named.to_owned();
            }
            continue;
        }
        for instruction in instructions_of(&whole) {
            if !here.rows.contains(&instruction.gid) {
                found
                    .instructions
                    .insert(instruction.gid.clone(), instruction);
            }
        }
        let at = whole["written_at"].as_str().unwrap_or_default();
        if kind == "instructions.remove"
            && let Some(gid) = body["instruction"]["gid"].as_str()
            && let Some(removed) = found.instructions.get_mut(gid)
        {
            removed.removed_at = Some(at.to_owned());
            removed.removed_reason = body["reason"].as_str().map(str::to_owned);
        }
        let held = changes.entry(gid).or_default();
        if kind == "workspace.snapshot" || kind == "machine.snapshot" {
            *held = lacked_rows(&here, body, at);
        } else {
            held.push(Change {
                workspace: None,
                kind,
                text: words(body),
                written_at: at.to_owned(),
            });
        }
    }
    for (gid, mut held) in changes {
        // A deleted workspace is in no copy any more.
        if gid.as_ref().is_some_and(|gid| found.deleted.contains(gid)) {
            continue;
        }
        let workspace = gid.and_then(|gid| names.get(&gid).cloned());
        for change in &mut held {
            change.workspace = workspace.clone();
        }
        found.restored.changes.append(&mut held);
    }
    found
        .restored
        .changes
        .sort_by(|a, b| a.written_at.cmp(&b.written_at));
    // Nor is one a person deleted here since, once that delete is sent.
    let deleted_here = strings(
        conn,
        "SELECT workspace FROM sync_outbox WHERE kind = 'workspace.delete'",
    )?;
    elsewhere.retain(|gid, _| !found.deleted.contains(gid) && !deleted_here.contains(gid));
    found.restored.kept_by_others = elsewhere.into_values().collect();
    found.deleted.retain(|gid| names.contains_key(gid));
    found.restored.deleted = found.deleted.iter().map(|gid| names[gid].clone()).collect();
    Ok(found)
}

/// Shares this machine's part with `service` again, written by `writer`,
/// after what the service holds of it, and keeps what `found` says until it's
/// said ([`take_unsaid`]). What waits unsent goes with the share, which holds
/// what it did, except a person's deletes, which stay queued.
pub fn share_again(
    store: &mut crate::Store,
    service: &str,
    writer: Writer,
    mut found: Found,
) -> Result<()> {
    let own = |conn: &Connection| -> Result<Vec<(i64, String, String)>> {
        let mut stmt = conn.prepare(
            "SELECT id, gid, name FROM workspaces WHERE received_at IS NULL ORDER BY name",
        )?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    };
    let ids = |rows: &[(i64, String, String)]| rows.iter().map(|row| row.0).collect::<Vec<_>>();
    // A backup from before this machine connected has instructions to move
    // out of the numbers synced workspaces use, as connecting does.
    let sharing = ids(&own(store.connection())?);
    let backup = if crate::instruction::plan_renumbering(store.connection(), &sharing)?.is_empty() {
        None
    } else {
        Some(store.back_up("renumber")?)
    };
    let machine = writer.this.gid.clone();
    store.set_writer(Some(writer.clone()));
    store.write(|tx| {
        requeue(tx, &machine, &found)?;
        for prefix in [format!("shared:{service}:"), "located:".to_owned()] {
            tx.execute(
                "DELETE FROM sync_state WHERE substr(key, 1, length(?1)) = ?1",
                [prefix],
            )?;
        }
        let now = crate::clock::now();
        let rows = own(tx)?;
        let renumbered = crate::instruction::renumber_for_sync(tx, &ids(&rows))?;
        snapshot::ensure_backed_up(&renumbered, backup.as_deref())?;
        found.restored.renumbered = renumbered;
        for instruction in found.instructions.values() {
            let id = keep_removed(tx, instruction, &now)?;
            if instruction.removed_at.is_none() {
                found.restored.removed_instructions.push(id);
            }
        }
        let shared = |key: String| {
            tx.execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                params![key, now],
            )
        };
        // The machine's first, so a copy holds every instruction before a
        // workspace's share names it in a session's acknowledgements.
        let share = snapshot::share_body(&writer, snapshot::take_machine(tx)?);
        let share = Operation::MachineSnapshot(share);
        outbox::record_with_op(tx, None, share, scope::new_gid())?;
        shared(snapshot::machine_shared_key(service))?;
        for (id, gid, name) in rows {
            shared(format!("shared:{service}:{gid}"))?;
            // The service and the copies hold nothing of it any more.
            if found.deleted.contains(&gid) {
                continue;
            }
            let share = snapshot::snapshot_operation(&writer, snapshot::take(tx, id)?);
            outbox::record_with_op(tx, Some(gid.clone()), share, scope::new_gid())?;
            switch::forget_due(tx, &gid)?;
            found.restored.shared.push(name);
        }
        crate::sync::locate::record_unlocated(tx)?;
        take(tx, TO_COMPARE)?;
        keep_unsaid(tx, std::mem::take(&mut found.restored))
    })
}

/// Drops what waits unsent, except the deletes of workspaces and the erased
/// operations before them that the service hasn't taken yet, which it
/// numbers after what the service holds.
fn requeue(tx: &Connection, machine: &str, found: &Found) -> Result<()> {
    const DELETES: &str = "kind IN ('workspace.delete', 'operation.erased')";
    let kept: Vec<(String, Option<String>, String, String, String)> = {
        let mut stmt = tx.prepare(&format!(
            "SELECT op, workspace, kind, envelope, recorded_at FROM sync_outbox
              WHERE sent_at IS NULL AND machine = ?1 AND {DELETES} ORDER BY machine_seq"
        ))?;
        stmt.query_map([machine], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    tx.execute(
        &format!(
            "DELETE FROM sync_outbox WHERE sent_at IS NULL AND (machine = ?1 OR NOT {DELETES})"
        ),
        [machine],
    )?;
    let mut seq = found.held;
    for (op, workspace, kind, envelope, recorded_at) in kept {
        if found.ops.contains(&op) {
            continue;
        }
        seq += 1;
        let mut envelope: Value = serde_json::from_str(&envelope)?;
        envelope["machine_seq"] = Value::from(seq);
        tx.execute(
            "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![op, machine, seq, workspace, kind, envelope.to_string(), recorded_at],
        )?;
    }
    set(tx, &outbox::count_key(machine), &seq.to_string())
}

/// Keeps the machine-level instruction `lost` here as removed, so the share
/// tells the other machines, which apply it, that it's gone. Its short ID;
/// another when its number was given out again since the restore.
fn keep_removed(tx: &Connection, lost: &Copied, now: &str) -> Result<String> {
    tx.execute(
        "INSERT INTO instructions
             (gid, number, layer, harness, scope_machine, cadence, text, created_at, updated_at,
              removed_at, removed_reason)
         VALUES (?1,
                 CASE WHEN EXISTS (SELECT 1 FROM instructions
                                    WHERE workspace_id IS NULL AND number = ?2)
                      THEN NULL ELSE ?2 END,
                 ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, ?10)",
        params![
            lost.gid,
            lost.number,
            lost.layer,
            lost.harness,
            lost.scope_machine,
            lost.cadence,
            lost.text,
            lost.created_at,
            lost.removed_at.as_deref().unwrap_or(now),
            lost.removed_reason.as_deref().unwrap_or(REMOVED),
        ],
    )?;
    let row = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO instruction_events (instruction_id, kind, old_text, old_cadence, reason, at)
         VALUES (?1, 'removed', ?2, ?3, ?4, ?5)",
        params![row, lost.text, lost.cadence, REMOVED, now],
    )?;
    Ok(tx.query_row(
        "SELECT 'i' || number FROM instructions WHERE id = ?1",
        [row],
        |row| row.get(0),
    )?)
}

fn set(tx: &Connection, key: &str, value: &str) -> Result<()> {
    tx.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    )?;
    Ok(())
}

/// Takes the value kept under `key`, if any.
fn take(tx: &Connection, key: &str) -> Result<Option<String>> {
    Ok(tx
        .query_row(
            "DELETE FROM sync_state WHERE key = ?1 RETURNING value",
            [key],
            |row| row.get(0),
        )
        .optional()?)
}

fn keep_unsaid(tx: &Connection, found: Restored) -> Result<()> {
    if found.is_empty() {
        return Ok(());
    }
    let mut unsaid = match take(tx, UNSAID)? {
        Some(text) => serde_json::from_str(&text)?,
        None => Restored::default(),
    };
    unsaid.add(found);
    unsaid.summarise();
    set(tx, UNSAID, &serde_json::to_string(&unsaid)?)
}

/// Takes what was found and not said yet, for a command to say.
pub fn take_unsaid(store: &mut crate::Store) -> Result<Option<Restored>> {
    let unsaid: bool = store.connection().query_row(
        "SELECT EXISTS (SELECT 1 FROM sync_state WHERE key = ?1)",
        [UNSAID],
        |row| row.get(0),
    )?;
    if !unsaid {
        return Ok(None);
    }
    let text = store.write(|tx| take(tx, UNSAID))?;
    Ok(text.map(|text| serde_json::from_str(&text)).transpose()?)
}

/// Records that what this machine sent under its earlier identities is to be
/// compared ([`Compare::Earlier`]).
pub fn compare_later(tx: &Connection) -> Result<()> {
    set(tx, TO_COMPARE, "1")
}

/// Whether [`compare_later`] still waits.
pub fn to_compare(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sync_state WHERE key = ?1)",
        [TO_COMPARE],
        |row| row.get(0),
    )?)
}

/// Keeps what comparing the earlier identities found until it's said.
pub fn compared(tx: &Connection, found: Found) -> Result<()> {
    take(tx, TO_COMPARE)?;
    keep_unsaid(tx, found.restored)
}
