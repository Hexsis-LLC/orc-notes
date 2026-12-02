//! The binding from a harness conversation to the Orc Notes session it runs
//! (retro-findings FR-093, ADR 0022): Claude Code's `SessionStart` hook
//! exports `ORCNOTES_HARNESS_SESSION`, and `session start` and `session
//! resume` record which session that conversation runs. Only `session
//! context` reads it, to know which session to re-arm after compaction: no
//! write's session ever comes from it. It stays on this machine.

use crate::clock;
use crate::error::Result;
use rusqlite::{Connection, OptionalExtension, params};

/// The variable the hook exports with the harness conversation's ID.
pub const ENV: &str = "ORCNOTES_HARNESS_SESSION";

/// The conversation ID `ORCNOTES_HARNESS_SESSION` gives, if set and not
/// empty.
pub fn from_env() -> Option<String> {
    std::env::var(ENV)
        .ok()
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
}

/// Records that the harness conversation `id` runs the session `session`,
/// replacing any earlier binding of that conversation.
pub fn bind(conn: &Connection, harness: &str, id: &str, session: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM harness_sessions WHERE harness_session_id = ?1",
        [id],
    )?;
    conn.execute(
        "INSERT INTO harness_sessions (harness, harness_session_id, session_id, bound_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![harness, id, session, clock::system_now()],
    )?;
    Ok(())
}

/// The session the harness conversation `id` runs, if one is bound.
pub fn bound(conn: &Connection, id: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT session_id FROM harness_sessions WHERE harness_session_id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()?)
}
