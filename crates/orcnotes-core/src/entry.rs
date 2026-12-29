//! Entries: what an orchestrator has committed to, with a Markdown body, a
//! workflow and status, and a version for every change (spec FR-015 to
//! FR-019).

use crate::clock;
use crate::drift::{self, Drift};
use crate::error::{Error, ErrorCode, Result};
use crate::link::{self, LinkKind};
use crate::next_step::{self, NextBy, NextStep};
use crate::note_shape;
use crate::park::ParkGiven;
use crate::removal::entry_removed;
use crate::renamed::{Arg, advised, advised_for_listed, advised_span, code_span, command, flag};
use crate::session::Session;
use crate::types::{HumanNote, Reason, StalenessRule, StatusGroup};
use crate::version::{self, Snapshot, entry_id};
use crate::workflow;
use crate::workspace::Workspace;
use rusqlite::{
    Connection, OptionalExtension, Row, params, params_from_iter, types::Value as SqlValue,
};
use serde::Serialize;
use serde_json::{Value, json};

/// Parses an entry ID such as `e12` into its number.
pub fn parse_id(text: &str) -> Result<i64> {
    // The CLI says whose entry a reference names (sync-service FR-056).
    if text.starts_with(crate::reference::PREFIX) {
        return Err(Error::new(
            ErrorCode::EntryNotFound,
            format!(
                "'{text}' is a reference, not one of this workspace's entry IDs, which look like e12; read what it names with {}",
                advised_span("orcnotes show {}", &[&text]),
            ),
        )
        .with_details(json!({"entry": text})));
    }
    text.strip_prefix('e')
        .and_then(|number| number.parse::<i64>().ok())
        .filter(|number| *number >= 1 && !text[1..].starts_with('+'))
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidInput,
                format!("'{text}' isn't an entry ID; entry IDs look like e12"),
            )
        })
}

/// An entry with its full current state.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entry {
    #[serde(skip)]
    pub row: i64,
    pub id: String,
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
    /// Whether it has a human note; the note itself shows only through
    /// `entry human-note` (spec FR-049).
    pub has_human_note: bool,
    /// Its next step, or `None` when it has none, as a finished entry never
    /// does (spec FR-011).
    pub next_step: Option<String>,
    /// Who takes the next step.
    pub next_by: Option<NextBy>,
    /// When the next step last changed or was confirmed, clearing included.
    pub next_step_changed_at: Option<String>,
    /// The machine its next step runs on, when `--runs-on` named one
    /// (sync-service FR-014), or null.
    pub runs_on: Option<String>,
    /// Who owns it: its session, that session's harness, and its machine
    /// (sync-service FR-029).
    pub owner: Owner,
    /// Whether the entry is drifting (spec FR-014).
    pub drifting: bool,
    /// Its checklist items, in number order, empty for an entry with none
    /// (retro-findings FR-013).
    pub checklist: Vec<crate::checklist::ChecklistItem>,
    /// When it is parked until, or `None` (retro-findings FR-035).
    pub revisit_at: Option<String>,
    /// The entry it is parked until finishes, or `None`
    /// (wake-triggers-deadlines FR-011).
    pub wake_on: Option<crate::park::WakeOn>,
    /// Why it is parked, or `None`.
    pub park_reason: Option<String>,
    /// Whether it is parked now, derived from its revisit time and its
    /// trigger (wake-triggers-deadlines FR-001).
    pub parked: bool,
    /// When the real world needs it by, or `None` (wake-triggers-deadlines
    /// FR-012).
    pub deadline_at: Option<String>,
    /// Where it stands against its deadline, or `None` without one
    /// (wake-triggers-deadlines FR-019).
    pub deadline_state: Option<crate::deadline::DeadlineState>,
    /// How many log lines count toward its drift: those naming it since its
    /// next step last changed or was confirmed, or 0 when it can't drift. For text output
    /// only: `--json` gives `drifting`, the read contract of ADR 0010.
    #[serde(skip_serializing)]
    pub drift_count: i64,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
}

/// Who owns an entry (sync-service FR-029): its session, the session's
/// harness, and the machine the session runs on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Owner {
    pub session: String,
    pub harness: String,
    /// The session's machine, or `None` for a session with none recorded,
    /// which runs on the machine whose database holds it: the reader fills
    /// that in when it knows the machine.
    pub machine: Option<crate::machine::MachineRef>,
}

/// One line of an entry list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EntrySummary {
    pub id: String,
    pub title: String,
    pub workflow: String,
    pub status: String,
    pub status_group: StatusGroup,
    pub needs_human: bool,
    pub session: String,
    pub parent: Option<String>,
    pub deleted: bool,
    pub has_human_note: bool,
    /// Its next step, or `None` when it has none (spec FR-011).
    pub next_step: Option<String>,
    /// Who takes the next step.
    pub next_by: Option<NextBy>,
    /// When the next step last changed or was confirmed, clearing included.
    pub next_step_changed_at: Option<String>,
    /// Whether the entry is drifting (spec FR-014).
    pub drifting: bool,
    /// How many of its checklist items are open, ticked, and waived, or
    /// `None` for an entry with none (retro-findings FR-013).
    pub checklist: Option<crate::checklist::ChecklistCounts>,
    /// When it is parked until, or `None` (retro-findings FR-035).
    pub revisit_at: Option<String>,
    /// The entry it is parked until finishes, or `None`
    /// (wake-triggers-deadlines FR-011).
    pub wake_on: Option<crate::park::WakeOn>,
    /// Why it is parked, or `None`.
    pub park_reason: Option<String>,
    /// Whether it is parked now (wake-triggers-deadlines FR-001).
    pub parked: bool,
    /// When the real world needs it by, or `None` (wake-triggers-deadlines
    /// FR-012).
    pub deadline_at: Option<String>,
    /// Where it stands against its deadline, or `None` without one
    /// (wake-triggers-deadlines FR-019).
    pub deadline_state: Option<crate::deadline::DeadlineState>,
    /// Who owns it (sync-service FR-029).
    pub owner: Owner,
    /// How many log lines count toward its drift, as [`Entry::drift_count`]
    /// gives it; for text output only.
    #[serde(skip_serializing)]
    pub drift_count: i64,
    pub version: i64,
    pub updated_at: String,
    /// Where a `--text` search matched it, from [`TEXT_PLACES`] in that
    /// order; `None`, and left out of the JSON, when the list had no text
    /// (agent-friction FR-015).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_in: Option<Vec<String>>,
}

/// Finds an entry row by ID in a workspace, including deleted entries but not
/// those of a deleted session. One removed for good is refused with
/// `ENTRY_REMOVED`, whatever became of its session (prune-old-work FR-017).
pub fn find_row(conn: &Connection, workspace: &Workspace, id: &str) -> Result<i64> {
    match find_any(conn, workspace, id)? {
        (row, None) => Ok(row),
        (_, Some(deleted_at)) => Err(Error::new(
            ErrorCode::EntryRemoved,
            format!(
                "{id} was deleted on {} and has been removed for good",
                clock::date(&deleted_at)
            ),
        )
        .with_details(json!({"entry": id, "deleted_at": deleted_at}))),
    }
}

/// [`find_row`] that also finds an entry removed for good, with when it was
/// deleted.
pub(crate) fn find_any(
    conn: &Connection,
    workspace: &Workspace,
    id: &str,
) -> Result<(i64, Option<String>)> {
    let number = parse_id(id)?;
    conn.query_row(
        concat!(
            "SELECT id, CASE WHEN removed THEN deleted_at END FROM (
                 SELECT e.id, e.deleted_at, s.deleted_at IS NOT NULL AS hidden,
                        e.deleted_at IS NOT NULL AND ",
            entry_removed!(),
            " AS removed
                   FROM entries e JOIN sessions s ON s.id = e.session_id
                  WHERE e.workspace_id = ?1 AND e.number = ?2)
              WHERE removed OR NOT hidden"
        ),
        params![workspace.id, number],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()?
    .ok_or_else(|| {
        Error::new(
            ErrorCode::EntryNotFound,
            format!("no entry is {id} in this workspace"),
        )
        .with_details(json!({"entry": id}))
    })
}

/// The entries `entry` links to that are deleted, those removed for good
/// among them, each once.
pub fn deleted_links(
    conn: &Connection,
    workspace: &Workspace,
    entry: &Entry,
) -> Result<Vec<String>> {
    let mut deleted: Vec<String> = Vec::new();
    for linked in entry
        .parent
        .iter()
        .chain(&entry.blocked_by)
        .chain(&entry.related_to)
    {
        let gone = match find_any(conn, workspace, linked) {
            Ok((_, Some(_))) => true,
            Ok((row, None)) => conn.query_row(
                "SELECT deleted_at IS NOT NULL FROM entries WHERE id = ?1",
                [row],
                |r| r.get(0),
            )?,
            Err(_) => false,
        };
        if gone && !deleted.contains(linked) {
            deleted.push(linked.clone());
        }
    }
    Ok(deleted)
}

/// Loads an entry by its row ID.
pub fn load(conn: &Connection, row: i64) -> Result<Entry> {
    let snapshot = version::snapshot(conn, row)?;
    let (park, wake_on) = crate::park::read(conn, row)?;
    let parked =
        !snapshot.deleted && snapshot.status_group != StatusGroup::Done && park.is_parked();
    type Stored = (
        i64,
        i64,
        String,
        String,
        bool,
        Option<String>,
        Drift,
        Option<String>,
        Owner,
    );
    let (
        number,
        version,
        created_at,
        updated_at,
        has_human_note,
        next_step_changed_at,
        drift,
        runs_on,
        owner,
    ): Stored = conn.query_row(
        &format!(
            "SELECT e.number, e.version, e.created_at, e.updated_at, e.human_note IS NOT NULL,
                    e.next_step_changed_at, {},
                    (SELECT m.name FROM machines m WHERE m.id = e.runs_on),
                    s.name, s.harness, sm.gid, sm.name
               FROM entries e JOIN statuses st ON st.id = e.status_id
               JOIN sessions s ON s.id = e.session_id
               LEFT JOIN machines sm ON sm.id = s.machine_id
              WHERE e.id = ?1",
            *drift::COLUMNS
        ),
        [row],
        |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                Drift::new(r.get(6)?, r.get(7)?),
                r.get(8)?,
                owner_from(r, 9)?,
            ))
        },
    )?;
    Ok(Entry {
        row,
        id: entry_id(number),
        title: snapshot.title,
        body: snapshot.body,
        workflow: snapshot.workflow,
        status: snapshot.status,
        status_group: snapshot.status_group,
        needs_human: snapshot.needs_human,
        session: snapshot.session,
        parent: snapshot.parent,
        blocked_by: snapshot.blocked_by,
        related_to: snapshot.related_to,
        deleted: snapshot.deleted,
        has_human_note,
        next_step: snapshot.next_step,
        next_by: snapshot.next_by,
        next_step_changed_at,
        runs_on,
        owner,
        drifting: drift.is_drifting(),
        checklist: snapshot.checklist,
        revisit_at: snapshot.revisit_at,
        wake_on,
        park_reason: snapshot.park_reason,
        parked,
        deadline_at: snapshot.deadline_at,
        deadline_state: crate::deadline::state_of(conn, row)?,
        drift_count: drift.count,
        version,
        created_at,
        updated_at,
    })
}

/// Finds an entry by ID.
pub fn get(conn: &Connection, workspace: &Workspace, id: &str) -> Result<Entry> {
    load(conn, find_row(conn, workspace, id)?)
}

/// Finds an entry that isn't deleted, for a change.
pub fn get_live(conn: &Connection, workspace: &Workspace, id: &str) -> Result<Entry> {
    let entry = get(conn, workspace, id)?;
    if entry.deleted {
        let flags = if entry.status_group == StatusGroup::Done {
            String::new()
        } else {
            format!(" {}", next_step::FLAGS)
        };
        return Err(Error::new(
            ErrorCode::EntryDeleted,
            format!(
                "{id} is deleted; run {} first",
                advised_span(
                    "orcnotes entry restore {} --reason <text> {+}",
                    &[&id, &flags]
                )
            ),
        ));
    }
    Ok(entry)
}

/// Refuses a write to an entry another session owns: a session writes only
/// to its own work, and takes another session's entry over only with
/// `entry move` (FR-013). Checked before the change, which doesn't touch the
/// entry's session.
pub(crate) fn ensure_in_acting_session(
    conn: &Connection,
    entry: &Entry,
    acting: &Session,
) -> Result<()> {
    let owner: i64 = conn.query_row(
        "SELECT session_id FROM entries WHERE id = ?1",
        [entry.row],
        |row| row.get(0),
    )?;
    if owner == acting.id {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::NotInActingSession,
        format!(
            "{} belongs to the session '{}', not the acting session '{}'; write to it with {}, or take it over with {}",
            entry.id,
            entry.session,
            acting.name,
            flag("session", &entry.session),
            advised_span(
                "orcnotes entry move {} --to-session {} --reason <text>",
                &[&entry.id, &acting.name],
            ),
        ),
    )
    .with_details(json!({"session": entry.session})))
}

/// Refuses an entry or fog item title that is blank, longer than 300
/// characters, has surrounding whitespace, or holds any control character,
/// such as a line break or a tab (spec FR-032).
pub(crate) fn validate_title(title: &str) -> Result<()> {
    let valid = !title.trim().is_empty()
        && title.chars().count() <= 300
        && title.trim() == title
        && !title.chars().any(char::is_control);
    if !valid {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{title:?} isn't a valid title: use 1 to 300 characters on one line, with no surrounding whitespace or control characters"
            ),
        )
        .with_details(json!({"title": title})));
    }
    Ok(())
}

/// Refuses a body, or text to append to one, that is empty or only
/// whitespace: an empty body is written only with `--clear-body` (spec
/// FR-030). `what` names the flag, such as `--body`.
fn validate_body_text(text: &str, what: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{what} is empty or only whitespace; give the text, or to empty an entry's body run {}",
                advised_span("orcnotes entry edit <entry> --clear-body", &[])
            ),
        ));
    }
    Ok(())
}

/// What a new entry starts with.
#[derive(Debug, Clone, Default)]
pub struct NewEntry {
    pub title: String,
    pub workflow: String,
    /// Its status, which must not be in the done group: an entry finishes
    /// only along a transition (spec FR-022).
    pub status: String,
    pub body: Option<String>,
    /// The entry it is part of.
    pub parent: Option<String>,
    /// The entries it is blocked by.
    pub blocked_by: Vec<String>,
    /// The entries it is related to.
    pub related_to: Vec<String>,
    /// Its human note, written in the same command.
    pub human_note: Option<HumanNote>,
    /// Its next step and who takes it, which every new entry needs (spec
    /// FR-008); `None` is refused with `NEXT_STEP_REQUIRED`.
    pub next_step: Option<NextStep>,
    /// Its deadline, as `entry add --deadline` gives it: read against the
    /// write's own time (wake-triggers-deadlines FR-012).
    pub deadline: Option<String>,
}

/// Refuses a done-group `status` of `workflow` as where an entry starts or
/// lands without a transition: an entry finishes only along a transition
/// with `orcnotes entry status` (spec FR-021, FR-022). `advice` says what to
/// do with the unfinished statuses, which it names.
pub(crate) fn refuse_done_target(
    workflow: &workflow::Workflow,
    status: &workflow::Status,
    advice: impl FnOnce(&str) -> String,
) -> Result<()> {
    if status.group != StatusGroup::Done {
        return Ok(());
    }
    let unfinished: Vec<&str> = workflow
        .statuses
        .iter()
        .filter(|other| other.group != StatusGroup::Done)
        .map(|other| other.name.as_str())
        .collect();
    Err(Error::new(
        ErrorCode::StatusDoneNotAllowed,
        format!(
            "'{}' is a done-group status of '{}', and an entry finishes only along a transition with {}; {}",
            status.name,
            workflow.name,
            advised_span("orcnotes entry status", &[]),
            advice(&unfinished.join(", "))
        ),
    )
    .with_details(json!({
        "workflow": workflow.name,
        "status": status.name,
        "unfinished": unfinished,
    })))
}

/// Creates an entry in `owner` (its session), written by `acting`, without
/// writing its first version, and returns its row ID. A done-group status is
/// refused before anything is written.
pub(crate) fn insert(
    conn: &Connection,
    workspace: &Workspace,
    owner: i64,
    new: &NewEntry,
) -> Result<i64> {
    validate_title(&new.title)?;
    if let Some(body) = &new.body {
        validate_body_text(body, "the body")?;
    }
    let workflow = workflow::get(conn, workspace, &new.workflow)?;
    let status = workflow.status(&new.status)?;
    refuse_done_target(&workflow, status, |unfinished| {
        format!(
            "start the entry in one of its unfinished statuses ({unfinished}), then finish it with {}",
            advised_span("orcnotes entry status <entry> {}", &[&status.name])
        )
    })?;
    let session: String =
        conn.query_row("SELECT name FROM sessions WHERE id = ?1", [owner], |r| {
            r.get(0)
        })?;
    next_step::check_for_target(
        next_step::Changing {
            id: None,
            title: &new.title,
            session: &session,
        },
        &status.name,
        false,
        new.next_step.as_ref(),
        || {
            advised(
                "orcnotes entry add <title> --workflow {} --status {} {+}",
                &[&workflow.name, &status.name, &next_step::FLAGS],
            )
        },
    )?;
    crate::human_step::ensure_for_new(
        &workflow,
        status,
        new.next_step.as_ref(),
        &new.title,
        &session,
    )?;
    let runs_on = new
        .next_step
        .as_ref()
        .map(|next| next_step::machine_row(conn, next))
        .transpose()?
        .flatten();
    let deadline_at = new
        .deadline
        .as_deref()
        .map(crate::deadline::resolve)
        .transpose()?;
    let number = crate::numbering::next(conn, workspace.id, crate::numbering::Numbered::Entry)?;
    let now = clock::now();
    conn.execute(
        "INSERT INTO entries (workspace_id, number, session_id, workflow_id, status_id, title, body,
                              human_note, version, created_at, updated_at, checked_at,
                              next_step, next_by, next_step_changed_at, next_step_log_mark, runs_on,
                              deadline_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9, ?9, ?9, ?10, ?11, ?9,
                 (SELECT MAX(id) FROM log_lines), ?12, ?13)",
        params![
            workspace.id,
            number,
            owner,
            workflow.id,
            status.id,
            new.title,
            new.body.clone().unwrap_or_default(),
            new.human_note.as_ref().map(HumanNote::as_str),
            now,
            new.next_step.as_ref().map(NextStep::text),
            new.next_step.as_ref().map(|next| next.by().as_str()),
            runs_on,
            deadline_at
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Creates an entry in the acting session and writes its first version.
pub fn add(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    new: &NewEntry,
) -> Result<Entry> {
    add_in(conn, workspace, acting, acting.id, new)
}

/// Creates an entry in the session `owner`, written by `acting`, with its
/// links, and writes its first version.
pub(crate) fn add_in(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    owner: i64,
    new: &NewEntry,
) -> Result<Entry> {
    let row = insert(conn, workspace, owner, new)?;
    let id = entry_id(
        conn.query_row("SELECT number FROM entries WHERE id = ?1", [row], |r| {
            r.get(0)
        })?,
    );
    let links = new
        .parent
        .iter()
        .map(|target| (LinkKind::PartOf, target))
        .chain(
            new.blocked_by
                .iter()
                .map(|target| (LinkKind::BlockedBy, target)),
        )
        .chain(
            new.related_to
                .iter()
                .map(|target| (LinkKind::RelatedTo, target)),
        );
    let mut others = Vec::new();
    for (kind, target) in links {
        let other = get_live(conn, workspace, target)?;
        for changed in link::apply(conn, row, kind, other.row, (&id, &other.id))? {
            if changed != row {
                others.push(changed);
            }
        }
    }
    ensure_human_note_written(conn, row, new.human_note.is_some())?;
    version::write_version(conn, row, acting.id)?;
    for other in others {
        version::write_version(conn, other, acting.id)?;
    }
    load(conn, row)
}

/// Changes to an entry's title or body.
#[derive(Debug, Clone, Default)]
pub struct EntryEdit {
    pub title: Option<String>,
    /// Replaces the body.
    pub body: Option<String>,
    /// Appends text to the body, after a blank line.
    pub append: Option<String>,
    /// Rewrites the human note.
    pub human_note: Option<HumanNote>,
    /// Empties the body; it can't go with `body` or `append`.
    pub clear_body: bool,
    /// Changes the next step, which a finished entry can't have.
    pub next_step: Option<NextStep>,
    /// Keeps the human note of an entry in a status that needs the human
    /// while `append` adds to its body, recorded on the version
    /// (`--human-note-unchanged`, agent-friction FR-022). Only with
    /// `append`, and with no other body or note change.
    pub human_note_unchanged: bool,
}

impl EntryEdit {
    /// Whether the edit changes the body. This is the one place that lists
    /// the body changes, so a new one (such as clearing the body) joins the
    /// human-note guard on an entry that needs the human by being added
    /// here (spec FR-048).
    pub fn changes_body(&self) -> bool {
        self.body.is_some() || self.append.is_some() || self.clear_body
    }
}

/// Edits an entry's title or body.
pub fn edit(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    edit: &EntryEdit,
) -> Result<Entry> {
    let entry = get_live(conn, workspace, id)?;
    ensure_in_acting_session(conn, &entry, acting)?;
    if edit.human_note_unchanged {
        refuse_misplaced_note_kept(&entry, edit)?;
    }
    if edit.title.is_none()
        && !edit.changes_body()
        && edit.human_note.is_none()
        && edit.next_step.is_none()
    {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "give at least one of --title, --body, --body-file, --append, --clear-body, --human-note, --human-note-file, or --next-step with --next-by",
        ));
    }
    if edit.next_step.is_some() {
        refuse_next_step_when_finished(&entry)?;
    }
    if edit.clear_body && (edit.body.is_some() || edit.append.is_some()) {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "--clear-body empties the body, so it can't go with --body, --body-file, or --append",
        ));
    }
    if let Some(body) = &edit.body {
        validate_body_text(body, "the body")?;
    }
    if let Some(append) = &edit.append {
        validate_body_text(append, "the text to append")?;
    }
    // Only an edit that changes the next step skips the next-step and drift
    // checks; one that repeats the next step the entry has changes nothing
    // that clears drift (spec FR-015, FR-043).
    let changes_next = match &edit.next_step {
        Some(next) => !next_step::is_current(conn, entry.row, next)?,
        None => false,
    };
    if !changes_next {
        next_step::ensure_current(conn, &[entry.row])?;
    }
    if entry.needs_human
        && edit.changes_body()
        && edit.human_note.is_none()
        && !edit.human_note_unchanged
    {
        // An append alone may keep the note and say so (agent-friction
        // FR-023): that way comes first.
        let keep = match (&edit.append, &edit.body, edit.clear_body) {
            (Some(append), None, false) => format!(
                "If the note still holds, keep it and say so with {}. Otherwise, ",
                code_span(&note_kept_command(&entry.id, edit, append, &acting.name))
            ),
            _ => String::new(),
        };
        return Err(Error::new(
            ErrorCode::HumanNoteRequired,
            format!(
                "{id} is in '{}', which needs the human, so a change to its body must also rewrite its human note. {keep}add --human-note-file <path> or --human-note <text> to this edit, with a note in {}. To keep the note as it is, run {}, check that <path> holds only the note, then run this same `entry edit` with `--human-note-file <path>` added",
                entry.status,
                note_shape::rule(),
                advised_span("orcnotes entry human-note {} > <path>", &[&id]),
            ),
        )
        .with_details(json!({"entry": entry.id, "status": entry.status})));
    }
    if let Some(title) = &edit.title {
        validate_title(title)?;
        conn.execute(
            "UPDATE entries SET title = ?2 WHERE id = ?1",
            params![entry.row, title],
        )?;
    }
    let mut body = if edit.clear_body {
        String::new()
    } else {
        edit.body.clone().unwrap_or(entry.body.clone())
    };
    if let Some(append) = &edit.append {
        body = if body.trim().is_empty() {
            append.clone()
        } else {
            format!("{}\n\n{append}", body.trim_end())
        };
    }
    conn.execute(
        "UPDATE entries SET body = ?2 WHERE id = ?1",
        params![entry.row, body],
    )?;
    // `entry human-note` prints a note with one line break at its end, so a
    // note printed to a file to keep it comes back differing only there:
    // keep the stored note's bytes then (review round 1 of #223, M4).
    let stored: Option<String> = conn.query_row(
        "SELECT human_note FROM entries WHERE id = ?1",
        [entry.row],
        |row| row.get(0),
    )?;
    let note = edit.human_note.as_ref().filter(|note| {
        stored
            .as_deref()
            .is_none_or(|stored| stored.trim_end() != note.as_str().trim_end())
    });
    write_human_note(conn, entry.row, note)?;
    let changed_next = match &edit.next_step {
        Some(next) => write_next_step_if_new(conn, entry.row, next)?,
        None => false,
    };
    if changed_next {
        crate::human_step::ensure_placed(
            conn,
            entry.row,
            edit.next_step.as_ref(),
            Some(&entry.status),
        )?;
    }
    let written =
        version::write_entry_version(conn, entry.row, acting.id, next_step_note(changed_next))?;
    // `written` is the version's number, not its row.
    if let (Some(version), true) = (written, edit.human_note_unchanged) {
        conn.execute(
            "UPDATE entry_versions SET human_note_unchanged = 1
              WHERE entry_id = ?1 AND version = ?2",
            params![entry.row, version],
        )?;
    }
    if written.is_none() {
        if let Some(checked) = check_if_overdue(conn, workspace, acting, &entry, None)? {
            return Ok(checked);
        }
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "this edit leaves {} as it is: its title, body, human note, and next step already read so; nothing changed",
                entry.id
            ),
        )
        .with_details(json!({"entry": entry.id}))
        .as_repeat());
    }
    load(conn, entry.row)
}

/// Refuses `--human-note-unchanged` with `INVALID_INPUT` anywhere but with
/// `--append` alone among the body and note changes, on an entry in a
/// status that needs the human (agent-friction FR-022).
fn refuse_misplaced_note_kept(entry: &Entry, edit: &EntryEdit) -> Result<()> {
    if edit.append.is_none() || edit.body.is_some() || edit.clear_body || edit.human_note.is_some()
    {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "--human-note-unchanged keeps the human note while --append adds to the body, so it goes only with --append, never with --body, --body-file, --clear-body, --human-note, or --human-note-file",
        )
        .with_details(json!({"entry": entry.id})));
    }
    if !entry.needs_human {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{} is in '{}', which doesn't need the human, so there is no human note to keep; drop --human-note-unchanged",
                entry.id, entry.status
            ),
        )
        .with_details(json!({"entry": entry.id, "status": entry.status})));
    }
    Ok(())
}

/// The `entry edit` that `edit`, appending `append` to `entry` in
/// `session`, would be with `--human-note-unchanged`, as `HUMAN_NOTE_REQUIRED`
/// advises it (agent-friction FR-023).
fn note_kept_command(entry: &str, edit: &EntryEdit, append: &str, session: &str) -> String {
    let mut flags = String::new();
    if let Some(title) = &edit.title {
        flags.push_str(&format!(" {}", flag("title", title)));
    }
    flags.push_str(&format!(" {}", flag("append", append)));
    if let Some(next) = &edit.next_step {
        flags.push_str(&format!(
            " {} {}",
            flag("next-step", next.text()),
            flag("next-by", next.by().as_str())
        ));
        if let Some(machine) = next.machine() {
            flags.push_str(&format!(" {}", flag("runs-on", machine)));
        }
    }
    flags.push_str(&format!(
        " --human-note-unchanged {}",
        flag("session", session)
    ));
    command("orcnotes entry edit", &[Arg::Name(entry)], &flags)
}

/// Refuses a next step for a finished entry with `INVALID_INPUT`: finishing
/// clears it, so the entry must be reopened with one first (spec FR-009).
fn refuse_next_step_when_finished(entry: &Entry) -> Result<()> {
    if entry.status_group != StatusGroup::Done {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::InvalidInput,
        format!(
            "{id} is finished in '{status}', and a finished entry has no next step; to give it one, reopen it with {}",
            advised_span(
                "orcnotes entry status {} <status> --reason <text> {+}",
                &[&entry.id, &next_step::FLAGS],
            ),
            id = entry.id,
            status = entry.status,
        ),
    )
    .with_details(json!({"entry": entry.id, "status": entry.status})))
}

/// Writes `next` as the entry's next step unless it already has it, and
/// says whether it wrote it.
fn write_next_step_if_new(conn: &Connection, row: i64, next: &NextStep) -> Result<bool> {
    if next_step::is_current(conn, row, next)? {
        return Ok(false);
    }
    next_step::write(conn, row, Some(next))?;
    Ok(true)
}

/// The version note of a change that changed the next step when `changed`:
/// it names `next_step` even when only its owner changed, since the pair is
/// one next step (spec FR-009).
fn next_step_note(changed: bool) -> version::VersionNote<'static> {
    version::VersionNote {
        reason: None,
        also_changed: if changed { &[NEXT_STEP_FIELD] } else { &[] },
    }
}

/// The changed-field name of a version that changed the next step.
pub const NEXT_STEP_FIELD: &str = "next_step";

/// Changes an unfinished entry's next step, writing a version whose changed
/// fields include `next_step`, and `next_by` when the owner changed. The pair
/// it already has is refused with `NO_CHANGE`, and a finished entry with
/// `INVALID_INPUT`. It is an entry-level change, so it restarts the entry's
/// staleness clock (spec FR-009).
pub fn set_next_step(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    next: &NextStep,
) -> Result<Entry> {
    set_next_step_with(conn, workspace, acting, id, next, ParkGiven::default())
}

/// [`set_next_step`], parking the entry as `park` gives, or clearing its
/// whole park when it gives none (retro-findings FR-032, FR-033,
/// wake-triggers-deadlines FR-002 to FR-006). Repeating the next step it
/// already has is a change only when the park changes, and its version then
/// names only the park's fields.
pub fn set_next_step_with(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    next: &NextStep,
    park: ParkGiven<'_>,
) -> Result<Entry> {
    let entry = get_live(conn, workspace, id)?;
    ensure_in_acting_session(conn, &entry, acting)?;
    refuse_next_step_when_finished(&entry)?;
    // `--reason` is the park's reason: with no park it would be dropped
    // (review round 1 of #228, L1).
    if park.reason.is_some() && !park.parks() && !park.replaying {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "--reason on `entry next` gives why the entry is parked, and this change parks nothing; run {} without it, or add `--wake-on <entry>` or `--revisit <when>` to park {}",
                code_span(&command(
                    "orcnotes entry next",
                    &[Arg::Name(&entry.id)],
                    &format!(" {} {}", next_step::FLAGS, flag("session", &acting.name))
                )),
                entry.id
            ),
        )
        .with_details(json!({"entry": entry.id})));
    }
    let resolved = crate::park::resolve(conn, workspace, &entry, park, |flags| {
        command(
            "orcnotes entry next",
            &[Arg::Name(&entry.id)],
            &format!(
                " {}{flags} --reason <text> {}",
                next_step::FLAGS,
                flag("session", &acting.name)
            ),
        )
    })?;
    let park_changed = !resolved.is_current(&entry);
    // Parked again on a trigger that has finished since, the entry waits
    // after the trigger's newer version, which no snapshot field shows, so
    // its version names `wake_on` (#239's CI at 4df351a1).
    let renewed_park = park_changed
        && resolved.wake_on.is_some()
        && entry.wake_on.as_ref().is_some_and(|wake| wake.finished);
    if park_changed {
        crate::park::write(conn, &entry, &resolved)?;
    }
    let wrote = write_next_step_if_new(conn, entry.row, next)?;
    if !wrote && !park_changed {
        // The same next step settles no drift: only a new one does (spec
        // FR-015), so a drifting entry still refuses (issue #141).
        next_step::ensure_current(conn, &[entry.row])?;
        if let Some(checked) = check_if_overdue(conn, workspace, acting, &entry, None)? {
            return Ok(checked);
        }
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "{} already has this next step, taken by {}; nothing changed",
                entry.id,
                next.by()
            ),
        )
        .with_details(json!({"entry": entry.id}))
        .as_repeat());
    }
    crate::human_step::ensure_placed(conn, entry.row, Some(next), Some(&entry.status))?;
    // A change only to the park names no `next_step`, as `entry edit` names
    // it only when it wrote one: the blocker queries take a version naming
    // it for a new step (review round 3 of #239).
    let note = version::VersionNote {
        reason: None,
        also_changed: match (wrote, renewed_park) {
            (false, false) => &[],
            (true, false) => &[NEXT_STEP_FIELD],
            (false, true) => &[WAKE_ON_FIELD],
            (true, true) => &[NEXT_STEP_FIELD, WAKE_ON_FIELD],
        },
    };
    version::write_entry_version(conn, entry.row, acting.id, note)?;
    load(conn, entry.row)
}

/// The changed-field name of a version that parked its entry on a wake
/// trigger, as the snapshot names it.
pub const WAKE_ON_FIELD: &str = "wake_on";

/// The changed-field name of a version that confirmed the next step is
/// still right (`entry next --still-current`, agent-friction FR-020).
pub const NEXT_STEP_CONFIRMED_FIELD: &str = "next_step_confirmed";

/// Confirms that the next step and owner of the unfinished entry `id` are
/// still right (`entry next --still-current --note`, agent-friction FR-020,
/// FR-021): writes a version whose changed field is
/// [`NEXT_STEP_CONFIRMED_FIELD`], with `note` as its reason, and restarts
/// the entry's drift count from the latest log line and its staleness
/// clock, as a new next step does, leaving the step's text, owner, machine,
/// and revisit time as they are. It meets the rules `entry next` meets: an
/// entry in another session, a finished one, and one with no next step are
/// refused. With nothing to confirm, as straight after a confirmation (no
/// log line counting toward the entry's drift and no second version since
/// its next step last changed or was confirmed, so the step isn't stale), it is a repeat and
/// changes nothing (`NO_CHANGE`, as a repeat), unless the entry is overdue:
/// then it counts as a check, as a repeat of `entry next` does, restarting
/// the drift count and staleness clock as a confirmation does and writing a
/// `touched` version with `note` as its reason.
pub fn confirm_next_step(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    note: &Reason,
) -> Result<Entry> {
    let entry = get_live(conn, workspace, id)?;
    ensure_in_acting_session(conn, &entry, acting)?;
    refuse_next_step_when_finished(&entry)?;
    if entry.next_step.is_none() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{} has no next step to confirm; give it one with {}",
                entry.id,
                code_span(&next_step::next_command(&entry.id, &acting.name))
            ),
        )
        .with_details(json!({"entry": entry.id})));
    }
    if !crate::checkpoint::next_step_stale(conn, entry.row)? {
        // A repeat that would resolve an overdue entry counts as a check,
        // as a repeat of `entry next` does, so it never exits 0 and leaves
        // the entry overdue (review 1 of agent-friction, BUG-001). It is
        // still a confirmation, so it restarts the staleness clock first,
        // leaving the check's `touched` version the only one since
        // (review round 1 of #239).
        if counts_as_check(conn, workspace, acting, &entry)? {
            restart_next_step_clock(conn, entry.row)?;
            if let Some(checked) =
                check_if_overdue(conn, workspace, acting, &entry, Some(note.as_str()))?
            {
                return Ok(checked);
            }
        }
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "neither a log line nor another version has named {} since its next step last changed or was confirmed, so there is nothing to confirm; nothing changed",
                entry.id
            ),
        )
        .with_details(json!({"entry": entry.id}))
        .as_repeat());
    }
    restart_next_step_clock(conn, entry.row)?;
    version::write_entry_version(
        conn,
        entry.row,
        acting.id,
        version::VersionNote {
            reason: Some(note.as_str()),
            also_changed: &[NEXT_STEP_CONFIRMED_FIELD],
        },
    )?;
    load(conn, entry.row)
}

/// Restarts the drift count of the entry at `row` from the latest log line
/// and its staleness clock from now, as a confirmation of its next step
/// does (agent-friction FR-020).
fn restart_next_step_clock(conn: &Connection, row: i64) -> Result<()> {
    conn.execute(
        "UPDATE entries SET next_step_changed_at = ?2,
                next_step_log_mark = (SELECT MAX(id) FROM log_lines)
          WHERE id = ?1",
        params![row, clock::now()],
    )?;
    Ok(())
}

/// The `NO_CHANGE` of a change that leaves `entry` in its status and would
/// only clear its park until `wake` finishes: the advice gives the park
/// again, so the change repeats exactly, while the park holds.
fn only_clears_trigger(entry: &Entry, wake: &crate::park::WakeOn) -> Error {
    let revisit = entry
        .revisit_at
        .as_deref()
        .map(|at| format!(" {}", flag("revisit", at)))
        .unwrap_or_default();
    let advice = if entry.parked {
        format!(
            "To keep the park, so the change repeats exactly, give {}",
            code_span(&format!("{}{revisit}", flag("wake-on", &wake.entry)))
        )
    } else {
        format!(
            "Its park has ended: run {}, which clears it, or add `--revisit <when> --reason <text>` to that command to park it again",
            code_span(&command(
                "orcnotes entry next",
                &[Arg::Name(&entry.id)],
                &format!(" {}", next_step::FLAGS)
            ))
        )
    };
    Error::new(
        ErrorCode::NoChange,
        format!(
            "{} is already in '{}', and this change would only clear its park until {} finishes; nothing changed. {advice}",
            entry.id, entry.status, wake.entry
        ),
    )
    .with_details(json!({
        "entry": entry.id,
        "status": entry.status,
        "wake_on": wake.entry,
        "revisit_at": entry.revisit_at,
    }))
}

/// Whether a change that leaves `entry` in its status, giving it `notes`
/// and a park that is the entry's own when `park_current`, would leave it
/// exactly as it is: every next step and human note it gives is the one the
/// entry has, and the park is the entry's own (a change clears a park it
/// isn't given). The reason isn't the entry's state, so it doesn't count
/// (issue #141).
fn notes_leave_as_is(
    conn: &Connection,
    entry: &Entry,
    notes: ChangeNotes<'_>,
    park_current: bool,
) -> Result<bool> {
    if !park_current {
        return Ok(false);
    }
    if let Some(next) = notes.next_step
        && !next_step::is_current(conn, entry.row, next)?
    {
        return Ok(false);
    }
    if let Some(note) = notes.human_note {
        let current: Option<String> = conn.query_row(
            "SELECT human_note FROM entries WHERE id = ?1",
            [entry.row],
            |r| r.get(0),
        )?;
        if current.as_deref() != Some(note.as_str()) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// When `entry` is overdue, counts a repeat of a write that resolves an
/// overdue entry as a check of it, as `entry touch` does: writes a version
/// whose changed field is `touched`, with `reason`, which restarts its
/// clock and changes no field value. Returns the entry then, or `None` when
/// it isn't overdue, so the repeat writes nothing (issue #141, review of
/// PR #146). A repeat that wrote nothing recorded no operation, so a replayed
/// one was a check where it was written, whatever this machine's times say: a
/// release to 0.11.0 counts an entry unlinked from its finished trigger as
/// overdue sooner (agent-paper-cuts FR-046).
fn check_if_overdue(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    entry: &Entry,
    reason: Option<&str>,
) -> Result<Option<Entry>> {
    if !counts_as_check(conn, workspace, acting, entry)? {
        return Ok(None);
    }
    version::write_entry_version(
        conn,
        entry.row,
        acting.id,
        version::VersionNote {
            reason,
            also_changed: &[TOUCHED_FIELD],
        },
    )?;
    load(conn, entry.row).map(Some)
}

/// Whether a repeat of a write to `entry` is a check of it, as
/// [`check_if_overdue`] says.
fn counts_as_check(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    entry: &Entry,
) -> Result<bool> {
    if crate::sync::scope::replaying() {
        return Ok(true);
    }
    crate::staleness::resolves_overdue(conn, workspace, acting, Some(&entry.id))
}

/// Whether `entry`'s latest version changed nothing but `touched`: a touch,
/// or a repeat that counted as a check of the overdue entry (issue #141).
pub fn only_touched(conn: &Connection, entry: &Entry) -> Result<bool> {
    let changed: Option<String> = conn
        .query_row(
            "SELECT changed FROM entry_versions
              WHERE entry_id = ?1 ORDER BY version DESC LIMIT 1",
            [entry.row],
            |r| r.get(0),
        )
        .optional()?;
    let Some(changed) = changed else {
        return Ok(false);
    };
    let changed: Vec<String> = serde_json::from_str(&changed)?;
    Ok(changed == [TOUCHED_FIELD])
}

/// Writes `note`, when given, as the entry's human note, so the version the
/// command writes next carries it.
fn write_human_note(conn: &Connection, row: i64, note: Option<&HumanNote>) -> Result<()> {
    if let Some(note) = note {
        conn.execute(
            "UPDATE entries SET human_note = ?2 WHERE id = ?1",
            params![row, note.as_str()],
        )?;
    }
    Ok(())
}

/// Refuses a change that leaves a live entry in a status that needs the
/// human unless the same command wrote its human note, even when the entry
/// already had one (spec FR-047). Called after the change and before its
/// version, so a refusal rolls the change back.
pub(crate) fn ensure_human_note_written(conn: &Connection, row: i64, wrote: bool) -> Result<()> {
    if wrote {
        return Ok(());
    }
    let (number, status, needs_human): (i64, String, bool) = conn.query_row(
        "SELECT e.number, st.name, e.deleted_at IS NULL AND st.needs_human = 1
           FROM entries e JOIN statuses st ON st.id = e.status_id
          WHERE e.id = ?1",
        [row],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    if !needs_human {
        return Ok(());
    }
    let id = entry_id(number);
    Err(Error::new(
        ErrorCode::HumanNoteRequired,
        format!(
            "this puts {id} in '{status}', which needs the human, so the same command must write its human note for the person; add --human-note-file <path> or --human-note <text>, with a note in {}",
            note_shape::rule()
        ),
    )
    .with_details(json!({"entry": id, "status": status})))
}

/// Sets an entry's human note, writing a version whose changed fields
/// include `human_note`. Setting the note it already has is refused with
/// `NO_CHANGE` (spec FR-046).
pub fn set_human_note(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    note: &HumanNote,
) -> Result<Entry> {
    let entry = get_live(conn, workspace, id)?;
    ensure_in_acting_session(conn, &entry, acting)?;
    next_step::ensure_current(conn, &[entry.row])?;
    let current: Option<String> = conn.query_row(
        "SELECT human_note FROM entries WHERE id = ?1",
        [entry.row],
        |r| r.get(0),
    )?;
    if current.as_deref() == Some(note.as_str()) {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!("{} already has this human note; nothing changed", entry.id),
        )
        .as_repeat());
    }
    write_human_note(conn, entry.row, Some(note))?;
    version::write_entry_version(conn, entry.row, acting.id, Default::default())?;
    load(conn, entry.row)
}

/// An entry's human note, now or as of one version.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HumanNoteView {
    pub entry: String,
    pub version: i64,
    /// The note, or `None` when the entry had none.
    pub human_note: Option<String>,
}

/// Reads an entry's human note: the current one, or the one a version kept.
/// This and the human-note reference are the only reads that return a
/// note's text (spec FR-049).
pub fn human_note(
    conn: &Connection,
    workspace: &Workspace,
    id: &str,
    version: Option<i64>,
) -> Result<HumanNoteView> {
    let row = find_row(conn, workspace, id)?;
    let entry = canonical_id(conn, row)?;
    let (version, human_note) = match version {
        None => conn.query_row(
            "SELECT version, human_note FROM entries WHERE id = ?1",
            [row],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?,
        Some(version) => conn
            .query_row(
                "SELECT version, human_note FROM entry_versions
                  WHERE entry_id = ?1 AND version = ?2",
                params![row, version],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::VersionNotFound,
                    format!("{entry} has no version {version}"),
                )
            })?,
    };
    Ok(HumanNoteView {
        entry,
        version,
        human_note,
    })
}

/// The statuses an entry may move to.
pub fn transitions(conn: &Connection, workspace: &Workspace, id: &str) -> Result<Vec<String>> {
    let entry = get(conn, workspace, id)?;
    let workflow = workflow::get(conn, workspace, &entry.workflow)?;
    Ok(workflow.allowed_from(&entry.status))
}

/// One status an entry may move to, and whether the move needs a reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AllowedMove {
    pub status: String,
    pub requires_reason: bool,
}

/// The statuses an entry may move to, each saying whether the move needs a
/// reason because the status or the transition it uses requires one.
pub fn allowed_moves(
    conn: &Connection,
    workspace: &Workspace,
    id: &str,
) -> Result<Vec<AllowedMove>> {
    let entry = get(conn, workspace, id)?;
    let workflow = workflow::get(conn, workspace, &entry.workflow)?;
    Ok(workflow
        .allowed_from(&entry.status)
        .into_iter()
        .map(|status| AllowedMove {
            requires_reason: workflow.move_requires_reason(&entry.status, &status),
            status,
        })
        .collect())
}

/// What a change records beside itself: the reason the agent gave, kept on
/// the version it writes, and a human note written in the same command.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChangeNotes<'a> {
    pub reason: Option<&'a Reason>,
    pub human_note: Option<&'a HumanNote>,
    /// The next step a change into an unfinished status gives the entry.
    pub next_step: Option<&'a NextStep>,
    /// The park `entry status` gives the entry: its revisit time, read
    /// inside the write against its time, and its wake trigger
    /// (retro-findings FR-032, wake-triggers-deadlines FR-002). Its reason
    /// is the change's own.
    pub park: ParkGiven<'a>,
}

impl<'a> ChangeNotes<'a> {
    /// Notes that carry only `reason`.
    pub fn reason(reason: &'a Reason) -> ChangeNotes<'a> {
        ChangeNotes {
            reason: Some(reason),
            human_note: None,
            next_step: None,
            park: ParkGiven::default(),
        }
    }

    /// Notes that carry only `human_note`.
    pub fn human_note(human_note: &'a HumanNote) -> ChangeNotes<'a> {
        ChangeNotes {
            reason: None,
            human_note: Some(human_note),
            next_step: None,
            park: ParkGiven::default(),
        }
    }

    /// Notes that carry only `next_step`.
    pub fn next_step(next_step: &'a NextStep) -> ChangeNotes<'a> {
        ChangeNotes {
            reason: None,
            human_note: None,
            next_step: Some(next_step),
            park: ParkGiven::default(),
        }
    }

    /// The park these notes give, with the change's reason as its reason.
    fn park_given(&self) -> ParkGiven<'a> {
        ParkGiven {
            reason: self.reason.map(Reason::as_str),
            ..self.park
        }
    }

    /// These notes with `next_step` too.
    pub fn with_next_step(self, next_step: &'a NextStep) -> ChangeNotes<'a> {
        ChangeNotes {
            next_step: Some(next_step),
            ..self
        }
    }

    /// The flags that repeat these notes in refusal advice, such as
    /// ` --reason <text>`, with the next step's flags last.
    fn advice_flags(&self) -> String {
        self.advice_flags_with(self.reason.is_some())
    }

    /// [`Self::advice_flags`] of a change that parks the entry, which always
    /// gives a reason (wake-triggers-deadlines FR-005).
    fn advice_flags_parking(&self) -> String {
        self.advice_flags_with(true)
    }

    fn advice_flags_with(&self, reason: bool) -> String {
        let mut flags = String::new();
        if reason {
            flags.push_str(" --reason <text>");
        }
        if self.human_note.is_some() {
            flags.push_str(" --human-note-file <path>");
        }
        flags.push(' ');
        flags.push_str(next_step::FLAGS);
        flags
    }

    /// Writes the next step these notes carry, if any, onto the entry. One
    /// that repeats the pair the entry has changes nothing, so it writes
    /// neither `next_step_changed_at` nor `next_step_log_mark`, and clears no
    /// drift: the change is then refused like any other write to a drifting
    /// entry, with `ENTRY_DRIFTING` (spec FR-015). Called after the change of
    /// status, deletion, or workflow, so a restored entry's drift counts, and
    /// a refusal rolls the change back. Says whether it wrote one.
    fn write_next_step(&self, conn: &Connection, row: i64) -> Result<bool> {
        match self.next_step {
            Some(next) if next_step::is_current(conn, row, next)? => {
                next_step::ensure_current(conn, &[row])?;
                Ok(false)
            }
            Some(next) => {
                next_step::write(conn, row, Some(next))?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// The version note of the change, naming `next_step` when
    /// `wrote_next_step`, as `entry next` and `entry edit` do: a change only
    /// to its machine names no snapshot field, yet restarts the step's clock,
    /// and the blocker queries take a version naming it for a new step
    /// (review round 4 of #239).
    fn version_note(&self, wrote_next_step: bool) -> version::VersionNote<'a> {
        self.version_note_reopening(false, wrote_next_step)
    }

    /// [`Self::version_note`] of a change that reopened the entry, from a
    /// done-group status to an unfinished one, which its version names as
    /// `reopened` (retro-findings FR-025, FR-051).
    fn version_note_reopening(
        &self,
        reopened: bool,
        wrote_next_step: bool,
    ) -> version::VersionNote<'a> {
        version::VersionNote {
            reason: self.reason.map(Reason::as_str),
            also_changed: match (reopened, wrote_next_step) {
                (false, false) => &[],
                (true, false) => &[REOPENED_FIELD],
                (false, true) => &[NEXT_STEP_FIELD],
                (true, true) => &[REOPENED_FIELD, NEXT_STEP_FIELD],
            },
        }
    }
}

/// The changed-field name of a version that reopened a finished entry.
pub const REOPENED_FIELD: &str = "reopened";

/// Refuses a change that leaves an entry of a closed session unfinished: a
/// closed session holds only done entries (spec FR-010). Called after the
/// change and before its version, so a refusal rolls the change back.
pub(crate) fn ensure_closed_session_stays_done(conn: &Connection, row: i64) -> Result<()> {
    let (session, closed, unfinished): (String, bool, bool) = conn.query_row(
        "SELECT s.name, s.closed_at IS NOT NULL,
                e.deleted_at IS NULL AND st.status_group != 'done'
           FROM entries e
           JOIN sessions s ON s.id = e.session_id
           JOIN statuses st ON st.id = e.status_id
          WHERE e.id = ?1",
        [row],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    if closed && unfinished {
        return Err(Error::new(
            ErrorCode::SessionClosed,
            format!(
                "this entry belongs to the closed session '{session}', which can hold only done entries; run {} first, or move the entry to an open session",
                advised_span("orcnotes session reopen {} --reason <text>", &[&session])
            ),
        ));
    }
    Ok(())
}

/// The command that takes a blocker off an entry.
fn unlink_blocker() -> String {
    advised_span(
        "orcnotes entry unlink <entry> --blocked-by <blocker> --reason <text>",
        &[],
    )
}

/// The command that takes a child from its parent.
fn unlink_child() -> String {
    advised_span(
        "orcnotes entry unlink <child> --part-of <entry> --reason <text>",
        &[],
    )
}

/// What to do with an open fog item that blocks a change: each way it can
/// end or leave.
pub(crate) fn fog_resolution_advice() -> String {
    format!(
        "promote each fog item ({}), move it ({}, with --entry <entry> to attach it to one), or dismiss it ({}) first",
        advised_span(
            "orcnotes fog promote <fog> --workflow <workflow> --status <status> --next-step <text> --next-by <owner>",
            &[]
        ),
        advised_span(
            "orcnotes fog move <fog> --to-session <session> --reason <text>",
            &[]
        ),
        advised_span("orcnotes fog dismiss <fog> --reason <text>", &[]),
    )
}

/// Refuses a change that leaves any of `rows` in the done group while it
/// holds open fog items: an entry can't be finished while it holds fog.
/// Called after the change and before its versions, so a refusal rolls the
/// change back. The details list the blocked entries and the fog items they
/// hold, each fog item naming its entry.
pub(crate) fn ensure_finished_entries_hold_no_fog(conn: &Connection, rows: &[i64]) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let held: Vec<(i64, String, i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT e.number, e.title, f.number, f.title FROM entries e
               JOIN statuses st ON st.id = e.status_id
               JOIN fog_items f ON f.entry_id = e.id AND f.resolution IS NULL
              WHERE e.id IN (SELECT value FROM json_each(?1))
                AND e.deleted_at IS NULL AND st.status_group = 'done'
              ORDER BY e.number, f.number",
        )?;
        stmt.query_map([serde_json::to_string(rows)?], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    if held.is_empty() {
        return Ok(());
    }
    let mut entries: Vec<Value> = Vec::new();
    let mut fog: Vec<Value> = Vec::new();
    // Each blocked entry's ID with the IDs of the fog items it holds.
    let mut blocked: Vec<(String, Vec<String>)> = Vec::new();
    for (number, title, fog_number, fog_title) in held {
        let entry = entry_id(number);
        let fog_id = format!("f{fog_number}");
        if blocked.last().is_none_or(|(last, _)| *last != entry) {
            entries.push(json!({"id": entry, "title": title}));
            blocked.push((entry.clone(), Vec::new()));
        }
        if let Some((_, items)) = blocked.last_mut() {
            items.push(fog_id.clone());
        }
        fog.push(json!({"id": fog_id, "title": fog_title, "entry": entry}));
    }
    let resolve = fog_resolution_advice();
    let message = match blocked.as_slice() {
        [(entry, items)] => format!(
            "{entry} holds the open fog {} {}, and an entry can't be finished while it holds fog; {resolve}",
            if items.len() == 1 { "item" } else { "items" },
            items.join(", ")
        ),
        _ => format!(
            "this change would finish {}, which hold open fog items ({}), and an entry can't be finished while it holds fog; {resolve}",
            blocked
                .iter()
                .map(|(entry, _)| entry.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            blocked
                .iter()
                .map(|(entry, items)| format!("{entry}: {}", items.join(", ")))
                .collect::<Vec<_>>()
                .join("; ")
        ),
    };
    Err(Error::new(ErrorCode::EntryHoldsFog, message)
        .with_details(json!({"entries": entries, "fog": fog})))
}

/// Runs every finish check on an entry after a change to its status,
/// workflow, or deletion, and before its version, so a refusal rolls the
/// change back (spec FR-020). The closed-session rule always applies; while
/// the entry is live and in a done-group status (`dropped` included), it
/// also may not hold open fog, be blocked by a live unfinished entry, or have
/// a live unfinished child. It reads only the one entry, so any path that
/// can finish entries calls it once per entry row.
pub(crate) fn ensure_finish_checks(conn: &Connection, row: i64) -> Result<()> {
    ensure_closed_session_stays_done(conn, row)?;
    let finished: bool = conn.query_row(
        "SELECT e.deleted_at IS NULL AND st.status_group = 'done'
           FROM entries e JOIN statuses st ON st.id = e.status_id
          WHERE e.id = ?1",
        [row],
        |r| r.get(0),
    )?;
    if !finished {
        return Ok(());
    }
    ensure_finished_entries_hold_no_fog(conn, &[row])?;
    crate::checklist::ensure_none_open(conn, &[row])?;
    ensure_finished_entry_not_blocked(conn, row)?;
    ensure_finished_entry_children_finished(conn, row)
}

/// Runs every finish check on each of `rows` after a workflow-level change
/// that moves entries, and before any version, so a refusal rolls the whole
/// change back (spec FR-020, FR-035). It runs the same checks as
/// [`ensure_finish_checks`] on every row, but a refusal that covers several
/// entries lists each blocking entry in its message and details.
pub(crate) fn ensure_finish_checks_all(conn: &Connection, rows: &[i64]) -> Result<()> {
    for row in rows {
        ensure_closed_session_stays_done(conn, *row)?;
    }
    let finished: Vec<i64> = {
        let mut stmt = conn.prepare(
            "SELECT e.id FROM entries e JOIN statuses st ON st.id = e.status_id
              WHERE e.id IN (SELECT value FROM json_each(?1))
                AND e.deleted_at IS NULL AND st.status_group = 'done'
              ORDER BY e.number",
        )?;
        stmt.query_map([serde_json::to_string(rows)?], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    ensure_finished_entries_hold_no_fog(conn, &finished)?;
    crate::checklist::ensure_none_open(conn, &finished)?;
    ensure_none_held_back(
        conn,
        &finished,
        UNFINISHED_BLOCKERS,
        ensure_finished_entry_not_blocked,
        |entries, held| {
            Error::new(
                ErrorCode::EntryBlocked,
                format!(
                    "this change would finish {entries}, which are blocked by entries that aren't finished ({held}); finish each blocker first, or remove each link with {}",
                    unlink_blocker()
                ),
            )
        },
        "blocked_by",
    )?;
    ensure_none_held_back(
        conn,
        &finished,
        UNFINISHED_CHILDREN,
        ensure_finished_entry_children_finished,
        |entries, held| {
            Error::new(
                ErrorCode::EntryHasUnfinishedChildren,
                format!(
                    "this change would finish {entries}, which have unfinished children ({held}); finish or drop each child first, or remove each from its parent with {}",
                    unlink_child()
                ),
            )
        },
        "children",
    )
}

/// Refuses when any of `finished` has an entry `sql` selects for it, such as
/// an unfinished blocker or child. One such entry gets the refusal `single`
/// gives it; several get `several`'s, given the held entries' IDs and
/// `e1: e2, e3; e4: e5`, with each
/// entry and what holds it back under `key` in `details.entries`.
fn ensure_none_held_back(
    conn: &Connection,
    finished: &[i64],
    sql: &str,
    single: fn(&Connection, i64) -> Result<()>,
    several: impl Fn(&str, &str) -> Error,
    key: &str,
) -> Result<()> {
    let mut held: Vec<(i64, Vec<String>, Vec<Value>)> = Vec::new();
    for row in finished {
        let (ids, listed) = listed_entries(conn, sql, *row)?;
        if !ids.is_empty() {
            held.push((*row, ids, listed));
        }
    }
    match held.as_slice() {
        [] => Ok(()),
        [(row, _, _)] => single(conn, *row),
        _ => {
            let mut ids_held = Vec::new();
            let mut parts = Vec::new();
            let mut entries = Vec::new();
            for (row, ids, listed) in held {
                let (id, title): (String, String) = conn.query_row(
                    "SELECT number, title FROM entries WHERE id = ?1",
                    [row],
                    |r| Ok((entry_id(r.get(0)?), r.get(1)?)),
                )?;
                parts.push(format!("{id}: {}", ids.join(", ")));
                ids_held.push(id.clone());
                entries.push(json!({"id": id, "title": title, key: listed}));
            }
            Err(several(&ids_held.join(", "), &parts.join("; "))
                .with_details(json!({"entries": entries})))
        }
    }
}

/// The live unfinished entries an entry is "blocked by".
const UNFINISHED_BLOCKERS: &str = "SELECT t.number, t.title FROM links l
       JOIN entries t ON t.id = l.target_id
       JOIN statuses st ON st.id = t.status_id
      WHERE l.entry_id = ?1 AND l.kind = 'blocked_by'
        AND t.deleted_at IS NULL AND st.status_group != 'done'
      ORDER BY t.number";

/// The live unfinished children of an entry.
const UNFINISHED_CHILDREN: &str = "SELECT c.number, c.title FROM entries c
       JOIN statuses st ON st.id = c.status_id
      WHERE c.parent_id = ?1 AND c.deleted_at IS NULL AND st.status_group != 'done'
      ORDER BY c.number";

/// The ID and title of each entry `sql` selects for `row`, as `(id, title)`
/// pairs and as the JSON objects a refusal's details list.
fn listed_entries(conn: &Connection, sql: &str, row: i64) -> Result<(Vec<String>, Vec<Value>)> {
    let mut stmt = conn.prepare_cached(sql)?;
    let pairs = stmt
        .query_map([row], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let ids = pairs.iter().map(|(number, _)| entry_id(*number)).collect();
    let listed = pairs
        .into_iter()
        .map(|(number, title)| json!({"id": entry_id(number), "title": title}))
        .collect();
    Ok((ids, listed))
}

/// Refuses a finished entry that is "blocked by" a live entry that isn't
/// finished. A deleted blocker doesn't block.
fn ensure_finished_entry_not_blocked(conn: &Connection, row: i64) -> Result<()> {
    let (blockers, listed) = listed_entries(conn, UNFINISHED_BLOCKERS, row)?;
    if blockers.is_empty() {
        return Ok(());
    }
    let id = canonical_id(conn, row)?;
    let message = match blockers.as_slice() {
        [blocker] => format!(
            "{id} is blocked by {blocker}, which isn't finished; finish {blocker} first, or remove the link with {}",
            advised_span(
                "orcnotes entry unlink {} --blocked-by {} --reason <text>",
                &[&id, &blocker]
            )
        ),
        _ => format!(
            "{id} is blocked by {}, which aren't finished; finish each of them first, or remove each link with {}",
            blockers.join(", "),
            advised_span(
                "orcnotes entry unlink {} --blocked-by <entry> --reason <text>",
                &[&id]
            )
        ),
    };
    Err(Error::new(ErrorCode::EntryBlocked, message)
        .with_details(json!({"entry": id, "blocked_by": listed})))
}

/// Refuses a finished entry with a live child that isn't finished.
fn ensure_finished_entry_children_finished(conn: &Connection, row: i64) -> Result<()> {
    let (children, listed) = listed_entries(conn, UNFINISHED_CHILDREN, row)?;
    if children.is_empty() {
        return Ok(());
    }
    let id = canonical_id(conn, row)?;
    let message = match children.as_slice() {
        [child] => format!(
            "{id} has the unfinished child {child}; finish or drop {child} first, or remove it from {id} with {}",
            advised_span(
                "orcnotes entry unlink {} --part-of {} --reason <text>",
                &[&child, &id]
            )
        ),
        _ => format!(
            "{id} has the unfinished children {}; finish or drop each of them first, or remove each from {id} with {}",
            children.join(", "),
            advised_span(
                "orcnotes entry unlink <child> --part-of {} --reason <text>",
                &[&id]
            )
        ),
    };
    Err(Error::new(ErrorCode::EntryHasUnfinishedChildren, message)
        .with_details(json!({"entry": id, "children": listed})))
}

/// The status of an entry when it is live and finished (in a done-group
/// status), or `None` when it is deleted or unfinished.
pub(crate) fn finished_status(conn: &Connection, row: i64) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT st.name FROM entries e JOIN statuses st ON st.id = e.status_id
              WHERE e.id = ?1 AND e.deleted_at IS NULL AND st.status_group = 'done'",
            [row],
            |r| r.get(0),
        )
        .optional()?)
}

/// Whether an entry is live and unfinished.
pub(crate) fn is_live_unfinished(conn: &Connection, row: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT e.deleted_at IS NULL AND st.status_group != 'done'
           FROM entries e JOIN statuses st ON st.id = e.status_id
          WHERE e.id = ?1",
        [row],
        |r| r.get(0),
    )?)
}

/// The live finished entries among `rows`, read before a change that may
/// reopen them, so [`ensure_reopened_not_under_finished`] checks only the
/// entries the change reopens.
pub(crate) fn finished_rows(conn: &Connection, rows: &[i64]) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT e.id FROM entries e JOIN statuses st ON st.id = e.status_id
          WHERE e.id IN (SELECT value FROM json_each(?1))
            AND e.deleted_at IS NULL AND st.status_group = 'done'
          ORDER BY e.id",
    )?;
    Ok(stmt
        .query_map([serde_json::to_string(rows)?], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

/// The next-step flags, with a leading space, that a move into `status`
/// needs in refusal advice: none into a done-group status, which takes no
/// next step (spec FR-008).
fn next_step_flags_into(status: &workflow::Status) -> String {
    if status.group == StatusGroup::Done {
        String::new()
    } else {
        format!(" {}", next_step::FLAGS)
    }
}

/// `TRANSITION_NOT_ALLOWED` for moving `entry` to `to`, which `allowed`
/// doesn't hold: the statuses it can move to, then the shortest path of
/// the workflow's transitions to `to` as the `entry status` commands to run
/// in order, each with the flags its move needs, and the `workflow
/// transition add` command that makes it one move (agent-friction FR-010).
fn transition_not_allowed(
    workflow: &workflow::Workflow,
    entry: &Entry,
    to: &str,
    allowed: &[String],
    session: &str,
) -> Error {
    let id = &entry.id;
    // A transition out of a finished status reopens, so the one advised
    // requires a reason, as the baseline's reopening transitions do (review
    // round 1 of #223, M2).
    let reopens = workflow
        .statuses
        .iter()
        .any(|status| status.name == entry.status && status.group == StatusGroup::Done);
    let add = command(
        "orcnotes workflow transition add",
        &[Arg::Name(&workflow.name)],
        &format!(
            " {} {}{} {}",
            flag("from", &entry.status),
            flag("to", to),
            if reopens { " --requires-reason" } else { "" },
            flag("session", session)
        ),
    );
    let path = workflow.shortest_path(&entry.status, to);
    let way = match &path {
        Some(path) => {
            let commands: Vec<String> = path
                .windows(2)
                .map(|step| {
                    code_span(&command(
                        "orcnotes entry status",
                        &[Arg::Name(id), Arg::Name(&step[1])],
                        &format!(
                            "{} {}",
                            move_flags(workflow, &step[0], &step[1]),
                            flag("session", session)
                        ),
                    ))
                })
                .collect();
            let through: Vec<String> = path[1..path.len() - 1]
                .iter()
                .map(|status| format!("'{status}'"))
                .collect();
            format!(
                ". The workflow's transitions reach '{to}' through {}: run {}. The workflow is yours to shape: to make it one move from now on, run {}, then this command again",
                through.join(", then "),
                commands.join(", then "),
                code_span(&add)
            )
        }
        None => format!(
            ". No path of the workflow's transitions reaches '{to}' from '{}'. The workflow is yours to shape: to allow this move, run {}, then this command again",
            entry.status,
            code_span(&add)
        ),
    };
    let message = format!(
        "{id} can't move from '{}' to '{to}'; it can move to {}{way}",
        entry.status,
        if allowed.is_empty() {
            "no other status".to_owned()
        } else {
            allowed.join(", ")
        }
    );
    Error::new(ErrorCode::TransitionNotAllowed, message).with_details(json!({
        "entry": id,
        "from": entry.status,
        "to": to,
        "allowed": allowed,
        "path": path,
        "add_transition": add,
    }))
}

/// The flags `entry status` needs to move an entry from `from` to `to`: a
/// reason where the status or transition requires one, a human note into a
/// status that needs the human, and a next step into an unfinished status.
fn move_flags(workflow: &workflow::Workflow, from: &str, to: &str) -> String {
    let Some(status) = workflow.statuses.iter().find(|status| status.name == to) else {
        return String::new();
    };
    let mut flags = String::new();
    if workflow.move_requires_reason(from, to) {
        flags.push_str(" --reason <text>");
    }
    if status.needs_human {
        flags.push_str(" --human-note-file <path>");
    }
    flags.push_str(&next_step_flags_into(status));
    flags
}

/// What to run to reopen a finished entry, into one of its unfinished
/// statuses, which needs a next step.
fn reopen_advice(id: &str) -> String {
    advised_span(
        "orcnotes entry status {+} <status> --reason <text> {+}",
        &[&id, &next_step::FLAGS],
    )
}

/// Refuses a change that left any of `rows` live and unfinished while it is
/// a live child of a live finished entry, or a blocker of one: a finished
/// entry has no unfinished child and no unfinished blocker, so finished work
/// reopens top-down, the finished entry first. `rows` are the entries the
/// change reopened or restored: each was finished or deleted before it, so
/// an older violation can't block an unrelated change. Called after the
/// change and before its versions, so a refusal rolls the change back. A
/// child is refused with `ENTRY_HAS_UNFINISHED_CHILDREN` before a blocker
/// with `ENTRY_BLOCKED`, each naming the finished entry. A finished entry of
/// a deleted session still counts, but it is hidden, so the refusal names
/// its session in the message and `details.deleted_sessions`, and says to
/// restore the session and take the entry over into `acting` first (spec
/// FR-020).
pub(crate) fn ensure_reopened_not_under_finished(
    conn: &Connection,
    rows: &[i64],
    acting: &Session,
) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let rows = serde_json::to_string(rows)?;
    let acting = acting.name.as_str();
    let children = held_by_finished(
        conn,
        "SELECT p.number, p.title, pst.name,
                CASE WHEN ps.deleted_at IS NOT NULL THEN ps.id END,
                c.number, c.title
           FROM entries c
           JOIN statuses cst ON cst.id = c.status_id
           JOIN entries p ON p.id = c.parent_id
           JOIN statuses pst ON pst.id = p.status_id
           JOIN sessions ps ON ps.id = p.session_id
          WHERE c.id IN (SELECT value FROM json_each(?1))
            AND c.deleted_at IS NULL AND cst.status_group != 'done'
            AND p.deleted_at IS NULL AND pst.status_group = 'done'
          ORDER BY p.number, c.number",
        &rows,
    )?;
    if let Some(error) = refuse_held(
        children,
        ErrorCode::EntryHasUnfinishedChildren,
        "children",
        acting,
        |finished, status, deleted, child| {
            let rule = format!(
                "{child} is part of {finished}, which is finished in '{status}', and a finished entry can't have an unfinished child"
            );
            let unlink = advised_span(
                "orcnotes entry unlink {} --part-of {} --reason <text>",
                &[&child, &finished],
            );
            match deleted {
                None => format!(
                    "{rule}; reopen {finished} first with {}, then {child}, or remove {child} from {finished} with {unlink}",
                    reopen_advice(finished)
                ),
                Some(session) => format!(
                    "{rule}; {finished} belongs to the deleted session '{}', so to reopen it first, {}, reopen it with {}, then {child}; or remove {child} from {finished} with {unlink}; if you restored '{}', then ask the user whether to hide it again, and if so run {}",
                    session.name,
                    take_over_advice(session, finished, acting),
                    reopen_advice(finished),
                    session.name,
                    session.delete_command()
                ),
            }
        },
        |held, pairs| {
            format!(
                "this change would reopen {held}, which are children of finished entries ({pairs}), and a finished entry can't have an unfinished child; reopen each finished entry first with {}, or remove each child from it with {}",
                reopen_advice("<entry>"),
                unlink_child()
            )
        },
    ) {
        return Err(error);
    }
    let blockers = held_by_finished(
        conn,
        "SELECT d.number, d.title, dst.name,
                CASE WHEN ds.deleted_at IS NOT NULL THEN ds.id END,
                b.number, b.title
           FROM links l
           JOIN entries b ON b.id = l.target_id
           JOIN statuses bst ON bst.id = b.status_id
           JOIN entries d ON d.id = l.entry_id
           JOIN statuses dst ON dst.id = d.status_id
           JOIN sessions ds ON ds.id = d.session_id
          WHERE l.kind = 'blocked_by' AND b.id IN (SELECT value FROM json_each(?1))
            AND b.deleted_at IS NULL AND bst.status_group != 'done'
            AND d.deleted_at IS NULL AND dst.status_group = 'done'
          ORDER BY d.number, b.number",
        &rows,
    )?;
    match refuse_held(
        blockers,
        ErrorCode::EntryBlocked,
        "blocked_by",
        acting,
        |finished, status, deleted, blocker| {
            let rule = format!(
                "{blocker} blocks {finished}, which is finished in '{status}', and a finished entry can't be blocked by an entry that isn't finished"
            );
            let unlink = advised_span(
                "orcnotes entry unlink {} --blocked-by {} --reason <text>",
                &[&finished, &blocker],
            );
            match deleted {
                None => format!(
                    "{rule}; reopen {finished} first with {}, then {blocker}, or remove the link with {unlink}",
                    reopen_advice(finished)
                ),
                Some(session) => format!(
                    "{rule}; {finished} belongs to the deleted session '{}', so {}, then reopen it first with {} or remove the link with {unlink}, then reopen {blocker}, then ask the user whether to hide '{}' again, and if so run {}",
                    session.name,
                    take_over_advice(session, finished, acting),
                    reopen_advice(finished),
                    session.name,
                    session.delete_command()
                ),
            }
        },
        |held, pairs| {
            format!(
                "this change would reopen {held}, which block finished entries ({pairs}), and a finished entry can't be blocked by an entry that isn't finished; reopen each finished entry first with {}, or remove each link with {}",
                reopen_advice("<entry>"),
                unlink_blocker()
            )
        },
    ) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// A deleted session that holds an entry a refusal names. Its entries are
/// hidden until it is restored, and when another deleted session of the
/// workspace shares its name, `session restore` needs its deletion time to
/// pick it (spec FR-014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeletedSession {
    pub name: String,
    pub deleted_at: String,
    /// Whether another deleted session of the workspace has the same name.
    pub shared: bool,
}

impl DeletedSession {
    /// Loads the deleted session with row ID `id`.
    pub(crate) fn load(conn: &Connection, id: i64) -> Result<Self> {
        Ok(conn.query_row(
            "SELECT s.name, s.deleted_at,
                    (SELECT COUNT(*) FROM sessions o
                      WHERE o.workspace_id = s.workspace_id AND o.name = s.name
                        AND o.deleted_at IS NOT NULL)
               FROM sessions s WHERE s.id = ?1",
            [id],
            |r| {
                Ok(Self {
                    name: r.get(0)?,
                    deleted_at: r.get(1)?,
                    shared: r.get::<_, i64>(2)? > 1,
                })
            },
        )?)
    }

    /// The command that restores it, picking it by its deletion time when
    /// another deleted session shares its name.
    pub(crate) fn restore_command(&self) -> String {
        if self.shared {
            advised_span(
                "orcnotes session restore {} --deleted-at {} --reason <text>",
                &[&self.name, &self.deleted_at],
            )
        } else {
            advised_span("orcnotes session restore {} --reason <text>", &[&self.name])
        }
    }

    /// The command that hides it again once its entry is taken over, so that
    /// following the advice doesn't undo another session's delete. It is
    /// restored closed, so it can be deleted at once.
    pub(crate) fn delete_command(&self) -> String {
        crate::session::delete_advice(&self.name)
    }

    /// Its item in a refusal's `details.deleted_sessions`.
    pub(crate) fn detail(&self) -> Value {
        json!({"session": self.name, "deleted_at": self.deleted_at})
    }
}

/// The deleted session with row ID `id`, if any.
fn deleted_session(conn: &Connection, id: Option<i64>) -> Result<Option<DeletedSession>> {
    id.map(|id| DeletedSession::load(conn, id)).transpose()
}

/// The items of `details.deleted_sessions` for `sessions`, sorted by name
/// and deletion time, each once.
pub(crate) fn deleted_session_details<'a>(
    sessions: impl IntoIterator<Item = &'a DeletedSession>,
) -> Vec<Value> {
    let mut sessions: Vec<&DeletedSession> = sessions.into_iter().collect();
    sessions.sort_by(|a, b| (&a.name, &a.deleted_at).cmp(&(&b.name, &b.deleted_at)));
    sessions.dedup();
    sessions.into_iter().map(DeletedSession::detail).collect()
}

/// What to run to bring back `entry` of the deleted session `session` and
/// take it over into the acting session `acting`: a deleted session's
/// entries are hidden, so no command finds them until it is restored, and a
/// session writes only to its own entries.
fn take_over_advice(session: &DeletedSession, entry: &str, acting: &str) -> String {
    format!(
        "run {}, take {entry} over with {}",
        session.restore_command(),
        advised_span(
            "orcnotes entry move {} --to-session {} --reason <text>",
            &[&entry, &acting]
        )
    )
}

/// What to add to a refusal that lists several entries when some of them
/// belong to deleted sessions, as `(entry, session)` pairs: restore each
/// session, take each entry over into `acting`, then hide each session
/// again. Empty when none does.
fn deleted_sessions_advice(deleted: &[(String, DeletedSession)], acting: &str) -> String {
    if deleted.is_empty() {
        return String::new();
    }
    let listed: Vec<String> = deleted
        .iter()
        .map(|(entry, session)| {
            format!(
                "{entry} in '{}', restored with {}",
                session.name,
                session.restore_command()
            )
        })
        .collect();
    format!(
        "; for each entry of a deleted session ({}), first restore its session and take the entry over with {}, then ask the user whether to hide each session again, and if so run {}",
        listed.join("; "),
        advised_span(
            "orcnotes entry move <entry> --to-session {} --reason <text>",
            &[&acting]
        ),
        code_span(&advised_for_listed(
            "orcnotes session delete <session> {+}",
            &[&crate::session::DELETE_FLAGS],
            "<session>",
            deleted.iter().map(|(_, session)| session.name.as_str())
        ))
    )
}

/// A finished entry's ID, title, status, and its session when that session
/// is deleted, with the reopened entries it holds as `(id, title)` pairs.
type Held = (
    String,
    String,
    String,
    Option<DeletedSession>,
    Vec<(String, String)>,
);

/// The finished entries `sql` selects for the JSON list of rows `rows`, each
/// with the reopened entries it holds; `sql` returns the finished entry's
/// number, title, status, and its session's row ID when that session is
/// deleted (or NULL), then the held entry's number and title, ordered by the
/// finished entry.
fn held_by_finished(conn: &Connection, sql: &str, rows: &str) -> Result<Vec<Held>> {
    let mut stmt = conn.prepare(sql)?;
    let pairs = stmt
        .query_map([rows], |r| {
            Ok((
                entry_id(r.get(0)?),
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<i64>>(3)?,
                entry_id(r.get(4)?),
                r.get::<_, String>(5)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut held: Vec<Held> = Vec::new();
    for (finished, title, status, deleted, id, held_title) in pairs {
        match held.last_mut() {
            Some(last) if last.0 == finished => last.4.push((id, held_title)),
            _ => {
                let deleted = deleted_session(conn, deleted)?;
                held.push((finished, title, status, deleted, vec![(id, held_title)]))
            }
        }
    }
    Ok(held)
}

/// The refusal for `held`, or `None` when it is empty: `single` words one
/// finished entry holding one reopened entry, given the finished entry, its
/// status, its deleted session if any, and the held entry; `several` words
/// any other case, given the held entries' IDs and `e1: e2, e3; e4: e5`, and
/// gets advice added for the finished entries of deleted sessions, which
/// `acting` takes over. The details list each finished entry with what it
/// holds under `key`, and the deleted sessions under `deleted_sessions`.
fn refuse_held(
    held: Vec<Held>,
    code: ErrorCode,
    key: &str,
    acting: &str,
    single: impl Fn(&str, &str, Option<&DeletedSession>, &str) -> String,
    several: impl Fn(&str, &str) -> String,
) -> Option<Error> {
    let listed = |items: &[(String, String)]| -> Vec<Value> {
        items
            .iter()
            .map(|(id, title)| json!({"id": id, "title": title}))
            .collect()
    };
    let deleted: Vec<(String, DeletedSession)> = held
        .iter()
        .filter_map(|(finished, _, _, session, _)| {
            session.clone().map(|session| (finished.clone(), session))
        })
        .collect();
    let deleted_sessions = deleted_session_details(deleted.iter().map(|(_, session)| session));
    match held.as_slice() {
        [] => None,
        [(finished, _, status, session, items)] if items.len() == 1 => Some(
            Error::new(
                code,
                single(finished, status, session.as_ref(), &items[0].0),
            )
            .with_details(json!({
                "entry": finished,
                key: listed(items),
                "deleted_sessions": deleted_sessions,
            })),
        ),
        _ => {
            let mut ids: Vec<&str> = Vec::new();
            let mut parts = Vec::new();
            let mut entries = Vec::new();
            for (finished, title, _, _, items) in &held {
                for (id, _) in items {
                    if !ids.contains(&id.as_str()) {
                        ids.push(id);
                    }
                }
                let names: Vec<&str> = items.iter().map(|(id, _)| id.as_str()).collect();
                parts.push(format!("{finished}: {}", names.join(", ")));
                entries.push(json!({"id": finished, "title": title, key: listed(items)}));
            }
            let message = format!(
                "{}{}",
                several(&ids.join(", "), &parts.join("; ")),
                deleted_sessions_advice(&deleted, acting)
            );
            Some(Error::new(code, message).with_details(json!({
                "entries": entries,
                "deleted_sessions": deleted_sessions,
            })))
        }
    }
}

/// Moves an entry to another status of its workflow, refusing a change that
/// no transition allows. A move that needs a reason, or into an unfinished
/// status, which needs a next step, is refused; see [`set_status_with`].
pub fn set_status(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    status: &str,
) -> Result<Entry> {
    set_status_with(conn, workspace, acting, id, status, ChangeNotes::default())
}

/// [`set_status`] with the notes the change records. A move into a status
/// that requires a reason, or along a transition that does, is refused with
/// `REASON_REQUIRED` unless `notes` carries one (spec FR-024). A move into an
/// unfinished status is refused with `NEXT_STEP_REQUIRED` unless `notes`
/// carries a next step, and one into a done-group status with
/// `INVALID_INPUT` if it does; finishing clears the next step (spec FR-008).
pub fn set_status_with(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    status: &str,
    notes: ChangeNotes<'_>,
) -> Result<Entry> {
    let entry = get_live(conn, workspace, id)?;
    ensure_in_acting_session(conn, &entry, acting)?;
    let workflow = workflow::get(conn, workspace, &entry.workflow)?;
    let target = workflow.status(status)?.clone();
    let retry = |flags: &str| {
        command(
            "orcnotes entry status",
            &[Arg::Name(&entry.id), Arg::Name(&target.name)],
            &format!(
                "{flags}{} {}",
                notes.advice_flags_parking(),
                flag("session", &acting.name)
            ),
        )
    };
    if target.name == entry.status {
        // A change into the status the entry is in moves nothing, so it
        // parks nothing: the advice names the `entry next` that does
        // (review round 1 of #228, M1).
        let next_retry = |flags: &str| {
            command(
                "orcnotes entry next",
                &[Arg::Name(&entry.id)],
                &format!(
                    " {}{flags} --reason <text> {}",
                    next_step::FLAGS,
                    flag("session", &acting.name)
                ),
            )
        };
        let given = notes.park_given();
        let park = crate::park::resolve(conn, workspace, &entry, given, next_retry)?;
        let park_current = park.is_current(&entry);
        if given.parks()
            && given.replaying
            && !notes_leave_as_is(conn, &entry, notes, park_current)?
        {
            // Replayed after another machine's write moved the entry into
            // this status, the writer's move still gives its park and next
            // step, so they apply as the move would have, a park on the
            // same trigger with a new step and reason too (review rounds 2
            // and 3 of #228, M2 and L7).
            let wrote_next_step = notes.write_next_step(conn, entry.row)?;
            crate::human_step::ensure_placed(
                conn,
                entry.row,
                notes.next_step,
                Some(&entry.status),
            )?;
            crate::park::write(conn, &entry, &park)?;
            write_human_note(conn, entry.row, notes.human_note)?;
            ensure_human_note_written(conn, entry.row, notes.human_note.is_some())?;
            version::write_entry_version(
                conn,
                entry.row,
                acting.id,
                notes.version_note_reopening(false, wrote_next_step),
            )?;
            return load(conn, entry.row);
        }
        if given.parks() && !park_current {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{} is already in '{}', so this change moves nothing and can't park it; to park it, run {}",
                    entry.id,
                    entry.status,
                    code_span(&next_retry(&given.advice_flags()))
                ),
            )
            .with_details(json!({"entry": entry.id, "status": entry.status})));
        }
        if notes_leave_as_is(conn, &entry, notes, park_current)? {
            next_step::ensure_current(conn, &[entry.row])?;
            let reason = notes.reason.map(Reason::as_str);
            if let Some(checked) = check_if_overdue(conn, workspace, acting, &entry, reason)? {
                return Ok(checked);
            }
            return Err(Error::new(
                ErrorCode::NoChange,
                format!(
                    "{} is already in '{}' with what this change gives; nothing changed",
                    entry.id, entry.status
                ),
            )
            .with_details(json!({"entry": entry.id, "status": entry.status}))
            .as_repeat());
        }
        if let Some(wake) = &entry.wake_on
            && !notes.park.parks()
            && notes_leave_as_is(conn, &entry, notes, true)?
        {
            return Err(only_clears_trigger(&entry, wake));
        }
        if let Some(parked) = entry.revisit_at.as_deref()
            && !notes.park.parks()
            && notes_leave_as_is(conn, &entry, notes, true)?
        {
            // The advice to keep the revisit time holds only while it is
            // ahead: a passed one is refused as `--revisit`.
            let advice = if crate::revisit::is_parked(Some(parked)) {
                format!(
                    "To keep the revisit time, so the change repeats exactly, give `--revisit {parked}`; park an entry with `--revisit` on the `entry status` or `entry next` that gives its step, never a separate `entry touch` after it, so a re-run batch repeats each step"
                )
            } else {
                format!(
                    "That time has passed: run {}, which clears it, or add a later `--revisit <when> --reason <text>` to that command to park it again",
                    advised_span(
                        "orcnotes entry next {} --next-step <text> --next-by <owner>",
                        &[&entry.id]
                    )
                )
            };
            return Err(Error::new(
                ErrorCode::NoChange,
                format!(
                    "{} is already in '{}', and this change would only clear its revisit time, {parked}; nothing changed. {advice}",
                    entry.id, entry.status
                ),
            )
            .with_details(json!({
                "entry": entry.id,
                "status": entry.status,
                "revisit_at": parked,
            })));
        }
        let advice = if notes.human_note.is_some() {
            format!(
                "; to rewrite its human note, run {}",
                advised_span(
                    "orcnotes entry human-note set {} --text <text>",
                    &[&entry.id]
                )
            )
        } else {
            String::new()
        };
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "{} is already in '{}'; nothing changed{advice}",
                entry.id, entry.status
            ),
        )
        .with_details(json!({"entry": entry.id, "status": entry.status})));
    }
    let allowed = workflow.allowed_from(&entry.status);
    if !allowed.contains(&target.name) {
        return Err(transition_not_allowed(
            &workflow,
            &entry,
            &target.name,
            &allowed,
            &acting.name,
        ));
    }
    if notes.reason.is_none() && workflow.move_requires_reason(&entry.status, &target.name) {
        let by_status = target.requires_reason;
        return Err(Error::new(
            ErrorCode::ReasonRequired,
            format!(
                "moving {id} from '{}' to '{}' needs a reason, because {}; run {}",
                entry.status,
                target.name,
                if by_status {
                    format!("the status '{}' requires one", target.name)
                } else {
                    "the transition requires one".to_owned()
                },
                advised_span(
                    "orcnotes entry status {} {} --reason <text> {+}",
                    &[&id, &target.name, &next_step_flags_into(&target)]
                )
            ),
        )
        .with_details(json!({
            "entry": id,
            "from": entry.status,
            "to": target.name,
        })));
    }
    next_step::check_for_target(
        next_step::Changing {
            id: Some(&entry.id),
            title: &entry.title,
            session: &entry.session,
        },
        &target.name,
        target.group == StatusGroup::Done,
        notes.next_step,
        || {
            advised(
                "orcnotes entry status {} {} {+} --session {}",
                &[&entry.id, &target.name, &notes.advice_flags(), &acting.name],
            )
        },
    )?;
    conn.execute(
        "UPDATE entries SET status_id = ?2 WHERE id = ?1",
        params![entry.row, target.id],
    )?;
    let wrote_next_step = notes.write_next_step(conn, entry.row)?;
    crate::human_step::ensure_placed(conn, entry.row, notes.next_step, Some(&entry.status))?;
    let park = notes.park_given();
    if park.parks() && target.group == StatusGroup::Done {
        return Err(crate::revisit::refuse_on_done(
            &entry.id,
            &target.name,
            park,
        ));
    }
    if park.parks() {
        let resolved = crate::park::resolve(conn, workspace, &entry, park, retry)?;
        crate::park::write(conn, &entry, &resolved)?;
    } else {
        crate::park::clear(conn, entry.row)?;
    }
    write_human_note(conn, entry.row, notes.human_note)?;
    ensure_human_note_written(conn, entry.row, notes.human_note.is_some())?;
    ensure_finish_checks(conn, entry.row)?;
    if entry.status_group == StatusGroup::Done {
        ensure_reopened_not_under_finished(conn, &[entry.row], acting)?;
    }
    let reopened = entry.status_group == StatusGroup::Done && target.group != StatusGroup::Done;
    version::write_entry_version(
        conn,
        entry.row,
        acting.id,
        notes.version_note_reopening(reopened, wrote_next_step),
    )?;
    load(conn, entry.row)
}

/// Reopens a finished, live entry of the acting session: moves it along a
/// transition its workflow has from its done-group status to the first
/// status, in the workflow's order, that is outside the done group and that
/// such a transition reaches, as one version with `notes`' reason, which is
/// required, and its next step (retro-findings FR-020 to FR-025). Every
/// check of `entry status` runs, the human's step and human note included,
/// and the version names `reopened`. An unfinished entry is refused with
/// `NO_CHANGE`, a deleted one with `ENTRY_DELETED`, and a workflow with no
/// such transition with `REOPEN_NOT_ALLOWED`, giving the command that adds
/// one.
pub fn reopen(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    notes: ChangeNotes<'_>,
) -> Result<Entry> {
    let entry = get_live(conn, workspace, id)?;
    ensure_in_acting_session(conn, &entry, acting)?;
    if entry.status_group != StatusGroup::Done {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "{} is unfinished in '{}', so there's nothing to reopen; nothing changed",
                entry.id, entry.status
            ),
        )
        .with_details(json!({"entry": entry.id, "status": entry.status})));
    }
    let workflow = workflow::get(conn, workspace, &entry.workflow)?;
    let allowed = workflow.allowed_from(&entry.status);
    let target = workflow
        .statuses
        .iter()
        .find(|status| status.group != StatusGroup::Done && allowed.contains(&status.name))
        .map(|status| status.name.clone());
    let Some(target) = target else {
        let first = workflow
            .statuses
            .iter()
            .find(|status| status.group != StatusGroup::Done)
            .map(|status| status.name.clone());
        let baseline = crate::baseline::WORKFLOWS
            .iter()
            .any(|baseline| baseline.name == workflow.name);
        let diverged = if baseline {
            format!(
                "; '{}' differs from the baseline workflow of that name, so the 0.4.0 migration didn't add the baseline's reopen transitions to it",
                workflow.name
            )
        } else {
            String::new()
        };
        let advice = match &first {
            Some(first) => format!(
                "add one with {}, then run {} again",
                advised_span(
                    "orcnotes workflow transition add {} --from {} --to {} --requires-reason --session {}",
                    &[&workflow.name, &entry.status, &first, &acting.name]
                ),
                advised_span(
                    "orcnotes entry reopen {} --reason <text> {+} --session {}",
                    &[&entry.id, &next_step::FLAGS, &acting.name]
                )
            ),
            None => format!(
                "the workflow '{}' has no status outside the done group; add one with {} and a transition into it",
                workflow.name,
                advised_span(
                    "orcnotes workflow status add {} <status> --group todo --session {}",
                    &[&workflow.name, &acting.name]
                )
            ),
        };
        return Err(Error::new(
            ErrorCode::ReopenNotAllowed,
            format!(
                "no transition of '{}' leads from '{}' to a status outside the done group, so {} can't reopen{diverged}; {advice}",
                workflow.name, entry.status, entry.id
            ),
        )
        .with_details(json!({
            "entry": entry.id,
            "workflow": workflow.name,
            "status": entry.status,
            "first_unfinished": first,
        })));
    };
    set_status_with(conn, workspace, acting, id, &target, notes)
}

/// Moves an entry to another workflow, in the status named, which must not
/// be in the done group (spec FR-021). A move within the entry's own
/// workflow is refused with `INVALID_INPUT`, since `entry status` moves it
/// there along the workflow's transitions. Reopening a finished entry, or
/// landing in a status that requires a reason, is refused without one, and
/// every move without a next step; see [`set_workflow_with`].
pub fn set_workflow(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    workflow: &str,
    status: &str,
) -> Result<Entry> {
    set_workflow_with(
        conn,
        workspace,
        acting,
        id,
        workflow,
        status,
        ChangeNotes::default(),
    )
}

/// [`set_workflow`] with the notes the change records. Moving a finished
/// entry reopens it, and landing in a status that requires a reason needs
/// one: each is refused with `REASON_REQUIRED` unless `notes` carries a
/// reason (spec FR-021, FR-024). Both are refused before the change, as is
/// a move whose `notes` carry no next step, with `NEXT_STEP_REQUIRED` (spec
/// FR-008).
pub fn set_workflow_with(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    workflow: &str,
    status: &str,
    notes: ChangeNotes<'_>,
) -> Result<Entry> {
    let entry = get_live(conn, workspace, id)?;
    ensure_in_acting_session(conn, &entry, acting)?;
    let target = workflow::get(conn, workspace, workflow)?;
    let target_status = target.status(status)?;
    if target.name == entry.workflow && target_status.name == entry.status {
        // A move between workflows clears the revisit time, so only an
        // entry with none is left exactly as it is.
        let repeat = entry.revisit_at.is_none()
            && entry.wake_on.is_none()
            && notes_leave_as_is(conn, &entry, notes, true)?;
        if repeat {
            next_step::ensure_current(conn, &[entry.row])?;
            let reason = notes.reason.map(Reason::as_str);
            if let Some(checked) = check_if_overdue(conn, workspace, acting, &entry, reason)? {
                return Ok(checked);
            }
        }
        let error = Error::new(
            ErrorCode::NoChange,
            format!(
                "{} is already in '{}' of '{}'; nothing changed",
                entry.id, entry.status, entry.workflow
            ),
        )
        .with_details(json!({
            "entry": entry.id,
            "workflow": entry.workflow,
            "status": entry.status,
        }));
        return Err(if repeat { error.as_repeat() } else { error });
    }
    if target.name == entry.workflow {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{id} is already in the workflow '{}', and {} moves an entry only to another workflow; to move it within '{}', run {}, which follows the workflow's transitions",
                entry.workflow,
                advised_span("orcnotes entry workflow", &[]),
                entry.workflow,
                advised_span(
                    "orcnotes entry status {} {} {+}",
                    &[&id, &target_status.name, &next_step_flags_into(target_status)],
                ),
            ),
        )
        .with_details(json!({
            "entry": id,
            "workflow": entry.workflow,
            "status": target_status.name,
        })));
    }
    refuse_done_target(&target, target_status, |unfinished| {
        format!(
            "move {} into one of its unfinished statuses ({unfinished}), then run {}",
            entry.id,
            advised_span(
                "orcnotes entry status {} {}",
                &[&entry.id, &target_status.name]
            )
        )
    })?;
    if notes.reason.is_none() && entry.status_group == StatusGroup::Done {
        return Err(Error::new(
            ErrorCode::ReasonRequired,
            format!(
                "{id} is finished in '{}', and moving it to another workflow reopens it, which needs a reason; run {}",
                entry.status,
                advised_span(
                    "orcnotes entry workflow {} {} --status {} --reason <text> {+}",
                    &[&id, &target.name, &target_status.name, &next_step::FLAGS],
                ),
            ),
        )
        .with_details(json!({
            "entry": id,
            "from": {"workflow": entry.workflow, "status": entry.status},
            "to": {"workflow": target.name, "status": target_status.name},
        })));
    }
    if notes.reason.is_none() && target_status.requires_reason {
        return Err(Error::new(
            ErrorCode::ReasonRequired,
            format!(
                "moving {id} into '{}' of '{}' needs a reason, because the status '{}' requires one; run {}",
                target_status.name,
                target.name,
                target_status.name,
                advised_span(
                    "orcnotes entry workflow {} {} --status {} --reason <text> {+}",
                    &[&id, &target.name, &target_status.name, &next_step::FLAGS],
                ),
            ),
        )
        .with_details(json!({
            "entry": id,
            "from": {"workflow": entry.workflow, "status": entry.status},
            "to": {"workflow": target.name, "status": target_status.name},
        })));
    }
    next_step::check_for_target(
        next_step::Changing {
            id: Some(&entry.id),
            title: &entry.title,
            session: &entry.session,
        },
        &target_status.name,
        false,
        notes.next_step,
        || {
            advised(
                "orcnotes entry workflow {} {} --status {} {+} --session {}",
                &[
                    &entry.id,
                    &target.name,
                    &target_status.name,
                    &notes.advice_flags(),
                    &acting.name,
                ],
            )
        },
    )?;
    conn.execute(
        "UPDATE entries SET workflow_id = ?2, status_id = ?3 WHERE id = ?1",
        params![entry.row, target.id, target_status.id],
    )?;
    let wrote_next_step = notes.write_next_step(conn, entry.row)?;
    crate::human_step::ensure_placed(conn, entry.row, notes.next_step, None)?;
    crate::park::clear(conn, entry.row)?;
    write_human_note(conn, entry.row, notes.human_note)?;
    ensure_human_note_written(conn, entry.row, notes.human_note.is_some())?;
    ensure_finish_checks(conn, entry.row)?;
    if entry.status_group == StatusGroup::Done {
        ensure_reopened_not_under_finished(conn, &[entry.row], acting)?;
    }
    version::write_entry_version(
        conn,
        entry.row,
        acting.id,
        notes.version_note_reopening(entry.status_group == StatusGroup::Done, wrote_next_step),
    )?;
    load(conn, entry.row)
}

/// One version in an entry's history.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VersionInfo {
    pub version: i64,
    pub written_at: String,
    /// The machine that wrote it, by name, or `None` for a version written
    /// before the machine connected (sync-service FR-019).
    pub written_on: Option<String>,
    /// Whether its number is settled: always `true`, since a write is final
    /// once it's made (ADR 0031).
    #[serde(rename = "final")]
    pub is_final: bool,
    pub session: String,
    pub changed: Vec<String>,
    /// Why the version was written, or `None` when no reason was recorded.
    pub reason: Option<String>,
    /// Whether the entry had a human note at this version.
    pub has_human_note: bool,
    /// Whether the agent kept the human note unchanged in this version
    /// (`entry edit --append --human-note-unchanged`, agent-friction
    /// FR-022); false for every version from before schema 14.
    pub human_note_unchanged: bool,
    /// The entry as this version left it, for text output only: `--json`
    /// leaves it out so the output contract stays as it was.
    #[serde(skip_serializing)]
    pub snapshot: Snapshot,
}

/// One version of an entry, with its whole snapshot.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VersionDetail {
    pub entry: String,
    pub version: i64,
    pub written_at: String,
    /// The machine that wrote it, by name, or `None` for a version written
    /// before the machine connected (sync-service FR-019).
    pub written_on: Option<String>,
    /// Whether its number is settled: always `true`, since a write is final
    /// once it's made (ADR 0031).
    #[serde(rename = "final")]
    pub is_final: bool,
    pub session: String,
    pub changed: Vec<String>,
    /// Why the version was written, or `None` when no reason was recorded.
    pub reason: Option<String>,
    /// Whether the entry had a human note at this version.
    pub has_human_note: bool,
    /// Whether the agent kept the human note unchanged in this version
    /// (agent-friction FR-022).
    pub human_note_unchanged: bool,
    pub snapshot: Snapshot,
}

/// The name of the machine that wrote `v`, the version row in the query:
/// as the machines this one knows name it, or, for this machine, which may
/// not be among them, as the sync service last named it.
const WRITTEN_ON: &str = "COALESCE(
       (SELECT m.name FROM machines m WHERE m.gid = v.written_on ORDER BY m.id DESC LIMIT 1),
       (SELECT b.value FROM sync_state a, sync_state b
         WHERE a.key = 'this_machine' AND a.value = v.written_on
           AND b.key = 'this_machine_name'))";

fn version_rows(conn: &Connection, row: i64, only: Option<i64>) -> Result<Vec<VersionInfo>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT v.version, v.written_at, s.name, v.changed, v.snapshot, v.reason,
                v.human_note IS NOT NULL,
                {WRITTEN_ON},
                v.human_note_unchanged
           FROM entry_versions v
           JOIN sessions s ON s.id = v.session_id
          WHERE v.entry_id = ?1 AND (?2 IS NULL OR v.version = ?2) ORDER BY v.version"
    ))?;
    let rows = stmt.query_map(params![row, only], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, Option<String>>(5)?,
            r.get::<_, bool>(6)?,
            r.get::<_, Option<String>>(7)?,
            r.get::<_, bool>(8)?,
        ))
    })?;
    let mut versions = Vec::new();
    for item in rows {
        let (
            version,
            written_at,
            session,
            changed,
            snapshot,
            reason,
            has_human_note,
            written_on,
            human_note_unchanged,
        ) = item?;
        versions.push(VersionInfo {
            version,
            written_at,
            written_on,
            is_final: true,
            session,
            changed: serde_json::from_str(&changed)?,
            reason,
            has_human_note,
            human_note_unchanged,
            snapshot: serde_json::from_str(&snapshot)?,
        });
    }
    Ok(versions)
}

/// Lists every version of an entry, oldest first.
pub fn history(conn: &Connection, workspace: &Workspace, id: &str) -> Result<Vec<VersionInfo>> {
    let row = find_row(conn, workspace, id)?;
    version_rows(conn, row, None)
}

/// Reads one version of an entry.
pub fn show_version(
    conn: &Connection,
    workspace: &Workspace,
    id: &str,
    version: i64,
) -> Result<VersionDetail> {
    let row = find_row(conn, workspace, id)?;
    let info = version_rows(conn, row, Some(version))?
        .into_iter()
        .next()
        .ok_or_else(|| {
            Error::new(
                ErrorCode::VersionNotFound,
                format!("{id} has no version {version}"),
            )
        })?;
    Ok(VersionDetail {
        entry: canonical_id(conn, row)?,
        version: info.version,
        written_at: info.written_at,
        written_on: info.written_on,
        is_final: info.is_final,
        session: info.session,
        changed: info.changed,
        reason: info.reason,
        has_human_note: info.has_human_note,
        human_note_unchanged: info.human_note_unchanged,
        snapshot: info.snapshot,
    })
}

/// The reason one version was written, or `None` when none was recorded.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VersionReason {
    pub version: i64,
    pub reason: Option<String>,
}

fn canonical_id(conn: &Connection, row: i64) -> Result<String> {
    Ok(entry_id(conn.query_row(
        "SELECT number FROM entries WHERE id = ?1",
        [row],
        |r| r.get(0),
    )?))
}

/// One field that differs between two versions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FieldChange {
    pub field: String,
    pub before: Value,
    pub after: Value,
}

/// A comparison of two versions of an entry.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Diff {
    pub entry: String,
    pub from: i64,
    pub to: i64,
    /// Every changed field except the body.
    pub fields: Vec<FieldChange>,
    /// A unified line diff of the body, or `None` when it didn't change.
    pub body_diff: Option<String>,
    /// The reason for each version after the older one, up to the newer one.
    pub reasons: Vec<VersionReason>,
    /// Whether the entry had a human note at the `to` version.
    pub has_human_note: bool,
    /// Whether the human note differs between the two versions; its text
    /// never shows here.
    pub human_note_changed: bool,
}

/// Compares two versions of an entry; `to` defaults to the latest.
pub fn diff(
    conn: &Connection,
    workspace: &Workspace,
    id: &str,
    from: i64,
    to: Option<i64>,
) -> Result<Diff> {
    let row = find_row(conn, workspace, id)?;
    let latest: i64 = conn.query_row("SELECT version FROM entries WHERE id = ?1", [row], |r| {
        r.get(0)
    })?;
    let to = to.unwrap_or(latest);
    let before = show_version(conn, workspace, id, from)?.snapshot;
    let after = show_version(conn, workspace, id, to)?.snapshot;
    let fields = after
        .changed_from(&before)
        .into_iter()
        .filter(|field| field != "body")
        .map(|field| FieldChange {
            before: before.field(&field),
            after: after.field(&field),
            field,
        })
        .collect();
    let body_diff = (before.body != after.body).then(|| {
        similar::TextDiff::from_lines(&before.body, &after.body)
            .unified_diff()
            .header(&format!("version {from}"), &format!("version {to}"))
            .to_string()
    });
    let reasons = {
        let mut stmt = conn.prepare(
            "SELECT version, reason FROM entry_versions
              WHERE entry_id = ?1 AND version > ?2 AND version <= ?3 ORDER BY version",
        )?;
        stmt.query_map(params![row, from.min(to), from.max(to)], |r| {
            Ok(VersionReason {
                version: r.get(0)?,
                reason: r.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    let note_at = |version: i64| -> Result<Option<String>> {
        Ok(conn.query_row(
            "SELECT human_note FROM entry_versions WHERE entry_id = ?1 AND version = ?2",
            params![row, version],
            |r| r.get(0),
        )?)
    };
    let (note_before, note_after) = (note_at(from)?, note_at(to)?);
    Ok(Diff {
        entry: canonical_id(conn, row)?,
        from,
        to,
        fields,
        body_diff,
        reasons,
        has_human_note: note_after.is_some(),
        human_note_changed: note_before != note_after,
    })
}

/// Filters for an entry list (spec FR-019).
#[derive(Debug, Clone, Default)]
pub struct ListFilter {
    pub session: Option<String>,
    pub workflow: Option<String>,
    pub status: Option<String>,
    pub group: Option<StatusGroup>,
    pub needs_human: bool,
    pub parent: Option<String>,
    pub text: Option<String>,
    /// Include done entries.
    pub all: bool,
    /// List only deleted entries.
    pub deleted: bool,
    /// List only entries that finished at least this long ago.
    pub finished_for: Option<StalenessRule>,
}

impl ListFilter {
    /// Whether the filter names finished entries itself, so the list
    /// doesn't leave them out.
    fn takes_finished(&self) -> bool {
        self.deleted
            || self.all
            || self.group.is_some()
            || self.status.is_some()
            || self.finished_for.is_some()
    }
}

/// The query that [`summary_from_row`] reads, with each entry's drift in
/// the same query, so a list costs no query per entry (spec NFR-001).
pub(crate) static SUMMARY_SELECT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "SELECT e.number, e.title, w.name, st.name, st.status_group, st.needs_human, s.name,
        p.number, e.deleted_at IS NOT NULL, e.version, e.updated_at, e.human_note IS NOT NULL,
        e.next_step, e.next_by, e.next_step_changed_at, {},
        (SELECT COUNT(*) FROM entry_checklist_items c WHERE c.entry_id = e.id),
        (SELECT COUNT(*) FROM entry_checklist_items c WHERE c.entry_id = e.id AND c.state = 'open'),
        (SELECT COUNT(*) FROM entry_checklist_items c WHERE c.entry_id = e.id AND c.state = 'ticked'),
        (SELECT COUNT(*) FROM entry_checklist_items c WHERE c.entry_id = e.id AND c.state = 'waived'),
        e.revisit_at, s.name, s.harness,
        (SELECT m.gid FROM machines m WHERE m.id = s.machine_id),
        (SELECT m.name FROM machines m WHERE m.id = s.machine_id),
        (SELECT k.number FROM entries k WHERE k.id = e.wake_on_id),
        (SELECT k.title FROM entries k WHERE k.id = e.wake_on_id),
        {}, e.park_reason, e.deadline_at,
        CASE WHEN st.status_group = 'done' AND e.deadline_at IS NOT NULL THEN {} END,
        (SELECT wk.deadline_warning_secs FROM workspaces wk WHERE wk.id = e.workspace_id)
   {SUMMARY_FROM}",
        *drift::COLUMNS,
        crate::park::WAKE_ENDED_AT_SQL,
        crate::deadline::FINISHED_AT_SQL
    )
});

/// The tables [`SUMMARY_SELECT`] reads, which a count of the same entries
/// joins too.
const SUMMARY_FROM: &str = "FROM entries e
   JOIN workflows w ON w.id = e.workflow_id
   JOIN statuses st ON st.id = e.status_id
   JOIN sessions s ON s.id = e.session_id
   LEFT JOIN entries p ON p.id = e.parent_id";

/// An owner from four columns starting at `at`: the session's name and
/// harness, and its machine's global ID and name.
pub(crate) fn owner_from(row: &Row<'_>, at: usize) -> rusqlite::Result<Owner> {
    let id: Option<String> = row.get(at + 2)?;
    let name: Option<String> = row.get(at + 3)?;
    Ok(Owner {
        session: row.get(at)?,
        harness: row.get(at + 1)?,
        machine: id
            .zip(name)
            .map(|(id, name)| crate::machine::MachineRef { id, name }),
    })
}

pub(crate) fn summary_from_row(row: &Row<'_>) -> rusqlite::Result<EntrySummary> {
    let group: String = row.get(4)?;
    let status_group = group.parse().unwrap_or(StatusGroup::Todo);
    let drift = Drift::new(row.get(15)?, row.get(16)?);
    let deleted: bool = row.get(8)?;
    let wake_ended_at: Option<String> = row.get(28)?;
    let wake_on = match row.get::<_, Option<i64>>(26)? {
        Some(number) => Some(crate::park::WakeOn {
            entry: entry_id(number),
            title: row.get(27)?,
            finished: wake_ended_at.is_some(),
        }),
        None => None,
    };
    let revisit_at: Option<String> = row.get(21)?;
    let deadline_at: Option<String> = row.get(30)?;
    let finished_at: Option<String> = row.get(31)?;
    let warning = row
        .get::<_, Option<i64>>(32)?
        .unwrap_or_else(|| crate::workspace::Threshold::DeadlineWarning.default_value());
    let park = crate::park::ParkTimes {
        revisit_at: revisit_at.clone(),
        wake_on: wake_on.is_some(),
        wake_ended_at,
    };
    Ok(EntrySummary {
        id: entry_id(row.get(0)?),
        title: row.get(1)?,
        workflow: row.get(2)?,
        status: row.get(3)?,
        status_group,
        needs_human: row.get(5)?,
        session: row.get(6)?,
        parent: row.get::<_, Option<i64>>(7)?.map(entry_id),
        deleted,
        has_human_note: row.get(11)?,
        next_step: row.get(12)?,
        next_by: row
            .get::<_, Option<String>>(13)?
            .and_then(|by| by.parse().ok()),
        next_step_changed_at: row.get(14)?,
        drifting: drift.is_drifting(),
        checklist: (row.get::<_, i64>(17)? > 0).then_some(crate::checklist::ChecklistCounts {
            open: row.get(18)?,
            ticked: row.get(19)?,
            waived: row.get(20)?,
        }),
        parked: !deleted && status_group != StatusGroup::Done && park.is_parked(),
        revisit_at,
        wake_on,
        park_reason: row.get(29)?,
        deadline_state: deadline_at.as_deref().map(|at| {
            crate::deadline::DeadlineState::of(at, finished_at.as_deref(), warning, &clock::now())
        }),
        deadline_at,
        owner: owner_from(row, 22)?,
        drift_count: drift.count,
        version: row.get(9)?,
        updated_at: row.get(10)?,
        matched_in: None,
    })
}

/// Refuses a filter value that names nothing: a session that isn't found
/// (`SESSION_NOT_FOUND`), a workflow (`WORKFLOW_NOT_FOUND`), a status of the
/// filter's workflow, or of any workflow without one (`STATUS_NOT_FOUND`),
/// and a parent entry (`ENTRY_NOT_FOUND`) (spec FR-031).
pub fn validate_filter(
    conn: &Connection,
    workspace: &Workspace,
    filter: &ListFilter,
) -> Result<()> {
    crate::session::filter_row(conn, workspace, filter.session.as_deref())?;
    match (&filter.workflow, &filter.status) {
        (Some(name), status) => {
            let found = workflow::get(conn, workspace, name)?;
            if let Some(status) = status {
                found.status(status)?;
            }
        }
        (None, Some(status)) => workflow::ensure_status_exists(conn, workspace, status)?,
        (None, None) => {}
    }
    if let Some(parent) = &filter.parent {
        find_row(conn, workspace, parent)?;
    }
    Ok(())
}

/// Lists entries, most recently changed first: unfinished ones by default.
/// Every filter value must name something that exists; see
/// [`validate_filter`]. With text, each entry says where it matched.
pub fn list(
    conn: &Connection,
    workspace: &Workspace,
    filter: &ListFilter,
) -> Result<Vec<EntrySummary>> {
    validate_filter(conn, workspace, filter)?;
    let finished = if filter.takes_finished() {
        Finished::Kept
    } else {
        Finished::Left
    };
    let (conditions, args) = list_conditions(conn, workspace, filter, finished)?;
    let sql = format!(
        "{} {conditions} ORDER BY (SELECT MAX(v.id) FROM entry_versions v WHERE v.entry_id = e.id) DESC",
        *SUMMARY_SELECT
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(args), summary_from_row)?;
    let mut entries: Vec<EntrySummary> = rows.collect::<rusqlite::Result<_>>()?;
    if let Some(text) = &filter.text {
        let mut places = text_places(conn, workspace, text, &entries)?;
        for entry in &mut entries {
            entry.matched_in = Some(places.remove(&entry.id).unwrap_or_default());
        }
    }
    Ok(entries)
}

/// How many finished entries match a text filter that leaves them out, as
/// one without `--all` does: `None` without text or with `--all`, and 0 when
/// the filter lists finished entries anyway, by its status, group, deleted
/// entries, or how long ago they finished (agent-friction FR-016).
pub fn finished_matches(
    conn: &Connection,
    workspace: &Workspace,
    filter: &ListFilter,
) -> Result<Option<i64>> {
    if filter.text.is_none() || filter.all {
        return Ok(None);
    }
    if filter.takes_finished() {
        return Ok(Some(0));
    }
    validate_filter(conn, workspace, filter)?;
    let (conditions, args) = list_conditions(conn, workspace, filter, Finished::Only)?;
    let count = conn.query_row(
        &format!("SELECT COUNT(*) {SUMMARY_FROM} {conditions}"),
        params_from_iter(args),
        |row| row.get(0),
    )?;
    Ok(Some(count))
}

/// Which finished entries a list's conditions take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Finished {
    /// Those the other conditions take.
    Kept,
    /// None.
    Left,
    /// Only those.
    Only,
}

/// The `WHERE` clause of an entry list and its arguments.
fn list_conditions(
    conn: &Connection,
    workspace: &Workspace,
    filter: &ListFilter,
    finished: Finished,
) -> Result<(String, Vec<SqlValue>)> {
    let mut sql = "WHERE e.workspace_id = ? AND s.deleted_at IS NULL".to_owned();
    let mut args: Vec<SqlValue> = vec![workspace.id.into()];
    if filter.deleted {
        sql.push_str(concat!(
            " AND e.deleted_at IS NOT NULL AND NOT ",
            entry_removed!()
        ));
    } else {
        sql.push_str(" AND e.deleted_at IS NULL");
    }
    match finished {
        Finished::Kept => {}
        Finished::Left => sql.push_str(" AND st.status_group != 'done'"),
        Finished::Only => sql.push_str(" AND st.status_group = 'done'"),
    }
    if let Some(session) = crate::session::filter_row(conn, workspace, filter.session.as_deref())? {
        sql.push_str(" AND s.id = ?");
        args.push(session.into());
    }
    if let Some(workflow) = &filter.workflow {
        sql.push_str(" AND w.name = ?");
        args.push(workflow.clone().into());
    }
    if let Some(status) = &filter.status {
        sql.push_str(" AND st.name = ?");
        args.push(status.clone().into());
    }
    if let Some(group) = filter.group {
        sql.push_str(" AND st.status_group = ?");
        args.push(group.as_str().to_owned().into());
    }
    if filter.needs_human {
        sql.push_str(" AND st.needs_human = 1");
    }
    if let Some(ago) = filter.finished_for {
        sql.push_str(&format!(
            " AND st.status_group = 'done' AND {} <= ?",
            crate::deadline::FINISHED_AT_SQL
        ));
        let latest = clock::ago(time::Duration::seconds(ago.secs())).ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "--finished-for '{ago}' reaches back before any date; use a shorter duration, such as 7d",
                ),
            )
        })?;
        args.push(latest.into());
    }
    if let Some(parent) = &filter.parent {
        sql.push_str(" AND p.number = ?");
        args.push(parse_id(parent)?.into());
    }
    if let Some(text) = &filter.text {
        let search = TextSearch::new(text);
        let places = search.places(&mut args);
        sql.push_str(&format!(" AND ({})", places.join(" OR ")));
    }
    Ok((sql, args))
}

/// Where a `--text` search looks, in the order `matched_in` names them: an
/// entry's title, body, next step, checklist items, and the log lines naming
/// it. A human note is never searched (agent-friction FR-013, FR-015).
pub const TEXT_PLACES: [&str; 5] = ["title", "body", "next step", "checklist", "log"];

/// A `--text` search: the text as a substring, ignoring case as `LIKE`
/// does, and, for `#<n>`, also `<n>` standing as a whole number, with no
/// digit either side (agent-friction FR-014).
struct TextSearch {
    pattern: String,
    number: Option<String>,
}

impl TextSearch {
    fn new(text: &str) -> TextSearch {
        let pattern = format!(
            "%{}%",
            text.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let number = text
            .strip_prefix('#')
            .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .map(|digits| format!("*[^0-9]{digits}[^0-9]*"));
        TextSearch { pattern, number }
    }

    /// The condition that `column` matches, pushing its arguments.
    fn matches(&self, column: &str, args: &mut Vec<SqlValue>) -> String {
        args.push(self.pattern.clone().into());
        match &self.number {
            // A space each side lets a number at the start or end stand
            // alone as one inside does.
            Some(glob) => {
                args.push(glob.clone().into());
                format!("({column} LIKE ? ESCAPE '\\' OR (' ' || {column} || ' ') GLOB ?)")
            }
            None => format!("{column} LIKE ? ESCAPE '\\'"),
        }
    }

    /// One condition for each of [`TEXT_PLACES`], in its order, pushing
    /// their arguments in the same order.
    fn places(&self, args: &mut Vec<SqlValue>) -> [String; 5] {
        [
            self.matches("e.title", args),
            self.matches("e.body", args),
            self.matches("e.next_step", args),
            format!(
                "EXISTS (SELECT 1 FROM entry_checklist_items c WHERE c.entry_id = e.id AND {})",
                self.matches("c.text", args)
            ),
            format!(
                "EXISTS (SELECT 1 FROM log_line_entries le JOIN log_lines l ON l.id = le.log_line_id
                          WHERE le.entry_id = e.id AND {})",
                self.matches("l.text", args)
            ),
        ]
    }
}

/// Where `text` matched each of `entries`, by entry ID, each in the order of
/// [`TEXT_PLACES`].
fn text_places(
    conn: &Connection,
    workspace: &Workspace,
    text: &str,
    entries: &[EntrySummary],
) -> Result<std::collections::HashMap<String, Vec<String>>> {
    let mut found = std::collections::HashMap::new();
    if entries.is_empty() {
        return Ok(found);
    }
    let numbers: Vec<i64> = entries
        .iter()
        .map(|entry| parse_id(&entry.id))
        .collect::<Result<_>>()?;
    let mut args: Vec<SqlValue> = Vec::new();
    let places = TextSearch::new(text).places(&mut args);
    let columns = places
        .iter()
        .map(|place| format!("COALESCE({place}, 0)"))
        .collect::<Vec<_>>()
        .join(", ");
    args.push(workspace.id.into());
    args.push(serde_json::to_string(&numbers).unwrap_or_default().into());
    let sql = format!(
        "SELECT e.number, {columns} FROM entries e
          WHERE e.workspace_id = ? AND e.number IN (SELECT value FROM json_each(?))"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(args), |row| {
        let mut matched = Vec::new();
        for (at, place) in TEXT_PLACES.iter().enumerate() {
            if row.get::<_, bool>(at + 1)? {
                matched.push((*place).to_owned());
            }
        }
        Ok((entry_id(row.get(0)?), matched))
    })?;
    for row in rows {
        let (id, matched) = row?;
        found.insert(id, matched);
    }
    Ok(found)
}

/// A point in history to list changes since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Since {
    /// A stored UTC time.
    Time(String),
    /// The moment a version of an entry was written, such as `e12@3`.
    Version { entry: String, version: i64 },
}

/// Parses `--since`: an RFC 3339 time, a duration such as `2h`, or `e12@3`.
pub fn parse_since(text: &str) -> Result<Since> {
    if let Some((entry, version)) = text.split_once('@') {
        parse_id(entry)?;
        let version = version
            .parse::<i64>()
            .ok()
            .filter(|version| *version >= 1)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    format!("'{text}' isn't a version point such as e12@3"),
                )
            })?;
        return Ok(Since::Version {
            entry: entry.to_owned(),
            version,
        });
    }
    let not_a_point = || {
        Error::new(
            ErrorCode::InvalidInput,
            format!(
                "'{text}' isn't a point in time: use an RFC 3339 time, a duration such as 30m, 2h, or 3d, or a version such as e12@3"
            ),
        )
    };
    if let Some(duration) = clock::parse_duration(text) {
        if duration.is_zero() {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "'{text}' is a zero duration, which covers no time; use one of at least 1s, such as 30m, 2h, or 3d"
                ),
            ));
        }
        return clock::ago(duration)
            .map(Since::Time)
            .ok_or_else(not_a_point);
    }
    let time = clock::parse_rfc3339(text).map_err(|_| not_a_point())?;
    if time > clock::now() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "'{text}' is in the future, so nothing has changed since it; use a time in the past, a duration such as 2h, or a version such as e12@3"
            ),
        ));
    }
    Ok(Since::Time(time))
}

/// The time a point in history stands for: the time itself, or the time
/// this machine received a version, which `--since` selects by
/// (sync-service FR-019): its time written when it has none.
pub fn since_time(conn: &Connection, workspace: &Workspace, since: &Since) -> Result<String> {
    match since {
        Since::Time(time) => Ok(time.clone()),
        Since::Version { entry, version } => {
            let row = find_row(conn, workspace, entry)?;
            conn.query_row(
                "SELECT COALESCE(applied_at, written_at) FROM entry_versions
                  WHERE entry_id = ?1 AND version = ?2",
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

/// One entry that changed since a point.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    pub id: String,
    pub title: String,
    pub status: String,
    /// The entry's workflow now, for text output only: `--json` leaves it out
    /// so the output contract stays as it was.
    #[serde(skip_serializing)]
    pub workflow: String,
    pub session: String,
    pub deleted: bool,
    pub has_human_note: bool,
    /// Its next step now, or `None` when it has none (spec FR-011).
    pub next_step: Option<String>,
    /// Who takes the next step.
    pub next_by: Option<NextBy>,
    /// When the next step last changed or was confirmed, clearing included.
    pub next_step_changed_at: Option<String>,
    /// Whether the entry is drifting now (spec FR-014).
    pub drifting: bool,
    pub version: i64,
    pub written_at: String,
    /// Whether its latest version's number is settled ([`VersionInfo`]).
    #[serde(rename = "final")]
    pub is_final: bool,
    pub changed: Vec<String>,
    /// The reason for each version written since the point, oldest first.
    pub reasons: Vec<VersionReason>,
    /// The latest version since the point that only confirmed the next step
    /// is still right, with its note, for text output only: the note is in
    /// `reasons` too, so `--json` leaves it out (agent-friction FR-020).
    #[serde(skip_serializing)]
    pub confirmed: Option<VersionReason>,
}

/// How many entries were removed for good after the stored time `after`, in
/// the workspace or the session `session_row` (prune-old-work FR-017).
/// Another machine's count from when the copy without them arrived here, as
/// every other change of its does. [`changes_since`] leaves them out.
pub fn removed_since(
    conn: &Connection,
    workspace: &Workspace,
    after: &str,
    session_row: Option<i64>,
) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM entries e
          WHERE e.workspace_id = ?1 AND e.deleted_at IS NOT NULL
            AND (?3 IS NULL OR e.session_id = ?3)
            AND (SELECT v.applied_at FROM entry_versions v
                  WHERE v.entry_id = e.id AND v.changed = '[\"removed\"]') > ?2",
        params![workspace.id, after, session_row],
        |row| row.get(0),
    )?)
}

/// Lists the entries changed since a point, in the workspace or one session,
/// most recent first, with every field that changed since. A session that
/// isn't found is refused.
pub fn changes_since(
    conn: &Connection,
    workspace: &Workspace,
    since: &Since,
    session: Option<&str>,
) -> Result<Vec<Change>> {
    let session_row = crate::session::filter_row(conn, workspace, session)?;
    let (time_after, id_after): (Option<String>, Option<i64>) = match since {
        Since::Time(time) => (Some(time.clone()), None),
        Since::Version { entry, version } => {
            let row = find_row(conn, workspace, entry)?;
            let id: i64 = conn
                .query_row(
                    "SELECT id FROM entry_versions WHERE entry_id = ?1 AND version = ?2",
                    params![row, version],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(|| {
                    Error::new(
                        ErrorCode::VersionNotFound,
                        format!("{entry} has no version {version}"),
                    )
                })?;
            (None, Some(id))
        }
    };
    let mut stmt = conn.prepare(concat!(
        "SELECT e.id, v.id, v.changed, v.version, v.reason FROM entry_versions v
           JOIN entries e ON e.id = v.entry_id
           JOIN sessions s ON s.id = e.session_id
          WHERE e.workspace_id = ?1 AND s.deleted_at IS NULL
            AND (?2 IS NULL OR COALESCE(v.applied_at, v.written_at) > ?2)
            AND (?3 IS NULL OR v.id > ?3)
            AND (?4 IS NULL OR s.id = ?4)
            AND (e.deleted_at IS NULL OR NOT ",
        entry_removed!(),
        ")
          ORDER BY v.id",
    ))?;
    let rows = stmt.query_map(
        params![workspace.id, time_after, id_after, session_row],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        },
    )?;
    // Per entry: the newest version id seen, every field changed since,
    // each version's reason, and the latest version that only confirmed the
    // next step.
    type Seen = (i64, Vec<String>, Vec<VersionReason>, Option<VersionReason>);
    let mut seen: std::collections::HashMap<i64, Seen> = std::collections::HashMap::new();
    for item in rows {
        let (row, version_id, fields, version, reason) = item?;
        let fields: Vec<String> = serde_json::from_str(&fields)?;
        let slot = seen
            .entry(row)
            .or_insert_with(|| (version_id, Vec::new(), Vec::new(), None));
        slot.0 = version_id;
        if matches!(fields.as_slice(), [field] if field == NEXT_STEP_CONFIRMED_FIELD) {
            slot.3 = Some(VersionReason {
                version,
                reason: reason.clone(),
            });
        }
        for field in fields {
            if !slot.1.contains(&field) {
                slot.1.push(field);
            }
        }
        slot.2.push(VersionReason { version, reason });
    }
    let mut ordered: Vec<(i64, Seen)> = seen.into_iter().collect();
    ordered.sort_by_key(|(_, seen)| std::cmp::Reverse(seen.0));
    let mut changes = Vec::new();
    for (row, (_, fields, reasons, confirmed)) in ordered {
        let entry = load(conn, row)?;
        let written_at: String = conn.query_row(
            "SELECT v.written_at FROM entry_versions v
              WHERE v.entry_id = ?1 ORDER BY v.version DESC LIMIT 1",
            [row],
            |r| r.get(0),
        )?;
        changes.push(Change {
            id: entry.id,
            title: entry.title,
            status: entry.status,
            workflow: entry.workflow,
            session: entry.session,
            deleted: entry.deleted,
            has_human_note: entry.has_human_note,
            next_step: entry.next_step,
            next_by: entry.next_by,
            next_step_changed_at: entry.next_step_changed_at,
            drifting: entry.drifting,
            version: entry.version,
            written_at,
            is_final: true,
            changed: fields,
            reasons,
            confirmed,
        });
    }
    Ok(changes)
}

/// Deletes a finished entry: it leaves every list but keeps its history, and
/// can be restored. The reason is kept on the version it writes. Refused,
/// before anything changes, for an unfinished entry (`ENTRY_UNFINISHED`), an
/// entry with a live child (`ENTRY_HAS_CHILDREN`), an entry that a live
/// unfinished entry is "blocked by" (`ENTRY_HAS_DEPENDENTS`), and an entry
/// holding open fog (`ENTRY_HOLDS_FOG`), so deleting can't get around the
/// rule that a session closes only when its work is finished (spec FR-023).
pub fn delete(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    reason: &Reason,
) -> Result<Entry> {
    let entry = get_live(conn, workspace, id)?;
    ensure_in_acting_session(conn, &entry, acting)?;
    ensure_deletable(conn, workspace, acting, &entry, &[])?;
    conn.execute(
        "UPDATE entries SET deleted_at = ?2 WHERE id = ?1",
        params![entry.row, clock::now()],
    )?;
    let note = version::VersionNote {
        reason: Some(reason.as_str()),
        also_changed: &[],
    };
    version::write_entry_version(conn, entry.row, acting.id, note)?;
    load(conn, entry.row)
}

/// The order in which one command deletes the entries `ids`: each child
/// before its parent, and otherwise as they were given, so each delete
/// passes the rules of [`delete`] by itself, here and wherever its operation
/// replays (prune-old-work FR-008). They are judged by where the command
/// ends: a child that goes too doesn't keep its parent, and one that can't go
/// does. When any can't go, the refusal is `ENTRIES_NOT_DELETABLE`, listing
/// each with the refusal [`delete`] would give it, and the caller deletes
/// none.
pub fn delete_order(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    ids: &[String],
) -> Result<Vec<String>> {
    let mut numbers = Vec::new();
    for id in ids {
        // A name that is no ID is refused with the others below.
        let Ok(number) = parse_id(id) else { continue };
        if numbers.contains(&number) {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!("{id} is named twice; name each entry once"),
            ));
        }
        numbers.push(number);
    }
    let mut going = Vec::new();
    for id in ids {
        if let Ok(row) = find_row(conn, workspace, id) {
            going.push(row);
        }
    }
    // An entry that can't go keeps its parent, so each one found has the
    // rest judged again.
    let (found, kept) = loop {
        let mut found = Vec::new();
        let mut kept: Vec<(&str, Error)> = Vec::new();
        for id in ids {
            let judged = get_live(conn, workspace, id).and_then(|entry| {
                ensure_in_acting_session(conn, &entry, acting)?;
                ensure_deletable(conn, workspace, acting, &entry, &going)?;
                Ok(entry)
            });
            match judged {
                Ok(entry) => found.push(entry),
                Err(error)
                    if matches!(
                        error.code,
                        ErrorCode::Storage | ErrorCode::DatabaseBusy | ErrorCode::Io
                    ) =>
                {
                    return Err(error);
                }
                Err(error) => kept.push((id, error)),
            }
        }
        let still: Vec<i64> = found.iter().map(|entry| entry.row).collect();
        if still.len() == going.len() {
            break (found, kept);
        }
        going = still;
    };
    if !kept.is_empty() {
        let lines: Vec<String> = kept
            .iter()
            .map(|(id, error)| format!("  {id}: {}", error.message))
            .collect();
        let listed: Vec<Value> = kept
            .iter()
            .map(|(id, error)| {
                json!({
                    "entry": id,
                    "code": error.code.as_str(),
                    "message": error.message,
                    "details": error.details,
                })
            })
            .collect();
        return Err(Error::new(
            ErrorCode::EntriesNotDeletable,
            format!(
                "nothing was deleted, because {} of the {} entries can't be:\n{}\nPut each right or leave it out, then run the command again.",
                kept.len(),
                ids.len(),
                lines.join("\n")
            ),
        )
        .with_details(json!({"entries": listed})));
    }
    // How many of an entry's ancestors go too: the deepest goes first.
    let parents: std::collections::HashMap<&str, Option<&str>> = found
        .iter()
        .map(|entry| (entry.id.as_str(), entry.parent.as_deref()))
        .collect();
    let depth = |id: &str| {
        std::iter::successors(parents.get(id).copied().flatten(), |parent| {
            parents.get(parent).copied().flatten()
        })
        .take_while(|parent| parents.contains_key(parent))
        .count()
    };
    let mut order: Vec<(usize, String)> = found
        .iter()
        .map(|entry| (depth(&entry.id), entry.id.clone()))
        .collect();
    order.sort_by_key(|(depth, _)| std::cmp::Reverse(*depth));
    Ok(order.into_iter().map(|(_, id)| id).collect())
}

/// Refuses to delete `entry` while it is unfinished, has a live child other
/// than those `going` with it, by row, blocks a live unfinished entry, or
/// holds open fog, listing what blocks it. A
/// child of a deleted session still counts, but it is hidden, so the refusal
/// names its session in the message and `details.deleted_sessions`, and says
/// to restore the session and take the child over into `acting` first (spec
/// FR-023).
fn ensure_deletable(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    entry: &Entry,
    going: &[i64],
) -> Result<()> {
    let id = &entry.id;
    if entry.status_group != StatusGroup::Done {
        let workflow = workflow::get(conn, workspace, &entry.workflow)?;
        let done: Vec<&str> = workflow
            .statuses
            .iter()
            .filter(|status| status.group == StatusGroup::Done)
            .map(|status| status.name.as_str())
            .collect();
        return Err(Error::new(
            ErrorCode::EntryUnfinished,
            format!(
                "{id} is in '{}', which isn't finished, and only a finished entry can be deleted; to abandon it, drop it first with {} using one of {}'s done-group statuses ({}), then delete it",
                entry.status,
                code_span(&advised_for_listed(
                    "orcnotes entry status {} <status> --reason <text>",
                    &[&id],
                    "<status>",
                    done.iter().copied(),
                )),
                entry.workflow,
                done.join(", "),
            ),
        )
        .with_details(json!({"entry": id, "status": entry.status})));
    }
    let children: Vec<(String, String, Option<i64>)> = {
        let mut stmt = conn.prepare(
            "SELECT c.number, c.title, CASE WHEN s.deleted_at IS NOT NULL THEN s.id END, c.id
               FROM entries c JOIN sessions s ON s.id = c.session_id
              WHERE c.parent_id = ?1 AND c.deleted_at IS NULL ORDER BY c.number",
        )?;
        stmt.query_map([entry.row], |r| {
            Ok((
                r.get::<_, i64>(3)?,
                (entry_id(r.get(0)?), r.get(1)?, r.get(2)?),
            ))
        })?
        .filter(|child| !matches!(child, Ok((row, _)) if going.contains(row)))
        .map(|child| child.map(|(_, child)| child))
        .collect::<rusqlite::Result<_>>()?
    };
    if !children.is_empty() {
        let ids: Vec<&str> = children
            .iter()
            .map(|(child, _, _)| child.as_str())
            .collect();
        let listed: Vec<Value> = children
            .iter()
            .map(|(child, title, _)| json!({"id": child, "title": title}))
            .collect();
        // A child of a deleted session is hidden, so deleting it or
        // unlinking it fails until its session is restored and the acting
        // session takes it over.
        let mut deleted: Vec<(String, DeletedSession)> = Vec::new();
        for (child, _, session) in &children {
            if let Some(session) = deleted_session(conn, *session)? {
                deleted.push((child.clone(), session));
            }
        }
        let message = match (children.as_slice(), deleted.as_slice()) {
            ([(child, _, _)], [(_, session)]) => format!(
                "{id} has the live child {child}; {child} belongs to the deleted session '{}', so {}, then delete it with {} or remove it from {id} with {}, then ask the user whether to hide '{}' again, and if so run {}",
                session.name,
                take_over_advice(session, child, &acting.name),
                advised_span("orcnotes entry delete {} --reason <text>", &[&child]),
                advised_span(
                    "orcnotes entry unlink {} --part-of {} --reason <text>",
                    &[&child, &id]
                ),
                session.name,
                session.delete_command()
            ),
            _ => format!(
                "{id} has the live {} {}; delete each child first, or remove it from {id} with {}{}",
                if children.len() == 1 {
                    "child"
                } else {
                    "children"
                },
                ids.join(", "),
                advised_span(
                    "orcnotes entry unlink <child> --part-of {} --reason <text>",
                    &[&id]
                ),
                deleted_sessions_advice(&deleted, &acting.name)
            ),
        };
        return Err(
            Error::new(ErrorCode::EntryHasChildren, message).with_details(json!({
                "entry": id,
                "children": listed,
                "deleted_sessions": deleted_session_details(deleted.iter().map(|(_, session)| session)),
            })),
        );
    }
    let (dependents, listed) = listed_entries(
        conn,
        "SELECT d.number, d.title FROM links l
           JOIN entries d ON d.id = l.entry_id
           JOIN statuses st ON st.id = d.status_id
          WHERE l.target_id = ?1 AND l.kind = 'blocked_by'
            AND d.deleted_at IS NULL AND st.status_group != 'done'
          ORDER BY d.number",
        entry.row,
    )?;
    if !dependents.is_empty() {
        return Err(Error::new(
            ErrorCode::EntryHasDependents,
            format!(
                "{} {} blocked by {id} and {} finished; finish or drop each of them first, or remove each link with {}",
                dependents.join(", "),
                if dependents.len() == 1 { "is" } else { "are" },
                if dependents.len() == 1 { "isn't" } else { "aren't" },
                advised_span(
                    "orcnotes entry unlink <entry> --blocked-by {} --reason <text>",
                    &[&id],
                ),
            ),
        )
        .with_details(json!({"entry": id, "dependents": listed})));
    }
    let fog: Vec<(i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT number, title FROM fog_items
              WHERE entry_id = ?1 AND resolution IS NULL ORDER BY number",
        )?;
        stmt.query_map([entry.row], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    if !fog.is_empty() {
        let ids: Vec<String> = fog.iter().map(|(number, _)| format!("f{number}")).collect();
        let listed: Vec<Value> = fog
            .iter()
            .map(|(number, title)| json!({"id": format!("f{number}"), "title": title}))
            .collect();
        return Err(Error::new(
            ErrorCode::EntryHoldsFog,
            format!(
                "{id} holds the open fog {} {}, and an entry can't be deleted while it holds fog; {}",
                if ids.len() == 1 { "item" } else { "items" },
                ids.join(", "),
                fog_resolution_advice()
            ),
        )
        .with_details(json!({"entry": id, "fog": listed})));
    }
    Ok(())
}

/// Restores a deleted entry, keeping `reason` on the version it writes
/// (spec FR-023).
pub fn restore(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    reason: &Reason,
) -> Result<Entry> {
    restore_with(conn, workspace, acting, id, ChangeNotes::reason(reason))
}

/// [`restore`] with the notes the change records. Restoring always needs a
/// reason, as deleting does, so `notes` without one is refused with
/// `REASON_REQUIRED` before anything changes. Restoring into an unfinished
/// status needs a next step and into a done-group status takes none, as
/// [`set_status_with`] does (spec FR-008).
pub fn restore_with(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    notes: ChangeNotes<'_>,
) -> Result<Entry> {
    if notes.reason.is_none() {
        return Err(Error::new(
            ErrorCode::ReasonRequired,
            format!(
                "restoring {id} needs a reason, kept on the version it writes; run {}",
                advised_span("orcnotes entry restore {} --reason <text>", &[&id])
            ),
        )
        .with_details(json!({"entry": id})));
    }
    let entry = get(conn, workspace, id)?;
    ensure_in_acting_session(conn, &entry, acting)?;
    if !entry.deleted {
        return Err(Error::new(
            ErrorCode::EntryNotDeleted,
            format!("{id} isn't deleted"),
        ));
    }
    next_step::check_for_target(
        next_step::Changing {
            id: Some(&entry.id),
            title: &entry.title,
            session: &entry.session,
        },
        &entry.status,
        entry.status_group == StatusGroup::Done,
        notes.next_step,
        || {
            advised(
                "orcnotes entry restore {} {+} --session {}",
                &[&entry.id, &notes.advice_flags(), &acting.name],
            )
        },
    )?;
    conn.execute(
        "UPDATE entries SET deleted_at = NULL WHERE id = ?1",
        [entry.row],
    )?;
    let wrote_next_step = notes.write_next_step(conn, entry.row)?;
    crate::human_step::ensure_placed(conn, entry.row, notes.next_step, None)?;
    write_human_note(conn, entry.row, notes.human_note)?;
    ensure_human_note_written(conn, entry.row, notes.human_note.is_some())?;
    ensure_finish_checks(conn, entry.row)?;
    ensure_reopened_not_under_finished(conn, &[entry.row], acting)?;
    version::write_entry_version(
        conn,
        entry.row,
        acting.id,
        notes.version_note(wrote_next_step),
    )?;
    load(conn, entry.row)
}

/// Moves an entry to another open session, with the open fog items attached
/// to it, in the caller's one transaction, keeping `reason` on its version and
/// on each moved fog item's `moved` event. The acting session may move its own
/// entry to any open session, and another session's entry only to itself,
/// which takes the entry over (FR-013).
pub fn move_to_session(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    to_session: &str,
    reason: &Reason,
) -> Result<Entry> {
    let entry = get_live(conn, workspace, id)?;
    let target = crate::session::acting(conn, workspace, to_session)?;
    if target.id != acting.id {
        ensure_in_acting_session(conn, &entry, acting).map_err(|error| Error {
            message: format!(
                "{} belongs to the session '{}', and the acting session '{}' can move another session's entry only to itself; move it with {}, or take it over with {}",
                entry.id,
                entry.session,
                acting.name,
                flag("session", &entry.session),
                advised_span(
                    "orcnotes entry move {} --to-session {} --reason <text>",
                    &[&entry.id, &acting.name],
                ),
            ),
            ..error
        })?;
    }
    let owner: i64 = conn.query_row(
        "SELECT session_id FROM entries WHERE id = ?1",
        [entry.row],
        |r| r.get(0),
    )?;
    if owner == target.id {
        next_step::ensure_current(conn, &[entry.row])?;
        let checked = check_if_overdue(conn, workspace, acting, &entry, Some(reason.as_str()))?;
        if let Some(checked) = checked {
            return Ok(checked);
        }
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "{} is already in the session '{}'; nothing changed",
                entry.id, entry.session
            ),
        )
        .with_details(json!({"entry": entry.id, "session": entry.session}))
        .as_repeat());
    }
    next_step::ensure_current(conn, &[entry.row])?;
    conn.execute(
        "UPDATE entries SET session_id = ?2 WHERE id = ?1",
        params![entry.row, target.id],
    )?;
    crate::fog::move_with_entry(conn, entry.row, target.id, acting.id, Some(reason.as_str()))?;
    version::write_entry_version(
        conn,
        entry.row,
        acting.id,
        version::VersionNote {
            reason: Some(reason.as_str()),
            also_changed: &[],
        },
    )?;
    load(conn, entry.row)
}

/// The changed-field name of a version `entry touch` writes.
pub const TOUCHED_FIELD: &str = "touched";

/// Touches an entry of the acting session: writes a version whose changed
/// field is `touched` and whose reason is `note`, which restarts the clock
/// of its status's check-within rule (spec FR-039). A finished entry has no
/// clock to restart, so touching one is refused with `INVALID_INPUT`.
pub fn touch(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    note: &Reason,
) -> Result<Entry> {
    touch_with(conn, workspace, acting, id, note, ParkGiven::default())
}

/// [`touch`], parking the entry as `park` gives, with `note` as the park's
/// reason, or clearing its whole park when it gives none (retro-findings
/// FR-032, FR-033, wake-triggers-deadlines FR-002, FR-005, FR-006).
pub fn touch_with(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    note: &Reason,
    park: ParkGiven<'_>,
) -> Result<Entry> {
    let entry = get_live(conn, workspace, id)?;
    ensure_in_acting_session(conn, &entry, acting)?;
    if entry.status_group == StatusGroup::Done {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{} is finished in '{}', so it can't go stale and there's nothing to touch; write a line in the session log instead ({})",
                entry.id,
                entry.status,
                advised_span("orcnotes log add <text> --entry {}", &[&entry.id]),
            ),
        )
        .with_details(json!({"entry": entry.id, "status": entry.status})));
    }
    next_step::ensure_current(conn, &[entry.row])?;
    let park = ParkGiven {
        reason: Some(note.as_str()),
        ..park
    };
    if park.parks() {
        let resolved = crate::park::resolve(conn, workspace, &entry, park, |flags| {
            command(
                "orcnotes entry touch",
                &[Arg::Name(&entry.id)],
                &format!(" --note <text>{flags} {}", flag("session", &acting.name)),
            )
        })?;
        crate::park::write(conn, &entry, &resolved)?;
    } else {
        crate::park::clear(conn, entry.row)?;
    }
    version::write_entry_version(
        conn,
        entry.row,
        acting.id,
        version::VersionNote {
            reason: Some(note.as_str()),
            also_changed: &[TOUCHED_FIELD],
        },
    )?;
    load(conn, entry.row)
}
