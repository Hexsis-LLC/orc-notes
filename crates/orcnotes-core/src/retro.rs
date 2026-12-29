//! Retros: an orchestrator's look back over a session since its last
//! recorded retro, to turn what slipped into instructions, issues, or fixes
//! (retro-findings FR-050 to FR-057, ADR 0021; the owner's "Run retros on
//! sessions continuously and build what they find").
//!
//! [`report`] reads the window: friction the session recorded, the CLI's
//! refusals from the machine's refusal log, context checks, reopened and
//! corrected entries, checkpoint outcomes, instructions added, and time spent
//! overdue and waiting on the human. [`record`] keeps a retro with links to
//! what it produced, so the next report starts from it.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::park::ParkTimes;
use crate::session::Session;
use crate::version::{Snapshot, entry_id};
use crate::workspace::Workspace;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeMap;

/// The longest summary, in characters.
pub const MAX_SUMMARY: usize = 2000;

/// How many entries each time section lists.
const LONGEST: usize = 5;

/// A friction key with occurrences the session recorded in the window.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FrictionLine {
    pub key: String,
    pub kind: String,
    /// The occurrences the session recorded in the window.
    pub occurrences: i64,
    /// The key's occurrences since its last settlement, in the workspace.
    pub count: i64,
}

/// The refusals of one code in the window, by command.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RefusalGroup {
    pub code: String,
    pub count: i64,
    pub commands: Vec<CommandCount>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CommandCount {
    pub command: String,
    pub count: i64,
}

/// How often the context check held the session, however many writes each
/// hold refused, and how many checks or resumes cleared it after
/// (retro-findings FR-125, `agent-paper-cuts` FR-042).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContextChecks {
    pub held: i64,
    pub cleared_after: i64,
}

/// An entry reopened in the window.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reopened {
    pub entry: String,
    pub title: String,
    pub at: String,
    pub reason: Option<String>,
}

/// An entry corrected in the window: its status moved back, or another
/// session replaced its next step.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Corrected {
    pub entry: String,
    pub title: String,
    /// `status_moved_back` or `next_step_replaced`.
    pub kind: String,
    pub detail: String,
    pub at: String,
}

/// The checkpoints opened in the window and how their items settled.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CheckpointSummary {
    pub opened: i64,
    pub settled: i64,
    /// Settled items by kind, then outcome.
    pub outcomes: BTreeMap<String, BTreeMap<String, i64>>,
    pub still_current: i64,
    pub still_open: i64,
}

/// An instruction added in the window.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InstructionAdded {
    pub id: String,
    pub layer: String,
    /// The harness of a harness instruction (`agent-paper-cuts` FR-042).
    pub harness: Option<String>,
    /// Its scope as every list names it ([`Instruction::layer_label`]).
    ///
    /// [`Instruction::layer_label`]: crate::instruction::Instruction::layer_label
    #[serde(skip)]
    pub label: String,
    pub cadence: String,
    pub text: String,
    pub at: String,
}

/// Time spent in a state in the window: the total, and the longest entries.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TimeSummary {
    pub total_secs: i64,
    pub longest: Vec<EntryTime>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EntryTime {
    pub entry: String,
    pub title: String,
    pub secs: i64,
    /// Whether the entry is still in that state now.
    pub ongoing: bool,
}

/// What `orcnotes retro` reports (FR-051, FR-052).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub session: String,
    pub since: String,
    /// The retro the window starts from, such as `r2`, or `None`.
    pub since_retro: Option<String>,
    pub until: String,
    pub friction: Vec<FrictionLine>,
    pub refusals: Vec<RefusalGroup>,
    pub refusals_without_session: i64,
    pub context_checks: ContextChecks,
    pub reopened: Vec<Reopened>,
    pub corrected: Vec<Corrected>,
    pub checkpoints: CheckpointSummary,
    /// The time up to which settled checkpoints may have been removed, when
    /// the window starts before it, so `checkpoints` can count too few
    /// (prune-old-work FR-019).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removed_before: Option<String>,
    pub instructions_added: Vec<InstructionAdded>,
    pub overdue: TimeSummary,
    pub human_waits: TimeSummary,
}

/// A recorded retro (FR-053, FR-055).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Retro {
    pub id: String,
    pub session: String,
    pub since: String,
    pub recorded_at: String,
    pub summary: String,
    pub links: Links,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Links {
    pub instructions: Vec<String>,
    pub issues: Vec<String>,
    pub entries: Vec<String>,
}

/// The start of the window a retro of `session` reads by default: its
/// latest recorded retro's time, or when it started.
fn window_start(conn: &Connection, session: &Session) -> Result<(String, Option<String>)> {
    let latest: Option<(i64, String)> = conn
        .query_row(
            "SELECT number, recorded_at FROM retros WHERE session_id = ?1
              ORDER BY number DESC LIMIT 1",
            [session.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(match latest {
        Some((number, at)) => (at, Some(format!("r{number}"))),
        None => (session.created_at.clone(), None),
    })
}

/// The report of `session` from `since`, a stored time, or from its latest
/// recorded retro, or its start, when `None`.
pub fn report(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    since: Option<String>,
) -> Result<Report> {
    let (since, since_retro) = match since {
        Some(since) => (since, None),
        None => window_start(conn, session)?,
    };
    let until = clock::now();
    Ok(Report {
        session: session.name.clone(),
        friction: friction(conn, session, &since)?,
        refusals: refusals(conn, workspace, session, &since)?,
        refusals_without_session: conn.query_row(
            "SELECT COUNT(*) FROM refusals
              WHERE workspace_id = ?1 AND session IS NULL AND refused_at > ?2",
            params![workspace.id, since],
            |row| row.get(0),
        )?,
        context_checks: context_checks(conn, workspace, session, &since)?,
        reopened: reopened(conn, session, &since)?,
        corrected: corrected(conn, session, &since)?,
        checkpoints: checkpoints(conn, session, &since)?,
        removed_before: crate::removal::log_removed_before(conn, workspace.id, Some(session.id))?
            .filter(|before| since < *before),
        instructions_added: instructions_added(conn, workspace, session, &since)?,
        overdue: overdue_time(conn, session, &since, &until)?,
        human_waits: human_waits(conn, session, &since, &until)?,
        since,
        since_retro,
        until,
    })
}

fn friction(conn: &Connection, session: &Session, since: &str) -> Result<Vec<FrictionLine>> {
    let mut stmt = conn.prepare(
        "SELECT k.key, k.kind, COUNT(*),
                (SELECT COUNT(*) FROM friction_occurrences a
                  WHERE a.key_id = k.id
                    AND a.id > COALESCE((SELECT MAX(s.covers_occurrence_id)
                                           FROM friction_settlements s WHERE s.key_id = k.id), 0))
           FROM friction_occurrences o JOIN friction_keys k ON k.id = o.key_id
          WHERE o.session_id = ?1 AND o.recorded_at > ?2
          GROUP BY k.id ORDER BY COUNT(*) DESC, k.key",
    )?;
    let lines = stmt
        .query_map(params![session.id, since], |row| {
            Ok(FrictionLine {
                key: row.get(0)?,
                kind: row.get(1)?,
                occurrences: row.get(2)?,
                count: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(lines)
}

fn refusals(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    since: &str,
) -> Result<Vec<RefusalGroup>> {
    let mut stmt = conn.prepare(
        "SELECT code, command, COUNT(*) FROM refusals
          WHERE workspace_id = ?1 AND session = ?2 AND refused_at > ?3
          GROUP BY code, command ORDER BY code, COUNT(*) DESC, command",
    )?;
    let rows: Vec<(String, String, i64)> = stmt
        .query_map(params![workspace.id, session.name, since], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut groups: Vec<RefusalGroup> = Vec::new();
    for (code, command, count) in rows {
        match groups.last_mut() {
            Some(group) if group.code == code => {
                group.count += count;
                group.commands.push(CommandCount { command, count });
            }
            _ => groups.push(RefusalGroup {
                code,
                count,
                commands: vec![CommandCount { command, count }],
            }),
        }
    }
    groups.sort_by(|a, b| b.count.cmp(&a.count).then(a.code.cmp(&b.code)));
    Ok(groups)
}

fn context_checks(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    since: &str,
) -> Result<ContextChecks> {
    let first: Option<String> = conn.query_row(
        "SELECT MIN(refused_at) FROM refusals
          WHERE workspace_id = ?1 AND session = ?2 AND code = 'CONTEXT_CHECK'
            AND hold LIKE 'context:%' AND refused_at > ?3",
        params![workspace.id, session.name, since],
        |row| row.get(0),
    )?;
    // Writes refused by one hold share its fingerprint.
    let held: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT hold) FROM refusals
          WHERE workspace_id = ?1 AND session = ?2 AND code = 'CONTEXT_CHECK'
            AND hold LIKE 'context:%' AND refused_at > ?3",
        params![workspace.id, session.name, since],
        |row| row.get(0),
    )?;
    let cleared_after = match first {
        Some(first) => conn.query_row(
            "SELECT COUNT(*) FROM session_events
              WHERE session_id = ?1 AND kind IN ('resumed', 'context_checked') AND at > ?2",
            params![session.id, first],
            |row| row.get(0),
        )?,
        None => 0,
    };
    Ok(ContextChecks {
        held,
        cleared_after,
    })
}

/// One version of an entry of the session, oldest first per entry.
struct VersionRow {
    row: i64,
    entry_row: i64,
    number: i64,
    title: String,
    session_id: i64,
    written_at: String,
    changed: Vec<String>,
    reason: Option<String>,
    snapshot: Snapshot,
    /// The trigger's version the entry's park was written against, as this
    /// version left it, or `None` with no trigger.
    wake_on_version: Option<i64>,
}

/// Every version of the session's entries, oldest first per entry.
fn versions(conn: &Connection, session: &Session) -> Result<Vec<VersionRow>> {
    let mut stmt = conn.prepare(
        "SELECT e.id, e.number, e.title, v.session_id, v.written_at, v.changed, v.reason, v.snapshot,
                v.wake_on_version, v.id
           FROM entry_versions v JOIN entries e ON e.id = v.entry_id
          WHERE e.session_id = ?1
          ORDER BY e.id, v.version",
    )?;
    let rows = stmt
        .query_map([session.id], |row| {
            let changed: String = row.get(5)?;
            let snapshot: String = row.get(7)?;
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                changed,
                row.get(6)?,
                snapshot,
                row.get(8)?,
                row.get(9)?,
            ))
        })?
        .collect::<rusqlite::Result<
            Vec<(
                i64,
                i64,
                String,
                i64,
                String,
                String,
                Option<String>,
                String,
                Option<i64>,
                i64,
            )>,
        >>()?;
    let mut versions = Vec::new();
    for (
        entry_row,
        number,
        title,
        session_id,
        written_at,
        changed,
        reason,
        snapshot,
        wake_on_version,
        row,
    ) in rows
    {
        let (Ok(changed), Ok(snapshot)) = (
            serde_json::from_str::<Vec<String>>(&changed),
            serde_json::from_str::<Snapshot>(&snapshot),
        ) else {
            continue;
        };
        versions.push(VersionRow {
            row,
            entry_row,
            number,
            title,
            session_id,
            written_at,
            changed,
            reason,
            snapshot,
            wake_on_version,
        });
    }
    Ok(versions)
}

/// Whether `version` restarted its entry's last check, which the staleness
/// rule counts from (`entries.checked_at`, restarted by
/// [`crate::version::write_entry_version`]; [`unlinked_trigger_end`] covers
/// the one other write that moves it). A link write and a deadline
/// write record a version without a check, and their changed fields tell
/// them apart (review cycle 2 of wake-triggers-deadlines, BUG-001):
///
/// - each names only the links (`parent`, `blocked_by`, `related_to`), the
///   deadline, and the trigger and reason a removed "blocked by" link clears;
/// - each names a link or the deadline;
/// - a link write only ever clears the trigger, while a park written by a
///   check that adds the trigger's link leaves one.
///
/// A workflow-wide change names the same fields as an entry's own status
/// change, so it still counts as a check here (#255).
fn checks(version: &VersionRow) -> bool {
    const WITHOUT_CHECK: [&str; 6] = [
        "parent",
        "blocked_by",
        "related_to",
        "deadline_at",
        "wake_on",
        "park_reason",
    ];
    let named = |field: &str| version.changed.iter().any(|name| name == field);
    let only_links_or_deadline = version
        .changed
        .iter()
        .all(|field| WITHOUT_CHECK.contains(&field.as_str()));
    let names_link_or_deadline = ["parent", "blocked_by", "related_to", "deadline_at"]
        .into_iter()
        .any(named);
    let clears_trigger_only = !named("wake_on") || version.snapshot.wake_on.is_none();
    !(only_links_or_deadline && names_link_or_deadline && clears_trigger_only)
}

/// Whether `version` moved its entry from a done-group status to an
/// unfinished one, after `before`, by `entry reopen` or any other path.
fn reopens(before: Option<&VersionRow>, version: &VersionRow) -> bool {
    let done = crate::types::StatusGroup::Done;
    version
        .changed
        .iter()
        .any(|field| field == crate::entry::REOPENED_FIELD)
        || before.is_some_and(|before| {
            before.entry_row == version.entry_row
                && before.snapshot.status_group == done
                && version.snapshot.status_group != done
                && !version.snapshot.deleted
        })
}

fn reopened(conn: &Connection, session: &Session, since: &str) -> Result<Vec<Reopened>> {
    let versions = versions(conn, session)?;
    let mut found = Vec::new();
    for (index, version) in versions.iter().enumerate() {
        let before = index.checked_sub(1).and_then(|i| versions.get(i));
        if version.written_at.as_str() > since && reopens(before, version) {
            found.push(Reopened {
                entry: entry_id(version.number),
                title: version.title.clone(),
                at: version.written_at.clone(),
                reason: version.reason.clone(),
            });
        }
    }
    Ok(found)
}

/// A status's place in its workflow, by workflow and status name, as the
/// workflows stand now.
fn positions(conn: &Connection, session: &Session) -> Result<BTreeMap<(String, String), i64>> {
    let mut stmt = conn.prepare(
        "SELECT w.name, st.name, st.position FROM statuses st
           JOIN workflows w ON w.id = st.workflow_id
          WHERE w.workspace_id = ?1",
    )?;
    let rows = stmt
        .query_map([session.workspace_id], |row| {
            Ok(((row.get(0)?, row.get(1)?), row.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

fn corrected(conn: &Connection, session: &Session, since: &str) -> Result<Vec<Corrected>> {
    let positions = positions(conn, session)?;
    let names: BTreeMap<i64, String> = {
        let mut stmt = conn.prepare("SELECT id, name FROM sessions WHERE workspace_id = ?1")?;
        stmt.query_map([session.workspace_id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut found = Vec::new();
    let mut previous: Option<&VersionRow> = None;
    let mut next_step_by: Option<i64> = None;
    let versions = versions(conn, session)?;
    for version in &versions {
        if previous.is_some_and(|previous| previous.entry_row != version.entry_row) {
            previous = None;
            next_step_by = None;
        }
        let in_window = version.written_at.as_str() > since;
        let changed = |field: &str| version.changed.iter().any(|name| name == field);
        if let Some(before) = previous
            && in_window
            && changed("status")
            && !reopens(Some(before), version)
            && before.snapshot.workflow == version.snapshot.workflow
        {
            let place = |status: &str| {
                positions
                    .get(&(version.snapshot.workflow.clone(), status.to_owned()))
                    .copied()
            };
            if let (Some(from), Some(to)) = (
                place(&before.snapshot.status),
                place(&version.snapshot.status),
            ) && to < from
            {
                found.push(Corrected {
                    entry: entry_id(version.number),
                    title: version.title.clone(),
                    kind: "status_moved_back".to_owned(),
                    detail: format!(
                        "status moved back from {} to {}",
                        before.snapshot.status, version.snapshot.status
                    ),
                    at: version.written_at.clone(),
                });
            }
        }
        if changed("next_step") || changed("created") {
            if let Some(by) = next_step_by
                && in_window
                && by != version.session_id
                && changed("next_step")
            {
                found.push(Corrected {
                    entry: entry_id(version.number),
                    title: version.title.clone(),
                    kind: "next_step_replaced".to_owned(),
                    detail: format!(
                        "next step replaced by session {}",
                        names.get(&version.session_id).cloned().unwrap_or_default()
                    ),
                    at: version.written_at.clone(),
                });
            }
            next_step_by = Some(version.session_id);
        }
        previous = Some(version);
    }
    Ok(found)
}

fn checkpoints(conn: &Connection, session: &Session, since: &str) -> Result<CheckpointSummary> {
    let (opened, settled): (i64, i64) = conn.query_row(
        "SELECT COUNT(*), COUNT(settled_at) FROM checkpoints
          WHERE session_id = ?1 AND opened_at > ?2",
        params![session.id, since],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut stmt = conn.prepare(
        "SELECT i.kind, i.outcome, COUNT(*) FROM checkpoint_items i
           JOIN checkpoints c ON c.id = i.checkpoint_id
          WHERE c.session_id = ?1 AND c.opened_at > ?2 AND i.outcome IS NOT NULL
          GROUP BY i.kind, i.outcome",
    )?;
    let mut outcomes: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    let mut still_current = 0;
    let mut still_open = 0;
    for row in stmt.query_map(params![session.id, since], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })? {
        let (kind, outcome, count) = row?;
        match outcome.as_str() {
            "still-current" => still_current += count,
            "still-open" => still_open += count,
            _ => {}
        }
        outcomes.entry(kind).or_default().insert(outcome, count);
    }
    Ok(CheckpointSummary {
        opened,
        settled,
        outcomes,
        still_current,
        still_open,
    })
}

fn instructions_added(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    since: &str,
) -> Result<Vec<InstructionAdded>> {
    let mut stmt = conn.prepare(
        "SELECT i.id, ev.at FROM instruction_events ev
           JOIN instructions i ON i.id = ev.instruction_id
          WHERE ev.kind = 'added' AND ev.at > ?1
            AND (i.layer = 'global'
                 OR (i.layer = 'harness' AND i.harness = ?2)
                 OR (i.layer = 'workspace' AND i.workspace_id = ?3))
          ORDER BY ev.id",
    )?;
    let added: Vec<(i64, String)> = stmt
        .query_map(params![since, session.harness, workspace.id], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    added
        .into_iter()
        .map(|(row, at)| {
            let instruction = crate::instruction::of_row(conn, row)?;
            Ok(InstructionAdded {
                layer: instruction.layer.as_str().to_owned(),
                label: instruction.layer_label(),
                cadence: instruction.cadence.to_string(),
                id: instruction.id,
                harness: instruction.harness,
                text: instruction.text,
                at,
            })
        })
        .collect()
}

/// The seconds of `[from, to)` that fall in `[since, until)`.
fn overlap(from: &str, to: &str, since: &str, until: &str) -> i64 {
    let start = std::cmp::max(from, since);
    let end = std::cmp::min(to, until);
    if start >= end {
        return 0;
    }
    match (clock::seconds_since(start), clock::seconds_since(end)) {
        (Some(a), Some(b)) => (a - b).max(0),
        _ => 0,
    }
}

/// `at` plus `seconds`, as stored text.
fn plus(at: &str, seconds: i64) -> Option<String> {
    let at =
        time::OffsetDateTime::parse(at, &time::format_description::well_known::Rfc3339).ok()?;
    Some(clock::format(at + time::Duration::seconds(seconds)))
}

/// Sums per-entry spans into a [`TimeSummary`] with the longest first.
fn summarize(spans: BTreeMap<i64, (i64, String, i64, bool)>) -> TimeSummary {
    let total_secs = spans.values().map(|(_, _, secs, _)| *secs).sum();
    let mut longest: Vec<EntryTime> = spans
        .into_values()
        .filter(|(_, _, secs, _)| *secs > 0)
        .map(|(number, title, secs, ongoing)| EntryTime {
            entry: entry_id(number),
            title,
            secs,
            ongoing,
        })
        .collect();
    longest.sort_by(|a, b| b.secs.cmp(&a.secs).then(a.entry.cmp(&b.entry)));
    longest.truncate(LONGEST);
    TimeSummary {
        total_secs,
        longest,
    }
}

/// The time the session's entries spent overdue in the window, computed
/// from their versions against each status's current staleness rule, by the
/// rule checkpoints and `entry list --overdue` follow ([`ParkTimes`]): from
/// each version until its next version or now, an unfinished entry isn't
/// overdue while parked, and once its park ends, at the earlier of its
/// revisit time and its trigger's finish, it is overdue from its rule's time
/// after the latest of its last check as that version left it ([`checks`]
/// and [`unlinked_trigger_end`])
/// and whichever of the two had passed by each moment
/// (wake-triggers-deadlines FR-008, FR-010).
fn overdue_time(
    conn: &Connection,
    session: &Session,
    since: &str,
    until: &str,
) -> Result<TimeSummary> {
    let rules: BTreeMap<(String, String), i64> = {
        let mut stmt = conn.prepare(
            "SELECT w.name, st.name, st.check_within_secs FROM statuses st
               JOIN workflows w ON w.id = st.workflow_id
              WHERE w.workspace_id = ?1 AND st.check_within_secs IS NOT NULL",
        )?;
        stmt.query_map([session.workspace_id], |row| {
            Ok(((row.get(0)?, row.get(1)?), row.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    let versions = versions(conn, session)?;
    let mut spans: BTreeMap<i64, (i64, String, i64, bool)> = BTreeMap::new();
    let mut triggers: BTreeMap<(i64, Option<i64>), Option<String>> = BTreeMap::new();
    // The entry and the time of its last check, carried across the versions
    // that aren't one.
    let mut last_check: Option<(i64, String)> = None;
    for (index, version) in versions.iter().enumerate() {
        let next = versions
            .get(index + 1)
            .filter(|next| next.entry_row == version.entry_row);
        let checked_at = match last_check {
            Some((row, at)) if row == version.entry_row && !checks(version) => {
                let before = index.checked_sub(1).and_then(|i| versions.get(i));
                let ended = unlinked_trigger_end(conn, session.workspace_id, before, version)?;
                ended.map_or(at.clone(), |ended| ended.max(at))
            }
            _ => version.written_at.clone(),
        };
        last_check = Some((version.entry_row, checked_at.clone()));
        let snapshot = &version.snapshot;
        if snapshot.deleted || snapshot.status_group == crate::types::StatusGroup::Done {
            continue;
        }
        let Some(rule) = rules.get(&(snapshot.workflow.clone(), snapshot.status.clone())) else {
            continue;
        };
        let ended = match &snapshot.wake_on {
            Some(trigger) => {
                let number = crate::entry::parse_id(trigger)?;
                // Each version counts its own park from the trigger's
                // version that park was written against, so an earlier park
                // on the same trigger ends when the trigger finished before
                // it was reopened (review round 2 of #228, L5).
                let since = version.wake_on_version;
                match triggers.get(&(number, since)) {
                    Some(ended) => ended.clone(),
                    None => {
                        let ended = crate::park::trigger_ended_at(
                            conn,
                            session.workspace_id,
                            number,
                            since,
                        )?
                        .flatten();
                        triggers.insert((number, since), ended.clone());
                        ended
                    }
                }
            }
            None => None,
        };
        let park = ParkTimes {
            revisit_at: snapshot.revisit_at.clone(),
            wake_on: snapshot.wake_on.is_some(),
            wake_ended_at: ended,
        };
        let from = version.written_at.as_str();
        let to = next.map_or(until, |next| next.written_at.as_str());
        // The park and the time the rule counts from change only at the
        // revisit time and the trigger's finish, so the span is cut there
        // and each piece is judged at its start.
        let mut cuts: Vec<&str> = [park.revisit_at.as_deref(), park.wake_ended_at.as_deref()]
            .into_iter()
            .flatten()
            .filter(|cut| from < *cut && *cut < to)
            .collect();
        cuts.sort_unstable();
        cuts.dedup();
        let starts = std::iter::once(from).chain(cuts.iter().copied());
        let ends = cuts.iter().copied().chain(std::iter::once(to));
        let mut secs = 0;
        let mut overdue_at_end = false;
        for (start, end) in starts.zip(ends) {
            overdue_at_end = false;
            if park.is_parked_at(start) {
                continue;
            }
            let Some(overdue_from) = plus(&park.counts_from_at(&checked_at, start), *rule) else {
                continue;
            };
            let overdue_from = std::cmp::max(overdue_from.as_str(), start);
            secs += overlap(overdue_from, end, since, until);
            overdue_at_end = overdue_from < end;
        }
        let span = spans.entry(version.entry_row).or_insert((
            version.number,
            version.title.clone(),
            0,
            false,
        ));
        span.2 += secs;
        if next.is_none() && overdue_at_end {
            span.3 = true;
        }
    }
    Ok(summarize(spans))
}

/// When the trigger that `version`, which isn't a check, cleared from the
/// entry as `before` left it had ended by then, if it did. Removing the link
/// to such a trigger moves the last check to its end, when that is later, as
/// [`crate::park`] does (agent-paper-cuts FR-046).
fn unlinked_trigger_end(
    conn: &Connection,
    workspace_id: i64,
    before: Option<&VersionRow>,
    version: &VersionRow,
) -> Result<Option<String>> {
    let Some(before) = before.filter(|_| version.snapshot.wake_on.is_none()) else {
        return Ok(None);
    };
    let Some(trigger) = &before.snapshot.wake_on else {
        return Ok(None);
    };
    crate::park::trigger_ended_by(
        conn,
        workspace_id,
        crate::entry::parse_id(trigger)?,
        before.wake_on_version,
        version.row,
    )
}

/// The time next steps the human takes waited in the window: from each
/// version that left an unfinished entry with the human's step until its
/// next version or now.
fn human_waits(
    conn: &Connection,
    session: &Session,
    since: &str,
    until: &str,
) -> Result<TimeSummary> {
    let versions = versions(conn, session)?;
    let mut spans: BTreeMap<i64, (i64, String, i64, bool)> = BTreeMap::new();
    for (index, version) in versions.iter().enumerate() {
        let next = versions
            .get(index + 1)
            .filter(|next| next.entry_row == version.entry_row);
        let snapshot = &version.snapshot;
        if snapshot.deleted
            || snapshot.status_group == crate::types::StatusGroup::Done
            || snapshot.next_by != Some(crate::next_step::NextBy::Human)
        {
            continue;
        }
        let to = next.map_or(until, |next| next.written_at.as_str());
        let secs = overlap(&version.written_at, to, since, until);
        let span = spans.entry(version.entry_row).or_insert((
            version.number,
            version.title.clone(),
            0,
            false,
        ));
        span.2 += secs;
        if next.is_none() {
            span.3 = true;
        }
    }
    Ok(summarize(spans))
}

/// What `retro record` links a retro to, as given.
#[derive(Debug, Clone, Default)]
pub struct NewLinks {
    pub instructions: Vec<String>,
    pub issues: Vec<String>,
    pub entries: Vec<String>,
}

/// Records a retro of the acting session covering the window [`report`]
/// reads now, with its summary and links (FR-053): each instruction must
/// apply to the session, each entry belong to it, and each issue be an
/// `https://` URL; nothing may be named twice. Whether an instruction applies
/// is for the writing machine to say, so a copy links the ones it holds,
/// removed or not (#374).
pub fn record(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    summary: &str,
    links: &NewLinks,
) -> Result<Retro> {
    let length = summary.chars().count();
    if summary.trim().is_empty() || length > MAX_SUMMARY {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "a retro's summary is 1 to {MAX_SUMMARY} characters of text; this one has {length}"
            ),
        ));
    }
    let twice = |values: &[String]| {
        let mut seen = std::collections::BTreeSet::new();
        values
            .iter()
            .find(|value| !seen.insert(value.as_str()))
            .cloned()
    };
    for named in [&links.instructions, &links.issues, &links.entries] {
        if let Some(repeated) = twice(named) {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!("{repeated} is named twice; name each link once"),
            )
            .with_details(json!({"link": repeated})));
        }
    }
    for issue in &links.issues {
        let valid = issue
            .strip_prefix("https://")
            .is_some_and(|rest| !rest.is_empty() && !rest.chars().any(char::is_whitespace));
        if !valid {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!("'{issue}' isn't an issue link; give an https:// URL"),
            )
            .with_details(json!({"issue": issue})));
        }
    }
    let applicable = crate::instruction::applicable(conn, Some(workspace), Some(&acting.harness))?;
    let mut instruction_rows = Vec::new();
    for id in &links.instructions {
        crate::sync::scope::judged_by_its_writer(|| {
            let found = crate::instruction::get(conn, id, Some(workspace))?;
            if applicable
                .iter()
                .any(|instruction| instruction.row_id == found.row_id)
            {
                return Ok(());
            }
            Err(Error::new(
                ErrorCode::InstructionNotFound,
                format!("{id} doesn't apply to the session '{}'", acting.name),
            )
            .with_details(json!({"instruction": id})))
        })?;
        let number = crate::instruction::parse_id(id)?;
        let named = crate::instruction::get_even_removed(conn, number, Some(workspace))?;
        instruction_rows.push(named.row_id);
    }
    let mut entry_rows = Vec::new();
    for id in &links.entries {
        let found = crate::entry::get(conn, workspace, id)?;
        crate::entry::ensure_in_acting_session(conn, &found, acting)?;
        entry_rows.push(found.row);
    }
    let (since, _) = window_start(conn, acting)?;
    let number: i64 = conn.query_row(
        "SELECT COALESCE(MAX(number), 0) + 1 FROM retros WHERE session_id = ?1",
        [acting.id],
        |row| row.get(0),
    )?;
    let now = clock::now();
    conn.execute(
        "INSERT INTO retros (session_id, number, summary, since, recorded_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![acting.id, number, summary, since, now],
    )?;
    let retro = conn.last_insert_rowid();
    for row in instruction_rows {
        conn.execute(
            "INSERT INTO retro_links (retro_id, kind, instruction_id) VALUES (?1, 'instruction', ?2)",
            params![retro, row],
        )?;
    }
    for issue in &links.issues {
        conn.execute(
            "INSERT INTO retro_links (retro_id, kind, url) VALUES (?1, 'issue', ?2)",
            params![retro, issue],
        )?;
    }
    for row in entry_rows {
        conn.execute(
            "INSERT INTO retro_links (retro_id, kind, entry_id) VALUES (?1, 'entry', ?2)",
            params![retro, row],
        )?;
    }
    load(conn, retro)
}

/// The session's retros, oldest first.
pub fn list(conn: &Connection, session: &Session) -> Result<Vec<Retro>> {
    let rows: Vec<i64> = {
        let mut stmt =
            conn.prepare("SELECT id FROM retros WHERE session_id = ?1 ORDER BY number")?;
        stmt.query_map([session.id], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    rows.into_iter().map(|row| load(conn, row)).collect()
}

/// The workspace's retros recorded after `after`, a stored time, in the
/// session `session_row` when given, oldest first, as `changes` lists them.
pub fn recorded_since(
    conn: &Connection,
    workspace: &Workspace,
    after: &str,
    session_row: Option<i64>,
) -> Result<Vec<Retro>> {
    let rows: Vec<i64> = {
        let mut stmt = conn.prepare(
            "SELECT r.id FROM retros r JOIN sessions s ON s.id = r.session_id
              WHERE s.workspace_id = ?1 AND COALESCE(r.applied_at, r.recorded_at) > ?2 AND (?3 IS NULL OR s.id = ?3)
              ORDER BY r.recorded_at, r.id",
        )?;
        stmt.query_map(params![workspace.id, after, session_row], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    rows.into_iter().map(|row| load(conn, row)).collect()
}

fn load(conn: &Connection, row: i64) -> Result<Retro> {
    let (number, session, since, recorded_at, summary): (i64, String, String, String, String) =
        conn.query_row(
            "SELECT r.number, s.name, r.since, r.recorded_at, r.summary
               FROM retros r JOIN sessions s ON s.id = r.session_id WHERE r.id = ?1",
            [row],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;
    let mut links = Links::default();
    let mut stmt = conn.prepare(
        "SELECT l.kind, i.number, e.number, l.url FROM retro_links l
           LEFT JOIN instructions i ON i.id = l.instruction_id
           LEFT JOIN entries e ON e.id = l.entry_id
          WHERE l.retro_id = ?1 ORDER BY l.id",
    )?;
    for link in stmt.query_map([row], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<i64>>(1)?,
            r.get::<_, Option<i64>>(2)?,
            r.get::<_, Option<String>>(3)?,
        ))
    })? {
        match link? {
            (kind, Some(number), _, _) if kind == "instruction" => {
                links.instructions.push(format!("i{number}"))
            }
            (kind, _, Some(number), _) if kind == "entry" => links.entries.push(entry_id(number)),
            (_, _, _, Some(url)) => links.issues.push(url),
            _ => {}
        }
    }
    Ok(Retro {
        id: format!("r{number}"),
        session,
        since,
        recorded_at,
        summary,
        links,
    })
}
