//! Fog items: known unknowns on a map, each belonging to one session and
//! attached to its top level or to any entry, which makes that entry a map.
//!
//! A fog item ends in one of two ways, `promote` or `dismiss`, and neither
//! deletes it: it keeps its row with a resolution, so only open fog (no
//! resolution) blocks finishing an entry or closing a session, and dismissed
//! fog stays visible to agents with its reason. Every change is recorded in
//! `fog_events` (spec FR-028, ADR 0005).

use crate::clock;
use crate::entry::{self, Entry, NewEntry, Since};
use crate::error::{Error, ErrorCode, Result};
use crate::next_step::{self, NextStep};
use crate::renamed::{advised_span, flag};
use crate::session::{self, Session};
use crate::types::{HumanNote, Reason, StatusGroup};
use crate::version::entry_id;
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::{Value, json};

/// How a fog item ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Resolution {
    /// Turned into an entry.
    Promoted,
    /// Dismissed with a reason.
    Dismissed,
}

impl Resolution {
    fn parse(text: &str) -> Option<Resolution> {
        match text {
            "promoted" => Some(Resolution::Promoted),
            "dismissed" => Some(Resolution::Dismissed),
            _ => None,
        }
    }
}

/// A fog item as agents see it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FogItem {
    #[serde(skip)]
    pub row: i64,
    pub id: String,
    pub title: String,
    pub session: String,
    pub entry: Option<String>,
    /// `None` while the fog item is open.
    pub resolution: Option<Resolution>,
    /// The reason it was dismissed.
    pub reason: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl FogItem {
    /// Whether it is still open: neither promoted nor dismissed.
    pub fn is_open(&self) -> bool {
        self.resolution.is_none()
    }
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

const SELECT: &str = "SELECT f.id, f.number, f.title, s.name, e.number, f.resolution, f.reason,
        f.created_at, f.updated_at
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
        resolution: row
            .get::<_, Option<String>>(5)?
            .as_deref()
            .and_then(Resolution::parse),
        reason: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

fn load(conn: &Connection, row: i64) -> Result<FogItem> {
    Ok(conn.query_row(&format!("{SELECT} WHERE f.id = ?1"), [row], from_row)?)
}

/// Finds a fog item by ID, open or resolved, leaving out those of deleted
/// sessions.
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

/// Finds an open fog item, for a change. A promoted or dismissed one can't
/// change and is refused with `INVALID_INPUT`, saying how it ended.
pub fn get_open(conn: &Connection, workspace: &Workspace, id: &str) -> Result<FogItem> {
    let fog = get(conn, workspace, id)?;
    let message = match fog.resolution {
        None => return Ok(fog),
        Some(Resolution::Dismissed) => format!(
            "{} was dismissed ({}), so it can't change; if the question is back, add a new fog item with {}",
            fog.id,
            fog.reason.as_deref().unwrap_or("no reason recorded"),
            advised_span("orcnotes fog add", &[])
        ),
        Some(Resolution::Promoted) => {
            let promoted: Option<i64> = conn.query_row(
                "SELECT e.number FROM fog_items f LEFT JOIN entries e ON e.id = f.promoted_entry_id
                  WHERE f.id = ?1",
                [fog.row],
                |r| r.get(0),
            )?;
            match promoted {
                Some(number) => format!(
                    "{} was promoted to {}, so it can't change; change {} instead",
                    fog.id,
                    entry_id(number),
                    entry_id(number)
                ),
                None => format!("{} was promoted, so it can't change", fog.id),
            }
        }
    };
    Err(
        Error::new(ErrorCode::InvalidInput, message).with_details(json!({
            "fog": fog.id,
            "resolution": fog.resolution,
            "reason": fog.reason,
        })),
    )
}

fn validate_title(title: &str) -> Result<()> {
    entry::validate_title(title)
}

/// Records one change to a fog item in `fog_events`, in the caller's
/// transaction, with the acting session.
fn record(
    conn: &Connection,
    fog_row: i64,
    acting: i64,
    kind: &str,
    reason: Option<&str>,
    details: Value,
) -> Result<()> {
    conn.execute(
        "INSERT INTO fog_events (fog_id, session_id, kind, reason, details, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            fog_row,
            acting,
            kind,
            reason,
            details.to_string(),
            clock::now()
        ],
    )?;
    Ok(())
}

/// Where a fog item is: its session and the entry it is attached to.
fn place(fog: &FogItem) -> Value {
    json!({"session": fog.session, "entry": fog.entry})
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

/// Refuses a write to a fog item another session owns: a session writes
/// only to its own work (FR-013). Checked before the change, which doesn't
/// touch the fog item's session.
fn ensure_in_acting_session(conn: &Connection, fog: &FogItem, acting: &Session) -> Result<()> {
    let owner: i64 = conn.query_row(
        "SELECT session_id FROM fog_items WHERE id = ?1",
        [fog.row],
        |row| row.get(0),
    )?;
    if owner == acting.id {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::NotInActingSession,
        format!(
            "{} belongs to the session '{}', not the acting session '{}'; write to it with {}",
            fog.id,
            fog.session,
            acting.name,
            flag("session", &fog.session)
        ),
    )
    .with_details(serde_json::json!({"session": fog.session})))
}

/// Adds a fog item: on one of the acting session's entries, or at its top
/// level.
pub fn add(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    title: &str,
    entry: Option<&str>,
) -> Result<FogItem> {
    validate_title(title)?;
    let entry_row = match entry {
        Some(id) => {
            let entry = entry::get_live(conn, workspace, id)?;
            entry::ensure_in_acting_session(conn, &entry, acting)?;
            refuse_finished(&entry)?;
            next_step::ensure_current(conn, &[entry.row])?;
            Some(entry.row)
        }
        None => None,
    };
    let session_row = acting.id;
    let number = crate::numbering::next(conn, workspace.id, crate::numbering::Numbered::Fog)?;
    let now = clock::now();
    conn.execute(
        "INSERT INTO fog_items (workspace_id, number, session_id, entry_id, title, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![workspace.id, number, session_row, entry_row, title, now],
    )?;
    let added = load(conn, conn.last_insert_rowid())?;
    record(
        conn,
        added.row,
        acting.id,
        "added",
        None,
        json!({"title": added.title, "session": added.session, "entry": added.entry}),
    )?;
    Ok(added)
}

/// Lists the fog items agents see, optionally only one session's or one
/// entry's: the open ones first, then the dismissed ones, each by number.
/// A promoted fog item is an entry now and is left out.
pub fn list(
    conn: &Connection,
    workspace: &Workspace,
    session: Option<&str>,
    entry: Option<&str>,
) -> Result<Vec<FogItem>> {
    select(conn, workspace, session, entry, false)
}

/// Lists only the open fog items, optionally only one session's or one
/// entry's, by number.
pub fn list_open(
    conn: &Connection,
    workspace: &Workspace,
    session: Option<&str>,
    entry: Option<&str>,
) -> Result<Vec<FogItem>> {
    select(conn, workspace, session, entry, true)
}

fn select(
    conn: &Connection,
    workspace: &Workspace,
    session: Option<&str>,
    entry: Option<&str>,
    open_only: bool,
) -> Result<Vec<FogItem>> {
    let session_row = session::filter_row(conn, workspace, session)?;
    let entry_row = entry
        .map(|id| entry::find_row(conn, workspace, id))
        .transpose()?;
    let mut stmt = conn.prepare_cached(&format!(
        "{SELECT} WHERE f.workspace_id = ?1 AND s.deleted_at IS NULL
           AND (?2 IS NULL OR s.id = ?2) AND (?3 IS NULL OR f.entry_id = ?3)
           AND (f.resolution IS NULL OR (NOT ?4 AND f.resolution = 'dismissed'))
         ORDER BY f.resolution IS NOT NULL, f.number"
    ))?;
    let rows = stmt.query_map(
        params![workspace.id, session_row, entry_row, open_only],
        from_row,
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Retitles one of the acting session's open fog items.
pub fn edit(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    title: &str,
    id: &str,
) -> Result<FogItem> {
    let fog = get_open(conn, workspace, id)?;
    ensure_in_acting_session(conn, &fog, acting)?;
    validate_title(title)?;
    if fog.title == title {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!("{} is already titled '{title}'; nothing changed", fog.id),
        )
        .with_details(json!({"fog": fog.id}))
        .as_repeat());
    }
    conn.execute(
        "UPDATE fog_items SET title = ?2, updated_at = ?3 WHERE id = ?1",
        params![fog.row, title, clock::now()],
    )?;
    record(
        conn,
        fog.row,
        acting.id,
        "retitled",
        None,
        json!({"from": fog.title, "to": title}),
    )?;
    load(conn, fog.row)
}

/// Turns an open fog item into an entry in its session, in `status` (not a
/// done-group status), with the next step `next_step`, part of the entry it
/// was attached to. The fog item stays, resolved as promoted and naming the
/// new entry.
pub fn promote(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    workflow: &str,
    status: &str,
    next_step: &NextStep,
) -> Result<Entry> {
    promote_with(
        conn, workspace, acting, id, workflow, status, next_step, None,
    )
}

/// [`promote`] that also writes the new entry's human note.
#[allow(clippy::too_many_arguments)]
pub fn promote_with(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    workflow: &str,
    status: &str,
    next_step: &NextStep,
    human_note: Option<&HumanNote>,
) -> Result<Entry> {
    let fog = get_open(conn, workspace, id)?;
    ensure_in_acting_session(conn, &fog, acting)?;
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
        human_note: human_note.cloned(),
        next_step: Some(next_step.clone()),
        ..Default::default()
    };
    let promoted = entry::add_in(conn, workspace, acting, owner, &new)?;
    let now = clock::now();
    conn.execute(
        "UPDATE fog_items SET resolution = 'promoted', resolved_at = ?2, promoted_entry_id = ?3,
                              updated_at = ?2
          WHERE id = ?1",
        params![fog.row, now, promoted.row],
    )?;
    record(
        conn,
        fog.row,
        acting.id,
        "promoted",
        None,
        json!({"entry": promoted.id}),
    )?;
    Ok(promoted)
}

/// Moves one of the acting session's open fog items to an open session's top
/// level, or to an entry in that session, keeping `reason` on the event. An
/// entry with no next step, or a drifting one, is refused as the target, as
/// [`add`] refuses it.
pub fn move_to(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    to_session: &str,
    entry: Option<&str>,
    reason: &Reason,
) -> Result<FogItem> {
    let fog = get_open(conn, workspace, id)?;
    ensure_in_acting_session(conn, &fog, acting)?;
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
            // The entry the item moves onto is the write's subject, as with
            // `fog add --entry` (spec FR-012, FR-015).
            next_step::ensure_current(conn, &[entry.row])?;
            Some(entry.row)
        }
        None => None,
    };
    let here: (i64, Option<i64>) = conn.query_row(
        "SELECT session_id, entry_id FROM fog_items WHERE id = ?1",
        [fog.row],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if here == (target.id, entry_row) {
        let place = match &fog.entry {
            Some(entry) => format!("on {entry} in the session '{}'", fog.session),
            None => format!("at the top level of the session '{}'", fog.session),
        };
        return Err(Error::new(
            ErrorCode::NoChange,
            format!("{} is already {place}; nothing changed", fog.id),
        )
        .with_details(json!({"fog": fog.id, "session": fog.session, "entry": fog.entry}))
        .as_repeat());
    }
    conn.execute(
        "UPDATE fog_items SET session_id = ?2, entry_id = ?3, updated_at = ?4 WHERE id = ?1",
        params![fog.row, target.id, entry_row, clock::now()],
    )?;
    let moved = load(conn, fog.row)?;
    record(
        conn,
        fog.row,
        acting.id,
        "moved",
        Some(reason.as_str()),
        json!({"from": place(&fog), "to": place(&moved)}),
    )?;
    Ok(moved)
}

/// Moves the open fog items attached to `entry_row` to the session
/// `to_session` with their entry, recording a `moved` event for each with
/// `reason`, the entry move's reason when it has one.
pub(crate) fn move_with_entry(
    conn: &Connection,
    entry_row: i64,
    to_session: i64,
    acting: i64,
    reason: Option<&str>,
) -> Result<()> {
    let rows: Vec<i64> = {
        let mut stmt = conn.prepare(
            "SELECT id FROM fog_items WHERE entry_id = ?1 AND resolution IS NULL ORDER BY number",
        )?;
        stmt.query_map([entry_row], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    for row in rows {
        let before = load(conn, row)?;
        conn.execute(
            "UPDATE fog_items SET session_id = ?2, updated_at = ?3 WHERE id = ?1",
            params![row, to_session, clock::now()],
        )?;
        let after = load(conn, row)?;
        record(
            conn,
            row,
            acting,
            "moved",
            reason,
            json!({"from": place(&before), "to": place(&after), "with_entry": after.entry}),
        )?;
    }
    Ok(())
}

/// Dismisses an open fog item with a reason: it stays, resolved as
/// dismissed, and agents still see it with its reason.
pub fn dismiss(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    reason: &Reason,
) -> Result<FogItem> {
    let fog = get_open(conn, workspace, id)?;
    ensure_in_acting_session(conn, &fog, acting)?;
    let now = clock::now();
    conn.execute(
        "UPDATE fog_items SET resolution = 'dismissed', resolved_at = ?2, reason = ?3, updated_at = ?2
          WHERE id = ?1",
        params![fog.row, now, reason.as_str()],
    )?;
    record(
        conn,
        fog.row,
        acting.id,
        "dismissed",
        Some(reason.as_str()),
        json!({}),
    )?;
    load(conn, fog.row)
}

/// One change to a fog item.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FogEvent {
    /// The fog item's ID, such as `f3`.
    pub fog: String,
    /// The fog item's title now.
    pub title: String,
    /// `added`, `retitled`, `moved`, `promoted`, or `dismissed`.
    pub kind: String,
    pub reason: Option<String>,
    /// What changed: the old and new title, the sessions and entries a move
    /// went between, or the promoted entry.
    pub details: Value,
    /// The session that made the change.
    pub session: String,
    pub at: String,
}

const EVENT_SELECT: &str = "SELECT f.number, f.title, ev.kind, ev.reason, ev.details, a.name, ev.at
   FROM fog_events ev
   JOIN fog_items f ON f.id = ev.fog_id
   JOIN sessions a ON a.id = ev.session_id
   JOIN sessions s ON s.id = f.session_id";

fn event_from_row(row: &Row<'_>) -> rusqlite::Result<FogEvent> {
    let details: Option<String> = row.get(4)?;
    Ok(FogEvent {
        fog: format!("f{}", row.get::<_, i64>(0)?),
        title: row.get(1)?,
        kind: row.get(2)?,
        reason: row.get(3)?,
        details: details
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null),
        session: row.get(5)?,
        at: row.get(6)?,
    })
}

/// Lists a fog item's events, oldest first, whether it is open or resolved.
pub fn history(conn: &Connection, workspace: &Workspace, id: &str) -> Result<Vec<FogEvent>> {
    let fog = get(conn, workspace, id)?;
    let mut stmt = conn.prepare(&format!(
        "{EVENT_SELECT} WHERE ev.fog_id = ?1 ORDER BY ev.id"
    ))?;
    let rows = stmt.query_map([fog.row], event_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Lists the fog events since a point, in the workspace or for the fog items
/// of one session, oldest first, by the time this machine received each. A
/// version point counts from the time this machine received that version.
pub fn events_since(
    conn: &Connection,
    workspace: &Workspace,
    since: &Since,
    session: Option<&str>,
) -> Result<Vec<FogEvent>> {
    let session_row = session::filter_row(conn, workspace, session)?;
    let after = entry::since_time(conn, workspace, since)?;
    let mut stmt = conn.prepare(&format!(
        "{EVENT_SELECT} WHERE f.workspace_id = ?1 AND s.deleted_at IS NULL
           AND COALESCE(ev.applied_at, ev.at) > ?2
           AND (?3 IS NULL OR s.id = ?3)
         ORDER BY ev.id"
    ))?;
    let rows = stmt.query_map(params![workspace.id, after, session_row], event_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
