//! Checkpoints: Orc Notes asks the agent, item by item, about everything in a
//! session that may have slipped since its last checkpoint (spec FR-032 to
//! FR-041, ADR 0010).
//!
//! A checkpoint comes due at the first session write at which the session
//! has made at least the workspace's `checkpoint_every` writes since its
//! latest checkpoint opened and at least `checkpoint_min_interval_secs`
//! have passed since that checkpoint was fully settled; a session with no
//! checkpoint is due at its first session write. The write that makes it due
//! succeeds, and the checkpoint opens in the same transaction, after the
//! write's own work and count. `checkpoint run` opens one on demand. Each
//! item is stored pending, and checkpoints are numbered within their
//! session, so an item's ID is `c<N>.<M>`: item M of the session's
//! checkpoint N.

use crate::clock;
use crate::drift::{self, Drift};
use crate::entry::Entry;
use crate::error::{Error, ErrorCode, Result};
use crate::log::FollowUps;
use crate::next_step;
use crate::park::{ParkTimes, blocker_finished_at, wake_ended_at};
use crate::renamed::{advised, advised_span, code_span, flag};
use crate::session::Session;
use crate::session_work::{Retry, Subject};
use crate::types::{Reason, StalenessRule};
use crate::version::entry_id;
use crate::workflow::stored_rule;
use crate::workspace::{self, Workspace};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::fmt;
use std::str::FromStr;

/// What a checkpoint item is about. Entry kinds come first, in the priority
/// order that picks one per entry (spec FR-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// A live unfinished entry past its status's staleness rule.
    Overdue,
    /// A drifting entry.
    Drifting,
    /// A live unfinished entry with no next step.
    NextStepMissing,
    /// A live unfinished entry whose next step the human takes, in a status
    /// that doesn't need the human (retro-findings FR-031).
    HumanStepMisplaced,
    /// A live unfinished entry one of whose blockers finished or was deleted
    /// since its next step last changed and the previous checkpoint opened
    /// (retro-findings FR-038, issue #64).
    BlockerFinished,
    /// A live unfinished entry whose revisit time has passed, once per
    /// revisit time (retro-findings FR-036).
    RevisitDue,
    /// A live unfinished entry named by a covered log line, with no
    /// entry-level change since the latest such line. One whose next step
    /// was set or confirmed since the previous checkpoint is asked about at
    /// the next one instead (agent-paper-cuts FR-003).
    EntryNotUpdated,
    /// A live unfinished entry that changed since its next step last changed
    /// or was confirmed, a log line alone aside (agent-paper-cuts FR-001).
    NextStepStale,
    /// A live unfinished entry with open checklist items, raised beside any
    /// other item about the entry (retro-findings FR-017).
    ChecklistOpen,
    /// A live unfinished entry whose deadline is within the workspace's
    /// deadline warning, once per deadline, raised beside any other item
    /// about the entry (wake-triggers-deadlines FR-016).
    DeadlineNear,
    /// A live unfinished entry whose deadline has passed, once per
    /// deadline, raised beside any other item about the entry.
    DeadlinePassed,
    /// An open fog item of the session.
    OpenFog,
    /// A covered log line of the session that created no follow-up, didn't
    /// declare that it promises nothing (agent-friction FR-018), and names
    /// no unfinished entry whose next step was set or confirmed at or after
    /// it (agent-paper-cuts FR-004).
    LogLine,
    /// The question "any friction since the last check?".
    Friction,
}

impl ItemKind {
    pub const ALL: [ItemKind; 14] = [
        ItemKind::Overdue,
        ItemKind::Drifting,
        ItemKind::NextStepMissing,
        ItemKind::HumanStepMisplaced,
        ItemKind::BlockerFinished,
        ItemKind::RevisitDue,
        ItemKind::EntryNotUpdated,
        ItemKind::NextStepStale,
        ItemKind::ChecklistOpen,
        ItemKind::DeadlineNear,
        ItemKind::DeadlinePassed,
        ItemKind::OpenFog,
        ItemKind::LogLine,
        ItemKind::Friction,
    ];

    /// The stored and JSON form, such as `next_step_missing`.
    pub fn as_str(self) -> &'static str {
        match self {
            ItemKind::Overdue => "overdue",
            ItemKind::Drifting => "drifting",
            ItemKind::NextStepMissing => "next_step_missing",
            ItemKind::HumanStepMisplaced => "human_step_misplaced",
            ItemKind::BlockerFinished => "blocker_finished",
            ItemKind::RevisitDue => "revisit_due",
            ItemKind::EntryNotUpdated => "entry_not_updated",
            ItemKind::NextStepStale => "next_step_stale",
            ItemKind::ChecklistOpen => "checklist_open",
            ItemKind::DeadlineNear => "deadline_near",
            ItemKind::DeadlinePassed => "deadline_passed",
            ItemKind::OpenFog => "open_fog",
            ItemKind::LogLine => "log_line",
            ItemKind::Friction => "friction",
        }
    }

    /// The outcomes `checkpoint settle` accepts for an item of this kind;
    /// none for the kinds only the write that clears them settles (spec
    /// FR-035). A `next_step_stale` item is one of those: confirming the
    /// step, with a note its entry's history keeps, says it's still right
    /// (agent-paper-cuts FR-005).
    pub fn outcomes(self) -> &'static [Outcome] {
        match self {
            ItemKind::Overdue
            | ItemKind::Drifting
            | ItemKind::NextStepMissing
            | ItemKind::HumanStepMisplaced
            | ItemKind::RevisitDue
            | ItemKind::NextStepStale => &[],
            ItemKind::BlockerFinished => &[Outcome::StillCurrent],
            ItemKind::EntryNotUpdated => &[Outcome::NoUpdateNeeded],
            ItemKind::ChecklistOpen => &[Outcome::StillOpen],
            ItemKind::DeadlineNear => &[Outcome::OnTrack],
            ItemKind::DeadlinePassed => &[Outcome::StillNeeded],
            ItemKind::OpenFog => &[Outcome::StillOpen],
            ItemKind::LogLine => &[Outcome::NoPromise, Outcome::FollowUp],
            ItemKind::Friction => &[Outcome::NoFriction, Outcome::Recorded],
        }
    }

    /// Whether `checkpoint settle` accepts `outcome` for an item of this
    /// kind: one of [`ItemKind::outcomes`], and, in a replay, the
    /// `still-current` that releases to 0.11.0 took for a `next_step_stale`
    /// item (agent-paper-cuts FR-005).
    fn accepts(self, outcome: Outcome) -> bool {
        self.outcomes().contains(&outcome)
            || (self == ItemKind::NextStepStale
                && outcome == Outcome::StillCurrent
                && crate::sync::scope::replaying())
    }

    fn parse(text: &str) -> Option<ItemKind> {
        ItemKind::ALL.into_iter().find(|kind| kind.as_str() == text)
    }
}

impl fmt::Display for ItemKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How an item was settled (spec FR-035). `resolved` is recorded only by
/// the write that cleared the item's condition; the others are given to
/// `checkpoint settle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Outcome {
    #[serde(rename = "resolved")]
    Resolved,
    #[serde(rename = "no-update-needed")]
    NoUpdateNeeded,
    #[serde(rename = "still-current")]
    StillCurrent,
    #[serde(rename = "still-open")]
    StillOpen,
    #[serde(rename = "no-promise")]
    NoPromise,
    #[serde(rename = "follow-up")]
    FollowUp,
    /// No friction since the last check: `none`.
    #[serde(rename = "none")]
    NoFriction,
    #[serde(rename = "recorded")]
    Recorded,
    /// A near deadline the entry will meet (wake-triggers-deadlines FR-017).
    #[serde(rename = "on-track")]
    OnTrack,
    /// A passed deadline whose entry is still needed.
    #[serde(rename = "still-needed")]
    StillNeeded,
}

impl Outcome {
    pub const ALL: [Outcome; 10] = [
        Outcome::Resolved,
        Outcome::NoUpdateNeeded,
        Outcome::StillCurrent,
        Outcome::StillOpen,
        Outcome::NoPromise,
        Outcome::FollowUp,
        Outcome::NoFriction,
        Outcome::Recorded,
        Outcome::OnTrack,
        Outcome::StillNeeded,
    ];

    /// The stored and typed form, such as `no-update-needed`.
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Resolved => "resolved",
            Outcome::NoUpdateNeeded => "no-update-needed",
            Outcome::StillCurrent => "still-current",
            Outcome::StillOpen => "still-open",
            Outcome::NoPromise => "no-promise",
            Outcome::FollowUp => "follow-up",
            Outcome::NoFriction => "none",
            Outcome::Recorded => "recorded",
            Outcome::OnTrack => "on-track",
            Outcome::StillNeeded => "still-needed",
        }
    }

    /// Whether settling with it needs a note saying why (spec FR-035,
    /// agent-paper-cuts FR-006).
    pub fn needs_note(self) -> bool {
        matches!(
            self,
            Outcome::NoUpdateNeeded
                | Outcome::StillCurrent
                | Outcome::StillOpen
                | Outcome::OnTrack
                | Outcome::StillNeeded
        )
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Outcome {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        Outcome::ALL
            .into_iter()
            .find(|outcome| outcome.as_str() == text)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "'{text}' isn't a checkpoint outcome; use no-update-needed, still-current, still-open, no-promise, follow-up, none, recorded, on-track, or still-needed"
                    ),
                )
            })
    }
}

/// Why a checkpoint opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenedBy {
    /// The cadence brought it due at a session write.
    Cadence,
    /// `checkpoint run` opened it.
    Run,
}

impl OpenedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            OpenedBy::Cadence => "cadence",
            OpenedBy::Run => "run",
        }
    }

    fn parse(text: &str) -> OpenedBy {
        if text == "run" {
            OpenedBy::Run
        } else {
            OpenedBy::Cadence
        }
    }
}

/// How a checkpoint opened, for display only (JSON keeps `opened_reason`):
/// a `cadence` checkpoint with no earlier one in its session opened on the
/// session's first write, or, when that wasn't the session's first write
/// (a session from before 0.3.0), on its first write since 0.3.0. The CLI
/// and the desktop app share it.
pub fn opened_label(number: i64, opened_by: OpenedBy, opened_write_count: i64) -> &'static str {
    match opened_by {
        OpenedBy::Run => "by checkpoint run",
        OpenedBy::Cadence if number == 1 && opened_write_count == 1 => {
            "on the session's first write"
        }
        OpenedBy::Cadence if number == 1 => "on its first write since 0.3.0",
        OpenedBy::Cadence => "on the cadence",
    }
}

impl fmt::Display for OpenedBy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Whether an item still waits for its outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    Pending,
    Settled,
}

/// The question a `friction` item asks.
pub const FRICTION_QUESTION: &str = "Any friction since the last check?";

/// One checkpoint item, as reads give it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    /// Its ID, such as `c3.2`.
    pub id: String,
    pub kind: ItemKind,
    /// The entry (`e4`) or fog item (`f2`) it is about; `None` for a log
    /// line or the friction question.
    pub subject: Option<String>,
    /// The entry's or fog item's title, the log line's text, or the
    /// friction question.
    pub text: String,
    pub state: ItemState,
    pub outcome: Option<Outcome>,
    pub note: Option<String>,
    /// What settled it: `{entry, version}` or `{fog, event}` for a write
    /// that resolved it, `{follow_ups}` for a follow-up, `{friction}` for
    /// the occurrences a `recorded` outcome found; `None` otherwise.
    pub settled_by: Option<Value>,
    pub settled_at: Option<String>,
    /// While it is pending, the first way to settle it, as one command:
    /// the action it asks for when it asks for one, such as creating a log
    /// line's follow-up or promoting a fog item.
    pub settle: Option<String>,
    /// While it is pending, every other way to settle it, each one command,
    /// such as the outcome that says no action was needed; empty once it is
    /// settled.
    pub alternatives: Vec<String>,
    /// The outcomes `checkpoint settle` takes for its kind, pending or
    /// settled; empty for a kind only a write settles (agent-paper-cuts
    /// FR-007).
    pub outcomes: &'static [Outcome],
}

/// A checkpoint with its items, as reads give it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Checkpoint {
    #[serde(skip)]
    pub row: i64,
    /// Its ID within the session, such as `c3`.
    pub id: String,
    pub session: String,
    pub opened_at: String,
    pub opened_reason: OpenedBy,
    /// When its last item was settled; `None` while any is pending.
    pub settled_at: Option<String>,
    pub items: Vec<Item>,
    /// Whether some of its items were removed, 30 days or more after it was
    /// settled, and only `items` stay (prune-old-work FR-014, FR-019).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub items_removed: bool,
    /// The session's write count when it opened, for [`opened_label`].
    #[serde(skip)]
    pub opened_write_count: i64,
}

impl Checkpoint {
    /// How it opened, for display: see [`opened_label`].
    pub fn opened_label(&self) -> &'static str {
        opened_label(
            parse_id(&self.id).unwrap_or(0),
            self.opened_reason,
            self.opened_write_count,
        )
    }

    /// Its items still pending.
    pub fn pending(&self) -> impl Iterator<Item = &Item> {
        self.items
            .iter()
            .filter(|item| item.state == ItemState::Pending)
    }
}

/// A checkpoint as `checkpoint list` lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CheckpointSummary {
    pub id: String,
    pub session: String,
    pub opened_at: String,
    pub opened_reason: OpenedBy,
    pub settled_at: Option<String>,
    pub items: i64,
    pub pending: i64,
    /// Whether some of its items were removed, as [`Checkpoint`] says it, so
    /// `items` counts only those that stay.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub items_removed: bool,
    /// The session's write count when it opened, for [`opened_label`].
    #[serde(skip)]
    pub opened_write_count: i64,
}

impl CheckpointSummary {
    /// How it opened, for display: see [`opened_label`].
    pub fn opened_label(&self) -> &'static str {
        opened_label(
            parse_id(&self.id).unwrap_or(0),
            self.opened_reason,
            self.opened_write_count,
        )
    }
}

/// One item of a checkpoint a command opened, as the envelope's
/// `checkpoint` gives it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DueItem {
    pub id: String,
    pub kind: ItemKind,
    pub subject: Option<String>,
    pub text: String,
    pub settle: String,
    pub alternatives: Vec<String>,
    /// As [`Item::outcomes`].
    pub outcomes: &'static [Outcome],
}

/// The checkpoint a command opened: the envelope's `checkpoint`, and the
/// text's `Checkpoint c<N> due:` block (ADR 0004).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CheckpointDue {
    pub id: String,
    pub opened_reason: OpenedBy,
    pub items: Vec<DueItem>,
}

impl From<&Checkpoint> for CheckpointDue {
    fn from(checkpoint: &Checkpoint) -> CheckpointDue {
        CheckpointDue {
            id: checkpoint.id.clone(),
            opened_reason: checkpoint.opened_reason,
            items: checkpoint
                .pending()
                .map(|item| DueItem {
                    id: item.id.clone(),
                    kind: item.kind,
                    subject: item.subject.clone(),
                    text: item.text.clone(),
                    settle: item.settle.clone().unwrap_or_default(),
                    alternatives: item.alternatives.clone(),
                    outcomes: item.outcomes,
                })
                .collect(),
        }
    }
}

/// A checkpoint item's ID, `c<N>.<M>`: item M of checkpoint N of the
/// session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemId {
    pub checkpoint: i64,
    pub item: i64,
}

impl ItemId {
    /// Parses `c<N>.<M>`, refusing anything else with `INVALID_INPUT`.
    pub fn parse(text: &str) -> Result<ItemId> {
        let parsed = text.strip_prefix('c').and_then(|rest| {
            let (checkpoint, item) = rest.split_once('.')?;
            Some(ItemId {
                checkpoint: positive(checkpoint)?,
                item: positive(item)?,
            })
        });
        parsed.ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidInput,
                format!("'{text}' isn't a checkpoint item ID; item IDs look like c3.2"),
            )
        })
    }
}

impl fmt::Display for ItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "c{}.{}", self.checkpoint, self.item)
    }
}

/// Parses a checkpoint ID such as `c3` into its number in the session.
pub fn parse_id(text: &str) -> Result<i64> {
    text.strip_prefix('c').and_then(positive).ok_or_else(|| {
        Error::new(
            ErrorCode::InvalidInput,
            format!("'{text}' isn't a checkpoint ID; checkpoint IDs look like c3"),
        )
    })
}

fn positive(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<i64>().ok().filter(|number| *number >= 1)
}

/// Opens a checkpoint in `acting` when the write just counted brings one
/// due (spec FR-032): the session has no checkpoint, or its latest one is
/// fully settled, at least `checkpoint_every` writes have been counted since
/// it opened, and at least `checkpoint_min_interval_secs` have passed since
/// it was settled. `marks` were read before the write began, so a
/// session's first checkpoint covers only the log lines that write added,
/// and its `friction` item counts the friction occurrences that write
/// recorded. Called by the session write after its work and count.
pub(crate) fn open_if_due(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    marks: &WriteMarks,
) -> Result<Option<CheckpointDue>> {
    let latest: Option<(i64, Option<String>)> = conn
        .query_row(
            "SELECT opened_write_count, settled_at FROM checkpoints
              WHERE session_id = ?1 ORDER BY number DESC LIMIT 1",
            [acting.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let due = match latest {
        None => true,
        Some((_, None)) => false,
        Some((opened_write_count, Some(settled_at))) => {
            let settings = workspace::settings(conn, workspace)?;
            let write_count = write_count(conn, acting)?;
            write_count - opened_write_count >= settings.checkpoint_every()
                && clock::seconds_since(&settled_at)
                    .is_some_and(|secs| secs >= settings.checkpoint_min_interval_secs())
        }
    };
    if !due {
        return Ok(None);
    }
    let opened = open(conn, workspace, acting, OpenedBy::Cadence, marks)?;
    Ok(Some(CheckpointDue::from(&opened)))
}

/// Opens a checkpoint in `acting` at once, whatever the cadence, which it
/// restarts (`checkpoint run`, spec FR-033). Refused with
/// `CHECKPOINT_PENDING` while a checkpoint of the session has pending
/// items. The caller holds the session to pending instructions and friction
/// first, and doesn't count it as a write.
pub fn run(conn: &Connection, workspace: &Workspace, acting: &Session) -> Result<Checkpoint> {
    // Judged once, by the machine that wrote: a replay never refuses over it
    // (sync-service FR-019).
    if !crate::sync::scope::replaying()
        && let Some(open) = open_checkpoint(conn, acting)?
    {
        return Err(pending_error(
            acting,
            &open,
            "open another checkpoint",
            Retry::Command,
        ));
    }
    let marks = WriteMarks::read(conn)?;
    open(conn, workspace, acting, OpenedBy::Run, &marks)
}

fn write_count(conn: &Connection, session: &Session) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT write_count FROM sessions WHERE id = ?1",
        [session.id],
        |row| row.get(0),
    )?)
}

/// One item about to be stored: its kind and the row it is about.
struct NewItem {
    kind: ItemKind,
    entry: Option<i64>,
    fog: Option<i64>,
    log_line: Option<i64>,
}

/// Opens the session's next checkpoint and stores its items as pending.
/// It covers the session's log lines above the previous checkpoint's log
/// mark, or above `marks.log_line` for the session's first. Its `friction`
/// item keeps `marks.friction` in its details as `occurrence_mark`, so a
/// `recorded` outcome counts the occurrences above it, those the write that
/// opened it recorded included; reads leave the mark out while the item is
/// pending.
fn open(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    opened_by: OpenedBy,
    marks: &WriteMarks,
) -> Result<Checkpoint> {
    let previous: Option<(i64, Covers)> = conn
        .query_row(
            "SELECT c.number, IFNULL(c.opened_log_mark, 0), c.id, c.opened_at,
                    (SELECT b.opened_at FROM checkpoints b
                      WHERE b.session_id = c.session_id AND b.number = c.number - 1)
               FROM checkpoints c
              WHERE c.session_id = ?1 ORDER BY c.number DESC LIMIT 1",
            [acting.id],
            |row| {
                let covers = Covers {
                    after: row.get(1)?,
                    previous: row.get(2)?,
                    previous_opened_at: row.get(3)?,
                    before_previous_opened_at: row.get(4)?,
                };
                Ok((row.get(0)?, covers))
            },
        )
        .optional()?;
    let (latest, covers) = previous.unwrap_or((
        0,
        Covers {
            after: marks.log_line,
            previous: None,
            previous_opened_at: None,
            before_previous_opened_at: None,
        },
    ));
    let number: i64 = latest + 1;
    let items = compute(conn, workspace, acting, &covers)?;
    conn.execute(
        "INSERT INTO checkpoints
             (session_id, number, opened_at, opened_by, opened_write_count, opened_log_mark)
         VALUES (?1, ?2, ?3, ?4,
                 (SELECT write_count FROM sessions WHERE id = ?1),
                 (SELECT MAX(id) FROM log_lines))",
        params![acting.id, number, clock::now(), opened_by.as_str()],
    )?;
    let row = conn.last_insert_rowid();
    let mut insert = conn.prepare_cached(
        "INSERT INTO checkpoint_items
             (checkpoint_id, number, kind, entry_id, fog_id, log_line_id, details)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    let occurrence_mark = json!({ OCCURRENCE_MARK: marks.friction }).to_string();
    for (index, item) in items.iter().enumerate() {
        let blockers = match (item.kind, item.entry) {
            (ItemKind::BlockerFinished, Some(entry)) => Some(finished_blockers(conn, entry)?),
            (ItemKind::DeadlineNear | ItemKind::DeadlinePassed, Some(entry)) => {
                Some(deadline_details(conn, entry)?)
            }
            _ => None,
        };
        let details = match item.kind {
            ItemKind::Friction => Some(occurrence_mark.as_str()),
            _ => blockers.as_deref(),
        };
        insert.execute(params![
            row,
            index as i64 + 1,
            item.kind.as_str(),
            item.entry,
            item.fog,
            item.log_line,
            details
        ])?;
    }
    crate::finished::raise(conn, acting)?;
    load(conn, row)
}

/// What a checkpoint about to open covers.
struct Covers {
    /// The session's log lines above this row.
    after: i64,
    /// The row of the session's previous checkpoint; `None` for its first.
    previous: Option<i64>,
    /// When the session's previous checkpoint opened; `None` for its first.
    previous_opened_at: Option<String>,
    /// When the one before that opened; `None` when there is none, or it
    /// was removed.
    before_previous_opened_at: Option<String>,
}

/// SQL for the log line row above which a line naming the entry `e` asks
/// whether it was updated (agent-paper-cuts FR-003), with `?2`, `?5`, `?6`,
/// and `?7` the `after`, `previous_opened_at`, `before_previous_opened_at`,
/// and `previous` of [`Covers`]:
///
/// - A session's first checkpoint asks about the lines it covers.
/// - A next step set or confirmed since the previous checkpoint opened asks
///   about no line yet.
/// - The checkpoint after one that left the question out asks about every
///   line past both the step's mark and the last checkpoint that asked, so
///   no line is lost and none is asked about twice. A checkpoint leaves it
///   out for such a step, and where it says instead that a blocker
///   finished. That item can be settled with no change to the entry, unlike
///   the other kinds that come before the question.
/// - Any other checkpoint asks about the lines it covers.
///
/// When the checkpoint before the previous one is missing, the step counts
/// as set since it. The checkpoint a write opens takes that write's own
/// time, so a step of the same time was set before it.
const ASKS_AFTER_SQL: &str = "CASE
     WHEN ?5 IS NULL THEN ?2
     WHEN e.next_step_changed_at > ?5 THEN 9223372036854775807
     WHEN e.next_step_changed_at > COALESCE(?6, '')
          OR EXISTS (SELECT 1 FROM checkpoint_items bi
                      WHERE bi.entry_id = e.id AND bi.kind = 'blocker_finished'
                        AND bi.checkpoint_id = ?7)
     THEN MAX(COALESCE(e.next_step_log_mark, 0),
              COALESCE((SELECT MAX(ac.opened_log_mark) FROM checkpoint_items ai
                          JOIN checkpoints ac ON ac.id = ai.checkpoint_id
                         WHERE ai.entry_id = e.id AND ai.kind = 'entry_not_updated'
                           AND ac.session_id = ?1), 0))
     ELSE ?2 END";

/// The items a checkpoint of `session` raises, covering what `covers` says
/// (spec FR-034): one per live unfinished entry of the
/// session, of the first kind that applies; one per open fog item; one per
/// covered line that created no follow-up, didn't declare that it promises
/// nothing (agent-friction FR-018), and is tracked by no entry it names
/// (agent-paper-cuts FR-004); and the friction question. A
/// few grouped queries, so a session of a thousand entries and thousands of
/// lines stays within the CLI's speed targets (NFR-001).
fn compute(
    conn: &Connection,
    _workspace: &Workspace,
    session: &Session,
    covers: &Covers,
) -> Result<Vec<NewItem>> {
    let mut items = Vec::new();
    let sql = format!(
        "SELECT e.id, e.next_step IS NULL, st.check_within_secs, e.checked_at, {},
                (SELECT MAX(l.written_at) FROM log_line_entries le
                   JOIN log_lines l ON l.id = le.log_line_id
                  WHERE le.entry_id = e.id AND le.log_line_id > {ASKS_AFTER_SQL}
                    AND l.session_id = ?1),
                {}, e.revisit_at,
                (IFNULL(e.next_by, '') = 'human' AND st.needs_human = 0),
                {},
                {},
                (SELECT COUNT(*) FROM entry_checklist_items c
                  WHERE c.entry_id = e.id AND c.state = 'open'),
                e.wake_on_id IS NOT NULL, {}, {}, {}
           FROM entries e
           JOIN statuses st ON st.id = e.status_id
          WHERE e.session_id = ?1 AND e.deleted_at IS NULL AND st.status_group != 'done'
          ORDER BY e.number",
        *drift::COLUMNS,
        *STALE_RAISED_SQL,
        BLOCKER_FINISHED_UNRAISED_SQL,
        REVISIT_DUE_SQL,
        crate::park::WAKE_ENDED_AT_SQL,
        DEADLINE_NEAR_UNRAISED_SQL,
        DEADLINE_PASSED_UNRAISED_SQL
    );
    // The checkpoint's own time, which a replayed write takes from its
    // writer, and the latest deadline that is near then
    // (wake-triggers-deadlines FR-016).
    let now = clock::now();
    let near_until = crate::deadline::near_from(
        &now,
        crate::deadline::warning_secs(conn, session.workspace_id)?,
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let covered = params![
        session.id,
        covers.after,
        now,
        near_until,
        covers.previous_opened_at,
        covers.before_previous_opened_at,
        covers.previous
    ];
    let rows = stmt.query_map(covered, |row| {
        let deadline = if row.get(15)? {
            Some(ItemKind::DeadlineNear)
        } else if row.get(16)? {
            Some(ItemKind::DeadlinePassed)
        } else {
            None
        };
        Ok((
            row.get::<_, i64>(0)?,
            deadline,
            EntryFacts {
                no_next_step: row.get(1)?,
                rule: stored_rule(row.get(2)?),
                checked_at: row.get(3)?,
                drift: Drift::new(row.get(4)?, row.get(5)?),
                latest_covered_line: row.get(6)?,
                stale: row.get(7)?,
                park: ParkTimes {
                    revisit_at: row.get(8)?,
                    wake_on: row.get(13)?,
                    wake_ended_at: row.get(14)?,
                },
                human_step_misplaced: row.get(9)?,
                blocker_finished: row.get(10)?,
                revisit_due: row.get(11)?,
                open_checklist_items: row.get(12)?,
            },
        ))
    })?;
    for row in rows {
        let (entry, deadline, facts) = row?;
        if let Some(kind) = facts.kind() {
            items.push(NewItem {
                kind,
                entry: Some(entry),
                fog: None,
                log_line: None,
            });
        }
        if let Some(kind) = deadline {
            items.push(NewItem {
                kind,
                entry: Some(entry),
                fog: None,
                log_line: None,
            });
        }
        if facts.open_checklist_items > 0 {
            items.push(NewItem {
                kind: ItemKind::ChecklistOpen,
                entry: Some(entry),
                fog: None,
                log_line: None,
            });
        }
    }
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM fog_items WHERE session_id = ?1 AND resolution IS NULL ORDER BY number",
    )?;
    for fog in stmt.query_map([session.id], |row| row.get::<_, i64>(0))? {
        items.push(NewItem {
            kind: ItemKind::OpenFog,
            entry: None,
            fog: Some(fog?),
            log_line: None,
        });
    }
    // An unfinished entry whose next step was set or confirmed at or after a
    // line naming it tracks what the line says (agent-paper-cuts FR-004).
    // Rows are compared, not times, which can tie.
    let mut stmt = conn.prepare_cached(
        "SELECT l.id FROM log_lines l
          WHERE l.session_id = ?1 AND l.id > ?2 AND l.no_promise = 0
            AND NOT EXISTS (SELECT 1 FROM log_line_follow_ups f WHERE f.log_line_id = l.id)
            AND NOT EXISTS (SELECT 1 FROM log_line_entries le
                              JOIN entries e ON e.id = le.entry_id
                              JOIN statuses st ON st.id = e.status_id
                             WHERE le.log_line_id = l.id AND e.deleted_at IS NULL
                               AND st.status_group != 'done' AND e.next_step IS NOT NULL
                               AND e.next_step_log_mark >= l.id)
          ORDER BY l.id",
    )?;
    for line in stmt.query_map(params![session.id, covers.after], |row| {
        row.get::<_, i64>(0)
    })? {
        items.push(NewItem {
            kind: ItemKind::LogLine,
            entry: None,
            fog: None,
            log_line: Some(line?),
        });
    }
    items.push(NewItem {
        kind: ItemKind::Friction,
        entry: None,
        fog: None,
        log_line: None,
    });
    Ok(items)
}

/// SQL for whether a checkpoint asks if the entry `e`'s next step is still
/// right: the entry changed after the version that recorded the step being
/// set or confirmed (agent-paper-cuts FR-001). That version is the first
/// written at or after the step's time that isn't about the checklist or
/// the deadline alone, which none that sets or confirms a step is, so a tie
/// asks. A later version that only touched the entry or moved its deadline
/// doesn't count, and one that changed only its checklist counts only beside
/// a counted log line, since it also settles whether the entry was updated
/// after that line.
///
/// Whatever this raises, [`STALE_SQL`] holds for, so a confirmation always
/// has it to confirm.
static STALE_RAISED_SQL: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "EXISTS (SELECT 1 FROM entry_versions v
           WHERE e.next_step IS NOT NULL AND v.entry_id = e.id
             AND v.version > (SELECT MIN(r.version) FROM entry_versions r
                               WHERE r.entry_id = e.id
                                 AND r.written_at >= e.next_step_changed_at
                                 AND r.changed NOT IN ('[\"checklist\"]', '[\"deadline_at\"]'))
             AND v.changed NOT IN ('[\"touched\"]', '[\"deadline_at\"]')
             AND (v.changed != '[\"checklist\"]'
                  OR EXISTS (SELECT 1 FROM log_line_entries le WHERE {})))",
        drift::COUNTED
    )
});

/// SQL for whether the entry `e`'s next step has anything to confirm: it has
/// a next step, and a version was written or a counted log line names it
/// since the next step last changed or was confirmed. The version that
/// recorded the change or confirmation is written at or after it in the same
/// command, so a second version at or after it is one written since. It also
/// decides whether a pending `next_step_stale` item still holds. It stays
/// wider than [`STALE_RAISED_SQL`], as releases to 0.11.0 have it: a
/// confirmation has to clear drift, and an item one of them raised over a
/// log line has to settle here by the write that settles it there
/// (agent-paper-cuts FR-002).
static STALE_SQL: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "e.next_step IS NOT NULL AND (
             (SELECT COUNT(*) FROM entry_versions v
               WHERE v.entry_id = e.id AND v.written_at >= e.next_step_changed_at
                 AND v.changed NOT IN ('[\"checklist\"]', '[\"deadline_at\"]')) >= 2
             OR EXISTS (SELECT 1 FROM log_line_entries le WHERE {}))",
        drift::COUNTED
    )
});

/// Whether the next step of the entry at `row` is stale by [`STALE_SQL`]:
/// what `entry next --still-current` has to confirm, so with neither a
/// counted line nor a second version since the step last changed or was
/// confirmed it is a repeat (agent-friction FR-021).
pub(crate) fn next_step_stale(conn: &Connection, row: i64) -> Result<bool> {
    Ok(conn.query_row(
        &format!("SELECT {} FROM entries e WHERE e.id = ?1", *STALE_SQL),
        [row],
        |r| r.get(0),
    )?)
}

/// When the next step of the entry `e` last really changed: the time of its
/// latest version that changed `next_step` or `next_by`, or of the one that
/// created it. A confirmation (`entry next --still-current`) moves
/// `next_step_changed_at` without changing the step, so the blocker queries
/// can't compare with that column: a confirmation settles only `drifting`
/// and `next_step_stale` items (agent-friction FR-021, review round 2 of
/// #239). The `(entry_id, version)` index finds the newest first.
macro_rules! next_step_last_changed_at {
    () => {
        "(SELECT nv.written_at FROM entry_versions nv
           WHERE nv.entry_id = e.id
             AND (nv.changed LIKE '%\"next_step\"%' OR nv.changed LIKE '%\"next_by\"%'
                  OR nv.changed LIKE '%\"created\"%')
           ORDER BY nv.version DESC LIMIT 1)"
    };
}

/// Whether a blocker of the entry `e` finished or was deleted since `e`'s
/// next step last changed, or is `e`'s wake trigger and finished at all:
/// what keeps a `blocker_finished` item pending. A park replayed after
/// another machine finished its trigger is written after the finish, yet
/// still waits on it (wake-triggers-deadlines FR-034); the write that
/// settles the item clears the park.
const BLOCKER_FINISHED_SQL: &str = concat!(
    "EXISTS (SELECT 1 FROM links lk
         JOIN entries b ON b.id = lk.target_id
         JOIN statuses bs ON bs.id = b.status_id
        WHERE lk.entry_id = e.id AND lk.kind = 'blocked_by'
          AND (bs.status_group = 'done' OR b.deleted_at IS NOT NULL)
          AND (b.id IS e.wake_on_id OR ",
    blocker_finished_at!(),
    " > COALESCE(",
    next_step_last_changed_at!(),
    ", '')))"
);

/// [`BLOCKER_FINISHED_SQL`], with no `blocker_finished` item about the
/// entry yet in a checkpoint opened at or after the blocker finished: what
/// raises the item, once per blocker, even when an earlier kind took the
/// entry's slot at the first checkpoint after (retro-findings FR-038,
/// FR-107, FR-127).
const BLOCKER_FINISHED_UNRAISED_SQL: &str = concat!(
    "EXISTS (SELECT 1 FROM (SELECT ",
    blocker_finished_at!(),
    " AS finished_at, b.id IS e.wake_on_id AS is_trigger
           FROM links lk
           JOIN entries b ON b.id = lk.target_id
           JOIN statuses bs ON bs.id = b.status_id
          WHERE lk.entry_id = e.id AND lk.kind = 'blocked_by'
            AND (bs.status_group = 'done' OR b.deleted_at IS NOT NULL)) fb
        WHERE (fb.is_trigger OR fb.finished_at > COALESCE(",
    next_step_last_changed_at!(),
    ", ''))
          AND NOT EXISTS (SELECT 1 FROM checkpoint_items bi
                JOIN checkpoints bk ON bk.id = bi.checkpoint_id
               WHERE bi.entry_id = e.id AND bi.kind = 'blocker_finished'
                 AND bk.opened_at >= fb.finished_at))"
);

/// The blockers of the entry row `entry` that finished or were deleted since
/// its next step last changed, as an item's details: `{"blockers": [{entry,
/// title, finished_at}]}` (retro-findings FR-110).
fn finished_blockers(conn: &Connection, entry: i64) -> Result<String> {
    let mut stmt = conn.prepare_cached(concat!(
        "SELECT number, title, finished_at FROM (SELECT b.number, b.title, ",
        blocker_finished_at!(),
        " AS finished_at, ",
        next_step_last_changed_at!(),
        " AS changed_at,
                b.id IS e.wake_on_id AS is_trigger FROM links lk
           JOIN entries e ON e.id = lk.entry_id
           JOIN entries b ON b.id = lk.target_id
           JOIN statuses bs ON bs.id = b.status_id
          WHERE lk.entry_id = ?1 AND lk.kind = 'blocked_by'
            AND (bs.status_group = 'done' OR b.deleted_at IS NOT NULL))
          WHERE is_trigger OR finished_at > COALESCE(changed_at, '')
          ORDER BY finished_at"
    ))?;
    let blockers: Vec<serde_json::Value> = stmt
        .query_map([entry], |row| {
            Ok(json!({
                "entry": entry_id(row.get(0)?),
                "title": row.get::<_, String>(1)?,
                "finished_at": row.get::<_, String>(2)?,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({ "blockers": blockers }).to_string())
}

/// The text of a `blocker_finished` item: the entry's title and each
/// blocker that finished, with when (retro-findings FR-110).
fn blocker_finished_text(title: &str, details: Option<&str>) -> String {
    let blockers = details
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .and_then(|value| value.get("blockers").and_then(|b| b.as_array()).cloned())
        .unwrap_or_default();
    let named: Vec<String> = blockers
        .iter()
        .filter_map(|blocker| {
            Some(format!(
                "{} {} finished {}",
                blocker.get("entry")?.as_str()?,
                blocker.get("title")?.as_str()?,
                clock::age(blocker.get("finished_at")?.as_str()?)
            ))
        })
        .collect();
    if named.is_empty() {
        title.to_owned()
    } else {
        format!("{title} (its blocker {})", named.join("; "))
    }
}

/// Whether the entry `e`'s deadline is near at `?3`, the checkpoint's time:
/// after it and no later than `?4`, the deadline warning after it, with no
/// `deadline_near` item about the entry raised yet for this deadline
/// (wake-triggers-deadlines FR-016).
const DEADLINE_NEAR_UNRAISED_SQL: &str =
    "(e.deadline_at IS NOT NULL AND e.deadline_at > ?3 AND e.deadline_at <= ?4
      AND NOT EXISTS (SELECT 1 FROM checkpoint_items di
           WHERE di.entry_id = e.id AND di.kind = 'deadline_near'
             AND json_extract(di.details, '$.deadline_at') = e.deadline_at))";

/// Whether the entry `e`'s deadline has passed at `?3`, with no
/// `deadline_passed` item about the entry raised yet for this deadline.
const DEADLINE_PASSED_UNRAISED_SQL: &str = "(e.deadline_at IS NOT NULL AND e.deadline_at <= ?3
      AND NOT EXISTS (SELECT 1 FROM checkpoint_items di
           WHERE di.entry_id = e.id AND di.kind = 'deadline_passed'
             AND json_extract(di.details, '$.deadline_at') = e.deadline_at))";

/// The deadline of the entry row `entry`, as a deadline item's details:
/// `{"deadline_at": …}`, what makes the item once per deadline and keeps it
/// pending until the deadline changes.
fn deadline_details(conn: &Connection, entry: i64) -> Result<String> {
    let at: Option<String> = conn.query_row(
        "SELECT deadline_at FROM entries WHERE id = ?1",
        [entry],
        |row| row.get(0),
    )?;
    Ok(json!({ "deadline_at": at }).to_string())
}

/// The text of a deadline item: the entry's title and its deadline, with
/// how far it is from now (FR-016, FR-018).
fn deadline_text(title: &str, details: Option<&str>) -> String {
    let at = details
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .and_then(|value| value.get("deadline_at")?.as_str().map(str::to_owned));
    match at {
        Some(at) => format!(
            "{title} (deadline {at}, {})",
            crate::deadline::relative(&at, &clock::now())
        ),
        None => title.to_owned(),
    }
}

/// Whether the entry `e`'s revisit time has passed with no earlier
/// `revisit_due` item raised for it since that time, and its wake trigger,
/// if any, didn't finish first: then the trigger ended the park, and
/// `blocker_finished` says so (wake-triggers-deadlines FR-009).
const REVISIT_DUE_SQL: &str = concat!(
    "(e.revisit_at IS NOT NULL
          AND e.revisit_at <= strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
          AND IFNULL(",
    wake_ended_at!(),
    ", e.revisit_at) >= e.revisit_at
          AND NOT EXISTS (SELECT 1 FROM checkpoint_items ri
                JOIN checkpoints rk ON rk.id = ri.checkpoint_id
               WHERE ri.entry_id = e.id AND ri.kind = 'revisit_due'
                 AND rk.opened_at >= e.revisit_at))"
);

/// What decides the kind of an entry's item.
struct EntryFacts {
    no_next_step: bool,
    rule: Option<StalenessRule>,
    checked_at: String,
    drift: Drift,
    latest_covered_line: Option<String>,
    stale: bool,
    /// What decides whether the entry is parked (retro-findings FR-034,
    /// wake-triggers-deadlines FR-010).
    park: ParkTimes,
    human_step_misplaced: bool,
    blocker_finished: bool,
    revisit_due: bool,
    open_checklist_items: i64,
}

impl EntryFacts {
    /// The first kind in FR-034's order that applies, or `None`.
    fn kind(&self) -> Option<ItemKind> {
        let parked = self.park.is_parked();
        let since = self.park.counts_from(&self.checked_at);
        let overdue = !parked
            && self.rule.is_some_and(|rule| {
                clock::seconds_since(&since).is_some_and(|age| age > rule.secs())
            });
        if overdue {
            Some(ItemKind::Overdue)
        } else if self.drift.is_drifting() {
            Some(ItemKind::Drifting)
        } else if self.no_next_step {
            Some(ItemKind::NextStepMissing)
        } else if self.human_step_misplaced {
            Some(ItemKind::HumanStepMisplaced)
        } else if self.blocker_finished {
            Some(ItemKind::BlockerFinished)
        } else if self.revisit_due {
            Some(ItemKind::RevisitDue)
        } else if self
            .latest_covered_line
            .as_deref()
            .is_some_and(|line| self.checked_at.as_str() <= line)
        {
            Some(ItemKind::EntryNotUpdated)
        } else if self.stale && !parked {
            Some(ItemKind::NextStepStale)
        } else {
            None
        }
    }
}

/// The session's open checkpoint, the latest one while any of its items is
/// pending.
pub fn open_checkpoint(conn: &Connection, session: &Session) -> Result<Option<Checkpoint>> {
    let row: Option<i64> = conn
        .query_row(
            "SELECT id FROM checkpoints WHERE session_id = ?1 AND settled_at IS NULL
              ORDER BY number DESC LIMIT 1",
            [session.id],
            |row| row.get(0),
        )
        .optional()?;
    row.map(|row| load(conn, row)).transpose()
}

/// The session's checkpoint `c<number>`, refused with `INVALID_INPUT` when it
/// has none by that number, or it was removed.
pub fn get(conn: &Connection, session: &Session, number: i64) -> Result<Checkpoint> {
    let row: Option<i64> = conn
        .query_row(
            "SELECT id FROM checkpoints WHERE session_id = ?1 AND number = ?2",
            params![session.id, number],
            |row| row.get(0),
        )
        .optional()?;
    let Some(row) = row else {
        let has_none = if number <= latest_number(conn, session)? {
            format!(
                "c{number} was removed from the session '{}': a settled checkpoint goes after {} days, once a retro has followed it",
                session.name,
                crate::removal::LOG_AFTER_DAYS
            )
        } else {
            format!("the session '{}' has no checkpoint c{number}", session.name)
        };
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{has_none}; list its checkpoints with {}",
                advised_span("orcnotes checkpoint list --session {}", &[&session.name])
            ),
        ));
    };
    load(conn, row)
}

/// The number of the session's latest checkpoint, which is never removed, or
/// 0 when it has none.
fn latest_number(conn: &Connection, session: &Session) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT IFNULL(MAX(number), 0) FROM checkpoints WHERE session_id = ?1",
        [session.id],
        |row| row.get(0),
    )?)
}

/// How many of the session's checkpoints were removed (prune-old-work
/// FR-014): the numbers up to its latest that none has.
pub fn removed_count(conn: &Connection, session: &Session) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT IFNULL(MAX(number), 0) - COUNT(*) FROM checkpoints WHERE session_id = ?1",
        [session.id],
        |row| row.get(0),
    )?)
}

/// The session's checkpoints, oldest first.
pub fn list(conn: &Connection, session: &Session) -> Result<Vec<CheckpointSummary>> {
    summaries(conn, "c.session_id = ?1", params![session.id])
}

const SUMMARY_SELECT: &str = "SELECT c.number, s.name, c.opened_at, c.opened_by, c.settled_at,
        (SELECT COUNT(*) FROM checkpoint_items i WHERE i.checkpoint_id = c.id),
        (SELECT COUNT(*) FROM checkpoint_items i
          WHERE i.checkpoint_id = c.id AND i.outcome IS NULL),
        c.opened_write_count,
        NOT EXISTS (SELECT 1 FROM checkpoint_items i
                     WHERE i.checkpoint_id = c.id AND i.kind = 'friction')
   FROM checkpoints c JOIN sessions s ON s.id = c.session_id";

/// The checkpoints `filter` selects, in the order they opened.
fn summaries(
    conn: &Connection,
    filter: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<CheckpointSummary>> {
    let mut stmt = conn.prepare(&format!("{SUMMARY_SELECT} WHERE {filter} ORDER BY c.id"))?;
    let rows = stmt.query_map(params, |row| {
        Ok(CheckpointSummary {
            id: format!("c{}", row.get::<_, i64>(0)?),
            session: row.get(1)?,
            opened_at: row.get(2)?,
            opened_reason: OpenedBy::parse(&row.get::<_, String>(3)?),
            settled_at: row.get(4)?,
            items: row.get(5)?,
            pending: row.get(6)?,
            opened_write_count: row.get(7)?,
            items_removed: row.get(8)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A settled item as `changes` lists it, with its checkpoint's session.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SettledItem {
    pub session: String,
    #[serde(flatten)]
    pub item: Item,
}

/// The checkpoints opened and the items settled after a point (spec
/// FR-030).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CheckpointChanges {
    pub opened: Vec<CheckpointSummary>,
    pub settled: Vec<SettledItem>,
}

impl CheckpointChanges {
    pub fn is_empty(&self) -> bool {
        self.opened.is_empty() && self.settled.is_empty()
    }

    /// When the first of its checkpoints and items to be settled was.
    pub fn oldest_settled(&self) -> Option<&str> {
        let opened = self.opened.iter().map(|opened| &opened.settled_at);
        let settled = self.settled.iter().map(|settled| &settled.item.settled_at);
        opened.chain(settled).flatten().map(String::as_str).min()
    }
}

/// The checkpoints the workspace's live sessions, or the session
/// `session_row`, opened after the stored time `after`, and the items
/// settled after it, in the order they were settled, each by the time this
/// machine received it.
pub fn changes_since(
    conn: &Connection,
    workspace: &Workspace,
    after: &str,
    session_row: Option<i64>,
) -> Result<CheckpointChanges> {
    let opened = summaries(
        conn,
        "s.workspace_id = ?1 AND s.deleted_at IS NULL
         AND COALESCE(c.applied_at, c.opened_at) > ?2
         AND (?3 IS NULL OR c.session_id = ?3)",
        params![workspace.id, after, session_row],
    )?;
    // Each item this machine received the settling of after `after`, by
    // its ID, with the checkpoints that hold them.
    let received: Vec<(i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT c.id, 'c' || c.number || '.' || i.number FROM checkpoints c
               JOIN sessions s ON s.id = c.session_id
               JOIN checkpoint_items i ON i.checkpoint_id = c.id
              WHERE s.workspace_id = ?1 AND s.deleted_at IS NULL
                AND COALESCE(i.settled_applied_at, i.settled_at) > ?2
                AND (?3 IS NULL OR c.session_id = ?3)
              ORDER BY c.id",
        )?;
        stmt.query_map(params![workspace.id, after, session_row], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    let mut rows: Vec<i64> = received.iter().map(|(row, _)| *row).collect();
    rows.dedup();
    let mut settled = Vec::new();
    for row in rows {
        let checkpoint = load(conn, row)?;
        settled.extend(
            checkpoint
                .items
                .into_iter()
                .filter(|item| {
                    received
                        .iter()
                        .any(|(checkpoint, id)| *checkpoint == row && *id == item.id)
                })
                .map(|item| SettledItem {
                    session: checkpoint.session.clone(),
                    item,
                }),
        );
    }
    settled.sort_by(|a, b| a.item.settled_at.cmp(&b.item.settled_at));
    Ok(CheckpointChanges { opened, settled })
}

/// A session's checkpoints as the desktop app reads them: the open one, if
/// any, with its items, and every checkpoint, oldest first (ADR 0010). The
/// field names are the CLI's: `checkpoint show` and `session resume` call
/// the open checkpoint `checkpoint`, and `checkpoint list` lists
/// `checkpoints` (spec FR-049).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionCheckpoints {
    /// The open checkpoint, the latest one while any of its items is
    /// pending; `None` when every checkpoint is settled.
    pub checkpoint: Option<Checkpoint>,
    /// Every checkpoint of the session, the open one included, oldest
    /// first.
    pub checkpoints: Vec<CheckpointSummary>,
}

/// The session's open checkpoint and its checkpoints (spec FR-048).
pub fn for_session(conn: &Connection, session: &Session) -> Result<SessionCheckpoints> {
    Ok(SessionCheckpoints {
        checkpoint: open_checkpoint(conn, session)?,
        checkpoints: list(conn, session)?,
    })
}

/// Loads the checkpoint of row `row` with its items.
fn load(conn: &Connection, row: i64) -> Result<Checkpoint> {
    let (number, session, opened_at, opened_by, settled_at, opened_write_count): (
        i64,
        String,
        String,
        String,
        Option<String>,
        i64,
    ) = conn.query_row(
        "SELECT c.number, s.name, c.opened_at, c.opened_by, c.settled_at, c.opened_write_count
           FROM checkpoints c JOIN sessions s ON s.id = c.session_id WHERE c.id = ?1",
        [row],
        |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        },
    )?;
    let mut stmt = conn.prepare_cached(
        "SELECT i.number, i.kind, e.number, e.title, f.number, f.title, l.text, i.outcome,
                i.note, i.details, i.settled_at, ve.number, v.version, fe_f.number, fe.kind,
                i.entry_id
           FROM checkpoint_items i
           LEFT JOIN entries e ON e.id = i.entry_id
           LEFT JOIN fog_items f ON f.id = i.fog_id
           LEFT JOIN log_lines l ON l.id = i.log_line_id
           LEFT JOIN entry_versions v ON v.id = i.settled_version_id
           LEFT JOIN entries ve ON ve.id = v.entry_id
           LEFT JOIN fog_events fe ON fe.id = i.settled_fog_event_id
           LEFT JOIN fog_items fe_f ON fe_f.id = fe.fog_id
          WHERE i.checkpoint_id = ?1 ORDER BY i.number",
    )?;
    let items = stmt.query_map([row], |r| {
        let item_number: i64 = r.get(0)?;
        let kind: String = r.get(1)?;
        let kind = ItemKind::parse(&kind).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                1,
                rusqlite::types::Type::Text,
                format!("unknown checkpoint item kind {kind}").into(),
            )
        })?;
        let outcome: Option<String> = r.get(7)?;
        let details: Option<String> = r.get(9)?;
        let entry = r.get::<_, Option<i64>>(2)?.map(entry_id);
        let fog = r
            .get::<_, Option<i64>>(4)?
            .map(|number| format!("f{number}"));
        let settled_by = match (
            r.get::<_, Option<i64>>(11)?,
            r.get::<_, Option<i64>>(12)?,
            r.get::<_, Option<i64>>(13)?,
            r.get::<_, Option<String>>(14)?,
        ) {
            (Some(entry), Some(version), _, _) => {
                Some(json!({"entry": entry_id(entry), "version": version}))
            }
            (_, _, Some(fog), Some(event)) => {
                Some(json!({"fog": format!("f{fog}"), "event": event}))
            }
            // Only an outcome that brings its own details reports them as
            // what settled the item; otherwise they are the bookkeeping it
            // was raised with (retro-findings FR-128).
            _ if !matches!(
                outcome.as_deref(),
                Some(o) if o == Outcome::FollowUp.as_str() || o == Outcome::Recorded.as_str()
            ) =>
            {
                None
            }
            _ => details
                .as_deref()
                .and_then(|text| serde_json::from_str(text).ok()),
        };
        let text = match kind {
            ItemKind::OpenFog => r.get::<_, Option<String>>(5)?,
            ItemKind::LogLine => r.get::<_, Option<String>>(6)?,
            ItemKind::Friction => Some(FRICTION_QUESTION.to_owned()),
            ItemKind::BlockerFinished => r
                .get::<_, Option<String>>(3)?
                .map(|title| blocker_finished_text(&title, details.as_deref())),
            ItemKind::DeadlineNear | ItemKind::DeadlinePassed => r
                .get::<_, Option<String>>(3)?
                .map(|title| deadline_text(&title, details.as_deref())),
            _ => r.get::<_, Option<String>>(3)?,
        }
        .unwrap_or_default();
        let subject = entry.or(fog);
        let id = format!("c{number}.{item_number}");
        let state = if outcome.is_some() {
            ItemState::Settled
        } else {
            ItemState::Pending
        };
        let (settle, alternatives) = match state {
            ItemState::Pending => {
                let needs_next_step = match (kind, r.get::<_, Option<i64>>(15)?) {
                    (ItemKind::Overdue, Some(entry)) => needs_next_step(conn, entry)?,
                    _ => false,
                };
                let ways = Ways::of(kind, &id, subject.as_deref(), &session, needs_next_step);
                (Some(ways.settle), ways.alternatives)
            }
            ItemState::Settled => (None, Vec::new()),
        };
        Ok(Item {
            id,
            kind,
            subject,
            text,
            state,
            outcome: outcome.and_then(|text| text.parse().ok()),
            note: r.get(8)?,
            settled_by,
            settled_at: r.get(10)?,
            settle,
            alternatives,
            outcomes: kind.outcomes(),
        })
    })?;
    let items = items.collect::<rusqlite::Result<Vec<Item>>>()?;
    Ok(Checkpoint {
        items_removed: !items.iter().any(|item| item.kind == ItemKind::Friction),
        row,
        id: format!("c{number}"),
        session,
        opened_at,
        opened_reason: OpenedBy::parse(&opened_by),
        settled_at,
        items,
        opened_write_count,
    })
}

/// Whether the entry of row `entry` needs a new next step before any other
/// write on it: it has none, or it drifts, so `entry touch` and the other
/// writes that don't set one are refused (spec FR-012, FR-015).
fn needs_next_step(conn: &Connection, entry: i64) -> rusqlite::Result<bool> {
    let sql = format!(
        "SELECT e.next_step IS NULL, {} FROM entries e JOIN statuses st ON st.id = e.status_id
          WHERE e.id = ?1",
        *drift::COLUMNS
    );
    conn.prepare_cached(&sql)?.query_row([entry], |row| {
        Ok(row.get::<_, bool>(0)? || Drift::new(row.get(1)?, row.get(2)?).is_drifting())
    })
}

/// Every way to settle a pending item, each one command: the first is the
/// action the item asks for, where it asks for one, and the rest are the
/// other ways, such as the outcome that says no action was needed (spec
/// FR-035).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ways {
    pub settle: String,
    pub alternatives: Vec<String>,
}

impl Ways {
    /// The ways to settle the item `id` of `kind`, about `subject`, in
    /// `session`. An `overdue`, `drifting`, or `next_step_missing` item takes
    /// no outcome: the write that clears it, or finishing its entry, settles
    /// it. An `overdue` item about an entry that `needs_next_step` (it has
    /// none, or drifts, so `entry touch` is refused) is settled first by
    /// `entry next`, which also restarts its clock.
    pub fn of(
        kind: ItemKind,
        id: &str,
        subject: Option<&str>,
        session: &str,
        needs_next_step: bool,
    ) -> Ways {
        let subject = subject.unwrap_or("<entry>");
        let outcome = |outcome: &str| {
            advised(
                "orcnotes checkpoint settle {} --outcome {+} --session {}",
                &[&id, &outcome, &session],
            )
        };
        let finish = advised(
            "orcnotes entry status {+} <done-status> --session {}",
            &[&subject, &session],
        );
        let park = advised(
            "orcnotes entry touch {+} --note <text> --revisit <when> --session {}",
            &[&subject, &session],
        );
        let move_deadline = advised(
            "orcnotes entry deadline set {+} <when> --reason <text> --session {}",
            &[&subject, &session],
        );
        let clear_deadline = advised(
            "orcnotes entry deadline clear {+} --reason <text> --session {}",
            &[&subject, &session],
        );
        let (settle, alternatives) = match kind {
            ItemKind::Overdue if needs_next_step => (
                next_step::next_command(subject, session),
                vec![
                    finish,
                    advised(
                        "orcnotes entry next {+} --next-step <text> --next-by <owner> --revisit <when> --reason <text> --session {}",
                        &[&subject, &session],
                    ),
                ],
            ),
            ItemKind::Overdue => (
                advised(
                    "orcnotes entry touch {+} --note <text> --session {}",
                    &[&subject, &session],
                ),
                vec![finish, park.clone()],
            ),
            ItemKind::Drifting => (
                next_step::next_command(subject, session),
                vec![finish, next_step::still_current_command(subject, session)],
            ),
            ItemKind::NextStepMissing => (next_step::next_command(subject, session), vec![finish]),
            ItemKind::EntryNotUpdated => (
                advised(
                    "orcnotes entry edit {+} --append <text> --session {}",
                    &[&subject, &session],
                ),
                vec![outcome("no-update-needed --note <text>")],
            ),
            ItemKind::NextStepStale => (
                next_step::next_command(subject, session),
                vec![
                    next_step::still_current_command(subject, session),
                    park.clone(),
                ],
            ),
            ItemKind::HumanStepMisplaced => (
                advised(
                    "orcnotes entry next {+} --next-step <text> --next-by agent --session {}",
                    &[&subject, &session],
                ),
                vec![
                    advised(
                        "orcnotes entry status {+} <status> --human-note-file <path> --next-step <text> --next-by human --session {}",
                        &[&subject, &session],
                    ),
                    finish,
                ],
            ),
            ItemKind::BlockerFinished => (
                next_step::next_command(subject, session),
                vec![outcome("still-current --note <text>"), finish],
            ),
            ItemKind::RevisitDue => (
                next_step::next_command(subject, session),
                vec![
                    advised(
                        "orcnotes entry touch {+} --note <text> --revisit <when> --session {}",
                        &[&subject, &session],
                    ),
                    finish,
                ],
            ),
            ItemKind::ChecklistOpen => (
                advised(
                    "orcnotes entry checklist tick {+} <n> --evidence <text> --session {}",
                    &[&subject, &session],
                ),
                vec![
                    advised(
                        "orcnotes entry checklist waive {+} <n>... --reason <text> --session {}",
                        &[&subject, &session],
                    ),
                    outcome("still-open --note <text>"),
                ],
            ),
            ItemKind::DeadlineNear => (
                outcome("on-track --note <text>"),
                vec![move_deadline, clear_deadline, finish],
            ),
            ItemKind::DeadlinePassed => (
                move_deadline,
                vec![
                    outcome("still-needed --note <text>"),
                    clear_deadline,
                    finish,
                ],
            ),
            ItemKind::OpenFog => (
                advised(
                    "orcnotes fog promote {+} --workflow <workflow> --status <status> {+} --session {}",
                    &[&subject, &next_step::FLAGS, &session],
                ),
                vec![
                    advised(
                        "orcnotes fog dismiss {+} --reason <text> --session {}",
                        &[&subject, &session],
                    ),
                    outcome("still-open --note <text>"),
                ],
            ),
            ItemKind::LogLine => (
                outcome(
                    "follow-up --follow-up <title> --follow-up-next <text> --follow-up-by <owner> --follow-up-workflow <workflow> --follow-up-status <status>",
                ),
                vec![outcome("no-promise")],
            ),
            ItemKind::Friction => (
                outcome("none"),
                vec![
                    outcome("recorded --friction-kind <kind> --friction-key <key>"),
                    outcome("recorded"),
                ],
            ),
        };
        Ways {
            settle,
            alternatives,
        }
    }
}

/// Every way to settle a pending item, as prose with each command in
/// backticks, the action first, and that it takes no outcome when its kind
/// takes none: what `Checkpoint c<N> due:`, `checkpoint show`, and `session
/// resume` print.
pub fn ways_text(kind: ItemKind, settle: &str, alternatives: &[String], session: &str) -> String {
    let alternative = |index: usize| {
        let way = alternatives.get(index).map(String::as_str);
        code_span(way.unwrap_or_default())
    };
    let first = code_span(settle);
    let ways = match kind {
        ItemKind::Overdue if settle.starts_with("orcnotes entry next ") => format!(
            "give it a next step, which also restarts its clock, with {first}, finish it, {}, or, if you are waiting on something, give it a next step and park it until you can act, {}; any of them settles it",
            alternative(0),
            alternative(1)
        ),
        ItemKind::Overdue => format!(
            "touch it with a note on where it stands, {first}, finish it, {}, or, if you are waiting on something, park it until you can act, {}; any of them settles it",
            alternative(0),
            alternative(1)
        ),
        ItemKind::Drifting => format!(
            "give it a next step with {first}, finish it, {}, or, if its next step and owner are still right, confirm them with {}, which restarts its count; any of them settles it",
            alternative(0),
            alternative(1)
        ),
        ItemKind::NextStepMissing => format!(
            "give it a next step with {first}, or finish it, {}, which also settles it",
            alternative(0)
        ),
        ItemKind::EntryNotUpdated => format!(
            "update the entry with any entry-level change, such as {first}, which settles it, or, if it needs no update, {}",
            alternative(0)
        ),
        ItemKind::NextStepStale => format!(
            "give it a new next step with {first}, or, if its next step and owner are still right, confirm them with {}, or, if you are waiting on something, park it until you can act, {}; any of them settles it",
            alternative(0),
            alternative(1)
        ),
        ItemKind::HumanStepMisplaced => format!(
            "its next step is the human's but its status doesn't need the human: give the step to the agent with {first}, or move it to a status that needs the human with {}, or finish it, {}; any of them settles it",
            alternative(0),
            alternative(1)
        ),
        ItemKind::BlockerFinished => format!(
            "an entry it was blocked by has finished: give it a new next step with {first}, which settles it, or, if another blocker still holds it, {}",
            alternative(0)
        ),
        ItemKind::RevisitDue => format!(
            "its revisit time has passed: decide what comes next with {first}, park it again with {}, or finish it, {}; any of them settles it",
            alternative(0),
            alternative(1)
        ),
        ItemKind::ChecklistOpen => format!(
            "its checklist has open items: tick each with what you ran or saw, {first}, or waive it, {}; once none is open it settles, or, if they stay open for now, {}",
            alternative(0),
            alternative(1)
        ),
        ItemKind::DeadlineNear => format!(
            "its deadline is near: if it will be met, {first}, or move the deadline with {}, clear it with {}, or finish the entry, {}, any of which settles it",
            alternative(0),
            alternative(1),
            alternative(2)
        ),
        ItemKind::DeadlinePassed => format!(
            "its deadline has passed: move it with {first}, which settles it, or, if the entry is still needed, say what happens now with {}, or clear the deadline, {}, or finish the entry, {}",
            alternative(0),
            alternative(1),
            alternative(2)
        ),
        ItemKind::OpenFog => format!(
            "promote it with {first} or dismiss it with {}, either of which settles it, or, if it stays open, {}",
            alternative(0),
            alternative(1)
        ),
        ItemKind::LogLine => format!(
            "create the follow-up it promised with {first}, or, if the line promised nothing, {}",
            alternative(0)
        ),
        ItemKind::Friction => format!(
            "if there was no friction since the last check, {first}, or else record each and settle it in one command, {}, giving --friction-kind and --friction-key once for each, or record each with {} and then run {}",
            alternative(0),
            advised_span(
                "orcnotes friction add <kind> --key <key> --session {}",
                &[&session]
            ),
            alternative(1)
        ),
    };
    if kind.outcomes().is_empty() {
        format!("{ways}; it {TAKES_NO_OUTCOME}")
    } else {
        ways
    }
}

/// Refuses what `acting` tries (`what`: `write again` or `close`) with
/// `CHECKPOINT_PENDING` while a checkpoint of it has pending items, listing
/// each with the command that settles it, unless `subject` is the entry or
/// fog item of a pending item, so the write that resolves it can run (spec
/// FR-037, FR-040; check 5 of ADR 0006). Called inside the write's
/// transaction before its work.
pub(crate) fn ensure_none_pending(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    subject: Option<Subject<'_>>,
    what: &str,
    retry: Retry<'_>,
) -> Result<()> {
    // Judged once, by the machine that wrote: a replay never refuses over it
    // (sync-service FR-019).
    if crate::sync::scope::replaying() {
        return Ok(());
    }
    let Some(open) = open_checkpoint(conn, acting)? else {
        return Ok(());
    };
    if let Some(subject) = subject
        && subject_is_pending(conn, workspace, &open, subject)?
    {
        return Ok(());
    }
    Err(pending_error(acting, &open, what, retry))
}

/// Whether a pending item of `open` is about `subject`.
fn subject_is_pending(
    conn: &Connection,
    workspace: &Workspace,
    open: &Checkpoint,
    subject: Subject<'_>,
) -> Result<bool> {
    let (sql, number) = match subject {
        Subject::Entry(id) => (
            "SELECT EXISTS (SELECT 1 FROM checkpoint_items i JOIN entries e ON e.id = i.entry_id
                             WHERE i.checkpoint_id = ?1 AND i.outcome IS NULL
                               AND e.workspace_id = ?2 AND e.number = ?3)",
            crate::entry::parse_id(id),
        ),
        Subject::Fog(id) => (
            "SELECT EXISTS (SELECT 1 FROM checkpoint_items i JOIN fog_items f ON f.id = i.fog_id
                             WHERE i.checkpoint_id = ?1 AND i.outcome IS NULL
                               AND f.workspace_id = ?2 AND f.number = ?3)",
            crate::fog::parse_id(id),
        ),
    };
    let Ok(number) = number else {
        return Ok(false);
    };
    Ok(
        conn.query_row(sql, params![open.row, workspace.id, number], |row| {
            row.get(0)
        })?,
    )
}

/// Which session writes an open checkpoint still lets through (spec FR-037,
/// FR-043, AC-034): each command whose subject can be a pending item's, so
/// the write that resolves the item can run, a write that resolves an
/// overdue entry of the session, which may have gone overdue after the
/// checkpoint opened and so have no item, and the commands that record or
/// settle what the checkpoint asks about, and a `log add` that declares its
/// promise, which the next checkpoint covers (agent-friction FR-019). A
/// `log add` that declares nothing, and `fog add`, resolve no item, so they
/// stay held even when they name a pending item's entry.
pub const GOES_THROUGH: &str = "Still going through: an `entry` command on the entry a pending item is about, `entry delete` of it alone included, a `fog` command on the fog item a pending item is about, `entry status`, `entry workflow`, `entry move`, `entry touch`, `entry next`, or `entry edit` with a next step on an overdue entry of the session, `entry next` with a new next step or with `--still-current` on any entry of the session, a `log add` that declares its promise, with `--no-promise` or a `--follow-up`, `entry keep-finished`, `friction add`, and the settle commands; a `log add` that declares nothing and `fog add` stay held, even with --entry";

/// The `CHECKPOINT_PENDING` refusal of what `acting` tried (`write again`,
/// `close`, or `open another checkpoint`) while `open` has pending items: a
/// short header with the count and a pointer to `checkpoint show`, which
/// gives every way, then one line per item with its first way to settle it
/// (see [`pending_line`]), then what to do once they are settled and which
/// writes still go through. Its details give each item's first way as
/// `settle` and the rest as `alternatives` (spec FR-037).
pub(crate) fn pending_error(
    acting: &Session,
    open: &Checkpoint,
    what: &str,
    retry: Retry<'_>,
) -> Error {
    let name = &acting.name;
    let pending: Vec<&Item> = open.pending().collect();
    let count = match pending.len() {
        1 => "1 pending item".to_owned(),
        n => format!("{n} pending items"),
    };
    let lines: Vec<String> = pending
        .iter()
        .map(|item| format!("  {}", pending_line(item, name)))
        .collect();
    let items: Vec<Value> = pending
        .iter()
        .map(|item| {
            json!({
                "id": item.id,
                "kind": item.kind,
                "subject": item.subject,
                "text": item.text,
                "settle": item.settle,
                "alternatives": item.alternatives,
                "outcomes": item.outcomes,
            })
        })
        .collect();
    Error::new(
        ErrorCode::CheckpointPending,
        format!(
            "the session '{name}' has the checkpoint {} open with {count}, so it can't {what} until each is settled{}; each item's first way to settle it follows, and every way to settle each is in {}:\n{}\n{}. {GOES_THROUGH}.",
            open.id,
            retry.first(name),
            advised_span("orcnotes checkpoint show --session {}", &[&name]),
            lines.join("\n"),
            capitalized(&retry.then(name)),
        ),
    )
    .with_details(json!({
        "session": acting.name,
        "checkpoint": open.id,
        "items": items,
    }))
    .with_hold(
        format!(
            "checkpoint:{}:{}",
            open.id,
            pending
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>()
                .join(",")
        ),
        format!(
            "Refused: checkpoint {} still holds this session's writes ({count}). See {}.",
            open.id,
            advised_span("orcnotes checkpoint show --session {}", &[&name]),
        ),
    )
}

/// One pending item as a refusal lists it: `<id> [<kind>] <subject> <text>:
/// `<first way>``, the text cut to its first line and at most
/// [`LINE_TEXT`] characters. The friction item also gives `recorded`, with
/// the friction in the same command or after recording each (spec FR-005),
/// and an item whose kind takes no outcome says so.
pub fn pending_line(item: &Item, session: &str) -> String {
    let subject = item
        .subject
        .as_deref()
        .map(|subject| format!("{subject} "))
        .unwrap_or_default();
    let first = item.text.lines().next().unwrap_or_default();
    let text = match first.char_indices().nth(LINE_TEXT) {
        Some((at, _)) => format!("{}…", &first[..at]),
        None => first.to_owned(),
    };
    let settle = code_span(item.settle.as_deref().unwrap_or_default());
    let rest = match (item.kind, item.alternatives.as_slice()) {
        (ItemKind::Friction, [one, recorded, ..]) => format!(
            ", or record each friction and settle it in one command, {}, or record each with {} and then {}",
            code_span(one),
            advised_span(
                "orcnotes friction add <kind> --key <key> --session {}",
                &[&session]
            ),
            code_span(recorded)
        ),
        _ if item.outcomes.is_empty() => format!(" ({TAKES_NO_OUTCOME})"),
        _ => String::new(),
    };
    format!(
        "{} [{}] {subject}{text}: {settle}{rest}",
        item.id, item.kind
    )
}

/// What the text says of an item whose kind takes no outcome
/// (agent-paper-cuts FR-007).
const TAKES_NO_OUTCOME: &str = "takes no --outcome";

/// How many characters of an item's text [`pending_line`] keeps.
const LINE_TEXT: usize = 60;

/// `text` with its first letter in upper case.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The highest row of the tables a write that resolves items or opens a
/// checkpoint adds to, read before the write's work, so the rows above it
/// are the ones it added: the command's transaction holds the database's
/// write lock.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WriteMarks {
    version: i64,
    fog_event: i64,
    log_line: i64,
    friction: i64,
}

impl WriteMarks {
    pub(crate) fn read(conn: &Connection) -> Result<WriteMarks> {
        Ok(conn.query_row(
            "SELECT (SELECT COALESCE(MAX(id), 0) FROM entry_versions),
                    (SELECT COALESCE(MAX(id), 0) FROM fog_events),
                    (SELECT COALESCE(MAX(id), 0) FROM log_lines),
                    (SELECT COALESCE(MAX(id), 0) FROM friction_occurrences)",
            [],
            |row| {
                Ok(WriteMarks {
                    version: row.get(0)?,
                    fog_event: row.get(1)?,
                    log_line: row.get(2)?,
                    friction: row.get(3)?,
                })
            },
        )?)
    }
}

/// The key, in a pending `friction` item's details, of the highest friction
/// occurrence row before the write that opened its checkpoint.
const OCCURRENCE_MARK: &str = "occurrence_mark";

/// `details`, a checkpoint item's as the machine that wrote it stored them,
/// with a `friction` item's occurrence mark set to `mark`. The mark is a row
/// ID, which only the database that numbered the row can compare, so one
/// that arrives from another machine takes the receiving database's own.
pub fn with_occurrence_mark(details: Option<&str>, mark: Option<i64>) -> Option<String> {
    let text = details?;
    let Ok(Value::Object(mut stored)) = serde_json::from_str::<Value>(text) else {
        return Some(text.to_owned());
    };
    if !stored.contains_key(OCCURRENCE_MARK) {
        return Some(text.to_owned());
    }
    match mark {
        Some(mark) => stored.insert(OCCURRENCE_MARK.to_owned(), json!(mark)),
        None => stored.remove(OCCURRENCE_MARK),
    };
    Some(Value::Object(stored).to_string())
}

/// The `FROM` clause of the pending items of every open checkpoint, `i` of
/// checkpoint `c`, that starts from the sessions, never from the items: a
/// session has at most one open checkpoint, its latest, so each is one
/// lookup in `checkpoints_session_number`, and the settled history, which
/// grows with every checkpoint, is never scanned. `CROSS JOIN` keeps
/// SQLite from starting at `checkpoint_items` instead (spec NFR-001).
const OPEN_ITEMS: &str = "FROM sessions s
           CROSS JOIN checkpoints c ON c.session_id = s.id AND c.settled_at IS NULL
                  AND c.number = (SELECT MAX(m.number) FROM checkpoints m
                                   WHERE m.session_id = s.id)
           CROSS JOIN checkpoint_items i ON i.checkpoint_id = c.id AND i.outcome IS NULL";

/// The pending items of open checkpoints about an entry the write wrote a
/// version of (above `?1`), with what decides whether each still holds.
static RESOLVED_ENTRY_ITEMS: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "SELECT i.id, i.kind, c.id, MAX(v.id), MIN(v.written_at),
                e.deleted_at IS NULL AND st.status_group != 'done', e.session_id = c.session_id,
                e.next_step IS NULL, e.checked_at, st.check_within_secs, {}, {},
                (IFNULL(e.next_by, '') = 'human' AND st.needs_human = 0), {}, e.revisit_at,
                (SELECT COUNT(*) FROM entry_checklist_items cl
                  WHERE cl.entry_id = e.id AND cl.state = 'open'),
                e.wake_on_id IS NOT NULL, {},
                json_extract(i.details, '$.deadline_at') IS e.deadline_at
           {OPEN_ITEMS}
           JOIN entries e ON e.id = i.entry_id
           JOIN statuses st ON st.id = e.status_id
           JOIN entry_versions v ON v.entry_id = e.id AND v.id > ?1
          GROUP BY i.id",
        *drift::COLUMNS,
        *STALE_SQL,
        BLOCKER_FINISHED_SQL,
        crate::park::WAKE_ENDED_AT_SQL
    )
});

/// The pending `open_fog` items of open checkpoints whose fog item the write
/// promoted, dismissed, or moved to another session (a fog event above
/// `?1`), with the latest such event.
static RESOLVED_FOG_ITEMS: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "SELECT i.id, c.id, MAX(ev.id)
           {OPEN_ITEMS}
           JOIN fog_items f ON f.id = i.fog_id
           JOIN fog_events ev ON ev.fog_id = f.id AND ev.id > ?1
          WHERE f.resolution IS NOT NULL OR f.session_id != c.session_id
          GROUP BY i.id"
    )
});

/// Settles, as `resolved`, every pending item of an open checkpoint whose
/// condition the write just made cleared, with the version or fog event
/// that did it (spec FR-035): an item about an entry the write wrote a
/// version of, once the entry no longer qualifies for the item's kind (an
/// `entry_not_updated` item by any entry-level change), and an `open_fog`
/// item about a fog item the write promoted, dismissed, or moved to another
/// session. Finishing an entry, or moving it out of the checkpoint's
/// session, clears every entry kind, since the checkpoint covers only the
/// entries of its session. A checkpoint whose
/// last item this settles is fully settled. Called by the session write in
/// `acting` after its work, in its transaction. It returns what it settled,
/// or `None` when that's nothing, and in a replay, which prints nothing.
pub(crate) fn resolve_by_write(
    conn: &Connection,
    acting: &Session,
    marks: &WriteMarks,
) -> Result<Option<SettledByWrite>> {
    let now = clock::now();
    let mut resolved: Vec<(i64, i64, Option<i64>, Option<i64>)> = Vec::new();
    {
        let mut stmt = conn.prepare_cached(&RESOLVED_ENTRY_ITEMS)?;
        let rows = stmt.query_map([marks.version], |row| {
            let kind: String = row.get(1)?;
            let live: bool = row.get(5)?;
            let first_written: String = row.get(4)?;
            let checked_at: String = row.get(8)?;
            let rule = stored_rule(row.get(9)?);
            let overdue = rule.is_some_and(|rule| {
                clock::seconds_since(&checked_at).is_some_and(|age| age > rule.secs())
            });
            let same_session: bool = row.get(6)?;
            // A write that leaves the entry parked settles its stale and
            // overdue items (retro-findings FR-108).
            let park = ParkTimes {
                revisit_at: row.get(15)?,
                wake_on: row.get(17)?,
                wake_ended_at: row.get(18)?,
            };
            let parked = park.is_parked();
            let still = live
                && same_session
                && match ItemKind::parse(&kind) {
                    Some(ItemKind::Overdue) => overdue && !parked,
                    Some(ItemKind::Drifting) => {
                        Drift::new(row.get(10)?, row.get(11)?).is_drifting()
                    }
                    Some(ItemKind::NextStepMissing) => row.get(7)?,
                    Some(ItemKind::EntryNotUpdated) => checked_at < first_written,
                    Some(ItemKind::NextStepStale) => row.get::<_, bool>(12)? && !parked,
                    Some(ItemKind::HumanStepMisplaced) => row.get(13)?,
                    Some(ItemKind::BlockerFinished) => row.get(14)?,
                    Some(ItemKind::RevisitDue) => {
                        park.revisit_at
                            .as_deref()
                            .is_some_and(|at| at <= now.as_str())
                            && !park.ended_by_trigger_first()
                    }
                    Some(ItemKind::ChecklistOpen) => row.get::<_, i64>(16)? > 0,
                    // Moving or clearing the deadline settles its item
                    // (wake-triggers-deadlines FR-017).
                    Some(ItemKind::DeadlineNear | ItemKind::DeadlinePassed) => row.get(19)?,
                    _ => true,
                };
            Ok((row.get(0)?, row.get(2)?, still, row.get::<_, i64>(3)?))
        })?;
        for row in rows {
            let (item, checkpoint, still, version) = row?;
            if !still {
                resolved.push((item, checkpoint, Some(version), None));
            }
        }
    }
    {
        let mut stmt = conn.prepare_cached(&RESOLVED_FOG_ITEMS)?;
        let rows = stmt.query_map([marks.fog_event], |row| {
            Ok((row.get(0)?, row.get(1)?, None, Some(row.get(2)?)))
        })?;
        for row in rows {
            resolved.push(row?);
        }
    }
    let mut checkpoints = Vec::new();
    for &(item, checkpoint, version, fog_event) in &resolved {
        conn.execute(
            "UPDATE checkpoint_items SET outcome = 'resolved', settled_version_id = ?2,
                    settled_fog_event_id = ?3, settled_at = ?4
              WHERE id = ?1",
            params![item, version, fog_event, now],
        )?;
        if !checkpoints.contains(&checkpoint) {
            checkpoints.push(checkpoint);
        }
    }
    for checkpoint in checkpoints {
        settle_if_done(conn, checkpoint, &now)?;
    }
    if resolved.is_empty() || crate::sync::scope::replaying() {
        return Ok(None);
    }
    let mut settled = SettledByWrite::default();
    let mut own = None;
    resolved.sort_unstable();
    for (item, checkpoint, ..) in resolved {
        let (item, session) = conn.query_row(
            "SELECT c.number, i.number, i.kind, s.name, s.id FROM checkpoint_items i
               JOIN checkpoints c ON c.id = i.checkpoint_id
               JOIN sessions s ON s.id = c.session_id
              WHERE i.id = ?1",
            [item],
            |row| {
                let id = ItemId {
                    checkpoint: row.get(0)?,
                    item: row.get(1)?,
                };
                let item = ItemSettled {
                    id: id.to_string(),
                    session: row.get(3)?,
                    kind: row.get(2)?,
                    outcome: Outcome::Resolved,
                };
                Ok((item, row.get::<_, i64>(4)?))
            },
        )?;
        if session == acting.id {
            own = Some(checkpoint);
        }
        settled.items.push(item);
    }
    settled.checkpoint = own.map(|row| load(conn, row)).transpose()?;
    Ok(Some(settled))
}

/// The checkpoint items a session write settled by what it did: the
/// envelope's `settled` field (agent-paper-cuts FR-061).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SettledByWrite {
    /// In the order they were raised.
    pub items: Vec<ItemSettled>,
    /// The writing session's checkpoint as it now stands, when one of its
    /// items is among them.
    pub checkpoint: Option<Checkpoint>,
}

impl SettledByWrite {
    /// These with what the command's next write settled, `later`.
    pub fn and(mut self, later: SettledByWrite) -> SettledByWrite {
        self.items.extend(later.items);
        self.checkpoint = later.checkpoint.or(self.checkpoint);
        self
    }
}

/// One item a write settled.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ItemSettled {
    /// Its ID in its session, such as `c3.2`.
    pub id: String,
    /// The session whose checkpoint it's of.
    pub session: String,
    pub kind: String,
    pub outcome: Outcome,
}

/// Marks the checkpoint of row `row` fully settled at `now` once none of
/// its items is pending.
fn settle_if_done(conn: &Connection, row: i64, now: &str) -> Result<()> {
    conn.execute(
        "UPDATE checkpoints SET settled_at = ?2
          WHERE id = ?1 AND settled_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM checkpoint_items
                             WHERE checkpoint_id = ?1 AND outcome IS NULL)",
        params![row, now],
    )?;
    Ok(())
}

/// The outcome `checkpoint settle` gives every item it names, with what it
/// records: a note, and for `follow-up` the follow-ups to create.
#[derive(Debug, Clone, Copy)]
pub struct Settle<'a> {
    pub outcome: Outcome,
    pub note: Option<&'a Reason>,
    pub follow_ups: Option<&'a FollowUps>,
}

/// What [`settle`] recorded: the items it settled, as they now stand, the
/// follow-up entries a `follow-up` outcome created, and the checkpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct Settled {
    pub items: Vec<Item>,
    pub follow_ups: Vec<Entry>,
    pub checkpoint: Checkpoint,
}

/// One item `checkpoint settle` named, as stored.
struct Named {
    id: ItemId,
    /// Whether it has no row because it was removed (prune-old-work FR-014).
    removed: bool,
    row: Option<i64>,
    /// The entry it is about, by its number.
    entry: Option<i64>,
    kind: Option<ItemKind>,
    outcome: Option<Outcome>,
    log_line: Option<i64>,
    checkpoint: i64,
    opened_at: String,
    details: Option<String>,
}

/// Settles each item `ids` names, of `acting`'s checkpoints, with
/// `settle.outcome` (`checkpoint settle`, which the caller runs through
/// `session_work::settle_checkpoint`, so it isn't counted as a write;
/// spec FR-035, FR-036). Every named item must be pending and take the
/// outcome, or the whole call records nothing: an item that isn't pending
/// (settled, or no such item) is refused with `CHECKPOINT_ITEM_NOT_PENDING`,
/// and an outcome an item's kind doesn't take with `INVALID_INPUT`, each
/// naming every offending item and the outcomes its kind takes. An outcome
/// that [`Outcome::needs_note`] needs a note, except in a replay, since
/// releases to 0.11.0 took `still-current` without one; `follow-up`
/// settles one log line, creating its follow-ups as `log add` would and
/// recording them on the line and the item; `recorded` needs a friction
/// occurrence the session recorded after the checkpoint opened, and records
/// those occurrences on the item.
pub fn settle(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    ids: &[ItemId],
    settle: &Settle<'_>,
) -> Result<Settled> {
    if ids.is_empty() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "name at least one checkpoint item to settle, such as c3.2".to_owned(),
        ));
    }
    if let Some(twice) = ids
        .iter()
        .enumerate()
        .find(|(index, id)| ids[..*index].contains(id))
    {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!("{} is named twice; name each item once", twice.1),
        ));
    }
    let outcome = settle.outcome;
    if settle.follow_ups.is_some() != (outcome == Outcome::FollowUp) {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "the follow-up flags go with --outcome follow-up, and only with it".to_owned(),
        ));
    }
    let named = ids
        .iter()
        .map(|id| named(conn, acting, *id))
        .collect::<Result<Vec<_>>>()?;
    let not_pending: Vec<&Named> = named
        .iter()
        .filter(|item| item.row.is_none() || item.outcome.is_some())
        .collect();
    let wrong: Vec<&Named> = named
        .iter()
        .filter(|item| {
            item.kind
                .is_some_and(|kind| item.outcome.is_none() && !kind.accepts(outcome))
        })
        .collect();
    if !not_pending.is_empty() {
        return Err(not_pending_error(
            acting,
            &named,
            &not_pending,
            &wrong,
            outcome,
        ));
    }
    if !wrong.is_empty() {
        return Err(wrong_outcome_error(acting, &named, &wrong, outcome));
    }
    if outcome.needs_note() && settle.note.is_none() && !crate::sync::scope::replaying() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "--outcome {outcome} needs --note <text> saying why; run the command again with it"
            ),
        ));
    }
    if outcome == Outcome::FollowUp && named.len() > 1 {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "--outcome follow-up settles one log line at a time, since its follow-ups belong to that line; name one item".to_owned(),
        ));
    }
    let now = clock::now();
    let mut follow_ups = Vec::new();
    for item in &named {
        let details = match (outcome, settle.follow_ups) {
            (Outcome::FollowUp, Some(given)) => {
                let line = item.log_line.expect("a log_line item names its line");
                let created = crate::log::follow_up(conn, workspace, acting, line, given)?;
                let ids: Vec<&str> = created.iter().map(|entry| entry.id.as_str()).collect();
                let details = json!({"follow_ups": ids});
                follow_ups.extend(created);
                Some(details)
            }
            (Outcome::Recorded, _) => Some(json!({
                "friction": recorded_since(conn, acting, item)?,
            })),
            _ => None,
        };
        // An outcome that brings no details keeps the item's stored ones,
        // such as a `blocker_finished` item's blockers (FR-128).
        conn.execute(
            "UPDATE checkpoint_items SET outcome = ?2, note = ?3,
                    details = COALESCE(?4, details), settled_at = ?5
              WHERE id = ?1",
            params![
                item.row,
                outcome.as_str(),
                settle.note.map(Reason::as_str),
                details.map(|details| details.to_string()),
                now
            ],
        )?;
    }
    let mut touched: Vec<i64> = named.iter().map(|item| item.checkpoint).collect();
    touched.dedup();
    for checkpoint in &touched {
        settle_if_done(conn, *checkpoint, &now)?;
    }
    let checkpoint = load(conn, named[0].checkpoint)?;
    let items = checkpoint
        .items
        .iter()
        .filter(|item| ids.iter().any(|id| id.to_string() == item.id))
        .cloned()
        .collect();
    Ok(Settled {
        items,
        follow_ups,
        checkpoint,
    })
}

/// One friction occurrence `checkpoint settle --friction-kind
/// --friction-key [--friction-note]` records (spec FR-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenFriction {
    pub kind: crate::friction::FrictionKind,
    pub key: crate::friction::FrictionKey,
    pub note: Option<Reason>,
}

/// What [`settle_recording`] recorded: each occurrence, in the order given,
/// the settle, and the `every:<N>` instructions the occurrences after the
/// first brought due, since each counts as a write.
#[derive(Debug, Clone, PartialEq)]
pub struct SettledRecording {
    pub recorded: Vec<crate::friction::Recorded>,
    pub settled: Settled,
    pub due: Vec<crate::instruction::Instruction>,
}

/// Records each occurrence of `friction` in `acting` as `friction add`
/// does, in order, then settles the items `ids` names as `recorded`, all in
/// the caller's transaction, which runs it as one session write that skips
/// the checkpoint, as `friction add` does (spec FR-002 to FR-004). It is
/// refused with `INVALID_INPUT`, before anything is recorded, unless the
/// outcome is `recorded` and every item named is a `friction` item, naming
/// each item that isn't and the outcomes its kind takes (FR-003). Each
/// occurrence meets `friction::add`'s own checks, so a refused one rolls
/// the whole command back. Each occurrence counts as the write `friction
/// add` counts: the session write protocol counts the first, and this
/// counts each one after it.
pub fn settle_recording(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    ids: &[ItemId],
    settle: &Settle<'_>,
    friction: &[GivenFriction],
) -> Result<SettledRecording> {
    if settle.outcome != Outcome::Recorded {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "--friction-kind and --friction-key go only with --outcome recorded, not --outcome {}; settle with --outcome recorded, or leave them out",
                settle.outcome
            ),
        ));
    }
    let named = ids
        .iter()
        .map(|id| named(conn, acting, *id))
        .collect::<Result<Vec<_>>>()?;
    let others: Vec<&Named> = named
        .iter()
        .filter(|item| item.kind.is_some_and(|kind| kind != ItemKind::Friction))
        .collect();
    if !others.is_empty() {
        let lines: Vec<String> = others
            .iter()
            .map(|item| {
                let outcomes = outcome_names(item.kind);
                let takes = if outcomes.is_empty() {
                    TAKES_NO_OUTCOME.to_owned()
                } else {
                    format!("takes {}", outcomes.join(" or "))
                };
                format!(
                    "{} is a {} item, which {takes}",
                    item.id,
                    item.kind.map(ItemKind::as_str).unwrap_or_default(),
                )
            })
            .collect();
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "--friction-kind and --friction-key settle only friction items: {}; settle those on their own, and name only the friction item with these flags",
                lines.join("; ")
            ),
        )
        .with_details(json!({
            "items": others
                .iter()
                .map(|item| json!({
                    "id": item.id.to_string(),
                    "kind": item.kind.map(ItemKind::as_str),
                    "outcomes": outcome_names(item.kind),
                }))
                .collect::<Vec<_>>(),
        })));
    }
    let mut recorded = Vec::with_capacity(friction.len());
    let mut due = Vec::new();
    for (index, given) in friction.iter().enumerate() {
        if index > 0 {
            due.extend(crate::instruction::count_write(conn, workspace, acting)?);
        }
        let added = crate::friction::add(
            conn,
            workspace,
            acting,
            given.kind,
            &given.key,
            given.note.as_ref(),
        );
        recorded.push(match added {
            Err(error) if error.code == ErrorCode::FrictionKeyExists => {
                return Err(repeated_key(
                    conn,
                    workspace,
                    acting,
                    ids,
                    settle,
                    (friction, index),
                )?);
            }
            added => added?,
        });
    }
    let settled = self::settle(conn, workspace, acting, ids, settle)?;
    Ok(SettledRecording {
        recorded,
        settled,
        due,
    })
}

/// The `FRICTION_KEY_EXISTS` refusal of a settle whose occurrence at `at.1`
/// gives a key that repeats one of the workspace's. Nothing of the settle is
/// recorded, so the command it gives is the whole settle again, with each
/// key that would be refused, that one and any after it, given as the one it
/// repeats, and each of those the workspace has with the kind it keeps
/// (agent-paper-cuts FR-045).
fn repeated_key(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    ids: &[ItemId],
    settle: &Settle<'_>,
    at: (&[GivenFriction], usize),
) -> Result<Error> {
    use crate::friction::{FrictionKey, FrictionKind, key_exists, repeated_by, stored_keys};
    let (friction, at) = at;
    let stored = stored_keys(conn, workspace)?;
    let command = |instead: &(FrictionKey, FrictionKind)| {
        // The key to use instead comes first, so one that repeats it again
        // later in the settle goes under the same key.
        let mut known = vec![instead.clone()];
        known.extend(stored.iter().cloned());
        let mut given = friction[..at].to_vec();
        for one in &friction[at..] {
            let has = known.iter().find(|(key, _)| *key == one.key);
            let instead = has.or_else(|| known.iter().find(|(key, _)| one.key.repeats(key)));
            let (key, kind) = instead.cloned().unwrap_or((one.key.clone(), one.kind));
            known.push((key.clone(), kind));
            given.push(GivenFriction {
                kind,
                key,
                note: one.note.clone(),
            });
        }
        let mut friction_flags: Vec<String> = settle
            .note
            .map(|note| flag("note", note.as_str()))
            .into_iter()
            .collect();
        for one in &given {
            friction_flags.push(flag("friction-kind", one.kind.as_str()));
            friction_flags.push(flag("friction-key", one.key.as_str()));
            friction_flags.extend(
                one.note
                    .as_ref()
                    .map(|note| flag("friction-note", note.as_str())),
            );
        }
        let friction_flags = friction_flags.join(" ");
        let outcome = settle.outcome;
        let ids: Vec<String> = ids.iter().map(ItemId::to_string).collect();
        advised(
            "orcnotes checkpoint settle {+} --outcome {} {+} --session {}",
            &[&ids.join(" "), &outcome, &friction_flags, &acting.name],
        )
    };
    let key = &friction[at].key;
    let existing: Vec<_> = repeated_by(conn, workspace, key)?
        .into_iter()
        .map(|stored| {
            let command = command(&stored);
            (stored.0, stored.1, command)
        })
        .collect();
    Ok(key_exists(key, &existing))
}

/// The item `id` of `acting`'s checkpoints, with `row` `None` when there is
/// no such item.
fn named(conn: &Connection, acting: &Session, id: ItemId) -> Result<Named> {
    let found = conn
        .query_row(
            "SELECT i.id, i.kind, i.outcome, i.log_line_id, c.id, c.opened_at, i.details,
                    e.number
               FROM checkpoints c JOIN checkpoint_items i ON i.checkpoint_id = c.id
               LEFT JOIN entries e ON e.id = i.entry_id
              WHERE c.session_id = ?1 AND c.number = ?2 AND i.number = ?3",
            params![acting.id, id.checkpoint, id.item],
            |row| {
                Ok(Named {
                    id,
                    removed: false,
                    row: Some(row.get(0)?),
                    kind: ItemKind::parse(&row.get::<_, String>(1)?),
                    outcome: row
                        .get::<_, Option<String>>(2)?
                        .and_then(|text| text.parse().ok()),
                    log_line: row.get(3)?,
                    checkpoint: row.get(4)?,
                    opened_at: row.get(5)?,
                    details: row.get(6)?,
                    entry: row.get(7)?,
                })
            },
        )
        .optional()?;
    if let Some(found) = found {
        return Ok(found);
    }
    // One that was removed was an item of a checkpoint the session had, and
    // which has lost some of them.
    let had = id.checkpoint <= latest_number(conn, acting)?;
    let whole: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM checkpoints c JOIN checkpoint_items i ON i.checkpoint_id = c.id
                         WHERE c.session_id = ?1 AND c.number = ?2 AND i.kind = 'friction')",
        params![acting.id, id.checkpoint],
        |row| row.get(0),
    )?;
    Ok(Named {
        id,
        removed: had && !whole,
        row: None,
        entry: None,
        kind: None,
        outcome: None,
        log_line: None,
        checkpoint: 0,
        opened_at: String::new(),
        details: None,
    })
}

/// The friction occurrences `acting` recorded since the checkpoint of
/// `item` opened, those the write that opened it recorded included: the
/// rows above the item's occurrence mark, or, for an item stored without
/// one, those recorded after the checkpoint opened. Refuses a `recorded`
/// outcome with `INVALID_INPUT` when there are none, unless it's a replay:
/// the machine that wrote it judged that once, by its own rows. A replay
/// that finds none above the mark, as when an earlier version kept the
/// writer's own mark here, gives those recorded since the checkpoint opened.
fn recorded_since(conn: &Connection, acting: &Session, item: &Named) -> Result<Vec<Value>> {
    let mark: Option<i64> = item
        .details
        .as_deref()
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .and_then(|details| details.get(OCCURRENCE_MARK).and_then(Value::as_i64));
    let mut stmt = conn.prepare_cached(
        "SELECT k.key, o.recorded_at FROM friction_occurrences o
           JOIN friction_keys k ON k.id = o.key_id
          WHERE o.session_id = ?1
            AND (CASE WHEN ?3 IS NULL THEN o.recorded_at > ?2 ELSE o.id > ?3 END)
          ORDER BY o.id",
    )?;
    let mut above = |mark: Option<i64>| -> Result<Vec<Value>> {
        let rows = stmt.query_map(params![acting.id, item.opened_at, mark], |row| {
            Ok(json!({"key": row.get::<_, String>(0)?, "recorded_at": row.get::<_, String>(1)?}))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    };
    let found = above(mark)?;
    if found.is_empty() && crate::sync::scope::replaying() {
        return above(None);
    }
    if found.is_empty() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{} can't be settled as recorded: the session '{}' has recorded no friction since the checkpoint opened; record each friction first with {}, then settle it as recorded again, or, if there was none, settle it with {}",
                item.id,
                acting.name,
                advised_span(
                    "orcnotes friction add <kind> --key <key> --session {}",
                    &[&acting.name],
                ),
                advised_span(
                    "orcnotes checkpoint settle {} --outcome none --session {}",
                    &[&item.id, &acting.name],
                ),
            ),
        )
        .with_details(json!({"item": item.id.to_string()})));
    }
    Ok(found)
}

/// The outcomes an item's kind takes, as refusals list them.
fn outcome_names(kind: Option<ItemKind>) -> Vec<&'static str> {
    kind.map(|kind| {
        kind.outcomes()
            .iter()
            .map(|outcome| outcome.as_str())
            .collect()
    })
    .unwrap_or_default()
}

/// One offending item, as a refusal's details list it.
fn offender(item: &Named) -> Value {
    let state = match (item.row, item.outcome) {
        (None, _) if item.removed => "removed",
        (None, _) => "unknown",
        (Some(_), Some(_)) => "settled",
        (Some(_), None) => "pending",
    };
    json!({
        "id": item.id.to_string(),
        "kind": item.kind,
        "state": state,
        "outcome": item.outcome,
        "outcomes": outcome_names(item.kind),
    })
}

/// How a refusal describes one offending item.
fn offender_text(item: &Named, outcome: Outcome) -> String {
    match (item.row, item.outcome, item.kind) {
        (None, _, _) if item.removed => {
            format!("{} was removed, long after it was settled", item.id)
        }
        (None, _, _) => format!("{} isn't an item of this session", item.id),
        (Some(_), Some(settled), _) => format!("{} is already settled ({settled})", item.id),
        (Some(_), None, Some(kind)) if kind.outcomes().is_empty() => format!(
            "{} is {} item, which only the write that clears it settles, not --outcome {outcome}",
            item.id,
            with_article(kind.as_str())
        ),
        (Some(_), None, kind) => format!(
            "{} is {} item, which takes --outcome {}, not --outcome {outcome}",
            item.id,
            with_article(kind.map_or("checkpoint", ItemKind::as_str)),
            outcome_names(kind).join(" or ")
        ),
    }
}

/// The command that confirms the next step of each of `items` that takes a
/// confirmation in place of an outcome, by item (agent-paper-cuts FR-005,
/// FR-007).
fn confirmations(acting: &Session, items: &[&Named]) -> Vec<(ItemId, String)> {
    items
        .iter()
        .filter(|item| {
            item.outcome.is_none()
                && matches!(
                    item.kind,
                    Some(ItemKind::NextStepStale | ItemKind::Drifting)
                )
        })
        .filter_map(|item| Some((item.id, item.entry?)))
        .map(|(id, entry)| {
            let command = next_step::still_current_command(&entry_id(entry), &acting.name);
            (id, crate::renamed::code_span(&command))
        })
        .collect()
}

/// `word` after the indefinite article it takes: "an open_fog", "a log_line".
fn with_article(word: &str) -> String {
    let article = if word.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    format!("{article} {word}")
}

/// The `CHECKPOINT_ITEM_NOT_PENDING` refusal: names each item that isn't
/// pending, and each that doesn't take the outcome, and gives the same
/// command for the items left, if any.
fn not_pending_error(
    acting: &Session,
    named: &[Named],
    not_pending: &[&Named],
    wrong: &[&Named],
    outcome: Outcome,
) -> Error {
    let offenders: Vec<&Named> = not_pending.iter().chain(wrong.iter()).copied().collect();
    let listed: Vec<String> = offenders
        .iter()
        .map(|item| offender_text(item, outcome))
        .collect();
    let left: Vec<String> = named
        .iter()
        .filter(|item| !offenders.iter().any(|offender| offender.id == item.id))
        .map(|item| item.id.to_string())
        .collect();
    let way_on = if left.is_empty() || outcome == Outcome::FollowUp {
        format!(
            "see what is still pending with {}",
            advised_span("orcnotes checkpoint show --session {}", &[&acting.name])
        )
    } else {
        let note = if outcome.needs_note() {
            " --note <text>"
        } else {
            ""
        };
        format!(
            "settle the others without them: {}",
            advised_span(
                "orcnotes checkpoint settle {+} --outcome {} {+} --session {}",
                &[&left.join(" "), &outcome, &note, &acting.name]
            )
        )
    };
    let confirming: Vec<String> = confirmations(acting, wrong)
        .into_iter()
        .map(|(id, command)| format!("for {id}, {command}"))
        .collect();
    let confirming = if confirming.is_empty() {
        String::new()
    } else {
        format!(
            ". Where a next step and its owner are still right, confirming them settles the item: {}",
            confirming.join("; ")
        )
    };
    Error::new(
        ErrorCode::CheckpointItemNotPending,
        format!(
            "only pending items can be settled, and {}, so nothing was settled; {way_on}{confirming}",
            listed.join(", ")
        ),
    )
    .with_details(json!({
        "items": offenders.iter().map(|item| offender(item)).collect::<Vec<_>>(),
    }))
}

/// The `INVALID_INPUT` refusal of an outcome some named items' kinds don't
/// take: first the command that settles each instead, then why, naming each
/// with the outcomes it takes (agent-paper-cuts FR-005).
fn wrong_outcome_error(
    acting: &Session,
    named: &[Named],
    wrong: &[&Named],
    outcome: Outcome,
) -> Error {
    let several = named.len() > 1;
    let show = advised_span("orcnotes checkpoint show --session {}", &[&acting.name]);
    let confirming = confirmations(acting, wrong);
    let ways = match confirming.as_slice() {
        [] => format!("run {show}, which gives"),
        [(_, command)] if !several => {
            format!("run {command} if the next step and its owner are still right; {show} gives")
        }
        commands => {
            let commands: Vec<String> = commands
                .iter()
                .map(|(id, command)| format!("{command} for {id}"))
                .collect();
            format!(
                "run {}, where the next step and its owner are still right; {show} gives",
                commands.join(", ")
            )
        }
    };
    let (each, rule) = if several {
        ("each", "one outcome must suit every item named, and ")
    } else {
        ("it", "")
    };
    let listed: Vec<String> = wrong
        .iter()
        .map(|item| offender_text(item, outcome))
        .collect();
    Error::new(
        ErrorCode::InvalidInput,
        format!(
            "{ways} every way to settle {each}: {rule}{}, so nothing was settled",
            listed.join(", ")
        ),
    )
    .with_details(json!({
        "items": wrong.iter().map(|item| offender(item)).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    mod given_a_workspace_database {
        use super::*;

        fn setup() -> (tempfile::TempDir, crate::Store) {
            let dir = tempfile::tempdir().unwrap();
            let store = crate::Store::open(dir.path()).unwrap();
            (dir, store)
        }

        // Every session write runs both queries, and the settled history
        // they would scan grows with every checkpoint (NFR-001).
        #[test]
        fn when_the_resolve_queries_are_planned_then_neither_scans_checkpoints_or_their_items() {
            let (_dir, store) = setup();

            let scans: Vec<String> = [&*RESOLVED_ENTRY_ITEMS, &*RESOLVED_FOG_ITEMS]
                .into_iter()
                .flat_map(|sql| plan(store.connection(), sql))
                .filter(|step| step == "SCAN c" || step == "SCAN i")
                .collect();

            assert_eq!(scans, Vec::<String>::new());
        }
    }

    /// Each step of SQLite's plan for `sql`, such as `SCAN s`.
    fn plan(conn: &Connection, sql: &str) -> Vec<String> {
        let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        stmt.query_map([0], |row| row.get::<_, String>(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }
}
