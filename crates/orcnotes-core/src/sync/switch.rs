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
//! switches its machine holds the workspace by, as `prior`. Back on a
//! service it was on before, a machine shares only once it has caught up on
//! what it missed there ([`Due`]), so its share carries what the machines
//! that stayed wrote meanwhile; one the service numbered before the share
//! all the same, as while the share waited to send, has the workspace
//! shared again ([`mark_behind`]), as the owner decided on 2026-12-17. A machine takes
//! the share, or a copy gives the workspace up to it, only when `prior`
//! holds the last switch it holds the workspace by: the share is of a
//! switch made from the very state that machine holds. A share of an
//! earlier switch, numbered before on a service machines return to, names
//! none of the switches made since, and one of the same switch as a share
//! taken already names none of that share's.

use crate::error::Result;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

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

/// Whether a share naming the switches `prior`, itself the switch `op`, is
/// of a switch made apart from the switches `held` a database holds the
/// workspace by: it names switches, it isn't one of them, and it isn't
/// made from the last of them, so this database doesn't hold the
/// workspace as the share's machine left it. Any such share counts,
/// whichever switches before both name (round 15 of #268's review, L); a
/// share naming none, of a workspace that never switched where it was
/// made, is of no switch. [`went_on_here`] tells a later share of the
/// switch this service numbered first from one made apart.
pub fn diverged(prior: &[String], op: &str, held: &[String]) -> bool {
    let Some(last) = held.last() else {
        return false;
    };
    !prior.is_empty() && !held.iter().any(|switch| switch == op) && !follows(prior, last)
}

/// Whether this database went on from the switch a share naming `prior`
/// was made from, the last of `prior`, by a share of the switches `held`
/// it holds the workspace by that the service it's on numbered since it
/// connected: another machine's, a `seq` above zero in `sync_applied`, or
/// this machine's own ([`record_numbered`]). That share, numbered first,
/// decided where every machine holds the workspace, and the other is a
/// later share of the same switch (round 15 of #268's review, M2).
pub fn went_on_here(conn: &Connection, prior: &[String], held: &[String]) -> Result<bool> {
    let Some(from) = prior.last() else {
        return Ok(false);
    };
    let Some(at) = held.iter().position(|switch| switch == from) else {
        return Ok(false);
    };
    for switch in &held[at + 1..] {
        let numbered = conn
            .query_row(
                "SELECT 1 FROM sync_applied WHERE op = ?1 AND seq > 0
                 UNION ALL
                 SELECT 1 FROM sync_state WHERE key = ?2",
                rusqlite::params![switch, format!("{NUMBERED_PREFIX}{switch}")],
                |_| Ok(()),
            )
            .optional()?;
        if numbered.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The prefix of the keys [`record_numbered`] keeps, which a connect to
/// another service than the one before forgets.
pub const NUMBERED_PREFIX: &str = "switch_numbered:";

/// Records that the service this machine is on numbered `op`, this
/// machine's own share of a switch, before any other machine's share
/// replaced the workspace here, which `sync_applied` doesn't log
/// ([`went_on_here`]).
pub fn record_numbered(conn: &Connection, op: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, '1')
         ON CONFLICT(key) DO NOTHING",
        [format!("{NUMBERED_PREFIX}{op}")],
    )?;
    Ok(())
}

/// Records, in a copy, that it took the share `op` during the stay `mark`
/// names, the service's ID and when this machine came to it, so the copy
/// knows a share this service numbered decided it.
pub fn record_numbered_as(conn: &Connection, op: &str, mark: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![format!("{NUMBERED_PREFIX}{op}"), mark],
    )?;
    Ok(())
}

/// Whether a copy holds the workspace by a switch, among `held`, that it
/// took during the stay `mark` names ([`record_numbered_as`]).
pub fn decided_as(conn: &Connection, held: &[String], mark: &str) -> Result<bool> {
    for switch in held {
        let numbered: Option<String> = conn
            .query_row(
                "SELECT value FROM sync_state WHERE key = ?1",
                [format!("{NUMBERED_PREFIX}{switch}")],
                |row| row.get(0),
            )
            .optional()?;
        if numbered.as_deref() == Some(mark) {
            return Ok(true);
        }
    }
    Ok(false)
}

const SENT_PREFIX: &str = "switch_sent:";

/// Records that this machine sent the share `op` of the workspace `gid` on
/// a switch of service: until its catch-up reaches it, or it takes another
/// machine's share of the switch, every other operation of the workspace
/// that arrives was numbered before the share, which lacks it, so the
/// workspace is shared again ([`mark_behind`]).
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
/// reached, every share still due, and every workspace to share again, as a
/// fresh connect does before it works out the new service's.
pub fn forget_all_sent(conn: &Connection) -> Result<()> {
    for prefix in [SENT_PREFIX, DUE_PREFIX, BEHIND_PREFIX] {
        conn.execute(
            "DELETE FROM sync_state WHERE substr(key, 1, ?1) = ?2",
            rusqlite::params![prefix.len() as i64, prefix],
        )?;
    }
    Ok(())
}

const DUE_PREFIX: &str = "switch_due:";

/// A share of a workspace that a fresh connect back to a service this
/// machine was on before keeps until this machine has caught up on what it
/// missed there, so it carries what the machines that stayed wrote
/// meanwhile, and a clash with what this machine wrote away is an ordinary
/// sync conflict (the owner's decision of 2026-12-17). Until it's recorded,
/// a write to the workspace is refused, as while it waits for a share, unless
/// this machine has paused or left sync: the share then carries it (issue
/// #279).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Due {
    /// The workspace's global ID.
    pub workspace: String,
    /// Whether it's the share of a workspace linked on the service this
    /// machine leaves.
    pub linked: bool,
    /// The switches the share names ([`held`] at the connect).
    pub prior: Vec<String>,
}

/// Records that the share `due` is due.
pub fn record_due(conn: &Connection, due: &Due) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![
            format!("{DUE_PREFIX}{}", due.workspace),
            serde_json::to_string(due)?
        ],
    )?;
    Ok(())
}

/// The share of the workspace `gid` that's due, if one is.
pub fn due(conn: &Connection, gid: &str) -> Result<Option<Due>> {
    if !super::SHARING {
        return Ok(None);
    }
    let text: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [format!("{DUE_PREFIX}{gid}")],
            |row| row.get(0),
        )
        .optional()?;
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

/// Every share that's due, in the order the connect kept them.
pub fn all_due(conn: &Connection) -> Result<Vec<Due>> {
    if !super::SHARING {
        return Ok(Vec::new());
    }
    let mut stmt =
        conn.prepare("SELECT value FROM sync_state WHERE substr(key, 1, ?1) = ?2 ORDER BY rowid")?;
    let texts = stmt
        .query_map(
            rusqlite::params![DUE_PREFIX.len() as i64, DUE_PREFIX],
            |row| row.get::<_, String>(0),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(texts
        .iter()
        .filter_map(|text| serde_json::from_str(text).ok())
        .collect())
}

/// The names of the workspaces whose share is due, in the order the connect
/// kept them.
pub fn due_names(conn: &Connection) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for due in all_due(conn)? {
        let name: Option<String> = conn
            .query_row(
                "SELECT name FROM workspaces WHERE gid = ?1",
                [&due.workspace],
                |row| row.get(0),
            )
            .optional()?;
        names.extend(name);
    }
    Ok(names)
}

/// Forgets the share of the workspace `gid` that was due, once it's
/// recorded, or once another machine's share of the switch replaced the
/// workspace here.
pub fn forget_due(conn: &Connection, gid: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_state WHERE key = ?1",
        [format!("{DUE_PREFIX}{gid}")],
    )?;
    Ok(())
}

const BEHIND_PREFIX: &str = "switch_behind:";

/// Records that another machine's operation of the workspace `gid` arrived
/// before this machine's catch-up reached its share of a switch ([`sent`]):
/// the service numbered it first, so the share lacks it, and every machine
/// that takes the share would lose it. Once the catch-up reaches the share,
/// this machine shares the workspace again, as it holds it with the
/// operation, so every machine holds it alike.
pub fn mark_behind(conn: &Connection, gid: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, '1')
         ON CONFLICT(key) DO NOTHING",
        [format!("{BEHIND_PREFIX}{gid}")],
    )?;
    Ok(())
}

/// The workspaces, by global ID, to share again ([`mark_behind`]).
pub fn behind(conn: &Connection) -> Result<Vec<String>> {
    if !super::SHARING {
        return Ok(Vec::new());
    }
    let mut stmt =
        conn.prepare("SELECT key FROM sync_state WHERE substr(key, 1, ?1) = ?2 ORDER BY rowid")?;
    let keys = stmt
        .query_map(
            rusqlite::params![BEHIND_PREFIX.len() as i64, BEHIND_PREFIX],
            |row| row.get::<_, String>(0),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(keys
        .into_iter()
        .map(|key| key[BEHIND_PREFIX.len()..].to_owned())
        .collect())
}

/// Forgets that the workspace `gid` is to be shared again.
pub fn forget_behind(conn: &Connection, gid: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_state WHERE key = ?1",
        [format!("{BEHIND_PREFIX}{gid}")],
    )?;
    Ok(())
}
