//! An entry's **Park**: an unfinished entry waiting on something by the
//! agent's choice, until its revisit time passes or its **Wake trigger**
//! finishes or is deleted, whichever comes first (wake-triggers-deadlines
//! FR-001 to FR-010, ADR 0029).
//!
//! Whether an entry is parked is derived from its revisit time, its trigger,
//! and the trigger's state, never stored: when the trigger finishes, no
//! write follows on the parked entry, and its next checkpoint raises
//! `blocker_finished`, since the trigger is one of its blockers. The park's
//! reason is stored beside it, and cleared with it.

use crate::clock;
use crate::entry::{self, Entry};
use crate::error::{Error, ErrorCode, Result};
use crate::link::{self, LinkKind};
use crate::renamed::{code_span, flag};
use crate::version::entry_id;
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::json;

/// When the blocker `b` actually finished: the time of the version that
/// moved it into a done-group status after its latest version outside one,
/// or, with no such version, its deletion. A later version of the finished
/// blocker, such as an edit to its body, doesn't move it (retro-findings
/// FR-127). Times are each version's time written, the writer's, so every
/// machine computes the same time.
macro_rules! blocker_finished_at {
    () => {
        "COALESCE(
            (SELECT MIN(fv.written_at) FROM entry_versions fv
              WHERE fv.entry_id = b.id
                AND json_extract(fv.snapshot, '$.status_group') = 'done'
                AND fv.version > COALESCE(
                      (SELECT MAX(uv.version) FROM entry_versions uv
                        WHERE uv.entry_id = b.id
                          AND json_extract(uv.snapshot, '$.status_group') != 'done'), 0)),
            b.deleted_at, b.updated_at)"
    };
}
pub(crate) use blocker_finished_at;

/// When the wake trigger of the entry `e` finished or was deleted, or null
/// while it is live and unfinished, or when `e` has none (FR-008).
macro_rules! wake_ended_at {
    () => {
        concat!(
            "(SELECT CASE WHEN bs.status_group = 'done' OR b.deleted_at IS NOT NULL THEN ",
            crate::park::blocker_finished_at!(),
            " END FROM entries b JOIN statuses bs ON bs.id = b.status_id
              WHERE b.id = e.wake_on_id)"
        )
    };
}
pub(crate) use wake_ended_at;

/// [`wake_ended_at`] as a string, for queries built with `format!`.
pub(crate) const WAKE_ENDED_AT_SQL: &str = wake_ended_at!();

/// What decides whether an entry is parked: its revisit time, whether it has
/// a wake trigger, and when that trigger finished or was deleted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParkTimes {
    pub revisit_at: Option<String>,
    pub wake_on: bool,
    pub wake_ended_at: Option<String>,
}

impl ParkTimes {
    /// Whether the entry is parked now: it has a revisit time or a trigger,
    /// the revisit time, if any, is ahead, and the trigger, if any, hasn't
    /// finished (FR-001). The caller checks the entry is unfinished.
    pub fn is_parked(&self) -> bool {
        if self.revisit_at.is_none() && !self.wake_on {
            return false;
        }
        let now = clock::now();
        let revisit_ahead = self
            .revisit_at
            .as_deref()
            .is_none_or(|at| at > now.as_str());
        let trigger_live = !self.wake_on || self.wake_ended_at.is_none();
        revisit_ahead && trigger_live
    }

    /// The time the entry's staleness rule counts from, once it isn't
    /// parked: the latest of `checked_at`, its revisit time once that has
    /// passed, and when its trigger finished (FR-008, retro-findings FR-034).
    pub fn counts_from(&self, checked_at: &str) -> String {
        let now = clock::now();
        let passed = self.revisit_at.as_deref().filter(|at| *at <= now.as_str());
        let ended = self.wake_ended_at.as_deref().filter(|_| self.wake_on);
        [Some(checked_at), passed, ended]
            .into_iter()
            .flatten()
            .max()
            .unwrap_or(checked_at)
            .to_owned()
    }

    /// Whether the trigger finished before the revisit time, so the trigger,
    /// not the revisit time, ended the park, and no `revisit_due` follows
    /// (FR-009).
    pub fn ended_by_trigger_first(&self) -> bool {
        match (&self.revisit_at, &self.wake_ended_at) {
            (Some(revisit), Some(ended)) => self.wake_on && ended < revisit,
            _ => false,
        }
    }
}

/// An entry's wake trigger as reads show it: its ID, its title, and whether
/// it finished or was deleted (FR-011).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WakeOn {
    pub entry: String,
    pub title: String,
    pub finished: bool,
}

/// The wake trigger of the entry row `row`, with its park's times, as
/// [`ParkTimes`] and [`WakeOn`].
pub(crate) fn read(conn: &Connection, row: i64) -> Result<(ParkTimes, Option<WakeOn>)> {
    let sql = format!(
        "SELECT e.revisit_at, k.number, k.title, {WAKE_ENDED_AT_SQL}
           FROM entries e LEFT JOIN entries k ON k.id = e.wake_on_id
          WHERE e.id = ?1"
    );
    Ok(conn.query_row(&sql, [row], |r| {
        let number: Option<i64> = r.get(1)?;
        let ended: Option<String> = r.get(3)?;
        let wake = match number {
            Some(number) => Some(WakeOn {
                entry: entry_id(number),
                title: r.get(2)?,
                finished: ended.is_some(),
            }),
            None => None,
        };
        Ok((
            ParkTimes {
                revisit_at: r.get(0)?,
                wake_on: wake.is_some(),
                wake_ended_at: ended,
            },
            wake,
        ))
    })?)
}

/// A park a write asks for, as given: a revisit time, a wake trigger, and
/// the park's reason.
#[derive(Debug, Clone, Copy, Default)]
pub struct ParkGiven<'a> {
    /// The revisit time, as given: read inside the write against its time.
    pub revisit: Option<&'a str>,
    /// The wake trigger's entry ID, as given.
    pub wake_on: Option<&'a str>,
    /// Why the entry is parked.
    pub reason: Option<&'a str>,
    /// Whether the write replays another machine's operation, so the checks
    /// only the writer makes are left out: a trigger that finished first
    /// applies with its park already ended (FR-034).
    pub replaying: bool,
}

impl<'a> ParkGiven<'a> {
    /// A park until `revisit` alone, with `reason`.
    pub fn revisit(revisit: Option<&'a str>, reason: Option<&'a str>) -> ParkGiven<'a> {
        ParkGiven {
            revisit,
            reason,
            ..ParkGiven::default()
        }
    }

    /// Whether it parks the entry at all.
    pub fn parks(&self) -> bool {
        self.revisit.is_some() || self.wake_on.is_some()
    }

    /// The flags that give it again in refusal advice, such as
    /// ` --wake-on e9 --revisit 3d`, or nothing. Each command gives the
    /// park's reason with its own flag.
    pub fn advice_flags(&self) -> String {
        let mut flags = String::new();
        if let Some(trigger) = self.wake_on {
            flags.push_str(&format!(" {}", flag("wake-on", trigger)));
        }
        if let Some(revisit) = self.revisit {
            flags.push_str(&format!(" {}", flag("revisit", revisit)));
        }
        flags
    }
}

/// A park resolved for one entry, ready to write.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Park {
    pub revisit_at: Option<String>,
    /// The trigger's row and ID.
    pub wake_on: Option<(i64, String)>,
    pub reason: Option<String>,
}

impl Park {
    /// Whether it is the park the entry already has, reason aside: the
    /// reason is what the agent says, not the entry's state (issue #141).
    pub fn is_current(&self, entry: &Entry) -> bool {
        self.revisit_at == entry.revisit_at
            && self.wake_on.as_ref().map(|(_, id)| id.as_str())
                == entry.wake_on.as_ref().map(|wake| wake.entry.as_str())
    }
}

/// Resolves `given` for `entry` of `workspace`: a park needs a reason
/// (`REASON_REQUIRED`, FR-005), reads the revisit time, and finds the
/// trigger, which must be an entry of the workspace other than `entry`
/// (`ENTRY_NOT_FOUND`, `LINK_SELF`), live and unfinished (`WAKE_ON_FINISHED`).
/// The reason and the trigger's state are the writer's checks alone
/// (FR-034). `retry` gives the command to run again with the park flags it
/// is given, each with a space before it, and the command's own reason
/// flag, for the advice, quoted with the advice helpers so a name starting
/// with `-` or holding a backtick stays one word.
pub(crate) fn resolve(
    conn: &Connection,
    workspace: &Workspace,
    entry: &Entry,
    given: ParkGiven<'_>,
    retry: impl Fn(&str) -> String,
) -> Result<Park> {
    if given.parks() && given.reason.is_none() && !given.replaying {
        return Err(Error::new(
            ErrorCode::ReasonRequired,
            format!(
                "parking {} needs a reason, kept as its park reason until the park is cleared; run {}",
                entry.id,
                code_span(&retry(&given.advice_flags()))
            ),
        )
        .with_details(json!({"entry": entry.id})));
    }
    let revisit_at = given.revisit.map(crate::revisit::resolve).transpose()?;
    let wake_on = match given.wake_on {
        Some(text) => Some(trigger(conn, workspace, entry, text, given, &retry)?),
        None => None,
    };
    Ok(Park {
        revisit_at,
        wake_on,
        reason: given.reason.filter(|_| given.parks()).map(str::to_owned),
    })
}

fn trigger(
    conn: &Connection,
    workspace: &Workspace,
    entry: &Entry,
    text: &str,
    given: ParkGiven<'_>,
    retry: &impl Fn(&str) -> String,
) -> Result<(i64, String)> {
    let row = entry::find_row(conn, workspace, text)?;
    let id = entry_id(entry::parse_id(text)?);
    if row == entry.row {
        return Err(Error::new(
            ErrorCode::LinkSelf,
            format!("{id} can't wait on itself; name another entry with --wake-on"),
        )
        .with_details(json!({"entry": entry.id, "wake_on": id})));
    }
    if !given.replaying {
        let (status, deleted): (String, bool) = conn.query_row(
            "SELECT st.name, e.deleted_at IS NOT NULL
               FROM entries e JOIN statuses st ON st.id = e.status_id WHERE e.id = ?1",
            [row],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let finished = entry::finished_status(conn, row)?;
        if deleted || finished.is_some() {
            let state = if deleted {
                "deleted".to_owned()
            } else {
                format!("finished in '{status}'")
            };
            // The revisit time is a placeholder, given as it is, in place
            // of the trigger and any revisit time this park gave.
            let flags = " --revisit <when>";
            return Err(Error::new(
                ErrorCode::WakeOnFinished,
                format!(
                    "{id} is already {state}, so there is nothing left for {} to wait for; to park it until a time instead, run {}",
                    entry.id,
                    code_span(&retry(flags))
                ),
            )
            .with_details(json!({
                "entry": entry.id,
                "wake_on": id,
                "status": status,
                "deleted": deleted,
            })));
        }
    }
    Ok((row, id))
}

/// Writes `park` onto the entry row `row`, replacing any park it had, and
/// adds the "blocked by" link to its trigger when the entry doesn't have it,
/// under every rule `entry link` keeps (FR-004). Returns whether it added
/// the link.
pub(crate) fn write(conn: &Connection, entry: &Entry, park: &Park) -> Result<bool> {
    conn.execute(
        "UPDATE entries SET revisit_at = ?2, wake_on_id = ?3, park_reason = ?4 WHERE id = ?1",
        params![
            entry.row,
            park.revisit_at,
            park.wake_on.as_ref().map(|(row, _)| *row),
            park.reason
        ],
    )?;
    let Some((trigger, id)) = &park.wake_on else {
        return Ok(false);
    };
    let linked: bool = conn
        .query_row(
            "SELECT 1 FROM links WHERE entry_id = ?1 AND kind = 'blocked_by' AND target_id = ?2",
            params![entry.row, trigger],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if linked {
        return Ok(false);
    }
    link::apply(
        conn,
        entry.row,
        LinkKind::BlockedBy,
        *trigger,
        (&entry.id, id),
    )?;
    Ok(true)
}

/// Clears the whole park of the entry row `row`: its revisit time, its
/// trigger, and its reason (FR-006).
pub(crate) fn clear(conn: &Connection, row: i64) -> Result<()> {
    conn.execute(
        "UPDATE entries SET revisit_at = NULL, wake_on_id = NULL, park_reason = NULL
          WHERE id = ?1",
        [row],
    )?;
    Ok(())
}

/// Clears the trigger of the entry row `row` when it is `trigger`, as
/// removing the "blocked by" link to it does, and the park's reason with it
/// when no revisit time is left (FR-007). Returns whether it cleared one.
pub(crate) fn clear_trigger(conn: &Connection, row: i64, trigger: i64) -> Result<bool> {
    let cleared = conn.execute(
        "UPDATE entries SET wake_on_id = NULL,
                park_reason = CASE WHEN revisit_at IS NULL THEN NULL ELSE park_reason END
          WHERE id = ?1 AND wake_on_id = ?2",
        params![row, trigger],
    )?;
    Ok(cleared > 0)
}

/// When the trigger the entry number `number` of the workspace finished or
/// was deleted: `None` when there is no such entry, `Some(None)` while it is
/// live and unfinished.
pub(crate) fn trigger_ended_at(
    conn: &Connection,
    workspace_id: i64,
    number: i64,
) -> Result<Option<Option<String>>> {
    let sql = concat!(
        "SELECT CASE WHEN bs.status_group = 'done' OR b.deleted_at IS NOT NULL THEN ",
        blocker_finished_at!(),
        " END FROM entries b JOIN statuses bs ON bs.id = b.status_id
          WHERE b.workspace_id = ?1 AND b.number = ?2"
    );
    Ok(conn
        .query_row(sql, params![workspace_id, number], |r| r.get(0))
        .optional()?)
}
