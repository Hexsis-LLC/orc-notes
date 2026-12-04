//! Which sync service each of this machine's identities belongs to
//! (workspace-delete FR-015): a `sync_state` key per identity,
//! `identity:<machine id>`, valued with the service's ID. Connecting writes
//! it, a switch of service keeps it, and a machine connected before they
//! existed records its current identity in its first write transaction,
//! and before it sends: never on a read (workspace-delete FR-015, as the
//! orchestrator decided for this track and `workspace-rename`).
//!
//! A machine the admin removed and added again connects under a new
//! identity, while the service still holds the workspaces it shared under
//! the old one as theirs. [`earlier_identity`] finds such a workspace, so a
//! delete, which the service would refuse, is refused here first.

use crate::error::Result;
use crate::sync::settings::Files;
use rusqlite::{Connection, OptionalExtension, Transaction};

/// The `sync_state` key of the identity `machine`.
pub fn key(machine: &str) -> String {
    format!("identity:{machine}")
}

/// Records that the identity `machine` belongs to the service `service`.
pub fn record(tx: &Transaction<'_>, machine: &str, service: &str) -> Result<()> {
    tx.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key(machine), service],
    )?;
    Ok(())
}

/// The service and identity this machine writes as, live or paused, from
/// its `sync.json`.
pub fn current(files: &Files) -> Result<Option<(String, String)>> {
    let settings = files.read()?;
    let paused = settings
        .last_disconnect
        .and_then(|disconnect| disconnect.paused);
    Ok(settings
        .connection
        .or(paused)
        .map(|connection| (connection.service.id, connection.machine.id)))
}

/// Records the current identity, live or paused, under its service when it
/// has no record yet, in the write transaction `tx`: every write's, the
/// delete's, and the one a send opens before sending. The one function both
/// tracks share.
pub fn record_current(tx: &Transaction<'_>, files: &Files) -> Result<()> {
    let Some((service, machine)) = current(files)? else {
        return Ok(());
    };
    tx.execute(
        "INSERT OR IGNORE INTO sync_state (key, value) VALUES (?1, ?2)",
        rusqlite::params![key(&machine), service],
    )?;
    Ok(())
}

/// The earlier identity of this machine the workspace with global ID
/// `workspace` was first shared under on the service `service`, if it
/// wasn't `current`: among the workspace's outbox rows written by an
/// identity of this machine that belongs to `service`, the earliest names
/// another identity. An identity with no record counts as `service`'s; one
/// recorded under another service doesn't count, so a switch of service
/// never trips it.
pub fn earlier_identity(
    conn: &Connection,
    workspace: &str,
    service: &str,
    current: &str,
) -> Result<Option<String>> {
    let earliest: Option<String> = conn
        .query_row(
            "SELECT o.machine FROM sync_outbox o
              WHERE o.workspace = ?1
                AND IFNULL((SELECT value FROM sync_state WHERE key = 'identity:' || o.machine), ?2) = ?2
              ORDER BY o.id LIMIT 1",
            rusqlite::params![workspace, service],
            |row| row.get(0),
        )
        .optional()?;
    Ok(earliest.filter(|machine| machine != current))
}
