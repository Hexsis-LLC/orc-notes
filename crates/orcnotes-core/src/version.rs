//! Versions: every change to an entry writes a whole snapshot in the same
//! transaction (ADR 0001, ADR 0002).
//!
//! Commands change the tables first, then call [`write_version`] for each
//! entry they touched. It compares the entry's current snapshot with its
//! latest version and writes a new version only when something changed, so
//! one rule covers entry edits, links, session moves, and workflow changes.

use crate::clock;
use crate::error::Result;
use crate::next_step::{self, NextBy};
use crate::removal::entry_removed;
use crate::types::StatusGroup;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// An entry as it was after one change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub title: String,
    pub body: String,
    pub workflow: String,
    pub status: String,
    pub status_group: StatusGroup,
    pub needs_human: bool,
    pub session: String,
    pub parent: Option<String>,
    pub blocked_by: Vec<String>,
    pub related_to: Vec<String>,
    pub deleted: bool,
    /// The entry's next step, or `None` when it has none. Versions written
    /// before schema version 5 have neither field and read as `None`.
    #[serde(default)]
    pub next_step: Option<String>,
    /// Who takes the next step.
    #[serde(default)]
    pub next_by: Option<NextBy>,
    /// The entry's checklist items, in number order. Versions written before
    /// schema version 7 have none and read as empty (ADR 0021).
    #[serde(default)]
    pub checklist: Vec<crate::checklist::ChecklistItem>,
    /// When the entry is parked until, or `None`. Versions written before
    /// schema version 7 read as `None` (ADR 0021).
    #[serde(default)]
    pub revisit_at: Option<String>,
    /// The entry it is parked until, such as `e9`, or `None`. Versions
    /// written before schema version 13 read as `None` (ADR 0029).
    #[serde(default)]
    pub wake_on: Option<String>,
    /// Why the agent parked it, until the park is cleared, or `None`.
    /// Versions written before schema version 13 read as `None`.
    #[serde(default)]
    pub park_reason: Option<String>,
    /// When the real world needs it by, or `None`. Versions written before
    /// schema version 13 read as `None`.
    #[serde(default)]
    pub deadline_at: Option<String>,
}

/// The field names a snapshot comparison reports, in order.
pub const FIELDS: [&str; 18] = [
    "title",
    "body",
    "workflow",
    "status",
    "status_group",
    "needs_human",
    "session",
    "parent",
    "blocked_by",
    "related_to",
    "deleted",
    "next_step",
    "next_by",
    "checklist",
    "revisit_at",
    "wake_on",
    "park_reason",
    "deadline_at",
];

impl Snapshot {
    /// The value of one field as JSON, by its name in [`FIELDS`].
    pub fn field(&self, name: &str) -> serde_json::Value {
        let value = serde_json::to_value(self).expect("a snapshot always serializes");
        value.get(name).cloned().unwrap_or(serde_json::Value::Null)
    }

    /// The names of the fields that differ between two snapshots.
    pub fn changed_from(&self, before: &Snapshot) -> Vec<String> {
        FIELDS
            .iter()
            .filter(|name| self.field(name) != before.field(name))
            .map(|name| (*name).to_owned())
            .collect()
    }
}

/// Formats an entry number as its ID, such as `e12`.
pub fn entry_id(number: i64) -> String {
    format!("e{number}")
}

/// The current snapshot of an entry, read from the tables.
pub fn snapshot(conn: &Connection, entry_row: i64) -> Result<Snapshot> {
    let mut snapshot = conn.query_row(
        "SELECT e.title, e.body, w.name, st.name, st.status_group, st.needs_human, s.name,
                p.number, e.deleted_at IS NOT NULL, e.next_step, e.next_by, e.revisit_at,
                k.number, e.park_reason, e.deadline_at
           FROM entries e
           JOIN workflows w ON w.id = e.workflow_id
           JOIN statuses st ON st.id = e.status_id
           JOIN sessions s ON s.id = e.session_id
           LEFT JOIN entries p ON p.id = e.parent_id
           LEFT JOIN entries k ON k.id = e.wake_on_id
          WHERE e.id = ?1",
        [entry_row],
        |row| {
            let group: String = row.get(4)?;
            Ok(Snapshot {
                title: row.get(0)?,
                body: row.get(1)?,
                workflow: row.get(2)?,
                status: row.get(3)?,
                status_group: group.parse().unwrap_or(StatusGroup::Todo),
                needs_human: row.get(5)?,
                session: row.get(6)?,
                parent: row.get::<_, Option<i64>>(7)?.map(entry_id),
                blocked_by: Vec::new(),
                related_to: Vec::new(),
                deleted: row.get(8)?,
                next_step: row.get(9)?,
                next_by: row
                    .get::<_, Option<String>>(10)?
                    .and_then(|by| by.parse().ok()),
                checklist: Vec::new(),
                revisit_at: row.get(11)?,
                wake_on: row.get::<_, Option<i64>>(12)?.map(entry_id),
                park_reason: row.get(13)?,
                deadline_at: row.get(14)?,
            })
        },
    )?;
    snapshot.checklist = crate::checklist::items(conn, entry_row)?;
    snapshot.blocked_by = numbers(
        conn,
        "SELECT t.number FROM links l JOIN entries t ON t.id = l.target_id
          WHERE l.entry_id = ?1 AND l.kind = 'blocked_by' ORDER BY t.number",
        entry_row,
    )?;
    snapshot.related_to = numbers(
        conn,
        "SELECT number FROM (
            SELECT t.number FROM links l JOIN entries t ON t.id = l.target_id
             WHERE l.entry_id = ?1 AND l.kind = 'related_to'
            UNION
            SELECT t.number FROM links l JOIN entries t ON t.id = l.entry_id
             WHERE l.target_id = ?1 AND l.kind = 'related_to')
          ORDER BY number",
        entry_row,
    )?;
    Ok(snapshot)
}

fn numbers(conn: &Connection, sql: &str, entry_row: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(sql)?;
    let rows = stmt.query_map([entry_row], |row| row.get::<_, i64>(0))?;
    Ok(rows
        .map(|number| number.map(entry_id))
        .collect::<rusqlite::Result<_>>()?)
}

/// The snapshot of an entry's latest version, if it has one.
pub fn latest(conn: &Connection, entry_row: i64) -> Result<Option<Snapshot>> {
    let text: Option<String> = conn
        .query_row(
            "SELECT snapshot FROM entry_versions WHERE entry_id = ?1 ORDER BY version DESC LIMIT 1",
            [entry_row],
            |row| row.get(0),
        )
        .optional()?;
    text.map(|text| serde_json::from_str(&text).map_err(Into::into))
        .transpose()
}

/// What a version records beyond the snapshot: why it was written, and any
/// changed field a snapshot comparison can't see, such as `touched`.
#[derive(Debug, Default, Clone, Copy)]
pub struct VersionNote<'a> {
    /// The reason the agent gave for the change, kept in history.
    pub reason: Option<&'a str>,
    /// Fields to report as changed even when the snapshot is the same; a
    /// version with any is written even when nothing else changed.
    pub also_changed: &'a [&'a str],
}

/// Writes a new version of an entry when its current state differs from its
/// latest version (or it has none), recording the acting session. Returns the
/// new version number, or `None` when nothing changed.
pub fn write_version(conn: &Connection, entry_row: i64, session_id: i64) -> Result<Option<i64>> {
    write_version_with(conn, entry_row, session_id, VersionNote::default())
}

/// [`write_version`] that also records `note`'s reason and extra changed
/// fields. The entry's human note is kept on the version too, outside the
/// snapshot, and a change to it is reported as `human_note` (ADR 0005).
///
/// Every entry change goes through here, so it first clears the next step of
/// an entry the change finished: a finished entry has none, on every path
/// that can finish one (spec FR-008, FR-010).
pub fn write_version_with(
    conn: &Connection,
    entry_row: i64,
    session_id: i64,
    note: VersionNote<'_>,
) -> Result<Option<i64>> {
    next_step::clear_if_finished(conn, entry_row)?;
    let current = snapshot(conn, entry_row)?;
    let (human_note, wake_on_version): (Option<String>, Option<i64>) = conn.query_row(
        "SELECT human_note, wake_on_version FROM entries WHERE id = ?1",
        [entry_row],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut changed = match latest(conn, entry_row)? {
        None => vec!["created".to_owned()],
        Some(before) => {
            let mut changed = current.changed_from(&before);
            let previous_note: Option<String> = conn.query_row(
                "SELECT human_note FROM entry_versions
                  WHERE entry_id = ?1 ORDER BY version DESC LIMIT 1",
                [entry_row],
                |row| row.get(0),
            )?;
            if previous_note != human_note {
                changed.push(HUMAN_NOTE_FIELD.to_owned());
            }
            changed
        }
    };
    for field in note.also_changed {
        if !changed.iter().any(|existing| existing == field) {
            changed.push((*field).to_owned());
        }
    }
    if changed.is_empty() {
        return Ok(None);
    }
    let version: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) + 1 FROM entry_versions WHERE entry_id = ?1",
        [entry_row],
        |row| row.get(0),
    )?;
    let now = clock::now();
    conn.execute(
        "INSERT INTO entry_versions
             (entry_id, version, session_id, written_at, changed, snapshot, reason, human_note,
              wake_on_version)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            entry_row,
            version,
            session_id,
            now,
            serde_json::to_string(&changed)?,
            serde_json::to_string(&current)?,
            note.reason,
            human_note,
            wake_on_version
        ],
    )?;
    conn.execute(
        // An entry removed for good keeps when it was, which `changes` counts by.
        concat!(
            "UPDATE entries AS e SET version = ?2, updated_at = CASE
                 WHEN e.deleted_at IS NOT NULL AND ",
            entry_removed!(),
            " THEN updated_at ELSE ?3 END WHERE id = ?1"
        ),
        params![entry_row, version, now],
    )?;
    Ok(Some(version))
}

/// [`write_version_with`] for an entry-level change to the entry: its title,
/// body, status, workflow, human note, next step, session, deletion, or a
/// touch. When a
/// version is written, it also restarts the entry's staleness clock
/// (`entries.checked_at`), which overdue is measured from. Workflow-wide
/// changes ([`sweep_workflow_with`], and workflow changes that move entries)
/// and the versions a link writes, on either entry, use
/// [`write_version_with`] and leave the clock as it is, so no change made
/// around an entry can clear it of being overdue (ADR 0005, amended). A link
/// write that clears an ended trigger keeps that trigger's end in the clock
/// ([`crate::park::clear_trigger`]).
pub fn write_entry_version(
    conn: &Connection,
    entry_row: i64,
    session_id: i64,
    note: VersionNote<'_>,
) -> Result<Option<i64>> {
    let written = write_version_with(conn, entry_row, session_id, note)?;
    if written.is_some() {
        conn.execute(
            "UPDATE entries SET checked_at = updated_at WHERE id = ?1",
            [entry_row],
        )?;
    }
    Ok(written)
}

/// The changed-field name a version reports when the entry's human note
/// changed. The note itself never enters a snapshot.
pub const HUMAN_NOTE_FIELD: &str = "human_note";

/// Writes a version for every entry in a workflow whose snapshot changed, as
/// after a workflow change.
pub fn sweep_workflow(conn: &Connection, workflow_id: i64, session_id: i64) -> Result<usize> {
    sweep_workflow_with(conn, workflow_id, session_id, None)
}

/// [`sweep_workflow`] that records `reason` on every version it writes.
pub fn sweep_workflow_with(
    conn: &Connection,
    workflow_id: i64,
    session_id: i64,
    reason: Option<&str>,
) -> Result<usize> {
    let rows: Vec<i64> = {
        let mut stmt = conn.prepare("SELECT id FROM entries WHERE workflow_id = ?1 ORDER BY id")?;
        stmt.query_map([workflow_id], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    let note = VersionNote {
        reason,
        also_changed: &[],
    };
    let mut written = 0;
    for row in rows {
        if write_version_with(conn, row, session_id, note)?.is_some() {
            written += 1;
        }
    }
    Ok(written)
}
