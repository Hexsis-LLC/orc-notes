//! An entry's **Deadline**: when the real world needs it, apart from its
//! revisit time, which is when the agent looks again. It is near from the
//! workspace's deadline warning before it until it passes, and passed
//! after; checkpoints raise `deadline_near` and `deadline_passed` beside the
//! entry's other item, and a finished entry's deadline reads as met or
//! missed by when it finished (wake-triggers-deadlines FR-012 to FR-019,
//! ADR 0029).
//!
//! Only `entry add --deadline`, `entry deadline set`, and `entry deadline
//! clear` change it; finishing keeps it in history. On replay the writer's
//! judgement stands: a move needs no reason and the time need not be in the
//! future, and a change whose effect is already so is refused with
//! `NO_CHANGE`, which a copy takes as applying as nothing; a finished entry
//! is still refused, which stops the copy.

use crate::clock;
use crate::entry::{self, Entry};
use crate::error::{Error, ErrorCode, Result};
use crate::next_step::NextBy;
use crate::renamed::{Arg, code_span, command, flag};
use crate::session::Session;
use crate::types::{Reason, StatusGroup};
use crate::version::{self, VersionNote};
use crate::workspace::{Threshold, Workspace};
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::json;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

/// Where an entry stands against its deadline (FR-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeadlineState {
    /// Unfinished, with the deadline within the warning and not yet passed.
    Near,
    /// Unfinished, past the deadline.
    Passed,
    /// Unfinished, with the deadline further away than the warning.
    Later,
    /// Finished by the deadline.
    Met,
    /// Finished after the deadline.
    Missed,
}

impl DeadlineState {
    /// Its JSON and text form, such as `near`.
    pub fn as_str(self) -> &'static str {
        match self {
            DeadlineState::Near => "near",
            DeadlineState::Passed => "passed",
            DeadlineState::Later => "later",
            DeadlineState::Met => "met",
            DeadlineState::Missed => "missed",
        }
    }

    /// The state of a deadline at `deadline_at`, read at `now` with a warning
    /// of `warning_secs`: for an entry that finished at `finished_at`, met or
    /// missed by then.
    pub fn of(
        deadline_at: &str,
        finished_at: Option<&str>,
        warning_secs: i64,
        now: &str,
    ) -> DeadlineState {
        if let Some(finished_at) = finished_at {
            return if finished_at <= deadline_at {
                DeadlineState::Met
            } else {
                DeadlineState::Missed
            };
        }
        if deadline_at <= now {
            DeadlineState::Passed
        } else if deadline_at <= near_from(now, warning_secs).as_str() {
            DeadlineState::Near
        } else {
            DeadlineState::Later
        }
    }
}

/// The latest deadline that is near at `now`: `warning_secs` after it.
pub(crate) fn near_from(now: &str, warning_secs: i64) -> String {
    OffsetDateTime::parse(now, &Rfc3339)
        .ok()
        .and_then(|now| now.checked_add(Duration::seconds(warning_secs)))
        .map(clock::format)
        .unwrap_or_else(|| now.to_owned())
}

/// How far the deadline at `deadline_at` is from `now`, as `in 1d`, rounded
/// to the nearest unit, or `passed 3h ago`, rounded down (FR-018,
/// `agent-paper-cuts` FR-043).
pub fn relative(deadline_at: &str, now: &str) -> String {
    let (Ok(at), Ok(now)) = (
        OffsetDateTime::parse(deadline_at, &Rfc3339),
        OffsetDateTime::parse(now, &Rfc3339),
    ) else {
        return deadline_at.to_owned();
    };
    match clock::until_at(deadline_at, now) {
        Some(left) => format!("in {left}"),
        None => format!("passed {} ago", clock::span((now - at).whole_seconds())),
    }
}

/// The workspace `workspace_id`'s deadline warning, in seconds: its own, or
/// the two-day default (FR-015).
pub(crate) fn warning_secs(conn: &Connection, workspace_id: i64) -> Result<i64> {
    let stored: Option<i64> = conn.query_row(
        "SELECT deadline_warning_secs FROM workspaces WHERE id = ?1",
        [workspace_id],
        |row| row.get(0),
    )?;
    Ok(stored.unwrap_or_else(|| Threshold::DeadlineWarning.default_value()))
}

/// SQL for when the entry `e` finished: its first done-group version after
/// its latest unfinished one, or, without one, when it last changed. Read
/// only for a finished entry with a deadline.
pub(crate) const FINISHED_AT_SQL: &str = "COALESCE(
    (SELECT MIN(fv.written_at) FROM entry_versions fv
      WHERE fv.entry_id = e.id
        AND json_extract(fv.snapshot, '$.status_group') = 'done'
        AND fv.version > COALESCE(
              (SELECT MAX(uv.version) FROM entry_versions uv
                WHERE uv.entry_id = e.id
                  AND json_extract(uv.snapshot, '$.status_group') != 'done'), 0)),
    e.updated_at)";

/// The deadline state of the entry of row `row`, finished or not, or `None`
/// when it has no deadline.
pub(crate) fn state_of(conn: &Connection, row: i64) -> Result<Option<DeadlineState>> {
    let sql = format!(
        "SELECT e.deadline_at, e.workspace_id,
                CASE WHEN st.status_group = 'done' THEN {FINISHED_AT_SQL} END
           FROM entries e JOIN statuses st ON st.id = e.status_id WHERE e.id = ?1"
    );
    let (deadline_at, workspace_id, finished_at): (Option<String>, i64, Option<String>) =
        conn.query_row(&sql, [row], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let Some(deadline_at) = deadline_at else {
        return Ok(None);
    };
    let warning = warning_secs(conn, workspace_id)?;
    Ok(Some(DeadlineState::of(
        &deadline_at,
        finished_at.as_deref(),
        warning,
        &clock::now(),
    )))
}

/// When the deadline of the unfinished entry of row `row` comes within its
/// workspace's warning, so it reads as near from then: its deadline less the
/// warning. `None` when it has no deadline or has finished. Only the app's
/// reads give it, so a view kept open can mark a deadline near without the
/// warning, which only the core knows (review cycle 1, BUG-002).
pub fn near_at(conn: &Connection, row: i64) -> Result<Option<String>> {
    let (deadline_at, workspace_id, done): (Option<String>, i64, bool) = conn.query_row(
        "SELECT e.deadline_at, e.workspace_id, st.status_group = 'done'
           FROM entries e JOIN statuses st ON st.id = e.status_id WHERE e.id = ?1",
        [row],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let Some(deadline_at) = deadline_at.filter(|_| !done) else {
        return Ok(None);
    };
    let warning = warning_secs(conn, workspace_id)?;
    // `near_from` moves a time on by the warning; moved back, the deadline
    // gives the first moment it is near.
    Ok(Some(near_from(&deadline_at, -warning)))
}

/// The time `text` names as a deadline: a duration from now (`3d`, `12h`),
/// an RFC 3339 time, or a date, read against the write's own time. A time
/// that isn't after now is refused with `INVALID_INPUT` (FR-012).
pub fn resolve(text: &str) -> Result<String> {
    crate::revisit::resolve_as(text, crate::revisit::Named::Deadline, true)
}

/// What [`set`] is given beside the time: the reason a move needs, and
/// whether it replays a write, whose writer alone judged that the move had
/// its reason and the time was in the future.
#[derive(Debug, Clone, Copy, Default)]
pub struct Given<'a> {
    pub reason: Option<&'a Reason>,
    pub replaying: bool,
}

/// Sets or moves the deadline of the unfinished entry `id` to the time
/// `when` names, in the acting session, writing a version that keeps the
/// reason (FR-013). The entry must be the acting session's
/// (`NOT_IN_ACTING_SESSION`) and have a next step (`NEXT_STEP_REQUIRED`), as
/// for every write whose subject it is. Moving a deadline needs a reason
/// (`REASON_REQUIRED`) unless the write is replayed, and setting the one it
/// has is refused with `NO_CHANGE`. A finished entry is refused with
/// `INVALID_INPUT`, replayed or not.
pub fn set(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    when: &str,
    given: Given<'_>,
) -> Result<Entry> {
    let entry = entry::get_live(conn, workspace, id)?;
    entry::ensure_in_acting_session(conn, &entry, acting)?;
    refuse_finished(&entry, acting, "set a deadline on")?;
    crate::next_step::ensure_current(conn, &[entry.row])?;
    let at = crate::revisit::resolve_as(when, crate::revisit::Named::Deadline, !given.replaying)?;
    if entry.deadline_at.as_deref() == Some(at.as_str()) {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "{} already has the deadline {at}; nothing changed",
                entry.id
            ),
        )
        .with_details(json!({"entry": entry.id, "deadline_at": at}))
        .as_repeat());
    }
    if let (Some(before), None, false) = (&entry.deadline_at, given.reason, given.replaying) {
        let retry = command(
            "orcnotes entry deadline set",
            &[Arg::Name(&entry.id), Arg::Name(when)],
            &format!(" --reason <text> {}", flag("session", &acting.name)),
        );
        return Err(Error::new(
            ErrorCode::ReasonRequired,
            format!(
                "{} already has the deadline {before}, and moving it needs a reason, kept in its history; run {}",
                entry.id,
                code_span(&retry)
            ),
        )
        .with_details(json!({"entry": entry.id, "deadline_at": before})));
    }
    write(conn, acting, &entry, Some(&at), given.reason)
}

/// Clears the deadline of the unfinished entry `id`, in the acting session,
/// writing a version that keeps `reason` (FR-013). An entry with none is
/// refused with `NO_CHANGE`, and a finished one with `INVALID_INPUT`.
pub fn clear(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    id: &str,
    reason: &Reason,
) -> Result<Entry> {
    let entry = entry::get_live(conn, workspace, id)?;
    entry::ensure_in_acting_session(conn, &entry, acting)?;
    refuse_finished(&entry, acting, "clear the deadline of")?;
    crate::next_step::ensure_current(conn, &[entry.row])?;
    if entry.deadline_at.is_none() {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!("{} has no deadline to clear; nothing changed", entry.id),
        )
        .with_details(json!({"entry": entry.id}))
        .as_repeat());
    }
    write(conn, acting, &entry, None, Some(reason))
}

/// Refuses a finished entry with `INVALID_INPUT`, naming `entry reopen`: its
/// deadline stays in its history as met or missed (FR-013, FR-014).
fn refuse_finished(entry: &Entry, acting: &Session, what: &str) -> Result<()> {
    if entry.status_group != StatusGroup::Done {
        return Ok(());
    }
    let reopen = command(
        "orcnotes entry reopen",
        &[Arg::Name(&entry.id)],
        &format!(
            " --reason <text> {} {}",
            crate::next_step::FLAGS,
            flag("session", &acting.name)
        ),
    );
    Err(Error::new(
        ErrorCode::InvalidInput,
        format!(
            "{} is finished in '{}', and its deadline stays in its history as met or missed; to {what} it, reopen it first with {}",
            entry.id,
            entry.status,
            code_span(&reopen)
        ),
    )
    .with_details(json!({"entry": entry.id, "status": entry.status})))
}

fn write(
    conn: &Connection,
    acting: &Session,
    entry: &Entry,
    at: Option<&str>,
    reason: Option<&Reason>,
) -> Result<Entry> {
    conn.execute(
        "UPDATE entries SET deadline_at = ?2 WHERE id = ?1",
        params![entry.row, at],
    )?;
    version::write_version_with(
        conn,
        entry.row,
        acting.id,
        VersionNote {
            reason: reason.map(Reason::as_str),
            also_changed: &[],
        },
    )?;
    entry::load(conn, entry.row)
}

/// One of a session's unfinished entries whose deadline is near or passed,
/// as `session resume` and `session show` list it (FR-018).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Upcoming {
    pub entry: String,
    pub title: String,
    pub session: String,
    pub deadline_at: String,
    pub deadline_state: Option<DeadlineState>,
    pub next_step: Option<String>,
    pub next_by: Option<NextBy>,
}

/// The entries of `unfinished` whose deadline is near or passed, soonest
/// first.
pub(crate) fn upcoming(unfinished: &[entry::EntrySummary]) -> Vec<Upcoming> {
    let mut upcoming: Vec<Upcoming> = unfinished
        .iter()
        .filter(|entry| {
            matches!(
                entry.deadline_state,
                Some(DeadlineState::Near | DeadlineState::Passed)
            )
        })
        .filter_map(|entry| {
            Some(Upcoming {
                entry: entry.id.clone(),
                title: entry.title.clone(),
                session: entry.session.clone(),
                deadline_at: entry.deadline_at.clone()?,
                deadline_state: entry.deadline_state,
                next_step: entry.next_step.clone(),
                next_by: entry.next_by,
            })
        })
        .collect();
    upcoming.sort_by(|a, b| a.deadline_at.cmp(&b.deadline_at));
    upcoming
}
