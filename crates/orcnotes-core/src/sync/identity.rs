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

/// The `sync_state` key naming the identity that took over from the
/// identity `machine`: the one a fresh connect to the same service gave the
/// machine after the admin removed it and added it again (sync-service
/// FR-041, issue #235).
pub fn successor_key(machine: &str) -> String {
    format!("successor:{machine}")
}

/// Records that the identity `successor` took over from `former`, one of
/// that machine's earlier identities on the same service, as its
/// `workspace.link` with `former` says. The latest successor wins, so a
/// chain resolves through to the newest identity either way.
pub fn record_successor(conn: &Connection, former: &str, successor: &str) -> Result<()> {
    if former == successor {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![successor_key(former), successor],
    )?;
    Ok(())
}

/// Every successor this database recorded, as `(former, successor)`
/// pairs: what a workspace moved from this database into another carries
/// with it, so the identities its writers had resolve there as here.
pub fn successors(conn: &Connection) -> Result<Vec<(String, String)>> {
    let prefix = successor_key("");
    let mut stmt =
        conn.prepare("SELECT key, value FROM sync_state WHERE key LIKE ?1 || '%' ORDER BY key")?;
    let pairs = stmt
        .query_map([&prefix], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(pairs
        .into_iter()
        .filter_map(|(key, successor)| {
            key.strip_prefix(&prefix)
                .map(|former| (former.to_owned(), successor))
        })
        .collect())
}

/// Keeps each identity in `listed`, the machines the service this machine
/// connects to afresh lists, itself in this database, as every database
/// there keeps it (ADR 0028): a successor recorded for one on another
/// service, where it wasn't listed, goes, and what named it, a session's
/// machine or an entry's, names that successor instead, the identity that
/// took over from it on the service this machine leaves. So on a return to
/// a service, a machine's sessions are named by the identity it had on the
/// service it left, which a link of theirs there names in `former`, and
/// never by the one the returned-to service still lists (issue #266).
///
/// A database that holds a row for the successor already, as one where the
/// successor started a session, points what named the former identity's row
/// at the successor's and drops the former's, since `machines.gid` is
/// unique; otherwise the former's row takes the successor's identity (round
/// 1 of #268's review, H1).
///
/// The sessions and entries it names by the successor so are recorded, and
/// back on a service that lists the successor and not the former identity,
/// as the one this machine left for the other, they name the former one
/// again, its successor recorded again, as every database that stayed there
/// holds them, whichever service it went to meanwhile (round 14 of #268's
/// review, seed 11).
pub fn keep_listed_whole(conn: &Connection, listed: &[String]) -> Result<()> {
    name_renamed_again(conn, listed)?;
    for (former, successor) in successors(conn)? {
        if !listed.contains(&former) {
            continue;
        }
        if let Some(from) = row_of(conn, &former)? {
            let gids = |table: &str, column: &str| -> Result<Vec<String>> {
                let mut stmt = conn.prepare(&format!(
                    "SELECT gid FROM {table} WHERE {column} = ?1 AND gid IS NOT NULL ORDER BY id"
                ))?;
                Ok(stmt
                    .query_map([from], |row| row.get::<_, String>(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()?)
            };
            let renamed = Renamed {
                to: successor.clone(),
                sessions: gids("sessions", "machine_id")?,
                entries: gids("entries", "runs_on")?,
            };
            conn.execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                rusqlite::params![renamed_key(&former), serde_json::to_string(&renamed)?],
            )?;
        }
        let row = |gid: &str| row_of(conn, gid);
        match (row(&former)?, row(&successor)?) {
            (Some(from), Some(to)) => {
                // Every column that names a machine's row.
                conn.execute(
                    "UPDATE sessions SET machine_id = ?2 WHERE machine_id = ?1",
                    [from, to],
                )?;
                conn.execute(
                    "UPDATE entries SET runs_on = ?2 WHERE runs_on = ?1",
                    [from, to],
                )?;
                conn.execute("DELETE FROM machines WHERE id = ?1", [from])?;
            }
            (Some(from), None) => {
                conn.execute(
                    "UPDATE machines SET gid = ?2 WHERE id = ?1",
                    rusqlite::params![from, successor],
                )?;
            }
            (None, _) => {}
        }
        conn.execute(
            "DELETE FROM sync_state WHERE key = ?1",
            [successor_key(&former)],
        )?;
    }
    Ok(())
}

/// The row of the machine with global ID `gid`, if this database holds one.
fn row_of(conn: &Connection, gid: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row("SELECT id FROM machines WHERE gid = ?1", [gid], |row| {
            row.get(0)
        })
        .optional()?)
}

/// The `sync_state` key recording the rows [`keep_listed_whole`] named by
/// the successor of the identity `former`.
fn renamed_key(former: &str) -> String {
    format!("renamed:{former}")
}

/// The sessions and entries, by global ID, that named an identity before a
/// fresh connect named them by its successor `to`.
#[derive(serde::Serialize, serde::Deserialize)]
struct Renamed {
    to: String,
    sessions: Vec<String>,
    entries: Vec<String>,
}

/// Back on a service that lists the successor [`keep_listed_whole`] named
/// rows by and not the identity they named before, names each of them that
/// still names the successor by that identity again, and records the
/// successor again, as the database held them before it left.
fn name_renamed_again(conn: &Connection, listed: &[String]) -> Result<()> {
    let prefix = renamed_key("");
    let mut stmt =
        conn.prepare("SELECT key, value FROM sync_state WHERE key LIKE ?1 || '%' ORDER BY key")?;
    let recorded = stmt
        .query_map([&prefix], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (key, value) in recorded {
        let Some(former) = key.strip_prefix(&prefix) else {
            continue;
        };
        let Ok(renamed) = serde_json::from_str::<Renamed>(&value) else {
            conn.execute("DELETE FROM sync_state WHERE key = ?1", [&key])?;
            continue;
        };
        if listed.iter().any(|machine| machine == former) || !listed.contains(&renamed.to) {
            continue;
        }
        if let Some(to) = row_of(conn, &renamed.to)? {
            let from = match row_of(conn, former)? {
                Some(from) => from,
                None => {
                    conn.execute(
                        "INSERT INTO machines (gid, name, slot, kind, reason, added_at)
                         SELECT ?2, name, slot, kind, reason, added_at FROM machines WHERE id = ?1",
                        rusqlite::params![to, former],
                    )?;
                    conn.last_insert_rowid()
                }
            };
            for gid in &renamed.sessions {
                conn.execute(
                    "UPDATE sessions SET machine_id = ?1 WHERE gid = ?2 AND machine_id = ?3",
                    rusqlite::params![from, gid, to],
                )?;
            }
            for gid in &renamed.entries {
                conn.execute(
                    "UPDATE entries SET runs_on = ?1 WHERE gid = ?2 AND runs_on = ?3",
                    rusqlite::params![from, gid, to],
                )?;
            }
        }
        record_successor(conn, former, &renamed.to)?;
        conn.execute("DELETE FROM sync_state WHERE key = ?1", [&key])?;
    }
    Ok(())
}

/// The service this machine was on before the one its identity `current`
/// belongs to: that of the identity it recorded last before `current`, or
/// `None` when it recorded none, as on its first connect. Whether it paused
/// there or left sync, as a machine the service removed does, the identity
/// stays recorded, so a fresh connect tells a switch of service from a
/// connect to the same service again (the extra round of #268's review,
/// F4).
pub fn previous_service(conn: &Connection, current: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM sync_state
              WHERE key LIKE 'identity:%' AND key <> ?1
              ORDER BY rowid DESC LIMIT 1",
            [key(current)],
            |row| row.get(0),
        )
        .optional()?)
}

/// This machine's earlier identities on the service `service`, every one
/// but `current`, oldest recorded first: what a fresh connect to the same
/// service names as `former` in the links it records again.
pub fn former_on(conn: &Connection, service: &str, current: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT substr(key, length('identity:') + 1) FROM sync_state
          WHERE key LIKE 'identity:%' AND value = ?1 ORDER BY rowid",
    )?;
    let formers = stmt
        .query_map([service], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(formers
        .into_iter()
        .filter(|machine| machine != current)
        .collect())
}

/// This machine's identities on services other than the one its identity
/// `current` belongs to that a session of the workspace `workspace_id` runs
/// on, oldest recorded first: the session ran on this machine under that
/// identity, started there or moved there by a resume, before this machine
/// switched service. A switch names them in `former` on the new service, so
/// every database there takes this machine's writes in the session as this
/// machine does (sync-service FR-041, issue #248).
pub fn moved_onto_other_services(
    conn: &Connection,
    workspace_id: i64,
    current: &str,
) -> Result<Vec<String>> {
    let Some(service) = service_of(conn, current)? else {
        return Ok(Vec::new());
    };
    let mut stmt = conn.prepare(
        "SELECT substr(s.key, length('identity:') + 1) FROM sync_state s
          WHERE s.key LIKE 'identity:%' AND s.value != ?1
            AND EXISTS (SELECT 1 FROM sessions x JOIN machines m ON m.id = x.machine_id
                         WHERE x.workspace_id = ?2
                           AND m.gid = substr(s.key, length('identity:') + 1))
          ORDER BY s.rowid",
    )?;
    let moved = stmt
        .query_map(rusqlite::params![service, workspace_id], |row| {
            row.get::<_, String>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(moved
        .into_iter()
        .filter(|machine| machine != current)
        .collect())
}

/// The machine the identity `machine` is now, as this database resolves it,
/// so every machine, and every copy, reaches the same verdict on whose a
/// write is (issue #235): it follows the `successor:` keys fresh connects
/// recorded through to the newest, a chain of any length (A to B to C),
/// never looping. This machine's own earlier identities on the service it's
/// on now resolve the same way, through the successors its own connect
/// recorded, the very list it sent as `former`, so an identity the service
/// still lists stays itself here as everywhere else (round 1 of #245's
/// review, M1). One on another service is this machine (round 2 of #245's
/// review, M1). A session a resume moved onto it carries it in the snapshot
/// of the workspace on the service it's on now, so this machine's link of
/// the workspace there names it in `former` and every database there
/// resolves it to this machine too, through the `successor:` key that link
/// records (issue #248).
pub fn current_of(conn: &Connection, machine: &str) -> Result<String> {
    let this = this_machine(conn)?;
    let service = match &this {
        Some(this) => service_of(conn, this)?,
        None => None,
    };
    let mut at = machine.to_owned();
    let mut seen = std::collections::HashSet::new();
    loop {
        if let (Some(this), Some(service)) = (&this, &service)
            && at != *this
            && service_of(conn, &at)?.is_some_and(|theirs| theirs != *service)
        {
            return Ok(this.clone());
        }
        seen.insert(at.clone());
        let next: Option<String> = conn
            .query_row(
                "SELECT value FROM sync_state WHERE key = ?1",
                [successor_key(&at)],
                |row| row.get(0),
            )
            .optional()?;
        match next {
            Some(next) if !seen.contains(&next) => at = next,
            _ => return Ok(at),
        }
    }
}

/// The identity this machine connects as, if it ever connected.
fn this_machine(conn: &Connection) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [crate::instruction::THIS_MACHINE],
            |row| row.get(0),
        )
        .optional()?)
}

/// Whether the identity `machine` is this machine now, as [`current_of`]
/// resolves it: the one rule `sync settle`, a conflict's hold and a
/// session's start judge this machine's own by (round 2 of #245's review,
/// M1). On a machine that never connected, every identity is.
pub fn is_this_machine(conn: &Connection, machine: &str) -> Result<bool> {
    match this_machine(conn)? {
        Some(this) => Ok(machine == this || current_of(conn, machine)? == this),
        None => Ok(true),
    }
}

/// Whether the identities `a` and `b` are the same machine, as
/// [`current_of`] resolves them.
pub fn same_machine(conn: &Connection, a: &str, b: &str) -> Result<bool> {
    Ok(a == b || current_of(conn, a)? == current_of(conn, b)?)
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
