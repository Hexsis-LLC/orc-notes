//! Drift: an entry the session log keeps naming while its next step stays as
//! it was (spec FR-014 to FR-017, ADR 0010).
//!
//! An entry's drift count is the number of log lines naming it whose row is
//! above its `next_step_log_mark`, the highest log line row when its next
//! step last changed, leaving out the line that created it as a follow-up. A live unfinished entry with a next step is drifting
//! when its count is at least its workspace's effective `drift_after`; an
//! entry with no next step never is, since it meets `NEXT_STEP_REQUIRED`
//! instead. Drift is computed from rows on every read and check, never
//! stored, so the same database always gives the same answer, with no clock.

use crate::error::{Error, ErrorCode, Result};
use crate::next_step::{self, NextBy};
use crate::version::entry_id;
use crate::workspace::Threshold;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::LazyLock;

/// The join condition of a log line naming the entry `e` (`le`, a
/// `log_line_entries` row) that counts toward its drift: written after its
/// log mark, and not the line that created it as a follow-up (spec FR-014).
/// A follow-up's mark is already at or above that line, so the exclusion
/// only guards rows written otherwise. The count and the counted lines both
/// read it, so they always agree.
pub(crate) const COUNTED: &str =
    "le.entry_id = e.id AND le.log_line_id > COALESCE(e.next_step_log_mark, 0)
     AND NOT EXISTS (SELECT 1 FROM log_line_follow_ups f
                      WHERE f.log_line_id = le.log_line_id AND f.entry_id = e.id)";

/// SQL for the drift count of the entry `e` in the status `st`: the log
/// lines that count, or 0 for an entry that can't drift because it is
/// deleted, finished, or has no next step. Cheap per entry: one range of the
/// `log_line_entries(entry_id, log_line_id)` index.
static COUNT_SQL: LazyLock<String> = LazyLock::new(|| {
    format!(
        "CASE WHEN e.deleted_at IS NULL AND st.status_group != 'done' AND e.next_step IS NOT NULL
              THEN (SELECT COUNT(*) FROM log_line_entries le WHERE {COUNTED})
              ELSE 0 END"
    )
});

/// SQL for the effective `drift_after` of the workspace of the entry `e`.
static THRESHOLD_SQL: LazyLock<String> = LazyLock::new(|| {
    format!(
        "COALESCE((SELECT w.drift_after FROM workspaces w WHERE w.id = e.workspace_id), {})",
        Threshold::DriftAfter.default_value()
    )
});

/// Two result columns for a query over the entry `e` in the status `st`:
/// its drift count, then its workspace's effective `drift_after`. Reads that
/// list entries add them to their one query, so a list costs no query per
/// entry; read them with [`Drift::new`].
pub(crate) static COLUMNS: LazyLock<String> =
    LazyLock::new(|| format!("{}, {}", *COUNT_SQL, *THRESHOLD_SQL));

/// An entry's drift count and the threshold it drifts at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drift {
    pub count: i64,
    pub threshold: i64,
}

impl Drift {
    /// The drift from the two [`COLUMNS`] values.
    pub(crate) fn new(count: i64, threshold: i64) -> Drift {
        Drift { count, threshold }
    }

    /// Whether the entry is drifting. An entry that can't drift has a count
    /// of 0, below every threshold, which is at least 1.
    pub fn is_drifting(&self) -> bool {
        self.count >= self.threshold
    }
}

/// One log line that counts toward an entry's drift.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CountedLine {
    /// The line's row, which only grows.
    pub row: i64,
    pub text: String,
    pub written_at: String,
}

/// A drifting entry, as `ENTRY_DRIFTING` names it.
struct Drifting {
    row: i64,
    id: String,
    title: String,
    session: String,
    next_step: String,
    next_by: String,
    drift: Drift,
}

/// How many log lines count toward the drift of the entry `row`, whatever
/// its status or next step.
pub(crate) fn count(conn: &Connection, row: i64) -> Result<i64> {
    let sql = format!(
        "SELECT COUNT(*) FROM entries e JOIN log_line_entries le ON {COUNTED} WHERE e.id = ?1"
    );
    Ok(conn.query_row(&sql, [row], |r| r.get(0))?)
}

/// The lines that count toward the drift of the entry `row`, oldest first.
fn counted_lines(conn: &Connection, row: i64) -> Result<Vec<CountedLine>> {
    let sql = format!(
        "SELECT l.id, l.text, l.written_at FROM entries e
           JOIN log_line_entries le ON {COUNTED}
           JOIN log_lines l ON l.id = le.log_line_id
          WHERE e.id = ?1 ORDER BY l.id"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let lines = stmt.query_map([row], |r| {
        Ok(CountedLine {
            row: r.get(0)?,
            text: r.get(1)?,
            written_at: r.get(2)?,
        })
    })?;
    Ok(lines.collect::<rusqlite::Result<_>>()?)
}

/// How the one-entry `ENTRY_DRIFTING` refusal starts its advice.
const DECIDE: &str = "Decide what comes next for it and ";

/// `refusal`, an `ENTRY_DRIFTING` refusal of one entry, with `command`, the
/// refused command giving the entry a new next step, as its first way:
/// for a `log add` naming one entry, which can give it in the same command
/// (agent-friction FR-008). Any other refusal is returned as it is.
pub fn offering_same_command(mut refusal: Error, command: &str) -> Error {
    if refusal.code == ErrorCode::EntryDrifting
        && refusal
            .details
            .as_ref()
            .is_some_and(|details| details.get("entry").is_some())
    {
        refusal.message = refusal.message.replacen(
            DECIDE,
            &format!(
                "{DECIDE}give it in this same command, {}, or ",
                crate::renamed::code_span(command)
            ),
            1,
        );
    }
    refusal
}

/// Refuses a write whose subjects include a drifting entry with
/// `ENTRY_DRIFTING`, naming each one, its next step, its drift count and
/// threshold, and the lines that counted (`details.lines` for one entry,
/// each item's `lines` in `details.entries` for several), and giving the
/// `entry next` command that clears it (spec FR-015). A command that changes
/// its subject's next step or finishes it doesn't call this for that
/// subject (FR-043). Called before the change, which doesn't touch what
/// drift reads; for `log add`, before its line, so the line the check would
/// refuse isn't counted.
pub(crate) fn ensure_none_drifting(conn: &Connection, rows: &[i64]) -> Result<()> {
    // Judged once, by the machine that wrote: a replay never refuses over it
    // (sync-service FR-019).
    if crate::sync::scope::replaying() {
        return Ok(());
    }
    if rows.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "SELECT * FROM (
             SELECT e.id, e.number, e.title, s.name, e.next_step, e.next_by, {} AS drift_count,
                    {} AS drift_after
               FROM entries e
               JOIN statuses st ON st.id = e.status_id
               JOIN sessions s ON s.id = e.session_id
              WHERE e.id IN (SELECT value FROM json_each(?1)))
          WHERE drift_count >= drift_after
          ORDER BY number",
        *COUNT_SQL, *THRESHOLD_SQL
    );
    let drifting: Vec<Drifting> = {
        let mut stmt = conn.prepare_cached(&sql)?;
        stmt.query_map([serde_json::to_string(rows)?], |r| {
            Ok(Drifting {
                row: r.get(0)?,
                id: entry_id(r.get(1)?),
                title: r.get(2)?,
                session: r.get(3)?,
                next_step: r.get(4)?,
                next_by: r.get(5)?,
                drift: Drift::new(r.get(6)?, r.get(7)?),
            })
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    let rule = "a drifting entry takes no other write until its next step changes or it finishes";
    let message = match drifting.as_slice() {
        [] => return Ok(()),
        [one] => format!(
            "{id} is drifting: the session log has named it {count} times since its next step last changed, and an entry drifts once {threshold} lines name it; {rule}. {DECIDE}run `{command}`, then run this command again. A change that gives a new `--next-step` and `--next-by`, or finishes the entry, also goes through. If its next step and owner are still right, confirm them with {still}, which restarts its count, then run this command again",
            id = one.id,
            count = one.drift.count,
            threshold = one.drift.threshold,
            command = next_step::next_command(&one.id, &one.session),
            still =
                crate::renamed::code_span(&next_step::still_current_command(&one.id, &one.session)),
        ),
        [first, ..] => format!(
            "{ids} are drifting: the session log has named each at least {threshold} times since its next step last changed ({counts}); {rule}. Give each a new next step with `orcnotes entry next <entry> {flags} --session <session>` ({sessions}), or, where its next step and owner are still right, confirm them with {still}, then run this command again",
            ids = drifting
                .iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            threshold = first.drift.threshold,
            counts = drifting
                .iter()
                .map(|entry| format!("{} {} lines", entry.id, entry.drift.count))
                .collect::<Vec<_>>()
                .join(", "),
            flags = next_step::FLAGS,
            still = crate::renamed::code_span(&next_step::still_current_command(
                "<entry>",
                "<session>"
            )),
            sessions = drifting
                .iter()
                .map(|entry| format!("{} in '{}'", entry.id, entry.session))
                .collect::<Vec<_>>()
                .join(", "),
        ),
    };
    // One entry's fields sit at the top of the details, as the refusals about
    // the one entry a command names do (`entry`); several are each an item of
    // `entries` (`id`), as `NEXT_STEP_REQUIRED` lists them.
    let describe = |entry: &Drifting, id_key: &str| -> Result<Value> {
        Ok(json!({
            id_key: entry.id,
            "title": entry.title,
            "session": entry.session,
            "next_step": entry.next_step,
            "next_by": entry.next_by,
            "drift_count": entry.drift.count,
            "threshold": entry.drift.threshold,
            "lines": counted_lines(conn, entry.row)?,
        }))
    };
    let details = match drifting.as_slice() {
        [one] => {
            let mut details = describe(one, "entry")?;
            details["owners"] = json!(NextBy::names());
            details
        }
        _ => json!({
            "entries": drifting
                .iter()
                .map(|entry| describe(entry, "id"))
                .collect::<Result<Vec<_>>>()?,
            "owners": NextBy::names(),
        }),
    };
    Err(Error::new(ErrorCode::EntryDrifting, message).with_details(details))
}
