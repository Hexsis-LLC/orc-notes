//! Sessions: one orchestrator's body of work in a workspace, recording its
//! harness (spec FR-007 to FR-011), and the events that record each change
//! to a session with its reason (ADR 0005). Closing checks entries and fog,
//! so it lives beside them.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::instruction::{self, Moment};
use crate::renamed::shell_word;
use crate::types::{Reason, UserSaid, validate_name};
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::{Value, json};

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
    /// The machine it runs on, or `None` when none is recorded: then it
    /// runs on the machine whose database holds it (sync-service FR-029).
    pub machine: Option<crate::machine::MachineRef>,
}

const SELECT: &str = "SELECT s.id, s.workspace_id, s.name, s.harness, s.write_count, s.created_at,
        s.last_activity_at, s.closed_at, s.deleted_at,
        (SELECT COUNT(*) FROM entries e JOIN statuses st ON st.id = e.status_id
          WHERE e.session_id = s.id AND e.deleted_at IS NULL AND st.status_group != 'done'),
        (SELECT COUNT(*) FROM fog_items f WHERE f.session_id = s.id AND f.resolution IS NULL),
        (SELECT m.gid FROM machines m WHERE m.id = s.machine_id),
        (SELECT m.name FROM machines m WHERE m.id = s.machine_id)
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
        machine: row
            .get::<_, Option<String>>(11)?
            .zip(row.get::<_, Option<String>>(12)?)
            .map(|(id, name)| crate::machine::MachineRef { id, name }),
    })
}

fn not_found(name: &str) -> Error {
    Error::new(
        ErrorCode::SessionNotFound,
        format!(
            "no session is named '{name}' in this workspace; run `orcnotes session list --all`"
        ),
    )
}

/// Loads a session by its row ID.
pub fn get(conn: &Connection, id: i64) -> Result<Session> {
    Ok(conn.query_row(&format!("{SELECT} WHERE s.id = ?1"), [id], from_row)?)
}

/// Finds a session that isn't deleted, by its exact name, including case
/// (spec FR-034). A name that differs only in case is refused with
/// `SESSION_NOT_FOUND`, naming the stored spelling in the message and
/// `details.did_you_mean`. A deleted session's name isn't found, and the
/// refusal says to restore it.
pub fn find(conn: &Connection, workspace: &Workspace, name: &str) -> Result<Session> {
    if let Some(found) = conn
        .query_row(
            &format!("{SELECT} WHERE s.workspace_id = ?1 AND s.name = ?2 AND s.deleted_at IS NULL"),
            params![workspace.id, name],
            from_row,
        )
        .optional()?
    {
        return Ok(found);
    }
    if let Some(stored) = find_ignoring_case(conn, workspace, name)? {
        return Err(Error::new(
            ErrorCode::SessionNotFound,
            format!(
                "no session is named '{name}'; names match exactly, including case: did you mean '{}'?",
                stored.name
            ),
        )
        .with_details(json!({"session": name, "did_you_mean": stored.name})));
    }
    let deleted: Option<String> = conn
        .query_row(
            "SELECT name FROM sessions WHERE workspace_id = ?1 AND name = ?2
               AND deleted_at IS NOT NULL ORDER BY deleted_at DESC, id DESC LIMIT 1",
            params![workspace.id, name],
            |row| row.get(0),
        )
        .optional()?;
    Err(match deleted {
        Some(deleted) => Error::new(
            ErrorCode::SessionNotFound,
            format!(
                "the session '{deleted}' is deleted, so nothing names it; run `orcnotes session restore {deleted} --reason <text>` first"
            ),
        )
        .with_details(json!({"session": deleted, "deleted": true})),
        None => not_found(name),
    })
}

/// The session that isn't deleted whose name matches `name` ignoring case,
/// which a new or restored session may not share: live session names are
/// unique regardless of case (ADR 0002).
pub fn find_ignoring_case(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
) -> Result<Option<Session>> {
    Ok(conn
        .query_row(
            &format!(
                "{SELECT} WHERE s.workspace_id = ?1 AND s.name = ?2 COLLATE NOCASE AND s.deleted_at IS NULL"
            ),
            params![workspace.id, name],
            from_row,
        )
        .optional()?)
}

/// The row ID of the session a filter names, or `None` for no filter: a
/// name that isn't found is refused (spec FR-031).
pub fn filter_row(
    conn: &Connection,
    workspace: &Workspace,
    name: Option<&str>,
) -> Result<Option<i64>> {
    name.map(|name| find(conn, workspace, name).map(|found| found.id))
        .transpose()
}

/// Finds the open session a write acts in, refusing a closed one.
pub fn acting(conn: &Connection, workspace: &Workspace, name: &str) -> Result<Session> {
    let session = find(conn, workspace, name)?;
    if session.state == SessionState::Closed {
        return Err(Error::new(
            ErrorCode::SessionClosed,
            format!(
                "the session '{name}' is closed; run `orcnotes session reopen {name}` to write to it"
            ),
        ));
    }
    Ok(session)
}

/// Starts a new session with its harness, built in or registered
/// ([`crate::harness`]), and makes
/// its start instructions pending. Refused with `STALE_SESSIONS` while
/// another session of the workspace is stale (spec FR-041), and with
/// `SESSION_EXISTS` while a session, live or deleted, holds the name ignoring
/// case: a new session never shadows a deleted one, which `restore` could
/// then not reach (spec FR-014). When several deleted sessions share the
/// name ignoring case, which only data from before this rule can hold, the
/// refusal keeps `details.deleted: true`, lists each, oldest deletion first,
/// in `details.deleted_sessions` as `{session, deleted_at, entry_count}`
/// with its stored name, and advises one `restore --deleted-at` per item.
pub fn start(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    harness: &str,
) -> Result<Session> {
    validate_name(name, "session name")?;
    crate::harness::check(conn, harness)?;
    crate::staleness::ensure_no_stale_sessions(conn, workspace, None)?;
    if let Some(other) = find_ignoring_case(conn, workspace, name)? {
        let other = other.name;
        return Err(Error::new(
            ErrorCode::SessionExists,
            format!(
                "a session named '{other}' already exists, and names are unique regardless of case; run `orcnotes session resume {other} --harness {harness}` to continue it"
            ),
        ));
    }
    match deleted_sessions(conn, workspace, name, NameMatch::IgnoringCase)?.as_slice() {
        [] => {}
        [deleted] => {
            let deleted = &deleted.name;
            return Err(Error::new(
                ErrorCode::SessionExists,
                format!(
                    "a deleted session is named '{deleted}', and names are unique regardless of case, deleted sessions included; run `orcnotes session restore {deleted} --reason <text>` to bring it back, or start the session under another name"
                ),
            )
            .with_details(json!({"session": deleted, "deleted": true})));
        }
        candidates => {
            let latest = &candidates[candidates.len() - 1].name;
            return Err(Error::new(
                ErrorCode::SessionExists,
                shared_name_advice(name, candidates),
            )
            .with_details(json!({
                "session": latest,
                "deleted": true,
                "deleted_sessions": candidates
                    .iter()
                    .map(|candidate| json!({
                        "session": candidate.name,
                        "deleted_at": candidate.deleted_at,
                        "entry_count": candidate.entry_count,
                    }))
                    .collect::<Vec<_>>(),
            })));
        }
    }
    let now = clock::now();
    // The machine it runs on, when this one is connected; none otherwise.
    let machine = crate::machine::this_machine(conn)?;
    conn.execute(
        "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at, machine_id)
         VALUES (?1, ?2, ?3, ?4, ?4, ?5)",
        params![workspace.id, name, harness, now, machine],
    )?;
    let id = conn.last_insert_rowid();
    record_event(conn, id, EventKind::Started, None, start_details(0))?;
    started(conn, workspace, id)
}

/// Loads a session that just started, resumed, or reopened, and makes its
/// start instructions pending (ADR 0006).
fn started(conn: &Connection, workspace: &Workspace, id: i64) -> Result<Session> {
    let session = get(conn, id)?;
    instruction::make_pending(conn, workspace, &session, Moment::Start)?;
    Ok(session)
}

/// The longest gap between two counted session writes that adds to the
/// session's active time (retro-findings FR-121).
pub const ACTIVE_GAP_CAP_SECS: i64 = 300;

/// How the agent answered a context check (retro-findings FR-123).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckAnswer {
    /// Every standing instruction is in the agent's context.
    HaveAll,
    /// The listed instructions weren't, and were printed in full.
    Missing,
    /// Every instruction was printed in full.
    Reload,
}

impl CheckAnswer {
    pub fn as_str(self) -> &'static str {
        match self {
            CheckAnswer::HaveAll => "have-all",
            CheckAnswer::Missing => "missing",
            CheckAnswer::Reload => "reload",
        }
    }
}

/// Clears the session's context check (retro-findings FR-123): records a
/// `context_checked` event with its write count and the answer, which the
/// check counts its writes from, and resets its active time. It counts no
/// write and makes no instruction pending.
pub fn record_check(
    conn: &Connection,
    session: &Session,
    answer: CheckAnswer,
    missing: &[String],
) -> Result<()> {
    reset_active_time(conn, session.id)?;
    let mut details = json!({ START_WRITE_COUNT: session.write_count });
    details["answer"] = json!(answer.as_str());
    if !missing.is_empty() {
        details["missing"] = json!(missing);
    }
    record_event(
        conn,
        session.id,
        EventKind::ContextChecked,
        None,
        Some(details),
    )
}

/// Resets the session's active time, at its start, resume, reopen, or
/// context check (retro-findings FR-121).
pub(crate) fn reset_active_time(conn: &Connection, session_id: i64) -> Result<()> {
    conn.execute(
        "UPDATE sessions SET context_active_secs = 0, context_last_write_at = NULL WHERE id = ?1",
        [session_id],
    )?;
    Ok(())
}

/// A harness change a resume recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HarnessChange {
    pub from: String,
    pub to: String,
}

/// Resumes an open session, recording a new harness when given, and records
/// a `resumed` event, after a `harness_changed` one when the harness changed,
/// and makes the start instructions of its harness pending.
/// It needs the harness it runs in now, refused with `HARNESS_REQUIRED`
/// without one except on a replay, which keeps the session's (ADR 0026). Refused
/// with `STALE_SESSIONS` while another session of the workspace is stale;
/// the session being resumed doesn't count (spec FR-041).
pub fn resume(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    harness: Option<&str>,
) -> Result<(Session, Option<HarnessChange>)> {
    resume_with(conn, workspace, name, harness, None, false)
}

/// Resumes a session as [`resume`] does, with `reason`, why it resumes,
/// kept on its `resumed` event. A resume on a machine that links the
/// workspace of a session that runs on another machine moves the session
/// here, and needs the reason (`REASON_REQUIRED`); the event also keeps the
/// machine it moved to (sync-service FR-021). Whether it moves is judged
/// once, by the machine that writes it, and a replay takes `replayed_move`,
/// what the operation recorded, so every machine agrees on where it runs. A
/// resume that doesn't move the session is judged as any write in it is.
pub fn resume_with(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    harness: Option<&str>,
    reason: Option<&Reason>,
    replayed_move: bool,
) -> Result<(Session, Option<HarnessChange>)> {
    let session = find(conn, workspace, name)?;
    if session.state == SessionState::Closed {
        return Err(Error::new(
            ErrorCode::SessionClosed,
            format!("the session '{name}' is closed; run `orcnotes session reopen {name}` first"),
        ));
    }
    let replaying = crate::sync::scope::replaying();
    let moves = if replaying {
        replayed_move
    } else {
        !runs_here(conn, &session)?
    };
    if moves && reason.is_none() && !replaying {
        let machine = session
            .machine
            .as_ref()
            .map_or("another machine", |machine| machine.name.as_str());
        return Err(Error::new(
            ErrorCode::ReasonRequired,
            format!(
                "the session '{}' runs on {machine}; moving it to this machine needs a reason: run {}, with the harness you run in here",
                session.name,
                move_command(&session.name),
            ),
        )
        .with_details(json!({"session": session.name, "machine": machine})));
    }
    // A resume the old machine wrote before it learned of a move, with a
    // reason or not, is refused on replay as any other write of it is.
    if !moves {
        ensure_on_this_machine(conn, &session)?;
    }
    match harness {
        Some(harness) => crate::harness::check(conn, harness)?,
        // An older build recorded `session.resume` without a harness, and its
        // replay keeps the session's (ADR 0026).
        None if crate::sync::scope::replaying() => {}
        None => {
            let harnesses = crate::harness::accepted_ids(conn)?;
            // A recorded harness this machine doesn't accept any more would
            // be refused, so the advice offers it only while it is accepted
            // (review round 1 of #205).
            let recorded = if harnesses.contains(&session.harness) {
                format!(
                    "It recorded {}; if you still run there, run `orcnotes session resume {} --harness {}`, otherwise pass the harness you run in now",
                    session.harness, session.name, session.harness,
                )
            } else {
                format!(
                    "It recorded {}, which this machine doesn't accept any more; pass the harness you run in now",
                    session.harness,
                )
            };
            return Err(Error::new(
                ErrorCode::HarnessRequired,
                format!(
                    "resuming the session '{}' needs --harness, the harness you run in now: one of {}. {recorded}",
                    session.name,
                    harnesses.join(", "),
                ),
            )
            .with_details(json!({
                "session": session.name,
                "recorded": session.harness,
                "harnesses": harnesses,
            })));
        }
    }
    crate::staleness::ensure_no_stale_sessions(conn, workspace, Some(session.id))?;
    conn.execute(
        "UPDATE sessions SET harness = COALESCE(?2, harness), last_activity_at = ?3 WHERE id = ?1",
        params![session.id, harness, clock::now()],
    )?;
    // Moved, it runs on the machine that writes.
    let moved_to = match moves {
        true => crate::machine::this_machine(conn)?,
        false => None,
    };
    if let Some(row) = moved_to {
        conn.execute(
            "UPDATE sessions SET machine_id = ?2 WHERE id = ?1",
            params![session.id, row],
        )?;
    }
    let change = harness
        .filter(|harness| *harness != session.harness)
        .map(|harness| HarnessChange {
            from: session.harness.clone(),
            to: harness.to_owned(),
        });
    if let Some(change) = &change {
        record_event(
            conn,
            session.id,
            EventKind::HarnessChanged,
            None,
            Some(json!({"from": change.from, "to": change.to})),
        )?;
    }
    reset_active_time(conn, session.id)?;
    let mut details = start_details(session.write_count);
    if let (Some(row), Some(Value::Object(map))) = (moved_to, details.as_mut()) {
        let gid: String = conn.query_row("SELECT gid FROM machines WHERE id = ?1", [row], |r| {
            r.get(0)
        })?;
        map.insert(
            MOVED_TO.to_owned(),
            json!({"id": gid, "name": crate::machine::name_of(conn, row)?}),
        );
    }
    record_event(
        conn,
        session.id,
        EventKind::Resumed,
        reason.map(Reason::as_str),
        details,
    )?;
    Ok((started(conn, workspace, session.id)?, change))
}

/// The key of a `resumed` event's details naming the machine the resume
/// moved the session to, `{id, name}`.
pub(crate) const MOVED_TO: &str = "moved_to";

/// Whether the session runs on this machine: it names none, so it runs on
/// the machine whose database holds it; or it names one of this machine's
/// identities. A machine that never connected has no other.
pub fn runs_here(conn: &Connection, session: &Session) -> Result<bool> {
    is_here(
        conn,
        session.machine.as_ref().map(|machine| machine.id.as_str()),
    )
}

/// The global ID of the session of row `session_id`: what this machine keeps
/// about it in `sync_state` is named by.
pub(crate) fn gid(conn: &Connection, session_id: i64) -> Result<String> {
    Ok(conn.query_row(
        "SELECT gid FROM sessions WHERE id = ?1",
        [session_id],
        |row| row.get(0),
    )?)
}

/// Whether a session on the machine `gid`, or on none, runs on this
/// machine, as [`runs_here`] judges it.
pub fn is_here(conn: &Connection, gid: Option<&str>) -> Result<bool> {
    // Unless workspaces are shared, only the machine a session runs on
    // writes in it.
    if !crate::sync::SHARING {
        return Ok(true);
    }
    let Some(gid) = gid else {
        return Ok(true);
    };
    if crate::sync::scope::writer().is_some_and(|writer| writer.this.gid == gid) {
        return Ok(true);
    }
    let (this, identities, mine): (bool, bool, bool) = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sync_state WHERE key = 'this_machine'),
                EXISTS (SELECT 1 FROM sync_state WHERE key LIKE 'identity:%'),
                EXISTS (SELECT 1 FROM sync_state
                         WHERE (key = 'this_machine' AND value = ?1) OR key = ?2)",
        params![gid, crate::sync::identity::key(gid)],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    Ok(mine || !(this || identities))
}

/// Refuses a write in `session`, or `session keep`, `close`, `reopen`, or
/// `delete` on it, with `SESSION_ON_OTHER_MACHINE` while it runs on
/// another machine, naming that machine and the resume that moves it here
/// (sync-service FR-021). A replay is refused only when a resume moved the
/// session to the machine it runs on and another machine wrote: a write
/// that machine queued before it learned of the move, which becomes a sync
/// conflict. A machine removed and added again writes in its own sessions
/// under its new identity, so a session no resume moved isn't judged again,
/// and is the machine a resume moved a session to under its old one (issue
/// #235).
pub fn ensure_on_this_machine(conn: &Connection, session: &Session) -> Result<()> {
    if !crate::sync::SHARING {
        return Ok(());
    }
    let Some(machine) = &session.machine else {
        return Ok(());
    };
    let elsewhere = if crate::sync::scope::replaying() {
        let Some(writer) = crate::sync::scope::writer() else {
            return Ok(());
        };
        !crate::sync::identity::same_machine(conn, &writer.this.gid, &machine.id)?
            && moved_to(conn, session.id, &machine.id)?
    } else {
        !runs_here(conn, session)? || moved_to_former(conn, session.id, &machine.id)?
    };
    if !elsewhere {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::SessionOnOtherMachine,
        format!(
            "the session '{}' runs on {}, so only {} writes in it; run this there, or ask the agent working on {}; to carry the session on here instead, run {}",
            session.name,
            machine.name,
            machine.name,
            machine.name,
            move_command(&session.name),
        ),
    )
    .with_details(json!({"session": session.name, "machine": machine.name})))
}

/// The resume that moves the session `name` here, as a code span that
/// runs as printed whatever the name holds (review round 1 of #234, L1).
fn move_command(name: &str) -> String {
    crate::renamed::code_span(&crate::renamed::command(
        "orcnotes session resume",
        &[crate::renamed::Arg::Name(name)],
        " --reason <why> --harness <harness>",
    ))
}

/// Whether a resume moved the session `session_id` to `gid`, an earlier
/// identity of this machine on the service it's on now that doesn't
/// resolve to this one: the service still listed it when this machine
/// connected afresh. Every other machine takes a write in the session from
/// this identity as another machine's, so this machine refuses it too
/// (round 1 of #245's review, M1).
fn moved_to_former(conn: &Connection, session_id: i64, gid: &str) -> Result<bool> {
    let this: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [crate::instruction::THIS_MACHINE],
            |row| row.get(0),
        )
        .optional()?;
    let Some(this) = this.filter(|this| this != gid) else {
        return Ok(false);
    };
    let service = crate::sync::identity::service_of(conn, &this)?;
    if service.is_none() || crate::sync::identity::service_of(conn, gid)? != service {
        return Ok(false);
    }
    Ok(!crate::sync::identity::same_machine(conn, &this, gid)? && moved_to(conn, session_id, gid)?)
}

/// Whether a resume moved the session `session_id` to the machine `gid`.
fn moved_to(conn: &Connection, session_id: i64, gid: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM session_events
                         WHERE session_id = ?1 AND kind = 'resumed'
                           AND json_extract(details, '$.moved_to.id') = ?2)",
        params![session_id, gid],
        |row| row.get(0),
    )?)
}

/// A move between harnesses, from a `harness_changed` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HarnessMove {
    pub from: String,
    pub to: String,
    pub at: String,
}

/// Every move of `session` between harnesses, newest first (the track
/// `session-overview-harness`, FR-018).
pub fn harness_moves(conn: &Connection, session: &Session) -> Result<Vec<HarnessMove>> {
    let mut stmt = conn.prepare(
        "SELECT json_extract(details, '$.from'), json_extract(details, '$.to'), at
           FROM session_events
          WHERE session_id = ?1 AND kind = 'harness_changed'
          ORDER BY id DESC",
    )?;
    let rows = stmt.query_map([session.id], |row| {
        Ok(HarnessMove {
            from: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
            to: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            at: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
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

/// Reopens a closed session, keeping the reason on its `reopened` event.
/// Reopening counts as a start, so its start instructions become pending.
pub fn reopen(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    reason: &Reason,
) -> Result<Session> {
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
    reset_active_time(conn, session.id)?;
    record_event(
        conn,
        session.id,
        EventKind::Reopened,
        Some(reason.as_str()),
        start_details(session.write_count),
    )?;
    started(conn, workspace, session.id)
}

/// The command that deletes the session `name`, a shell word, as advice gives
/// it. Whatever gives it says to ask the user first (prune-old-work FR-012).
pub(crate) fn delete_advice(name: &str) -> String {
    format!("`orcnotes session delete {name} --user-said \"<their words>\" --reason <text>`")
}

/// The reason a deleted session's event keeps: `reason`, then the user's
/// words. They go in one text, so the operation is the one older machines
/// read (prune-old-work FR-012, NFR-003).
pub fn deleted_reason(reason: &str, user_said: &str) -> String {
    format!("{reason} (the user said: \"{user_said}\")")
}

/// Deletes a closed session, hiding it and its entries until restored, and
/// keeps the reason with the user's words on its `deleted` event. An agent
/// deletes a session only with those words, so it's refused without them,
/// except on a replay, whose reason already holds them (prune-old-work
/// FR-012, NFR-005).
pub fn delete(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    reason: &Reason,
    user_said: Option<&UserSaid>,
) -> Result<Session> {
    let session = find(conn, workspace, name)?;
    if session.state != SessionState::Closed {
        return Err(Error::new(
            ErrorCode::SessionOpen,
            format!("the session '{name}' is open; close it before you delete it"),
        ));
    }
    let reason = match user_said {
        Some(words) => deleted_reason(reason.as_str(), words.as_str()),
        None if crate::sync::scope::replaying() => reason.as_str().to_owned(),
        None => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "only the user decides to delete a session, so ask them first whether to delete '{name}'; only if they say yes, run {}",
                    delete_advice(&shell_word(name))
                ),
            )
            .with_details(json!({"session": session.name})));
        }
    };
    conn.execute(
        "UPDATE sessions SET deleted_at = ?2 WHERE id = ?1",
        params![session.id, clock::now()],
    )?;
    record_event(conn, session.id, EventKind::Deleted, Some(&reason), None)?;
    get(conn, session.id)
}

/// Restores the deleted session with this exact name, as closed, and keeps
/// the reason on its `restored` event. `deleted_at` picks one by its stored
/// deletion time, matched exactly. Without it, several deleted sessions of
/// the name, which only data from before `start` refused a deleted
/// session's name can hold, are refused with `INVALID_INPUT`, listing each
/// one's deletion time in `details.deleted` (spec FR-014). A time that
/// matches several of them is refused with `INVALID_INPUT` too, never
/// picking one silently: see [`deletion_time_tie`].
pub fn restore(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    deleted_at: Option<&str>,
    reason: &Reason,
) -> Result<Session> {
    let candidates = deleted_sessions(conn, workspace, name, NameMatch::Exact)?;
    if candidates.is_empty() {
        return Err(deleted_not_found(conn, workspace, name));
    }
    let chosen = match deleted_at {
        Some(time) => {
            let matching: Vec<&DeletedSession> = candidates
                .iter()
                .filter(|candidate| candidate.deleted_at == time)
                .collect();
            match matching.as_slice() {
                [] => {
                    return Err(Error::new(
                        ErrorCode::SessionNotFound,
                        format!(
                            "no deleted session named '{name}' was deleted at {time}; pass --deleted-at with one of {}",
                            deletion_times(&candidates)
                        ),
                    )
                    .with_details(json!({"session": name, "deleted": candidates})));
                }
                [only] => *only,
                tied => return Err(deletion_time_tie(name, time, tied)),
            }
        }
        None if candidates.len() > 1 => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{} deleted sessions are named '{name}', deleted at {}; pick one with `orcnotes session restore {} --deleted-at <time> --reason <text>`, passing one of those times",
                    candidates.len(),
                    deletion_times(&candidates),
                    shell_word(name)
                ),
            )
            .with_details(json!({"session": name, "deleted": candidates})));
        }
        None => &candidates[0],
    };
    if let Some(other) = find_ignoring_case(conn, workspace, name)? {
        let other = other.name;
        let quoted = shell_word(&other);
        return Err(Error::new(
            ErrorCode::SessionExists,
            format!(
                "another session named '{other}' exists, and names are unique regardless of case; to restore this one, ask the user whether to delete that one; if so, run `orcnotes session close {quoted}` if it is open and {}, then `orcnotes session restore {} --deleted-at {} --reason <text>`",
                delete_advice(&quoted),
                shell_word(name),
                chosen.deleted_at
            ),
        )
        .with_details(json!({"session": other, "deleted_at": chosen.deleted_at})));
    }
    let id = chosen.id;
    conn.execute("UPDATE sessions SET deleted_at = NULL WHERE id = ?1", [id])?;
    record_event(conn, id, EventKind::Restored, Some(reason.as_str()), None)?;
    get(conn, id)
}

/// A deleted session a restore may pick, as its refusals list it.
#[derive(Debug, Serialize)]
struct DeletedSession {
    #[serde(skip)]
    id: i64,
    #[serde(skip)]
    name: String,
    #[serde(skip)]
    harness: String,
    #[serde(skip)]
    created_at: String,
    deleted_at: String,
    entry_count: i64,
}

/// How a lookup of deleted sessions compares their names.
#[derive(Clone, Copy)]
enum NameMatch {
    /// The name exactly, as `restore` takes it.
    Exact,
    /// The name ignoring case, as names are reserved.
    IgnoringCase,
}

/// The deleted sessions whose name matches `name`, oldest deletion first.
fn deleted_sessions(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    name_match: NameMatch,
) -> Result<Vec<DeletedSession>> {
    let collate = match name_match {
        NameMatch::Exact => "",
        NameMatch::IgnoringCase => " COLLATE NOCASE",
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT s.id, s.name, s.harness, s.created_at, s.deleted_at,
            (SELECT COUNT(*) FROM entries e WHERE e.session_id = s.id AND e.deleted_at IS NULL)
         FROM sessions s WHERE s.workspace_id = ?1 AND s.name = ?2{collate}
           AND s.deleted_at IS NOT NULL
         ORDER BY s.deleted_at, s.id"
    ))?;
    let rows = stmt.query_map(params![workspace.id, name], |row| {
        Ok(DeletedSession {
            id: row.get(0)?,
            name: row.get(1)?,
            harness: row.get(2)?,
            created_at: row.get(3)?,
            deleted_at: row.get(4)?,
            entry_count: row.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The advice of `start`'s refusal when several deleted sessions hold
/// `name` ignoring case, `candidates`, oldest deletion first: one restore
/// command per session that `--deleted-at` can pick, and a sentence for each
/// group sharing a stored name and deletion time, which no command can pick
/// from (see [`deletion_time_tie`]), so the count and the commands agree.
fn shared_name_advice(name: &str, candidates: &[DeletedSession]) -> String {
    let mut commands = Vec::new();
    let mut ties = Vec::new();
    let mut seen: Vec<(&str, &str)> = Vec::new();
    for candidate in candidates {
        let key = (candidate.name.as_str(), candidate.deleted_at.as_str());
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let tied = candidates
            .iter()
            .filter(|other| {
                other.name == candidate.name && other.deleted_at == candidate.deleted_at
            })
            .count();
        if tied == 1 {
            commands.push(format!(
                "`orcnotes session restore {} --deleted-at {} --reason <text>`",
                shell_word(&candidate.name),
                candidate.deleted_at
            ));
        } else {
            ties.push(format!(
                "{tied} of them, named '{}', were deleted at {} together, so no command restores one of them by its deletion time: restoring one of those needs the user",
                candidate.name, candidate.deleted_at
            ));
        }
    }
    let mut parts = vec![format!(
        "{} deleted sessions hold the name '{name}' ignoring case, and names are unique regardless of case, deleted sessions included",
        candidates.len()
    )];
    if !commands.is_empty() {
        parts.push(format!(
            "pick one and run its command to bring it back: {}",
            commands.join(", ")
        ));
    }
    parts.extend(ties);
    parts.push("or start the session under another name".to_owned());
    parts.join("; ")
}

/// The refusal for a `restore --deleted-at` whose time matches several
/// deleted sessions of the name, `tied`. No flag tells them apart, so an
/// agent can't pick one: the refusal lists each with its harness, start
/// time, and entry count in `details.tied_sessions` and says to ask the user.
fn deletion_time_tie(name: &str, time: &str, tied: &[&DeletedSession]) -> Error {
    let described: Vec<String> = tied
        .iter()
        .map(|session| {
            format!(
                "one started at {} in {} holding {} entries",
                session.created_at, session.harness, session.entry_count
            )
        })
        .collect();
    Error::new(
        ErrorCode::InvalidInput,
        format!(
            "{} deleted sessions named '{name}' were deleted at {time}, so --deleted-at can't pick one of them: {}; no command tells them apart, so this needs the user: tell them about these sessions and ask how to go on",
            tied.len(),
            described.join("; ")
        ),
    )
    .with_details(json!({
        "session": name,
        "deleted_at": time,
        "tied_sessions": tied
            .iter()
            .map(|session| json!({
                "session": session.name,
                "deleted_at": session.deleted_at,
                "harness": session.harness,
                "created_at": session.created_at,
                "entry_count": session.entry_count,
            }))
            .collect::<Vec<_>>(),
    }))
}

/// The deletion times of `candidates`, joined for a message.
fn deletion_times(candidates: &[DeletedSession]) -> String {
    candidates
        .iter()
        .map(|candidate| candidate.deleted_at.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The refusal for a restore that names no deleted session: one that
/// differs only in case names the stored spelling (spec FR-034).
fn deleted_not_found(conn: &Connection, workspace: &Workspace, name: &str) -> Error {
    let stored: Option<String> = conn
        .query_row(
            "SELECT name FROM sessions WHERE workspace_id = ?1 AND name = ?2 COLLATE NOCASE
               AND deleted_at IS NOT NULL ORDER BY deleted_at DESC, id DESC LIMIT 1",
            params![workspace.id, name],
            |row| row.get(0),
        )
        .ok();
    match stored {
        Some(stored) => Error::new(
            ErrorCode::SessionNotFound,
            format!(
                "no deleted session is named '{name}'; names match exactly, including case: did you mean '{stored}'?"
            ),
        )
        .with_details(json!({"session": name, "did_you_mean": stored})),
        None => Error::new(
            ErrorCode::SessionNotFound,
            format!("no deleted session is named '{name}'"),
        ),
    }
}

/// Keeps a stale session on purpose, with why, without counting a write. An
/// open one's idle time restarts (spec FR-041); a closed one isn't stale
/// again unless it's reopened (prune-old-work FR-011). It records a `kept`
/// event, unless the keep stays on this machine
/// ([`crate::staleness::keep_stays_here`]). A session that isn't stale is
/// refused with `NO_CHANGE`.
pub fn keep(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    reason: &Reason,
) -> Result<Session> {
    let session = find(conn, workspace, name)?;
    let replaying = crate::sync::scope::replaying();
    if session.state == SessionState::Closed && replaying {
        return Err(Error::new(
            ErrorCode::SessionClosed,
            format!("the session '{}' is closed", session.name),
        ));
    }
    let stale = crate::staleness::stale_sessions(conn, workspace, None)?;
    if !stale.iter().any(|item| item.name == session.name) {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "the session '{}' isn't stale, so there's nothing to keep; nothing changed",
                session.name
            ),
        )
        .with_details(json!({"session": session.name})));
    }
    if !replaying && crate::staleness::keep_stays_here(conn, workspace.id, &session.name)? {
        crate::staleness::keep_here(conn, &session, reason)?;
    } else {
        if !replaying {
            crate::staleness::forget_keep_here(conn, &session)?;
        }
        record_event(
            conn,
            session.id,
            EventKind::Kept,
            Some(reason.as_str()),
            None,
        )?;
    }
    get(conn, session.id)
}

/// Counts one write in a session and returns its new write count. The
/// write adds to the session's active time the time since its previous
/// counted write, or since its latest start, resume, reopen, or context
/// check for the first write after one, capped at
/// [`ACTIVE_GAP_CAP_SECS`], so a long wait between writes counts as a few
/// minutes at most (retro-findings FR-121). The write's own time is used,
/// so a replay reproduces it.
pub fn record_write(conn: &Connection, session_id: i64) -> Result<i64> {
    Ok(conn.query_row(
        "UPDATE sessions SET write_count = write_count + 1, last_activity_at = ?2,
                context_active_secs = context_active_secs + MIN(?3, MAX(0, CAST(ROUND(
                    (julianday(?2) - julianday(COALESCE(context_last_write_at,
                        (SELECT at FROM session_events
                          WHERE session_id = ?1
                            AND kind IN ('started', 'resumed', 'reopened', 'context_checked')
                          ORDER BY id DESC LIMIT 1),
                        ?2))) * 86400) AS INTEGER))),
                context_last_write_at = ?2
          WHERE id = ?1 RETURNING write_count",
        params![session_id, clock::now(), ACTIVE_GAP_CAP_SECS],
        |row| row.get(0),
    )?)
}

/// The kind of a session event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Started,
    Resumed,
    HarnessChanged,
    Closed,
    Reopened,
    Deleted,
    Restored,
    Kept,
    /// The agent answered the session's context check with `session check`
    /// (retro-findings FR-123).
    ContextChecked,
}

impl EventKind {
    /// The stored and JSON form, such as `harness_changed`.
    pub fn as_str(self) -> &'static str {
        match self {
            EventKind::Started => "started",
            EventKind::Resumed => "resumed",
            EventKind::HarnessChanged => "harness_changed",
            EventKind::Closed => "closed",
            EventKind::Reopened => "reopened",
            EventKind::Deleted => "deleted",
            EventKind::Restored => "restored",
            EventKind::Kept => "kept",
            EventKind::ContextChecked => "context_checked",
        }
    }

    /// The readable form, such as `harness changed`.
    pub fn label(self) -> &'static str {
        match self {
            EventKind::HarnessChanged => "harness changed",
            EventKind::ContextChecked => "context checked",
            other => other.as_str(),
        }
    }

    fn parse(text: &str) -> EventKind {
        match text {
            "started" => EventKind::Started,
            "resumed" => EventKind::Resumed,
            "harness_changed" => EventKind::HarnessChanged,
            "closed" => EventKind::Closed,
            "reopened" => EventKind::Reopened,
            "deleted" => EventKind::Deleted,
            "restored" => EventKind::Restored,
            "context_checked" => EventKind::ContextChecked,
            _ => EventKind::Kept,
        }
    }
}

/// One change to a session, with its reason (ADR 0005).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionEvent {
    /// The session the event is about.
    pub session: String,
    pub kind: EventKind,
    /// Why, for a change that needs a reason; null otherwise.
    pub reason: Option<String>,
    /// More about the change, such as a harness change's `{from, to}`.
    pub details: Option<Value>,
    /// The session that made the change.
    pub acting_session: Option<String>,
    pub at: String,
}

/// How many recent events a session's resume shows.
pub const RECENT_EVENTS: i64 = 10;

/// Records an event about `session_id`, made by that session itself, in the
/// caller's transaction.
pub(crate) fn record_event(
    conn: &Connection,
    session_id: i64,
    kind: EventKind,
    reason: Option<&str>,
    details: Option<Value>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO session_events (session_id, kind, reason, details, acting_session_id, at)
         VALUES (?1, ?2, ?3, ?4, ?1, ?5)",
        params![
            session_id,
            kind.as_str(),
            reason,
            details.map(|details| details.to_string()),
            clock::now()
        ],
    )?;
    Ok(())
}

const EVENT_SELECT: &str = "SELECT s.name, ev.kind, ev.reason, ev.details, a.name, ev.at
   FROM session_events ev
   JOIN sessions s ON s.id = ev.session_id
   LEFT JOIN sessions a ON a.id = ev.acting_session_id";

/// The key of a `started`, `resumed`, or `reopened` event's stored details
/// that keeps the session's write count at that moment, which an
/// `every:<N>/<duration>` instruction counts from the first time
/// (`instruction::make_pending`). It is bookkeeping, so reads leave it out.
pub(crate) const START_WRITE_COUNT: &str = "write_count";

/// The details a start, resume, or reopen event stores: the session's write
/// count then.
fn start_details(write_count: i64) -> Option<Value> {
    Some(json!({ START_WRITE_COUNT: write_count }))
}

fn event_from_row(row: &Row<'_>) -> rusqlite::Result<SessionEvent> {
    let kind: String = row.get(1)?;
    let details: Option<String> = row.get(3)?;
    let mut details: Option<Value> = details.and_then(|text| serde_json::from_str(&text).ok());
    if let Some(Value::Object(map)) = &mut details {
        map.remove(START_WRITE_COUNT);
        if map.is_empty() {
            details = None;
        }
    }
    Ok(SessionEvent {
        session: row.get(0)?,
        kind: EventKind::parse(&kind),
        reason: row.get(2)?,
        details,
        acting_session: row.get(4)?,
        at: row.get(5)?,
    })
}

/// A session's most recent events, newest first, at most `limit`.
pub fn recent_events(
    conn: &Connection,
    session: &Session,
    limit: i64,
) -> Result<Vec<SessionEvent>> {
    let mut stmt = conn.prepare(&format!(
        "{EVENT_SELECT} WHERE ev.session_id = ?1 ORDER BY ev.id DESC LIMIT ?2"
    ))?;
    let rows = stmt.query_map(params![session.id, limit], event_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The workspace's session events after the time `after`, newest first,
/// optionally only those about the session named `session`, which must
/// exist and not be deleted. Without a session, events about deleted
/// sessions are kept, since their deletion is one of them.
pub fn events_after(
    conn: &Connection,
    workspace: &Workspace,
    after: &str,
    session: Option<&str>,
) -> Result<Vec<SessionEvent>> {
    let session_row = filter_row(conn, workspace, session)?;
    let mut stmt = conn.prepare(&format!(
        "{EVENT_SELECT} WHERE s.workspace_id = ?1 AND COALESCE(ev.applied_at, ev.at) > ?2
           AND (?3 IS NULL OR s.id = ?3)
         ORDER BY ev.id DESC"
    ))?;
    let rows = stmt.query_map(params![workspace.id, after, session_row], event_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
