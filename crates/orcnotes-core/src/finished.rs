//! The finished-entries hold (prune-old-work FR-009): when a checkpoint
//! opens in a session holding [`LIMIT`] or more live entries that finished
//! more than [`AGE_DAYS`] days ago, the session's writes are held until
//! fewer are left or the agent keeps them, so old work is cleared away
//! instead of piling up. Kept, they are asked about again only once
//! [`MORE`] more have finished that long ago.
//!
//! Only the owner's words change the limits: no command does. The hold and
//! what was kept are `sync_state` keys on the machine that judges them; the
//! reason also goes to the session's log, as an ordinary line.

use crate::clock;
use crate::deadline::FINISHED_AT_SQL;
use crate::error::{Error, ErrorCode, Result};
use crate::log::{self, Line, Logged};
use crate::session::{self, Session};
use crate::session_work::Retry;
use crate::types::Reason;
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

/// How many such entries a session holds before its writes are held.
pub const LIMIT: i64 = 200;

/// How long ago, in days, an entry finished to count.
pub const AGE_DAYS: i64 = 7;

/// How many more bring the hold back after the agent kept them.
pub const MORE: i64 = 100;

/// Raises the hold on `acting`, whose checkpoint just opened, when it holds
/// enough old finished entries and the agent hasn't kept them. Judged once,
/// by the machine that writes: a replay never raises it.
pub(crate) fn raise(conn: &Connection, acting: &Session) -> Result<()> {
    if crate::sync::scope::replaying() || count(conn, acting, None)? < LIMIT {
        return Ok(());
    }
    if let Some(kept) = stored(conn, &kept_key(conn, acting)?)?
        && count(conn, acting, Some(&kept))? < MORE
    {
        return Ok(());
    }
    conn.execute(
        "INSERT OR IGNORE INTO sync_state (key, value) VALUES (?1, ?2)",
        params![hold_key(conn, acting)?, clock::now()],
    )?;
    Ok(())
}

/// Refuses a write of `acting` with `FINISHED_ENTRIES_PENDING` while the
/// hold is on, and lifts it once fewer than [`LIMIT`] entries are left.
pub(crate) fn ensure_none_pending(
    conn: &Connection,
    acting: &Session,
    retry: Retry<'_>,
) -> Result<()> {
    let Some((raised, count)) = held(conn, acting)? else {
        return Ok(());
    };
    let name = &acting.name;
    let list = format!("orcnotes entry list --finished-for {AGE_DAYS}d --session {name}");
    let delete = format!("orcnotes entry delete <entry>... --reason <text> --session {name}");
    let keep = format!("orcnotes entry keep-finished --reason <text> --session {name}");
    Err(Error::new(
        ErrorCode::FinishedEntriesPending,
        format!(
            "the session '{name}' holds {count} entries that finished more than {AGE_DAYS} days ago, so it can't write again until fewer than {LIMIT} are left or you keep them{}; list them with `{list}`, then delete at least {} whose record is no longer needed with `{delete}`, or keep them all with `{keep}`, which asks again only once {MORE} more have finished that long ago; {}",
            retry.first(name),
            count - LIMIT + 1,
            retry.then(name),
        ),
    )
    .with_details(json!({
        "session": name,
        "count": count,
        "limit": LIMIT,
        "commands": {"list": list, "delete": delete, "keep": keep},
    }))
    .with_hold(
        format!("finished:{raised}"),
        format!(
            "Refused: this session still holds {count} entries that finished more than {AGE_DAYS} days ago. See `{list}`; delete some with `{delete}`, or keep them with `{keep}`."
        ),
    ))
}

/// Lifts the hold on `acting` once fewer than [`LIMIT`] entries are left.
pub(crate) fn lift_if_cleared(conn: &Connection, acting: &Session) -> Result<()> {
    held(conn, acting).map(drop)
}

/// Keeps the old finished entries the hold on `acting` asks about, with why:
/// logs the reason, and lifts the hold. With no hold there is nothing to
/// keep, so it's refused with `NO_CHANGE`.
pub fn keep(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    reason: &Reason,
) -> Result<Logged> {
    if held(conn, acting)?.is_none() {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "the session '{}' isn't held over finished entries, so there is nothing to keep and nothing was written; Orc Notes asks when a checkpoint opens in a session holding {LIMIT} or more that finished more than {AGE_DAYS} days ago",
                acting.name
            ),
        ));
    }
    let text = kept_text(conn, acting, reason.as_str())?;
    let logged = log::add_line(conn, workspace, acting, &kept_line(&text))?;
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![kept_key(conn, acting)?, cutoff()],
    )?;
    lift(conn, acting)?;
    Ok(logged)
}

/// The line [`keep`] logs, which its operation, a `log.add`, carries too.
pub fn kept_text(conn: &Connection, acting: &Session, reason: &str) -> Result<String> {
    Ok(format!(
        "Kept {} entries that finished more than {AGE_DAYS} days ago: {reason}",
        count(conn, acting, None)?
    ))
}

/// `text` as the line [`keep`] logs: about no entry, promising nothing.
pub fn kept_line(text: &str) -> Line<'_> {
    Line {
        text,
        entries: &[],
        follow_ups: None,
        next: None,
        no_promise: true,
    }
}

/// When the hold on `acting` was raised and how many entries it's over now;
/// `None` without one. One whose entries are down below [`LIMIT`] is lifted.
fn held(conn: &Connection, acting: &Session) -> Result<Option<(String, i64)>> {
    if crate::sync::scope::replaying() {
        return Ok(None);
    }
    let Some(raised) = stored(conn, &hold_key(conn, acting)?)? else {
        return Ok(None);
    };
    let count = count(conn, acting, None)?;
    if count < LIMIT {
        lift(conn, acting)?;
        return Ok(None);
    }
    Ok(Some((raised, count)))
}

fn lift(conn: &Connection, acting: &Session) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_state WHERE key = ?1",
        [hold_key(conn, acting)?],
    )?;
    Ok(())
}

/// The latest an entry finished to count now.
fn cutoff() -> String {
    clock::seconds_ago(AGE_DAYS * 86_400)
}

/// How many live entries of `acting` finished more than [`AGE_DAYS`] days
/// ago, and, with `after`, later than that time.
fn count(conn: &Connection, acting: &Session, after: Option<&str>) -> Result<i64> {
    Ok(conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM (
                SELECT {FINISHED_AT_SQL} AS finished_at
                  FROM entries e JOIN statuses st ON st.id = e.status_id
                 WHERE e.session_id = ?1 AND e.deleted_at IS NULL
                   AND st.status_group = 'done')
              WHERE finished_at <= ?2 AND (?3 IS NULL OR finished_at > ?3)"
        ),
        params![acting.id, cutoff(), after],
        |row| row.get(0),
    )?)
}

fn hold_key(conn: &Connection, acting: &Session) -> Result<String> {
    Ok(format!("finished_hold:{}", session::gid(conn, acting.id)?))
}

fn kept_key(conn: &Connection, acting: &Session) -> Result<String> {
    Ok(format!("finished_kept:{}", session::gid(conn, acting.id)?))
}

fn stored(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM sync_state WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()?)
}
