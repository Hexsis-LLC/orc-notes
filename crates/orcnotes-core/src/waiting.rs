//! What waits on the human: each live entry in a status that needs the
//! human, how long it has waited, and what its human note asks of the person;
//! then every other parked entry, and every other unfinished entry whose
//! deadline is near or passed (wake-triggers-deadlines FR-020 to FR-025). The
//! CLI's `orcnotes waiting` reads it, and the app reads the waited-since time
//! through it too.

use crate::clock;
use crate::deadline::DeadlineState;
use crate::entry::{self, EntrySummary, ListFilter, Owner, owner_from};
use crate::error::Result;
use crate::next_step::NextBy;
use crate::note_shape;
use crate::park::WakeOn;
use crate::session;
use crate::version::entry_id;
use crate::workspace::Workspace;
use rusqlite::{Connection, params};
use serde::Serialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// The heading of a human note's section that says what the agent needs
/// from the person.
pub const NEED_HEADING: &str = "What I need from you";

/// What waits on the human in a workspace or a session, and what is
/// parked or near its deadline: each entry is in one section, the first
/// that takes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Waiting {
    /// Every live entry in a status that needs the human, longest waiting
    /// first.
    pub waiting_on_human: Vec<WaitingItem>,
    /// Every other parked entry, soonest park end first: by revisit time,
    /// then those whose park ends only with their trigger (FR-023).
    pub parked: Vec<ParkedItem>,
    /// Every other unfinished entry whose deadline is near or passed,
    /// soonest first (FR-024).
    pub deadlines: Vec<DeadlineItem>,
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
    /// When the real world needs it by, or `None` (FR-021).
    pub deadline_at: Option<String>,
    /// Where it stands against its deadline, or `None` without one.
    pub deadline_state: Option<DeadlineState>,
}

/// One parked entry (FR-023).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParkedItem {
    pub entry: String,
    pub title: String,
    pub session: String,
    /// When its unbroken park began: the time written of the earliest
    /// version from which every version up to its latest parked it, each
    /// one's park still holding when the next was written
    /// ([`parked_since`]).
    pub parked_since: String,
    /// Why it is parked, or `None` for a park from before parks had
    /// reasons.
    pub park_reason: Option<String>,
    /// When it is parked until, or `None` when only its trigger ends it.
    pub revisit_at: Option<String>,
    /// The entry it is parked until finishes, with whether it has.
    pub wake_on: Option<WakeOn>,
    pub deadline_at: Option<String>,
    pub deadline_state: Option<DeadlineState>,
    pub next_step: Option<String>,
    pub next_by: Option<NextBy>,
    /// Who owns it (sync-service FR-029).
    pub owner: Owner,
}

/// One entry whose deadline is near or passed (FR-024).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeadlineItem {
    pub entry: String,
    pub title: String,
    pub session: String,
    pub deadline_at: String,
    pub deadline_state: DeadlineState,
    pub next_step: Option<String>,
    pub next_by: Option<NextBy>,
    /// Who owns it (sync-service FR-029).
    pub owner: Owner,
}

/// What waits on the human in `workspace`, or only in the session named
/// `session`, which must exist (`SESSION_NOT_FOUND`).
pub fn read(conn: &Connection, workspace: &Workspace, session: Option<&str>) -> Result<Waiting> {
    let row = session::filter_row(conn, workspace, session)?;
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
        .query_map(params![workspace.id, row], |row| {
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
                    deadline_at: None,
                    deadline_state: None,
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let filter = ListFilter {
        session: session.map(str::to_owned),
        ..ListFilter::default()
    };
    let unfinished = entry::list(conn, workspace, &filter)?;
    let mut items = Vec::with_capacity(rows.len());
    for (row, updated_at, note, mut item) in rows {
        if let Some(summary) = unfinished.iter().find(|s| s.id == item.entry) {
            item.deadline_at.clone_from(&summary.deadline_at);
            item.deadline_state = summary.deadline_state;
        }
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
    let parked = parked(conn, workspace, &unfinished, &items)?;
    let deadlines = deadlines(&unfinished, &items, &parked);
    Ok(Waiting {
        waiting_on_human: items,
        parked,
        deadlines,
    })
}

/// The parked entries of `unfinished` not in `waiting`, soonest park end
/// first.
fn parked(
    conn: &Connection,
    workspace: &Workspace,
    unfinished: &[EntrySummary],
    waiting: &[WaitingItem],
) -> Result<Vec<ParkedItem>> {
    let mut parked = Vec::new();
    for summary in unfinished {
        if !summary.parked || waiting.iter().any(|item| item.entry == summary.id) {
            continue;
        }
        let row = entry::find_row(conn, workspace, &summary.id)?;
        parked.push(ParkedItem {
            entry: summary.id.clone(),
            title: summary.title.clone(),
            session: summary.session.clone(),
            parked_since: parked_since(conn, row)?.unwrap_or(summary.updated_at.clone()),
            park_reason: summary.park_reason.clone(),
            revisit_at: summary.revisit_at.clone(),
            wake_on: summary.wake_on.clone(),
            deadline_at: summary.deadline_at.clone(),
            deadline_state: summary.deadline_state,
            next_step: summary.next_step.clone(),
            next_by: summary.next_by,
            owner: summary.owner.clone(),
        });
    }
    // A park with a revisit time ends by then; one with only a trigger has
    // no known end, so it comes after them.
    parked.sort_by(|a, b| {
        (a.revisit_at.is_none(), &a.revisit_at)
            .cmp(&(b.revisit_at.is_none(), &b.revisit_at))
            .then_with(|| entry_number(&a.entry).cmp(&entry_number(&b.entry)))
    });
    Ok(parked)
}

/// When the unbroken park of the entry row `row` began: the time written of
/// the earliest version from which every version up to its latest parked
/// the entry when it was written, each one's park still holding when the
/// next was written (wake-triggers-deadlines FR-023). A version's park holds
/// at a time when it has a revisit time or a trigger, its revisit time, if
/// any, is after that time, and its trigger, if any, hadn't yet finished or
/// been deleted, so a park ends at whichever comes first (FR-001). A new
/// next step, reason, revisit time, or trigger that keeps the entry parked
/// doesn't restart it; an unpark, a revisit time that passed before the
/// next write, a trigger that finished before it, or a deleted version
/// does. A trigger's end is its first finish after the version the park
/// was written against, or its deletion, as `park`'s `wake_ended_at` reads
/// it; like that, it misses a trigger deleted and since restored. `None`
/// when its latest version doesn't park it, as for a park written before
/// versions recorded one.
pub fn parked_since(conn: &Connection, row: i64) -> Result<Option<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT v.written_at, json_extract(v.snapshot, '$.revisit_at'),
                json_extract(v.snapshot, '$.wake_on') IS NOT NULL,
                IFNULL(json_extract(v.snapshot, '$.deleted'), 0),
                (SELECT COALESCE(
                    (SELECT MIN(fv.written_at) FROM entry_versions fv
                      WHERE fv.entry_id = b.id AND fv.version > IFNULL(v.wake_on_version, 0)
                        AND json_extract(fv.snapshot, '$.status_group') = 'done'),
                    b.deleted_at)
                   FROM entries e JOIN entries b ON b.workspace_id = e.workspace_id
                  WHERE e.id = v.entry_id
                    AND b.number = CAST(substr(json_extract(v.snapshot, '$.wake_on'), 2) AS INTEGER))
           FROM entry_versions v WHERE v.entry_id = ?1 ORDER BY v.version DESC",
    )?;
    let time = |at: Option<String>| at.and_then(|at| OffsetDateTime::parse(&at, &Rfc3339).ok());
    let mut since = None;
    // When the version after the one being read was written.
    let mut next_written: Option<OffsetDateTime> = None;
    let mut rows = stmt.query([row])?;
    while let Some(version) = rows.next()? {
        let written_at: String = version.get(0)?;
        let Some(written) = time(Some(written_at.clone())) else {
            break;
        };
        let revisit = time(version.get(1)?);
        let triggered: bool = version.get(2)?;
        let deleted: bool = version.get(3)?;
        let trigger_ended = time(version.get(4)?);
        let holds_at = |at: OffsetDateTime| {
            (revisit.is_some() || triggered)
                && revisit.is_none_or(|until| until > at)
                && (!triggered || trigger_ended.is_none_or(|ended| ended > at))
        };
        if deleted || !holds_at(written) || next_written.is_some_and(|next| !holds_at(next)) {
            break;
        }
        since = Some(written_at);
        next_written = Some(written);
    }
    Ok(since)
}

/// The entries of `unfinished` in neither earlier section whose deadline is
/// near or passed, soonest first.
fn deadlines(
    unfinished: &[EntrySummary],
    waiting: &[WaitingItem],
    parked: &[ParkedItem],
) -> Vec<DeadlineItem> {
    let mut deadlines: Vec<DeadlineItem> = unfinished
        .iter()
        .filter(|summary| {
            !waiting.iter().any(|item| item.entry == summary.id)
                && !parked.iter().any(|item| item.entry == summary.id)
        })
        .filter_map(|summary| {
            let state = summary.deadline_state?;
            if !matches!(state, DeadlineState::Near | DeadlineState::Passed) {
                return None;
            }
            Some(DeadlineItem {
                entry: summary.id.clone(),
                title: summary.title.clone(),
                session: summary.session.clone(),
                deadline_at: summary.deadline_at.clone()?,
                deadline_state: state,
                next_step: summary.next_step.clone(),
                next_by: summary.next_by,
                owner: summary.owner.clone(),
            })
        })
        .collect();
    deadlines.sort_by(|a, b| {
        a.deadline_at
            .cmp(&b.deadline_at)
            .then_with(|| entry_number(&a.entry).cmp(&entry_number(&b.entry)))
    });
    deadlines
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
