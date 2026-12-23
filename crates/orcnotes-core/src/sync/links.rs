//! The machines that link each workspace (sync-service FR-040, ADR 0027).
//!
//! Every database that holds a workspace, this machine's own or a read-only
//! copy of another's, keeps the machines that link it in `workspace_links`,
//! from the `workspace.link` operations in the service's order. The machine
//! that first shared a workspace counts as linked without a row where the
//! workspace is its own or in its copy; a machine that links the workspace
//! keeps a row for it, with `first` set, since it no longer holds its copy.

use crate::error::Result;
use crate::semver;
use crate::sync::operation::{self, Body, MachineInfo, New, Operation, Ref, WorkspaceLink};
use crate::sync::scope;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

/// The release from which machines may own or link a linked workspace
/// (sync-service FR-050): an older build keeps no undo log, so it couldn't
/// rewind its own writes beneath another machine's.
pub const LINKED_RELEASE: &str = "0.7.0";

/// The oldest version a machine that owns or links a linked workspace may
/// last have reported, for a build on version `this`: [`LINKED_RELEASE`],
/// or `this` itself while it's older, so builds made before the release
/// still link each other.
pub fn needed(this: &str) -> &str {
    if semver::is_newer(LINKED_RELEASE, this) {
        this
    } else {
        LINKED_RELEASE
    }
}

/// Whether a machine that last reported version `reported` has to update
/// before a build on version `this` links a workspace it owns or links
/// (sync-service FR-050). A report that isn't a version can't be shown to
/// be new enough, so it has to (review round 1 of PR #264, L3).
pub fn update_required(reported: &str, this: &str) -> bool {
    match semver::Version::parse(reported) {
        Some(_) => semver::is_newer(needed(this), reported),
        None => true,
    }
}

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
    if !super::SHARING {
        return Ok(Vec::new());
    }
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
    // The workspace's owning machine, under a new identity, links it again
    // after a fresh connect, which its own database records no row for:
    // neither does any other, so every database lists the same machines
    // (round 1 of #245's review, L1).
    if let Some(owner) = owner(conn, workspace_id)?
        && crate::sync::identity::same_machine(conn, machine, &owner)?
    {
        return Ok(false);
    }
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

/// The key in a copy's `sync_state` that holds the ID of the machine the
/// copy is of, which owns the workspaces it holds without a first link.
pub const COPY_MACHINE: &str = "copy_machine";

/// The owning machine of the workspace `workspace_id`, as this database
/// holds it: the machine that first shared it, or, for one it holds
/// without that, the machine whose copy this database is, or this machine.
fn owner(conn: &Connection, workspace_id: i64) -> Result<Option<String>> {
    if let Some(first) = first(conn, workspace_id)? {
        return Ok(Some(first));
    }
    let mut stmt = conn.prepare("SELECT value FROM sync_state WHERE key = ?1")?;
    for key in [COPY_MACHINE, crate::instruction::THIS_MACHINE] {
        if let Some(machine) = stmt
            .query_row([key], |row| row.get::<_, String>(0))
            .optional()?
        {
            return Ok(Some(machine));
        }
    }
    Ok(None)
}

/// Records this machine's `workspace.link` of `workspace`, and why, in the
/// write in progress, so it's sent as every write is. Outside a connected
/// machine's write it records nothing.
pub fn record(tx: &Connection, workspace: Ref, reason: &str) -> Result<()> {
    let Some(op) = scope::op() else {
        return Ok(());
    };
    record_with(tx, workspace, reason, Vec::new(), op)
}

/// [`record`] as the operation `op`, naming this machine's earlier
/// identities on the service in `former`: a fresh connect to the same
/// service records each linked workspace's link again so, one operation
/// each (sync-service FR-041, issue #235). The body is at version 2 with
/// `former`, and at 1 without it.
pub fn record_with(
    tx: &Connection,
    workspace: Ref,
    reason: &str,
    former: Vec<String>,
    op: String,
) -> Result<()> {
    let Some(writer) = scope::writer() else {
        return Ok(());
    };
    let gid = workspace.gid.clone();
    let mut operation = Operation::WorkspaceLink(Body {
        v: operation::BODY_VERSION,
        session: None,
        carry_out: Vec::new(),
        scrubbed: None,
        args: WorkspaceLink {
            workspace,
            reason: reason.to_owned(),
            former,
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
    });
    operation.set_body_version();
    crate::sync::outbox::record_with_op(tx, Some(gid), operation, op)?;
    Ok(())
}

/// Why this machine links a workspace it shared on this service when the
/// link only names, in `former`, its identities on other services that
/// sessions in the workspace ran on.
pub const MOVED_SESSIONS_REASON: &str = "Shared on this sync service; sessions that ran on this machine under its identity on another sync service still run here.";

/// Records this machine's `workspace.link` of the workspace `workspace`,
/// its row `id`, naming in `former` this machine's identities on other
/// services that a session in it runs on, once its snapshot decides where
/// every machine holds it on this service, and nothing when there are none.
/// So a session that ran on this machine under its identity on a service
/// it was on before, started there or moved there by a resume, stays this
/// machine's here: every database that applies the link takes that
/// identity as this machine `this` (sync-service FR-041, issue #248).
pub fn record_moved(tx: &Connection, workspace: Ref, id: i64, this: &str) -> Result<()> {
    let moved = crate::sync::identity::moved_onto_other_services(tx, id, this)?;
    if moved.is_empty() {
        return Ok(());
    }
    record_with(
        tx,
        workspace,
        MOVED_SESSIONS_REASON,
        moved,
        scope::new_gid(),
    )
}

/// Applies the `former` of another machine's `workspace.link`, written by
/// `machine`, which knew the machines `known` as the service listed them:
/// each former identity is `machine` now, in this database, its own or a
/// copy (issue #235). A former identity that is `machine` itself, or that
/// the service still listed beside it, is another machine, and passed over,
/// so every reader reaches the same verdict from the operation alone.
pub fn apply_former(
    conn: &Connection,
    machine: &str,
    former: &[String],
    known: &[MachineInfo],
) -> Result<()> {
    for former in former {
        if former == machine || known.iter().any(|known| &known.id == former) {
            continue;
        }
        crate::sync::identity::record_successor(conn, former, machine)?;
    }
    Ok(())
}
