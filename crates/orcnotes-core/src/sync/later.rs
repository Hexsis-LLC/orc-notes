//! A later share of a switch of service: a machine's snapshot of a
//! workspace that the service numbered after another machine's share of
//! the same switch, which decided the workspace (sync-service FR-041). It
//! applies as nothing, as before, but what it holds that the workspace
//! here lacks, or holds differently by a change it records, becomes an
//! ordinary sync conflict, `sc<N>` after its place in the service's order,
//! which every machine that replays that order raises alike and agents
//! settle: `redo` merges what it holds into the workspace, and `drop`
//! lets it go (the owner's decision of 2026-12-17, round 4 of #268's
//! review, N2).
//!
//! The share and the workspace are held against each other row by row,
//! each row named by its global ID, or, for a row with none, by what it
//! holds, its references named by the rows they name. A row the share
//! holds that the workspace lacks is the share's. A row both hold counts
//! only when the share also holds a history row naming it that the
//! workspace lacks: the change is the share's, as a status move's version
//! shows, and not one made here since the first share, which the later
//! share, made before it, can't hold. What only this machine keeps, the
//! times a row was applied here, the machines a row names, and the
//! workspace's counters aren't compared. An instruction's pending rows
//! aren't either: an acknowledgement deletes them, so one the workspace
//! lacks may have been acknowledged here since.

use crate::error::{Error, ErrorCode, Result};
use crate::sync::operation::{Envelope, Operation, WorkspaceSnapshot};
use crate::sync::snapshot::{
    LOCAL_COLUMNS, TABLES, check, columns_of, has_id, json, references, refused, sql_value,
};
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Columns compared without: what only this machine keeps, and the times a
/// row was applied here.
const UNCOMPARED: &[&str] = &["applied_at", "settled_applied_at"];

/// Tables a later share isn't held against.
const NOT_HELD: &[&str] = &["machines", "pending_instructions"];

/// What a later share holds beyond the workspace here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Beyond {
    /// Its rows the workspace lacks.
    pub rows: i64,
    /// Its rows the workspace holds differently, by a change it records.
    pub changed: i64,
}

impl Beyond {
    pub fn is_empty(&self) -> bool {
        self.rows == 0 && self.changed == 0
    }

    /// What it holds, for a conflict's message.
    pub fn message(&self, workspace: &str, machine: &str) -> String {
        format!(
            "{machine}'s share of the workspace '{workspace}' came after another machine's share of the same switch, which decided it, and holds {} the workspace lacks and {} it holds differently; redo it to add them, or drop it to let them go",
            plural(self.rows, "row"),
            plural(self.changed, "row"),
        )
    }
}

fn plural(count: i64, what: &str) -> String {
    if count == 1 {
        format!("1 {what}")
    } else {
        format!("{count} {what}s")
    }
}

/// Whether a share naming the switches `prior` is a later share of the
/// switch the workspace with global ID `gid` is held by here: one made from
/// the same state as the share that decided it, whose `prior` ended in the
/// same switch ([`crate::sync::switch`]). A share of an earlier switch,
/// numbered before on a service machines return to, isn't.
pub fn of_this_switch(conn: &Connection, gid: &str, prior: &[String]) -> Result<bool> {
    let held = crate::sync::switch::held(conn, gid)?;
    let from = held.len().checked_sub(2).map(|at| held[at].as_str());
    Ok(match (prior.last(), from) {
        (Some(last), Some(from)) => last == from,
        (None, None) => true,
        _ => false,
    })
}

/// Raises `envelope`, numbered `seq`, as a sync conflict, at `raised_at`,
/// when it's a later share of the switch the workspace is held by here
/// that holds something beyond it ([`beyond`]): `WORKSPACE_SHARED_FIRST`,
/// holding the share, which `redo` merges and `drop` lets go. Whether it
/// raised one; a share this build can't read raises none, and applies as
/// nothing, as before.
pub fn raise_if_beyond(
    conn: &Connection,
    envelope: &Envelope,
    seq: i64,
    raised_at: &str,
) -> Result<bool> {
    let Operation::WorkspaceSnapshot(body) = &envelope.operation else {
        return Ok(false);
    };
    let Some(gid) = envelope.workspace.as_deref() else {
        return Ok(false);
    };
    if body.args.prior.is_empty() || !of_this_switch(conn, gid, &body.args.prior)? {
        return Ok(false);
    }
    let mut snapshot = body.args.clone();
    if crate::sync::snapshot::migrate(&mut snapshot, envelope.schema).is_err()
        || snapshot.workspace_gid() != Some(gid)
    {
        return Ok(false);
    }
    let found = beyond(conn, &snapshot)?;
    if found.is_empty() {
        return Ok(false);
    }
    let name: String =
        conn.query_row("SELECT name FROM workspaces WHERE gid = ?1", [gid], |row| {
            row.get(0)
        })?;
    let error = Error::new(
        ErrorCode::WorkspaceSharedFirst,
        found.message(&name, &body.writer.name),
    );
    crate::sync::conflicts::raise(conn, envelope, Some(seq), &error, raised_at)?;
    Ok(true)
}

/// One table's rows, as columns and values.
struct Rows {
    columns: Vec<String>,
    rows: Vec<Vec<Value>>,
}

impl Rows {
    fn index(&self, column: &str) -> Option<usize> {
        self.columns.iter().position(|c| c == column)
    }

    fn id(&self, row: usize) -> Option<i64> {
        self.index("id").and_then(|at| self.rows[row][at].as_i64())
    }
}

/// A row named for comparing: its key, and what it holds.
struct Named {
    key: String,
    held: BTreeMap<String, Value>,
}

/// One side's rows, table by table, each named.
struct Side {
    rows: BTreeMap<String, Rows>,
    named: BTreeMap<String, Vec<Named>>,
}

impl Side {
    fn new(conn: &Connection, rows: BTreeMap<String, Rows>) -> Result<Side> {
        let named = name_rows(conn, &rows)?;
        Ok(Side { rows, named })
    }

    /// The row of `table` named `key`, by its index.
    fn find(&self, table: &str, key: &str) -> Option<usize> {
        self.named
            .get(table)?
            .iter()
            .position(|named| named.key == key)
    }
}

/// The workspace `workspace`'s rows here, table by table.
fn rows_here(conn: &Connection, workspace: i64) -> Result<BTreeMap<String, Rows>> {
    let mut tables = BTreeMap::new();
    for (name, select) in TABLES {
        if NOT_HELD.contains(name) {
            continue;
        }
        let mut stmt = conn.prepare(select)?;
        let columns: Vec<String> = stmt.column_names().map(str::to_owned).collect();
        let count = columns.len();
        let rows = stmt
            .query_map([workspace], |row| {
                (0..count)
                    .map(|at| row.get_ref(at).map(json))
                    .collect::<rusqlite::Result<Vec<Value>>>()
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        tables.insert((*name).to_owned(), Rows { columns, rows });
    }
    Ok(tables)
}

/// The share's rows, table by table.
fn rows_of(snapshot: &WorkspaceSnapshot) -> BTreeMap<String, Rows> {
    snapshot
        .tables
        .iter()
        .filter(|table| !NOT_HELD.contains(&table.table.as_str()))
        .map(|table| {
            (
                table.table.clone(),
                Rows {
                    columns: table.columns.clone(),
                    rows: table.rows.clone(),
                },
            )
        })
        .collect()
}

/// Whether `column` of a row is a counter, which numbering advances.
fn counter(column: &str) -> bool {
    column == "instruction_floor" || (column.starts_with("next_") && column.ends_with("_number"))
}

/// Names each row of `tables`: by its global ID, or by what it holds, its
/// references named by the rows they name, in the order the tables apply,
/// so a row with no global ID is named after the rows it names.
fn name_rows(
    conn: &Connection,
    tables: &BTreeMap<String, Rows>,
) -> Result<BTreeMap<String, Vec<Named>>> {
    let mut keys: BTreeMap<String, BTreeMap<i64, String>> = BTreeMap::new();
    for (name, rows) in tables {
        if let Some(gid) = rows.index("gid") {
            let map = keys.entry(name.clone()).or_default();
            for (at, row) in rows.rows.iter().enumerate() {
                if let (Some(id), Some(key)) = (rows.id(at), row[gid].as_str()) {
                    map.insert(id, format!("g:{key}"));
                }
            }
        }
    }
    let mut named = BTreeMap::new();
    for (name, _) in TABLES {
        let Some(rows) = tables.get(*name) else {
            continue;
        };
        let refs = references(conn, name)?;
        let gid = rows.index("gid");
        let mut out = Vec::new();
        for (at, row) in rows.rows.iter().enumerate() {
            let mut held = BTreeMap::new();
            for (index, column) in rows.columns.iter().enumerate() {
                if column == "id"
                    || LOCAL_COLUMNS.contains(&column.as_str())
                    || UNCOMPARED.contains(&column.as_str())
                    || counter(column)
                {
                    continue;
                }
                let value = match refs.iter().find(|(from, _, _)| from == column) {
                    Some((_, target, _)) if target == "machines" => continue,
                    Some((_, target, _)) => match row[index].as_i64() {
                        Some(id) => Value::String(
                            keys.get(target)
                                .and_then(|map| map.get(&id))
                                .cloned()
                                .unwrap_or_else(|| "?".to_owned()),
                        ),
                        None => Value::Null,
                    },
                    None => row[index].clone(),
                };
                held.insert(column.clone(), value);
            }
            let key = match gid.and_then(|gid| row[gid].as_str()) {
                Some(gid) => format!("g:{gid}"),
                None => format!("c:{}", serde_json::to_string(&held)?),
            };
            if gid.is_none()
                && let Some(id) = rows.id(at)
            {
                keys.entry((*name).to_owned())
                    .or_default()
                    .insert(id, key.clone());
            }
            out.push(Named { key, held });
        }
        named.insert((*name).to_owned(), out);
    }
    Ok(named)
}

/// What the share holds beyond the workspace: its rows the workspace
/// lacks, and those it holds differently by a change it records, each by
/// table and index.
struct Found {
    lacked: Vec<(String, usize)>,
    changed: Vec<(String, usize, usize)>,
}

fn find(ours: &Side, theirs: &Side) -> Found {
    let mut lacked = Vec::new();
    for (table, named) in &theirs.named {
        let mut here: BTreeMap<&str, usize> = BTreeMap::new();
        for row in ours.named.get(table).into_iter().flatten() {
            *here.entry(row.key.as_str()).or_default() += 1;
        }
        for (at, row) in named.iter().enumerate() {
            match here.get_mut(row.key.as_str()) {
                Some(count) if *count > 0 => *count -= 1,
                _ => lacked.push((table.clone(), at)),
            }
        }
    }
    // The rows a history row of the share's, which the workspace lacks,
    // names: those the share changed.
    let mut recorded: BTreeSet<String> = BTreeSet::new();
    for (table, at) in &lacked {
        if crate::schema::HISTORY_TABLES.contains(&table.as_str()) {
            for value in theirs.named[table][*at].held.values() {
                if let Some(key) = value.as_str().filter(|key| key.starts_with("g:")) {
                    recorded.insert(key.to_owned());
                }
            }
        }
    }
    let mut changed = Vec::new();
    for (table, named) in &theirs.named {
        for (at, row) in named.iter().enumerate() {
            if !row.key.starts_with("g:") || !recorded.contains(&row.key) {
                continue;
            }
            if let Some(here) = ours.find(table, &row.key)
                && ours.named[table][here].held != row.held
            {
                changed.push((table.clone(), at, here));
            }
        }
    }
    Found { lacked, changed }
}

/// The workspace with global ID `gid`'s row here, if it's here.
fn workspace(conn: &Connection, gid: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
            row.get(0)
        })
        .optional()?)
}

/// What `snapshot`, a later share of a switch, holds beyond the workspace
/// it's of here: nothing when the workspace isn't here.
pub fn beyond(conn: &Connection, snapshot: &WorkspaceSnapshot) -> Result<Beyond> {
    let Some(gid) = snapshot.workspace_gid() else {
        return Ok(Beyond::default());
    };
    let Some(id) = workspace(conn, gid)? else {
        return Ok(Beyond::default());
    };
    let ours = Side::new(conn, rows_here(conn, id)?)?;
    let theirs = Side::new(conn, rows_of(snapshot))?;
    let found = find(&ours, &theirs);
    Ok(Beyond {
        rows: found.lacked.len() as i64,
        changed: found.changed.len() as i64,
    })
}

/// Merges into the workspace here what `snapshot`, a later share of a
/// switch by `writer`, holds beyond it ([`beyond`]), as a `redo` of its
/// conflict does: each row it lacks is added, under a new row ID, its
/// references to rows the workspace holds pointed at those; each row it
/// holds differently takes the share's values; and the workspace's counters
/// move up to the share's where those are higher. A session naming no
/// machine ran on the share's machine. Anything that doesn't fit, as an
/// entry number another entry took here, fails it, and the caller rolls
/// back, leaving the conflict.
pub fn merge(
    conn: &Connection,
    snapshot: &WorkspaceSnapshot,
    writer: &crate::sync::scope::Machine,
) -> Result<()> {
    check(conn, snapshot)?;
    let gid = snapshot
        .workspace_gid()
        .ok_or_else(|| refused("its workspace has no global ID"))?;
    let Some(workspace_id) = workspace(conn, gid)? else {
        return Err(refused("its workspace isn't here"));
    };
    let ours = Side::new(conn, rows_here(conn, workspace_id)?)?;
    let theirs = Side::new(conn, rows_of(snapshot))?;
    let found = find(&ours, &theirs);
    conn.pragma_update(None, "defer_foreign_keys", true)?;
    // Each of the share's rows as a row here: the one it names, or the new
    // one it's added as.
    let mut ids: BTreeMap<String, BTreeMap<i64, i64>> = BTreeMap::new();
    let lacked: BTreeSet<(String, usize)> = found.lacked.iter().cloned().collect();
    for (table, rows) in &theirs.rows {
        let mut next: Option<i64> = None;
        let Some(named) = theirs.named.get(table) else {
            continue;
        };
        for (at, named) in named.iter().enumerate() {
            let Some(old) = rows.id(at) else {
                continue;
            };
            let new = if lacked.contains(&(table.clone(), at)) {
                if next.is_none() && has_id(conn, table)? {
                    next = Some(conn.query_row(
                        &format!("SELECT IFNULL(MAX(id), 0) FROM \"{table}\""),
                        [],
                        |row| row.get(0),
                    )?);
                }
                let Some(highest) = next.as_mut() else {
                    continue;
                };
                *highest += 1;
                *highest
            } else {
                match ours
                    .find(table, &named.key)
                    .and_then(|here| ours.rows[table].id(here))
                {
                    Some(here) => here,
                    None => continue,
                }
            };
            ids.entry(table.clone()).or_default().insert(old, new);
        }
    }
    // The machines the share's rows name, by global ID.
    let mut machines: BTreeMap<i64, i64> = BTreeMap::new();
    if let Some(table) = snapshot
        .tables
        .iter()
        .find(|table| table.table == "machines")
    {
        let at = |column: &str| table.columns.iter().position(|c| c == column);
        for row in &table.rows {
            let (Some(old), Some(gid)) = (
                at("id").and_then(|at| row[at].as_i64()),
                at("gid").and_then(|at| row[at].as_str()),
            ) else {
                continue;
            };
            let here: Option<i64> = conn
                .query_row("SELECT id FROM machines WHERE gid = ?1", [gid], |found| {
                    found.get(0)
                })
                .optional()?;
            let here = match here {
                Some(here) => here,
                None => crate::machine::remember(
                    conn,
                    &crate::sync::scope::Machine {
                        gid: gid.to_owned(),
                        name: at("name")
                            .and_then(|at| row[at].as_str())
                            .unwrap_or(gid)
                            .to_owned(),
                        slot: at("slot")
                            .and_then(|at| row[at].as_i64())
                            .and_then(|slot| u8::try_from(slot).ok())
                            .unwrap_or(0),
                    },
                )?,
            };
            machines.insert(old, here);
        }
    }
    let writer_row = crate::machine::remember(conn, writer)?;
    // A value of the share's as it reads here.
    let here = |table: &str, column: &str, value: &Value, refs: &[(String, String, bool)]| {
        let Some((_, target, nullable)) = refs.iter().find(|(from, _, _)| from == column) else {
            return Ok(sql_value(value));
        };
        let Some(old) = value.as_i64() else {
            if table == "sessions" && column == "machine_id" {
                return Ok(rusqlite::types::Value::Integer(writer_row));
            }
            return Ok(rusqlite::types::Value::Null);
        };
        let mapped = if target == "machines" {
            machines.get(&old).copied()
        } else {
            ids.get(target).and_then(|map| map.get(&old)).copied()
        };
        match mapped {
            Some(new) => Ok(rusqlite::types::Value::Integer(new)),
            None if *nullable => Ok(rusqlite::types::Value::Null),
            None => Err(refused(format!(
                "'{table}.{column}' names a row the workspace here doesn't hold"
            ))),
        }
    };
    for (name, _) in TABLES {
        let Some(rows) = theirs.rows.get(*name) else {
            continue;
        };
        let refs = references(conn, name)?;
        let own = columns_of(conn, name)?;
        for (table, at) in found.lacked.iter().filter(|(table, _)| table == name) {
            let row = &rows.rows[*at];
            let mut columns = Vec::new();
            let mut values = Vec::new();
            for (index, column) in rows.columns.iter().enumerate() {
                if !own.contains(column) || LOCAL_COLUMNS.contains(&column.as_str()) {
                    continue;
                }
                let value = if column == "id" {
                    match row[index]
                        .as_i64()
                        .and_then(|old| ids[table.as_str()].get(&old))
                    {
                        Some(new) => rusqlite::types::Value::Integer(*new),
                        None => continue,
                    }
                } else {
                    here(table, column, &row[index], &refs)?
                };
                columns.push(format!("\"{column}\""));
                values.push(value);
            }
            let marks = vec!["?"; values.len()].join(", ");
            conn.execute(
                &format!(
                    "INSERT INTO \"{table}\" ({}) VALUES ({marks})",
                    columns.join(", ")
                ),
                rusqlite::params_from_iter(values.iter()),
            )?;
            // A history row keeps the operation and machine that wrote it,
            // which the insert's trigger replaced with the settle's.
            if crate::schema::HISTORY_TABLES.contains(&table.as_str())
                && let Some(new) = rows.id(*at).and_then(|old| ids[table.as_str()].get(&old))
            {
                let value = |column: &str| {
                    rows.index(column)
                        .map(|index| sql_value(&row[index]))
                        .unwrap_or(rusqlite::types::Value::Null)
                };
                conn.execute(
                    &format!("UPDATE \"{table}\" SET op = ?2, written_on = ?3 WHERE id = ?1"),
                    rusqlite::params![new, value("op"), value("written_on")],
                )?;
            }
        }
        for (table, at, mine) in found.changed.iter().filter(|(table, _, _)| table == name) {
            let row = &rows.rows[*at];
            let Some(id) = ours.rows[table.as_str()].id(*mine) else {
                continue;
            };
            let theirs_held = &theirs.named[table.as_str()][*at].held;
            let ours_held = &ours.named[table.as_str()][*mine].held;
            for (index, column) in rows.columns.iter().enumerate() {
                if theirs_held.get(column) == ours_held.get(column)
                    || !theirs_held.contains_key(column)
                    || !own.contains(column)
                {
                    continue;
                }
                let value = here(table, column, &row[index], &refs)?;
                conn.execute(
                    &format!("UPDATE \"{table}\" SET \"{column}\" = ?2 WHERE id = ?1"),
                    rusqlite::params![id, value],
                )?;
            }
        }
    }
    // The workspace's counters stay past every number it holds now.
    if let Some(rows) = theirs.rows.get("workspaces")
        && let Some(row) = rows.rows.first()
    {
        for (index, column) in rows.columns.iter().enumerate() {
            if counter(column)
                && let Some(value) = row[index].as_i64()
            {
                conn.execute(
                    &format!(
                        "UPDATE workspaces SET \"{column}\" = MAX(\"{column}\", ?2) WHERE id = ?1"
                    ),
                    rusqlite::params![workspace_id, value],
                )?;
            }
        }
    }
    Ok(())
}
