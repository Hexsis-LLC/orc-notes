//! The refused-write marker (agent-paper-cuts FR-012, FR-013): how many
//! writes that named a session were refused, changing nothing, since the
//! session's agent was last told, and the newest one's code, command, and
//! time. An agent that discarded a refusal's output, or filtered it, learns
//! of it from the session's next command that succeeds, which prints one
//! notice from the marker and clears it.
//!
//! It is a `sync_state` row of this machine's own database, so it never
//! syncs and goes in no full copy; it holds no argument and no text; and it
//! goes with its session or its workspace. Like the refusal log's row, it's
//! written once the refused write has rolled back, and no failure of it
//! reaches the command.

use crate::clock;
use crate::detect::Locator;
use crate::error::Result;
use crate::refusal::open_existing;
use crate::session;
use crate::workspace::{self, Workspace};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// One refused write to count.
#[derive(Debug, Clone, Copy)]
pub struct RefusedWrite<'a> {
    /// The error code, or `USAGE` for a usage error.
    pub code: &'a str,
    /// The subcommand path, such as `entry status`: never an argument.
    pub command: &'a str,
    /// Where the command ran, to find its workspace.
    pub locator: &'a Locator,
    /// The session it named, as given.
    pub session: &'a str,
}

/// The writes refused in a session since its agent was last told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marker {
    key: String,
    /// The stored value, which tells whether another refusal came since.
    value: String,
    kept: Kept,
}

/// A marker's `sync_state` value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    count: i64,
    code: String,
    command: String,
    at: String,
}

impl Marker {
    /// What the session's next command that succeeds says.
    pub fn notice(&self) -> String {
        let Kept {
            count,
            code,
            command,
            ..
        } = &self.kept;
        // A usage error can name no command, as an unknown one does.
        let last = match command.as_str() {
            "" => format!("an unknown command ({code})"),
            command => format!("{command} ({code})"),
        };
        if *count == 1 {
            format!("1 write in this session was refused and changed nothing: {last}.")
        } else {
            format!(
                "{count} writes in this session were refused and changed nothing, the last of them {last}."
            )
        }
    }
}

/// Counts `refused` in its session's marker, in the database in `dir`,
/// ignoring every failure: a session or a database that isn't there, a busy
/// one, or a failed write leaves no notice and changes nothing else.
pub fn record(dir: &Path, refused: &RefusedWrite<'_>) {
    let _ = (|| -> Result<()> {
        let Some(conn) = open_existing(dir)? else {
            return Ok(());
        };
        let workspace = workspace::find(&conn, refused.locator)?;
        let kept = Kept {
            count: 1,
            code: refused.code.to_owned(),
            command: refused.command.to_owned(),
            at: clock::system_now(),
        };
        // One statement, so refusals at the same moment are each counted.
        conn.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET
                 value = json_set(excluded.value, '$.count', sync_state.value ->> '$.count' + 1)",
            params![
                key(&conn, &workspace, refused.session)?,
                serde_json::to_string(&kept)?
            ],
        )?;
        Ok(())
    })();
}

/// The marker of the session `name`, if any write in it was refused since
/// its agent was last told.
pub fn pending(conn: &Connection, workspace: &Workspace, name: &str) -> Result<Option<Marker>> {
    let key = key(conn, workspace, name)?;
    let value: Option<String> = conn
        .query_row("SELECT value FROM sync_state WHERE key = ?1", [&key], |r| {
            r.get(0)
        })
        .optional()?;
    value
        .map(|value| {
            Ok(Marker {
                kept: serde_json::from_str(&value)?,
                key,
                value,
            })
        })
        .transpose()
}

/// Clears `shown`, whose notice was printed, ignoring every failure: the
/// notice then prints again. One that counted another refusal since it was
/// read stays, so that one is told too.
pub fn clear(dir: &Path, shown: &Marker) {
    let _ = (|| -> Result<()> {
        if let Some(conn) = open_existing(dir)? {
            conn.execute(
                "DELETE FROM sync_state WHERE key = ?1 AND value = ?2",
                [&shown.key, &shown.value],
            )?;
        }
        Ok(())
    })();
}

fn key(conn: &Connection, workspace: &Workspace, name: &str) -> Result<String> {
    let session = session::find(conn, workspace, name)?;
    Ok(format!("refused_write:{}", session::gid(conn, session.id)?))
}
