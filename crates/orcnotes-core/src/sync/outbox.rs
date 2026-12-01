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
