//! The session log: a chronological journal belonging to one
//! session, for decisions, approvals, merges, and other events that aren't one
//! entry's state. A line is never edited, and goes 30 days on, once a retro of
//! its session has followed it ([`crate::removal`]).
//!
//! A line that defers, promises, or hands off something creates its
//! follow-ups: entries made in the same command, each related to the
//! entries the line names, and recorded on the line in `log_line_follow_ups`
//! (spec FR-018 to FR-020, ADR 0010).

use crate::clock;
use crate::entry::{self, Entry, NewEntry, Since};
use crate::error::{Error, ErrorCode, Result};
use crate::next_step::{self, NextStep};
use crate::note_shape;
use crate::removal;
use crate::renamed::{advised_span, flag};
use crate::session::{self, Session};
use crate::types::StatusGroup;
use crate::version::entry_id;
use crate::workflow;
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::json;

/// The longest text one log line holds, in characters.
pub const MAX_TEXT: usize = 4_000;

/// How many lines `orcnotes log` lists when no limit is given.
pub const DEFAULT_LIMIT: usize = 50;

/// One line of a session log.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LogLine {
    #[serde(skip)]
    pub row: i64,
    pub text: String,
    pub session: String,
    pub entries: Vec<String>,
    /// The IDs of the follow-up entries the line created, empty when none.
    pub follow_ups: Vec<String>,
    /// Whether the line declared that it promises nothing (`log add
    /// --no-promise`), so no checkpoint raises it (agent-friction FR-018).
    pub no_promise: bool,
    pub written_at: String,
}

/// One follow-up a log line creates: the new entry's title and its next
/// step.
#[derive(Debug, Clone)]
pub struct FollowUp {
    pub title: String,
    pub next_step: NextStep,
}

/// The follow-ups a log line creates, all in one workflow and one
/// unfinished status of it.
#[derive(Debug, Clone)]
pub struct FollowUps {
    pub workflow: String,
    pub status: String,
    pub items: Vec<FollowUp>,
}

/// A line to write in the acting session's log, and what its command does
/// with it (`log add`).
#[derive(Debug, Clone, Copy, Default)]
pub struct Line<'a> {
    pub text: &'a str,
    /// The entries the line is about, each by ID, each named once.
    pub entries: &'a [String],
    /// The follow-ups the line creates (`--follow-up`), a promise it keeps.
    pub follow_ups: Option<&'a FollowUps>,
    /// The new next step the line gives its one entry (`--next-step`).
    pub next: Option<&'a NextStep>,
    /// Whether the line declares that it promises nothing (`--no-promise`,
    /// agent-friction FR-018).
    pub no_promise: bool,
}

impl Line<'_> {
    /// Whether the line declares its promise, with `--no-promise` or a
    /// follow-up, so an open checkpoint doesn't hold it (agent-friction
    /// FR-019).
    pub fn declares_its_promise(&self) -> bool {
        self.no_promise || self.follow_ups.is_some()
    }
}

/// A line just written and the follow-up entries its command created, in
/// the order given.
#[derive(Debug, Clone, PartialEq)]
pub struct Logged {
    pub line: LogLine,
    pub follow_ups: Vec<Entry>,
    /// The entry the line gave a new next step, as it now stands
    /// (agent-friction FR-006).
    pub next: Option<Entry>,
}

/// A page of log lines, oldest first, and how many earlier lines that
/// matched were left out by the limit.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LogPage {
    pub log_lines: Vec<LogLine>,
    pub omitted: usize,
    /// The stored time the page's lines arrived after, or `None` for all.
    #[serde(skip)]
    pub since: Option<String>,
    /// The time up to which lines may have been removed, or `None`, whether
    /// or not the page reaches back that far: [`removal::reached`] says, once
    /// the pages of a linked project's parts are one.
    #[serde(skip)]
    pub removed_up_to: Option<String>,
}

/// What to list from the log.
#[derive(Debug, Clone, Default)]
pub struct LogFilter {
    /// Only this session's lines; every session's when `None`.
    pub session: Option<String>,
    /// Only lines this machine received after this point.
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
    add_with_follow_ups(conn, workspace, acting, text, entries, None).map(|logged| logged.line)
}

/// [`add`], also creating `follow_ups`, when given, as `entry add` would in
/// the acting session: each with the line's text as its body, related to
/// each entry the line names, with its own next step, and recorded on the
/// line (spec FR-018, FR-019). A named entry that has no next step or is
/// drifting refuses the whole command before anything is written, so the
/// line it would add isn't counted; any later refusal, such as an invalid
/// title or a done status, rolls back the line with the transaction.
pub fn add_with_follow_ups(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    text: &str,
    entries: &[String],
    follow_ups: Option<&FollowUps>,
) -> Result<Logged> {
    add_line(
        conn,
        workspace,
        acting,
        &Line {
            text,
            entries,
            follow_ups,
            ..Default::default()
        },
    )
}

/// Writes `line`: [`add_with_follow_ups`], keeping the line's declaration
/// that it promises nothing, when it makes one, and also giving the line's
/// one entry its next step, when given, as `entry next` does, in the same
/// transaction (`log add --next-step --next-by`, agent-friction FR-006,
/// FR-007): the
/// entry must be in the acting session, and the rules of `entry next`
/// refuse a finished one or a human step outside a status that needs the
/// human. The step is written after the line, so the line isn't counted
/// toward the entry's drift. A new next step lets the line name the entry
/// while it drifts or has none, as `entry next` does; the entry's current
/// one is no new next step, so it gives no version, and its drift and
/// missing next step refuse the line as they refuse a plain `log add`.
/// `next` with no entry, or several, is refused with `INVALID_INPUT`, and
/// so is a declaration that it promises nothing with follow-ups, which are
/// a promise (agent-friction FR-018).
pub fn add_line(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    line: &Line<'_>,
) -> Result<Logged> {
    let Line {
        text,
        entries,
        follow_ups,
        next,
        no_promise,
    } = *line;
    if no_promise && follow_ups.is_some() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "--no-promise declares that the line promises nothing, and a follow-up is a promise, so give one or the other: the --follow-up flags to create what the line promises, or --no-promise alone".to_owned(),
        ));
    }
    if next.is_some() && entries.len() != 1 {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "--next-step and --next-by give one entry its next step, so they need exactly one --entry, and this line names {}; name the one entry, or give the others their next steps with {}",
                entries.len(),
                advised_span(
                    "orcnotes entry next <entry> {+} --session {}",
                    &[&next_step::FLAGS, &acting.name]
                )
            ),
        ));
    }
    validate_text(text)?;
    let mut named: Vec<Entry> = Vec::new();
    for id in entries {
        let found = entry::get_live(conn, workspace, id)?;
        if named.iter().any(|other| other.row == found.row) {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!("{id} is named twice; name each entry once"),
            ));
        }
        named.push(found);
    }
    let rows: Vec<i64> = named.iter().map(|found| found.row).collect();
    let given = match (next, named.first()) {
        (Some(next), Some(target)) => {
            entry::ensure_in_acting_session(conn, target, acting)?;
            (!next_step::is_current(conn, target.row, next)?).then(|| (target.id.clone(), next))
        }
        _ => None,
    };
    // A new next step for the entry clears its drift and missing next
    // step, so only the other entries are checked (FR-007).
    let checked: Vec<i64> = match &given {
        Some(_) => rows.iter().copied().skip(1).collect(),
        None => rows.clone(),
    };
    next_step::ensure_current(conn, &checked)?;
    if let Some(follow_ups) = follow_ups {
        check_follow_ups(conn, workspace, acting, follow_ups)?;
    }
    conn.execute(
        "INSERT INTO log_lines (session_id, text, written_at, no_promise) VALUES (?1, ?2, ?3, ?4)",
        params![acting.id, text, clock::now(), no_promise],
    )?;
    let line = conn.last_insert_rowid();
    for row in &rows {
        conn.execute(
            "INSERT INTO log_line_entries (log_line_id, entry_id) VALUES (?1, ?2)",
            params![line, row],
        )?;
    }
    let ids: Vec<String> = named.into_iter().map(|found| found.id).collect();
    let created = match follow_ups {
        Some(follow_ups) => {
            create_follow_ups(conn, workspace, acting, line, text, &ids, follow_ups)?
        }
        None => Vec::new(),
    };
    let next = match given {
        Some((id, next)) => Some(entry::set_next_step_with(
            conn,
            workspace,
            acting,
            &id,
            next,
            crate::park::ParkGiven::default(),
        )?),
        None => None,
    };
    Ok(Logged {
        line: load(conn, line)?,
        follow_ups: created,
        next,
    })
}

/// Creates `follow_ups` for the line `line`, already written in the acting
/// session's log, as [`add_with_follow_ups`] creates them: each with the
/// line's text as its body, related to each live entry the line names (a
/// named entry deleted since is left out), and recorded on the line. For
/// settling a checkpoint's `log_line` item with a follow-up (spec FR-035).
/// A line of another session is refused with `NOT_IN_ACTING_SESSION`. The
/// line's entries aren't subjects of this write: the line is already
/// written and counted toward their drift, and each follow-up only links to
/// them, as `entry link` does to its target (ADR 0010). So a named entry with
/// no next step, or one that started drifting after the line, doesn't
/// refuse it, and a checkpoint's `log_line` item can always be settled with
/// a follow-up (spec FR-043).
pub fn follow_up(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    line: i64,
    follow_ups: &FollowUps,
) -> Result<Vec<Entry>> {
    let (text, session_id, session): (String, i64, String) = conn
        .query_row(
            "SELECT l.text, l.session_id, s.name FROM log_lines l
               JOIN sessions s ON s.id = l.session_id
              WHERE l.id = ?1 AND s.workspace_id = ?2",
            params![line, workspace.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidInput,
                "no such log line in this workspace".to_owned(),
            )
        })?;
    if session_id != acting.id {
        return Err(Error::new(
            ErrorCode::NotInActingSession,
            format!(
                "the log line belongs to the session '{session}', not the acting session '{}'; create its follow-ups with {}",
                acting.name,
                flag("session", &session)
            ),
        )
        .with_details(json!({"session": session})));
    }
    let live: Vec<(i64, i64)> = {
        let mut stmt = conn.prepare_cached(
            "SELECT e.id, e.number FROM log_line_entries le
               JOIN entries e ON e.id = le.entry_id
               JOIN sessions s ON s.id = e.session_id
              WHERE le.log_line_id = ?1 AND e.deleted_at IS NULL AND s.deleted_at IS NULL
              ORDER BY e.number",
        )?;
        stmt.query_map([line], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    check_follow_ups(conn, workspace, acting, follow_ups)?;
    let ids: Vec<String> = live
        .into_iter()
        .map(|(_, number)| entry_id(number))
        .collect();
    create_follow_ups(conn, workspace, acting, line, &text, &ids, follow_ups)
}

/// Refuses follow-ups that couldn't all be created before anything is
/// written: none given, an unknown workflow or status, a done-group status,
/// which no entry starts in, a status that needs the human, whose entries
/// need a human note a follow-up can't take, or an invalid title.
fn check_follow_ups(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    follow_ups: &FollowUps,
) -> Result<()> {
    if follow_ups.items.is_empty() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "give at least one follow-up".to_owned(),
        ));
    }
    let workflow = workflow::get(conn, workspace, &follow_ups.workflow)?;
    let status = workflow.status(&follow_ups.status)?;
    entry::refuse_done_target(&workflow, status, |unfinished| {
        format!(
            "a follow-up starts unfinished, so give `--follow-up-status` one of the unfinished statuses of '{}' ({unfinished})",
            workflow.name
        )
    })?;
    if status.needs_human {
        return Err(needs_human(&workflow, status, &acting.name));
    }
    let nexts: Vec<crate::next_step::NextStep> = follow_ups
        .items
        .iter()
        .map(|item| item.next_step.clone())
        .collect();
    crate::human_step::ensure_no_human_follow_up(&nexts, &acting.name)?;
    for item in &follow_ups.items {
        entry::validate_title(&item.title)?;
    }
    Ok(())
}

/// The refusal of follow-ups in `status`, which needs the human: an entry
/// there needs a human note, and neither `log add` nor `checkpoint settle`
/// takes one. The advice creates them in an unfinished status that doesn't
/// need the human, preferring those with a transition into `status`, then
/// moves each there with `entry status`, which takes the note. The statuses
/// it names are in `details.statuses`.
fn needs_human(workflow: &workflow::Workflow, status: &workflow::Status, session: &str) -> Error {
    let without_human: Vec<&str> = workflow
        .statuses
        .iter()
        .filter(|other| other.group != StatusGroup::Done && !other.needs_human)
        .map(|other| other.name.as_str())
        .collect();
    let leading_in: Vec<&str> = without_human
        .iter()
        .copied()
        .filter(|from| workflow.allowed_from(from).contains(&status.name))
        .collect();
    let opening = format!(
        "'{}' of '{}' needs the human, so an entry in it needs a human note, which a follow-up can't take",
        status.name, workflow.name
    );
    let reason = if status.requires_reason
        || leading_in
            .iter()
            .any(|from| workflow.move_requires_reason(from, &status.name))
    {
        " --reason <text>"
    } else {
        ""
    };
    let command = advised_span(
        "orcnotes entry status <id> {} --human-note-file <path> {+} {+} --session {}",
        &[&status.name, &reason, &next_step::FLAGS, &session],
    );
    let note = format!(
        "where <id> is the follow-up's ID and the file at <path> holds its human note, in {}",
        note_shape::rule()
    );
    let (named, message) = match (leading_in.is_empty(), without_human.is_empty()) {
        (false, _) => (
            leading_in.clone(),
            format!(
                "{opening}; run this command again with `--follow-up-status` set to a status of '{}' that doesn't need the human and leads to '{}' ({}), then move each follow-up there with {command}, {note}",
                workflow.name,
                status.name,
                leading_in.join(", ")
            ),
        ),
        (true, false) => (
            without_human.clone(),
            format!(
                "{opening}; run this command again with `--follow-up-status` set to an unfinished status of '{}' that doesn't need the human ({}), then move each follow-up along the workflow's transitions to '{}', the last move with {command}, {note}",
                workflow.name,
                without_human.join(", "),
                status.name
            ),
        ),
        (true, true) => (
            Vec::new(),
            format!(
                "{opening}, and every unfinished status of '{}' needs the human; run this command again with `--follow-up-workflow` and `--follow-up-status` naming a workflow and an unfinished status of it that doesn't need the human",
                workflow.name
            ),
        ),
    };
    Error::new(ErrorCode::InvalidInput, message).with_details(json!({
        "workflow": workflow.name,
        "status": status.name,
        "statuses": named,
    }))
}

/// Creates each follow-up of the line `line` in the acting session, with
/// `text` as its body, related to each of `related`, and records it on the
/// line. Its log mark is the newest line, so the line that created it never
/// counts toward its drift.
fn create_follow_ups(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    line: i64,
    text: &str,
    related: &[String],
    follow_ups: &FollowUps,
) -> Result<Vec<Entry>> {
    let mut created = Vec::new();
    for item in &follow_ups.items {
        let new = NewEntry {
            title: item.title.clone(),
            workflow: follow_ups.workflow.clone(),
            status: follow_ups.status.clone(),
            body: Some(text.to_owned()),
            related_to: related.to_vec(),
            next_step: Some(item.next_step.clone()),
            ..Default::default()
        };
        let added = entry::add_in(conn, workspace, acting, acting.id, &new)?;
        conn.execute(
            "INSERT INTO log_line_follow_ups (log_line_id, entry_id) VALUES (?1, ?2)",
            params![line, added.row],
        )?;
        created.push(added);
    }
    Ok(created)
}

fn load(conn: &Connection, row: i64) -> Result<LogLine> {
    let (text, session, written_at, no_promise): (String, String, String, bool) = conn.query_row(
        "SELECT l.text, s.name, l.written_at, l.no_promise FROM log_lines l
               JOIN sessions s ON s.id = l.session_id WHERE l.id = ?1",
        [row],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    Ok(LogLine {
        row,
        text,
        session,
        entries: line_entries(conn, row)?,
        follow_ups: line_follow_ups(conn, row)?,
        no_promise,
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

fn line_follow_ups(conn: &Connection, row: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT e.number FROM log_line_follow_ups f JOIN entries e ON e.id = f.entry_id
          WHERE f.log_line_id = ?1 ORDER BY e.number",
    )?;
    let numbers = stmt.query_map([row], |r| r.get::<_, i64>(0))?;
    Ok(numbers
        .map(|number| number.map(entry_id))
        .collect::<rusqlite::Result<_>>()?)
}

/// The stored time a `--since` point stands for ([`entry::since_time`]).
fn since_time(conn: &Connection, workspace: &Workspace, since: &Since) -> Result<String> {
    entry::since_time(conn, workspace, since)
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
           AND (?2 IS NULL OR l.session_id = ?2) AND (?3 IS NULL OR COALESCE(l.applied_at, l.written_at) > ?3)";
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
    Ok(LogPage {
        log_lines,
        omitted,
        since: after,
        removed_up_to: removal::log_removed_before(conn, workspace.id, session_row)?,
    })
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
