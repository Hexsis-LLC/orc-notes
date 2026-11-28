//! Sessions: one orchestrator's body of work in a workspace, recording its
//! harness (spec FR-007 to FR-011). Closing checks entries and fog, so it
//! lives beside them.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::types::{HARNESSES, validate_harness, validate_name};
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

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
        (SELECT COUNT(*) FROM fog_items f WHERE f.session_id = s.id)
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

/// Finds a session that isn't deleted, by name (ignoring case).
pub fn find(conn: &Connection, workspace: &Workspace, name: &str) -> Result<Session> {
    conn.query_row(
        &format!(
            "{SELECT} WHERE s.workspace_id = ?1 AND s.name = ?2 COLLATE NOCASE AND s.deleted_at IS NULL"
        ),
        params![workspace.id, name],
        from_row,
    )
    .optional()?
    .ok_or_else(|| not_found(name))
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

/// Starts a new session with its harness, one of [`HARNESSES`].
pub fn start(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    harness: &str,
) -> Result<Session> {
    validate_name(name, "session name")?;
    validate_harness(harness)?;
    if find(conn, workspace, name).is_ok() {
        return Err(Error::new(
            ErrorCode::SessionExists,
            format!(
                "a session named '{name}' already exists; run `ornotes session resume {name}` to continue it"
            ),
        ));
    }
    let now = clock::now();
    conn.execute(
        "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at)
         VALUES (?1, ?2, ?3, ?4, ?4)",
        params![workspace.id, name, harness, now],
    )?;
    get(conn, conn.last_insert_rowid())
}

/// Resumes an open session, recording a new harness when given. A session
/// whose stored harness isn't one of [`HARNESSES`], from before the set was
/// closed, resumes only with a harness from the set.
pub fn resume(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    harness: Option<&str>,
) -> Result<Session> {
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
            .with_details(serde_json::json!({
                "harness": session.harness,
                "harnesses": HARNESSES,
            })));
        }
        None => {}
    }
    conn.execute(
        "UPDATE sessions SET harness = COALESCE(?2, harness), last_activity_at = ?3 WHERE id = ?1",
        params![session.id, harness, clock::now()],
    )?;
    get(conn, session.id)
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

/// Reopens a closed session.
pub fn reopen(conn: &Connection, workspace: &Workspace, name: &str) -> Result<Session> {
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
    get(conn, session.id)
}

/// Deletes a closed session, hiding it and its entries until restored.
pub fn delete(conn: &Connection, workspace: &Workspace, name: &str) -> Result<Session> {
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
    get(conn, session.id)
}

/// Restores the most recently deleted session with this name, as closed.
pub fn restore(conn: &Connection, workspace: &Workspace, name: &str) -> Result<Session> {
    let id: i64 = conn
        .query_row(
            "SELECT id FROM sessions WHERE workspace_id = ?1 AND name = ?2 COLLATE NOCASE
               AND deleted_at IS NOT NULL ORDER BY deleted_at DESC, id DESC LIMIT 1",
            params![workspace.id, name],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| {
            Error::new(
                ErrorCode::SessionNotFound,
                format!("no deleted session is named '{name}'"),
            )
        })?;
    if find(conn, workspace, name).is_ok() {
        return Err(Error::new(
            ErrorCode::SessionExists,
            format!(
                "another session named '{name}' exists; it must be deleted before this one can be restored"
            ),
        ));
    }
    conn.execute("UPDATE sessions SET deleted_at = NULL WHERE id = ?1", [id])?;
    get(conn, id)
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
