//! Clearing the unused space of a database that work was removed from
//! (prune-old-work NFR-002). `PRAGMA secure_delete` overwrites a row where it
//! is, but SQLite can leave a piece of it in a page it moved the row out of
//! and still uses. `VACUUM` writes the file afresh without any, and a
//! `TRUNCATE` checkpoint then drops the write-ahead log that still held it.
//!
//! The transaction that removes something owes it, in `sync_state`, and it's
//! done later, outside ordinary commands' way: at the end of `sync now` and of
//! the app's round, or, on a machine on no sync service, after its daily
//! removal. A failure, as on a full disk, leaves it owed.

use crate::deletion::checkpoint;
use crate::error::Result;
use crate::store::{BUSY_TIMEOUT, Store};
use rusqlite::{Connection, OptionalExtension};

/// The `sync_state` key that says it's owed. Its value names who owes it last,
/// so one owed while an earlier one is being done stays owed.
const OWED: &str = "space_owed";

/// Owes it, in the transaction that removes something.
pub(crate) fn owe(tx: &Connection) -> Result<()> {
    tx.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [OWED, &crate::sync::scope::new_gid()],
    )?;
    Ok(())
}

/// Clears `store`'s unused space when it's owed, holding the database once
/// while it's written afresh, and returns whether nothing is owed any more. A
/// reader that holds the log for over 5 seconds leaves it owed.
pub fn clear(store: &Store) -> Result<bool> {
    let conn = store.connection();
    let owed: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [OWED],
            |row| row.get(0),
        )
        .optional()?;
    let Some(owed) = owed else {
        return Ok(true);
    };
    conn.execute_batch("VACUUM")?;
    if !checkpoint(conn, BUSY_TIMEOUT)? {
        return Ok(false);
    }
    conn.execute(
        "DELETE FROM sync_state WHERE key = ?1 AND value = ?2",
        [OWED, &owed],
    )?;
    Ok(true)
}
