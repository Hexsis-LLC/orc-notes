//! Machines (sync-service FR-014): the connected machines this one has met,
//! which the sync service names and numbers by slot, and name-only machines
//! an agent adds with `orcnotes machine add <name> --reason`, which never
//! connect, so an entry's next step can say where it runs (`--runs-on`).
//!
//! A session started on a connected machine records it; on a machine that
//! isn't connected it records none, as every session from before did.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::sync::scope::{self, Machine as ScopeMachine};
use crate::types::Reason;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::json;

/// A machine named by its global ID and name, as an entry's or session's
/// owner names it (sync-service FR-029).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct MachineRef {
    pub id: String,
    pub name: String,
}

/// A machine this one knows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Machine {
    #[serde(skip)]
    pub row: i64,
    /// Its global ID.
    pub id: String,
    pub name: String,
    /// Its slot, for a connected machine.
    pub slot: Option<u8>,
    /// `connected` or `named`.
    pub kind: String,
    /// Why an agent added it, for a name-only machine.
    pub reason: Option<String>,
    pub added_at: String,
}

const SELECT: &str = "SELECT id, gid, name, slot, kind, reason, added_at FROM machines";

fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Machine> {
    Ok(Machine {
        row: row.get(0)?,
        id: row.get(1)?,
        name: row.get(2)?,
        slot: row.get(3)?,
        kind: row.get(4)?,
        reason: row.get(5)?,
        added_at: row.get(6)?,
    })
}

/// Every machine this one knows, by name.
pub fn list(conn: &Connection) -> Result<Vec<Machine>> {
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY name COLLATE NOCASE"))?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The row of a connected machine, added the first time it's met and kept
/// up to date with its name and slot.
fn connected_row(conn: &Connection, machine: &ScopeMachine) -> Result<i64> {
    // A slot of 0 is one this machine doesn't know yet, kept as none.
    let slot = (machine.slot != 0).then_some(machine.slot);
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM machines WHERE gid = ?1",
            [&machine.gid],
            |row| row.get(0),
        )
        .optional()?;
    match existing {
        Some(row) => {
            conn.execute(
                "UPDATE machines SET name = ?2, slot = COALESCE(?3, slot), kind = 'connected' WHERE id = ?1",
                params![row, machine.name, slot],
            )?;
            Ok(row)
        }
        None => {
            conn.execute(
                "INSERT INTO machines (gid, name, slot, kind, added_at) VALUES (?1, ?2, ?3, 'connected', ?4)",
                params![machine.gid, machine.name, slot, clock::now()],
            )?;
            Ok(conn.last_insert_rowid())
        }
    }
}

/// Keeps `machine`, a connected machine, in the machines this one knows,
/// with its name and slot, so what names it by global ID can show its name
/// (sync-service phase 5, FR-036). Returns its row.
pub fn remember(conn: &Connection, machine: &ScopeMachine) -> Result<i64> {
    connected_row(conn, machine)
}

/// The row of the connected machine that writes, or `None` when this
/// machine isn't connected.
pub fn this_machine(conn: &Connection) -> Result<Option<i64>> {
    scope::writer()
        .map(|writer| connected_row(conn, &writer.this))
        .transpose()
}

/// The machine `name` names, ignoring case: a name-only machine, or a
/// connected one the sync service listed; `MACHINE_UNKNOWN` otherwise.
pub fn resolve(conn: &Connection, name: &str) -> Result<i64> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT id FROM machines WHERE name = ?1 COLLATE NOCASE ORDER BY id DESC LIMIT 1",
            [name],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(row) = found {
        return Ok(row);
    }
    if let Some(known) = scope::writer().and_then(|writer| {
        writer
            .known
            .into_iter()
            .find(|machine| machine.name.eq_ignore_ascii_case(name))
    }) {
        return connected_row(conn, &known);
    }
    let names: Vec<String> = list(conn)?
        .into_iter()
        .map(|machine| machine.name)
        .collect();
    Err(Error::new(
        ErrorCode::MachineUnknown,
        format!(
            "no machine is named '{name}' here; use one this machine knows ({}), or name one that never connects with `orcnotes machine add {name} --reason <text>`",
            if names.is_empty() {
                "none yet".to_owned()
            } else {
                names.join(", ")
            }
        ),
    )
    .with_details(json!({ "machine": name, "machines": names })))
}

/// The name of the machine `row`.
pub fn name_of(conn: &Connection, row: i64) -> Result<String> {
    Ok(
        conn.query_row("SELECT name FROM machines WHERE id = ?1", [row], |r| {
            r.get(0)
        })?,
    )
}

/// Adds a name-only machine, which never connects, so a next step can run
/// on it. A name another machine has, ignoring case, is refused.
pub fn add_named(conn: &Connection, name: &str, reason: &Reason) -> Result<Machine> {
    crate::types::validate_name(name, "machine")?;
    let taken = conn
        .query_row(
            "SELECT 1 FROM machines WHERE name = ?1 COLLATE NOCASE",
            [name],
            |_| Ok(()),
        )
        .optional()?
        .is_some()
        || scope::writer().is_some_and(|writer| {
            writer
                .known
                .iter()
                .any(|machine| machine.name.eq_ignore_ascii_case(name))
        });
    if taken {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!("a machine is already named '{name}'; use it with `--runs-on {name}`"),
        ));
    }
    conn.execute(
        "INSERT INTO machines (name, kind, reason, added_at) VALUES (?1, 'named', ?2, ?3)",
        params![name, reason.as_str(), clock::now()],
    )?;
    let row = conn.last_insert_rowid();
    Ok(conn.query_row(&format!("{SELECT} WHERE id = ?1"), [row], from_row)?)
}
