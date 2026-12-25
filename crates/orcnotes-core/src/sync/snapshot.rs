//! A workspace's snapshot (owner decision of 2026-12-01, "Share all on
//! connect"): connecting a machine records, once, every row of each
//! workspace it already has, so the operations that follow have a starting
//! point on the owner's other machines.
//!
//! A snapshot copies the workspace's rows table by table with their history,
//! and the machines its sessions and entries name. A reference to a row
//! outside it becomes null where the row can do without it, and a row that
//! can't is left out: a pending instruction or acknowledgement of a global or
//! harness instruction, which apply only on their machine (rule 5), and a
//! retro's link to one (ADR 0019). Those instructions, and the machine's
//! global friction policies, go in its own share instead ([`take_machine`]),
//! which other machines keep read-only, labelled ([`keep_machine_share`]). A
//! log mark names the nearest earlier log line of the workspace. Applying a
//! snapshot gives each row its own number plus the receiving table's highest,
//! so a database that has none of them gets the writer's numbers, and keeps
//! every global ID, short ID, and the history's operation and machine.

use crate::error::{Error, ErrorCode, Result};
use crate::sync::operation::{MachineSnapshot, SnapshotTable, WorkspaceSnapshot};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension, params_from_iter};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Each table a snapshot carries, in the order it applies, with the rows of
/// workspace `?1` it selects.
pub(crate) const TABLES: &[(&str, &str)] = &[
    (
        "machines",
        "SELECT * FROM machines WHERE id IN (
             SELECT machine_id FROM sessions WHERE workspace_id = ?1
             UNION SELECT runs_on FROM entries WHERE workspace_id = ?1)",
    ),
    ("workspaces", "SELECT * FROM workspaces WHERE id = ?1"),
    ("workflows", "SELECT * FROM workflows WHERE workspace_id = ?1"),
    (
        "statuses",
        "SELECT * FROM statuses WHERE workflow_id IN (SELECT id FROM workflows WHERE workspace_id = ?1)",
    ),
    (
        "transitions",
        "SELECT * FROM transitions WHERE workflow_id IN (SELECT id FROM workflows WHERE workspace_id = ?1)",
    ),
    ("sessions", "SELECT * FROM sessions WHERE workspace_id = ?1"),
    ("workflow_changes", "SELECT * FROM workflow_changes WHERE workspace_id = ?1"),
    ("instructions", "SELECT * FROM instructions WHERE workspace_id = ?1"),
    (
        "log_lines",
        "SELECT * FROM log_lines WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
    ),
    ("entries", "SELECT * FROM entries WHERE workspace_id = ?1"),
    (
        "links",
        "SELECT * FROM links WHERE entry_id IN (SELECT id FROM entries WHERE workspace_id = ?1)",
    ),
    (
        "entry_versions",
        "SELECT * FROM entry_versions WHERE entry_id IN (SELECT id FROM entries WHERE workspace_id = ?1)",
    ),
    (
        "entry_checklist_items",
        "SELECT * FROM entry_checklist_items WHERE entry_id IN (SELECT id FROM entries WHERE workspace_id = ?1)",
    ),
    ("fog_items", "SELECT * FROM fog_items WHERE workspace_id = ?1"),
    (
        "fog_events",
        "SELECT * FROM fog_events WHERE fog_id IN (SELECT id FROM fog_items WHERE workspace_id = ?1)",
    ),
    (
        "log_line_entries",
        "SELECT * FROM log_line_entries WHERE log_line_id IN (
             SELECT l.id FROM log_lines l JOIN sessions s ON s.id = l.session_id WHERE s.workspace_id = ?1)",
    ),
    (
        "log_line_follow_ups",
        "SELECT * FROM log_line_follow_ups WHERE log_line_id IN (
             SELECT l.id FROM log_lines l JOIN sessions s ON s.id = l.session_id WHERE s.workspace_id = ?1)",
    ),
    (
        "instruction_events",
        "SELECT * FROM instruction_events WHERE instruction_id IN (
             SELECT id FROM instructions WHERE workspace_id = ?1)",
    ),
    (
        "pending_instructions",
        "SELECT * FROM pending_instructions WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
    ),
    (
        "instruction_acks",
        "SELECT * FROM instruction_acks WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
    ),
    (
        "session_events",
        "SELECT * FROM session_events WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
    ),
    (
        "workspace_setting_events",
        "SELECT * FROM workspace_setting_events WHERE workspace_id = ?1",
    ),
    (
        "workspace_renames",
        "SELECT * FROM workspace_renames WHERE workspace_id = ?1",
    ),
    (
        "checkpoints",
        "SELECT * FROM checkpoints WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
    ),
    (
        "checkpoint_items",
        "SELECT * FROM checkpoint_items WHERE checkpoint_id IN (
             SELECT c.id FROM checkpoints c JOIN sessions s ON s.id = c.session_id WHERE s.workspace_id = ?1)",
    ),
    (
        "retros",
        "SELECT * FROM retros WHERE session_id IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
    ),
    (
        "retro_links",
        "SELECT * FROM retro_links WHERE retro_id IN (
             SELECT r.id FROM retros r JOIN sessions s ON s.id = r.session_id WHERE s.workspace_id = ?1)",
    ),
    ("friction_keys", "SELECT * FROM friction_keys WHERE workspace_id = ?1"),
    (
        "friction_occurrences",
        "SELECT * FROM friction_occurrences WHERE key_id IN (SELECT id FROM friction_keys WHERE workspace_id = ?1)",
    ),
    (
        "friction_settlements",
        "SELECT * FROM friction_settlements WHERE key_id IN (SELECT id FROM friction_keys WHERE workspace_id = ?1)",
    ),
    ("friction_policies", "SELECT * FROM friction_policies WHERE workspace_id = ?1"),
    (
        "friction_policy_events",
        "SELECT * FROM friction_policy_events WHERE workspace_id = ?1",
    ),
];

/// The columns that only the machine that holds a row keeps.
pub(crate) const LOCAL_COLUMNS: &[&str] = &["repo_root", "received_at"];

/// The columns that mark a place in the log, which name the nearest earlier
/// log line of the workspace when theirs isn't one.
const LOG_MARKS: &[(&str, &str)] = &[
    ("entries", "next_step_log_mark"),
    ("checkpoints", "opened_log_mark"),
];

/// The references that a row can't do without though their column may be
/// null, since a check ties each to another column of its row: a link's kind
/// says what it links to.
const NEEDED: &[(&str, &str)] = &[
    ("checkpoint_items", "entry_id"),
    ("checkpoint_items", "fog_id"),
    ("checkpoint_items", "log_line_id"),
    ("entry_checklist_items", "settled_session_id"),
    ("retro_links", "entry_id"),
    ("retro_links", "instruction_id"),
];

/// A table's references: column, the table it names, and whether the
/// column may be null.
pub(crate) fn references(conn: &Connection, table: &str) -> Result<Vec<(String, String, bool)>> {
    let notnull: BTreeMap<String, bool> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT name, \"notnull\" FROM pragma_table_info('{table}')"
        ))?;
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT \"from\", \"table\" FROM pragma_foreign_key_list('{table}')"
    ))?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    rows.map(|row| {
        let (column, target) = row?;
        let nullable = !notnull.get(&column).copied().unwrap_or(false);
        Ok((column, target, nullable))
    })
    .collect()
}

/// Whether a table numbers its rows with an `id` column.
pub(crate) fn has_id(conn: &Connection, table: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            &format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = 'id' AND pk = 1"),
            [],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

pub(crate) fn json(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(n) => Value::from(n),
        ValueRef::Real(f) => Value::from(f),
        ValueRef::Text(text) => Value::String(String::from_utf8_lossy(text).into_owned()),
        ValueRef::Blob(_) => Value::Null,
    }
}

/// Every row of workspace `workspace` that a snapshot carries.
pub fn take(conn: &Connection, workspace: i64) -> Result<WorkspaceSnapshot> {
    let tables = take_tables(conn, TABLES, Some(workspace))?;
    let (name, remote_url): (String, Option<String>) = conn.query_row(
        "SELECT name, remote_url FROM workspaces WHERE id = ?1",
        [workspace],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(WorkspaceSnapshot {
        name,
        remote_url,
        tables,
        linked: false,
        prior: Vec::new(),
        conflicts: Vec::new(),
        ops: Vec::new(),
        left: None,
    })
}

/// [`take`] of the workspace with global ID `gid`.
pub(crate) fn take_by_gid(conn: &Connection, gid: &str) -> Result<WorkspaceSnapshot> {
    let id = conn.query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
        row.get(0)
    })?;
    take(conn, id)
}

/// The rows each of `selects` picks, with `param` as its `?1` when given. A
/// reference to a row outside them becomes null where the row can do without
/// it, a row that can't is left out, and a log mark names the nearest earlier
/// log line among them.
fn take_tables(
    conn: &Connection,
    selects: &[(&str, &str)],
    param: Option<i64>,
) -> Result<Vec<SnapshotTable>> {
    let mut tables: Vec<SnapshotTable> = Vec::new();
    let mut ids: BTreeMap<String, BTreeSet<i64>> = BTreeMap::new();
    for (table, select) in selects {
        let mut stmt = conn.prepare(&format!("{select} ORDER BY rowid"))?;
        let columns: Vec<String> = stmt
            .column_names()
            .map(str::to_owned)
            .filter(|column| !LOCAL_COLUMNS.contains(&column.as_str()))
            .collect();
        let rows: Vec<Vec<Value>> = stmt
            .query_map(params_from_iter(param), |row| {
                Ok(columns
                    .iter()
                    .map(|column| row.get_ref(column.as_str()).map(json))
                    .collect::<rusqlite::Result<Vec<_>>>())
            })?
            .map(|row| row?)
            .collect::<rusqlite::Result<_>>()?;
        let refs = references(conn, table)?;
        let id_index = columns.iter().position(|c| c == "id");
        // A table's own rows count as in the snapshot for references to it,
        // such as an entry's parent.
        if let Some(index) = id_index {
            ids.insert(
                (*table).to_owned(),
                rows.iter().filter_map(|row| row[index].as_i64()).collect(),
            );
        }
        let log_lines = ids.get("log_lines").cloned().unwrap_or_default();
        let mut kept = Vec::new();
        'rows: for mut row in rows {
            for (column, target, nullable) in &refs {
                let Some(index) = columns.iter().position(|c| c == column) else {
                    continue;
                };
                let Some(value) = row[index].as_i64() else {
                    continue;
                };
                if ids.get(target).is_some_and(|set| set.contains(&value)) {
                    continue;
                }
                if LOG_MARKS.contains(&(*table, column.as_str())) {
                    row[index] = log_lines
                        .range(..=value)
                        .next_back()
                        .map_or(Value::Null, |line| Value::from(*line));
                } else if *nullable && !NEEDED.contains(&(*table, column.as_str())) {
                    row[index] = Value::Null;
                } else {
                    continue 'rows;
                }
            }
            kept.push(row);
        }
        if let Some(index) = id_index {
            ids.insert(
                (*table).to_owned(),
                kept.iter().filter_map(|row| row[index].as_i64()).collect(),
            );
        }
        tables.push(SnapshotTable {
            table: (*table).to_owned(),
            columns,
            rows: kept,
        });
    }
    Ok(tables)
}

/// The tables a machine's share carries, and the rows each selects: its
/// global and harness instructions, with their history, and its global
/// friction policies, with theirs.
const MACHINE_TABLES: &[(&str, &str)] = &[
    // Only this machine's own: another machine's, kept here from its copy
    // (sync-service phase 5), it shares itself.
    (
        "instructions",
        "SELECT * FROM instructions WHERE workspace_id IS NULL AND owner_machine IS NULL",
    ),
    (
        "instruction_events",
        "SELECT * FROM instruction_events WHERE instruction_id IN (
             SELECT id FROM instructions WHERE workspace_id IS NULL AND owner_machine IS NULL)",
    ),
    (
        "friction_policies",
        "SELECT * FROM friction_policies WHERE scope = 'global'",
    ),
    (
        "friction_policy_events",
        "SELECT * FROM friction_policy_events WHERE scope = 'global'",
    ),
    // Its own registered harnesses, so a machine that connects after they
    // were registered, or rebuilds its copy, gets them (ADR 0026).
    (
        "harnesses",
        "SELECT * FROM harnesses WHERE owner_machine IS NULL",
    ),
];

/// This machine's own global, harness, and machine instructions and global
/// friction policies, with their history: what its share carries. The other
/// machines keep its instructions and apply them as each one's scope says
/// (sync-service phase 5, FR-033); its friction policies apply only on this
/// machine (decision 4 of "Build sync to the approved plan").
pub fn take_machine(conn: &Connection) -> Result<MachineSnapshot> {
    Ok(MachineSnapshot {
        tables: take_tables(conn, MACHINE_TABLES, None)?,
    })
}

/// What a machine's share shows: its global and harness instructions, by
/// short ID, and its global friction policies, as `<kind>: <mode>`, `all`
/// for the policy of every kind.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MachineShare {
    pub instructions: Vec<String>,
    pub friction_policies: Vec<String>,
}

impl MachineShare {
    pub fn is_empty(&self) -> bool {
        self.instructions.is_empty() && self.friction_policies.is_empty()
    }
}

/// What this machine's share would show, with its instructions numbered as
/// `renumbered` moves them.
fn machine_share(
    conn: &Connection,
    renumbered: &[crate::instruction::Renumbered],
) -> Result<MachineShare> {
    let instructions: Vec<String> = {
        let mut stmt = conn.prepare(
            "SELECT 'i' || number FROM instructions
              WHERE workspace_id IS NULL AND removed_at IS NULL ORDER BY number",
        )?;
        stmt.query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut instructions: Vec<String> = instructions
        .into_iter()
        .map(|id| {
            renumbered
                .iter()
                .find(|moved| moved.from == id)
                .map_or(id, |moved| moved.to.clone())
        })
        .collect();
    instructions.sort_by_key(|id| id[1..].parse::<i64>().unwrap_or_default());
    let friction_policies: Vec<String> = {
        let mut stmt = conn.prepare(
            "SELECT IFNULL(kind, 'all') || ': ' || mode FROM friction_policies
              WHERE scope = 'global' ORDER BY IFNULL(kind, '')",
        )?;
        stmt.query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    Ok(MachineShare {
        instructions,
        friction_policies,
    })
}

/// The key under which this machine records sharing its own global and
/// harness instructions and policies with `service`.
fn machine_shared_key(service: &str) -> String {
    format!("shared:{service}:machine")
}

/// Keeps another machine's share, read-only, labelled with its machine,
/// never applied here: its instructions and policies apply only on it. A
/// later share from the same machine replaces it.
pub fn keep_machine_share(conn: &Connection, machine: &str, share: &MachineSnapshot) -> Result<()> {
    for table in &share.tables {
        if !MACHINE_TABLES.iter().any(|(name, _)| *name == table.table) {
            return Err(refused(format!(
                "a machine's share names the table '{}'",
                table.table
            )));
        }
        if table
            .rows
            .iter()
            .any(|row| row.len() != table.columns.len())
        {
            return Err(refused(format!(
                "a row of '{}' doesn't match its columns",
                table.table
            )));
        }
    }
    conn.execute(
        "INSERT INTO received_machine_shares (machine, received_at, tables) VALUES (?1, ?2, ?3)
         ON CONFLICT(machine) DO UPDATE SET received_at = excluded.received_at,
                                            tables = excluded.tables",
        rusqlite::params![
            machine,
            crate::sync::scope::applied_at().unwrap_or_else(crate::clock::now),
            serde_json::to_string(&share.tables)?
        ],
    )?;
    Ok(())
}

pub(crate) fn sql_value(value: &Value) -> rusqlite::types::Value {
    match value {
        Value::Null => rusqlite::types::Value::Null,
        Value::Bool(b) => rusqlite::types::Value::Integer(i64::from(*b)),
        Value::Number(n) => match n.as_i64() {
            Some(n) => rusqlite::types::Value::Integer(n),
            None => rusqlite::types::Value::Real(n.as_f64().unwrap_or_default()),
        },
        Value::String(text) => rusqlite::types::Value::Text(text.clone()),
        other => rusqlite::types::Value::Text(other.to_string()),
    }
}

pub(crate) fn refused(why: impl Into<String>) -> Error {
    Error::new(
        ErrorCode::Storage,
        format!("a snapshot was refused: {}", why.into()),
    )
}

/// The columns the receiving table has, from its own schema.
pub(crate) fn columns_of(conn: &Connection, table: &str) -> Result<BTreeSet<String>> {
    let mut stmt = conn.prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))?;
    Ok(stmt
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

/// Checks a snapshot before anything is written: it names only the tables a
/// snapshot carries, each once; every column is one the receiving table has
/// and no machine-local one, each once; every row has a value per column;
/// every table that numbers its rows gives each a positive `id`; every
/// reference names a row of the snapshot itself; it holds exactly one
/// workspace, which every row with a workspace names; and its instructions
/// are all workspace instructions. So a snapshot can only add its own
/// workspace's rows, never touch one this machine has.
pub(crate) fn check(conn: &Connection, snapshot: &WorkspaceSnapshot) -> Result<()> {
    let mut seen = BTreeSet::new();
    for table in &snapshot.tables {
        if !TABLES.iter().any(|(name, _)| *name == table.table) {
            return Err(refused(format!("it names the table '{}'", table.table)));
        }
        if !seen.insert(table.table.as_str()) {
            return Err(refused(format!("it names '{}' twice", table.table)));
        }
    }
    let workspaces = snapshot
        .tables
        .iter()
        .find(|table| table.table == "workspaces")
        .ok_or_else(|| refused("it holds no workspace"))?;
    if workspaces.rows.len() != 1 {
        return Err(refused("it doesn't hold exactly one workspace"));
    }
    // Each table's ids, for checking references, gathered first, since an
    // entry may name a later entry as its parent.
    let mut ids: BTreeMap<&str, BTreeSet<i64>> = BTreeMap::new();
    for table in &snapshot.tables {
        let own = columns_of(conn, &table.table)?;
        let mut named = BTreeSet::new();
        for column in &table.columns {
            if !own.contains(column) || LOCAL_COLUMNS.contains(&column.as_str()) {
                return Err(refused(format!(
                    "'{}' has no column '{column}' it may set",
                    table.table
                )));
            }
            if !named.insert(column.as_str()) {
                return Err(refused(format!("'{}' names '{column}' twice", table.table)));
            }
        }
        if table
            .rows
            .iter()
            .any(|row| row.len() != table.columns.len())
        {
            return Err(refused(format!(
                "a row of '{}' doesn't match its columns",
                table.table
            )));
        }
        if has_id(conn, &table.table)? {
            let index = table
                .columns
                .iter()
                .position(|column| column == "id")
                .ok_or_else(|| refused(format!("'{}' gives no ids", table.table)))?;
            let mut set = BTreeSet::new();
            for row in &table.rows {
                match row[index].as_i64() {
                    Some(id) if id > 0 && set.insert(id) => {}
                    _ => {
                        return Err(refused(format!(
                            "'{}' has an id that isn't a positive number of its own",
                            table.table
                        )));
                    }
                }
            }
            ids.insert(table.table.as_str(), set);
        }
    }
    let workspace = ids
        .get("workspaces")
        .and_then(|set| set.first().copied())
        .ok_or_else(|| refused("its workspace has no id"))?;
    for table in &snapshot.tables {
        for (column, target, _) in references(conn, &table.table)? {
            let Some(index) = table.columns.iter().position(|c| *c == column) else {
                continue;
            };
            for row in &table.rows {
                let value = &row[index];
                if value.is_null() {
                    // A row of a workspace's table always names it.
                    if column == "workspace_id" {
                        return Err(refused(format!(
                            "a row of '{}' names no workspace",
                            table.table
                        )));
                    }
                    continue;
                }
                let inside = value.as_i64().is_some_and(|id| {
                    ids.get(target.as_str())
                        .is_some_and(|set| set.contains(&id))
                });
                if !inside {
                    return Err(refused(format!(
                        "'{}.{column}' names a row outside the snapshot",
                        table.table
                    )));
                }
            }
        }
        if let Some(index) = table.columns.iter().position(|c| c == "workspace_id")
            && table
                .rows
                .iter()
                .any(|row| row[index].as_i64() != Some(workspace))
        {
            return Err(refused(format!(
                "a row of '{}' names another workspace",
                table.table
            )));
        }
        if table.table == "machines" {
            // Only the machines its sessions and entries name, as `take`
            // selects them, so a snapshot can't add a machine of its own.
            let named = |table: &str, column: &str| -> BTreeSet<i64> {
                snapshot
                    .tables
                    .iter()
                    .find(|t| t.table == table)
                    .and_then(|t| {
                        let index = t.columns.iter().position(|c| c == column)?;
                        Some(
                            t.rows
                                .iter()
                                .filter_map(|row| row[index].as_i64())
                                .collect(),
                        )
                    })
                    .unwrap_or_default()
            };
            let mut used = named("sessions", "machine_id");
            used.extend(named("entries", "runs_on"));
            let unused = ids
                .get("machines")
                .is_some_and(|machines| machines.iter().any(|id| !used.contains(id)));
            if unused {
                return Err(refused(
                    "it holds a machine none of its sessions or entries names",
                ));
            }
        }
        // Short-ID numbers and the counters past them stay below the
        // ceiling, so numbering after them never overflows.
        for (index, column) in table.columns.iter().enumerate() {
            let lowest = match column.as_str() {
                "number" => 1,
                "instruction_floor" => 0,
                _ if column.starts_with("next_") && column.ends_with("_number") => 1,
                _ => continue,
            };
            let fits = |value: &Value| {
                value.is_null()
                    || value
                        .as_i64()
                        .is_some_and(|n| (lowest..=crate::sync::scope::NUMBER_CEILING).contains(&n))
            };
            if !table.rows.iter().all(|row| fits(&row[index])) {
                return Err(refused(format!(
                    "'{}.{column}' holds a number out of range",
                    table.table
                )));
            }
        }
        // A table `take` selects by its workspace must say which, or a row
        // could land outside it, as a global friction policy would.
        let by_workspace = TABLES.iter().any(|(name, select)| {
            *name == table.table
                && *select == format!("SELECT * FROM {name} WHERE workspace_id = ?1")
        });
        if by_workspace && !table.columns.iter().any(|c| c == "workspace_id") {
            return Err(refused(format!(
                "'{}' doesn't say which workspace its rows are in",
                table.table
            )));
        }
        if table.table == "friction_policies" || table.table == "friction_policy_events" {
            let scope = table.columns.iter().position(|c| c == "scope");
            let workspace_scope = |row: &Vec<Value>| {
                scope.is_some_and(|index| row[index].as_str() == Some("workspace"))
            };
            if !table.rows.iter().all(workspace_scope) {
                return Err(refused(format!(
                    "'{}' holds a policy that isn't the workspace's",
                    table.table
                )));
            }
        }
        if table.table == "instructions" {
            let layer = table.columns.iter().position(|c| c == "layer");
            let workspace_layer = |row: &Vec<Value>| {
                layer.is_some_and(|index| row[index].as_str() == Some("workspace"))
            };
            if !table.rows.iter().all(workspace_layer) {
                return Err(refused("it holds an instruction that isn't a workspace's"));
            }
        }
    }
    Ok(())
}

/// A snapshot's id moved up past this database's highest, refusing one that
/// would overflow.
fn shift(old: i64, offset: i64) -> Result<i64> {
    old.checked_add(offset)
        .ok_or_else(|| refused("it has an id too large to move past this database's"))
}

/// Applies a workspace's snapshot in `tx`: a workspace this machine already
/// has, by global ID, is left as it is. A snapshot that [`check`] refuses
/// writes nothing.
pub fn apply(conn: &Connection, snapshot: &WorkspaceSnapshot) -> Result<()> {
    check(conn, snapshot)?;
    let table = |name: &str| snapshot.tables.iter().find(|table| table.table == name);
    let workspace_gid = snapshot
        .workspace_gid()
        .map(str::to_owned)
        .ok_or_else(|| refused("its workspace has no global ID"))?;
    let have: bool = conn
        .query_row(
            "SELECT 1 FROM workspaces WHERE gid = ?1",
            [&workspace_gid],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if have {
        return Ok(());
    }
    conn.pragma_update(None, "defer_foreign_keys", true)?;
    // Each table's rows move up past the rows this database has; a machine
    // it already knows keeps its own row.
    let mut offsets: BTreeMap<String, i64> = BTreeMap::new();
    for (name, _) in TABLES {
        if has_id(conn, name)? {
            let highest: i64 = conn.query_row(
                &format!("SELECT IFNULL(MAX(id), 0) FROM {name}"),
                [],
                |row| row.get(0),
            )?;
            offsets.insert((*name).to_owned(), highest);
        }
    }
    let mut machines: BTreeMap<i64, i64> = BTreeMap::new();
    for (name, _) in TABLES {
        let Some(rows) = table(name) else {
            continue;
        };
        let refs = references(conn, name)?;
        let id_index = rows.columns.iter().position(|c| c == "id");
        for row in &rows.rows {
            let mut values: Vec<rusqlite::types::Value> = row.iter().map(sql_value).collect();
            if *name == "machines" {
                let gid_index = rows.columns.iter().position(|c| c == "gid");
                let gid = gid_index.and_then(|index| row[index].as_str());
                let existing: Option<i64> = conn
                    .query_row("SELECT id FROM machines WHERE gid = ?1", [gid], |r| {
                        r.get(0)
                    })
                    .optional()?;
                let old = id_index
                    .and_then(|index| row[index].as_i64())
                    .unwrap_or_default();
                if let Some(existing) = existing {
                    machines.insert(old, existing);
                    continue;
                }
                machines.insert(old, shift(old, offsets["machines"])?);
            }
            if let Some(index) = id_index
                && let Some(old) = row[index].as_i64()
            {
                values[index] = rusqlite::types::Value::Integer(shift(old, offsets[*name])?);
            }
            for (column, target, _) in &refs {
                let Some(index) = rows.columns.iter().position(|c| c == column) else {
                    continue;
                };
                let Some(old) = row[index].as_i64() else {
                    continue;
                };
                // `check` found every reference inside the snapshot.
                let new = if target == "machines" {
                    *machines
                        .get(&old)
                        .ok_or_else(|| refused("it names a machine it doesn't hold"))?
                } else {
                    shift(old, offsets.get(target).copied().unwrap_or_default())?
                };
                values[index] = rusqlite::types::Value::Integer(new);
            }
            // The columns `check` matched against this table's own.
            let columns = rows
                .columns
                .iter()
                .map(|c| format!("\"{c}\""))
                .collect::<Vec<_>>()
                .join(", ");
            let marks = vec!["?"; rows.columns.len()].join(", ");
            conn.execute(
                &format!("INSERT INTO {name} ({columns}) VALUES ({marks})"),
                params_from_iter(values.iter()),
            )?;
            // A history row keeps the operation and machine that wrote it,
            // which the insert's trigger replaced with the snapshot's.
            if crate::schema::HISTORY_TABLES.contains(name)
                && let Some(index) = id_index
                && let Some(old) = row[index].as_i64()
            {
                let column = |column: &str| {
                    rows.columns
                        .iter()
                        .position(|c| c == column)
                        .map(|index| sql_value(&row[index]))
                        .unwrap_or(rusqlite::types::Value::Null)
                };
                conn.execute(
                    &format!("UPDATE {name} SET op = ?2, written_on = ?3 WHERE id = ?1"),
                    rusqlite::params![
                        shift(old, offsets[*name])?,
                        column("op"),
                        column("written_on")
                    ],
                )?;
            }
        }
    }
    // A pending friction item's occurrence mark moves up with the rows it
    // marks a place among, and no higher than the last of them: its machine
    // may have counted rows of workspaces this database doesn't hold.
    conn.execute(
        "UPDATE checkpoint_items
            SET details = json_set(details, '$.occurrence_mark',
                    MIN(json_extract(details, '$.occurrence_mark') + ?2,
                        (SELECT IFNULL(MAX(id), 0) FROM friction_occurrences)))
          WHERE id > ?1 AND kind = 'friction' AND outcome IS NULL AND json_valid(details)
            AND json_extract(details, '$.occurrence_mark') IS NOT NULL",
        rusqlite::params![offsets["checkpoint_items"], offsets["friction_occurrences"]],
    )?;
    // This machine received the workspace; its checkout here links to it.
    conn.execute(
        "UPDATE workspaces SET received_at = ?2 WHERE gid = ?1",
        rusqlite::params![workspace_gid, crate::sync::scope::applied_at()],
    )?;
    keep_conflicts(conn, &workspace_gid, snapshot)?;
    Ok(())
}

/// Removes a workspace this database received from another machine, by its
/// global ID, with every row a snapshot of it carries, so a newer snapshot of
/// it can replace it: in a read-only copy of another machine, a snapshot of a
/// workspace the copy holds means that machine connected afresh (issue #84).
/// A workspace this machine made itself is refused, and nothing is removed.
pub fn remove_received(conn: &Connection, gid: &str) -> Result<()> {
    let found: Option<(i64, Option<String>)> = conn
        .query_row(
            "SELECT id, received_at FROM workspaces WHERE gid = ?1",
            [gid],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let workspace = match found {
        Some((id, Some(_))) => id,
        Some((_, None)) => {
            return Err(refused(
                "it would remove a workspace this machine made, not one it received",
            ));
        }
        None => return Ok(()),
    };
    remove_rows(conn, workspace, Conflicts::Remove)
}

/// What [`remove_rows`] does with the workspace's sync conflicts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Conflicts {
    Remove,
    /// Keeps those from an earlier sync service (`seq` below zero), which
    /// a replacement keeps listed (the owner's "Settle first"), and those
    /// settled on this one, which no share carries (round 14 of #268's
    /// review, M-A).
    KeepEarlierServiceAndSettled,
}

/// Removes every row of the workspace `workspace` that a snapshot carries,
/// and the bookkeeping rows that name it, which no snapshot carries. Global
/// rows that name its sessions stay, without the session (issue #309).
fn remove_rows(conn: &Connection, workspace: i64, conflicts: Conflicts) -> Result<()> {
    conn.pragma_update(None, "defer_foreign_keys", true)?;
    crate::deletion::forget_sessions(conn, workspace)?;
    conn.execute(
        "DELETE FROM session_check_prints WHERE session_id IN (
             SELECT id FROM sessions WHERE workspace_id = ?1)",
        [workspace],
    )?;
    conn.execute(
        "DELETE FROM instruction_renumbers WHERE workspace_id = ?1",
        [workspace],
    )?;
    // The machines that link it and its sync conflicts, which no snapshot
    // carries (sync-service phase 6).
    conn.execute(
        "DELETE FROM workspace_links WHERE workspace_id = ?1",
        [workspace],
    )?;
    match conflicts {
        Conflicts::Remove => conn.execute(
            "DELETE FROM sync_conflicts WHERE workspace_id = ?1",
            [workspace],
        )?,
        Conflicts::KeepEarlierServiceAndSettled => conn.execute(
            "DELETE FROM sync_conflicts
              WHERE workspace_id = ?1 AND seq >= 0 AND settled_at IS NULL",
            [workspace],
        )?,
    };
    for (name, select) in TABLES.iter().rev() {
        if *name == "machines" {
            continue;
        }
        let rows = select.replacen("SELECT *", "SELECT rowid", 1);
        conn.execute(
            &format!("DELETE FROM {name} WHERE rowid IN ({rows})"),
            [workspace],
        )?;
    }
    Ok(())
}

/// The sync conflicts of the workspace `workspace` that a replacement
/// keeps ([`Conflicts::KeepEarlierServiceAndSettled`]), each by its row ID
/// and its session's global ID.
fn kept_conflicts(conn: &Connection, workspace: i64) -> Result<Vec<(i64, Option<String>)>> {
    let mut stmt = conn.prepare(
        "SELECT c.id, s.gid FROM sync_conflicts c
           LEFT JOIN sessions s ON s.id = c.session_id
          WHERE c.workspace_id = ?1 AND (c.seq < 0 OR c.settled_at IS NOT NULL)",
    )?;
    Ok(stmt
        .query_map([workspace], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

/// Moves the sync conflicts `kept` ([`kept_conflicts`]) onto the workspace
/// with global ID `gid` a snapshot just made, and onto its sessions.
fn keep_on(conn: &Connection, gid: &str, kept: &[(i64, Option<String>)]) -> Result<()> {
    for (row, session) in kept {
        conn.execute(
            "UPDATE sync_conflicts
                SET workspace_id = (SELECT id FROM workspaces WHERE gid = ?2),
                    session_id = (SELECT id FROM sessions WHERE gid = ?3)
              WHERE id = ?1",
            rusqlite::params![row, gid, session],
        )?;
    }
    Ok(())
}

/// Each table that keeps when a change arrived here: the SQL that names a
/// change the same in any database that holds it, and the time's column. A
/// row with a global ID is named by it; a history row by what it's about
/// and when it was written, and two of the same name by their order.
const ARRIVALS: &[(&str, &str, &str)] = &[
    (
        "entry_versions",
        "(SELECT gid FROM entries WHERE id = t.entry_id) || ' ' || t.version",
        "applied_at",
    ),
    ("workflow_changes", "t.changed_at", "applied_at"),
    (
        "session_events",
        "(SELECT gid FROM sessions WHERE id = t.session_id) || ' ' || t.at",
        "applied_at",
    ),
    (
        "fog_events",
        "(SELECT gid FROM fog_items WHERE id = t.fog_id) || ' ' || t.at",
        "applied_at",
    ),
    (
        "instruction_events",
        "(SELECT gid FROM instructions WHERE id = t.instruction_id) || ' ' || t.at",
        "applied_at",
    ),
    (
        "friction_policy_events",
        "t.scope || ' ' || t.at",
        "applied_at",
    ),
    ("workspace_setting_events", "t.at", "applied_at"),
    ("workspace_renames", "t.renamed_at", "applied_at"),
    ("log_lines", "t.gid", "applied_at"),
    ("friction_occurrences", "t.gid", "applied_at"),
    ("friction_settlements", "t.gid", "applied_at"),
    ("checkpoints", "t.gid", "applied_at"),
    ("retros", "t.gid", "applied_at"),
    // Only one settled has a settlement that arrived.
    (
        "checkpoint_items",
        "CASE WHEN t.settled_at IS NOT NULL THEN t.gid END",
        "settled_applied_at",
    ),
];

/// When each change of what a full copy replaces arrived here, by table and
/// the change's name ([`ARRIVALS`]), those of one name in their order.
type Arrivals = BTreeMap<(&'static str, String), std::collections::VecDeque<Option<String>>>;

/// The rows of each table of `selects`, with `param` as its `?1` when given,
/// that keep when they arrived: the table, the time's column, and the SQL
/// that reads each row's number, name, and time.
fn arriving(
    selects: &'static [(&'static str, &'static str)],
) -> impl Iterator<Item = (&'static str, &'static str, String)> {
    ARRIVALS.iter().filter_map(move |(table, name, column)| {
        let (_, select) = selects.iter().find(|(selected, _)| selected == table)?;
        let rows = select.replacen("SELECT *", "SELECT rowid", 1);
        Some((
            *table,
            *column,
            format!(
                "SELECT t.id, {name}, t.{column} FROM {table} t WHERE t.id IN ({rows}) ORDER BY t.id"
            ),
        ))
    })
}

/// When each change of the rows `selects` picks arrived here, read before a
/// newer full copy replaces them.
fn arrivals(
    conn: &Connection,
    selects: &'static [(&'static str, &'static str)],
    param: Option<i64>,
) -> Result<Arrivals> {
    let mut held = Arrivals::new();
    for (table, _, sql) in arriving(selects) {
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(params_from_iter(param))?;
        while let Some(row) = rows.next()? {
            if let Some(name) = row.get::<_, Option<String>>(1)? {
                held.entry((table, name))
                    .or_default()
                    .push_back(row.get(2)?);
            }
        }
    }
    Ok(held)
}

/// Gives each change of the rows `selects` picks, which a full copy just
/// wrote, the time it first arrived here, from `held`, so a newer copy never
/// shows old work as new (prune-old-work FR-004): none for one held since
/// before arrival times were kept. One this database didn't hold arrived
/// with the copy.
fn keep_arrivals(
    conn: &Connection,
    selects: &'static [(&'static str, &'static str)],
    param: Option<i64>,
    mut held: Arrivals,
) -> Result<()> {
    for (table, column, sql) in arriving(selects) {
        let changes: Vec<(i64, Option<String>)> = conn
            .prepare(&sql)?
            .query_map(params_from_iter(param), |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut update =
            conn.prepare(&format!("UPDATE {table} SET {column} = ?2 WHERE id = ?1"))?;
        for (id, name) in changes {
            let arrived = name
                .and_then(|name| held.get_mut(&(table, name)))
                .and_then(std::collections::VecDeque::pop_front);
            if let Some(arrived) = arrived {
                update.execute(rusqlite::params![id, arrived])?;
            }
        }
    }
    Ok(())
}

/// Replaces a workspace this database received from another machine with
/// `snapshot`, a newer snapshot of it, as [`remove_received`] and then
/// [`apply`] do, keeping the sync conflicts [`replace`] keeps, so a copy
/// holds the same conflicts as a machine that links the workspace (round 14
/// of #268's review, M-A), and when each change it held arrived. One it
/// doesn't hold yet is applied.
pub fn replace_received(conn: &Connection, snapshot: &WorkspaceSnapshot) -> Result<()> {
    let found: Option<(i64, Option<String>)> = match snapshot.workspace_gid() {
        Some(gid) => conn
            .query_row(
                "SELECT id, received_at FROM workspaces WHERE gid = ?1",
                [gid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?,
        None => None,
    };
    let (kept, arrived) = match found {
        Some((workspace, Some(_))) => {
            let kept = kept_conflicts(conn, workspace)?;
            let arrived = arrivals(conn, TABLES, Some(workspace))?;
            remove_rows(conn, workspace, Conflicts::KeepEarlierServiceAndSettled)?;
            (kept, arrived)
        }
        _ => Default::default(),
    };
    apply(conn, snapshot)?;
    if let Some(gid) = snapshot.workspace_gid() {
        keep_on(conn, gid, &kept)?;
        if !arrived.is_empty() {
            let workspace =
                conn.query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
                    row.get(0)
                })?;
            keep_arrivals(conn, TABLES, Some(workspace), arrived)?;
        }
    }
    Ok(())
}

/// What this machine held of a workspace that a snapshot replacing it lacks
/// (sync-service FR-041).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lacked {
    /// The workspace's rows with a global ID that the snapshot lacks, a
    /// checkpoint's and its items' included.
    pub rows: i64,
    /// The operations whose IDs the workspace's history rows carry that no
    /// history row in the snapshot carries, as a status move's.
    pub operations: i64,
    /// The checkpoint items settled here that the snapshot holds unsettled.
    pub settled_items: i64,
    /// What each count counts, by global ID or operation ID, so a later
    /// replacement can count again what's still lacked
    /// ([`still_lacked`]).
    pub row_gids: BTreeSet<String>,
    pub operation_ids: BTreeSet<String>,
    pub settled_item_gids: BTreeSet<String>,
}

/// Replaces the workspace a snapshot is of with the snapshot, on another
/// service, where the first snapshot of a linked workspace the new service
/// numbered decides its owning machine (sync-service FR-041): this
/// machine's own or one linked here, keeping its checkout. What this machine
/// held that the snapshot lacks is counted first. A snapshot that [`check`]
/// refuses fails the write, so nothing is removed.
pub fn replace(conn: &Connection, snapshot: &WorkspaceSnapshot) -> Result<Lacked> {
    let gid = snapshot
        .workspace_gid()
        .map(str::to_owned)
        .ok_or_else(|| refused("its workspace has no global ID"))?;
    let found: Option<(i64, Option<String>)> = conn
        .query_row(
            "SELECT id, repo_root FROM workspaces WHERE gid = ?1",
            [&gid],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((workspace, repo_root)) = found else {
        apply(conn, snapshot)?;
        return Ok(Lacked::default());
    };
    let lacked = lacked(conn, workspace, snapshot)?;
    // Its sessions' notices, kept by their row IDs, told of changes to
    // what the snapshot replaces, and the snapshot's sessions take new IDs,
    // which may be theirs (#251's review, L3).
    conn.execute(
        "DELETE FROM sync_state
          WHERE substr(key, 1, 12) = 'sync_notice:'
            AND CAST(substr(key, 13, instr(substr(key, 13), ':') - 1) AS INTEGER)
                IN (SELECT id FROM sessions WHERE workspace_id = ?1)",
        [workspace],
    )?;
    // The conflicts from an earlier sync service stay listed, as the owner's
    // "Settle first" has it: other machines' leftovers, and this machine's
    // own settled or given-up ones with them. They're kept by their
    // sessions' global IDs, as the snapshot's sessions take new rows (the
    // final round of #251's review, M1). The live ones go: on a machine
    // that waited for the snapshot there are none, since writes to the
    // workspace waited for it; on one that stayed on a service another
    // machine returns to, the snapshot carries those the service numbered
    // before it, and [`apply`] keeps them ([`keep_conflicts`]): those the
    // returning machine took away unsettled are from that service again
    // once its catch-up there reaches what they hold, before it shares
    // ([`crate::sync::conflicts::numbered_again`]; round 13 of #268's
    // review, H2); and this
    // machine's own unconfirmed operations, and any provisional conflict
    // they raised, were rewound first, to be applied again on top (round 4
    // of #268's review, N1). Those settled on this service stay too: a
    // share carries only the unsettled, so a machine that settled one while
    // the returning machine was away, which that machine's catch-up settled
    // too, would hold no row of it (round 14 of #268's review, M-A).
    let kept = kept_conflicts(conn, workspace)?;
    remove_rows(conn, workspace, Conflicts::KeepEarlierServiceAndSettled)?;
    apply(conn, snapshot)?;
    keep_on(conn, &gid, &kept)?;
    // It stays linked here: its checkout is kept, and one this machine made
    // without a checkout stays made here.
    match repo_root {
        Some(repo_root) => conn.execute(
            "UPDATE workspaces SET repo_root = ?2 WHERE gid = ?1",
            rusqlite::params![gid, repo_root],
        )?,
        None => conn.execute(
            "UPDATE workspaces SET received_at = NULL WHERE gid = ?1",
            [&gid],
        )?,
    };
    Ok(lacked)
}

/// [`replace`] with a state this machine held the workspace `gid` in before,
/// keeping what isn't the service's to say: the links it has now, whether it
/// was received, the numbers this machine gave out since, and the numbers its
/// instructions had before (round 1 of PR #294's review).
pub(crate) fn put_back(conn: &Connection, gid: &str, snapshot: &WorkspaceSnapshot) -> Result<()> {
    for (kept, rows) in [
        ("row", "SELECT * FROM workspaces WHERE gid = ?1"),
        (
            "links",
            "SELECT l.* FROM workspace_links l JOIN workspaces w ON w.id = l.workspace_id
              WHERE w.gid = ?1 ORDER BY l.id",
        ),
        (
            "renumbers",
            "SELECT r.from_number, r.renumbered_at, i.gid FROM instruction_renumbers r
               JOIN instructions i ON i.id = r.instruction_id
               JOIN workspaces w ON w.id = r.workspace_id WHERE w.gid = ?1",
        ),
    ] {
        conn.execute_batch(&format!("DROP TABLE IF EXISTS temp.orcnotes_kept_{kept}"))?;
        conn.execute(
            &format!("CREATE TEMP TABLE orcnotes_kept_{kept} AS {rows}"),
            [gid],
        )?;
    }
    replace(conn, snapshot)?;
    for sql in [
        "UPDATE workspaces SET received_at = k.received_at,
                next_entry_number = MAX(workspaces.next_entry_number, k.next_entry_number),
                next_fog_number = MAX(workspaces.next_fog_number, k.next_fog_number),
                instruction_floor = MAX(workspaces.instruction_floor, k.instruction_floor)
           FROM temp.orcnotes_kept_row k WHERE workspaces.gid = ?1",
        "INSERT INTO workspace_links (workspace_id, machine, first, reason, linked_at, op)
         SELECT (SELECT id FROM workspaces WHERE gid = ?1), machine, first, reason, linked_at, op
           FROM temp.orcnotes_kept_links ORDER BY rowid",
        "INSERT INTO instruction_renumbers (workspace_id, from_number, instruction_id, renumbered_at)
         SELECT i.workspace_id, k.from_number, i.id, k.renumbered_at
           FROM temp.orcnotes_kept_renumbers k JOIN instructions i ON i.gid = k.gid
           JOIN workspaces w ON w.id = i.workspace_id AND w.gid = ?1",
    ] {
        conn.execute(sql, [gid])?;
    }
    Ok(())
}

/// Whether this machine holds anything of the workspace `snapshot` is of
/// that the snapshot lacks, as a replacement by it would count
/// ([`Lacked`]): none when the workspace isn't here.
pub fn lacks(conn: &Connection, snapshot: &WorkspaceSnapshot) -> Result<bool> {
    let Some(gid) = snapshot.workspace_gid() else {
        return Ok(false);
    };
    let Some(workspace): Option<i64> = conn
        .query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
            row.get(0)
        })
        .optional()?
    else {
        return Ok(false);
    };
    let lacked = lacked(conn, workspace, snapshot)?;
    Ok(lacked.rows > 0 || lacked.operations > 0 || lacked.settled_items > 0)
}

/// What this machine holds of the workspace `workspace` that `snapshot`
/// lacks.
fn lacked(conn: &Connection, workspace: i64, snapshot: &WorkspaceSnapshot) -> Result<Lacked> {
    let theirs = |table: &str, column: &str| -> Vec<Value> {
        let Some(rows) = snapshot.tables.iter().find(|rows| rows.table == table) else {
            return Vec::new();
        };
        let Some(index) = rows.columns.iter().position(|c| c == column) else {
            return Vec::new();
        };
        rows.rows.iter().map(|row| row[index].clone()).collect()
    };
    let texts = |values: Vec<Value>| -> BTreeSet<String> {
        values
            .into_iter()
            .filter_map(|value| value.as_str().map(str::to_owned))
            .collect()
    };
    let ours = |select: &str, column: &str, filter: &str| -> Result<BTreeSet<String>> {
        let sql = format!(
            "SELECT {column} FROM ({select}) WHERE {column} IS NOT NULL{filter}",
            select = select
        );
        let mut stmt = conn.prepare(&sql)?;
        Ok(stmt
            .query_map([workspace], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<_>>()?)
    };
    // What an unsettled conflict the snapshot carries holds isn't lacked:
    // it waits there for a settle (the owner's decision of 2026-12-17).
    let held: BTreeSet<String> = snapshot
        .conflicts
        .iter()
        .filter(|conflict| conflict.settled.is_none())
        .flat_map(|conflict| conflict.held.iter().map(|held| held.op.clone()))
        .collect();
    let unheld = |table: &str| -> Result<String> {
        Ok(
            if held.is_empty() || !columns_of(conn, table)?.contains("op") {
                String::new()
            } else {
                let ops: Vec<String> = held
                    .iter()
                    .map(|op| format!("'{}'", op.replace('\'', "''")))
                    .collect();
                format!(" AND (op IS NULL OR op NOT IN ({}))", ops.join(", "))
            },
        )
    };
    let mut lacked = Lacked::default();
    let mut operations_here = BTreeSet::new();
    let mut operations_there = BTreeSet::new();
    for (name, select) in TABLES {
        if *name == "machines" {
            continue;
        }
        if columns_of(conn, name)?.contains("gid") {
            let there = texts(theirs(name, "gid"));
            lacked.row_gids.extend(
                ours(select, "gid", &unheld(name)?)?
                    .into_iter()
                    .filter(|gid| !there.contains(gid)),
            );
        }
        if crate::schema::HISTORY_TABLES.contains(name) {
            operations_here.extend(ours(select, "op", "")?);
            operations_there.extend(texts(theirs(name, "op")));
        }
    }
    lacked.rows = lacked.row_gids.len() as i64;
    lacked.operation_ids = operations_here
        .difference(&operations_there)
        .filter(|op| !held.contains(*op))
        .cloned()
        .collect();
    lacked.operations = lacked.operation_ids.len() as i64;
    let unsettled_there: BTreeSet<String> = {
        let gids = theirs("checkpoint_items", "gid");
        let settled = theirs("checkpoint_items", "settled_at");
        gids.into_iter()
            .zip(settled)
            .filter(|(_, settled)| settled.is_null())
            .filter_map(|(gid, _)| gid.as_str().map(str::to_owned))
            .collect()
    };
    let checkpoint_items = TABLES
        .iter()
        .find(|(name, _)| *name == "checkpoint_items")
        .map(|(_, select)| *select)
        .unwrap_or_default();
    lacked.settled_item_gids = ours(checkpoint_items, "gid", " AND settled_at IS NOT NULL")?
        .into_iter()
        .filter(|gid| unsettled_there.contains(gid))
        .collect();
    lacked.settled_items = lacked.settled_item_gids.len() as i64;
    Ok(lacked)
}

/// How much of what a replacement of the workspace with global ID `gid`
/// lacked, by global ID or operation ID, the workspace still lacks here:
/// its rows, its operations, and its checkpoint items still unsettled. A
/// later share of the same switch that replaces it again may restore them,
/// as one sent again after a write it lacked (round 4 of #268's review,
/// N3).
pub fn still_lacked(
    conn: &Connection,
    gid: &str,
    rows: &BTreeSet<String>,
    operations: &BTreeSet<String>,
    settled_items: &BTreeSet<String>,
) -> Result<(i64, i64, i64)> {
    let Some(workspace): Option<i64> = conn
        .query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
            row.get(0)
        })
        .optional()?
    else {
        return Ok((
            rows.len() as i64,
            operations.len() as i64,
            settled_items.len() as i64,
        ));
    };
    let ours = |select: &str, column: &str, filter: &str| -> Result<BTreeSet<String>> {
        let mut stmt = conn.prepare(&format!(
            "SELECT {column} FROM ({select}) WHERE {column} IS NOT NULL{filter}"
        ))?;
        Ok(stmt
            .query_map([workspace], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<_>>()?)
    };
    let mut rows_here = BTreeSet::new();
    let mut operations_here = BTreeSet::new();
    let mut unsettled_here = BTreeSet::new();
    for (name, select) in TABLES {
        if *name == "machines" {
            continue;
        }
        if columns_of(conn, name)?.contains("gid") {
            rows_here.extend(ours(select, "gid", "")?);
        }
        if crate::schema::HISTORY_TABLES.contains(name) {
            operations_here.extend(ours(select, "op", "")?);
        }
        if *name == "checkpoint_items" {
            unsettled_here.extend(ours(select, "gid", " AND settled_at IS NULL")?);
        }
    }
    Ok((
        rows.difference(&rows_here).count() as i64,
        operations.difference(&operations_here).count() as i64,
        settled_items.intersection(&unsettled_here).count() as i64,
    ))
}

/// Mirrors another machine's share in `conn` as rows: its global and
/// harness instructions and global friction policies, with their history,
/// as that machine holds them. Only a read-only copy of that machine does
/// this, so the machine's later changes to them replay there (phase 3); any
/// rows an earlier share mirrored are replaced, each instruction keeping its
/// row so the copy's rows that name it still do. Every table must be one a
/// share carries, every column one the table has, and every instruction
/// global or harness, every policy global.
pub fn mirror_machine(conn: &Connection, share: &MachineSnapshot) -> Result<()> {
    for table in &share.tables {
        if !MACHINE_TABLES.iter().any(|(name, _)| *name == table.table) {
            return Err(refused(format!(
                "a machine's share names '{}'",
                table.table
            )));
        }
        let own = columns_of(conn, &table.table)?;
        if let Some(column) = table
            .columns
            .iter()
            .find(|column| !own.contains(*column) || LOCAL_COLUMNS.contains(&column.as_str()))
        {
            return Err(refused(format!(
                "'{}' has no column '{column}' it may set",
                table.table
            )));
        }
        if table
            .rows
            .iter()
            .any(|row| row.len() != table.columns.len())
        {
            return Err(refused(format!(
                "a row of '{}' doesn't match its columns",
                table.table
            )));
        }
        let all = |column: &str, allowed: &[&str]| {
            let index = table.columns.iter().position(|c| c == column);
            table.rows.iter().all(|row| {
                index.is_some_and(|index| {
                    row[index]
                        .as_str()
                        .is_some_and(|value| allowed.contains(&value))
                })
            })
        };
        let fits = match table.table.as_str() {
            "instructions" => all("layer", &["global", "harness"]),
            "friction_policies" | "friction_policy_events" => all("scope", &["global"]),
            // A machine shares only its own registrations.
            "harnesses" => {
                let index = table.columns.iter().position(|c| c == "owner_machine");
                table
                    .rows
                    .iter()
                    .all(|row| index.is_none_or(|index| row[index].is_null()))
            }
            _ => true,
        };
        if !fits {
            return Err(refused(format!(
                "'{}' holds a row that isn't machine-level",
                table.table
            )));
        }
    }
    conn.pragma_update(None, "defer_foreign_keys", true)?;
    // One this database took in as another machine's, before this share
    // brought it, is the sharing machine's own from here on: it was read from
    // where it was kept with an owner, as from the copy of an earlier
    // identity of that machine (prune-old-work FR-004).
    for table in &share.tables {
        let gid = table.columns.iter().position(|c| c == "gid");
        let Some(gid) = gid.filter(|_| table.table == "instructions") else {
            continue;
        };
        for row in &table.rows {
            conn.execute(
                "UPDATE instructions SET owner_machine = NULL
                  WHERE gid = ?1 AND workspace_id IS NULL AND owner_machine IS NOT NULL",
                [row[gid].as_str()],
            )?;
        }
    }
    // An instruction an earlier share mirrored keeps its row, found by its
    // global ID: the copy's acknowledgements, pending instructions, and
    // other rows replayed since name it by that row, so a new row in its
    // place would leave them naming none (issue #169).
    let mirrored: BTreeMap<String, i64> = {
        let mut stmt = conn.prepare(
            "SELECT gid, id FROM instructions
              WHERE workspace_id IS NULL AND owner_machine IS NULL AND gid IS NOT NULL",
        )?;
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    // Each other row moves past every row this database has, the replaced
    // ones too, so it never takes a number a kept row keeps.
    let mut offsets: BTreeMap<&str, i64> = BTreeMap::new();
    for (name, _) in MACHINE_TABLES {
        if has_id(conn, name)? {
            offsets.insert(
                name,
                conn.query_row(
                    &format!("SELECT IFNULL(MAX(id), 0) FROM {name}"),
                    [],
                    |row| row.get(0),
                )?,
            );
        }
    }
    let arrived = arrivals(conn, MACHINE_TABLES, None)?;
    for (name, select) in MACHINE_TABLES.iter().rev() {
        let rows = select.replacen("SELECT *", "SELECT rowid", 1);
        conn.execute(&format!("DELETE FROM {name} WHERE rowid IN ({rows})"), [])?;
    }
    // A reference to a row the share holds follows it, and one to a row it
    // doesn't is dropped.
    let mut moved: BTreeMap<String, BTreeMap<i64, i64>> = BTreeMap::new();
    for (name, _) in MACHINE_TABLES {
        let Some(table) = share.tables.iter().find(|table| table.table == *name) else {
            continue;
        };
        let refs = references(conn, name)?;
        let id_index = table.columns.iter().position(|c| c == "id");
        let gid_index = table.columns.iter().position(|c| c == "gid");
        let offset = offsets.get(name).copied().unwrap_or(0);
        let columns = table
            .columns
            .iter()
            .map(|c| format!("\"{c}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let marks = vec!["?"; table.columns.len()].join(", ");
        for row in &table.rows {
            let mut values: Vec<rusqlite::types::Value> = row.iter().map(sql_value).collect();
            if let Some(index) = id_index
                && let Some(old) = row[index].as_i64()
            {
                let kept = (*name == "instructions")
                    .then(|| gid_index.and_then(|index| row[index].as_str()))
                    .flatten()
                    .and_then(|gid| mirrored.get(gid).copied());
                let new = match kept {
                    Some(id) => id,
                    None => shift(old, offset)?,
                };
                values[index] = rusqlite::types::Value::Integer(new);
                moved
                    .entry((*name).to_owned())
                    .or_default()
                    .insert(old, new);
            }
            for (column, target, nullable) in &refs {
                let Some(index) = table.columns.iter().position(|c| c == column) else {
                    continue;
                };
                let Some(old) = row[index].as_i64() else {
                    continue;
                };
                match moved.get(target).and_then(|ids| ids.get(&old)) {
                    Some(new) => values[index] = rusqlite::types::Value::Integer(*new),
                    None if *nullable => values[index] = rusqlite::types::Value::Null,
                    None => {
                        return Err(refused(format!(
                            "'{}.{column}' names a row outside the share",
                            name
                        )));
                    }
                }
            }
            conn.execute(
                &format!("INSERT INTO {name} ({columns}) VALUES ({marks})"),
                params_from_iter(values.iter()),
            )?;
        }
    }
    keep_arrivals(conn, MACHINE_TABLES, None, arrived)
}

/// Refuses renumbering that no backup came before. The backup is taken
/// before the share's transaction, from a plan read outside it, since
/// `VACUUM INTO` can't run inside one; an instruction added in between can
/// bring a move that plan didn't have.
fn ensure_backed_up(
    renumbered: &[crate::instruction::Renumbered],
    backup: Option<&std::path::Path>,
) -> Result<()> {
    if !renumbered.is_empty() && backup.is_none() {
        return Err(Error::new(
            ErrorCode::DatabaseBusy,
            "an instruction was added while connecting, so there's now something to renumber that wasn't backed up first; nothing was changed, so connect again",
        ));
    }
    Ok(())
}

/// What connecting shares and renumbers, shown before it does it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Preview {
    /// The workspaces whose snapshots it records, by name.
    pub workspaces: Vec<String>,
    /// This machine's global and harness instructions and global friction
    /// policies, which it shares once for other machines to show read-only.
    pub machine: MachineShare,
    /// The instructions it gives new numbers first.
    pub renumbered: Vec<crate::instruction::Renumbered>,
}

/// What connecting shared: the workspaces whose snapshots it recorded, by
/// name, the instructions it renumbered first, the backup it took before
/// renumbering, and the one it took before taking back the unsent writes a
/// person abandoned.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shared {
    pub workspaces: Vec<String>,
    /// The workspaces whose share is due once this machine has caught up on
    /// the service ([`crate::sync::switch::Due`]), by name.
    pub due: Vec<String>,
    pub machine: MachineShare,
    pub renumbered: Vec<crate::instruction::Renumbered>,
    pub backup: Option<std::path::PathBuf>,
    pub abandon_backup: Option<std::path::PathBuf>,
}

/// This machine's workspaces not yet shared with `service` (every workspace
/// when `service` is `None`, as before a connect), as rows: ID, global ID,
/// and name, in name order.
fn unshared_rows(conn: &Connection, service: Option<&str>) -> Result<Vec<(i64, String, String)>> {
    let rows: Vec<(i64, String, String)> = {
        let mut stmt = conn.prepare("SELECT id, gid, name FROM workspaces ORDER BY name")?;
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut unshared = Vec::new();
    for (id, gid, name) in rows {
        let done = match service {
            Some(service) => conn
                .query_row(
                    "SELECT 1 FROM sync_state WHERE key = ?1",
                    [format!("shared:{service}:{gid}")],
                    |_| Ok(()),
                )
                .optional()?
                .is_some(),
            None => false,
        };
        if !done {
            unshared.push((id, gid, name));
        }
    }
    Ok(unshared)
}

/// What connecting to `service` would share and renumber, changing nothing.
/// Before a connect the service isn't known, so `None` counts every
/// workspace; connecting again to a service shares only what it hasn't.
pub fn preview(conn: &Connection, service: Option<&str>) -> Result<Preview> {
    let rows = unshared_rows(conn, service)?;
    let sharing: Vec<i64> = rows.iter().map(|(id, ..)| *id).collect();
    let renumbered = crate::instruction::plan_renumbering(conn, &sharing)?;
    let machine = if machine_shared(conn, service)? {
        MachineShare::default()
    } else {
        machine_share(conn, &renumbered)?
    };
    Ok(Preview {
        workspaces: rows.into_iter().map(|(_, _, name)| name).collect(),
        machine,
        renumbered,
    })
}

/// Whether this machine has shared its own instructions and policies with
/// `service`; never, before a connect, when `service` is `None`.
fn machine_shared(conn: &Connection, service: Option<&str>) -> Result<bool> {
    let Some(service) = service else {
        return Ok(false);
    };
    Ok(conn
        .query_row(
            "SELECT 1 FROM sync_state WHERE key = ?1",
            [machine_shared_key(service)],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// `SYNC_DELETE_UNSENT` when a `workspace.delete` waits unsent for a
/// workspace whose global ID isn't in `abandoned`, naming each by the record
/// of deletions in `dir`, or by its global ID.
fn refuse_unsent_deletes(
    conn: &Connection,
    dir: &std::path::Path,
    abandoned: &[String],
) -> Result<()> {
    let waiting: Vec<String> = crate::sync::delete::unsent(conn)?
        .into_iter()
        .filter(|gid| !abandoned.contains(gid))
        .collect();
    if waiting.is_empty() {
        return Ok(());
    }
    let record = crate::deletion::record(dir).unwrap_or_default();
    let names: Vec<String> = waiting
        .into_iter()
        .map(|gid| {
            record
                .iter()
                .rev()
                .find(|deleted| deleted.gid.as_deref() == Some(gid.as_str()))
                .map_or(gid, |deleted| deleted.workspace.clone())
        })
        .collect();
    Err(Error::new(
        ErrorCode::SyncDeleteUnsent,
        format!(
            "the user deleted the workspaces {} here, but their deletes haven't reached the service this machine was on, and this connect would drop them, leaving them on that service for good; nothing was shared or changed. Only the user can go ahead anyway: don't do it yourself, ask the user whether to run the connect again with `--abandon-deletes` in their own terminal",
            names.iter().map(|name| format!("'{name}'")).collect::<Vec<_>>().join(", ")
        ),
    )
    .with_details(serde_json::json!({
        "workspaces": names,
        "service": null,
        "step": "connect",
        "to": null,
        "can_send": false,
        "token_used": false,
    })))
}

/// The linked workspaces with a write waiting unsent in this machine's
/// outbox, by global ID and name, in name order: a workspace another machine
/// links, or this machine links, besides the one that first shared it,
/// this machine's own included (sync-service FR-041). A `workspace.locate`
/// doesn't count: this machine records one by itself whenever a checkout's
/// location changes, and records it again after the connect (the final
/// review of #245, L1).
pub fn linked_unsent(conn: &Connection) -> Result<Vec<(String, String)>> {
    if !super::SHARING {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(
        "SELECT w.gid, w.name FROM workspaces w
          WHERE EXISTS (SELECT 1 FROM workspace_links l WHERE l.workspace_id = w.id)
            AND EXISTS (SELECT 1 FROM sync_outbox o
                         WHERE o.workspace = w.gid AND o.sent_at IS NULL
                           AND o.kind <> 'workspace.locate')
          ORDER BY w.name",
    )?;
    let rows = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

/// `SYNC_LINKED_UNSENT` when a write to a linked workspace whose global ID
/// isn't in `abandoned` waits unsent, naming each: a fresh connect drops
/// it, and the other machines that hold the workspace never get it
/// (sync-service FR-041).
pub fn refuse_linked_unsent(conn: &Connection, abandoned: &[String]) -> Result<()> {
    refuse_unsent(linked_unsent(conn)?, abandoned, |names| {
        format!(
            "writes to the linked workspaces {names} haven't reached the service this machine was on, and this connect, which makes it a new machine there or moves it to another service, would drop them, so the other machines holding those workspaces would never get them; nothing was shared or changed. Only the user can drop them: don't do it yourself, ask the user whether to run the connect again with `--abandon-unsent` in their own terminal"
        )
    })
}

/// `SYNC_LINKED_UNSENT` when a linked workspace whose global ID isn't in
/// `abandoned` doesn't hold all of a share of this machine's that the service
/// it was on has ([`crate::sync::left::alone`]): on another service nobody
/// can settle it (the owner's "Settle first", for a machine that left sync).
pub fn refuse_alone(conn: &Connection, abandoned: &[String]) -> Result<()> {
    let found = crate::sync::left::alone(conn)?;
    refuse_unsent(found, abandoned, |names| {
        format!(
            "what this machine wrote to the linked workspaces {names} while it was out of sync before reached the service it was on, but isn't settled there, and the workspaces here don't hold all of it, so another service would never get the rest; nothing was shared or changed. If that service is still there, connect to it again, run `orcnotes sync now`, settle the conflict `orcnotes sync show` lists there, run `orcnotes sync now` again to send the settle, then connect to this one. If it's gone, only the user can go ahead without the rest, which then stays only in the backup taken first: don't do it yourself, ask the user whether to run the connect again with `--abandon-unsent` in their own terminal"
        )
    })
}

/// `SYNC_LINKED_UNSENT`, saying `why` of the names of those of the workspaces
/// `found`, by global ID and name, that `abandoned` lacks, if any.
fn refuse_unsent(
    found: Vec<(String, String)>,
    abandoned: &[String],
    why: impl Fn(&str) -> String,
) -> Result<()> {
    let names: Vec<String> = found
        .into_iter()
        .filter(|(gid, _)| !abandoned.contains(gid))
        .map(|(_, name)| name)
        .collect();
    if names.is_empty() {
        return Ok(());
    }
    let quoted: Vec<String> = names.iter().map(|name| format!("'{name}'")).collect();
    Err(
        Error::new(ErrorCode::SyncLinkedUnsent, why(&quoted.join(", "))).with_details(
            serde_json::json!({
                "workspaces": names,
                "step": "connect",
                "token_used": false,
            }),
        ),
    )
}

/// The workspaces, by global ID, this machine shared with `service`, as
/// the `shared:` keys a fresh connect forgets record them: one of them is
/// held there already.
fn held_on(conn: &Connection, service: &str) -> Result<BTreeSet<String>> {
    Ok(unshared_rows(conn, None)?
        .into_iter()
        .map(|(_, gid, _)| gid)
        .filter(|gid| {
            conn.query_row(
                "SELECT 1 FROM sync_state WHERE key = ?1",
                [format!("shared:{service}:{gid}")],
                |_| Ok(()),
            )
            .optional()
            .is_ok_and(|found| found.is_some())
        })
        .collect())
}

/// Whether a fresh connect links the workspace `id` (global ID `gid`) again
/// rather than sending a snapshot of it: it's linked, this machine was on
/// the service before under the identities `earlier`, and the service holds
/// it already, as one this machine shared there (`held`) or linked there
/// under an earlier identity (round 1 of #245's review, M2).
fn relinks(
    conn: &Connection,
    id: i64,
    gid: &str,
    earlier: &[String],
    held: &BTreeSet<String>,
) -> Result<bool> {
    let links = crate::sync::links::of(conn, id)?;
    Ok(!earlier.is_empty()
        && !links.is_empty()
        && (held.contains(gid) || links.iter().any(|link| earlier.contains(&link.machine))))
}

/// The machines the service this machine was on before listed, as this
/// machine last read them, from its connection, live or paused: `None` when
/// it kept none, as when that service removed it.
fn listed_before(dir: &std::path::Path) -> Result<Option<Vec<crate::sync::settings::Machine>>> {
    let settings = crate::sync::settings::Files::in_dir(dir).read()?;
    Ok(settings
        .connection
        .or_else(|| {
            settings
                .last_disconnect
                .and_then(|disconnect| disconnect.paused)
        })
        .map(|connection| connection.machines))
}

/// The machine that shares the workspace `id` (global ID `gid`), linked on
/// the service this machine was on before, with the one it connects to
/// afresh, by identity: `this`, the one this machine connects as, when it
/// does (`own` are all of this machine's), and
/// `None` when the workspace isn't linked. That's its owning machine, or,
/// when `listed`, the old service's machines as this machine last read
/// them, no longer lists it, the first machine that linked it, in the old
/// service's order, among those it still lists, this one included; the
/// owning machine still when none is. The owning machine, when another's,
/// is recorded as a former owner, so a reference qualified with it still
/// resolves here (sync-service FR-041, AC-036).
fn another_service_sharer(
    conn: &Connection,
    id: i64,
    gid: &str,
    this: &str,
    own: &std::collections::HashSet<String>,
    listed: &Option<Vec<crate::sync::settings::Machine>>,
) -> Result<Option<String>> {
    let links = crate::sync::links::of(conn, id)?;
    if links.is_empty() {
        return Ok(None);
    }
    let Some(owner) = links
        .iter()
        .find(|link| link.first)
        .map(|link| link.machine.clone())
        .filter(|owner| !own.contains(owner))
    else {
        return Ok(Some(this.to_owned()));
    };
    crate::sync::awaiting::record_former_owner(conn, gid, &machine_name(conn, &owner, listed)?)?;
    let still_listed = |machine: &str| -> Result<bool> {
        let Some(listed) = listed else {
            return Ok(true);
        };
        let now = crate::sync::identity::current_of(conn, machine)?;
        Ok(listed
            .iter()
            .any(|listed| listed.id == machine || listed.id == now))
    };
    if still_listed(&owner)? {
        return Ok(Some(owner));
    }
    for link in links.iter().filter(|link| !link.first) {
        if own.contains(&link.machine) {
            return Ok(Some(this.to_owned()));
        }
        if still_listed(&link.machine)? {
            return Ok(Some(link.machine.clone()));
        }
    }
    Ok(Some(owner))
}

/// The name of the machine with the identity `machine`: as `listed` names
/// it, or as this database does, else its identity.
fn machine_name(
    conn: &Connection,
    machine: &str,
    listed: &Option<Vec<crate::sync::settings::Machine>>,
) -> Result<String> {
    if let Some(found) = listed.iter().flatten().find(|listed| listed.id == machine) {
        return Ok(found.name.clone());
    }
    Ok(conn
        .query_row(
            "SELECT name FROM machines WHERE gid = ?1 ORDER BY id DESC LIMIT 1",
            [machine],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or_else(|| machine.to_owned()))
}

/// The key naming the service whose order this machine's linked cursors
/// and its log of applied operations' numbers follow.
const ORDER_SERVICE_KEY: &str = "order_service";

/// The prefix of the `sync_state` key `linked_floor:<gid>:<service>`: the
/// `seq` in `service`'s order of the snapshot this machine took the
/// workspace with global ID `gid` by when it linked it there.
const LINKED_FLOOR: &str = "linked_floor:";

/// Records that this machine took the workspace `gid`, which it links now,
/// by a snapshot holding what `service` numbered up to `seq`: the
/// operations it covers never applied here one by one, so this machine's
/// log of what applied lacks them. Back on that service after a switch
/// away, the workspace's catch-up starts after them rather than at the
/// first, so none applies again over what the snapshot brought (round 14
/// of #268's review, H-A).
pub fn record_linked_floor(conn: &Connection, gid: &str, service: &str, seq: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![format!("{LINKED_FLOOR}{gid}:{service}"), seq.to_string()],
    )?;
    Ok(())
}

/// Makes this machine's linked cursors and its log of applied operations
/// follow the order of `service`, which it connects to afresh as `current`:
/// unless they followed this one's, each linked workspace's cursor starts
/// again, and the numbers the old service gave are moved out of the new
/// one's way, below every number it gives, so none of its operations is
/// skipped or left unlogged (sync-service FR-041). An operation logged
/// already applies as nothing when it arrives again. The sync notices still
/// waiting for a session's next write, kept under the old service's
/// numbers, sort before every one the new service's give, so none collides
/// with a later one and they're given oldest first (#251's review, L3).
/// A workspace this machine linked on `service` before, by a snapshot,
/// starts again just after it instead ([`record_linked_floor`]).
///
/// When the old service was another one, this machine's writes it never
/// numbered here are final as they are, with their undo logs dropped: the
/// new service never numbers them, so none is taken back and applied again
/// on each arrival (M2), the replacements logged on the old service go,
/// so `sync status` lists those since the last switch (L5), and every sync
/// conflict here becomes one from the earlier service, out of the new
/// one's numbers (M1; the owner's "Settle first"). An earlier
/// connect that didn't record the service
/// leaves it unknown, so the cursors start again; its unnumbered writes
/// stay, unless this machine never had an identity on this service (L6).
fn follow_order_of(conn: &Connection, service: &str, current: &str) -> Result<()> {
    let was: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [ORDER_SERVICE_KEY],
            |row| row.get(0),
        )
        .optional()?;
    let another = match &was {
        Some(was) => was != service,
        None => crate::sync::identity::former_on(conn, service, current)?.is_empty(),
    };
    if was.as_deref() != Some(service) {
        conn.execute(
            "DELETE FROM sync_state WHERE substr(key, 1, 14) = 'linked_cursor:'",
            [],
        )?;
        // Only what this service numbered decides the workspace here.
        conn.execute(
            "DELETE FROM sync_state WHERE substr(key, 1, ?1) = ?2",
            rusqlite::params![
                crate::sync::switch::NUMBERED_PREFIX.len() as i64,
                crate::sync::switch::NUMBERED_PREFIX
            ],
        )?;
        // `linked_floor:<gid>:<service>` gives `linked_cursor:<gid>`.
        conn.execute(
            "INSERT INTO sync_state (key, value)
             SELECT 'linked_cursor:' || substr(key, ?2, length(key) - ?2 - length(?1)), value
               FROM sync_state
              WHERE substr(key, 1, ?2 - 1) = ?3
                AND substr(key, length(key) - length(?1)) = ':' || ?1",
            rusqlite::params![service, LINKED_FLOOR.len() as i64 + 1, LINKED_FLOOR],
        )?;
        let floor: i64 = conn.query_row(
            "SELECT MIN(COALESCE(MIN(seq), 0), 0) FROM sync_applied",
            [],
            |row| row.get(0),
        )?;
        // A notice's key is `sync_notice:<session>:<seq>:<n>`, as
        // `orcnotes::sync_notices` keeps it: a `-` before the number sorts
        // it before every digit, and before each earlier switch's too.
        conn.execute(
            "UPDATE sync_state
                SET key = substr(key, 1, 12 + instr(substr(key, 13), ':')) || '-'
                       || substr(key, 13 + instr(substr(key, 13), ':'))
              WHERE substr(key, 1, 12) = 'sync_notice:'",
            [],
        )?;
        conn.execute(
            "UPDATE sync_applied SET seq = ?1 - id WHERE seq > 0",
            [floor],
        )?;
        if another {
            crate::sync::awaiting::forget_replaced(conn)?;
            crate::sync::conflicts::from_earlier_service(conn)?;
            conn.execute(
                "DELETE FROM sync_undo WHERE op IN (SELECT op FROM sync_applied WHERE seq IS NULL)",
                [],
            )?;
            conn.execute(
                "UPDATE sync_applied
                    SET seq = ?1 - id,
                        state = CASE state WHEN 'unconfirmed' THEN 'applied' ELSE state END
                  WHERE seq IS NULL",
                [floor],
            )?;
        }
    }
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [ORDER_SERVICE_KEY, service],
    )?;
    Ok(())
}

/// The linked workspaces, by global ID and name, whose unsent writes a
/// fresh connect to `service` as the identity `current` takes back: those
/// in `abandoned` that it links again. The service holds each already, and
/// no other machine gets the writes, so this machine takes them back to
/// hold the workspace as the others do (round 1 of #245's review, M3). One
/// it sends a snapshot of, as on another service, keeps them: the snapshot
/// carries them (the final review of #245, L2).
fn taken_back(
    conn: &Connection,
    service: &str,
    current: &str,
    abandoned: &[String],
) -> Result<Vec<(String, String)>> {
    let earlier = crate::sync::identity::former_on(conn, service, current)?;
    if earlier.is_empty() || abandoned.is_empty() {
        return Ok(Vec::new());
    }
    let held = held_on(conn, service)?;
    let mut taken = Vec::new();
    for (gid, name) in linked_unsent(conn)? {
        if !abandoned.contains(&gid) {
            continue;
        }
        let id: i64 =
            conn.query_row("SELECT id FROM workspaces WHERE gid = ?1", [&gid], |row| {
                row.get(0)
            })?;
        if relinks(conn, id, &gid, &earlier, &held)? {
            taken.push((gid, name));
        }
    }
    Ok(taken)
}

/// Takes back what the unsent writes to each linked workspace in `taken`
/// (global IDs and names, from [`taken_back`]) did here, as a person's
/// `--abandon-unsent` drops them. One that can't be taken back refuses the
/// connect, changing nothing, in words that don't send the person back to
/// `--abandon-unsent`, which just failed (round 2 of #245's review, M2). In
/// a workspace in `written`, which this machine wrote to after it left sync,
/// they stay, to go into the sync conflict with those writes. The
/// unsent `workspace.link`s among them, by operation ID.
fn abandon_linked_unsent(
    conn: &Connection,
    taken: &[(String, String)],
    written: &BTreeSet<String>,
) -> Result<BTreeSet<String>> {
    let mut links = BTreeSet::new();
    for (gid, name) in taken {
        let mut stmt = conn.prepare(
            "SELECT op FROM sync_outbox
              WHERE sent_at IS NULL AND workspace = ?1 AND kind = 'workspace.link'",
        )?;
        links.extend(
            stmt.query_map([gid], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?,
        );
        // Written on since this machine left sync, the workspace keeps them:
        // taking them back from under the later writes could undo those too,
        // so they go with them into the sync conflict (issue #285).
        if written.contains(gid) {
            crate::sync::undo::forget_unsent(conn, gid)?;
            continue;
        }
        if let Err(why) = crate::sync::undo::abandon(conn, gid)? {
            return Err(Error::new(
                ErrorCode::SyncLinkedUnsent,
                format!(
                    "the unsent writes to the linked workspace '{name}' can't be dropped here, since {why}, so this machine can't connect afresh; nothing was shared or changed. Please report it at https://github.com/Hexsis-LLC/orc-notes/issues, saying what this message says"
                ),
            )
            .with_details(serde_json::json!({
                "workspaces": [name],
                "step": "connect",
                "token_used": false,
                "cant_drop": why,
            })));
        }
    }
    Ok(links)
}

/// The identity whose share this database holds the workspace `gid` by, when
/// this machine sent it: none for one no switch of service set up.
fn shared_by(conn: &Connection, gid: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT machine FROM sync_outbox
              WHERE workspace = ?1 AND (op = ?2 OR json_extract(envelope, '$.body.of') = ?2)
              LIMIT 1",
            [gid, &crate::sync::switch::last(conn, gid)?],
            |row| row.get(0),
        )
        .optional()?)
}

/// The reason this machine records its link of the workspace `id` again
/// with, after a fresh connect to the same service, and whether this machine
/// links it: its own last link's, under one of the identities `former`, or,
/// for the workspace it first shared, why it records one at all.
fn relink_reason(conn: &Connection, id: i64, former: &[String]) -> Result<(String, bool)> {
    let own = crate::sync::links::of(conn, id)?
        .into_iter()
        .rev()
        .find(|link| former.contains(&link.machine));
    let again = || {
        "Connected to the sync service again as a new machine; it holds this workspace as before."
            .to_owned()
    };
    Ok(match own {
        Some(link) => (link.reason.unwrap_or_else(again), true),
        None => (again(), false),
    })
}

/// Records a snapshot of every workspace this machine has that it hasn't
/// shared with the service `service`, in the outbox, in one write by the
/// connected machine `writer`. Before it takes them, it moves this machine's
/// instructions out of the numbers synced workspaces use
/// ([`crate::instruction::renumber_for_sync`]), after backing the database
/// up when it moves any.
///
/// `shown`, when given, is what the person was shown before connecting:
/// a workspace or a renumbering it doesn't list is refused, and nothing is
/// written. `backlog` says what becomes of the operations this machine
/// recorded while it wasn't connected. Connecting writes its settings only
/// after this commits, so a
/// failure or a crash before then leaves the machine unconnected; one after
/// leaves the share committed, and the next connect to `service` shares
/// nothing twice.
///
/// A fresh connect never drops a `workspace.delete` waiting unsent: one is
/// refused with `SYNC_DELETE_UNSENT` (workspace-delete FR-014, FR-015).
pub fn share_all(
    store: &mut crate::Store,
    service: &str,
    writer: crate::sync::scope::Writer,
    shown: Option<&Preview>,
    backlog: &crate::sync::outbox::Backlog,
) -> Result<Shared> {
    share_all_with(store, service, writer, shown, backlog, &[])
}

/// [`share_all`], letting a fresh connect drop the unsent deletes of the
/// workspaces with the global IDs `abandoned`, which a person at a terminal
/// confirmed (`--abandon-deletes`). It checks again in its own transaction,
/// just before the drop, so a delete recorded since the person confirmed is
/// refused with `SYNC_DELETE_UNSENT`.
pub fn share_all_with(
    store: &mut crate::Store,
    service: &str,
    writer: crate::sync::scope::Writer,
    shown: Option<&Preview>,
    backlog: &crate::sync::outbox::Backlog,
    abandoned: &[String],
) -> Result<Shared> {
    share_all_abandoning(store, service, writer, shown, backlog, abandoned, &[])
}

/// [`share_all_with`], letting a fresh connect also drop the unsent writes
/// to the linked workspaces with the global IDs `abandoned_unsent`, which a
/// person at a terminal confirmed (`--abandon-unsent`); any other write to
/// a linked workspace waiting unsent refuses it with `SYNC_LINKED_UNSENT`.
///
/// A fresh connect to a service this machine was on before, under a new
/// identity, sends no snapshot of a linked workspace, the one it first
/// shared included: it records its `workspace.link` of each again, naming
/// its earlier identities there in `former`, so every machine keeps holding
/// the workspace where it did and takes the new identity's writes as this
/// machine's (sync-service FR-041, issue #235).
pub fn share_all_abandoning(
    store: &mut crate::Store,
    service: &str,
    writer: crate::sync::scope::Writer,
    shown: Option<&Preview>,
    backlog: &crate::sync::outbox::Backlog,
    abandoned: &[String],
    abandoned_unsent: &[String],
) -> Result<Shared> {
    use crate::sync::operation::{self, Body, MachineInfo, New, Operation, Writer};
    let dir = store.data_dir();
    let planned = preview(store.connection(), Some(service))?;
    let backup = if planned.renumbered.is_empty() {
        None
    } else {
        Some(store.back_up("renumber")?)
    };
    // Taking back the unsent writes a person abandoned can't be undone, so
    // the database is backed up first, as a renumbering is (the final review
    // of #245, L2).
    let fresh = *backlog == crate::sync::outbox::Backlog::Fresh;
    // Only shared workspaces have anything more to settle on a fresh
    // connect; without them it sends each workspace afresh, and nothing else.
    let linking = crate::sync::SHARING && fresh;
    // So is a share that can't go back into its workspace, which is dropped,
    // or stays behind on the service it reached.
    let abandon_backup = if linking
        && (!taken_back(
            store.connection(),
            service,
            &writer.this.gid,
            abandoned_unsent,
        )?
        .is_empty()
            || crate::sync::left::any_unsent(store.connection())?
            || !abandoned_unsent.is_empty()
                && !crate::sync::left::alone(store.connection())?.is_empty())
    {
        Some(store.back_up("abandon")?)
    } else {
        None
    };
    store.set_writer(Some(writer.clone()));
    store.write(|tx| {
        // Which machine this is, from the moment it connects, so its own
        // instructions are known as its own before any copy takes them in
        // (issue #173).
        crate::instruction::record_this_machine(tx, &writer.this.gid, &writer.this.name)?;
        // A fresh connect forgets what this machine shared with `service`
        // and shares it again; the service had it, so it needs no new say.
        let had: BTreeSet<String> = unshared_rows(tx, None)?
            .into_iter()
            .filter(|(_, gid, _)| {
                tx.query_row(
                    "SELECT 1 FROM sync_state WHERE key = ?1",
                    [format!("shared:{service}:{gid}")],
                    |_| Ok(()),
                )
                .optional()
                .is_ok_and(|found| found.is_some())
            })
            .map(|(_, _, name)| name)
            .collect();
        let machine_had = machine_shared(tx, Some(service))?;
        // The workspaces this machine shared with `service`, before a fresh
        // connect forgets it did: one of them is held there already, so it
        // is linked again rather than sent as a snapshot (round 1 of #245's
        // review, M2).
        let held_there = if linking {
            held_on(tx, service)?
        } else {
            BTreeSet::new()
        };
        // What this machine recorded while it wasn't connected goes first,
        // as the owner's "Disconnecting is a pause" has it; a fresh connect
        // drops what's unsent, which a delete nobody abandoned refuses.
        // The links this machine recorded that never reached the service,
        // which the relink below records again under the new identity, in
        // place of their rows (round 2 of #245's review, M2).
        let mut unsent_links = BTreeSet::new();
        // The linked workspaces this machine wrote to after it left sync,
        // before the renumbering below changes any (issue #285).
        let written = if linking {
            // One that never disconnected, or paused, hasn't kept them yet.
            crate::sync::left::keep(tx)?;
            crate::sync::left::written(tx)?
        } else {
            BTreeSet::new()
        };
        if fresh {
            refuse_unsent_deletes(tx, &dir, abandoned)?;
        }
        if linking {
            refuse_linked_unsent(tx, abandoned_unsent)?;
            if tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM sync_state WHERE key = ?1 AND value <> ?2)",
                [ORDER_SERVICE_KEY, service],
                |row| row.get(0),
            )? {
                refuse_alone(tx, abandoned_unsent)?;
            }
            let taken = taken_back(tx, service, &writer.this.gid, abandoned_unsent)?;
            if !taken.is_empty() && abandon_backup.is_none() {
                return Err(Error::new(
                    ErrorCode::DatabaseBusy,
                    "a write was recorded while connecting, so there's now something to take back that wasn't backed up first; nothing was changed, so connect again",
                ));
            }
            unsent_links = abandon_linked_unsent(tx, &taken, &written)?;
        }
        crate::sync::outbox::settle_backlog(tx, backlog)?;
        // Whether this machine had this identity on `service` before, as on
        // a return there as the identity it had.
        let had_here = crate::sync::identity::service_of(tx, &writer.this.gid)?.as_deref()
            == Some(service);
        // The identity this machine connects as belongs to `service`, kept
        // through a later switch of service (workspace-delete FR-015).
        crate::sync::identity::record(tx, &writer.this.gid, service)?;
        // Back on a service under a new identity, this machine's earlier
        // identities there are this one from now on (issue #235), all but
        // one the service still lists as a machine of its own: every other
        // machine skips that one too, so this machine records and sends only
        // the rest (round 1 of #245's review, M1).
        let earlier = if linking {
            crate::sync::identity::former_on(tx, service, &writer.this.gid)?
        } else {
            Vec::new()
        };
        let former: Vec<String> = earlier
            .iter()
            .filter(|machine| !writer.known.iter().any(|known| known.gid == **machine))
            .cloned()
            .collect();
        let to_share = unshared_rows(tx, Some(service))?;
        let sharing: Vec<i64> = to_share.iter().map(|(id, ..)| *id).collect();
        let renumbered = crate::instruction::renumber_for_sync(tx, &sharing)?;
        ensure_backed_up(&renumbered, backup.as_deref())?;
        let machine = if machine_shared(tx, Some(service))? {
            MachineShare::default()
        } else {
            machine_share(tx, &[])?
        };
        if let Some(shown) = shown {
            let machine_unshown = machine
                .instructions
                .iter()
                .filter(|_| !machine_had)
                .filter(|id| !shown.machine.instructions.contains(id))
                .chain(
                    machine
                        .friction_policies
                        .iter()
                        .filter(|_| !machine_had)
                        .filter(|policy| !shown.machine.friction_policies.contains(policy)),
                )
                .map(String::as_str);
            let unshown: Vec<&str> = to_share
                .iter()
                .map(|(_, _, name)| name.as_str())
                .filter(|name| !had.contains(*name))
                .filter(|name| !shown.workspaces.iter().any(|shown| shown == name))
                .chain(
                    renumbered
                        .iter()
                        .filter(|moved| !shown.renumbered.contains(moved))
                        .map(|moved| moved.from.as_str()),
                )
                .chain(machine_unshown)
                .collect();
            if !unshown.is_empty() {
                return Err(Error::new(
                    ErrorCode::SyncShareUnconfirmed,
                    format!(
                        "connecting would also share or renumber what wasn't shown first: {}; nothing was changed on this machine",
                        unshown.join(", ")
                    ),
                ));
            }
        }
        let known: Vec<MachineInfo> = writer
            .known
            .iter()
            .map(|machine| MachineInfo {
                id: machine.gid.clone(),
                name: machine.name.clone(),
                slot: machine.slot,
            })
            .collect();
        // This machine's own instructions and policies, once, for other
        // machines to show read-only; numbered as the renumbering left them.
        // Its own registered harnesses go with them, and are reason enough
        // to share on their own (ADR 0026), though the confirmation doesn't
        // list them: they name only harnesses.
        let registered = !machine_shared(tx, Some(service))?
            && !crate::harness::own_for_others(tx)?.is_empty();
        if !machine.is_empty() || registered {
            let body = Body {
                scrubbed: None,
                v: operation::BODY_VERSION,
                session: None,
                carry_out: Vec::new(),
                args: take_machine(tx)?,
                new: New::default(),
                writer: Writer {
                    name: writer.this.name.clone(),
                    slot: writer.this.slot,
                    known: known.clone(),
                },
                expect: Default::default(),
                effects: Default::default(),
            };
            crate::sync::outbox::record_with_op(
                tx,
                None,
                Operation::MachineSnapshot(body),
                crate::sync::scope::new_gid(),
            )?;
            tx.execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                rusqlite::params![machine_shared_key(service), crate::clock::now()],
            )?;
        }
        let mut shared = Vec::new();
        let mut relinked = false;
        // The snapshots to send, each with its operation's ID.
        let mut snapshots = Vec::new();
        let own = crate::sync::identity::own(tx, &writer.this.gid)?;
        let listed = if linking { listed_before(&dir)? } else { None };
        // Whether this connect moves this machine from another service,
        // whether it paused there or left sync, so every share it sends
        // names the switches it holds the workspace by (round 1 of #268's
        // review, H3; the extra round, F4).
        let switching = linking
            && crate::sync::identity::previous_service(tx, &writer.this.gid)?
                .is_some_and(|was| was != service);
        // Back on a service it was on before, this machine shares only once
        // it has caught up on what it missed there, so its share carries
        // what the machines that stayed wrote meanwhile (the owner's
        // decision of 2026-12-17): under a new identity, or as the one it
        // had there, so the conflicts its catch-up numbers again there go
        // with the share (round 14 of #268's review, the model's move
        // generator).
        let returning = switching && (!earlier.is_empty() || had_here);
        // The shares still due on `service`, which this machine left before
        // it caught up there: they stay due on its return (issue #279). A
        // connect to another service has forgotten what `service` holds, so
        // none stays due there.
        let still_due: Vec<crate::sync::switch::Due> = if linking {
            let left = crate::sync::left::due(tx)?;
            crate::sync::switch::all_due(tx)?
                .into_iter()
                .filter(|due| held_there.contains(&due.workspace))
                .filter(|due| !left.iter().any(|left| left.workspace == due.workspace))
                .collect()
        } else {
            Vec::new()
        };
        if linking {
            // What this machine waited for on the service it was on goes;
            // the new one's is worked out below.
            crate::sync::awaiting::clear_all(tx)?;
            crate::sync::switch::forget_all_sent(tx)?;
            follow_order_of(tx, service, &writer.this.gid)?;
        }
        for (id, gid, name) in to_share {
            if let Some(due) = still_due.iter().find(|due| due.workspace == gid) {
                crate::sync::switch::record_due(tx, due)?;
                tx.execute(
                    "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                    rusqlite::params![format!("shared:{service}:{gid}"), crate::clock::now()],
                )?;
                shared.push(name);
                continue;
            }
            // Only a workspace `service` held already is linked again: one
            // this machine shared there, or linked there under an earlier
            // identity. Any other is shared as on another service, though
            // this machine was once on this one (round 1 of #245's review,
            // M2).
            if relinks(tx, id, &gid, &earlier, &held_there)? {
                relinked |= !former.is_empty();
                let (reason, linked_here) = relink_reason(tx, id, &earlier)?;
                let op = crate::sync::scope::new_gid();
                // This machine records a row for its new identity exactly
                // when every other database's `links::apply` adds one, so
                // every database lists the same machines (round 2 of #245's
                // review, L3; round 3, L2). A workspace another machine
                // first shared keeps a row for this machine, as its link
                // did. For one this machine first shared, the others hold
                // its owning identity, the one that shared it, and add no
                // row once the link names that identity, or the one it now
                // resolves to, in `former`.
                let first = crate::sync::links::first(tx, id)?;
                let now = crate::sync::scope::time().unwrap_or_else(crate::clock::now);
                let owning = match first {
                    Some(machine) if earlier.contains(&machine) => Some(machine),
                    Some(_) => None,
                    None => {
                        let shared_as = match shared_by(tx, &gid)? {
                            Some(machine) if earlier.contains(&machine) => Some(machine),
                            _ => crate::sync::identity::earlier_identity(
                                tx,
                                &gid,
                                &writer.this.gid,
                                service,
                            )?
                            .or_else(|| earlier.first().cloned()),
                        };
                        // Every other database names the identity that
                        // shared it as the owning machine, so this one does
                        // too, from now on (issue #275).
                        if let Some(owning) = &shared_as {
                            crate::sync::links::add(tx, id, owning, true, None, &now, None)?;
                        }
                        shared_as
                    }
                };
                let adds_row = match owning {
                    Some(owning) => {
                        let now = crate::sync::identity::current_of(tx, &owning)?;
                        !former.contains(&owning) && !former.contains(&now)
                    }
                    None => linked_here,
                };
                if adds_row {
                    for op in &unsent_links {
                        tx.execute(
                            "DELETE FROM workspace_links WHERE workspace_id = ?1 AND op = ?2",
                            rusqlite::params![id, op],
                        )?;
                    }
                    crate::sync::links::add(
                        tx,
                        id,
                        &writer.this.gid,
                        false,
                        Some(&reason),
                        &now,
                        Some(&op),
                    )?;
                }
                crate::sync::links::record_with(
                    tx,
                    operation::Ref {
                        gid: gid.clone(),
                        was: name.clone(),
                    },
                    &reason,
                    former.clone(),
                    op,
                )?;
                tx.execute(
                    "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                    rusqlite::params![format!("shared:{service}:{gid}"), crate::clock::now()],
                )?;
                // What it wrote there since it left sync goes in a share,
                // recorded before its next catch-up applies anything.
                if written.contains(&gid) {
                    crate::sync::switch::record_due(
                        tx,
                        &crate::sync::switch::Due {
                            workspace: gid.clone(),
                            linked: false,
                            prior: Vec::new(),
                        },
                    )?;
                    shared.push(name);
                }
                continue;
            }
            // A workspace linked on another service is shared there only by
            // its owning machine, or, when the old service no longer listed
            // it, by the first machine that linked it among those it did;
            // every other machine waits for that snapshot (sync-service
            // FR-041, AC-036).
            if linking && let Some(sharer) = another_service_sharer(tx, id, &gid, &writer.this.gid, &own, &listed)? {
                // The switches this machine holds the workspace by: the
                // share names them, and a wait keeps the last, so only a
                // share of a switch made from that state is taken (issue
                // #266; the extra round of #268's review, F1, F2).
                let held = crate::sync::switch::held(tx, &gid)?;
                let last = held.last().cloned();
                let prior = if switching { held } else { Vec::new() };
                if own.contains(&sharer) && returning {
                    crate::sync::switch::record_due(
                        tx,
                        &crate::sync::switch::Due {
                            workspace: gid.clone(),
                            linked: true,
                            prior,
                        },
                    )?;
                    tx.execute(
                        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                        rusqlite::params![format!("shared:{service}:{gid}"), crate::clock::now()],
                    )?;
                    shared.push(name);
                    continue;
                }
                if own.contains(&sharer) {
                    tx.execute("DELETE FROM workspace_links WHERE workspace_id = ?1", [id])?;
                    let op = crate::sync::scope::new_gid();
                    crate::sync::awaiting::record(
                        tx,
                        &crate::sync::awaiting::Awaiting {
                            workspace: gid.clone(),
                            machine: None,
                            snapshot: Some(op.clone()),
                            prior: last,
                        },
                    )?;
                    snapshots.push((id, gid, name, op, true, prior));
                } else {
                    crate::sync::awaiting::record(
                        tx,
                        &crate::sync::awaiting::Awaiting {
                            workspace: gid.clone(),
                            machine: Some(machine_name(tx, &sharer, &listed)?),
                            snapshot: None,
                            prior: last,
                        },
                    )?;
                    tx.execute(
                        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                        rusqlite::params![format!("shared:{service}:{gid}"), crate::clock::now()],
                    )?;
                }
                continue;
            }
            // The share of a workspace no other machine links names its
            // switches too, so a machine that took this machine's share of
            // it on the service it leaves, and links it there after this
            // machine left, takes this one on its own return (round 1 of
            // #268's review, H3), and a machine still linking it on a
            // service this machine returns to takes it there (the extra
            // round, F3).
            let prior = if switching {
                crate::sync::switch::held(tx, &gid)?
            } else {
                Vec::new()
            };
            if returning {
                crate::sync::switch::record_due(
                    tx,
                    &crate::sync::switch::Due {
                        workspace: gid.clone(),
                        linked: false,
                        prior,
                    },
                )?;
                tx.execute(
                    "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                    rusqlite::params![format!("shared:{service}:{gid}"), crate::clock::now()],
                )?;
                shared.push(name);
                continue;
            }
            snapshots.push((id, gid, name, crate::sync::scope::new_gid(), false, prior));
        }
        // Back on a service that lists identities this database took as
        // others, as on a return to one it was on, each stays itself here:
        // what named it names the identity that took over from it on the
        // service this machine leaves, so the snapshots below name that one
        // (ADR 0028, issue #266).
        if linking {
            let listed_now: Vec<String> = writer
                .known
                .iter()
                .map(|machine| machine.gid.clone())
                .collect();
            crate::sync::identity::keep_listed_whole(tx, &listed_now)?;
        }
        for (id, gid, name, op, linked, prior) in snapshots {
            record_share(tx, &writer, id, &gid, op, linked, prior)?;
            tx.execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                rusqlite::params![format!("shared:{service}:{gid}"), crate::clock::now()],
            )?;
            // A session that ran on this machine under its identity on a
            // service it was on before, started there or moved there by a
            // resume, stays this machine's here, through a link after the
            // snapshot, while the connect stays a fresh first one (issue
            // #248). Every other database adds no row for it,
            // since this machine owns the workspace. A linked workspace's
            // snapshot can lose to another machine's, so its link waits
            // until this machine's catch-up reaches the first snapshot the
            // service numbered: one link from each machine, so every
            // database holds the same row (round 1 of #265's review, L1).
            if crate::sync::SHARING && !linked {
                crate::sync::links::record_moved(
                    tx,
                    operation::Ref {
                        gid: gid.clone(),
                        was: name.clone(),
                    },
                    id,
                    &writer.this.gid,
                )?;
            }
            shared.push(name);
        }
        // Every other machine takes the identities `former` names as this
        // one only from a link naming them, so this machine does the same:
        // with none sent, it records no successor.
        if relinked {
            for machine in &former {
                crate::sync::identity::record_successor(tx, machine, &writer.this.gid)?;
            }
        }
        crate::sync::locate::record_unlocated(tx)?;
        crate::sync::group::record_unsent(tx)?;
        let mut due = Vec::new();
        let all_due = if crate::sync::SHARING {
            crate::sync::switch::all_due(tx)?
        } else {
            Vec::new()
        };
        for share in all_due {
            let name: Option<String> = tx
                .query_row(
                    "SELECT name FROM workspaces WHERE gid = ?1",
                    [&share.workspace],
                    |row| row.get(0),
                )
                .optional()?;
            due.extend(name);
        }
        Ok(Shared {
            workspaces: shared,
            due,
            machine: machine.clone(),
            renumbered: renumbered.clone(),
            backup: backup.clone(),
            abandon_backup: abandon_backup.clone(),
        })
    })
}

/// Records the share of the workspace `gid` that was due here, `due`, once
/// another machine's share of the same switch has decided it, just before
/// that share replaces it here: written by `writer`, from the workspace as
/// this machine holds it, without what it hasn't had numbered yet, and
/// logged as lost, so it applies as nothing where the service numbers it,
/// after the share that decided it. What it holds beyond that share is a
/// sync conflict there, on every machine, as any later share of the switch
/// is ([`crate::sync::later`]), so nothing this machine wrote before it
/// returned vanishes into only a backup (the owner's decision of
/// 2026-12-17; round 4 of #268's review, N2). Its operation, if the
/// workspace is here.
pub fn record_late_share(
    tx: &Connection,
    writer: &crate::sync::scope::Writer,
    due: &crate::sync::switch::Due,
) -> Result<Option<String>> {
    let Some(id): Option<i64> = tx
        .query_row(
            "SELECT id FROM workspaces WHERE gid = ?1",
            [&due.workspace],
            |row| row.get(0),
        )
        .optional()?
    else {
        return Ok(None);
    };
    let op = crate::sync::scope::new_gid();
    let operation = share_operation(
        tx,
        writer,
        id,
        &due.workspace,
        due.linked,
        due.prior.clone(),
    )?;
    crate::sync::outbox::record_with_op(tx, Some(due.workspace.clone()), operation, op.clone())?;
    crate::sync::awaiting::mark_lost(tx, &op, &due.workspace)?;
    Ok(Some(op))
}

/// [`take`], with the workspace's sync conflicts the service numbered.
pub(crate) fn take_with_conflicts(
    conn: &Connection,
    id: i64,
    gid: &str,
) -> Result<WorkspaceSnapshot> {
    Ok(WorkspaceSnapshot {
        conflicts: shared_conflicts(conn, gid)?,
        ..take(conn, id)?
    })
}

/// Records, written by `writer`, this machine's share of the workspace
/// `left` keeps, as it holds it with what it wrote after it left sync,
/// logged as lost: it applies as nothing where the service numbers it, and
/// what it holds beyond the workspace is a sync conflict on every machine
/// (sync-service FR-041, issue #285).
pub fn record_left_share(
    tx: &Connection,
    writer: &crate::sync::scope::Writer,
    left: &crate::sync::left::Left,
) -> Result<()> {
    let gid = &left.workspace;
    let id: i64 = tx.query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
        row.get(0)
    })?;
    let args = WorkspaceSnapshot {
        left: Some(left.switch.clone()),
        ..take(tx, id)?
    };
    let op = crate::sync::scope::new_gid();
    let operation = snapshot_operation(writer, args);
    crate::sync::outbox::record_with_op(tx, Some(gid.clone()), operation, op.clone())?;
    crate::sync::awaiting::mark_lost(tx, &op, gid)
}

/// The operations of the workspace `gid` this machine applied since the
/// switch `last` it holds the workspace by, or every one when it holds no
/// record of that switch, oldest first, for its share
/// ([`WorkspaceSnapshot::ops`]): shares aside, and those a conflict holds,
/// which the share carries as conflicts.
fn shared_ops(
    tx: &Connection,
    gid: &str,
    last: Option<&String>,
) -> Result<Vec<crate::sync::operation::SharedOp>> {
    let since: i64 = match last {
        Some(last) => tx
            .query_row("SELECT id FROM sync_applied WHERE op = ?1", [last], |row| {
                row.get(0)
            })
            .optional()?
            .unwrap_or(0),
        None => 0,
    };
    let mut stmt = tx.prepare(
        "SELECT op, kind FROM sync_applied
          WHERE workspace = ?1 AND id > ?2
            AND state IN ('applied', 'unconfirmed', 'noop', 'moot', 'dropped')
            AND kind NOT IN ('workspace.snapshot', 'operation.part')
          ORDER BY id",
    )?;
    let ops = stmt
        .query_map(rusqlite::params![gid, since], |row| {
            Ok(crate::sync::operation::SharedOp {
                op: row.get(0)?,
                kind: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ops)
}

/// This machine's share of the workspace `id`, global ID `gid`, written by
/// `writer`, linked or not, naming the switches `prior`, with the
/// workspace's sync conflicts this machine raised on the service.
fn share_operation(
    tx: &Connection,
    writer: &crate::sync::scope::Writer,
    id: i64,
    gid: &str,
    linked: bool,
    prior: Vec<String>,
) -> Result<crate::sync::operation::Operation> {
    if !crate::sync::SHARING {
        return Ok(snapshot_operation(writer, take(tx, id)?));
    }
    let args = WorkspaceSnapshot {
        linked,
        ops: shared_ops(tx, gid, prior.last())?,
        prior,
        conflicts: shared_conflicts(tx, gid)?,
        ..take(tx, id)?
    };
    Ok(snapshot_operation(writer, args))
}

/// The operation of the share `args`, written by `writer`.
fn snapshot_operation(
    writer: &crate::sync::scope::Writer,
    args: WorkspaceSnapshot,
) -> crate::sync::operation::Operation {
    use crate::sync::operation::{self, Body, MachineInfo, New, Operation, Writer};
    let body = Body {
        scrubbed: None,
        v: operation::BODY_VERSION,
        session: None,
        carry_out: Vec::new(),
        args,
        new: New::default(),
        writer: Writer {
            name: writer.this.name.clone(),
            slot: writer.this.slot,
            known: writer
                .known
                .iter()
                .map(|machine| MachineInfo {
                    id: machine.gid.clone(),
                    name: machine.name.clone(),
                    slot: machine.slot,
                })
                .collect(),
        },
        expect: Default::default(),
        effects: Default::default(),
    };
    let mut operation = Operation::WorkspaceSnapshot(body);
    operation.set_body_version();
    operation
}

/// Records this machine's share of the workspace `id`, global ID `gid`, as
/// the operation `op`, written by `writer`: linked or not, naming the
/// switches `prior`, with the workspace's sync conflicts this machine
/// raised on the service ([`WorkspaceSnapshot::conflicts`]). A share naming
/// switches makes this machine hold the workspace by it, unless another
/// machine's share of the switch comes first, which it then takes.
fn record_share(
    tx: &Connection,
    writer: &crate::sync::scope::Writer,
    id: i64,
    gid: &str,
    op: String,
    linked: bool,
    prior: Vec<String>,
) -> Result<()> {
    let switches = prior.clone();
    let operation = share_operation(tx, writer, id, gid, linked, prior)?;
    // Until this machine's catch-up reaches its share, another machine's
    // operation of the workspace that arrives was numbered before it, so
    // the share lacks it, and the workspace is shared again
    // ([`crate::sync::switch::mark_behind`]).
    if !switches.is_empty() {
        crate::sync::switch::took(tx, gid, &switches, &op)?;
        crate::sync::switch::record_sent(tx, gid, &op)?;
    }
    // One operation per workspace, each with its own ID.
    crate::sync::outbox::record_with_op(tx, Some(gid.to_owned()), operation, op)?;
    // Its location and its links follow its snapshot, which replaces the
    // copy's workspace without them (workspace-locations FR-003,
    // sync-service FR-054).
    tx.execute(
        "DELETE FROM sync_state WHERE key IN (?1, ?2)",
        [
            crate::sync::locate::located_key(gid),
            crate::sync::group::sent_key(gid),
        ],
    )?;
    Ok(())
}

/// The sync conflicts of the workspace `gid` a share of it carries: every
/// one unsettled here that the service this machine is on numbered, as
/// those this machine raised as it caught up there before it shared, and
/// every one settled here that it numbered, with its settlement, so each
/// machine that takes the share holds the same conflicts as the machines
/// there (round 14 of #268's review, M-A).
fn shared_conflicts(
    tx: &Connection,
    gid: &str,
) -> Result<Vec<crate::sync::operation::SharedConflict>> {
    let mut shared: Vec<_> = crate::sync::conflicts::unsettled(tx)?
        .into_iter()
        .filter(|conflict| {
            conflict.workspace == gid && !conflict.earlier_service && conflict.number > 0
        })
        .map(|conflict| crate::sync::operation::SharedConflict {
            number: conflict.number,
            op: conflict.op,
            session: conflict.session,
            code: conflict.code,
            message: conflict.message,
            held: conflict.held,
            raised_at: conflict.raised_at,
            settled: None,
        })
        .collect();
    let mut stmt = tx.prepare(
        "SELECT c.number, c.op, s.gid, c.code, c.message, c.held_with, c.raised_at,
                c.settled_at, c.settled_by_op, c.settlement, c.reason
           FROM sync_conflicts c
           JOIN workspaces w ON w.id = c.workspace_id
           LEFT JOIN sessions s ON s.id = c.session_id
          WHERE w.gid = ?1 AND c.seq >= 0 AND c.number > 0 AND c.settled_at IS NOT NULL
          ORDER BY c.number",
    )?;
    let settled = stmt
        .query_map([gid], |row| {
            Ok((
                crate::sync::operation::SharedConflict {
                    number: row.get(0)?,
                    op: row.get(1)?,
                    session: row.get(2)?,
                    code: row.get(3)?,
                    message: row.get(4)?,
                    held: Vec::new(),
                    raised_at: row.get(6)?,
                    settled: Some(crate::sync::operation::SharedSettlement {
                        settled_at: row.get(7)?,
                        by_op: row.get(8)?,
                        settlement: row.get(9)?,
                        reason: row.get(10)?,
                    }),
                },
                row.get::<_, Option<String>>(5)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (mut conflict, held) in settled {
        conflict.held = match held {
            Some(held) => serde_json::from_str(&held)?,
            None => Vec::new(),
        };
        shared.push(conflict);
    }
    Ok(shared)
}

/// Logs the sync conflicts `snapshot` carries, of the workspace `gid` just
/// applied here, each as the machine that shared it holds it: the
/// operations an unsettled one holds are logged held here too, and a
/// settled one is logged settled. One logged here already stays as it is.
fn keep_conflicts(conn: &Connection, gid: &str, snapshot: &WorkspaceSnapshot) -> Result<()> {
    for conflict in &snapshot.conflicts {
        let here: bool = conn
            .query_row(
                "SELECT 1 FROM sync_conflicts WHERE op = ?1 OR number = ?2",
                rusqlite::params![conflict.op, conflict.number],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if here {
            continue;
        }
        let session: Option<i64> = match &conflict.session {
            Some(session) => conn
                .query_row("SELECT id FROM sessions WHERE gid = ?1", [session], |row| {
                    row.get(0)
                })
                .optional()?,
            None => None,
        };
        let settled = conflict.settled.as_ref();
        conn.execute(
            "INSERT INTO sync_conflicts
                 (number, seq, op, workspace_id, session_id, code, message, held_with, raised_at,
                  settled_at, settled_by_op, settlement, reason)
             VALUES (?1, ?1, ?2, (SELECT id FROM workspaces WHERE gid = ?3), ?4, ?5, ?6, ?7, ?8,
                     ?9, ?10, ?11, ?12)",
            rusqlite::params![
                conflict.number,
                conflict.op,
                gid,
                session,
                conflict.code,
                conflict.message,
                serde_json::to_string(&conflict.held)?,
                conflict.raised_at,
                settled.map(|settled| &settled.settled_at),
                settled.and_then(|settled| settled.by_op.as_ref()),
                settled.and_then(|settled| settled.settlement.as_ref()),
                settled.and_then(|settled| settled.reason.as_ref()),
            ],
        )?;
        if settled.is_none() {
            for held in &conflict.held {
                conn.execute(
                    "UPDATE sync_applied SET state = 'conflict' WHERE op = ?1",
                    [&held.op],
                )?;
            }
        }
    }
    Ok(())
}

/// Records the shares this machine kept due on a fresh connect back to a
/// service it was on before ([`crate::sync::switch::Due`]), once it has
/// caught up there, written by `writer`; then shares again each workspace
/// whose share the service numbered after another machine's operation of
/// it ([`crate::sync::switch::mark_behind`]), once the catch-up has reached
/// the share. How many it recorded.
pub fn share_due(tx: &Connection, writer: &crate::sync::scope::Writer) -> Result<usize> {
    let workspace = |gid: &str| -> Result<Option<i64>> {
        Ok(tx
            .query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
                row.get(0)
            })
            .optional()?)
    };
    let mut recorded = 0;
    for due in crate::sync::switch::all_due(tx)? {
        crate::sync::switch::forget_due(tx, &due.workspace)?;
        let Some(id) = workspace(&due.workspace)? else {
            continue;
        };
        let op = crate::sync::scope::new_gid();
        // A linked workspace waits for the first share of this switch the
        // service numbers, this one or another machine's, as a connect from
        // another service has it (sync-service FR-041).
        if due.linked {
            tx.execute("DELETE FROM workspace_links WHERE workspace_id = ?1", [id])?;
            crate::sync::awaiting::record(
                tx,
                &crate::sync::awaiting::Awaiting {
                    workspace: due.workspace.clone(),
                    machine: None,
                    snapshot: Some(op.clone()),
                    prior: due.prior.last().cloned(),
                },
            )?;
        }
        record_share(tx, writer, id, &due.workspace, op, due.linked, due.prior)?;
        // As a connect records it after an unlinked workspace's share.
        if !due.linked {
            let name: String =
                tx.query_row("SELECT name FROM workspaces WHERE id = ?1", [id], |row| {
                    row.get(0)
                })?;
            crate::sync::links::record_moved(
                tx,
                crate::sync::operation::Ref {
                    gid: due.workspace.clone(),
                    was: name,
                },
                id,
                &writer.this.gid,
            )?;
        }
        recorded += 1;
    }
    for gid in crate::sync::switch::behind(tx)? {
        if crate::sync::switch::sent(tx, &gid)?.is_some() {
            continue;
        }
        crate::sync::switch::forget_behind(tx, &gid)?;
        let Some(id) = workspace(&gid)? else {
            continue;
        };
        let prior = crate::sync::switch::held(tx, &gid)?;
        record_share(
            tx,
            writer,
            id,
            &gid,
            crate::sync::scope::new_gid(),
            false,
            prior,
        )?;
        recorded += 1;
    }
    Ok(recorded)
}

/// The names of the workspaces connecting to `service` would share: every
/// workspace this machine has that it hasn't shared with it.
pub fn unshared(conn: &Connection, service: Option<&str>) -> Result<Vec<String>> {
    Ok(unshared_rows(conn, service)?
        .into_iter()
        .map(|(_, _, name)| name)
        .collect())
}

/// The oldest schema whose workspace snapshot this build brings to its own
/// on arrival (workspace-rename FR-016). Machines first connected at schema
/// 7 (0.4.0), so no snapshot was ever written at 6, and no step from 6 is
/// built: it would have to repeat schema 7's migration, which adds the
/// baseline's reopen transitions to baseline workflows.
pub const OLDEST_MIGRATABLE: i64 = 7;

/// Brings `snapshot`, written at `schema`, to this build's schema, one step
/// per schema, as a database of that schema is migrated (ADR 0019), without
/// the links that name nothing. A snapshot from a newer schema, or from one
/// older than [`OLDEST_MIGRATABLE`], is refused, and changes nothing.
pub fn migrate(snapshot: &mut WorkspaceSnapshot, schema: i64) -> Result<()> {
    let current = crate::schema::SCHEMA_VERSION;
    if !(OLDEST_MIGRATABLE..=current).contains(&schema) {
        return Err(Error::new(
            ErrorCode::Storage,
            format!("a snapshot at schema {schema} can't be applied at schema {current}"),
        ));
    }
    for from in schema..current {
        match from {
            7 => step_7_to_8(snapshot)?,
            8 => step_8_to_9(snapshot)?,
            9 => refuse_harnesses(&snapshot.tables, "snapshot")?,
            10 => step_10_to_11(snapshot)?,
            11 => step_11_to_12(snapshot)?,
            12 => step_12_to_13(snapshot)?,
            13 => step_13_to_14(snapshot)?,
            // Schema 15 adds no column: a share's history rows from before
            // carry no `ids`, and a later share's redo holds back as unsure
            // what it can't judge without them, never matching by name
            // (ADR 0030).
            14 => {}
            _ => {
                return Err(Error::new(
                    ErrorCode::Storage,
                    format!("a snapshot at schema {schema} can't be applied at schema {current}"),
                ));
            }
        }
    }
    leave_out_empty_links(snapshot);
    Ok(())
}

/// Leaves out a retro's link to an instruction that names none. Versions up
/// to 0.9.0 sent one for each global, harness, or machine instruction a retro
/// named, and no database takes the row (#376); a copy taken since leaves it
/// out itself. The rest of [`NEEDED`] names rows of the same workspace, which
/// its copy always carries, so a row without one of those is a fault.
fn leave_out_empty_links(snapshot: &mut WorkspaceSnapshot) {
    let links = snapshot
        .tables
        .iter_mut()
        .filter(|table| table.table == "retro_links");
    for links in links {
        let place = |name: &str| links.columns.iter().position(|column| column == name);
        let (Some(kind), Some(instruction)) = (place("kind"), place("instruction_id")) else {
            continue;
        };
        links.rows.retain(|row| {
            let of = |index: usize| row.get(index).unwrap_or(&Value::Null);
            of(kind) != "instruction" || !of(instruction).is_null()
        });
    }
}

/// Brings a machine's share (`machine.snapshot`), written at `schema`, to
/// this build's schema, one step per schema, as [`migrate`] does a
/// workspace's: a share from a newer schema, or from one older than
/// [`OLDEST_MIGRATABLE`], is refused, and changes nothing. A later schema
/// that changes the share's tables adds its step to both.
pub fn migrate_machine(share: &mut MachineSnapshot, schema: i64) -> Result<()> {
    let current = crate::schema::SCHEMA_VERSION;
    if !(OLDEST_MIGRATABLE..=current).contains(&schema) {
        return Err(Error::new(
            ErrorCode::Storage,
            format!("a machine's share at schema {schema} can't be applied at schema {current}"),
        ));
    }
    for from in schema..current {
        match from {
            // Schema 8 changes none of a machine's own tables.
            7 => {}
            // Schema 9 adds two columns to instructions: a share from
            // before carries neither, and its instructions apply on every
            // machine, owned by the machine that shares them.
            8 => refuse_new_columns(&share.tables, 8)?,
            // Schema 10 adds `harnesses`: a share from before carries no
            // registrations, which is right, since schema 9 had none.
            9 => refuse_harnesses(&share.tables, "machine's share")?,
            // Schema 11 adds only tables no share carries.
            10 => {}
            // Schema 12 adds only columns of tables no share carries.
            11 => {}
            // Schema 13 adds only columns of entries and workspaces, which
            // no share carries.
            12 => {}
            // Schema 14 adds only columns of tables no share carries.
            13 => {}
            // Schema 15 changes none of a machine's own tables.
            14 => {}
            _ => {
                return Err(Error::new(
                    ErrorCode::Storage,
                    format!(
                        "a machine's share at schema {schema} can't be applied at schema {current}"
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// Schema 8 only adds `workspace_renames`. A schema 7 snapshot carries no
/// renames, which is right, since schema 7 had none: it applies as it is,
/// with that table empty.
fn step_7_to_8(snapshot: &mut WorkspaceSnapshot) -> Result<()> {
    if snapshot
        .tables
        .iter()
        .any(|table| table.table == "workspace_renames")
    {
        return Err(Error::new(
            ErrorCode::Storage,
            "a snapshot at schema 7 carries workspace_renames, which schema 7 doesn't have",
        ));
    }
    Ok(())
}

/// Schema 9 only adds `instructions.scope_machine` and `owner_machine`. A
/// schema 8 snapshot's workspace instructions carry neither, which is
/// right: a workspace instruction has no machine scope, and the workspace's
/// own machine owns it.
fn step_8_to_9(snapshot: &mut WorkspaceSnapshot) -> Result<()> {
    refuse_new_columns(&snapshot.tables, 8)
}

/// Schema 10 only adds `harnesses` (ADR 0026). A schema 9 snapshot or share
/// carries no registrations, which is right, since schema 9 had none: it
/// applies as it is, with that table empty.
fn refuse_harnesses(tables: &[crate::sync::operation::SnapshotTable], what: &str) -> Result<()> {
    if tables.iter().any(|table| table.table == "harnesses") {
        return Err(Error::new(
            ErrorCode::Storage,
            format!("a {what} at schema 9 carries harnesses, which schema 9 doesn't have"),
        ));
    }
    Ok(())
}

/// Schema 11 only adds tables no snapshot carries: the links come from
/// `workspace.link` operations, and the applied log, the undo log, and the
/// sync conflicts are each machine's own. A schema 10 snapshot applies as
/// it is, linked nowhere.
fn step_10_to_11(snapshot: &mut WorkspaceSnapshot) -> Result<()> {
    let new = [
        "workspace_links",
        "sync_applied",
        "sync_undo",
        "sync_conflicts",
    ];
    if let Some(table) = snapshot
        .tables
        .iter()
        .find(|table| new.contains(&table.table.as_str()))
    {
        return Err(Error::new(
            ErrorCode::Storage,
            format!(
                "a snapshot at schema 10 carries {}, which schema 10 doesn't have",
                table.table
            ),
        ));
    }
    Ok(())
}

/// Schema 12 only adds the time this machine received a row, which each
/// machine stamps for itself: a schema 11 snapshot carries none, and its
/// rows get this machine's time received as they are written.
fn step_11_to_12(snapshot: &mut WorkspaceSnapshot) -> Result<()> {
    let new = [
        ("log_lines", "applied_at"),
        ("friction_occurrences", "applied_at"),
        ("friction_settlements", "applied_at"),
        ("checkpoints", "applied_at"),
        ("retros", "applied_at"),
        ("checkpoint_items", "settled_applied_at"),
    ];
    for table in &snapshot.tables {
        if let Some((name, column)) = new.iter().find(|(name, column)| {
            table.table == *name && table.columns.iter().any(|c| c == column)
        }) {
            return Err(Error::new(
                ErrorCode::Storage,
                format!(
                    "a snapshot at schema 11 carries {name}.{column}, which schema 11 doesn't have"
                ),
            ));
        }
    }
    Ok(())
}

/// Schema 13 only adds an entry's wake trigger, park reason, and deadline,
/// and a workspace's deadline warning (ADR 0029): a schema 12 snapshot
/// carries none, which is right, since schema 12 had none, and its entries
/// arrive with no park on a trigger and no deadline.
fn step_12_to_13(snapshot: &mut WorkspaceSnapshot) -> Result<()> {
    let new = [
        ("entries", "wake_on_id"),
        ("entries", "wake_on_version"),
        ("entry_versions", "wake_on_version"),
        ("entries", "park_reason"),
        ("entries", "deadline_at"),
        ("workspaces", "deadline_warning_secs"),
    ];
    for table in &snapshot.tables {
        if let Some((name, column)) = new.iter().find(|(name, column)| {
            table.table == *name && table.columns.iter().any(|c| c == column)
        }) {
            return Err(Error::new(
                ErrorCode::Storage,
                format!(
                    "a snapshot at schema 12 carries {name}.{column}, which schema 12 doesn't have"
                ),
            ));
        }
    }
    Ok(())
}

/// Schema 14 only adds a log line's declaration that it promises nothing
/// and an entry version's record that its human note was kept unchanged
/// (agent-friction FR-024): a schema 13 snapshot carries neither, and its
/// rows take each column's default, false, as they are written.
fn step_13_to_14(snapshot: &mut WorkspaceSnapshot) -> Result<()> {
    let new = [
        ("log_lines", "no_promise"),
        ("entry_versions", "human_note_unchanged"),
    ];
    for table in &snapshot.tables {
        if let Some((name, column)) = new.iter().find(|(name, column)| {
            table.table == *name && table.columns.iter().any(|c| c == column)
        }) {
            return Err(Error::new(
                ErrorCode::Storage,
                format!(
                    "a snapshot at schema 13 carries {name}.{column}, which schema 13 doesn't have"
                ),
            ));
        }
    }
    Ok(())
}

/// Refuses a snapshot from `schema` whose instructions carry a column only
/// schema 9 has.
fn refuse_new_columns(tables: &[crate::sync::operation::SnapshotTable], schema: i64) -> Result<()> {
    let carries = tables.iter().any(|table| {
        table.table == "instructions"
            && table
                .columns
                .iter()
                .any(|column| column == "scope_machine" || column == "owner_machine")
    });
    if carries {
        return Err(Error::new(
            ErrorCode::Storage,
            format!(
                "a snapshot at schema {schema} carries instructions.scope_machine or owner_machine, which schema {schema} doesn't have"
            ),
        ));
    }
    Ok(())
}

/// The `sync_state` key holding the slot this machine's own instructions
/// are numbered for (sync-service phase 5, FR-035).
const SLOT_NUMBERS: &str = "instruction_slot";

/// Once per slot on a connected machine, moves its own global, harness, and
/// machine instructions to the numbers the slot takes, after a backup, and
/// records a fresh machine share, so the other machines learn the new
/// numbers (sync-service phase 5, FR-035). Returns the moves, none when the
/// numbers already fit. The caller runs it outside a write, with `store`'s
/// writer set to `writer`.
pub fn move_to_slot_numbers(
    store: &mut crate::Store,
    writer: &crate::sync::scope::Writer,
) -> Result<Vec<crate::instruction::Renumbered>> {
    use crate::sync::operation;
    let slot = writer.this.slot;
    let done: Option<String> = store
        .connection()
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [SLOT_NUMBERS],
            |row| row.get(0),
        )
        .optional()?;
    if done.as_deref() == Some(slot.to_string().as_str()) {
        return Ok(Vec::new());
    }
    let off_slot: i64 = store.connection().query_row(
        "SELECT COUNT(*) FROM instructions
          WHERE workspace_id IS NULL AND owner_machine IS NULL
            AND number % 100 != ?1",
        [i64::from(slot) * 10],
        |row| row.get(0),
    )?;
    if off_slot > 0 {
        store.back_up("slot-numbers")?;
    }
    let known: Vec<operation::MachineInfo> = writer
        .known
        .iter()
        .map(|machine| operation::MachineInfo {
            id: machine.gid.clone(),
            name: machine.name.clone(),
            slot: machine.slot,
        })
        .collect();
    // A scoped write, so the share is recorded as this machine's.
    store.write(|tx| {
        let moved = crate::instruction::renumber_to_slot(tx, slot)?;
        if !moved.is_empty() {
            let body = operation::Body {
                v: operation::BODY_VERSION,
                session: None,
                carry_out: Vec::new(),
                args: take_machine(tx)?,
                new: operation::New::default(),
                writer: operation::Writer {
                    name: writer.this.name.clone(),
                    slot,
                    known: known.clone(),
                },
                expect: Default::default(),
                effects: Default::default(),
                scrubbed: None,
            };
            crate::sync::outbox::record_with_op(
                tx,
                None,
                operation::Operation::MachineSnapshot(body),
                crate::sync::scope::new_gid(),
            )?;
        }
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![SLOT_NUMBERS, slot.to_string()],
        )?;
        Ok(moved)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved() -> Vec<crate::instruction::Renumbered> {
        vec![crate::instruction::Renumbered {
            from: "i3".to_owned(),
            to: "i10".to_owned(),
        }]
    }

    #[test]
    fn given_a_renumbering_with_no_backup_before_it_then_it_is_refused() {
        assert!(ensure_backed_up(&moved(), None).is_err());
    }

    #[test]
    fn given_a_renumbering_with_a_backup_before_it_then_it_goes_ahead() {
        assert!(ensure_backed_up(&moved(), Some(std::path::Path::new("backup"))).is_ok());
    }

    /// A reference the schema ties to another column, as a link's kind ties
    /// its instruction, can't become null alone: the row would be refused
    /// where it's applied, and the copy would stop (#376). `workspace_id` is
    /// left out: a workspace's copy always carries its workspace, and a
    /// machine's share only rows that name none.
    #[test]
    fn given_the_schema_when_a_check_ties_a_reference_to_another_column_then_its_row_needs_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::Store::open(dir.path()).unwrap();
        let conn = store.connection();
        let mut tied = Vec::new();
        for (table, _) in TABLES.iter().chain(MACHINE_TABLES) {
            let sql: String = conn
                .query_row(
                    "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [table],
                    |row| row.get(0),
                )
                .unwrap();
            let sql = sql.split_whitespace().collect::<Vec<_>>().join(" ");
            for (column, _, nullable) in references(conn, table).unwrap() {
                let ties = ["IS NULL", "IS NOT NULL"].iter().any(|is| {
                    sql.contains(&format!("({column} {is}) ="))
                        || sql.contains(&format!("= ({column} {is})"))
                });
                if nullable && ties && column != "workspace_id" {
                    tied.push((*table, column));
                }
            }
        }
        tied.sort();
        let mut needed: Vec<(&str, String)> = NEEDED
            .iter()
            .map(|(table, column)| (*table, (*column).to_owned()))
            .collect();
        needed.sort();
        assert_eq!(tied, needed);
    }
}
