//! A linked workspace whose sync stopped here (sync-service FR-019,
//! [ADR 0028](../../../../docs/adr/0028-two-way-replay.md)).
//!
//! When another machine's operation arrives that the service ordered before
//! this machine's own operations of a workspace, and the rewind beneath it
//! can't be made, this machine never drops the arrival or applies it on top:
//! the workspace's replay stops there, kept in this machine's own
//! bookkeeping. Later operations of that workspace wait on the service,
//! where its own cursor stands; a write to it is refused with
//! `SYNC_WORKSPACE_STOPPED`, naming `orcnotes sync rebuild`; and every
//! other workspace goes on syncing.

use crate::error::{Error, ErrorCode, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// Where a linked workspace's sync stopped here, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
    /// The workspace's global ID.
    pub workspace: String,
    /// The `seq` of the operation it stopped at.
    pub seq: i64,
    /// That operation's ID.
    pub op: String,
    /// Why it stopped.
    pub why: String,
    /// When.
    pub at: String,
}

/// The `sync_state` keys a stop is kept under, one per workspace.
const PREFIX: &str = "workspace_stopped:";

/// Records `stop`, replacing the workspace's last one.
pub fn record(conn: &Connection, stop: &Stop) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![
            format!("{PREFIX}{}", stop.workspace),
            serde_json::to_string(stop)?
        ],
    )?;
    Ok(())
}

/// Where the workspace with global ID `gid` stopped, if it has.
pub fn of(conn: &Connection, gid: &str) -> Result<Option<Stop>> {
    if !super::SHARING {
        return Ok(None);
    }
    let text: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [format!("{PREFIX}{gid}")],
            |row| row.get(0),
        )
        .optional()?;
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

/// Every workspace whose sync stopped here, in the order they stopped.
pub fn all(conn: &Connection) -> Result<Vec<Stop>> {
    if !super::SHARING {
        return Ok(Vec::new());
    }
    let mut stmt =
        conn.prepare("SELECT value FROM sync_state WHERE substr(key, 1, ?1) = ?2 ORDER BY rowid")?;
    let texts = stmt
        .query_map(params![PREFIX.len() as i64, PREFIX], |row| {
            row.get::<_, String>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(texts
        .iter()
        .filter_map(|text| serde_json::from_str(text).ok())
        .collect())
}

/// Forgets the stop of the workspace with global ID `gid`.
pub fn clear(conn: &Connection, gid: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_state WHERE key = ?1",
        [format!("{PREFIX}{gid}")],
    )?;
    Ok(())
}

/// The command that syncs the workspace named `name` again from where it
/// stopped.
pub fn command(name: &str) -> String {
    format!("orcnotes sync rebuild {name} --reason '<why>'")
}

/// The refusal of a write to the workspace with global ID `gid` while its
/// sync is stopped here, if it is.
pub fn refusal(conn: &Connection, gid: &str) -> Result<Option<Error>> {
    let Some(stop) = of(conn, gid)? else {
        return Ok(None);
    };
    let name: String = conn
        .query_row("SELECT name FROM workspaces WHERE gid = ?1", [gid], |row| {
            row.get(0)
        })
        .optional()?
        .unwrap_or_else(|| gid.to_owned());
    Ok(Some(
        Error::new(
            ErrorCode::SyncWorkspaceStopped,
            format!(
                "the workspace '{name}' stopped syncing here at the service's operation {}, so a write to it could land on a workspace that differs from the other machines': {}. Run `{}` to sync it again from there, then write again",
                stop.seq,
                stop.why,
                command(&name)
            ),
        )
        .with_details(serde_json::json!({
            "workspace": name,
            "seq": stop.seq,
            "op": stop.op,
            "why": stop.why,
            "command": command(&name),
        })),
    ))
}
