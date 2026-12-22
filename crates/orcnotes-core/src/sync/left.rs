//! What this machine keeps of each linked workspace as it leaves sync, so
//! what it writes there afterwards reaches the others once it joins the
//! same service again (sync-service FR-041, issue #285).
//!
//! A machine that leaves records nothing to send. It keeps, under the
//! `sync_state` key `left:<gid>`, the workspace without its operations the
//! service hadn't sent back, the state every machine shares. Joining the
//! same service again makes a share of each workspace it wrote to since due
//! ([`crate::sync::switch::Due`]). Before the next catch-up applies
//! anything, that share is recorded from the workspace as this machine
//! holds it ([`crate::sync::snapshot::record_left_share`]), and the
//! workspace goes back to the state kept ([`restore`]). Every machine then
//! raises what the share holds beyond the workspace as a sync conflict
//! ([`crate::sync::later`]). It's this machine's own bookkeeping, never
//! sent.

use crate::error::Result;
use crate::sync::operation::WorkspaceSnapshot;
use crate::sync::{links, snapshot, switch, undo};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const PREFIX: &str = "left:";

/// A linked workspace as this machine left sync.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Left {
    /// The workspace's global ID.
    pub workspace: String,
    /// The switch this machine held it by ([`switch::last`]).
    pub switch: String,
    /// The database schema both snapshots are at.
    schema: i64,
    /// The workspace without this machine's operations the service hadn't
    /// sent back, with its sync conflicts.
    base: WorkspaceSnapshot,
    /// The workspace as this machine held it, when that isn't `base`.
    held: Option<WorkspaceSnapshot>,
}

/// Keeps each workspace linked here as this machine leaves sync, in the
/// transaction that ends what it waited for. One kept before stays, since
/// this machine never caught up in between, and so does one whose share for
/// a switch of service is still due, which carries what it writes. One
/// whose operations can't be taken back is left out: its sync stops at the
/// next arrival, and says so.
pub fn keep(conn: &Connection) -> Result<()> {
    let workspaces: Vec<(i64, String)> = conn
        .prepare("SELECT id, gid FROM workspaces ORDER BY id")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, gid) in workspaces {
        if links::of(conn, id)?.is_empty()
            || of(conn, &gid)?.is_some()
            || switch::due(conn, &gid)?.is_some()
        {
            continue;
        }
        let held = snapshot::take(conn, id)?;
        conn.execute_batch("SAVEPOINT orcnotes_left")?;
        let base = match undo::rewind(conn, &gid) {
            Ok(Ok(_)) => snapshot::take_with_conflicts(conn, id, &gid).map(Some),
            Ok(Err(_)) => Ok(None),
            Err(error) => Err(error),
        };
        conn.execute_batch("ROLLBACK TO orcnotes_left; RELEASE orcnotes_left")?;
        let Some(base) = base? else {
            continue;
        };
        let left = Left {
            switch: switch::last(conn, &gid)?,
            schema: crate::schema::SCHEMA_VERSION,
            held: (held.tables != base.tables).then_some(held),
            base,
            workspace: gid,
        };
        conn.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
            params![
                format!("{PREFIX}{}", left.workspace),
                serde_json::to_string(&left)?
            ],
        )?;
    }
    Ok(())
}

/// What this machine kept of the workspace `gid` as it left sync, at this
/// build's schema, if it kept anything.
pub fn of(conn: &Connection, gid: &str) -> Result<Option<Left>> {
    let text: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [format!("{PREFIX}{gid}")],
            |row| row.get(0),
        )
        .optional()?;
    let Some(text) = text else {
        return Ok(None);
    };
    let mut left: Left = serde_json::from_str(&text)?;
    snapshot::migrate(&mut left.base, left.schema)?;
    if let Some(held) = &mut left.held {
        snapshot::migrate(held, left.schema)?;
    }
    left.schema = crate::schema::SCHEMA_VERSION;
    Ok(Some(left))
}

/// The workspaces, by global ID, this machine wrote to since it left sync:
/// those it no longer holds as it did.
pub fn written(conn: &Connection) -> Result<BTreeSet<String>> {
    let workspaces: Vec<(i64, String)> = conn
        .prepare("SELECT id, gid FROM workspaces")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut written = BTreeSet::new();
    for (id, gid) in workspaces {
        if let Some(left) = of(conn, &gid)?
            && snapshot::take(conn, id)?.tables != left.held.as_ref().unwrap_or(&left.base).tables
        {
            written.insert(gid);
        }
    }
    Ok(written)
}

/// The workspaces whose share is due now that this machine has joined the
/// service it left again: each it kept and wrote to since.
pub fn due(conn: &Connection) -> Result<Vec<Left>> {
    let mut left = Vec::new();
    for due in switch::all_due(conn)? {
        left.extend(of(conn, &due.workspace)?);
    }
    Ok(left)
}

/// Forgets what this machine kept of every workspace but `rejoined`.
pub fn forget_but(conn: &Connection, rejoined: &BTreeSet<String>) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_state
          WHERE substr(key, 1, ?1) = ?2
            AND substr(key, ?1 + 1) NOT IN (SELECT value FROM json_each(?3))",
        params![
            PREFIX.len() as i64,
            PREFIX,
            serde_json::to_string(rejoined)?
        ],
    )?;
    Ok(())
}

/// Puts the workspace back as `left` keeps it, with the sync conflicts and
/// the links it had, once the share of what this machine wrote since is
/// recorded: this machine's operations of it the service hasn't sent back,
/// to be applied again on top.
pub fn restore(conn: &Connection, left: &Left) -> Result<Vec<undo::Unconfirmed>> {
    let gid = &left.workspace;
    let unconfirmed = undo::unconfirmed(conn, gid)?;
    conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS orcnotes_left_links AS
             SELECT * FROM workspace_links WHERE 0;
         DELETE FROM orcnotes_left_links;",
    )?;
    conn.execute(
        "INSERT INTO orcnotes_left_links SELECT l.* FROM workspace_links l
           JOIN workspaces w ON w.id = l.workspace_id WHERE w.gid = ?1 ORDER BY l.id",
        [gid],
    )?;
    snapshot::replace(conn, &left.base)?;
    conn.execute(
        "INSERT INTO workspace_links (workspace_id, machine, first, reason, linked_at, op)
         SELECT (SELECT id FROM workspaces WHERE gid = ?1), machine, first, reason, linked_at, op
           FROM orcnotes_left_links ORDER BY id",
        [gid],
    )?;
    // Their undo logs name rows the kept state replaced.
    for op in &unconfirmed {
        conn.execute("DELETE FROM sync_undo WHERE op = ?1", [&op.op])?;
    }
    switch::forget_due(conn, gid)?;
    conn.execute(
        "DELETE FROM sync_state WHERE key = ?1",
        [format!("{PREFIX}{gid}")],
    )?;
    Ok(unconfirmed)
}
