//! The switches of service a workspace is held by, so a share of an earlier
//! switch is told apart from one of this switch (sync-service FR-041, issue
//! #266; the extra round of #268's review).
//!
//! A switch is named by the operation ID of the share that set the
//! workspace up on a service, the share every machine holding it there
//! took, or sent and saw numbered first. Every database that holds a
//! workspace, this machine's own or a read-only copy, keeps the switches it
//! holds it by, oldest first, under the `sync_state` key `switch:<gid>`,
//! written in the transaction that replaces or makes the workspace from the
//! share. The first is the workspace's global ID, for the share that first
//! made it on a service, which names no switch; a database with no key
//! holds it by that alone.
//!
//! A fresh connect from another service names, on each share it sends, the
//! switches its machine holds the workspace by, as `prior`. A machine takes
//! the share, or a copy gives the workspace up to it, only when `prior`
//! holds the last switch it holds the workspace by: the share is of a
//! switch made from the very state that machine holds. A share of an
//! earlier switch, numbered before on a service machines return to, names
//! none of the switches made since, and one of the same switch as a share
//! taken already names none of that share's.

use crate::error::Result;
use rusqlite::{Connection, OptionalExtension};

const PREFIX: &str = "switch:";

/// The `sync_state` key holding the switches the workspace `gid` is held by.
pub fn key(gid: &str) -> String {
    format!("{PREFIX}{gid}")
}

/// The switches the workspace with global ID `gid` is held by in this
/// database, oldest first: its global ID, then the share of each switch.
pub fn held(conn: &Connection, gid: &str) -> Result<Vec<String>> {
    let text: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [key(gid)],
            |row| row.get(0),
        )
        .optional()?;
    Ok(text
        .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
        .filter(|held| !held.is_empty())
        .unwrap_or_else(|| vec![gid.to_owned()]))
}

/// The switch the workspace with global ID `gid` is held by now in this
/// database: the last of [`held`].
pub fn last(conn: &Connection, gid: &str) -> Result<String> {
    Ok(held(conn, gid)?.pop().unwrap_or_else(|| gid.to_owned()))
}

/// Records that this database holds the workspace with global ID `gid` by
/// the share `op`, whose `prior` names the switches `prior`: by those and
/// `op`, or, for a share naming none, by the workspace's global ID alone.
pub fn took(conn: &Connection, gid: &str, prior: &[String], op: &str) -> Result<()> {
    if prior.is_empty() {
        return forget(conn, gid);
    }
    let mut held = prior.to_vec();
    held.push(op.to_owned());
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key(gid), serde_json::to_string(&held)?],
    )?;
    Ok(())
}

/// Records that this database holds the workspace with global ID `gid` by
/// the switches `held`, as the copy a link takes it from held it.
pub fn keep(conn: &Connection, gid: &str, held: &[String]) -> Result<()> {
    if held.len() <= 1 {
        return forget(conn, gid);
    }
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key(gid), serde_json::to_string(held)?],
    )?;
    Ok(())
}

/// Forgets the switches the workspace with global ID `gid` is held by here,
/// as a copy that gives it up does.
pub fn forget(conn: &Connection, gid: &str) -> Result<()> {
    conn.execute("DELETE FROM sync_state WHERE key = ?1", [key(gid)])?;
    Ok(())
}

/// Whether a share naming the switches `prior` is of a switch made from the
/// workspace as a database holding it by the switch `last` holds it: one
/// of them is `last`.
pub fn follows(prior: &[String], last: &str) -> bool {
    prior.iter().any(|switch| switch == last)
}

const SENT_PREFIX: &str = "switch_sent:";

/// Records that this machine sent the share `op` of the workspace `gid` on
/// a switch of service: until its catch-up reaches it, or it takes another
/// machine's share of the switch, every other operation of the workspace
/// that arrives was numbered before the switch, on a service this machine
/// returns to, and applies here as nothing, as the share replaces the
/// workspace on every machine that holds it there.
pub fn record_sent(conn: &Connection, gid: &str, op: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![format!("{SENT_PREFIX}{gid}"), op],
    )?;
    Ok(())
}

/// The share of the workspace `gid` this machine sent on a switch of
/// service that its catch-up hasn't reached yet, if it sent one.
pub fn sent(conn: &Connection, gid: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [format!("{SENT_PREFIX}{gid}")],
            |row| row.get(0),
        )
        .optional()?)
}

/// Forgets the share of the workspace `gid` this machine sent on a switch,
/// once its catch-up reaches it or another machine's share of the switch.
pub fn forget_sent(conn: &Connection, gid: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_state WHERE key = ?1",
        [format!("{SENT_PREFIX}{gid}")],
    )?;
    Ok(())
}

/// Forgets every share sent on a switch that this machine's catch-up never
/// reached, as a fresh connect does before it works out the new service's.
pub fn forget_all_sent(conn: &Connection) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_state WHERE substr(key, 1, ?1) = ?2",
        rusqlite::params![SENT_PREFIX.len() as i64, SENT_PREFIX],
    )?;
    Ok(())
}
