//! A linked workspace on another sync service, before the snapshot that
//! decides its owning machine there (sync-service FR-041, ADR 0027).
//!
//! A fresh connect to another service shares a linked workspace only from
//! its owning machine, or, when the old service no longer listed that
//! machine, from the first machine that linked it among those it still
//! listed. Every machine that holds the workspace then waits: one that sent
//! no snapshot for that machine's, and one that sent one for the first
//! snapshot of it the new service numbered, which its catch-up reaches
//! first. Only a snapshot of this switch counts: one whose `prior` names
//! the switch this machine held the workspace by on the service it left
//! ([`crate::sync::switch`], issue #266). Meanwhile a write to the
//! workspace is refused with
//! `WORKSPACE_NOT_LINKED`. A snapshot that replaces the workspace here is
//! logged, with the backup taken before it and what this machine held that
//! the snapshot lacks. All of it is this machine's own bookkeeping, never
//! sent.

use crate::error::{Error, ErrorCode, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// What a linked workspace waits for here, on the service this machine is
/// on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Awaiting {
    /// The workspace's global ID.
    pub workspace: String,
    /// The machine whose snapshot it waits for, by name, or `None` when this
    /// machine shared it there and waits for the first snapshot its
    /// catch-up reaches.
    pub machine: Option<String>,
    /// The ID of this machine's own snapshot of it, when it shared it.
    pub snapshot: Option<String>,
    /// The switch this machine held the workspace by on the service it left
    /// ([`crate::sync::switch::last`]): only a snapshot whose `prior` names
    /// it is of this switch. `None` in a wait recorded before it was kept,
    /// which takes the first snapshot its catch-up reaches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prior: Option<String>,
    /// Whether the connect that began the wait came back to a service this
    /// machine was on before, after another one (issue #266). Only then is
    /// what this machine holds beyond the share it takes kept, as a later
    /// share of the switch (round 14 of #268's review, H-B); on a first
    /// move it goes to the replacement's backup, as FR-041 has it. `false`
    /// in a wait recorded before it was kept.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub returning: bool,
}

impl Awaiting {
    /// Whether `snapshot` is the share of this switch this wait takes: one,
    /// linked or not, whose `prior` names the switch this machine held the
    /// workspace by, made from the state this machine held. Every other
    /// share applies as nothing here, as one of an earlier switch numbered
    /// before on a service this machine returns to does, which names none
    /// of the switches made since (issue #266; the extra round of #268's
    /// review, F1, F2). A linked share naming no `prior`, from a build of
    /// this track before it, is still taken, as before: no release sent
    /// one (F8).
    pub fn takes(&self, snapshot: &crate::sync::operation::WorkspaceSnapshot) -> bool {
        let Some(held) = &self.prior else {
            return true;
        };
        if snapshot.prior.is_empty() {
            return snapshot.linked;
        }
        crate::sync::switch::follows(&snapshot.prior, held)
    }
}

const PREFIX: &str = "awaiting:";

/// The key under which this machine keeps the ID of its own snapshot of a
/// workspace that another machine's snapshot replaced first: it applies as
/// nothing when its catch-up reaches it.
const LOST_PREFIX: &str = "snapshot_lost:";

/// Records that the workspace `awaiting.workspace` waits.
pub fn record(conn: &Connection, awaiting: &Awaiting) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![
            format!("{PREFIX}{}", awaiting.workspace),
            serde_json::to_string(awaiting)?
        ],
    )?;
    Ok(())
}

/// What the workspace with global ID `gid` waits for, if it waits.
pub fn of(conn: &Connection, gid: &str) -> Result<Option<Awaiting>> {
    let text: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [format!("{PREFIX}{gid}")],
            |row| row.get(0),
        )
        .optional()?;
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

/// The workspace with global ID `gid` waits no longer. When it waited with
/// a snapshot of this machine's own that another machine's replaced,
/// `lost` keeps that snapshot's ID, so it applies as nothing when it comes.
pub fn clear(conn: &Connection, gid: &str, lost: bool) -> Result<()> {
    if lost && let Some(snapshot) = of(conn, gid)?.and_then(|awaiting| awaiting.snapshot) {
        mark_lost(conn, &snapshot, gid)?;
    }
    conn.execute(
        "DELETE FROM sync_state WHERE key = ?1",
        [format!("{PREFIX}{gid}")],
    )?;
    Ok(())
}

/// Logs this machine's own snapshot `op` of the workspace `gid` as lost
/// to another machine's, numbered first, so it applies as nothing when it
/// comes back ([`take_lost`]).
pub fn mark_lost(conn: &Connection, op: &str, gid: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO NOTHING",
        params![format!("{LOST_PREFIX}{op}"), gid],
    )?;
    Ok(())
}

/// Whether this machine's own snapshot `op` lost to another machine's,
/// without forgetting it.
pub fn is_lost(conn: &Connection, op: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM sync_state WHERE key = ?1",
            [format!("{LOST_PREFIX}{op}")],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Whether this machine's own snapshot `op` lost to another machine's,
/// forgetting it: it applies as nothing.
pub fn take_lost(conn: &Connection, op: &str) -> Result<bool> {
    Ok(conn.execute(
        "DELETE FROM sync_state WHERE key = ?1",
        [format!("{LOST_PREFIX}{op}")],
    )? > 0)
}

/// Forgets every workspace's wait, as a fresh connect does before it works
/// out the new service's.
pub fn clear_all(conn: &Connection) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_state WHERE substr(key, 1, ?1) = ?2 OR substr(key, 1, ?3) = ?4",
        params![
            PREFIX.len() as i64,
            PREFIX,
            LOST_PREFIX.len() as i64,
            LOST_PREFIX
        ],
    )?;
    Ok(())
}

/// The refusal of a write to the workspace with global ID `gid` while it
/// waits here, if it does: `WORKSPACE_NOT_LINKED`, naming the machine it
/// waits for.
pub fn refusal(conn: &Connection, gid: &str) -> Result<Option<Error>> {
    let name = || -> Result<String> {
        Ok(conn
            .query_row("SELECT name FROM workspaces WHERE gid = ?1", [gid], |row| {
                row.get(0)
            })
            .optional()?
            .unwrap_or_else(|| gid.to_owned()))
    };
    // Back on a service this machine was on before, its share waits until
    // it has caught up there (the owner's decision of 2026-12-17).
    if crate::sync::switch::due(conn, gid)?.is_some() {
        let name = name()?;
        return Ok(Some(
            Error::new(
                ErrorCode::WorkspaceNotLinked,
                format!(
                    "this machine shares the workspace '{name}' with this sync service once it has caught up on what the other machines wrote there while it was away, so nothing was written. Run `orcnotes sync now`, then write again"
                ),
            )
            .with_details(serde_json::json!({
                "workspace": name,
                "machine": null,
                "waiting_for": "catch_up",
            })),
        ));
    }
    let Some(awaiting) = of(conn, gid)? else {
        return Ok(None);
    };
    let name = name()?;
    let message = match &awaiting.machine {
        Some(machine) => format!(
            "the workspace '{name}' is linked here, but on this sync service it waits for {machine}'s snapshot of it, which decides where every machine holds it, so nothing was written. Run `orcnotes sync now` once {machine} has connected to this service, then write again"
        ),
        None => format!(
            "this machine shared the linked workspace '{name}' with this sync service, and a write to it waits until this machine's catch-up reaches the first snapshot of it the service numbered, which decides its owning machine there, so nothing was written. Run `orcnotes sync now`, then write again"
        ),
    };
    Ok(Some(
        Error::new(ErrorCode::WorkspaceNotLinked, message).with_details(serde_json::json!({
            "workspace": name,
            "machine": awaiting.machine,
            "waiting_for": "snapshot",
        })),
    ))
}

/// A snapshot that replaced a workspace here on another service, logged
/// with the backup taken before it and three counts of what this machine
/// held that the snapshot lacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replaced {
    /// The workspace, by name, as the snapshot names it.
    pub workspace: String,
    /// The machine whose snapshot it was, by name.
    pub machine: String,
    /// The backup of this machine's database taken first.
    pub backup: String,
    /// The workspace's rows here with a global ID that the snapshot lacks.
    pub rows: i64,
    /// The operations whose IDs the workspace's history rows here carry
    /// that no history row in the snapshot carries.
    pub operations: i64,
    /// The checkpoint items settled here that the snapshot holds unsettled,
    /// which come back pending.
    pub settled_items: i64,
    /// The service's `seq` of the snapshot.
    pub seq: i64,
    /// When this machine replaced it.
    pub at: String,
    /// What the three counts count, by global ID or operation ID, so a
    /// later replacement counts again what's still lacked
    /// ([`recount_replaced`]). A replacement logged before these were kept
    /// has none, and keeps its counts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lacked_rows: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lacked_operations: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsettled_items: Vec<String>,
}

const REPLACED_PREFIX: &str = "replaced:";

/// Counts again what each replacement of the workspace with global ID `gid`
/// logged here lacked, once another snapshot has replaced it: a later share
/// of the same switch may hold what an earlier one lacked, as one sent
/// again after a write the first lacked, so `sync status` reports only
/// what's still lacked (round 4 of #268's review, N3).
pub fn recount_replaced(conn: &Connection, gid: &str) -> Result<()> {
    let logged: Vec<(String, String)> = {
        let mut stmt = conn.prepare(
            "SELECT key, value FROM sync_state WHERE substr(key, 1, ?1) = ?2 ORDER BY rowid",
        )?;
        let prefix = format!("{REPLACED_PREFIX}{gid}:");
        stmt.query_map(params![prefix.len() as i64, prefix], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    for (key, text) in logged {
        let Ok(mut replaced) = serde_json::from_str::<Replaced>(&text) else {
            continue;
        };
        let set = |ids: &[String]| {
            ids.iter()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
        };
        let (rows, operations, settled_items) = crate::sync::snapshot::still_lacked(
            conn,
            gid,
            &set(&replaced.lacked_rows),
            &set(&replaced.lacked_operations),
            &set(&replaced.unsettled_items),
        )?;
        if !replaced.lacked_rows.is_empty() {
            replaced.rows = rows;
        }
        if !replaced.lacked_operations.is_empty() {
            replaced.operations = operations;
        }
        if !replaced.unsettled_items.is_empty() {
            replaced.settled_items = settled_items;
        }
        conn.execute(
            "UPDATE sync_state SET value = ?2 WHERE key = ?1",
            params![key, serde_json::to_string(&replaced)?],
        )?;
    }
    Ok(())
}

/// Logs `replaced`, of the workspace with global ID `gid`.
pub fn log_replaced(conn: &Connection, gid: &str, replaced: &Replaced) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![
            format!("{REPLACED_PREFIX}{gid}:{}", replaced.seq),
            serde_json::to_string(replaced)?
        ],
    )?;
    Ok(())
}

/// Forgets every replacement logged here, as a switch to another service
/// does: `sync status` lists those since the last switch (#251's review,
/// L5).
pub fn forget_replaced(conn: &Connection) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_state WHERE substr(key, 1, ?1) = ?2",
        params![REPLACED_PREFIX.len() as i64, REPLACED_PREFIX],
    )?;
    Ok(())
}

/// Every replacement logged here since the last switch of service, oldest
/// first.
pub fn replaced(conn: &Connection) -> Result<Vec<Replaced>> {
    let mut stmt =
        conn.prepare("SELECT value FROM sync_state WHERE substr(key, 1, ?1) = ?2 ORDER BY rowid")?;
    let texts = stmt
        .query_map(
            params![REPLACED_PREFIX.len() as i64, REPLACED_PREFIX],
            |row| row.get::<_, String>(0),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(texts
        .iter()
        .filter_map(|text| serde_json::from_str(text).ok())
        .collect())
}

const FORMER_OWNER_PREFIX: &str = "former_owner:";

/// Records that the machine named `machine` owned the workspace with global
/// ID `gid` on a service this machine was on before: a reference qualified
/// with it still resolves to the workspace here.
pub fn record_former_owner(conn: &Connection, gid: &str, machine: &str) -> Result<()> {
    let mut owners = former_owners(conn, gid)?;
    if owners
        .iter()
        .any(|owner| owner.to_lowercase() == machine.to_lowercase())
    {
        return Ok(());
    }
    owners.push(machine.to_owned());
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![
            format!("{FORMER_OWNER_PREFIX}{gid}"),
            serde_json::to_string(&owners)?
        ],
    )?;
    Ok(())
}

/// The machines, by name, that owned the workspace with global ID `gid` on
/// a service this machine was on before.
pub fn former_owners(conn: &Connection, gid: &str) -> Result<Vec<String>> {
    let text: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [format!("{FORMER_OWNER_PREFIX}{gid}")],
            |row| row.get(0),
        )
        .optional()?;
    Ok(text
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}
