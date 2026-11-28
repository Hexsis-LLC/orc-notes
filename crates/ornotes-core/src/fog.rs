//! Fog items: known unknowns on a map, each belonging to one session and
//! attached to its top level or to any entry, which makes that entry a map.

use crate::clock;
use crate::entry::{self, Entry, NewEntry};
use crate::error::{Error, ErrorCode, Result};
use crate::session::{self, Session};
use crate::types::StatusGroup;
use crate::version::entry_id;
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

/// A fog item as agents see it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FogItem {
    #[serde(skip)]
    pub row: i64,
    pub id: String,
    pub title: String,
    pub session: String,
    pub entry: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Parses a fog ID such as `f3` into its number.
pub fn parse_id(text: &str) -> Result<i64> {
    text.strip_prefix('f')
        .filter(|number| !number.starts_with('+'))
        .and_then(|number| number.parse::<i64>().ok())
        .filter(|number| *number >= 1)
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidInput,
                format!("'{text}' isn't a fog ID; fog IDs look like f3"),
            )
        })
}

const SELECT: &str = "SELECT f.id, f.number, f.title, s.name, e.number, f.created_at, f.updated_at
   FROM fog_items f
   JOIN sessions s ON s.id = f.session_id
   LEFT JOIN entries e ON e.id = f.entry_id";

fn from_row(row: &Row<'_>) -> rusqlite::Result<FogItem> {
    Ok(FogItem {
        row: row.get(0)?,
        id: format!("f{}", row.get::<_, i64>(1)?),
        title: row.get(2)?,
        session: row.get(3)?,
        entry: row.get::<_, Option<i64>>(4)?.map(entry_id),
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
    })
}

fn load(conn: &Connection, row: i64) -> Result<FogItem> {
    Ok(conn.query_row(&format!("{SELECT} WHERE f.id = ?1"), [row], from_row)?)
}

/// Finds a fog item by ID, leaving out those of deleted sessions.
pub fn get(conn: &Connection, workspace: &Workspace, id: &str) -> Result<FogItem> {
    let number = parse_id(id)?;
    conn.query_row(
        &format!("{SELECT} WHERE f.workspace_id = ?1 AND f.number = ?2 AND s.deleted_at IS NULL"),
        params![workspace.id, number],
        from_row,
    )
    .optional()?
    .ok_or_else(|| {
        Error::new(
            ErrorCode::FogNotFound,
            format!("no fog item is {id} in this workspace"),
        )
    })
}

fn validate_title(title: &str) -> Result<()> {
    entry::validate_title(title)
}

/// Refuses to attach fog to an entry in the done group: an entry can't be
/// finished while it holds fog. Checked before the change, which doesn't
/// touch the entry's status.
fn refuse_finished(entry: &Entry) -> Result<()> {
    if entry.status_group == StatusGroup::Done {
        return Err(Error::new(
            ErrorCode::EntryHoldsFog,
            format!(
                "{} is in the done status '{}', and an entry can't be finished while it holds fog; move it out of the done group first, or leave out --entry to put the fog item at the session's top level",
                entry.id, entry.status
            ),
        ));
    }
    Ok(())
}

/// Adds a fog item: on an entry, in that entry's session, or else at the
/// acting session's top level.
pub fn add(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    title: &str,
    entry: Option<&str>,
) -> Result<FogItem> {
    validate_title(title)?;
    let (session_row, entry_row) = match entry {
        Some(id) => {
            let entry = entry::get_live(conn, workspace, id)?;
            let owner = session::find(conn, workspace, &entry.session)?;
            if owner.state != session::SessionState::Open {
                return Err(Error::new(
                    ErrorCode::SessionClosed,
                    format!(
                        "{id} belongs to the closed session '{}', which can't hold fog; run `ornotes session reopen {}` first",
                        owner.name, owner.name
                    ),
                ));
            }
            refuse_finished(&entry)?;
            let session_row = owner.id;
            (session_row, Some(entry.row))
        }
        None => (acting.id, None),
    };
    let number: i64 = conn.query_row(
        "UPDATE workspaces SET next_fog_number = next_fog_number + 1 WHERE id = ?1 RETURNING next_fog_number - 1",
        [workspace.id],
        |row| row.get(0),
    )?;
    let now = clock::now();
    conn.execute(
        "INSERT INTO fog_items (workspace_id, number, session_id, entry_id, title, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![workspace.id, number, session_row, entry_row, title, now],
    )?;
    load(conn, conn.last_insert_rowid())
}

/// Lists fog items, optionally only one session's or one entry's.
pub fn list(
    conn: &Connection,
    workspace: &Workspace,
    session: Option<&str>,
    entry: Option<&str>,
) -> Result<Vec<FogItem>> {
    let entry_row = entry
        .map(|id| entry::find_row(conn, workspace, id))
        .transpose()?;
    let mut stmt = conn.prepare(&format!(
        "{SELECT} WHERE f.workspace_id = ?1 AND s.deleted_at IS NULL
           AND (?2 IS NULL OR s.name = ?2 COLLATE NOCASE) AND (?3 IS NULL OR f.entry_id = ?3)
         ORDER BY f.number"
    ))?;
    let rows = stmt.query_map(params![workspace.id, session, entry_row], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Retitles a fog item.
pub fn edit(conn: &Connection, workspace: &Workspace, title: &str, id: &str) -> Result<FogItem> {
    let fog = get(conn, workspace, id)?;
    validate_title(title)?;
    conn.execute(
        "UPDATE fog_items SET title = ?2, updated_at = ?3 WHERE id = ?1",
        params![fog.row, title, clock::now()],
    )?;
    load(conn, fog.row)
}

/// Turns a fog item into an entry in its session, in `status` (not a
/// done-group status), part of the entry it was attached to, and removes the
/// fog item.
pub fn promote(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    workflow: &str,
    status: &str,
) -> Result<Entry> {
    let fog = get(conn, workspace, id)?;
    let owner: i64 = conn.query_row(
        "SELECT session_id FROM fog_items WHERE id = ?1",
        [fog.row],
        |r| r.get(0),
    )?;
    let new = NewEntry {
        title: fog.title.clone(),
        workflow: workflow.to_owned(),
        status: status.to_owned(),
        parent: fog.entry.clone(),
        ..Default::default()
    };
    conn.execute("DELETE FROM fog_items WHERE id = ?1", [fog.row])?;
    entry::add_in(conn, workspace, acting, owner, &new)
}

/// Moves a fog item to another open session's top level, or to an entry in
/// that session.
pub fn move_to(
    conn: &Connection,
    workspace: &Workspace,
    id: &str,
    to_session: &str,
    entry: Option<&str>,
) -> Result<FogItem> {
    let fog = get(conn, workspace, id)?;
    let target = session::acting(conn, workspace, to_session)?;
    let entry_row = match entry {
        Some(entry_id) => {
            let entry = entry::get_live(conn, workspace, entry_id)?;
            if entry.session != target.name {
                return Err(Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "{entry_id} belongs to the session '{}', not '{}'",
                        entry.session, target.name
                    ),
                ));
            }
            refuse_finished(&entry)?;
            Some(entry.row)
        }
        None => None,
    };
    conn.execute(
        "UPDATE fog_items SET session_id = ?2, entry_id = ?3, updated_at = ?4 WHERE id = ?1",
        params![fog.row, target.id, entry_row, clock::now()],
    )?;
    load(conn, fog.row)
}

/// Moves every fog item attached to an entry to its session's top level, as
/// deleting the entry does, and returns their IDs in order.
pub(crate) fn move_to_top_level(conn: &Connection, entry_row: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "UPDATE fog_items SET entry_id = NULL, updated_at = ?2 WHERE entry_id = ?1 RETURNING number",
    )?;
    let mut numbers = stmt
        .query_map(params![entry_row, clock::now()], |row| row.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    numbers.sort_unstable();
    Ok(numbers.into_iter().map(|n| format!("f{n}")).collect())
}

/// Removes a fog item.
pub fn remove(conn: &Connection, workspace: &Workspace, id: &str) -> Result<FogItem> {
    let fog = get(conn, workspace, id)?;
    conn.execute("DELETE FROM fog_items WHERE id = ?1", [fog.row])?;
    Ok(fog)
}
