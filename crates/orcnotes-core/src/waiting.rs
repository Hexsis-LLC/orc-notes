//! What waits on the human: each live entry in a status that needs the
//! human, how long it has waited, and what its human note asks of the person
//! (wake-triggers-deadlines FR-020 to FR-022, FR-025). The CLI's
//! `orcnotes waiting` reads it, and the app reads the waited-since time
//! through it too.

use crate::clock;
use crate::entry::{Owner, owner_from};
use crate::error::Result;
use crate::note_shape;
use crate::session;
use crate::version::entry_id;
use crate::workspace::Workspace;
use rusqlite::{Connection, params};
use serde::Serialize;

/// The heading of a human note's section that says what the agent needs
/// from the person.
pub const NEED_HEADING: &str = "What I need from you";

/// What waits on the human in a workspace or a session.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Waiting {
    /// Every live entry in a status that needs the human, longest waiting
    /// first.
    pub waiting_on_human: Vec<WaitingItem>,
}

/// One entry waiting on the human.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WaitingItem {
    pub entry: String,
    pub title: String,
    pub session: String,
    pub status: String,
    /// The earliest time from which every version up to now has had a
    /// status that needs the human ([`waiting_since`]).
    pub waiting_since: String,
    /// The whole seconds from `waiting_since` to now.
    pub waiting_secs: i64,
    /// The text of its human note's `## What I need from you` section, or
    /// `None` when the note has none, as a note from before the shape rule
    /// may not, or the entry has no note.
    pub need: Option<String>,
    /// Who owns it (sync-service FR-029).
    pub owner: Owner,
    /// Whether it has a human note at all, so a reader tells a note
    /// without the section (`need` null, read the note) from no note.
    pub has_human_note: bool,
}

/// What waits on the human in `workspace`, or only in the session named
/// `session`, which must exist (`SESSION_NOT_FOUND`).
pub fn read(conn: &Connection, workspace: &Workspace, session: Option<&str>) -> Result<Waiting> {
    let session = session::filter_row(conn, workspace, session)?;
    let mut stmt = conn.prepare(
        "SELECT e.id, e.number, e.title, s.name, st.name, e.human_note, e.updated_at,
                s.name, s.harness,
                (SELECT m.gid FROM machines m WHERE m.id = s.machine_id),
                (SELECT m.name FROM machines m WHERE m.id = s.machine_id)
           FROM entries e
           JOIN statuses st ON st.id = e.status_id
           JOIN sessions s ON s.id = e.session_id
          WHERE e.workspace_id = ?1 AND e.deleted_at IS NULL AND s.deleted_at IS NULL
            AND st.needs_human = 1 AND (?2 IS NULL OR s.id = ?2)",
    )?;
    let rows = stmt
        .query_map(params![workspace.id, session], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(6)?,
                row.get::<_, Option<String>>(5)?,
                WaitingItem {
                    entry: entry_id(row.get(1)?),
                    title: row.get(2)?,
                    session: row.get(3)?,
                    status: row.get(4)?,
                    waiting_since: String::new(),
                    waiting_secs: 0,
                    need: None,
                    owner: owner_from(row, 7)?,
                    has_human_note: false,
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut items = Vec::with_capacity(rows.len());
    for (row, updated_at, note, mut item) in rows {
        item.waiting_since = waiting_since(conn, row)?.unwrap_or(updated_at);
        item.waiting_secs = clock::seconds_since(&item.waiting_since)
            .unwrap_or(0)
            .max(0);
        item.has_human_note = note.is_some();
        item.need = note
            .as_deref()
            .and_then(|note| note_shape::section(note, NEED_HEADING));
        items.push(item);
    }
    items.sort_by(|a, b| {
        a.waiting_since
            .cmp(&b.waiting_since)
            .then_with(|| entry_number(&a.entry).cmp(&entry_number(&b.entry)))
    });
    Ok(Waiting {
        waiting_on_human: items,
    })
}

/// When the entry `row` began waiting on the human: the time written of the
/// earliest version from which every version up to its latest has a status
/// that needs the human, in version order. It reads the time each version
/// was written, never when this machine received it, so every machine that
/// holds the entry gives the same time. `None` when its latest version
/// doesn't need the human, as when a status gained the mark without a
/// version of the entry.
pub fn waiting_since(conn: &Connection, row: i64) -> Result<Option<String>> {
    let mut stmt = conn.prepare(
        "SELECT written_at, COALESCE(json_extract(snapshot, '$.needs_human'), 0)
           FROM entry_versions WHERE entry_id = ?1 ORDER BY version DESC",
    )?;
    let mut since = None;
    let mut rows = stmt.query([row])?;
    while let Some(version) = rows.next()? {
        if !version.get::<_, bool>(1)? {
            break;
        }
        since = Some(version.get::<_, String>(0)?);
    }
    Ok(since)
}

fn entry_number(id: &str) -> i64 {
    id.trim_start_matches('e').parse().unwrap_or(i64::MAX)
}
