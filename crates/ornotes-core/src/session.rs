//! Sessions: one orchestrator's body of work in a workspace, recording its
//! harness (spec FR-007 to FR-011), and the events that record each change
//! to a session with its reason (ADR 0005). Closing checks entries and fog,
//! so it lives beside them.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::instruction::{self, Moment};
use crate::types::{HARNESSES, Reason, validate_harness, validate_name};
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::{Value, json};

/// Whether a session is open, closed, or deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Open,
    Closed,
    Deleted,
}

/// A session as agents see it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Session {
    #[serde(skip)]
    pub id: i64,
    #[serde(skip)]
    pub workspace_id: i64,
    pub name: String,
    pub harness: String,
    pub state: SessionState,
    pub write_count: i64,
    pub created_at: String,
    pub last_activity_at: String,
    pub closed_at: Option<String>,
    pub unfinished_count: i64,
    pub fog_count: i64,
}

const SELECT: &str = "SELECT s.id, s.workspace_id, s.name, s.harness, s.write_count, s.created_at,
        s.last_activity_at, s.closed_at, s.deleted_at,
        (SELECT COUNT(*) FROM entries e JOIN statuses st ON st.id = e.status_id
          WHERE e.session_id = s.id AND e.deleted_at IS NULL AND st.status_group != 'done'),
        (SELECT COUNT(*) FROM fog_items f WHERE f.session_id = s.id AND f.resolution IS NULL)
     FROM sessions s";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Session> {
    let closed_at: Option<String> = row.get(7)?;
    let deleted_at: Option<String> = row.get(8)?;
    let state = if deleted_at.is_some() {
        SessionState::Deleted
    } else if closed_at.is_some() {
        SessionState::Closed
    } else {
        SessionState::Open
    };
    Ok(Session {
        id: row.get(0)?,
        workspace_id: row.get(1)?,
        name: row.get(2)?,
        harness: row.get(3)?,
        write_count: row.get(4)?,
        created_at: row.get(5)?,
        last_activity_at: row.get(6)?,
        closed_at,
        state,
        unfinished_count: row.get(9)?,
        fog_count: row.get(10)?,
    })
}

fn not_found(name: &str) -> Error {
    Error::new(
        ErrorCode::SessionNotFound,
        format!("no session is named '{name}' in this workspace; run `ornotes session list --all`"),
    )
}

/// Loads a session by its row ID.
pub fn get(conn: &Connection, id: i64) -> Result<Session> {
    Ok(conn.query_row(&format!("{SELECT} WHERE s.id = ?1"), [id], from_row)?)
}

/// Finds a session that isn't deleted, by its exact name, including case
/// (spec FR-034). A name that differs only in case is refused with
/// `SESSION_NOT_FOUND`, naming the stored spelling in the message and
/// `details.did_you_mean`. A deleted session's name isn't found, and the
/// refusal says to restore it.
pub fn find(conn: &Connection, workspace: &Workspace, name: &str) -> Result<Session> {
    if let Some(found) = conn
        .query_row(
            &format!("{SELECT} WHERE s.workspace_id = ?1 AND s.name = ?2 AND s.deleted_at IS NULL"),
            params![workspace.id, name],
            from_row,
        )
        .optional()?
    {
        return Ok(found);
    }
    if let Some(stored) = find_ignoring_case(conn, workspace, name)? {
        return Err(Error::new(
            ErrorCode::SessionNotFound,
            format!(
                "no session is named '{name}'; names match exactly, including case: did you mean '{}'?",
                stored.name
            ),
        )
        .with_details(json!({"session": name, "did_you_mean": stored.name})));
    }
    let deleted: Option<String> = conn
        .query_row(
            "SELECT name FROM sessions WHERE workspace_id = ?1 AND name = ?2
               AND deleted_at IS NOT NULL ORDER BY deleted_at DESC, id DESC LIMIT 1",
            params![workspace.id, name],
            |row| row.get(0),
        )
        .optional()?;
    Err(match deleted {
        Some(deleted) => Error::new(
            ErrorCode::SessionNotFound,
            format!(
                "the session '{deleted}' is deleted, so nothing names it; run `ornotes session restore {deleted} --reason <text>` first"
            ),
        )
        .with_details(json!({"session": deleted, "deleted": true})),
        None => not_found(name),
    })
}

/// The session that isn't deleted whose name matches `name` ignoring case,
/// which a new or restored session may not share: live session names are
/// unique regardless of case (ADR 0002).
pub fn find_ignoring_case(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
) -> Result<Option<Session>> {
    Ok(conn
        .query_row(
            &format!(
                "{SELECT} WHERE s.workspace_id = ?1 AND s.name = ?2 COLLATE NOCASE AND s.deleted_at IS NULL"
            ),
            params![workspace.id, name],
            from_row,
        )
        .optional()?)
}

/// The row ID of the session a filter names, or `None` for no filter: a
/// name that isn't found is refused (spec FR-031).
pub fn filter_row(
    conn: &Connection,
    workspace: &Workspace,
    name: Option<&str>,
) -> Result<Option<i64>> {
    name.map(|name| find(conn, workspace, name).map(|found| found.id))
        .transpose()
}

/// Finds the open session a write acts in, refusing a closed one.
pub fn acting(conn: &Connection, workspace: &Workspace, name: &str) -> Result<Session> {
    let session = find(conn, workspace, name)?;
    if session.state == SessionState::Closed {
        return Err(Error::new(
            ErrorCode::SessionClosed,
            format!(
                "the session '{name}' is closed; run `ornotes session reopen {name}` to write to it"
            ),
        ));
    }
    Ok(session)
}

/// Starts a new session with its harness, one of [`HARNESSES`], and makes
/// its start instructions pending. Refused with `STALE_SESSIONS` while
/// another session of the workspace is stale (spec FR-041), and with
/// `SESSION_EXISTS` while a session, live or deleted, holds the name ignoring
/// case: a new session never shadows a deleted one, which `restore` could
/// then not reach (spec FR-014). When several deleted sessions share the
/// name, which only data from before this rule can hold, the refusal keeps
/// `details.deleted: true` and lists each, oldest deletion first, in
/// `details.deleted_sessions` as `{session, deleted_at, entry_count}`, and
/// its advice passes `--deleted-at`.
pub fn start(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    harness: &str,
) -> Result<Session> {
    validate_name(name, "session name")?;
    validate_harness(harness)?;
    crate::staleness::ensure_no_stale_sessions(conn, workspace, None)?;
    if let Some(other) = find_ignoring_case(conn, workspace, name)? {
        let other = other.name;
        return Err(Error::new(
            ErrorCode::SessionExists,
            format!(
                "a session named '{other}' already exists, and names are unique regardless of case; run `ornotes session resume {other}` to continue it"
            ),
        ));
    }
    if let Some(deleted) = deleted_ignoring_case(conn, workspace, name)? {
        let candidates = deleted_named(conn, workspace, &deleted)?;
        if candidates.len() > 1 {
            return Err(Error::new(
                ErrorCode::SessionExists,
                format!(
                    "{} deleted sessions are named '{deleted}', deleted at {}, and names are unique regardless of case, deleted sessions included; pick one and run `ornotes session restore {deleted} --deleted-at <time> --reason <text>`, passing its deletion time, to bring it back, or start the session under another name",
                    candidates.len(),
                    deletion_times(&candidates)
                ),
            )
            .with_details(json!({
                "session": deleted,
                "deleted": true,
                "deleted_sessions": candidates
                    .iter()
                    .map(|candidate| json!({
                        "session": deleted,
                        "deleted_at": candidate.deleted_at,
                        "entry_count": candidate.entry_count,
                    }))
                    .collect::<Vec<_>>(),
            })));
        }
        return Err(Error::new(
            ErrorCode::SessionExists,
            format!(
                "a deleted session is named '{deleted}', and names are unique regardless of case, deleted sessions included; run `ornotes session restore {deleted} --reason <text>` to bring it back, or start the session under another name"
            ),
        )
        .with_details(json!({"session": deleted, "deleted": true})));
    }
    let now = clock::now();
    conn.execute(
        "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at)
         VALUES (?1, ?2, ?3, ?4, ?4)",
        params![workspace.id, name, harness, now],
    )?;
    let id = conn.last_insert_rowid();
    record_event(conn, id, EventKind::Started, None, None)?;
    started(conn, workspace, id)
}

/// Loads a session that just started, resumed, or reopened, and makes its
/// start instructions pending (ADR 0006).
fn started(conn: &Connection, workspace: &Workspace, id: i64) -> Result<Session> {
    let session = get(conn, id)?;
    instruction::make_pending(conn, workspace, &session, Moment::Start)?;
    Ok(session)
}

/// A harness change a resume recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HarnessChange {
    pub from: String,
    pub to: String,
}

/// Resumes an open session, recording a new harness when given, and records
/// a `resumed` event, after a `harness_changed` one when the harness changed,
/// and makes the start instructions of its harness pending.
/// A session whose stored harness isn't one of [`HARNESSES`], from before
/// the set was closed, resumes only with a harness from the set. Refused
/// with `STALE_SESSIONS` while another session of the workspace is stale;
/// the session being resumed doesn't count (spec FR-041).
pub fn resume(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    harness: Option<&str>,
) -> Result<(Session, Option<HarnessChange>)> {
    let session = find(conn, workspace, name)?;
    if session.state == SessionState::Closed {
        return Err(Error::new(
            ErrorCode::SessionClosed,
            format!("the session '{name}' is closed; run `ornotes session reopen {name}` first"),
        ));
    }
    match harness {
        Some(harness) => validate_harness(harness)?,
        None if !HARNESSES.contains(&session.harness.as_str()) => {
            return Err(Error::new(
                ErrorCode::HarnessUnknown,
                format!(
                    "the session '{}' records the harness '{}', which OR Notes no longer knows; resume it with --harness <harness>, one of {}",
                    session.name,
                    session.harness,
                    HARNESSES.join(", ")
                ),
            )
            .with_details(json!({
                "harness": session.harness,
                "harnesses": HARNESSES,
            })));
        }
        None => {}
    }
    crate::staleness::ensure_no_stale_sessions(conn, workspace, Some(session.id))?;
    conn.execute(
        "UPDATE sessions SET harness = COALESCE(?2, harness), last_activity_at = ?3 WHERE id = ?1",
        params![session.id, harness, clock::now()],
    )?;
    let change = harness
        .filter(|harness| *harness != session.harness)
        .map(|harness| HarnessChange {
            from: session.harness.clone(),
            to: harness.to_owned(),
        });
    if let Some(change) = &change {
        record_event(
            conn,
            session.id,
            EventKind::HarnessChanged,
            None,
            Some(json!({"from": change.from, "to": change.to})),
        )?;
    }
    record_event(conn, session.id, EventKind::Resumed, None, None)?;
    Ok((started(conn, workspace, session.id)?, change))
}

/// Lists the workspace's sessions, most recently active first: open ones, or
/// open and closed ones with `include_closed`.
pub fn list(
    conn: &Connection,
    workspace: &Workspace,
    include_closed: bool,
) -> Result<Vec<Session>> {
    let closed_filter = if include_closed {
        ""
    } else {
        "AND s.closed_at IS NULL"
    };
    let mut stmt = conn.prepare(&format!(
        "{SELECT} WHERE s.workspace_id = ?1 AND s.deleted_at IS NULL {closed_filter}
         ORDER BY s.last_activity_at DESC, s.id DESC"
    ))?;
    let rows = stmt.query_map([workspace.id], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Reopens a closed session, keeping the reason on its `reopened` event.
/// Reopening counts as a start, so its start instructions become pending.
pub fn reopen(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    reason: &Reason,
) -> Result<Session> {
    let session = find(conn, workspace, name)?;
    if session.state != SessionState::Closed {
        return Err(Error::new(
            ErrorCode::SessionOpen,
            format!("the session '{name}' is already open"),
        ));
    }
    conn.execute(
        "UPDATE sessions SET closed_at = NULL, last_activity_at = ?2 WHERE id = ?1",
        params![session.id, clock::now()],
    )?;
    record_event(
        conn,
        session.id,
        EventKind::Reopened,
        Some(reason.as_str()),
        None,
    )?;
    started(conn, workspace, session.id)
}

/// Deletes a closed session, hiding it and its entries until restored, and
/// keeps the reason on its `deleted` event.
pub fn delete(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    reason: &Reason,
) -> Result<Session> {
    let session = find(conn, workspace, name)?;
    if session.state != SessionState::Closed {
        return Err(Error::new(
            ErrorCode::SessionOpen,
            format!("the session '{name}' is open; close it before you delete it"),
        ));
    }
    conn.execute(
        "UPDATE sessions SET deleted_at = ?2 WHERE id = ?1",
        params![session.id, clock::now()],
    )?;
    record_event(
        conn,
        session.id,
        EventKind::Deleted,
        Some(reason.as_str()),
        None,
    )?;
    get(conn, session.id)
}

/// Restores the deleted session with this exact name, as closed, and keeps
/// the reason on its `restored` event. `deleted_at` picks one by its stored
/// deletion time, matched exactly. Without it, several deleted sessions of
/// the name, which only data from before `start` refused a deleted
/// session's name can hold, are refused with `INVALID_INPUT`, listing each
/// one's deletion time in `details.deleted` (spec FR-014).
pub fn restore(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    deleted_at: Option<&str>,
    reason: &Reason,
) -> Result<Session> {
    let candidates = deleted_named(conn, workspace, name)?;
    if candidates.is_empty() {
        return Err(deleted_not_found(conn, workspace, name));
    }
    let chosen = match deleted_at {
        Some(time) => candidates
            .iter()
            .find(|candidate| candidate.deleted_at == time)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::SessionNotFound,
                    format!(
                        "no deleted session named '{name}' was deleted at {time}; pass --deleted-at with one of {}",
                        deletion_times(&candidates)
                    ),
                )
                .with_details(json!({"session": name, "deleted": candidates}))
            })?,
        None if candidates.len() > 1 => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{} deleted sessions are named '{name}', deleted at {}; pick one with `ornotes session restore {name} --deleted-at <time> --reason <text>`, passing one of those times",
                    candidates.len(),
                    deletion_times(&candidates)
                ),
            )
            .with_details(json!({"session": name, "deleted": candidates})));
        }
        None => &candidates[0],
    };
    if let Some(other) = find_ignoring_case(conn, workspace, name)? {
        let other = other.name;
        return Err(Error::new(
            ErrorCode::SessionExists,
            format!(
                "another session named '{other}' exists, and names are unique regardless of case; to restore this one, run `ornotes session close {other}` if it is open and `ornotes session delete {other} --reason <text>`, then `ornotes session restore {name} --deleted-at {} --reason <text>`",
                chosen.deleted_at
            ),
        )
        .with_details(json!({"session": other, "deleted_at": chosen.deleted_at})));
    }
    let id = chosen.id;
    conn.execute("UPDATE sessions SET deleted_at = NULL WHERE id = ?1", [id])?;
    record_event(conn, id, EventKind::Restored, Some(reason.as_str()), None)?;
    get(conn, id)
}

/// A deleted session a restore may pick, as its refusals list it.
#[derive(Debug, Serialize)]
struct DeletedSession {
    #[serde(skip)]
    id: i64,
    deleted_at: String,
    entry_count: i64,
}

/// The deleted sessions with this exact name, oldest deletion first.
fn deleted_named(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
) -> Result<Vec<DeletedSession>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.deleted_at,
            (SELECT COUNT(*) FROM entries e WHERE e.session_id = s.id AND e.deleted_at IS NULL)
         FROM sessions s WHERE s.workspace_id = ?1 AND s.name = ?2 AND s.deleted_at IS NOT NULL
         ORDER BY s.deleted_at, s.id",
    )?;
    let rows = stmt.query_map(params![workspace.id, name], |row| {
        Ok(DeletedSession {
            id: row.get(0)?,
            deleted_at: row.get(1)?,
            entry_count: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The deletion times of `candidates`, joined for a message.
fn deletion_times(candidates: &[DeletedSession]) -> String {
    candidates
        .iter()
        .map(|candidate| candidate.deleted_at.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The stored name of a deleted session whose name matches `name` ignoring
/// case, the most recently deleted first.
fn deleted_ignoring_case(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT name FROM sessions WHERE workspace_id = ?1 AND name = ?2 COLLATE NOCASE
               AND deleted_at IS NOT NULL ORDER BY deleted_at DESC, id DESC LIMIT 1",
            params![workspace.id, name],
            |row| row.get(0),
        )
        .optional()?)
}

/// The refusal for a restore that names no deleted session: one that
/// differs only in case names the stored spelling (spec FR-034).
fn deleted_not_found(conn: &Connection, workspace: &Workspace, name: &str) -> Error {
    let stored: Option<String> = conn
        .query_row(
            "SELECT name FROM sessions WHERE workspace_id = ?1 AND name = ?2 COLLATE NOCASE
               AND deleted_at IS NOT NULL ORDER BY deleted_at DESC, id DESC LIMIT 1",
            params![workspace.id, name],
            |row| row.get(0),
        )
        .ok();
    match stored {
        Some(stored) => Error::new(
            ErrorCode::SessionNotFound,
            format!(
                "no deleted session is named '{name}'; names match exactly, including case: did you mean '{stored}'?"
            ),
        )
        .with_details(json!({"session": name, "did_you_mean": stored})),
        None => Error::new(
            ErrorCode::SessionNotFound,
            format!("no deleted session is named '{name}'"),
        ),
    }
}

/// Keeps a stale session open on purpose: records a `kept` event with the
/// reason, which restarts its idle clock without counting a write (spec
/// FR-041). A closed session isn't stale, so keeping it is refused with
/// `SESSION_CLOSED`, and a session that isn't stale with `NO_CHANGE`.
pub fn keep(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    reason: &Reason,
) -> Result<Session> {
    let session = find(conn, workspace, name)?;
    if session.state == SessionState::Closed {
        return Err(Error::new(
            ErrorCode::SessionClosed,
            format!(
                "the session '{}' is closed, so it can't be stale and there's nothing to keep",
                session.name
            ),
        ));
    }
    let stale = crate::staleness::stale_sessions(conn, workspace, None)?;
    if !stale.iter().any(|item| item.name == session.name) {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "the session '{}' isn't stale, so there's nothing to keep; nothing changed",
                session.name
            ),
        )
        .with_details(json!({"session": session.name})));
    }
    record_event(
        conn,
        session.id,
        EventKind::Kept,
        Some(reason.as_str()),
        None,
    )?;
    get(conn, session.id)
}

/// Counts one write in a session and returns its new write count.
pub fn record_write(conn: &Connection, session_id: i64) -> Result<i64> {
    Ok(conn.query_row(
        "UPDATE sessions SET write_count = write_count + 1, last_activity_at = ?2
          WHERE id = ?1 RETURNING write_count",
        params![session_id, clock::now()],
        |row| row.get(0),
    )?)
}

/// The kind of a session event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Started,
    Resumed,
    HarnessChanged,
    Closed,
    Reopened,
    Deleted,
    Restored,
    Kept,
}

impl EventKind {
    /// The stored and JSON form, such as `harness_changed`.
    pub fn as_str(self) -> &'static str {
        match self {
            EventKind::Started => "started",
            EventKind::Resumed => "resumed",
            EventKind::HarnessChanged => "harness_changed",
            EventKind::Closed => "closed",
            EventKind::Reopened => "reopened",
            EventKind::Deleted => "deleted",
            EventKind::Restored => "restored",
            EventKind::Kept => "kept",
        }
    }

    /// The readable form, such as `harness changed`.
    pub fn label(self) -> &'static str {
        match self {
            EventKind::HarnessChanged => "harness changed",
            other => other.as_str(),
        }
    }

    fn parse(text: &str) -> EventKind {
        match text {
            "started" => EventKind::Started,
            "resumed" => EventKind::Resumed,
            "harness_changed" => EventKind::HarnessChanged,
            "closed" => EventKind::Closed,
            "reopened" => EventKind::Reopened,
            "deleted" => EventKind::Deleted,
            "restored" => EventKind::Restored,
            _ => EventKind::Kept,
        }
    }
}

/// One change to a session, with its reason (ADR 0005).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionEvent {
    /// The session the event is about.
    pub session: String,
    pub kind: EventKind,
    /// Why, for a change that needs a reason; null otherwise.
    pub reason: Option<String>,
    /// More about the change, such as a harness change's `{from, to}`.
    pub details: Option<Value>,
    /// The session that made the change.
    pub acting_session: Option<String>,
    pub at: String,
}

/// How many recent events a session's resume shows.
pub const RECENT_EVENTS: i64 = 10;

/// Records an event about `session_id`, made by that session itself, in the
/// caller's transaction.
pub(crate) fn record_event(
    conn: &Connection,
    session_id: i64,
    kind: EventKind,
    reason: Option<&str>,
    details: Option<Value>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO session_events (session_id, kind, reason, details, acting_session_id, at)
         VALUES (?1, ?2, ?3, ?4, ?1, ?5)",
        params![
            session_id,
            kind.as_str(),
            reason,
            details.map(|details| details.to_string()),
            clock::now()
        ],
    )?;
    Ok(())
}

const EVENT_SELECT: &str = "SELECT s.name, ev.kind, ev.reason, ev.details, a.name, ev.at
   FROM session_events ev
   JOIN sessions s ON s.id = ev.session_id
   LEFT JOIN sessions a ON a.id = ev.acting_session_id";

fn event_from_row(row: &Row<'_>) -> rusqlite::Result<SessionEvent> {
    let kind: String = row.get(1)?;
    let details: Option<String> = row.get(3)?;
    Ok(SessionEvent {
        session: row.get(0)?,
        kind: EventKind::parse(&kind),
        reason: row.get(2)?,
        details: details.and_then(|text| serde_json::from_str(&text).ok()),
        acting_session: row.get(4)?,
        at: row.get(5)?,
    })
}

/// A session's most recent events, newest first, at most `limit`.
pub fn recent_events(
    conn: &Connection,
    session: &Session,
    limit: i64,
) -> Result<Vec<SessionEvent>> {
    let mut stmt = conn.prepare(&format!(
        "{EVENT_SELECT} WHERE ev.session_id = ?1 ORDER BY ev.id DESC LIMIT ?2"
    ))?;
    let rows = stmt.query_map(params![session.id, limit], event_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The workspace's session events after the time `after`, newest first,
/// optionally only those about the session named `session`, which must
/// exist and not be deleted. Without a session, events about deleted
/// sessions are kept, since their deletion is one of them.
pub fn events_after(
    conn: &Connection,
    workspace: &Workspace,
    after: &str,
    session: Option<&str>,
) -> Result<Vec<SessionEvent>> {
    let session_row = filter_row(conn, workspace, session)?;
    let mut stmt = conn.prepare(&format!(
        "{EVENT_SELECT} WHERE s.workspace_id = ?1 AND ev.at > ?2
           AND (?3 IS NULL OR s.id = ?3)
         ORDER BY ev.id DESC"
    ))?;
    let rows = stmt.query_map(params![workspace.id, after, session_row], event_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
