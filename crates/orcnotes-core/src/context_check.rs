//! The context check: a session that hasn't been resumed for the workspace's
//! context-check-every writes or context-check-after time has its session
//! writes held until `session resume`, so an agent whose context was
//! compacted or lost re-reads where it stands (retro-findings FR-070 to
//! FR-076, ADR 0022).
//!
//! It counts from the session's latest start, resume, reopen, or
//! `session context` re-arm, whose session event records the session's
//! write count then. It never touches an instruction's cadence: a resume
//! makes the start instructions pending, as it always has.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::session::{self, Session};
use crate::workspace::{self, Workspace};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::json;

/// Where a session's context check stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContextCheck {
    /// The session writes since the latest start, resume, reopen, or re-arm.
    pub writes_since: i64,
    /// The writes that bring it due.
    pub every: i64,
    /// The time it comes due, whatever the writes.
    pub due_at: String,
    /// When the latest start, resume, reopen, or re-arm was.
    #[serde(skip)]
    pub since: String,
    /// The seconds after `since` that bring it due.
    #[serde(skip)]
    pub after_secs: i64,
    /// The session event it counts from, which identifies the hold.
    #[serde(skip)]
    pub event: i64,
}

impl ContextCheck {
    /// The seconds since the latest start, resume, reopen, or re-arm, as
    /// the current write's clock reads them.
    pub fn elapsed_secs(&self) -> i64 {
        clock::seconds_since(&self.since).unwrap_or(0).max(0)
    }

    /// Whether the next session write is held.
    pub fn is_due(&self) -> bool {
        self.writes_since >= self.every || self.elapsed_secs() >= self.after_secs
    }

    /// The writes left before it comes due, at least zero.
    pub fn writes_left(&self) -> i64 {
        (self.every - self.writes_since).max(0)
    }
}

/// The session's context check: its writes and time since its latest start,
/// resume, reopen, or re-arm, against the workspace's thresholds.
pub fn state(conn: &Connection, workspace: &Workspace, session: &Session) -> Result<ContextCheck> {
    let settings = workspace::settings(conn, workspace)?;
    let latest: Option<(i64, String, Option<String>)> = conn
        .query_row(
            "SELECT id, at, details FROM session_events
              WHERE session_id = ?1 AND kind IN ('started', 'resumed', 'reopened', 'context_reloaded')
              ORDER BY id DESC LIMIT 1",
            [session.id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let (event, since, base) = match latest {
        Some((event, at, details)) => {
            let base = details
                .and_then(|details| serde_json::from_str::<serde_json::Value>(&details).ok())
                .and_then(|details| {
                    details
                        .get(session::START_WRITE_COUNT)
                        .and_then(serde_json::Value::as_i64)
                })
                .unwrap_or(0);
            (event, at, base)
        }
        None => (0, session.created_at.clone(), 0),
    };
    let after_secs = settings.context_check_after_secs();
    let due_at =
        time::OffsetDateTime::parse(&since, &time::format_description::well_known::Rfc3339)
            .ok()
            .and_then(|at| at.checked_add(time::Duration::seconds(after_secs)))
            .map(clock::format)
            .unwrap_or_else(|| since.clone());
    let write_count: i64 = conn.query_row(
        "SELECT write_count FROM sessions WHERE id = ?1",
        [session.id],
        |row| row.get(0),
    )?;
    Ok(ContextCheck {
        writes_since: (write_count - base).max(0),
        every: settings.context_check_every(),
        due_at,
        since,
        after_secs,
        event,
    })
}

/// Refuses a session write with `CONTEXT_CHECK` while the session's context
/// check is due (FR-070, FR-073). The refusal is one line, on the first
/// refusal and every later one, and its hold is the latest start, resume,
/// reopen, or re-arm it counts from (FR-041).
pub fn ensure_not_due(conn: &Connection, workspace: &Workspace, session: &Session) -> Result<()> {
    let check = state(conn, workspace, session)?;
    if !check.is_due() {
        return Ok(());
    }
    let line = format!(
        "Refused: this session hasn't been resumed for {} {} and {}; if your context was compacted or lost, it no longer holds Orc Notes' rules. Run `orcnotes session resume {}`, then this command again.",
        check.writes_since,
        if check.writes_since == 1 {
            "write"
        } else {
            "writes"
        },
        hours_and_minutes(check.elapsed_secs()),
        session.name
    );
    Err(Error::new(ErrorCode::ContextCheck, line.clone())
        .with_details(json!({
            "session": session.name,
            "writes": check.writes_since,
            "since": check.since,
            "every": check.every,
            "after": check.after_secs,
        }))
        .with_hold(format!("context:{}", check.event), line))
}

/// A span as hours and minutes, such as `1h12m`, `45m`, or `0m`.
fn hours_and_minutes(seconds: i64) -> String {
    let minutes = seconds.max(0) / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h{minutes}m"),
    }
}
