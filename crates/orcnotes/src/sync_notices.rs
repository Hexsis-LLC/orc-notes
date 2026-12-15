//! The sync notices of sessions across machines (sync-service FR-021): a
//! session's next write gets a `notice:` when another machine's change, as
//! it arrives in a workspace linked here, moves or regroups the session's
//! entries, or changes a threshold or rule the session counts against.
//! Never a refusal: the notice says what changed, once, and the write goes
//! on. Another machine's edit or removal of an instruction pending here has
//! its notice from the instructions kept here ([`crate::kept`]): in a
//! linked workspace, replay refuses to change a pending workspace
//! instruction (ADR 0006), so that edit is a sync conflict and changes
//! nothing here.
//!
//! What a change touched is read in the workspace just before the arrival
//! applies and just after ([`before`], [`Watch::after`]), around the
//! arrival alone: this machine's own operations it rewound for the arrival
//! are applied again after it, so they never count as the other machine's.
//! Each notice is kept in this machine's `sync_state`, which is never sent
//! (FR-022), until the session's next write takes it ([`take`]).

use orcnotes_core::Result;
use orcnotes_core::sync::operation::Envelope;
use rusqlite::{Connection, OptionalExtension};
use std::collections::{BTreeMap, BTreeSet};

/// The `sync_state` key prefix of a notice, followed by the session's ID,
/// the arrival's `seq`, and the notice's place among the arrival's. A
/// switch of service puts a `-` before the `seq` of each notice still kept,
/// so it sorts before the new service's (#251's review, L3).
const KEY: &str = "sync_notice:";

/// The kinds that move or regroup entries.
const MOVES: &[&str] = &[
    "entry.move",
    "entry.workflow",
    "workflow.move-entries",
    "workflow.status.merge",
    "workflow.status.remove",
    "workflow.delete",
];

/// The kinds that change a threshold or rule sessions count against.
const RULES: &[&str] = &[
    "workspace.set",
    "workflow.status.set",
    "workflow.transition.add",
    "workflow.transition.set",
    "workflow.transition.remove",
];

/// What [`before`] read of a workspace, for [`Watch::after`] to compare.
pub(crate) struct Watch {
    kind: String,
    machine: String,
    gid: String,
    /// This machine's open sessions in the workspace, by ID.
    sessions: BTreeSet<i64>,
    read: Read,
}

enum Read {
    /// Each live entry's session, workflow, status, and number, by ID.
    Entries(BTreeMap<i64, (i64, i64, i64, i64)>),
    /// Nothing to compare: every open session counts against the rule.
    Rules,
}

/// Reads the workspace `gid` before another machine's `envelope` applies to
/// it, when its kind is one a notice is given for and this machine has an
/// open session there.
pub(crate) fn before(conn: &Connection, gid: &str, envelope: &Envelope) -> Result<Option<Watch>> {
    let kind = envelope.operation.kind();
    let read = if MOVES.contains(&kind.as_str()) {
        Read::Entries(BTreeMap::new())
    } else if RULES.contains(&kind.as_str()) {
        Read::Rules
    } else {
        return Ok(None);
    };
    let sessions = open_here(conn, gid)?;
    if sessions.is_empty() {
        return Ok(None);
    }
    let machine = envelope
        .operation
        .common(|common| common.writer.name.clone());
    let mut watch = Watch {
        kind,
        machine: if machine.is_empty() {
            envelope.machine.clone()
        } else {
            machine
        },
        gid: gid.to_owned(),
        sessions,
        read,
    };
    watch.read = watch.read_now(conn)?;
    Ok(Some(watch))
}

impl Watch {
    /// The workspace as it stands, read as `self.read` was.
    fn read_now(&self, conn: &Connection) -> Result<Read> {
        Ok(match &self.read {
            Read::Entries(_) => {
                let mut stmt = conn.prepare(
                    "SELECT e.id, e.session_id, e.workflow_id, e.status_id, e.number
                       FROM entries e JOIN workspaces w ON w.id = e.workspace_id
                      WHERE w.gid = ?1 AND e.deleted_at IS NULL",
                )?;
                let rows = stmt.query_map([&self.gid], |row| {
                    Ok((
                        row.get(0)?,
                        (row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?),
                    ))
                })?;
                Read::Entries(rows.collect::<rusqlite::Result<_>>()?)
            }
            Read::Rules => Read::Rules,
        })
    }

    /// Compares the workspace, once the arrival applied, with what
    /// [`before`] read, and records a notice for each session here it
    /// touched, under the arrival's `seq`.
    pub(crate) fn after(&self, tx: &Connection, seq: i64) -> Result<()> {
        let who = format!("{}'s `{}`", self.machine, self.kind);
        let mut notices: BTreeMap<i64, String> = BTreeMap::new();
        match (&self.read, self.read_now(tx)?) {
            (Read::Entries(was), Read::Entries(now)) => {
                let mut touched: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
                for id in was.keys().chain(now.keys()) {
                    let (before, after) = (was.get(id), now.get(id));
                    if before == after {
                        continue;
                    }
                    for (session, _, _, number) in before.into_iter().chain(after) {
                        if self.sessions.contains(session) {
                            touched.entry(*session).or_default().insert(*number);
                        }
                    }
                }
                for (session, numbers) in touched {
                    let numbers: Vec<String> = numbers.iter().map(i64::to_string).collect();
                    let entries = if numbers.len() == 1 {
                        format!("its entry {}", numbers[0])
                    } else {
                        format!("its entries {}", numbers.join(", "))
                    };
                    notices.insert(
                        session,
                        format!(
                            "{who} moved or regrouped {entries} in this session; `orcnotes entry show <entry>` gives where each is now"
                        ),
                    );
                }
            }
            (Read::Rules, _) => {
                let what = if self.kind == "workspace.set" {
                    "this workspace's thresholds, which this session counts against; `orcnotes workspace show` gives them"
                } else {
                    "a workflow's statuses or transitions, which this session's entries follow; `orcnotes workflow show <workflow>` gives them"
                };
                for session in &self.sessions {
                    notices.insert(*session, format!("{who} changed {what}"));
                }
            }
            _ => {}
        }
        for (n, (session, text)) in notices.into_iter().enumerate() {
            tx.execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO NOTHING",
                rusqlite::params![format!("{KEY}{session}:{seq:012}:{n:03}"), text],
            )?;
        }
        Ok(())
    }
}

/// This machine's open sessions in the workspace `gid`.
fn open_here(conn: &Connection, gid: &str) -> Result<BTreeSet<i64>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, m.gid
           FROM sessions s
           JOIN workspaces w ON w.id = s.workspace_id
           LEFT JOIN machines m ON m.id = s.machine_id
          WHERE w.gid = ?1 AND s.closed_at IS NULL AND s.deleted_at IS NULL",
    )?;
    let rows: Vec<(i64, Option<String>)> = stmt
        .query_map([gid], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut here = BTreeSet::new();
    for (id, machine) in rows {
        if orcnotes_core::session::is_here(conn, machine.as_deref())? {
            here.insert(id);
        }
    }
    Ok(here)
}

/// Whether any notice is kept for the session `session`.
pub fn any(conn: &Connection, session: i64) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM sync_state WHERE key LIKE ?1 LIMIT 1",
            [format!("{KEY}{session}:%")],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Takes the notices kept for the session `session`, oldest first: each is
/// given once, on the session's next write.
pub fn take(tx: &Connection, session: i64) -> Result<Vec<String>> {
    let pattern = format!("{KEY}{session}:%");
    let mut stmt = tx.prepare("SELECT value FROM sync_state WHERE key LIKE ?1 ORDER BY key")?;
    let notices = stmt
        .query_map([&pattern], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    if !notices.is_empty() {
        tx.execute("DELETE FROM sync_state WHERE key LIKE ?1", [&pattern])?;
    }
    Ok(notices)
}
