//! Staleness rules agents declare, and what they enforce: an entry left in a
//! status longer than its check-within rule is overdue and holds its
//! session's writes (spec FR-038 to FR-040), and a session idle longer than
//! the workspace's idle-after rule, or 14 days without one, is stale and
//! holds starting and resuming sessions (spec FR-041; prune-old-work FR-010,
//! FR-011). Staleness is computed from the stored times, never stored
//! (ADR 0005); only which closed sessions were kept is.

use crate::clock;
use crate::entry::{self, EntrySummary, ListFilter};
use crate::error::{Error, ErrorCode, Result};
use crate::renamed::shell_word;
use crate::session::{self, Session, SessionState};
use crate::types::{Reason, StalenessRule};
use crate::version::entry_id;
use crate::workflow::stored_rule;
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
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

/// How long a workspace's sessions are idle before they are stale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct IdleAfter {
    pub value: StalenessRule,
    /// Whether it is the default, since the workspace has no rule.
    pub default: bool,
}

impl IdleAfter {
    /// What applies to `workspace`: its own rule or the default.
    pub fn of(workspace: &Workspace) -> IdleAfter {
        IdleAfter::from_rule(workspace.idle_after)
    }

    fn from_rule(rule: Option<StalenessRule>) -> IdleAfter {
        IdleAfter {
            value: rule.unwrap_or(StalenessRule::DEFAULT_IDLE_AFTER),
            default: rule.is_none(),
        }
    }
}

/// A stale session: not deleted, and idle longer than the workspace's
/// idle-after rule, or the default without one, since the latest of its last
/// activity, its latest keep, and its latest restore. A closed one kept
/// since it closed is never stale (prune-old-work FR-011).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StaleSession {
    pub name: String,
    /// Open or closed, which decides how it is settled.
    pub state: SessionState,
    /// Whole seconds since its last activity, latest keep, or latest restore.
    pub idle_for: i64,
}

/// What applies to the workspace's sessions, read from the table so a change
/// in the same transaction counts.
fn idle_after(conn: &Connection, workspace: &Workspace) -> Result<IdleAfter> {
    let secs: Option<i64> = conn.query_row(
        "SELECT session_idle_after_secs FROM workspaces WHERE id = ?1",
        [workspace.id],
        |row| row.get(0),
    )?;
    Ok(IdleAfter::from_rule(stored_rule(secs)))
}

/// The workspace's stale sessions, leaving out the session `except`, most
/// idle first.
pub fn stale_sessions(
    conn: &Connection,
    workspace: &Workspace,
    except: Option<i64>,
) -> Result<Vec<StaleSession>> {
    stale(conn, workspace, except, false)
}

/// The workspace's stale sessions as [`stale_sessions`] finds them; with
/// `here_only`, only those that run on this machine. Another machine's
/// closed ones are always left out: only that machine knows which it kept.
fn stale(
    conn: &Connection,
    workspace: &Workspace,
    except: Option<i64>,
    here_only: bool,
) -> Result<Vec<StaleSession>> {
    let rule = idle_after(conn, workspace)?.value;
    let mut stmt = conn.prepare_cached(
        "SELECT s.name, MAX(s.last_activity_at, COALESCE(
                (SELECT MAX(ev.at) FROM session_events ev
                  WHERE ev.session_id = s.id AND ev.kind IN ('kept', 'restored')),
                s.last_activity_at)),
                (SELECT m.gid FROM machines m WHERE m.id = s.machine_id),
                s.closed_at, s.gid
           FROM sessions s
          WHERE s.workspace_id = ?1 AND s.deleted_at IS NULL
            AND (?2 IS NULL OR s.id != ?2)",
    )?;
    let rows = stmt.query_map(params![workspace.id, except], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    let mut stale = Vec::new();
    for row in rows {
        let (name, latest, machine, closed_at, gid) = row?;
        let Some(idle_for) = clock::seconds_since(&latest).filter(|idle| *idle > rule.secs())
        else {
            continue;
        };
        if (here_only || closed_at.is_some()) && !session::is_here(conn, machine.as_deref())? {
            continue;
        }
        let state = match &closed_at {
            None => SessionState::Open,
            Some(closed_at) if kept_closed(conn, &gid, closed_at)?.is_some() => continue,
            Some(_) => SessionState::Closed,
        };
        stale.push(StaleSession {
            name,
            state,
            idle_for,
        });
    }
    stale.sort_by(|a, b| b.idle_for.cmp(&a.idle_for).then(a.name.cmp(&b.name)));
    Ok(stale)
}

/// Why a closed session was kept: a `sync_state` value on the machine that
/// keeps it, since an older machine would refuse the keep of a closed
/// session (prune-old-work FR-011, NFR-003).
#[derive(Serialize, Deserialize)]
struct KeptClosed {
    /// When the session kept had closed: reopened and closed again, it is
    /// another close, which nobody kept.
    closed_at: String,
    reason: String,
}

fn kept_key(gid: &str) -> String {
    format!("session_kept:{gid}")
}

/// Why the session `gid`, closed at `closed_at`, was kept since; `None` when
/// it wasn't.
fn kept_closed(conn: &Connection, gid: &str, closed_at: &str) -> Result<Option<String>> {
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [kept_key(gid)],
            |row| row.get(0),
        )
        .optional()?;
    let kept: Option<KeptClosed> = stored
        .map(|stored| serde_json::from_str(&stored))
        .transpose()?;
    Ok(kept
        .filter(|kept| kept.closed_at == closed_at)
        .map(|kept| kept.reason))
}

/// Marks the closed `session` kept, with why, until it is reopened.
pub(crate) fn keep_closed(conn: &Connection, session: &Session, reason: &Reason) -> Result<()> {
    let kept = KeptClosed {
        closed_at: session.closed_at.clone().unwrap_or_default(),
        reason: reason.as_str().to_owned(),
    };
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![
            kept_key(&session::gid(conn, session.id)?),
            serde_json::to_string(&kept)?
        ],
    )?;
    Ok(())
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
    if stale.is_empty() {
        return Ok(());
    }
    let idle_after = idle_after(conn, workspace)?;
    Err(
        Error::new(ErrorCode::StaleSessions, stale_message(&stale, idle_after)).with_details(
            json!({
                "idle_after": idle_after.value,
                "idle_after_default": idle_after.default,
                "sessions": stale,
            }),
        ),
    )
}

/// The refusal over `stale`: a line for each, its name as a shell takes it,
/// then what settles the open ones and what settles the closed ones, saying
/// nothing about a state none is in.
fn stale_message(stale: &[StaleSession], idle_after: IdleAfter) -> String {
    let rule = if idle_after.default {
        "the default"
    } else {
        "the workspace's idle-after rule"
    };
    let mut lines = vec![format!(
        "{} been idle longer than {}, {rule}, so no session starts or resumes until {} settled:",
        match stale.len() {
            1 => "this session has".to_owned(),
            count => format!("these {count} sessions have"),
        },
        idle_after.value,
        if stale.len() == 1 { "it is" } else { "each is" },
    )];
    let (mut open, mut closed) = (false, false);
    for item in stale {
        let state = if item.state == SessionState::Closed {
            closed = true;
            "closed"
        } else {
            open = true;
            "open"
        };
        lines.push(format!(
            "  {} ({state}, idle {})",
            shell_word(&item.name),
            clock::span(item.idle_for)
        ));
    }
    if open {
        lines.push("Open: close each with `orcnotes session close <name>`, or keep it with `orcnotes session keep <name>... --reason <text>`, which restarts its idle time.".to_owned());
    }
    if closed {
        lines.push(format!(
            "Closed: ask the user whether to delete each, then run {}. Keep the others, and any the user hasn't answered about yet, with `orcnotes session keep <name>... --reason <text>`: a kept closed session isn't listed here again unless it's reopened.",
            session::delete_advice("<name>")
        ));
    }
    lines.push("Then run the command again.".to_owned());
    lines.join("\n")
}

/// A session as `session list` lists it, marked stale or not.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ListedSession {
    #[serde(flatten)]
    pub session: Session,
    /// Whether it is idle longer than the workspace's idle-after rule, or
    /// the default (spec FR-041; prune-old-work FR-010, FR-011).
    pub stale: bool,
    /// Why this machine kept it since it closed, if it did.
    pub kept: Option<String>,
}

impl ListedSession {
    /// The session as read from another machine's copy. Only that machine
    /// knows which closed sessions it kept, so none shows as stale here.
    pub fn read_from_copy(&mut self) {
        if self.session.state == SessionState::Closed {
            self.stale = false;
        }
    }
}

/// The workspace's sessions as [`session::list`] lists them, each marked
/// stale or not.
pub fn list_sessions(
    conn: &Connection,
    workspace: &Workspace,
    include_closed: bool,
) -> Result<Vec<ListedSession>> {
    let stale = stale_sessions(conn, workspace, None)?;
    session::list(conn, workspace, include_closed)?
        .into_iter()
        .map(|session| {
            let kept = match &session.closed_at {
                Some(closed_at) => kept_closed(conn, &session::gid(conn, session.id)?, closed_at)?,
                None => None,
            };
            Ok(ListedSession {
                stale: stale.iter().any(|item| item.name == session.name),
                kept,
                session,
            })
        })
        .collect()
}
