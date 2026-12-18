//! A later share of a switch of service: a machine's snapshot of a
//! workspace that the service numbered after another machine's share of
//! the same switch, which decided the workspace (sync-service FR-041). It
//! applies as nothing, as before, but what it holds beyond the workspace
//! here becomes an ordinary sync conflict, `sc<N>` after its place in the
//! service's order, which every machine that replays that order raises
//! alike and agents settle: `redo` merges what it holds into the
//! workspace, and `drop` lets it go (the owner's decisions of 2026-12-17,
//! rounds 4 and 5 of #268's review).
//!
//! The share and the workspace are held against each other row by row,
//! each row named by its global ID, or, for a row with none, by what it
//! holds, its references named by the rows they name. What it holds beyond
//! the workspace is:
//!
//! - each row it holds that the workspace lacks;
//! - for an entry both hold that the share changed, as versions of it the
//!   workspace lacks show, each field the share changed since the newest
//!   version both hold, its checklist and links included: one the workspace
//!   didn't change since is the share's to take, and one both changed is a
//!   clash, which a redo leaves as the workspace holds it;
//! - a checkpoint or checkpoint item the share holds settled that the
//!   workspace holds unsettled, which settling records in no history row,
//!   and one both hold settled otherwise, a clash;
//! - the workspace's settings and name, each the share's to take when a
//!   setting or rename row of the share's, which the workspace lacks, names
//!   it, or a clash when one the share lacks names it too;
//! - any other row both hold that a history row of the share's, which the
//!   workspace lacks, names: the share's to take, or a clash when a history
//!   row the share lacks names it too.
//!
//! What an earlier later share of the same workspace holds while its
//! conflict is unsettled isn't the later one's too, so each row sits in one
//! conflict; a row the later share needs that only that one holds refuses
//! its redo until that one is settled. Once that one is settled, the later
//! share judges those rows itself, so a redo of a later share can bring back
//! what a drop of an earlier one let go (round 6 of #268's review, H-2). A
//! row a redo can't add, because it names a row neither the workspace nor
//! the share brings, is left, and the redo names it. A machine a row names
//! is compared by its machine ID, followed through the identities that took
//! over from it. What only this machine keeps, the times a row was applied
//! here, and the workspace's counters aren't compared. An instruction's
//! pending rows aren't either: an acknowledgement deletes them, so one the
//! workspace lacks may have been acknowledged here since.

use crate::error::{Error, ErrorCode, Result};
use crate::sync::operation::{Envelope, Operation, WorkspaceSnapshot};
use crate::sync::snapshot::{
    LOCAL_COLUMNS, TABLES, check, columns_of, has_id, json, references, refused, sql_value,
};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Columns compared without: what only this machine keeps, and the times a
/// row was applied here.
const UNCOMPARED: &[&str] = &["applied_at", "settled_applied_at"];

/// Tables a later share isn't held against.
const NOT_HELD: &[&str] = &["machines", "pending_instructions"];

/// The tables whose rows settling marks settled.
const SETTLED: &[&str] = &["checkpoints", "checkpoint_items"];

/// An entry's fields a version records but no column of its own holds, as
/// the status's group, which follow the status.
const DERIVED: &[&str] = &["status_group", "needs_human"];

/// The tables whose rows are numbered within another row, by the column
/// naming it, and whether the number ends in its machine's slot, as an
/// entry's and a fog item's do.
const NUMBERED: &[(&str, &str, bool)] = &[
    ("entries", "workspace_id", true),
    ("fog_items", "workspace_id", true),
    ("checkpoints", "session_id", false),
    ("checkpoint_items", "checkpoint_id", false),
    ("entry_checklist_items", "entry_id", false),
    ("retros", "session_id", false),
];

/// The entry's field a version records outside its snapshot.
const HUMAN_NOTE: &str = "human_note";

/// What a later share holds beyond the workspace here.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Beyond {
    /// Its rows the workspace lacks.
    pub lacked: Vec<Lacked>,
    /// What it holds differently: what a redo takes, and the clashes a
    /// redo leaves as the workspace holds them.
    pub changed: Vec<Change>,
}

/// A row a later share holds that the workspace lacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Lacked {
    pub table: String,
    /// The row, in words.
    pub what: String,
}

/// Something a later share holds differently from the workspace.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    /// What it's of, as `e2` or a checkpoint item's `c2.1`.
    pub what: String,
    /// The field, or column, that differs.
    pub field: String,
    /// The workspace's value.
    pub here: Value,
    /// The share's value.
    pub share: Value,
    /// Whether the workspace changed it too since, so a redo leaves it.
    pub clash: bool,
}

impl Beyond {
    pub fn is_empty(&self) -> bool {
        self.lacked.is_empty() && self.changed.is_empty()
    }

    /// What it holds, for a conflict's message.
    pub fn message(&self, workspace: &str, machine: &str) -> String {
        let clashes = self.changed.iter().filter(|change| change.clash).count();
        let takes = self.changed.len() - clashes;
        let clashing = if clashes == 0 {
            String::new()
        } else {
            format!(
                ", and {} that clash with a change made here since, which a redo leaves as here",
                plural(clashes, "change")
            )
        };
        format!(
            "{machine}'s share of the workspace '{workspace}' came after another machine's share of the same switch, which decided it, and holds {} the workspace lacks and {} it doesn't hold{clashing}; `orcnotes sync show` lists them; redo it to add them and take its changes, or drop it to let them go",
            plural(self.lacked.len(), "row"),
            plural(takes, "change"),
        )
    }
}

fn plural(count: usize, what: &str) -> String {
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

/// The snapshot `envelope` carries, at this build's schema, when it's a
/// later share of the switch the workspace is held by here; none for one
/// this build can't read, which applies as nothing, as before.
fn later_share(conn: &Connection, envelope: &Envelope) -> Result<Option<WorkspaceSnapshot>> {
    let Operation::WorkspaceSnapshot(body) = &envelope.operation else {
        return Ok(None);
    };
    let Some(gid) = envelope.workspace.as_deref() else {
        return Ok(None);
    };
    if body.args.prior.is_empty() || !of_this_switch(conn, gid, &body.args.prior)? {
        return Ok(None);
    }
    let mut snapshot = body.args.clone();
    if crate::sync::snapshot::migrate(&mut snapshot, envelope.schema).is_err()
        || snapshot.workspace_gid() != Some(gid)
    {
        return Ok(None);
    }
    Ok(Some(snapshot))
}

/// Raises `envelope`, numbered `seq`, as a sync conflict, at `raised_at`,
/// when it's a later share of the switch the workspace is held by here
/// that holds something beyond it ([`beyond`]): `WORKSPACE_SHARED_FIRST`,
/// holding the share, which `redo` merges and `drop` lets go. Whether it
/// raised one.
pub fn raise_if_beyond(
    conn: &Connection,
    envelope: &Envelope,
    seq: i64,
    raised_at: &str,
) -> Result<bool> {
    let Some(snapshot) = later_share(conn, envelope)? else {
        return Ok(false);
    };
    let found = beyond(conn, &snapshot, seq)?;
    if found.is_empty() {
        return Ok(false);
    }
    let Operation::WorkspaceSnapshot(body) = &envelope.operation else {
        return Ok(false);
    };
    let gid = snapshot.workspace_gid().unwrap_or_default();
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

/// What the later share a conflict numbered `number` holds, `envelope`,
/// holds beyond the workspace here now, for `sync show`; none when it isn't
/// one.
pub fn describe(conn: &Connection, envelope: &Envelope, number: i64) -> Result<Option<Beyond>> {
    let Operation::WorkspaceSnapshot(body) = &envelope.operation else {
        return Ok(None);
    };
    let mut snapshot = body.args.clone();
    if crate::sync::snapshot::migrate(&mut snapshot, envelope.schema).is_err() {
        return Ok(None);
    }
    Ok(Some(beyond(conn, &snapshot, number)?))
}

/// What `snapshot`, a later share of a switch numbered `number`, holds
/// beyond the workspace it's of here: nothing when the workspace isn't
/// here.
pub fn beyond(conn: &Connection, snapshot: &WorkspaceSnapshot, number: i64) -> Result<Beyond> {
    let Some(plan) = plan(conn, snapshot, number)? else {
        return Ok(Beyond::default());
    };
    let lacked = plan
        .lacked
        .iter()
        .map(|(table, at)| Lacked {
            table: table.clone(),
            what: plan.theirs.label(table, *at),
        })
        .collect();
    Ok(Beyond {
        lacked,
        changed: plan.changes,
    })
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
        self.value(row, "id").and_then(Value::as_i64)
    }

    fn value(&self, row: usize, column: &str) -> Option<&Value> {
        self.index(column).map(|at| &self.rows[row][at])
    }

    /// The indexes of the rows whose `column` is `id`.
    fn naming(&self, column: &str, id: i64) -> Vec<usize> {
        let Some(at) = self.index(column) else {
            return Vec::new();
        };
        (0..self.rows.len())
            .filter(|row| self.rows[*row][at].as_i64() == Some(id))
            .collect()
    }
}

/// A row named for comparing: its key, and what it holds.
struct Named {
    key: String,
    held: BTreeMap<String, Value>,
}

/// One side's rows, table by table, each named, and the machines they name,
/// by row ID: each one's key, its machine ID followed through the
/// identities that took over from it, and its name.
struct Side {
    rows: BTreeMap<String, Rows>,
    named: BTreeMap<String, Vec<Named>>,
    machines: Machines,
}

/// Machines by row ID: each one's key and name.
type Machines = BTreeMap<i64, (String, String)>;

static EMPTY: Rows = Rows {
    columns: Vec::new(),
    rows: Vec::new(),
};

impl Side {
    fn new(conn: &Connection, rows: BTreeMap<String, Rows>, machines: Machines) -> Result<Side> {
        let named = name_rows(conn, &rows, &machines)?;
        Ok(Side {
            rows,
            named,
            machines,
        })
    }

    /// The name of the machine a row's `value` names, for `sync show`.
    fn machine_name(&self, value: &Value) -> Value {
        match value.as_i64().and_then(|id| self.machines.get(&id)) {
            Some((_, name)) => Value::from(name.clone()),
            None => Value::Null,
        }
    }

    fn rows(&self, table: &str) -> &Rows {
        self.rows.get(table).unwrap_or(&EMPTY)
    }

    fn key(&self, table: &str, at: usize) -> &str {
        &self.named[table][at].key
    }

    /// The row of `table` named `key`, by its index.
    fn find(&self, table: &str, key: &str) -> Option<usize> {
        self.named
            .get(table)?
            .iter()
            .position(|named| named.key == key)
    }

    /// The keys of `table`'s rows.
    fn keys(&self, table: &str) -> BTreeSet<&str> {
        self.named
            .get(table)
            .into_iter()
            .flatten()
            .map(|named| named.key.as_str())
            .collect()
    }

    /// An entry's ID, `e<N>`, by its row ID.
    fn entry_id(&self, id: i64) -> Option<String> {
        let rows = self.rows("entries");
        rows.naming("id", id)
            .first()
            .and_then(|at| rows.value(*at, "number"))
            .and_then(Value::as_i64)
            .map(|number| format!("e{number}"))
    }

    /// A session's name, by its row ID.
    fn session_name(&self, id: i64) -> Option<String> {
        let rows = self.rows("sessions");
        rows.naming("id", id)
            .first()
            .and_then(|at| rows.value(*at, "name"))
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    /// A checkpoint item's ID, `c<N>.<M>`, or a checkpoint's, `c<N>`.
    fn checkpoint_id(&self, table: &str, at: usize) -> String {
        let rows = self.rows(table);
        let number = rows.value(at, "number").and_then(Value::as_i64);
        if table == "checkpoints" {
            return format!("c{}", number.unwrap_or(0));
        }
        let checkpoint = rows
            .value(at, "checkpoint_id")
            .and_then(Value::as_i64)
            .and_then(|id| {
                let checkpoints = self.rows("checkpoints");
                checkpoints
                    .naming("id", id)
                    .first()
                    .and_then(|at| checkpoints.value(*at, "number"))
                    .and_then(Value::as_i64)
            });
        format!("c{}.{}", checkpoint.unwrap_or(0), number.unwrap_or(0))
    }

    /// A row of `table`, in words, for `sync show`.
    fn label(&self, table: &str, at: usize) -> String {
        let rows = self.rows(table);
        let text = |column: &str| {
            rows.value(at, column)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let number = |column: &str| rows.value(at, column).and_then(Value::as_i64);
        // A checkpoint item's session is its checkpoint's (round 6 of
        // #268's review, L-1).
        let session = || {
            let session = match table {
                "checkpoint_items" => number("checkpoint_id").and_then(|id| {
                    let checkpoints = self.rows("checkpoints");
                    checkpoints
                        .naming("id", id)
                        .first()
                        .and_then(|at| checkpoints.value(*at, "session_id"))
                        .and_then(Value::as_i64)
                }),
                _ => number("session_id"),
            };
            session
                .and_then(|id| self.session_name(id))
                .unwrap_or_else(|| "?".to_owned())
        };
        match table {
            "log_lines" => format!("line in {}: {}", session(), text("text")),
            "entries" => format!("e{}: {}", number("number").unwrap_or(0), text("title")),
            "sessions" => format!("session {}", text("name")),
            "fog_items" => format!("f{}: {}", number("number").unwrap_or(0), text("title")),
            "entry_versions" => format!(
                "{} version {}: {}",
                number("entry_id")
                    .and_then(|id| self.entry_id(id))
                    .unwrap_or_else(|| "?".to_owned()),
                number("version").unwrap_or(0),
                text("changed")
            ),
            "entry_checklist_items" => format!(
                "{} checklist item {}: {}",
                number("entry_id")
                    .and_then(|id| self.entry_id(id))
                    .unwrap_or_else(|| "?".to_owned()),
                number("number").unwrap_or(0),
                text("text")
            ),
            "checkpoints" | "checkpoint_items" => {
                format!("{} of {}", self.checkpoint_id(table, at), session())
            }
            _ => table.replace('_', " "),
        }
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

/// The machines here, by row ID, keyed ([`machine_keys`]).
fn machines_here(conn: &Connection) -> Result<Machines> {
    let mut stmt = conn.prepare("SELECT id, gid, name FROM machines")?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, (row.get(1)?, row.get(2)?)))
        })?
        .collect::<rusqlite::Result<Vec<(i64, (String, String))>>>()?;
    machine_keys(conn, rows.into_iter().collect())
}

/// The machines a share holds, by row ID, keyed ([`machine_keys`]).
fn machines_of(conn: &Connection, snapshot: &WorkspaceSnapshot) -> Result<Machines> {
    let mut found = Machines::new();
    if let Some(table) = snapshot
        .tables
        .iter()
        .find(|table| table.table == "machines")
    {
        let at = |column: &str| table.columns.iter().position(|c| c == column);
        for row in &table.rows {
            if let (Some(id), Some(gid)) = (
                at("id").and_then(|at| row[at].as_i64()),
                at("gid").and_then(|at| row[at].as_str()),
            ) {
                let name = at("name")
                    .and_then(|at| row[at].as_str())
                    .unwrap_or(gid)
                    .to_owned();
                found.insert(id, (gid.to_owned(), name));
            }
        }
    }
    machine_keys(conn, found)
}

/// Each machine's key: its machine ID followed through the identities this
/// database records took over from it, so a machine both sides name under
/// two of its identities compares alike (round 6 of #268's review, H-1).
fn machine_keys(conn: &Connection, machines: Machines) -> Result<Machines> {
    let successors: BTreeMap<String, String> = crate::sync::identity::successors(conn)?
        .into_iter()
        .collect();
    Ok(machines
        .into_iter()
        .map(|(id, (gid, name))| {
            let mut at = gid;
            let mut seen = BTreeSet::new();
            while let Some(next) = successors.get(&at) {
                if !seen.insert(at.clone()) {
                    break;
                }
                at = next.clone();
            }
            (id, (format!("m:{at}"), name))
        })
        .collect())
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
    machines: &Machines,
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
                    Some((_, target, _)) if target == "machines" => match row[index].as_i64() {
                        Some(id) => Value::String(
                            machines
                                .get(&id)
                                .map_or_else(|| "?".to_owned(), |(key, _)| key.clone()),
                        ),
                        None => Value::Null,
                    },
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

/// An entry both hold that the share changed.
struct EntryMerge {
    /// Its row in the share, and here.
    theirs: usize,
    ours: usize,
    /// The fields a redo takes from the share.
    take: BTreeSet<String>,
    /// The share's versions of it the workspace lacks, by index, each with
    /// the number it takes here, after the workspace's own.
    versions: BTreeMap<usize, i64>,
}

/// A row both hold whose columns a redo takes from the share.
struct Take {
    table: String,
    theirs: usize,
    ours: usize,
    columns: Vec<String>,
}

/// What a later share holds beyond the workspace, and how a redo merges it.
struct Plan {
    workspace: i64,
    ours: Side,
    theirs: Side,
    /// The share's rows a redo adds, by table and index.
    lacked: Vec<(String, usize)>,
    entries: Vec<EntryMerge>,
    takes: Vec<Take>,
    changes: Vec<Change>,
    /// The rows only an earlier share, unsettled, holds, by table and key,
    /// each with the number of its conflict.
    waiting: BTreeMap<String, BTreeMap<String, i64>>,
}

/// What the shares of the earlier `WORKSPACE_SHARED_FIRST` conflicts of
/// the workspace `workspace` below `number` hold while they're unsettled:
/// each table's keys, each with the number of the first conflict holding
/// it, and each row's key with what it holds. A settled one's are the
/// later share's to judge: a redo added what it could of them, and a drop
/// let them go, which a later share holding them too brings back (round 6
/// of #268's review, H-2).
struct Covered {
    keys: BTreeMap<String, BTreeMap<String, i64>>,
    held: BTreeSet<(String, String, String)>,
}

fn covered(conn: &Connection, workspace: i64, number: i64) -> Result<Covered> {
    let mut stmt = conn.prepare(
        "SELECT number, held_with FROM sync_conflicts
          WHERE workspace_id = ?1 AND code = 'WORKSPACE_SHARED_FIRST'
            AND number < ?2 AND seq >= 0 AND settled_at IS NULL
          ORDER BY number",
    )?;
    let held: Vec<(i64, String)> = stmt
        .query_map(rusqlite::params![workspace, number], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut found = Covered {
        keys: BTreeMap::new(),
        held: BTreeSet::new(),
    };
    for (earlier, text) in held {
        let Ok(held) = serde_json::from_str::<Vec<crate::sync::conflicts::Held>>(&text) else {
            continue;
        };
        let Some(Ok(envelope)) = held.first().map(|held| Envelope::from_json(&held.envelope))
        else {
            continue;
        };
        let Operation::WorkspaceSnapshot(body) = &envelope.operation else {
            continue;
        };
        let mut snapshot = body.args.clone();
        if crate::sync::snapshot::migrate(&mut snapshot, envelope.schema).is_err() {
            continue;
        }
        let side = Side::new(conn, rows_of(&snapshot), machines_of(conn, &snapshot)?)?;
        for (table, named) in &side.named {
            for row in named {
                found
                    .keys
                    .entry(table.clone())
                    .or_default()
                    .entry(row.key.clone())
                    .or_insert(earlier);
                found.held.insert((
                    table.clone(),
                    row.key.clone(),
                    serde_json::to_string(&row.held)?,
                ));
            }
        }
    }
    Ok(found)
}

/// The workspace with global ID `gid`'s row here, if it's here.
fn workspace(conn: &Connection, gid: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
            row.get(0)
        })
        .optional()?)
}

/// One version of an entry: its number, its snapshot, and its human note.
struct Version {
    at: usize,
    number: i64,
    snapshot: Value,
    human_note: Value,
}

fn versions(side: &Side, entry: i64) -> Vec<Version> {
    let rows = side.rows("entry_versions");
    let mut found: Vec<Version> = rows
        .naming("entry_id", entry)
        .into_iter()
        .map(|at| Version {
            at,
            number: rows
                .value(at, "version")
                .and_then(Value::as_i64)
                .unwrap_or(0),
            snapshot: rows
                .value(at, "snapshot")
                .and_then(Value::as_str)
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or(Value::Null),
            human_note: rows.value(at, HUMAN_NOTE).cloned().unwrap_or(Value::Null),
        })
        .collect();
    found.sort_by_key(|version| version.number);
    found
}

impl Version {
    fn field(&self, field: &str) -> Value {
        if field == HUMAN_NOTE {
            return self.human_note.clone();
        }
        self.snapshot.get(field).cloned().unwrap_or(Value::Null)
    }
}

/// Works out what `snapshot`, a later share numbered `number`, holds
/// beyond the workspace here, and how a redo merges it; none when the
/// workspace isn't here.
fn plan(conn: &Connection, snapshot: &WorkspaceSnapshot, number: i64) -> Result<Option<Plan>> {
    let Some(gid) = snapshot.workspace_gid() else {
        return Ok(None);
    };
    let Some(workspace_id) = workspace(conn, gid)? else {
        return Ok(None);
    };
    let ours = Side::new(conn, rows_here(conn, workspace_id)?, machines_here(conn)?)?;
    let theirs = Side::new(conn, rows_of(snapshot), machines_of(conn, snapshot)?)?;
    let covered = covered(conn, workspace_id, number)?;
    // The share's rows the workspace lacks, and no earlier share holds.
    let mut lacked: BTreeSet<(String, usize)> = BTreeSet::new();
    for (table, named) in &theirs.named {
        let mut here: BTreeMap<&str, usize> = BTreeMap::new();
        for row in ours.named.get(table).into_iter().flatten() {
            *here.entry(row.key.as_str()).or_default() += 1;
        }
        let earlier = covered.keys.get(table);
        for (at, row) in named.iter().enumerate() {
            match here.get_mut(row.key.as_str()) {
                Some(count) if *count > 0 => *count -= 1,
                _ if earlier.is_some_and(|keys| keys.contains_key(&row.key)) => {}
                _ => {
                    lacked.insert((table.clone(), at));
                }
            }
        }
    }
    let mut changes = Vec::new();
    let mut entries = Vec::new();
    let mut held_back: BTreeSet<(String, usize)> = BTreeSet::new();
    // Entries both hold that the share changed, field by field against the
    // newest version both hold.
    let their_versions = theirs.keys("entry_versions");
    for (at, row) in theirs
        .named
        .get("entries")
        .into_iter()
        .flatten()
        .enumerate()
    {
        let Some(mine) = ours.find("entries", &row.key) else {
            continue;
        };
        let (Some(their_id), Some(our_id)) =
            (theirs.rows("entries").id(at), ours.rows("entries").id(mine))
        else {
            continue;
        };
        let their_list = versions(&theirs, their_id);
        let new: Vec<&Version> = their_list
            .iter()
            .filter(|version| lacked.contains(&("entry_versions".to_owned(), version.at)))
            .collect();
        if new.is_empty() {
            continue;
        }
        let our_list = versions(&ours, our_id);
        let base = their_list
            .iter()
            .rfind(|version| !lacked.contains(&("entry_versions".to_owned(), version.at)));
        let (Some(their_last), Some(our_last)) = (their_list.last(), our_list.last()) else {
            continue;
        };
        let ours_since = our_list
            .iter()
            .any(|version| !their_versions.contains(ours.key("entry_versions", version.at)));
        let what = format!(
            "e{}",
            ours.rows("entries")
                .value(mine, "number")
                .and_then(Value::as_i64)
                .unwrap_or(0)
        );
        let mut take = BTreeSet::new();
        // Whether the share changed its step or who takes it, and whether
        // that clashes.
        let mut step: Option<bool> = None;
        let fields = crate::version::FIELDS
            .iter()
            .copied()
            .chain([HUMAN_NOTE])
            .filter(|field| !DERIVED.contains(field));
        for field in fields {
            let (share, here) = (their_last.field(field), our_last.field(field));
            if share == here {
                continue;
            }
            let share_changed = base.is_none_or(|base| base.field(field) != share);
            let here_changed = match base {
                Some(base) => base.field(field) != here,
                None => ours_since,
            };
            if !share_changed {
                continue;
            }
            if !here_changed {
                take.insert(field.to_owned());
            }
            if field == "next_step" || field == "next_by" {
                step = Some(step.unwrap_or(true) && here_changed);
            }
            changes.push(Change {
                what: what.clone(),
                field: field.to_owned(),
                here,
                share,
                clash: here_changed,
            });
        }
        // The machine its step runs on, which no version records, comes
        // with the step (round 6 of #268's review, H-1).
        if let Some(clash) = step {
            let runs_on = |side: &Side, at: usize| {
                side.named["entries"][at]
                    .held
                    .get("runs_on")
                    .cloned()
                    .unwrap_or(Value::Null)
            };
            if runs_on(&theirs, at) != runs_on(&ours, mine) {
                let raw = |side: &Side, at: usize| {
                    side.rows("entries")
                        .value(at, "runs_on")
                        .map_or(Value::Null, |value| side.machine_name(value))
                };
                changes.push(Change {
                    what: what.clone(),
                    field: "runs_on".to_owned(),
                    here: raw(&ours, mine),
                    share: raw(&theirs, at),
                    clash,
                });
            }
        }
        let highest = our_list.last().map_or(0, |version| version.number);
        let versions = new
            .iter()
            .enumerate()
            .map(|(index, version)| (version.at, highest + 1 + index as i64))
            .collect();
        // Its checklist and links come with the fields that hold them, and
        // a redo writes them itself.
        let children = [
            ("entry_checklist_items", "entry_id"),
            ("links", "entry_id"),
            ("links", "target_id"),
        ];
        for (table, column) in children {
            for child in theirs.rows(table).naming(column, their_id) {
                held_back.insert((table.to_owned(), child));
            }
        }
        entries.push(EntryMerge {
            theirs: at,
            ours: mine,
            take,
            versions,
        });
    }
    // The rows a history row of the share's, which the workspace lacks,
    // names, and those a history row of the workspace's, which the share
    // lacks, names.
    let named_by = |side: &Side, other: &BTreeSet<(String, usize)>| {
        let mut keys: BTreeSet<String> = BTreeSet::new();
        for table in crate::schema::HISTORY_TABLES {
            if *table == "entry_versions" {
                continue;
            }
            for (at, row) in side.named.get(*table).into_iter().flatten().enumerate() {
                if !other.contains(&((*table).to_owned(), at)) {
                    continue;
                }
                for value in row.held.values() {
                    if let Some(key) = value.as_str().filter(|key| key.starts_with("g:")) {
                        keys.insert(key.to_owned());
                    }
                }
            }
        }
        keys
    };
    let theirs_named = named_by(&theirs, &lacked);
    let ours_only: BTreeSet<(String, usize)> = ours
        .named
        .iter()
        .flat_map(|(table, named)| {
            let keys = theirs.keys(table);
            named
                .iter()
                .enumerate()
                .filter(move |(_, row)| !keys.contains(row.key.as_str()))
                .map(|(at, _)| (table.clone(), at))
                .collect::<Vec<_>>()
        })
        .collect();
    let ours_named = named_by(&ours, &ours_only);
    let mut takes = Vec::new();
    for (table, named) in &theirs.named {
        if table == "entries" || table == "workspaces" {
            continue;
        }
        for (at, row) in named.iter().enumerate() {
            if !row.key.starts_with("g:") {
                continue;
            }
            let Some(mine) = ours.find(table, &row.key) else {
                continue;
            };
            let here = &ours.named[table][mine].held;
            if *here == row.held {
                continue;
            }
            let earlier = (
                table.clone(),
                row.key.clone(),
                serde_json::to_string(&row.held)?,
            );
            if covered.held.contains(&earlier) {
                continue;
            }
            let is_settled = |held: &BTreeMap<String, Value>| {
                held.get("settled_at").is_some_and(|at| !at.is_null())
            };
            let settles = SETTLED.contains(&table.as_str());
            let settled = settles && !is_settled(here) && is_settled(&row.held);
            // Both settled it, otherwise: a clash, which a redo leaves as
            // here and `sync show` keeps listing (round 6 of #268's review,
            // L-4).
            let settled_otherwise = settles && is_settled(here) && is_settled(&row.held);
            let recorded = theirs_named.contains(&row.key);
            if !settled && !settled_otherwise && !recorded {
                continue;
            }
            let clash = settled_otherwise || (!settled && ours_named.contains(&row.key));
            let what = if SETTLED.contains(&table.as_str()) {
                theirs.checkpoint_id(table, at)
            } else {
                theirs.label(table, at)
            };
            let mut columns = Vec::new();
            for (column, value) in &row.held {
                let mine = here.get(column).cloned().unwrap_or(Value::Null);
                if mine == *value {
                    continue;
                }
                changes.push(Change {
                    what: what.clone(),
                    field: column.clone(),
                    here: mine,
                    share: value.clone(),
                    clash,
                });
                columns.push(column.clone());
            }
            if !clash {
                takes.push(Take {
                    table: table.clone(),
                    theirs: at,
                    ours: mine,
                    columns,
                });
            }
        }
    }
    // The workspace's settings and name, each named by a setting or rename
    // row (round 6 of #268's review, M-1).
    let settings_named = |side: &Side, rows: &BTreeSet<(String, usize)>| {
        let mut found = BTreeSet::new();
        for (table, at) in rows {
            match table.as_str() {
                "workspace_setting_events" => {
                    if let Some(setting) = side.named[table][*at]
                        .held
                        .get("setting")
                        .and_then(Value::as_str)
                    {
                        found.insert(setting.to_owned());
                    }
                }
                "workspace_renames" => {
                    found.insert("name".to_owned());
                }
                _ => {}
            }
        }
        found
    };
    let theirs_settings = settings_named(&theirs, &lacked);
    let ours_settings = settings_named(&ours, &ours_only);
    if let (Some(row), Some(mine)) = (
        theirs
            .named
            .get("workspaces")
            .and_then(|named| named.first()),
        ours.named.get("workspaces").and_then(|named| named.first()),
    ) {
        let mut columns = Vec::new();
        for setting in &theirs_settings {
            let (Some(share), Some(here)) = (row.held.get(setting), mine.held.get(setting)) else {
                continue;
            };
            if share == here {
                continue;
            }
            let clash = ours_settings.contains(setting);
            if !clash {
                columns.push(setting.clone());
            }
            changes.push(Change {
                what: "workspace".to_owned(),
                field: setting.clone(),
                here: here.clone(),
                share: share.clone(),
                clash,
            });
        }
        if !columns.is_empty() {
            takes.push(Take {
                table: "workspaces".to_owned(),
                theirs: 0,
                ours: 0,
                columns,
            });
        }
    }
    let lacked = TABLES
        .iter()
        .flat_map(|(table, _)| {
            lacked
                .iter()
                .filter(|(name, _)| name == table)
                .filter(|row| !held_back.contains(*row))
                .cloned()
                .collect::<Vec<_>>()
        })
        .collect();
    Ok(Some(Plan {
        workspace: workspace_id,
        ours,
        theirs,
        lacked,
        entries,
        takes,
        changes,
        waiting: covered.keys,
    }))
}

/// The columns of an entry a field of its version takes.
fn entry_columns(field: &str) -> &'static [&'static str] {
    match field {
        "title" => &["title"],
        "body" => &["body"],
        "workflow" => &["workflow_id", "status_id"],
        "status" => &["status_id"],
        "session" => &["session_id"],
        "parent" => &["parent_id"],
        "deleted" => &["deleted_at"],
        "next_step" => &[
            "next_step",
            "next_step_changed_at",
            "next_step_log_mark",
            "runs_on",
        ],
        "next_by" => &["next_by", "runs_on"],
        "revisit_at" => &["revisit_at"],
        "wake_on" => &["wake_on_id", "wake_on_version"],
        "park_reason" => &["park_reason"],
        "deadline_at" => &["deadline_at"],
        HUMAN_NOTE => &[HUMAN_NOTE],
        _ => &[],
    }
}

/// Merges into the workspace here what `snapshot`, a later share of a
/// switch by `writer`, held in the conflict numbered `number`, holds beyond
/// it ([`beyond`]), as a `redo` of its conflict does: each row it lacks is
/// added, under a new row ID, its references pointed at the rows here; an
/// entry the share changed takes each field only the share changed, its
/// checklist and links included, and the share's versions of it after the
/// workspace's own, then a version of what it holds now; a checkpoint or
/// item the share settled is settled; any other row the share changed takes
/// its values; and the workspace's counters move up to the share's where
/// those are higher. A clash stays as the workspace holds it, the share's
/// value kept in the versions it adds. A row that names a row neither the
/// workspace nor the share brings is left, as is a value naming one, and
/// what it left is returned, in words; one that names a row only an
/// earlier share, still unsettled, holds refuses it, naming that conflict
/// to settle first (round 6 of #268's review, H-2). Anything else that
/// doesn't fit fails it, and the caller rolls back, leaving the conflict.
pub fn merge(
    conn: &Connection,
    snapshot: &WorkspaceSnapshot,
    writer: &crate::sync::scope::Machine,
    number: i64,
) -> Result<Vec<String>> {
    check(conn, snapshot)?;
    let Some(plan) = plan(conn, snapshot, number)? else {
        return Err(refused("its workspace isn't here"));
    };
    let Plan {
        workspace: workspace_id,
        ours,
        theirs,
        lacked,
        entries,
        takes,
        waiting,
        ..
    } = plan;
    conn.pragma_update(None, "defer_foreign_keys", true)?;
    // Each of the share's rows as a row here: the one it names, or the new
    // one it's added as.
    let mut ids: BTreeMap<String, BTreeMap<i64, i64>> = BTreeMap::new();
    let mut adding: BTreeSet<(String, usize)> = lacked.iter().cloned().collect();
    for (table, rows) in &theirs.rows {
        let mut next: Option<i64> = None;
        let Some(named) = theirs.named.get(table) else {
            continue;
        };
        for (at, named) in named.iter().enumerate() {
            let Some(old) = rows.id(at) else {
                continue;
            };
            let new = if adding.contains(&(table.clone(), at)) {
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
                    .and_then(|here| ours.rows(table).id(here))
                {
                    Some(here) => here,
                    None => continue,
                }
            };
            ids.entry(table.clone()).or_default().insert(old, new);
        }
    }
    // A row to add that names a row neither here nor added is left, and so
    // is each that names it in turn; one naming a row only an earlier
    // share, unsettled, holds waits for it.
    let mut left: Vec<String> = Vec::new();
    let mut waits: BTreeMap<i64, String> = BTreeMap::new();
    loop {
        let mut missing = Vec::new();
        for (table, at) in &lacked {
            if !adding.contains(&(table.clone(), *at)) {
                continue;
            }
            let rows = theirs.rows(table);
            for (column, target, _) in references(conn, table)? {
                if target == "machines" {
                    continue;
                }
                let Some(old) = rows
                    .index(&column)
                    .and_then(|index| rows.rows[*at][index].as_i64())
                else {
                    continue;
                };
                if ids.get(&target).is_some_and(|map| map.contains_key(&old)) {
                    continue;
                }
                let named = theirs.rows(&target).naming("id", old).first().copied();
                if let Some(earlier) = named.and_then(|named| {
                    waiting
                        .get(&target)
                        .and_then(|keys| keys.get(theirs.key(&target, named)))
                }) {
                    waits.entry(*earlier).or_insert_with(|| {
                        format!(
                            "{} needs {}",
                            theirs.label(table, *at),
                            named.map_or_else(
                                || target.replace('_', " "),
                                |named| theirs.label(&target, named)
                            )
                        )
                    });
                }
                missing.push((table.clone(), *at));
                break;
            }
        }
        if missing.is_empty() {
            break;
        }
        for (table, at) in missing {
            adding.remove(&(table.clone(), at));
            if let (Some(map), Some(old)) = (ids.get_mut(&table), theirs.rows(&table).id(at)) {
                map.remove(&old);
            }
            left.push(theirs.label(&table, at));
        }
    }
    if let Some((earlier, what)) = waits.first_key_value() {
        return Err(refused(format!(
            "its {what}, which only the share sc{earlier} holds, and sc{earlier} is still unsettled: settle sc{earlier} first, then redo this one again"
        )));
    }
    let lacked: Vec<(String, usize)> = lacked
        .into_iter()
        .filter(|row| adding.contains(row))
        .collect();
    let left = std::cell::RefCell::new(left);
    // The version a parked entry waits past, renumbered with the versions
    // of the entry it waits on (round 6 of #268's review, L-3).
    let mut renumbered_of: BTreeMap<(i64, i64), i64> = BTreeMap::new();
    for merge in &entries {
        let Some(entry) = theirs.rows("entries").id(merge.theirs) else {
            continue;
        };
        for (at, new) in &merge.versions {
            if let Some(old) = theirs
                .rows("entry_versions")
                .value(*at, "version")
                .and_then(Value::as_i64)
            {
                renumbered_of.insert((entry, old), *new);
            }
        }
    }
    let wake_on_version = |table: &str, at: usize, value: &Value| -> Value {
        let rows = theirs.rows(table);
        let trigger = match table {
            "entries" => rows.value(at, "wake_on_id").and_then(Value::as_i64),
            "entry_versions" => rows
                .value(at, "snapshot")
                .and_then(Value::as_str)
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .and_then(|snapshot| {
                    snapshot
                        .get("wake_on")
                        .and_then(Value::as_str)
                        .and_then(|id| id.strip_prefix('e'))
                        .and_then(|number| number.parse::<i64>().ok())
                })
                .and_then(|number| {
                    let entries = theirs.rows("entries");
                    entries
                        .naming("number", number)
                        .first()
                        .and_then(|at| entries.id(*at))
                }),
            _ => None,
        };
        match (trigger, value.as_i64()) {
            (Some(trigger), Some(old)) => renumbered_of
                .get(&(trigger, old))
                .map_or_else(|| value.clone(), |new| Value::from(*new)),
            _ => value.clone(),
        }
    };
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
    // A value of the share's as it reads here; none for a reference to a
    // row neither here nor added.
    let here = |table: &str,
                column: &str,
                value: &Value,
                refs: &[(String, String, bool)]|
     -> Option<rusqlite::types::Value> {
        let Some((_, target, _)) = refs.iter().find(|(from, _, _)| from == column) else {
            return Some(sql_value(value));
        };
        let Some(old) = value.as_i64() else {
            if table == "sessions" && column == "machine_id" {
                return Some(rusqlite::types::Value::Integer(writer_row));
            }
            return Some(rusqlite::types::Value::Null);
        };
        let mapped = if target == "machines" {
            machines.get(&old).copied()
        } else {
            ids.get(target).and_then(|map| map.get(&old)).copied()
        };
        mapped.map(rusqlite::types::Value::Integer)
    };
    // A taken checklist or link field replaces the entry's rows of it: the
    // ones only the workspace holds go first.
    for merge in &entries {
        let (Some(their_id), Some(our_id)) = (
            theirs.rows("entries").id(merge.theirs),
            ours.rows("entries").id(merge.ours),
        ) else {
            continue;
        };
        if merge.take.contains("checklist") {
            let keep = theirs
                .rows("entry_checklist_items")
                .naming("entry_id", their_id)
                .into_iter()
                .map(|at| theirs.key("entry_checklist_items", at).to_owned())
                .collect::<BTreeSet<_>>();
            for at in ours
                .rows("entry_checklist_items")
                .naming("entry_id", our_id)
            {
                if !keep.contains(ours.key("entry_checklist_items", at))
                    && let Some(id) = ours.rows("entry_checklist_items").id(at)
                {
                    conn.execute("DELETE FROM entry_checklist_items WHERE id = ?1", [id])?;
                }
            }
        }
        if merge.take.contains("blocked_by") {
            conn.execute(
                "DELETE FROM links WHERE entry_id = ?1 AND kind = 'blocked_by'",
                [our_id],
            )?;
        }
        if merge.take.contains("related_to") {
            conn.execute(
                "DELETE FROM links WHERE kind = 'related_to' AND (entry_id = ?1 OR target_id = ?1)",
                [our_id],
            )?;
        }
    }
    // The share's version numbers of the entries it changed, after the
    // workspace's own.
    let renumbered: BTreeMap<usize, i64> = entries
        .iter()
        .flat_map(|merge| merge.versions.iter().map(|(at, number)| (*at, *number)))
        .collect();
    // Inserts one of the share's rows here, all its columns but the local
    // ones, and `version` as `version` says when it's given.
    let insert = |table: &str, at: usize, version: Option<i64>| -> Result<()> {
        let rows = theirs.rows(table);
        let refs = references(conn, table)?;
        let own = columns_of(conn, table)?;
        let row = &rows.rows[at];
        let mut columns = Vec::new();
        let mut values = Vec::new();
        for (index, column) in rows.columns.iter().enumerate() {
            if !own.contains(column) || LOCAL_COLUMNS.contains(&column.as_str()) {
                continue;
            }
            let value = if column == "id" {
                match row[index]
                    .as_i64()
                    .and_then(|old| ids.get(table).and_then(|map| map.get(&old)))
                {
                    Some(new) => rusqlite::types::Value::Integer(*new),
                    None => continue,
                }
            } else if column == "version"
                && let Some(version) = version
            {
                rusqlite::types::Value::Integer(version)
            } else if column == "wake_on_version" {
                sql_value(&wake_on_version(table, at, &row[index]))
            } else {
                match here(table, column, &row[index], &refs) {
                    Some(value) => value,
                    // A row naming one that isn't here, as a link to an
                    // entry the redo left, is left too.
                    None => {
                        left.borrow_mut().push(theirs.label(table, at));
                        return Ok(());
                    }
                }
            };
            columns.push(format!("\"{column}\""));
            values.push(value);
        }
        // A number the workspace gave another row since, as both sides
        // opening a checkpoint in one session, takes the next free one, as
        // a new row would (round 5 of #268's review).
        if let Some((_, within, slotted)) = NUMBERED.iter().find(|(name, _, _)| *name == table) {
            let at = |name: &str| columns.iter().position(|c| *c == format!("\"{name}\""));
            if let (Some(number_at), Some(within_at)) = (at("number"), at(within)) {
                let taken: bool = conn.query_row(
                    &format!(
                        "SELECT EXISTS (SELECT 1 FROM \"{table}\" WHERE \"{within}\" = ?1 AND number = ?2)"
                    ),
                    rusqlite::params![values[within_at], values[number_at]],
                    |found| found.get(0),
                )?;
                if taken {
                    let highest: i64 = conn.query_row(
                        &format!(
                            "SELECT IFNULL(MAX(number), 0) FROM \"{table}\" WHERE \"{within}\" = ?1"
                        ),
                        [&values[within_at]],
                        |found| found.get(0),
                    )?;
                    let slot = match &values[number_at] {
                        rusqlite::types::Value::Integer(number) if *slotted => {
                            u8::try_from(number.rem_euclid(10))
                                .ok()
                                .filter(|slot| *slot > 0)
                        }
                        _ => None,
                    };
                    values[number_at] = rusqlite::types::Value::Integer(
                        crate::sync::scope::number_after(highest, slot)?,
                    );
                }
            }
        }
        let marks = vec!["?"; values.len()].join(", ");
        let or = if table == "links" { " OR IGNORE" } else { "" };
        conn.execute(
            &format!(
                "INSERT{or} INTO \"{table}\" ({}) VALUES ({marks})",
                columns.join(", ")
            ),
            rusqlite::params_from_iter(values.iter()),
        )
        .map_err(|error| match error {
            // Any other clash names the row, never the database's words.
            rusqlite::Error::SqliteFailure(failure, _)
                if failure.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                refused(format!(
                    "its {} clashes with a row the workspace here holds",
                    theirs.label(table, at)
                ))
            }
            error => error.into(),
        })?;
        // A history row keeps the operation and machine that wrote it,
        // which the insert's trigger replaced with the settle's.
        if crate::schema::HISTORY_TABLES.contains(&table)
            && let Some(new) = rows
                .id(at)
                .and_then(|old| ids.get(table).and_then(|map| map.get(&old)))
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
        Ok(())
    };
    for (table, at) in &lacked {
        let version = (table == "entry_versions")
            .then(|| renumbered.get(at).copied())
            .flatten();
        insert(table, *at, version)?;
    }
    // Takes the share's values of `columns` for the row `mine` of `table`.
    let update = |table: &str, theirs_at: usize, id: i64, columns: &[String]| -> Result<()> {
        let rows = theirs.rows(table);
        let refs = references(conn, table)?;
        let own = columns_of(conn, table)?;
        // One statement, so a row's checks hold the columns together, as a
        // settled item's outcome and time.
        let mut sets = Vec::new();
        let mut values = vec![rusqlite::types::Value::Integer(id)];
        for column in columns {
            if !own.contains(column) {
                continue;
            }
            let Some(value) = rows.value(theirs_at, column) else {
                continue;
            };
            let value = if column == "wake_on_version" {
                Some(sql_value(&wake_on_version(table, theirs_at, value)))
            } else {
                here(table, column, value, &refs)
            };
            let Some(value) = value else {
                // A value naming a row that isn't here stays as here.
                left.borrow_mut().push(format!(
                    "{} {column}",
                    if table == "workspaces" {
                        "workspace".to_owned()
                    } else {
                        theirs.label(table, theirs_at)
                    }
                ));
                continue;
            };
            values.push(value);
            sets.push(format!("\"{column}\" = ?{}", values.len()));
        }
        if sets.is_empty() {
            return Ok(());
        }
        conn.execute(
            &format!("UPDATE \"{table}\" SET {} WHERE id = ?1", sets.join(", ")),
            rusqlite::params_from_iter(values.iter()),
        )?;
        Ok(())
    };
    for take in &takes {
        if let Some(id) = ours.rows(&take.table).id(take.ours) {
            update(&take.table, take.theirs, id, &take.columns)?;
        }
    }
    for merge in &entries {
        let (Some(their_id), Some(our_id)) = (
            theirs.rows("entries").id(merge.theirs),
            ours.rows("entries").id(merge.ours),
        ) else {
            continue;
        };
        let columns: Vec<String> = merge
            .take
            .iter()
            .flat_map(|field| {
                entry_columns(field)
                    .iter()
                    .map(|column| (*column).to_owned())
            })
            .collect::<BTreeSet<String>>()
            .into_iter()
            .collect();
        update("entries", merge.theirs, our_id, &columns)?;
        if merge.take.contains("checklist") {
            let items = theirs.rows("entry_checklist_items");
            for at in items.naming("entry_id", their_id) {
                let key = theirs.key("entry_checklist_items", at);
                match ours.find("entry_checklist_items", key) {
                    Some(mine) => {
                        if let Some(id) = ours.rows("entry_checklist_items").id(mine) {
                            let columns: Vec<String> = theirs.named["entry_checklist_items"][at]
                                .held
                                .keys()
                                .cloned()
                                .collect();
                            update("entry_checklist_items", at, id, &columns)?;
                        }
                    }
                    None => insert("entry_checklist_items", at, None)?,
                }
            }
        }
        let links = theirs.rows("links");
        let mut linked: BTreeSet<usize> = BTreeSet::new();
        if merge.take.contains("blocked_by") {
            linked.extend(
                links
                    .naming("entry_id", their_id)
                    .into_iter()
                    .filter(|at| links.value(*at, "kind") == Some(&Value::from("blocked_by"))),
            );
        }
        if merge.take.contains("related_to") {
            linked.extend(
                links
                    .naming("entry_id", their_id)
                    .into_iter()
                    .chain(links.naming("target_id", their_id))
                    .filter(|at| links.value(*at, "kind") == Some(&Value::from("related_to"))),
            );
        }
        for at in linked {
            insert("links", at, None)?;
        }
        // The entry's number of versions, and a version of what it holds
        // now, when the merge left it other than the share's last.
        conn.execute(
            "UPDATE entries SET version = (
                 SELECT MAX(version) FROM entry_versions WHERE entry_id = ?1)
              WHERE id = ?1",
            [our_id],
        )?;
        let session: i64 = conn.query_row(
            "SELECT session_id FROM entries WHERE id = ?1",
            [our_id],
            |row| row.get(0),
        )?;
        crate::version::write_version(conn, our_id, session)?;
        // What it took changed it now, at the settle's time, and restarts
        // its staleness clock as the share's own change of it did, so
        // neither goes back (round 6 of #268's review, L-2).
        if !merge.take.is_empty() {
            let checked = theirs
                .rows("entries")
                .value(merge.theirs, "checked_at")
                .cloned()
                .unwrap_or(Value::Null);
            conn.execute(
                "UPDATE entries SET updated_at = MAX(updated_at, ?2),
                        checked_at = CASE WHEN ?3 IS NOT NULL AND (checked_at IS NULL OR ?3 > checked_at)
                                          THEN ?3 ELSE checked_at END
                  WHERE id = ?1",
                rusqlite::params![our_id, crate::clock::now(), sql_value(&checked)],
            )?;
        }
    }
    // The workspace's counters stay past every number it holds now.
    let rows = theirs.rows("workspaces");
    if let Some(row) = rows.rows.first() {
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
    Ok(left.into_inner())
}
