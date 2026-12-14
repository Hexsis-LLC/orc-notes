//! Staleness rules agents declare, and what they enforce: an entry left in a
//! status longer than its check-within rule is overdue and holds its
//! session's writes (spec FR-038 to FR-040), and an open session idle longer
//! than the workspace's idle-after rule is stale and holds starting and
//! resuming sessions (spec FR-041). Staleness is computed from the stored
//! times, never stored (ADR 0005).

use crate::clock;
use crate::entry::{self, EntrySummary, ListFilter};
use crate::error::{Error, ErrorCode, Result};
use crate::session::{self, Session};
use crate::types::StalenessRule;
use crate::version::entry_id;
use crate::workflow::stored_rule;
use crate::workspace::Workspace;
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::json;

/// An overdue entry, as `entry list --overdue` lists it: the entry, its
/// status's rule, and how many whole seconds past the rule it is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OverdueEntry {
    #[serde(flatten)]
    pub entry: EntrySummary,
    pub check_within: StalenessRule,
    /// Whole seconds past the rule: the time since the entry was last
    /// checked (its latest entry-level change or touch), less the rule.
    pub overdue_by: i64,
}

/// One overdue entry, as the stored rows give it.
struct Overdue {
    number: i64,
    title: String,
    status: String,
    rule: StalenessRule,
    overdue_by: i64,
}

/// The overdue entries of the workspace, or of the session `session_id`
/// when given: live entries outside the done group, in a status with a
/// check-within rule, last checked longer ago than the rule allows: its
/// staleness clock, `checked_at`, moves only on an entry-level change to it
/// or a touch, not on workflow-wide changes or links made from other
/// entries (ADR 0005, amended). Most
/// overdue first, then by entry number.
fn overdue(conn: &Connection, workspace_id: i64, session_id: Option<i64>) -> Result<Vec<Overdue>> {
    let mut stmt = conn.prepare_cached(concat!(
        "SELECT e.number, e.title, st.name, e.checked_at, st.check_within_secs, e.revisit_at,
                e.wake_on_id IS NOT NULL, ",
        crate::park::wake_ended_at!(),
        "
           FROM entries e
           JOIN statuses st ON st.id = e.status_id
           JOIN sessions s ON s.id = e.session_id
          WHERE e.workspace_id = ?1 AND (?2 IS NULL OR e.session_id = ?2)
            AND s.deleted_at IS NULL AND e.deleted_at IS NULL
            AND st.status_group != 'done' AND st.check_within_secs IS NOT NULL"
    ))?;
    let rows = stmt.query_map(params![workspace_id, session_id], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, Option<i64>>(4)?,
            crate::park::ParkTimes {
                revisit_at: row.get(5)?,
                wake_on: row.get(6)?,
                wake_ended_at: row.get(7)?,
            },
        ))
    })?;
    let mut found = Vec::new();
    for row in rows {
        let (number, title, status, checked_at, secs, park) = row?;
        // A parked entry isn't overdue, and once its park ends its rule
        // counts from the latest of its last check, its passed revisit
        // time, and its trigger's finish (retro-findings FR-034,
        // wake-triggers-deadlines FR-008, FR-010).
        if park.is_parked() {
            continue;
        }
        let since = park.counts_from(&checked_at);
        let (Some(rule), Some(age)) = (stored_rule(secs), clock::seconds_since(&since)) else {
            continue;
        };
        let overdue_by = age - rule.secs();
        if overdue_by > 0 {
            found.push(Overdue {
                number,
                title,
                status,
                rule,
                overdue_by,
            });
        }
    }
    found.sort_by(|a, b| {
        b.overdue_by
            .cmp(&a.overdue_by)
            .then(a.number.cmp(&b.number))
    });
    Ok(found)
}

/// The overdue entries that match `filter`, in the workspace or the
/// filter's session, most overdue first (spec FR-039). Every filter value
/// must name something that exists, as for [`entry::list`].
pub fn list_overdue(
    conn: &Connection,
    workspace: &Workspace,
    filter: &ListFilter,
) -> Result<Vec<OverdueEntry>> {
    let matching = entry::list(conn, workspace, filter)?;
    let session = crate::session::filter_row(conn, workspace, filter.session.as_deref())?;
    Ok(overdue(conn, workspace.id, session)?
        .into_iter()
        .filter_map(|item| {
            let id = entry_id(item.number);
            matching
                .iter()
                .find(|summary| summary.id == id)
                .map(|summary| OverdueEntry {
                    entry: summary.clone(),
                    check_within: item.rule,
                    overdue_by: item.overdue_by,
                })
        })
        .collect())
}

/// Whether `resolving`, the entry a resolving command acts on, is one of
/// the acting session's overdue entries. Such a write skips the checkpoint
/// hold as well as the overdue one: the overdue hold stops every other
/// write, the write that resolves an overdue entry no checkpoint item is
/// about would otherwise meet `CHECKPOINT_PENDING`, and an item only a write
/// settles, such as `next_step_missing`, would then hold the session for
/// good (ADR 0006).
pub(crate) fn resolves_overdue(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    resolving: Option<&str>,
) -> Result<bool> {
    let Some(number) = resolving.and_then(|id| entry::parse_id(id).ok()) else {
        return Ok(false);
    };
    Ok(overdue(conn, workspace.id, Some(acting.id))?
        .iter()
        .any(|item| item.number == number))
}

/// Refuses a session write with `ENTRIES_OVERDUE` while the acting session
/// holds an overdue entry, listing each (spec FR-040). `resolving` is the
/// entry an `entry status`, `entry workflow`, `entry move`, `entry next`, or
/// `entry touch` acts on: when it is one of the overdue entries, the write resolves it and
/// isn't held, so an agent can always clear the refusal one entry at a time
/// (ADR 0006). Called inside the write's transaction, after the pending
/// instructions and before the work, since it reads nothing the work
/// changes first.
pub fn ensure_none_overdue(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    resolving: Option<&str>,
) -> Result<()> {
    // Judged once, by the machine that wrote: a replay never refuses over it
    // (sync-service FR-019).
    if crate::sync::scope::replaying() {
        return Ok(());
    }
    let overdue = overdue(conn, workspace.id, Some(acting.id))?;
    if overdue.is_empty() {
        return Ok(());
    }
    let target = resolving.and_then(|id| entry::parse_id(id).ok());
    if target.is_some_and(|number| overdue.iter().any(|item| item.number == number)) {
        return Ok(());
    }
    let listed: Vec<String> = overdue
        .iter()
        .map(|item| {
            format!(
                "{} in '{}' (check within {}, overdue by {})",
                entry_id(item.number),
                item.status,
                item.rule,
                clock::span(item.overdue_by)
            )
        })
        .collect();
    let details: Vec<serde_json::Value> = overdue
        .iter()
        .map(|item| {
            json!({
                "id": entry_id(item.number),
                "title": item.title,
                "status": item.status,
                "check_within": item.rule,
                "overdue_by": item.overdue_by,
            })
        })
        .collect();
    Err(Error::new(
        ErrorCode::EntriesOverdue,
        format!(
            "the session '{0}' holds overdue entries: {1}; before any other write, resolve each: move it along its transitions (`orcnotes entry status <entry> <status> --next-step <text> --next-by <owner> --session {0}`, leaving out the next step for a done-group status), touch it with a note on where it stands (`orcnotes entry touch <entry> --note <text> --session {0}`), or move it to another session (`orcnotes entry move <entry> --to-session <session> --reason <text> --session {0}`); an entry with no next step, or one that drifts, refuses a touch, so give it a new next step first with `orcnotes entry next <entry> --next-step <text> --next-by <owner> --session {0}`, which also resolves it",
            acting.name,
            listed.join(", ")
        ),
    )
    .with_details(json!({"session": acting.name, "entries": details}))
    .with_hold(
        format!(
            "overdue:{}@{}",
            overdue
                .iter()
                .map(|item| entry_id(item.number))
                .collect::<Vec<_>>()
                .join(","),
            acting.write_count
        ),
        format!(
            "Refused: {} still overdue in this session. See `orcnotes entry list --overdue --session {}`.",
            match overdue.as_slice() {
                [one] => format!("{} is", entry_id(one.number)),
                _ => format!(
                    "{} are",
                    overdue
                        .iter()
                        .map(|item| entry_id(item.number))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            },
            acting.name
        ),
    ))
}

/// A stale session: open, not deleted, and idle longer than the
/// workspace's idle-after rule since the later of its last activity and its
/// latest keep.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StaleSession {
    pub name: String,
    /// Whole seconds since its last activity or latest keep.
    pub idle_for: i64,
}

/// The workspace's idle-after rule, read from the table so a change in the
/// same transaction counts.
fn idle_after(conn: &Connection, workspace: &Workspace) -> Result<Option<StalenessRule>> {
    let secs: Option<i64> = conn.query_row(
        "SELECT session_idle_after_secs FROM workspaces WHERE id = ?1",
        [workspace.id],
        |row| row.get(0),
    )?;
    Ok(stored_rule(secs))
}

/// The workspace's stale sessions, leaving out the session `except`, most
/// idle first; none when the workspace has no idle-after rule.
pub fn stale_sessions(
    conn: &Connection,
    workspace: &Workspace,
    except: Option<i64>,
) -> Result<Vec<StaleSession>> {
    stale(conn, workspace, except, false)
}

/// The workspace's stale sessions as [`stale_sessions`] finds them; with
/// `here_only`, only those that run on this machine.
fn stale(
    conn: &Connection,
    workspace: &Workspace,
    except: Option<i64>,
    here_only: bool,
) -> Result<Vec<StaleSession>> {
    let Some(rule) = idle_after(conn, workspace)? else {
        return Ok(Vec::new());
    };
    let mut stmt = conn.prepare_cached(
        "SELECT s.name, MAX(s.last_activity_at, COALESCE(
                (SELECT MAX(ev.at) FROM session_events ev
                  WHERE ev.session_id = s.id AND ev.kind = 'kept'),
                s.last_activity_at)),
                (SELECT m.gid FROM machines m WHERE m.id = s.machine_id)
           FROM sessions s
          WHERE s.workspace_id = ?1 AND s.closed_at IS NULL AND s.deleted_at IS NULL
            AND (?2 IS NULL OR s.id != ?2)",
    )?;
    let rows = stmt.query_map(params![workspace.id, except], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
        ))
    })?;
    let mut stale = Vec::new();
    for row in rows {
        let (name, latest, machine) = row?;
        if here_only && !session::is_here(conn, machine.as_deref())? {
            continue;
        }
        if let Some(idle_for) = clock::seconds_since(&latest)
            && idle_for > rule.secs()
        {
            stale.push(StaleSession { name, idle_for });
        }
    }
    stale.sort_by(|a, b| b.idle_for.cmp(&a.idle_for).then(a.name.cmp(&b.name)));
    Ok(stale)
}

/// Refuses starting or resuming a session with `STALE_SESSIONS` while
/// another session of the workspace that runs on this machine is stale,
/// listing each (spec FR-041): another machine's stale sessions are its own
/// to settle (sync-service FR-021). `except` is the session being resumed,
/// which doesn't count. Called before the start or resume writes anything.
pub fn ensure_no_stale_sessions(
    conn: &Connection,
    workspace: &Workspace,
    except: Option<i64>,
) -> Result<()> {
    // Judged once, by the machine that wrote: a replay never refuses over it
    // (sync-service FR-019).
    if crate::sync::scope::replaying() {
        return Ok(());
    }
    let stale = stale(conn, workspace, except, true)?;
    let Some(rule) = idle_after(conn, workspace)?.filter(|_| !stale.is_empty()) else {
        return Ok(());
    };
    let listed: Vec<String> = stale
        .iter()
        .map(|item| format!("{} (idle {})", item.name, clock::span(item.idle_for)))
        .collect();
    Err(Error::new(
        ErrorCode::StaleSessions,
        format!(
            "these sessions are stale under the workspace's idle-after rule of {rule}: {}; settle each first: close it (`orcnotes session close <name>`), or keep it with a reason (`orcnotes session keep <name> --reason <text>`)",
            listed.join(", ")
        ),
    )
    .with_details(json!({"idle_after": rule, "sessions": stale})))
}

/// A session as `session list` lists it, marked stale or not.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ListedSession {
    #[serde(flatten)]
    pub session: Session,
    /// Whether it is open and idle longer than the workspace's idle-after
    /// rule (spec FR-041).
    pub stale: bool,
}

/// The workspace's sessions as [`session::list`] lists them, each marked
/// stale or not.
pub fn list_sessions(
    conn: &Connection,
    workspace: &Workspace,
    include_closed: bool,
) -> Result<Vec<ListedSession>> {
    let stale = stale_sessions(conn, workspace, None)?;
    Ok(session::list(conn, workspace, include_closed)?
        .into_iter()
        .map(|session| ListedSession {
            stale: stale.iter().any(|item| item.name == session.name),
            session,
        })
        .collect())
}
