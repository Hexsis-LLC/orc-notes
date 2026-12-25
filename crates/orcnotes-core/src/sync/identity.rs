//! Which service each of this machine's identities belongs to, so a
//! workspace this machine first shared under an earlier identity can be told
//! apart (workspace-rename FR-004, workspace-delete FR-015).
//!
//! The admin can remove a machine and add it again, which gives it a new
//! identity on the same service, while the service still holds the
//! workspace's operations under the old one, and takes a workspace's name
//! and its delete only from the identity that first sent them. A machine
//! keeps, per identity, a `sync_state` key `identity:<machine id>` whose
//! value is the service's ID. A write records it, connected or paused, in
//! its own transaction, as connecting does, and so does a send before it
//! reaches the network. Reading `sync.json` records nothing. The keys are
//! kept through a switch of service, unlike the `shared:` keys.

use crate::error::Result;
use crate::sync::settings::Files;
use rusqlite::{Connection, OptionalExtension};

/// The `sync_state` key of the identity `machine`.
pub fn key(machine: &str) -> String {
    format!("identity:{machine}")
}

/// Records that the identity `machine` belongs to the service `service`. An
/// identity belongs to one service, which gave it, so a recorded one is
/// left as it is.
pub fn record(conn: &Connection, machine: &str, service: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO NOTHING",
        rusqlite::params![key(machine), service],
    )?;
    Ok(())
}

/// The service the identity `machine` belongs to, or `None` when it has no
/// record.
pub fn service_of(conn: &Connection, machine: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [key(machine)],
            |row| row.get(0),
        )
        .optional()?)
}

/// The earlier identity of this machine that first shared the workspace
/// `workspace` (its global ID) with the current service, or `None` when the
/// current identity did, or the workspace has no outbox row on it.
///
/// An identity of the current service is the current identity, one recorded
/// with the current service's ID, or one with no record, which counts as the
/// current service's: that can refuse what the service would take, but never
/// lets through what it would refuse. Of the workspace's outbox rows written
/// by such identities, the earliest decides; rows written by an identity on
/// another service are passed over, so a switch of service never counts.
pub fn earlier_identity(
    conn: &Connection,
    workspace: &str,
    current_machine: &str,
    current_service: &str,
) -> Result<Option<String>> {
    let mut stmt =
        conn.prepare("SELECT machine FROM sync_outbox WHERE workspace = ?1 ORDER BY id")?;
    let machines = stmt
        .query_map([workspace], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for machine in machines {
        if machine == current_machine {
            return Ok(None);
        }
        match service_of(conn, &machine)? {
            Some(service) if service != current_service => continue,
            _ => return Ok(Some(machine)),
        }
    }
    Ok(None)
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
/// has no record yet, in the write transaction `tx`: the CLI's writes', the
/// delete's, and the one a send opens before sending (workspace-delete
/// FR-015).
pub fn record_current(tx: &Connection, files: &Files) -> Result<()> {
    let Some((service, machine)) = current(files)? else {
        return Ok(());
    };
    record(tx, &machine, &service)
}

/// Every identity this machine has recorded, `current` among them: an
/// operation one of them wrote, relayed back, is this machine's own, its
/// earlier identities' included (issue #235).
pub fn own(conn: &Connection, current: &str) -> Result<std::collections::HashSet<String>> {
    let mut stmt = conn.prepare(
        "SELECT substr(key, length('identity:') + 1) FROM sync_state WHERE key LIKE 'identity:%'",
    )?;
    let mut own = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<std::collections::HashSet<_>>>()?;
    own.insert(current.to_owned());
    Ok(own)
}
