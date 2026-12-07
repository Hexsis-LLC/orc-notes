//! Sending each workspace's location to the other machines
//! (workspace-locations FR-003): a connected or paused machine records a
//! `workspace.locate` for every workspace whose location it hasn't recorded
//! under its connection, so the other machines can show where it lives.
//!
//! It keeps what it recorded under `located:<workspace global ID>` in
//! `sync_state`, as `<kind>:<path>`. A fresh first connect forgets those keys
//! with the `shared:` ones, and connecting forgets each shared workspace's,
//! so its location follows its snapshot.

use crate::error::Result;
use crate::sync::operation::{self, Body, MachineInfo, New, Operation, Ref, WorkspaceLocate};
use crate::sync::scope;
use crate::workspace;
use rusqlite::{OptionalExtension, Transaction, params};

/// The `sync_state` key of what this machine last recorded as the location
/// of the workspace with global ID `gid`.
pub fn located_key(gid: &str) -> String {
    format!("located:{gid}")
}

/// Records a `workspace.locate`, in the write in progress, for each of this
/// machine's own workspaces whose location differs from the one it last
/// recorded, each after the operations already recorded and with its own
/// operation ID. Outside a connected or paused machine's write it records
/// nothing. A workspace received from another machine is left out: where a
/// checkout linked to one lives is for sync phase 4 (#115) to send.
pub fn record_unlocated(tx: &Transaction<'_>) -> Result<()> {
    let Some(writer) = scope::writer() else {
        return Ok(());
    };
    for found in workspace::list(tx)? {
        let Some(location) = workspace::location(tx, &found)? else {
            continue;
        };
        let Some(gid) = workspace::gid(tx, &found)? else {
            continue;
        };
        let received: Option<String> = tx.query_row(
            "SELECT received_at FROM workspaces WHERE id = ?1",
            [found.id],
            |row| row.get(0),
        )?;
        if received.is_some() {
            continue;
        }
        let value = format!("{}:{}", location.kind.as_str(), location.path);
        let recorded: Option<String> = tx
            .query_row(
                "SELECT value FROM sync_state WHERE key = ?1",
                [located_key(&gid)],
                |row| row.get(0),
            )
            .optional()?;
        if recorded.as_deref() == Some(value.as_str()) {
            continue;
        }
        let body = Body {
            v: operation::BODY_VERSION,
            session: None,
            carry_out: Vec::new(),
            scrubbed: None,
            args: WorkspaceLocate {
                workspace: Ref {
                    gid: gid.clone(),
                    was: found.name.clone(),
                },
                path: location.path.clone(),
                kind: location.kind,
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
        crate::sync::outbox::record_with_op(
            tx,
            Some(gid.clone()),
            Operation::WorkspaceLocate(body),
            scope::new_gid(),
        )?;
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![located_key(&gid), value],
        )?;
    }
    Ok(())
}
