//! A session's Overview: what the app's Overview tab shows of one session,
//! from one read (the track `session-overview-harness`, FR-017 to FR-022).
//! Its harness and the moves between harnesses, its basics, the
//! instructions that apply to it by layer with the pending ones marked, its
//! context check, and how much of its work waits.

use crate::context_check;
use crate::error::Result;
use crate::instruction::{self, Instruction, Layer, PendingInstruction};
use crate::session::{self, HarnessMove, Session, SessionState};
use crate::workspace::Workspace;
use rusqlite::Connection;
use serde::Serialize;

/// Everything the Overview tab shows of a session.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionOverview {
    pub session: Session,
    /// The harness it started in: the first move's `from`, or its harness
    /// when it never moved.
    pub started_in: String,
    /// Every move between harnesses, newest first.
    pub moves: Vec<HarnessMove>,
    /// Its entries that wait on the human.
    pub waiting_count: i64,
    pub instructions: InstructionGroups,
    pub check: CheckView,
    /// The instructions pending in it, which mark the groups' rows.
    #[serde(skip)]
    pub pending: Vec<PendingInstruction>,
}

/// The instructions that apply to a session, by layer.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct InstructionGroups {
    pub global: Vec<OverviewInstruction>,
    pub harness: Vec<OverviewInstruction>,
    pub machine: Vec<OverviewInstruction>,
    pub workspace: Vec<OverviewInstruction>,
}

/// An instruction that applies, with its pending mark.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OverviewInstruction {
    #[serde(flatten)]
    pub instruction: Instruction,
    pub pending: Option<Pending>,
}

/// When a pending instruction came due, and at which moment: `start`,
/// `write`, or `close`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pending {
    pub moment: String,
    pub due_at: String,
}

/// Where the session's context check stands (FR-021).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CheckView {
    /// Its next session write is held until it answers the check.
    Due {
        writes_since: i64,
        every: i64,
        active_secs: i64,
        after_secs: i64,
    },
    /// It comes due after `writes_left` writes or `active_secs_left` of
    /// active writing, whichever comes first.
    NotDue {
        writes_since: i64,
        every: i64,
        active_secs: i64,
        after_secs: i64,
        writes_left: i64,
        active_secs_left: i64,
    },
    /// A closed session's check doesn't run.
    Closed,
    /// Another machine's copy doesn't hold the event it counts from, so
    /// only that machine knows.
    Unknown,
}

/// The Overview of the session `name` in `workspace`, on this machine's
/// database. A missing or deleted session is refused with
/// `SESSION_NOT_FOUND`.
pub fn read(conn: &Connection, workspace: &Workspace, name: &str) -> Result<SessionOverview> {
    read_in(conn, workspace, name, false)
}

/// The Overview of the session `name` read from another machine's copy:
/// as [`read`], except that a context check with no event to count from is
/// [`CheckView::Unknown`] rather than counted from the session's start.
/// Its global, harness, and machine instructions are this copy's; the app
/// replaces them with those that apply on that machine
/// ([`SessionOverview::with_instructions`]).
pub fn read_copy(conn: &Connection, workspace: &Workspace, name: &str) -> Result<SessionOverview> {
    read_in(conn, workspace, name, true)
}

fn read_in(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    copy: bool,
) -> Result<SessionOverview> {
    let found = session::find(conn, workspace, name)?;
    let moves = session::harness_moves(conn, &found)?;
    let started_in = moves
        .last()
        .map_or_else(|| found.harness.clone(), |first| first.from.clone());
    let waiting_count = conn.query_row(
        "SELECT COUNT(*) FROM entries e JOIN statuses st ON st.id = e.status_id
          WHERE e.session_id = ?1 AND e.deleted_at IS NULL AND st.needs_human = 1",
        [found.id],
        |row| row.get(0),
    )?;
    let check = if found.state == SessionState::Closed {
        CheckView::Closed
    } else {
        let state = context_check::state(conn, workspace, &found)?;
        if copy && state.event == 0 {
            CheckView::Unknown
        } else if state.is_due() {
            CheckView::Due {
                writes_since: state.writes_since,
                every: state.every,
                active_secs: state.active_secs,
                after_secs: state.after_secs,
            }
        } else {
            CheckView::NotDue {
                writes_since: state.writes_since,
                every: state.every,
                active_secs: state.active_secs,
                after_secs: state.after_secs,
                writes_left: state.writes_left(),
                active_secs_left: state.active_secs_left(),
            }
        }
    };
    let pending = instruction::pending(conn, &found)?;
    let applicable = instruction::applicable(conn, Some(workspace), Some(&found.harness))?;
    let mut overview = SessionOverview {
        session: found,
        started_in,
        moves,
        waiting_count,
        instructions: InstructionGroups::default(),
        check,
        pending,
    };
    overview.instructions = overview.group(applicable);
    Ok(overview)
}

impl SessionOverview {
    /// Replaces the global, harness, and machine instructions with
    /// `others`, those that apply on the session's machine as another
    /// database holds them, marking the pending ones by their IDs (FR-020).
    pub fn with_instructions(mut self, others: Vec<Instruction>) -> SessionOverview {
        let workspace = std::mem::take(&mut self.instructions.workspace);
        let mut groups = self.group(
            others
                .into_iter()
                .filter(|instruction| instruction.layer != Layer::Workspace)
                .collect(),
        );
        groups.workspace = workspace;
        self.instructions = groups;
        self
    }

    /// `instructions` by layer, each marked when it is pending in the
    /// session.
    fn group(&self, instructions: Vec<Instruction>) -> InstructionGroups {
        let mut groups = InstructionGroups::default();
        for instruction in instructions {
            let pending = self
                .pending
                .iter()
                .find(|pending| {
                    pending.instruction.layer == instruction.layer
                        && pending.instruction.id == instruction.id
                })
                .map(|pending| Pending {
                    moment: pending.moment.clone(),
                    due_at: pending.due_at.clone(),
                });
            let group = match instruction.layer {
                Layer::Global => &mut groups.global,
                Layer::Harness => &mut groups.harness,
                Layer::Machine => &mut groups.machine,
                Layer::Workspace => &mut groups.workspace,
            };
            group.push(OverviewInstruction {
                instruction,
                pending,
            });
        }
        groups
    }
}
