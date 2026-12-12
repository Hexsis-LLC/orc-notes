//! The machines that link each workspace (sync-service FR-040, ADR 0027).
//!
//! Every database that holds a workspace, this machine's own or a read-only
//! copy of another's, keeps the machines that link it in `workspace_links`,
//! from the `workspace.link` operations in the service's order. The machine
//! that first shared a workspace counts as linked without a row where the
//! workspace is its own or in its copy; a machine that links the workspace
//! keeps a row for it, with `first` set, since it no longer holds its copy.

use crate::error::Result;
use crate::sync::operation::{self, Body, MachineInfo, New, Operation, Ref, WorkspaceLink};
use crate::sync::scope;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Serialize;

/// A machine that links a workspace, by its global ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub machine: String,
    /// Whether it's the machine that first shared the workspace.
    pub first: bool,
    pub reason: Option<String>,
    pub linked_at: String,
}

/// Records that `machine` links the workspace `workspace_id`, unless it
/// already does: whether it added the link.
pub fn add(
    conn: &Connection,
    workspace_id: i64,
    machine: &str,
    first: bool,
    reason: Option<&str>,
    linked_at: &str,
    op: Option<&str>,
) -> Result<bool> {
    let added = conn.execute(
        "INSERT INTO workspace_links (workspace_id, machine, first, reason, linked_at, op)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(workspace_id, machine) DO NOTHING",
        params![workspace_id, machine, first, reason, linked_at, op],
    )?;
    Ok(added > 0)
}

/// Every machine that has a row linking `workspace_id`, the machine that
/// first shared it first, then in the order they linked.
pub fn of(conn: &Connection, workspace_id: i64) -> Result<Vec<Link>> {
    let mut stmt = conn.prepare(
        "SELECT machine, first, reason, linked_at FROM workspace_links
          WHERE workspace_id = ?1 ORDER BY first DESC, id",
    )?;
    let links = stmt
        .query_map([workspace_id], |row| {
            Ok(Link {
                machine: row.get(0)?,
                first: row.get(1)?,
                reason: row.get(2)?,
                linked_at: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(links)
}

/// The machine that first shared `workspace_id`, when a machine that links
/// it holds it: `None` for a workspace this database's machine made.
pub fn first(conn: &Connection, workspace_id: i64) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT machine FROM workspace_links WHERE workspace_id = ?1 AND first = 1",
            [workspace_id],
            |row| row.get(0),
        )
        .optional()?)
}

/// Applies another machine's `workspace.link` of the workspace with global
/// ID `gid`, written at `at`: that machine links it from now on. A database
/// that doesn't hold the workspace applies it as nothing. Whether it added
/// the link.
pub fn apply(
    conn: &Connection,
    gid: &str,
    machine: &str,
    reason: &str,
    at: &str,
    op: &str,
) -> Result<bool> {
    let Some(workspace_id) = conn
        .query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
            row.get::<_, i64>(0)
        })
        .optional()?
    else {
        return Ok(false);
    };
    add(
        conn,
        workspace_id,
        machine,
        false,
        Some(reason),
        at,
        Some(op),
    )
}

/// Records this machine's `workspace.link` of `workspace`, and why, in the
/// write in progress, so it's sent as every write is. Outside a connected
/// machine's write it records nothing.
pub fn record(tx: &Transaction<'_>, workspace: Ref, reason: &str) -> Result<()> {
    let Some(writer) = scope::writer() else {
        return Ok(());
    };
    let gid = workspace.gid.clone();
    let body = Body {
        v: operation::BODY_VERSION,
        session: None,
        carry_out: Vec::new(),
        scrubbed: None,
        args: WorkspaceLink {
            workspace,
            reason: reason.to_owned(),
        },
        new: New::default(),
        writer: operation::Writer {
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
    crate::sync::outbox::record(tx, Some(gid), Operation::WorkspaceLink(body))?;
    Ok(())
}
