//! The session log: a chronological, append-only journal belonging to one
//! session, for decisions, approvals, merges, and other events that aren't one
//! entry's state. Lines are never edited or removed.

use crate::clock;
use crate::entry::{self, Since};
use crate::error::{Error, ErrorCode, Result};
use crate::next_step;
use crate::session::{self, Session};
use crate::version::entry_id;
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

/// The longest text one log line holds, in characters.
pub const MAX_TEXT: usize = 4_000;

/// How many lines `ornotes log` lists when no limit is given.
pub const DEFAULT_LIMIT: usize = 50;

/// One line of a session log.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LogLine {
    #[serde(skip)]
    pub row: i64,
    pub text: String,
    pub session: String,
    pub entries: Vec<String>,
    pub written_at: String,
}

/// A page of log lines, oldest first, and how many earlier lines that
/// matched were left out by the limit.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LogPage {
    pub log_lines: Vec<LogLine>,
    pub omitted: usize,
}

/// What to list from the log.
#[derive(Debug, Clone, Default)]
pub struct LogFilter {
    /// Only this session's lines; every session's when `None`.
    pub session: Option<String>,
    /// Only lines written after this point.
    pub since: Option<Since>,
    /// Only the most recent lines, this many; [`DEFAULT_LIMIT`] when `None`.
    pub limit: Option<usize>,
}

fn validate_text(text: &str) -> Result<()> {
    if text.trim().is_empty() || text.chars().count() > MAX_TEXT {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!("a log line needs 1 to {MAX_TEXT} characters of text"),
        ));
    }
    Ok(())
}

/// Writes a line in the acting session's log, naming the related entries.
/// Each must be a live entry of the workspace, named once: a deleted entry is
/// refused, so log a deletion before you delete the entry.
pub fn add(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    text: &str,
    entries: &[String],
) -> Result<LogLine> {
    validate_text(text)?;
    let mut rows: Vec<i64> = Vec::new();
    for id in entries {
        let row = entry::get_live(conn, workspace, id)?.row;
        if rows.contains(&row) {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!("{id} is named twice; name each entry once"),
            ));
        }
        rows.push(row);
    }
    next_step::ensure_present(conn, &rows)?;
    conn.execute(
        "INSERT INTO log_lines (session_id, text, written_at) VALUES (?1, ?2, ?3)",
        params![acting.id, text, clock::now()],
    )?;
    let line = conn.last_insert_rowid();
    for row in rows {
        conn.execute(
            "INSERT INTO log_line_entries (log_line_id, entry_id) VALUES (?1, ?2)",
            params![line, row],
        )?;
    }
    load(conn, line)
}

fn load(conn: &Connection, row: i64) -> Result<LogLine> {
    let (text, session, written_at): (String, String, String) = conn.query_row(
        "SELECT l.text, s.name, l.written_at FROM log_lines l
           JOIN sessions s ON s.id = l.session_id WHERE l.id = ?1",
        [row],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    Ok(LogLine {
        row,
        text,
        session,
        entries: line_entries(conn, row)?,
        written_at,
    })
}

fn line_entries(conn: &Connection, row: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT e.number FROM log_line_entries le JOIN entries e ON e.id = le.entry_id
          WHERE le.log_line_id = ?1 ORDER BY e.number",
    )?;
    let numbers = stmt.query_map([row], |r| r.get::<_, i64>(0))?;
    Ok(numbers
        .map(|number| number.map(entry_id))
        .collect::<rusqlite::Result<_>>()?)
}

/// The stored time a `--since` point stands for: a time as given, or the
/// moment a version was written.
fn since_time(conn: &Connection, workspace: &Workspace, since: &Since) -> Result<String> {
    match since {
        Since::Time(time) => Ok(time.clone()),
        Since::Version { entry, version } => {
            let row = entry::find_row(conn, workspace, entry)?;
            conn.query_row(
                "SELECT written_at FROM entry_versions WHERE entry_id = ?1 AND version = ?2",
                params![row, version],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::VersionNotFound,
                    format!("{entry} has no version {version}"),
                )
            })
        }
    }
}

/// Lists the most recent log lines of the workspace or one session, oldest
/// first, leaving out those of deleted sessions.
pub fn list(conn: &Connection, workspace: &Workspace, filter: &LogFilter) -> Result<LogPage> {
    let session_row = filter
        .session
        .as_deref()
        .map(|name| session::find(conn, workspace, name).map(|found| found.id))
        .transpose()?;
    let after = filter
        .since
        .as_ref()
        .map(|since| since_time(conn, workspace, since))
        .transpose()?;
    let limit = filter.limit.unwrap_or(DEFAULT_LIMIT);
    const MATCHING: &str = "FROM log_lines l JOIN sessions s ON s.id = l.session_id
         WHERE s.workspace_id = ?1 AND s.deleted_at IS NULL
           AND (?2 IS NULL OR l.session_id = ?2) AND (?3 IS NULL OR l.written_at > ?3)";
    let total: i64 = conn.query_row(
        &format!("SELECT COUNT(*) {MATCHING}"),
        params![workspace.id, session_row, after],
        |r| r.get(0),
    )?;
    let rows: Vec<i64> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT l.id {MATCHING} ORDER BY l.id DESC LIMIT ?4"
        ))?;
        stmt.query_map(
            params![workspace.id, session_row, after, limit as i64],
            |r| r.get(0),
        )?
        .collect::<rusqlite::Result<_>>()?
    };
    let mut log_lines = rows
        .into_iter()
        .map(|row| load(conn, row))
        .collect::<Result<Vec<_>>>()?;
    log_lines.reverse();
    let omitted = (total as usize).saturating_sub(log_lines.len());
    Ok(LogPage { log_lines, omitted })
}

/// The most recent `count` lines of one session's log, oldest first.
pub fn recent(conn: &Connection, session: &Session, count: usize) -> Result<Vec<LogLine>> {
    let rows: Vec<i64> = {
        let mut stmt = conn
            .prepare("SELECT id FROM log_lines WHERE session_id = ?1 ORDER BY id DESC LIMIT ?2")?;
        stmt.query_map(params![session.id, count as i64], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut lines = rows
        .into_iter()
        .map(|row| load(conn, row))
        .collect::<Result<Vec<_>>>()?;
    lines.reverse();
    Ok(lines)
}
