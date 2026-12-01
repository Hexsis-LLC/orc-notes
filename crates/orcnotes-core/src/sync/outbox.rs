//! The outbox: the operations this machine recorded and hasn't sent yet
//! (ADR 0015). Every write on a connected machine records its operation
//! here in its own transaction; sending comes in phase 3 of the
//! `sync-service` track.

use crate::error::Result;
use rusqlite::Transaction;

/// How many operations wait in the outbox, unsent.
pub fn queued(tx: &Transaction<'_>) -> Result<u64> {
    let exists: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sync_outbox')",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(0);
    }
    let count: i64 = tx.query_row(
        "SELECT COUNT(*) FROM sync_outbox WHERE sent_at IS NULL",
        [],
        |row| row.get(0),
    )?;
    Ok(count as u64)
}

/// Records `operation`, a write that has just run in `tx` on a connected
/// machine, in the outbox, not yet sent, in the write's own transaction:
/// it gives the operation its envelope, with the write scope's operation ID,
/// machine, and time, and the machine's next `machine_seq`. Outside a
/// connected machine's write it records nothing and returns `None`.
pub fn record(
    tx: &Transaction<'_>,
    workspace: Option<String>,
    operation: crate::sync::operation::Operation,
) -> Result<Option<crate::sync::operation::Envelope>> {
    match crate::sync::scope::op() {
        Some(op) => record_with_op(tx, workspace, operation, op),
        None => Ok(None),
    }
}

/// [`record`] with the operation ID `op`, for a write that records several
/// operations, as connecting records one snapshot per workspace.
pub fn record_with_op(
    tx: &Transaction<'_>,
    workspace: Option<String>,
    operation: crate::sync::operation::Operation,
    op: String,
) -> Result<Option<crate::sync::operation::Envelope>> {
    use crate::sync::{operation, scope};
    use rusqlite::OptionalExtension;
    let (Some(writer), Some(written_at)) = (scope::writer(), scope::time()) else {
        return Ok(None);
    };
    let read = |key: &str| -> Result<i64> {
        Ok(tx
            .query_row(
                "SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = ?1",
                [key],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(0))
    };
    let machine_seq = next_seq(tx, &writer.this.gid)?;
    let envelope = operation::Envelope {
        v: operation::ENVELOPE_VERSION,
        op,
        machine: writer.this.gid.clone(),
        machine_seq,
        workspace,
        schema: crate::schema::SCHEMA_VERSION,
        written_by: crate::VERSION.to_owned(),
        written_at: written_at.clone(),
        base_seq: read("cursor")?,
        operation,
    };
    tx.execute(
        "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            envelope.op,
            envelope.machine,
            envelope.machine_seq,
            envelope.workspace,
            envelope.operation.kind(),
            serde_json::to_string(&envelope)?,
            written_at
        ],
    )?;
    Ok(Some(envelope))
}

/// The next `machine_seq` of the machine `machine`, counted per machine, so
/// a machine with a new identity, as one removed and added again, starts
/// at 1 with no gap.
fn next_seq(tx: &Transaction<'_>, machine: &str) -> Result<i64> {
    use rusqlite::OptionalExtension;
    let key = format!("machine_seq:{machine}");
    let next = tx
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = ?1",
            [&key],
            |row| row.get::<_, i64>(0),
        )
        .optional()?
        .unwrap_or(0)
        + 1;
    tx.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key, next.to_string()],
    )?;
    Ok(next)
}

/// What the unsent operations of a machine that connects again become.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backlog {
    /// They wait to be sent, as written: the same machine on the same
    /// service, which keeps its identity, or a first connect.
    Keep,
    /// They're sent as the machine `to`, numbered on from its count: the
    /// same service, after the admin removed this machine and added it
    /// again with a new identity, `from`.
    Adopt { from: String, to: String },
    /// They're dropped: another service, which the connect's snapshots
    /// bring up to date instead, so sending them too would apply them
    /// twice.
    Drop,
}

/// Applies `backlog` to the outbox's unsent operations, in `tx`.
pub fn settle_backlog(tx: &Transaction<'_>, backlog: &Backlog) -> Result<()> {
    match backlog {
        Backlog::Keep => Ok(()),
        Backlog::Drop => {
            tx.execute("DELETE FROM sync_outbox WHERE sent_at IS NULL", [])?;
            Ok(())
        }
        Backlog::Adopt { from, to } => {
            let rows: Vec<(i64, String)> = {
                let mut stmt = tx.prepare(
                    "SELECT id, envelope FROM sync_outbox
                      WHERE sent_at IS NULL AND machine = ?1 ORDER BY machine_seq",
                )?;
                stmt.query_map([from], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?
            };
            for (id, text) in rows {
                let mut envelope = crate::sync::operation::Envelope::from_json(&text)?;
                envelope.machine = to.clone();
                envelope.machine_seq = next_seq(tx, to)?;
                tx.execute(
                    "UPDATE sync_outbox SET machine = ?2, machine_seq = ?3, envelope = ?4
                      WHERE id = ?1",
                    rusqlite::params![
                        id,
                        envelope.machine,
                        envelope.machine_seq,
                        serde_json::to_string(&envelope)?
                    ],
                )?;
            }
            Ok(())
        }
    }
}

/// Every operation in the outbox, oldest first.
pub fn all(tx: &Transaction<'_>) -> Result<Vec<crate::sync::operation::Envelope>> {
    let mut stmt = tx.prepare("SELECT envelope FROM sync_outbox ORDER BY id")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    rows.map(|row| crate::sync::operation::Envelope::from_json(&row?))
        .collect()
}
