//! Carrying on another machine's entries in this one (sync-service FR-065):
//! new entries in the acting session with the originals' content and the
//! links between them. The originals stay as they are, in their own
//! machine's part; the mark that they're merged into the new ones is
//! [`crate::sync::group::Mark`].

use crate::checklist::{ChecklistItem, ItemState};
use crate::entry::{self, Entry, NewEntry};
use crate::error::Result;
use crate::link::{self, LinkKind};
use crate::next_step::NextStep;
use crate::session::Session;
use crate::sync::operation::Ref;
use crate::types::StatusGroup;
use crate::version::{self, VersionNote};
use crate::workflow;
use crate::workspace::Workspace;
use rusqlite::{Connection, params};

/// One entry to carry on: its original, and the content the new one takes.
#[derive(Debug, Clone)]
pub struct Adopting {
    pub original: Ref,
    pub title: String,
    pub body: String,
    /// The workflow and status the new entry starts in, here.
    pub workflow: String,
    pub status: String,
    pub human_note: Option<String>,
    /// None for one that was finished, which stays so.
    pub next_step: Option<NextStep>,
    /// Its deadline as stored, which may have passed.
    pub deadline_at: Option<String>,
    pub checklist: Vec<ChecklistItem>,
    /// Its links to others adopted with it, by their places in the list.
    pub part_of: Option<usize>,
    pub blocked_by: Vec<usize>,
    pub related_to: Vec<usize>,
}

/// Adds an entry in the acting session for each of `adopting`, with the
/// links between them, and writes each one's first version, whose reason
/// names the original and gives `reason`.
pub fn adopt(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    adopting: &[Adopting],
    reason: &str,
) -> Result<Vec<Entry>> {
    let mut rows = Vec::new();
    for one in adopting {
        // An entry is made unfinished, so a finished one takes its status
        // next, before its first version.
        let workflow = workflow::get(conn, workspace, &one.workflow)?;
        let status = workflow.status(&one.status)?;
        let finished = status.group == StatusGroup::Done;
        let start = match finished {
            true => workflow
                .statuses
                .iter()
                .find(|status| status.group != StatusGroup::Done)
                .unwrap_or(status),
            false => status,
        };
        let next_step = match (&one.next_step, finished) {
            (Some(next_step), false) => next_step.clone(),
            _ => NextStep::new("Carry on with this entry.", "agent")?,
        };
        let new = NewEntry {
            title: one.title.clone(),
            workflow: workflow.name.clone(),
            status: start.name.clone(),
            body: Some(one.body.clone()).filter(|body| !body.is_empty()),
            next_step: Some(next_step),
            ..NewEntry::default()
        };
        let row = entry::insert(conn, workspace, acting.id, &new)?;
        if finished {
            conn.execute(
                "UPDATE entries SET status_id = ?2 WHERE id = ?1",
                params![row, status.id],
            )?;
        }
        // The note and the deadline are the original's own, which today's
        // checks of a new one would hold to today's rules and time.
        conn.execute(
            "UPDATE entries SET human_note = ?2, deadline_at = ?3 WHERE id = ?1",
            params![row, one.human_note, one.deadline_at],
        )?;
        for item in &one.checklist {
            let settled = item.state != ItemState::Open;
            conn.execute(
                "INSERT INTO entry_checklist_items
                     (entry_id, number, text, state, evidence, reason, added_at, added_session_id,
                      settled_at, settled_session_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    row,
                    item.number,
                    item.text,
                    item.state.as_str(),
                    item.evidence,
                    item.reason,
                    item.added_at,
                    acting.id,
                    item.settled_at,
                    settled.then_some(acting.id),
                ],
            )?;
        }
        entry::ensure_human_note_written(conn, row, one.human_note.is_some())?;
        rows.push(row);
    }
    let id = |row: i64| -> Result<String> {
        Ok(version::entry_id(conn.query_row(
            "SELECT number FROM entries WHERE id = ?1",
            [row],
            |r| r.get(0),
        )?))
    };
    for (one, row) in adopting.iter().zip(&rows) {
        let links = (one.part_of.iter().map(|to| (LinkKind::PartOf, to)))
            .chain(one.blocked_by.iter().map(|to| (LinkKind::BlockedBy, to)))
            .chain(one.related_to.iter().map(|to| (LinkKind::RelatedTo, to)));
        for (kind, to) in links {
            let Some(target) = rows.get(*to) else {
                continue;
            };
            link::apply(conn, *row, kind, *target, (&id(*row)?, &id(*target)?))?;
        }
    }
    for (one, row) in adopting.iter().zip(&rows) {
        let reason = format!("Adopted from {}: {reason}", one.original.was);
        version::write_version_with(
            conn,
            *row,
            acting.id,
            VersionNote {
                reason: Some(&reason),
                also_changed: &[],
            },
        )?;
    }
    rows.into_iter().map(|row| entry::load(conn, row)).collect()
}
