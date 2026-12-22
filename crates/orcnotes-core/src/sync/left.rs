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
//! ([`crate::sync::later`]). A machine that leaves again before that share
//! is settled puts it back into the workspace ([`keep`]). It's this
//! machine's own bookkeeping, never sent.

use crate::error::Result;
use crate::sync::operation::{Envelope, Operation, WorkspaceSnapshot};
use crate::sync::{links, outbox, scope, snapshot, switch, undo};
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
    /// Whether the workspace holds shares of this machine's put back
    /// ([`keep`]), which the service has.
    #[serde(default)]
    put_back: bool,
}

impl Left {
    /// Whether this machine wrote to the workspace since, or put a share
    /// back that the service doesn't have.
    pub fn is_written(&self, conn: &Connection) -> Result<bool> {
        let now = snapshot::take_by_gid(conn, &self.workspace)?;
        Ok(now.tables != self.held.as_ref().unwrap_or(&self.base).tables)
    }
}

/// This machine's own shares of what it wrote to the workspace `gid` after
/// it left sync ([`snapshot::record_left_share`]) that no machine has
/// settled, oldest first: each not applied here yet, or an unsettled sync
/// conflict. One of an earlier switch is over. With each, whether the
/// service has it.
fn open_shares(conn: &Connection, gid: &str) -> Result<Vec<(Envelope, bool)>> {
    let mut stmt = conn.prepare(
        "SELECT op, NOT EXISTS (SELECT 1 FROM sync_outbox p WHERE p.sent_at IS NULL
                    AND (p.op = o.op OR json_extract(p.envelope, '$.body.of') = o.op))
           FROM sync_outbox o
          WHERE workspace = ?1
            AND (kind = 'workspace.snapshot'
                 OR kind = 'operation.part' AND json_extract(envelope, '$.body.of') = op)
            AND (op NOT IN (SELECT op FROM sync_applied)
                 OR op IN (SELECT op FROM sync_conflicts WHERE settled_at IS NULL))
          ORDER BY id",
    )?;
    let rows = stmt
        .query_map([gid], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(String, bool)>>>()?;
    let last = switch::last(conn, gid)?;
    let mut open = Vec::new();
    for (op, sent) in rows {
        let envelope = outbox::whole(conn, &op)?;
        if let Operation::WorkspaceSnapshot(body) = &envelope.operation
            && body.args.left.as_ref() == Some(&last)
        {
            open.push((envelope, sent));
        }
    }
    Ok(open)
}

/// Whether a share of what this machine wrote after it left sync waits
/// unsent: a fresh connect puts it back into its workspace ([`keep`]), or,
/// where it can't, drops it once the person says so, after a backup.
pub fn any_unsent(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sync_outbox o
           JOIN sync_outbox w ON w.op = IFNULL(json_extract(o.envelope, '$.body.of'), o.op)
          WHERE o.sent_at IS NULL AND (json_extract(w.envelope, '$.body.left') IS NOT NULL
             OR json_extract(w.envelope, '$.body.workspace_name') IS NOT NULL))",
        [],
        |row| row.get(0),
    )?)
}

/// Puts the shares `open` ([`open_shares`]) back into the workspace `gid`,
/// which holds what they do from now on. One the service doesn't have goes
/// from the outbox, since the next share carries it.
fn put_back(conn: &Connection, gid: &str, open: &[(Envelope, bool)]) -> Result<()> {
    for (envelope, sent) in open {
        let Operation::WorkspaceSnapshot(body) = &envelope.operation else {
            continue;
        };
        let mut share = body.args.clone();
        snapshot::migrate(&mut share, envelope.schema)?;
        let writer = scope::Machine {
            gid: envelope.machine.clone(),
            name: body.writer.name.clone(),
            slot: body.writer.slot,
        };
        snapshot::bring_back(conn, gid, &share, &writer)?;
        if !sent {
            conn.execute(
                "DELETE FROM sync_outbox WHERE sent_at IS NULL
                    AND (op = ?1 OR json_extract(envelope, '$.body.of') = ?1)",
                [&envelope.op],
            )?;
        }
    }
    Ok(())
}

/// Keeps each workspace linked here as this machine leaves sync, in the
/// transaction that ends what it waited for. One kept before stays, since
/// this machine never caught up in between, and so does one whose share for
/// a switch of service is still due, which carries what it writes. One
/// whose operations can't be taken back is left out: its sync stops at the
/// next arrival, and says so.
///
/// This machine's shares of what it wrote out of sync before that nothing
/// has settled then go back into the workspace ([`open_shares`]): it may
/// never join a service again, or only another one, where no share still
/// unsent and no conflict of this service can be settled (round 1 of PR
/// #294's review). One that can't go back stays in the outbox, and a fresh
/// connect asks before it drops it.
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
        let open = open_shares(conn, &gid)?;
        conn.execute_batch("SAVEPOINT orcnotes_left")?;
        let put_back = !open.is_empty() && put_back(conn, &gid, &open).is_ok();
        if !put_back {
            conn.execute_batch("ROLLBACK TO orcnotes_left")?;
        }
        conn.execute_batch("RELEASE orcnotes_left")?;
        // What the service has already needs no other share.
        let held = if put_back && open.iter().all(|(_, sent)| *sent) {
            snapshot::take_by_gid(conn, &gid)?
        } else {
            held
        };
        let left = Left {
            switch: switch::last(conn, &gid)?,
            schema: crate::schema::SCHEMA_VERSION,
            held: (held.tables != base.tables).then_some(held),
            base,
            put_back,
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

/// The workspaces, by global ID, this machine wrote to since it left sync,
/// or put a share back into: those it no longer holds as the service does.
pub fn written(conn: &Connection) -> Result<BTreeSet<String>> {
    let workspaces: Vec<String> = conn
        .prepare("SELECT gid FROM workspaces")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut written = BTreeSet::new();
    for gid in workspaces {
        if let Some(left) = of(conn, &gid)?
            && (left.put_back || left.is_written(conn)?)
        {
            written.insert(gid);
        }
    }
    Ok(written)
}

/// The workspaces to put back as this machine kept them now that it has
/// joined the service it left again: each it kept and wrote to since. A
/// share due on a return from another service, which names switches, is no
/// such one.
pub fn due(conn: &Connection) -> Result<Vec<Left>> {
    let mut left = Vec::new();
    for due in switch::all_due(conn)? {
        if due.prior.is_empty() {
            left.extend(of(conn, &due.workspace)?);
        }
    }
    Ok(left)
}

/// Whether this machine still keeps a workspace as it left sync.
pub fn any(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sync_state WHERE substr(key, 1, ?1) = ?2)",
        params![PREFIX.len() as i64, PREFIX],
        |row| row.get(0),
    )?)
}

/// Forgets what this machine kept of every workspace, at the first catch-up
/// of its new connection: not at the connect, which may stop before the
/// machine is connected (round 1 of PR #294's review).
pub fn forget_all(conn: &Connection) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_state WHERE substr(key, 1, ?1) = ?2",
        params![PREFIX.len() as i64, PREFIX],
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
    // Its conflicts are the kept state's: one a settle that never went out
    // settled here is unsettled on every machine.
    for conflict in &left.base.conflicts {
        conn.execute("DELETE FROM sync_conflicts WHERE op = ?1", [&conflict.op])?;
    }
    let conflicts = snapshot::Conflicts::KeepEarlierServiceAndSettled;
    snapshot::put_back(conn, gid, &left.base, conflicts)?;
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
