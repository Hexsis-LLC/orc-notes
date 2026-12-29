//! The work a session holds: the rule for closing it (spec FR-010) and the
//! summary an agent reads when it resumes one (spec FR-008), which is where it
//! stands after compaction or in a new agent conversation.

use crate::checkpoint::{self, CheckpointDue, SettledByWrite};
use crate::entry::{self, EntrySummary, ListFilter};
use crate::error::{Error, ErrorCode, Result};
use crate::fog::{self, FogItem};
use crate::friction;
use crate::instruction::{self, Instruction, PendingInstruction};
use crate::log::{self, LogLine};
use crate::next_step::NextStep;
use crate::removal::{self, entry_removed};
use crate::renamed::advised_span;
use crate::session::{self, EventKind, HarnessChange, Session, SessionEvent, SessionState};
use crate::version::{Snapshot, entry_id};
use crate::workspace::Workspace;
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::json;

/// What a session write tells the write protocol about itself (ADR 0006).
#[derive(Debug, Clone, Copy, Default)]
pub struct WriteOptions<'a> {
    /// The entry an `entry status`, `entry workflow`, `entry move`, `entry
    /// next`, `entry touch`, or `entry edit` with a next step acts on: when
    /// it is overdue, the session's overdue entries don't hold the write.
    pub resolving: Option<&'a str>,
    /// The entry or fog item an entry-level command or a fog change acts
    /// on: when a pending checkpoint item is about it, the checkpoint
    /// doesn't hold the write, so the write that resolves the item can run
    /// (spec FR-037, FR-043).
    pub subject: Option<Subject<'a>>,
    /// Whether the checkpoint never holds the write: `friction add`, so the
    /// agent can record the friction a checkpoint's `friction` item asks
    /// about, and a `log add` that declares its promise (agent-friction
    /// FR-019).
    pub skips_checkpoint: bool,
    /// The next step the write gives its subject entry, if any: when it
    /// differs from the entry's current one, the checkpoint doesn't hold the
    /// write, so an entry that started drifting or lost its next step while
    /// a checkpoint is open can always be given one (spec FR-043).
    pub next_step: Option<&'a NextStep>,
    /// The pending instructions the write carries out with `--for`, already
    /// taken off the session's pending instructions: when pending friction
    /// or a checkpoint holds the write, its refusal says to acknowledge them
    /// first, since they hold the commands that settle it.
    pub carrying_out: &'a [&'a str],
    /// The entry `log add --next-step` gives a next step, and that step:
    /// when it is new, the session's overdue entries don't hold the write
    /// for that entry, as for `entry next`, but the checkpoint still holds
    /// it, as it holds every `log add` that declares nothing (agent-friction
    /// FR-007, FR-019).
    pub log_next_step: Option<(&'a str, &'a NextStep)>,
    /// Whether the write clears old finished entries, by deleting or keeping
    /// them, so the hold over them never holds it (prune-old-work FR-009).
    pub clears_finished: bool,
    /// Which of its command's writes it is.
    pub place: Place,
}

/// Which write of its command a session write is. A command that makes
/// several, `entry delete` with several entries, sends each as its own
/// operation, so each counts as one here and on every other machine
/// (prune-old-work FR-008), but the agent ran one command: it meets the
/// holds once, before the first, and counts once toward the context check.
/// What the count brings due, an instruction or a checkpoint, comes with
/// the session's next write.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Place {
    /// The only one, as almost every command makes.
    #[default]
    Alone,
    /// The first of several.
    First,
    /// One between the first and the last.
    Middle,
    /// The last of several.
    Last,
}

impl Place {
    /// The place of the write `index`, from 0, of a command that makes
    /// `count`.
    pub fn of(index: usize, count: usize) -> Place {
        match index {
            _ if count == 1 => Place::Alone,
            0 => Place::First,
            _ if index + 1 == count => Place::Last,
            _ => Place::Middle,
        }
    }

    /// Whether it comes after the command's first write, which met the
    /// holds.
    pub fn is_later(self) -> bool {
        matches!(self, Place::Middle | Place::Last)
    }
}

/// What a hold's refusal says to do once the hold is settled, and what to
/// do before settling it (ADR 0006).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Retry<'a> {
    /// Run the refused command again.
    Command,
    /// Close the session again.
    Close,
    /// Acknowledge the instructions the refused write names with `--for`
    /// first, since pending instructions hold the settle commands, then
    /// settle, then run the write again without `--for`.
    CarryOut(&'a [&'a str]),
}

impl Retry<'_> {
    /// What to do before settling, as a clause that follows the hold's
    /// description, or nothing.
    pub(crate) fn first(self, session: &str) -> String {
        match self {
            Retry::CarryOut(ids) => format!(
                ", and until the instructions this write names with --for ({}) are acknowledged they hold the commands that settle it, so first acknowledge each with {}, then settle",
                ids.join(", "),
                advised_span(
                    "orcnotes instructions ack {+} --session {}",
                    &[&ids.join(" "), &session]
                )
            ),
            Retry::Command | Retry::Close => String::new(),
        }
    }

    /// What to do once the hold is settled.
    pub(crate) fn then(self, session: &str) -> String {
        match self {
            Retry::Command => "then run the command again".to_owned(),
            Retry::Close => format!(
                "then run {} again",
                advised_span("orcnotes session close {}", &[&session])
            ),
            Retry::CarryOut(_) => {
                "then run the command again without --for, doing what each says".to_owned()
            }
        }
    }
}

/// What a write acts on, for the checkpoint hold's exemption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject<'a> {
    /// An entry, by ID, such as `e4`.
    Entry(&'a str),
    /// A fog item, by ID, such as `f2`.
    Fog(&'a str),
}

impl<'a> WriteOptions<'a> {
    /// The options of a write on `entry` that can resolve it when it is
    /// overdue.
    pub fn resolving(entry: &'a str) -> WriteOptions<'a> {
        WriteOptions {
            resolving: Some(entry),
            subject: Some(Subject::Entry(entry)),
            ..Default::default()
        }
    }

    /// The options of `entry next --still-current` on `entry`: the holds a
    /// new next step skips for its entry, the overdue entry and the open
    /// checkpoint, don't hold it (agent-friction FR-021).
    pub fn confirming_next_step(entry: &'a str) -> WriteOptions<'a> {
        WriteOptions {
            skips_checkpoint: true,
            ..WriteOptions::resolving(entry)
        }
    }

    /// The options of an entry-level write on `entry`.
    pub fn on_entry(entry: &'a str) -> WriteOptions<'a> {
        WriteOptions {
            subject: Some(Subject::Entry(entry)),
            ..Default::default()
        }
    }

    /// The options of a write of `entry delete` with several entries. None
    /// is its subject: a pending checkpoint item about one of them lets that
    /// one be deleted by itself, not the others with it.
    pub fn deleting_several(place: Place) -> WriteOptions<'a> {
        WriteOptions {
            place,
            clears_finished: true,
            ..Default::default()
        }
    }

    /// The options of `entry delete` on `entry` alone.
    pub fn deleting(entry: &'a str) -> WriteOptions<'a> {
        WriteOptions {
            clears_finished: true,
            ..WriteOptions::on_entry(entry)
        }
    }

    /// The options of `entry keep-finished`, which logs why: those of a `log
    /// add` that promises nothing.
    pub fn keeping_finished() -> WriteOptions<'a> {
        WriteOptions {
            clears_finished: true,
            ..WriteOptions::skipping_checkpoint()
        }
    }

    /// The options of a change to the fog item `fog`.
    pub fn on_fog(fog: &'a str) -> WriteOptions<'a> {
        WriteOptions {
            subject: Some(Subject::Fog(fog)),
            ..Default::default()
        }
    }

    /// The options of a write the checkpoint never holds (`friction add`).
    pub fn skipping_checkpoint() -> WriteOptions<'a> {
        WriteOptions {
            skips_checkpoint: true,
            ..Default::default()
        }
    }

    /// These options for `entry next`, which gives its subject entry
    /// `next_step`: the one write that passes an open checkpoint for an entry
    /// no pending item is about, when the next step is new, so an entry that
    /// started drifting or lost its next step can always be given one (spec
    /// FR-043). No other write uses it.
    pub fn giving_next_step(self, next_step: Option<&'a NextStep>) -> WriteOptions<'a> {
        WriteOptions { next_step, ..self }
    }

    /// The options of `log add` writing `line`: an open checkpoint doesn't
    /// hold a line that declares its promise, with `--no-promise` or a
    /// follow-up, and every other hold applies as before (agent-friction
    /// FR-019); a new next step for its one entry is
    /// [`WriteOptions::logging_next_step`]'s.
    pub fn logging(line: &crate::log::Line<'a>) -> WriteOptions<'a> {
        let options = match (line.next, line.entries) {
            (Some(next), [one]) => WriteOptions::logging_next_step(one, next),
            _ => WriteOptions::default(),
        };
        WriteOptions {
            skips_checkpoint: line.declares_its_promise(),
            ..options
        }
    }

    /// The options of `log add` giving `entry` the next step `next`.
    pub fn logging_next_step(entry: &'a str, next: &'a NextStep) -> WriteOptions<'a> {
        WriteOptions {
            log_next_step: Some((entry, next)),
            ..Default::default()
        }
    }

    /// These options for a write that carries out the pending instructions
    /// `ids` with `--for`.
    pub fn carrying_out(self, ids: &'a [&'a str]) -> WriteOptions<'a> {
        WriteOptions {
            carrying_out: ids,
            ..self
        }
    }
}

/// What a session write returns: the work's value, the `every:<N>`
/// instructions the write made pending, the checkpoint it opened, if the
/// write brought one due, and the checkpoint items it settled.
#[derive(Debug)]
pub struct Written<T> {
    pub value: T,
    pub due: Vec<Instruction>,
    pub checkpoint: Option<CheckpointDue>,
    /// The checkpoint items it settled by what it did, if any.
    pub settled: Option<SettledByWrite>,
}

impl<T> Written<T> {
    /// The value and the instructions due, for a caller that reports the
    /// opened checkpoint another way or not at all.
    pub fn into_parts(self) -> (T, Vec<Instruction>) {
        (self.value, self.due)
    }
}

/// Runs one session write in the caller's transaction, following the write
/// protocol of ADR 0006: refuses while the session's context check is due
/// (retro-findings FR-120), then while any start or write instruction is
/// pending in the acting session (close instructions a refused close stored
/// hold only its close; check 3), then while a friction key is pending in it
/// (check 4), then while a checkpoint of it has pending items, unless the
/// write's subject is a pending item's entry or fog item, it is `entry next`
/// giving its entry a new next step, it skips the checkpoint, or it resolves an
/// overdue entry of the session (check 5), then while it holds an overdue
/// entry other than `options.resolving` (check 6), then while it holds too
/// many entries that finished long ago, unless the write clears them or one
/// of the two checks before let it through (prune-old-work FR-009), then does
/// `work`, settles
/// the items the write resolved, counts the write,
/// makes the `every:<N>` instructions it brings due pending, and opens a
/// checkpoint when the write brings one due (spec FR-032). A refusal, or an
/// error from `work`, returns before the write is counted, so the caller's
/// transaction rolls the whole command back. Every session write goes
/// through it, so every adapter enforces the protocol the same way;
/// `instructions ack` skips it, and `friction settle` runs through
/// [`settle_friction`] instead. One of several writes a command makes meets
/// the holds and brings things due as [`Place`] says.
pub fn session_write<T>(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    options: &WriteOptions<'_>,
    work: impl FnOnce() -> Result<T>,
) -> Result<Written<T>> {
    if !options.place.is_later() {
        ensure_not_held(conn, workspace, acting, options)?;
    }
    let marks = checkpoint::WriteMarks::read(conn)?;
    let value = work()?;
    // Once for the command, since it counts every old finished entry.
    if options.clears_finished && matches!(options.place, Place::Alone | Place::Last) {
        crate::finished::lift_if_cleared(conn, acting)?;
    }
    if options.place != Place::Alone {
        session::record_write(conn, acting.id)?;
        let settled = checkpoint::resolve_by_write(conn, acting, &marks)?;
        if options.place.is_later() {
            crate::context_check::leave_out_write(conn, workspace, acting)?;
        }
        return Ok(Written {
            value,
            due: Vec::new(),
            checkpoint: None,
            settled,
        });
    }
    let due = instruction::count_write(conn, workspace, acting)?;
    let settled = checkpoint::resolve_by_write(conn, acting, &marks)?;
    let checkpoint = checkpoint::open_if_due(conn, workspace, acting, &marks)?;
    Ok(Written {
        value,
        due,
        checkpoint,
        settled,
    })
}

/// Refuses a session write while one of the session's holds applies to it,
/// in the order [`session_write`] gives.
fn ensure_not_held(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    options: &WriteOptions<'_>,
) -> Result<()> {
    crate::context_check::ensure_not_due(conn, workspace, acting)?;
    instruction::ensure_none_pending(conn, acting)?;
    let retry = if options.carrying_out.is_empty() {
        Retry::Command
    } else {
        Retry::CarryOut(options.carrying_out)
    };
    friction::ensure_none_pending(conn, workspace, acting, "write again", retry)?;
    if !options.skips_checkpoint
        && !gives_new_next_step(conn, workspace, options)?
        && !crate::staleness::resolves_overdue(conn, workspace, acting, options.resolving)?
    {
        checkpoint::ensure_none_pending(
            conn,
            workspace,
            acting,
            options.subject,
            "write again",
            retry,
        )?;
    }
    let resolving = match options.log_next_step {
        Some((id, next)) if new_next_step(conn, workspace, id, next)? => Some(id),
        _ => options.resolving,
    };
    crate::staleness::ensure_none_overdue(conn, workspace, acting, resolving)?;
    // Last, and never a write another hold let through: one that settles an
    // open checkpoint's item or resolves an overdue entry, so this hold and
    // those can't hold each other's way out (prune-old-work FR-009).
    if options.clears_finished
        || checkpoint::open_checkpoint(conn, acting)?.is_some()
        || crate::staleness::resolves_overdue(conn, workspace, acting, resolving)?
    {
        return Ok(());
    }
    crate::finished::ensure_none_pending(conn, acting, retry)
}

/// Whether the write gives its subject entry a next step other than the
/// one it has. An entry that doesn't exist gives no exemption; the write's
/// own rules refuse it.
fn gives_new_next_step(
    conn: &Connection,
    workspace: &Workspace,
    options: &WriteOptions<'_>,
) -> Result<bool> {
    let (Some(Subject::Entry(id)), Some(next)) = (options.subject, options.next_step) else {
        return Ok(false);
    };
    new_next_step(conn, workspace, id, next)
}

/// Whether `next` differs from the next step of the entry `id`. An entry
/// that doesn't exist gives no exemption; the write's own rules refuse it.
fn new_next_step(
    conn: &Connection,
    workspace: &Workspace,
    id: &str,
    next: &NextStep,
) -> Result<bool> {
    let Ok(found) = entry::get(conn, workspace, id) else {
        return Ok(false);
    };
    Ok(!crate::next_step::is_current(conn, found.row, next)?)
}

/// Runs `friction settle` in the caller's transaction: it meets only the
/// first of the session write protocol's holds, `INSTRUCTIONS_PENDING`,
/// and skips the friction, checkpoint, and overdue holds, since it is the
/// command that clears pending friction, and it isn't counted as a write,
/// so it never makes an instruction due (ADR 0006).
pub fn settle_friction<T>(
    conn: &Connection,
    acting: &Session,
    work: impl FnOnce() -> Result<T>,
) -> Result<T> {
    instruction::ensure_none_pending_to_settle(conn, acting, instruction::Settling::Friction)?;
    work()
}

/// Runs `checkpoint settle` in the caller's transaction: it meets the
/// first two of the session write protocol's holds, `INSTRUCTIONS_PENDING`
/// and `FRICTION_PENDING`, and skips the checkpoint and overdue holds,
/// since it is the command that clears a checkpoint, and it isn't counted
/// as a write (ADR 0006).
pub fn settle_checkpoint<T>(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    work: impl FnOnce() -> Result<T>,
) -> Result<T> {
    instruction::ensure_none_pending_to_settle(
        conn,
        acting,
        instruction::Settling::CheckpointItem,
    )?;
    friction::ensure_none_pending(
        conn,
        workspace,
        acting,
        "settle a checkpoint item",
        Retry::Command,
    )?;
    work()
}

/// Runs `checkpoint run` in the caller's transaction: it meets
/// `INSTRUCTIONS_PENDING` and `FRICTION_PENDING`, is refused with
/// `CHECKPOINT_PENDING` while a checkpoint of the session has pending
/// items, and isn't counted as a write (spec FR-033, ADR 0006).
pub fn run_checkpoint(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
) -> Result<checkpoint::Checkpoint> {
    instruction::ensure_none_pending_to_settle(conn, acting, instruction::Settling::CheckpointRun)?;
    friction::ensure_none_pending(conn, workspace, acting, "open a checkpoint", Retry::Command)?;
    checkpoint::run(conn, workspace, acting)
}

/// A `session close` attempt that met no refusal before the close
/// instructions, for the caller to commit before it reports the outcome:
/// both outcomes change the database.
#[derive(Debug)]
#[must_use = "commit the transaction, then report the outcome with `into_result`"]
pub enum CloseAttempt {
    /// The session closed.
    Closed(Session),
    /// Refused with `INSTRUCTIONS_PENDING` over the close instructions the
    /// session has yet to acknowledge, which the attempt stored as pending.
    Refused(Error),
}

impl CloseAttempt {
    /// The closed session, or the refusal as an error. Call it after the
    /// transaction committed, so a refusal keeps the pending rows it stored.
    pub fn into_result(self) -> Result<Session> {
        match self {
            CloseAttempt::Closed(session) => Ok(session),
            CloseAttempt::Refused(error) => Err(error),
        }
    }
}

/// Closes a session, refusing, in this order (FR-017, FR-040): with
/// `INSTRUCTIONS_PENDING` while any instruction is pending (start, write,
/// or close instructions an earlier attempt stored), with `FRICTION_PENDING`
/// while a friction key is pending in it, with `CHECKPOINT_PENDING` while a
/// checkpoint of it has pending items, with
/// `SESSION_NOT_EMPTY` while it holds any open fog item or unfinished entry,
/// listing each one, and with `INSTRUCTIONS_PENDING` while any close
/// instruction that applies has no acknowledgement since its latest start
/// (see [`instruction::close_due`]).
///
/// The first four refusals return an error, so the caller's transaction
/// rolls the attempt back. The last stores those close instructions as
/// pending in the session (moment `close`) and returns
/// [`CloseAttempt::Refused`] as a value, so the caller commits the pending
/// rows, and nothing else, before it reports the refusal: from then on they
/// hold the session's next close, though not its other writes, and can't be
/// removed or edited until each is acknowledged (ADR 0006).
pub fn close(conn: &Connection, workspace: &Workspace, name: &str) -> Result<CloseAttempt> {
    close_as(conn, workspace, name, None)
}

/// [`close`], whose close instructions `refused` judges when given: whether
/// the attempt was refused over them where it was written, which a replay
/// into a read-only copy takes as a fact. The copy can't judge it again:
/// what it holds of another machine's instruction is as it was when an
/// operation first named it, though that machine may have changed or removed
/// it since.
pub fn close_as(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    refused: Option<bool>,
) -> Result<CloseAttempt> {
    let found = session::find(conn, workspace, name)?;
    if found.state == SessionState::Closed {
        return Err(Error::new(
            ErrorCode::SessionClosed,
            format!("the session '{}' is already closed", found.name),
        ));
    }
    instruction::ensure_none_pending_before_close(conn, &found)?;
    friction::ensure_none_pending(conn, workspace, &found, "close", Retry::Close)?;
    checkpoint::ensure_none_pending(conn, workspace, &found, None, "close", Retry::Close)?;
    let unfinished = unfinished(conn, workspace, &found)?;
    let fog = fog::list_open(conn, workspace, Some(&found.name), None)?;
    if !unfinished.is_empty() || !fog.is_empty() {
        let mut parts = Vec::new();
        if !unfinished.is_empty() {
            let ids: Vec<&str> = unfinished.iter().map(|entry| entry.id.as_str()).collect();
            parts.push(format!("unfinished entries {}", ids.join(", ")));
        }
        if !fog.is_empty() {
            let ids: Vec<&str> = fog.iter().map(|item| item.id.as_str()).collect();
            parts.push(format!("open fog items {}", ids.join(", ")));
        }
        return Err(Error::new(
            ErrorCode::SessionNotEmpty,
            format!(
                "the session '{}' still holds {}; move each unfinished entry to another session or to a done status, and promote each fog item ({}), move it ({}), or dismiss it ({})",
                found.name,
                parts.join(" and "),
                advised_span(
                    "orcnotes fog promote <fog> --workflow <workflow> --status <status> --next-step <text> --next-by <owner>",
                    &[]
                ),
                advised_span("orcnotes fog move <fog> --to-session <session> --reason <text>", &[]),
                advised_span("orcnotes fog dismiss <fog> --reason <text>", &[]),
            ),
        )
        .with_details(json!({"unfinished": unfinished, "fog": fog})));
    }
    let close = match refused {
        Some(false) => Vec::new(),
        _ => instruction::close_due(conn, workspace, &found)?,
    };
    if !close.is_empty() || refused == Some(true) {
        instruction::make_close_pending(conn, &found, &close)?;
        return Ok(CloseAttempt::Refused(instruction::close_pending_error(
            &found, &close, true,
        )));
    }
    let now = crate::clock::now();
    conn.execute(
        "UPDATE sessions SET closed_at = ?2, last_activity_at = ?2 WHERE id = ?1",
        params![found.id, now],
    )?;
    session::record_event(conn, found.id, EventKind::Closed, None, None)?;
    Ok(CloseAttempt::Closed(session::get(conn, found.id)?))
}

fn unfinished(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
) -> Result<Vec<EntrySummary>> {
    entry::list(
        conn,
        workspace,
        &ListFilter {
            session: Some(session.name.clone()),
            ..Default::default()
        },
    )
}

/// One recent version in a session's summary.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecentVersion {
    pub entry: String,
    pub title: String,
    pub version: i64,
    pub written_at: String,
    pub session: String,
    pub changed: Vec<String>,
    /// The entry as this version left it, for text output only: `--json`
    /// leaves it out so the output contract stays as it was.
    #[serde(skip_serializing)]
    pub snapshot: Snapshot,
}

/// What an agent reads when it resumes a session.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionSummary {
    pub session: Session,
    pub unfinished: Vec<EntrySummary>,
    pub waiting_on_human: Vec<EntrySummary>,
    pub fog: Vec<FogItem>,
    pub log_lines: Vec<LogLine>,
    /// The time up to which older log lines may have been removed, when
    /// `log_lines` reach back that far (prune-old-work FR-019).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removed_before: Option<String>,
    pub recent: Vec<RecentVersion>,
    /// The session's open checkpoint, with its items, or `None`.
    pub checkpoint: Option<checkpoint::Checkpoint>,
    /// The friction keys pending in the session, each with the settle
    /// command its policy allows.
    pub pending_friction: Vec<friction::FrictionDue>,
    /// Its unfinished entries whose deadline is near or passed, soonest
    /// first (wake-triggers-deadlines FR-018).
    pub deadlines: Vec<crate::deadline::Upcoming>,
}

/// How many recent versions a summary shows.
pub const RECENT_VERSIONS: i64 = 10;

/// How many recent log lines a summary shows.
pub const RECENT_LOG_LINES: usize = 10;

/// A session's unfinished entries, the entries among them waiting on the
/// human, its fog items (open, then dismissed), its most recent log lines (oldest first), its
/// most recent versions, its open checkpoint, and the friction pending in it.
pub fn summary(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
) -> Result<SessionSummary> {
    let mut stmt = conn.prepare(concat!(
        "SELECT e.number, e.title, v.version, v.written_at, s.name, v.changed, v.snapshot
           FROM entry_versions v
           JOIN entries e ON e.id = v.entry_id
           JOIN sessions s ON s.id = v.session_id
          WHERE e.session_id = ?1 AND (e.deleted_at IS NULL OR NOT ",
        entry_removed!(),
        ")
          ORDER BY v.id DESC LIMIT ?2",
    ))?;
    let rows = stmt.query_map(params![session.id, RECENT_VERSIONS], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, String>(5)?,
            row.get::<_, String>(6)?,
        ))
    })?;
    let mut recent = Vec::new();
    for row in rows {
        let (number, title, version, written_at, acting, changed, snapshot) = row?;
        recent.push(RecentVersion {
            entry: entry_id(number),
            title,
            version,
            written_at,
            session: acting,
            changed: serde_json::from_str(&changed)?,
            snapshot: serde_json::from_str(&snapshot)?,
        });
    }
    let unfinished = unfinished(conn, workspace, session)?;
    let waiting_on_human = unfinished
        .iter()
        .filter(|entry| entry.needs_human)
        .cloned()
        .collect();
    let deadlines = crate::deadline::upcoming(&unfinished);
    let mut log_lines = log::recent(conn, session, RECENT_LOG_LINES + 1)?;
    let all = log_lines.len() <= RECENT_LOG_LINES;
    if !all {
        log_lines.remove(0);
    }
    let removed_before = removal::reached(
        removal::log_removed_before(conn, workspace.id, Some(session.id))?,
        all.then_some(""),
        log_lines.iter().map(|line| line.written_at.as_str()).min(),
    );
    Ok(SessionSummary {
        session: session.clone(),
        deadlines,
        unfinished,
        waiting_on_human,
        fog: fog::list(conn, workspace, Some(&session.name), None)?,
        log_lines,
        removed_before,
        recent,
        checkpoint: checkpoint::open_checkpoint(conn, session)?,
        pending_friction: friction::pending(conn, workspace, session)?,
    })
}

/// Where a session stands, as `session resume` and `session show` print
/// it: the summary, the session's most recent events, newest first, and the
/// instructions pending in it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionView {
    #[serde(flatten)]
    pub summary: SessionSummary,
    pub events: Vec<SessionEvent>,
    pub pending_instructions: Vec<PendingInstruction>,
    /// When the session's context check comes due next (retro-findings
    /// FR-120, FR-121).
    pub context_check: crate::context_check::ContextCheck,
}

/// Reads where `session` stands, writing nothing.
fn view(conn: &Connection, workspace: &Workspace, session: &Session) -> Result<SessionView> {
    Ok(SessionView {
        summary: summary(conn, workspace, session)?,
        events: session::recent_events(conn, session, session::RECENT_EVENTS)?,
        pending_instructions: instruction::pending(conn, session)?,
        context_check: crate::context_check::state(conn, workspace, session)?,
    })
}

/// What an agent reads when it resumes a session: where it stands, this
/// resume's event among its events and this resume's start instructions
/// among those pending, and the harness change the resume recorded, if any.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Resumption {
    #[serde(flatten)]
    pub view: SessionView,
    pub harness_changed: Option<HarnessChange>,
}

/// Resumes a session (see [`session::resume`]) and reads where it stands.
pub fn resume(
    conn: &Connection,
    workspace: &Workspace,
    name: &str,
    harness: Option<&str>,
) -> Result<Resumption> {
    let (resumed, harness_changed) = session::resume(conn, workspace, name, harness)?;
    Ok(Resumption {
        view: view(conn, workspace, &resumed)?,
        harness_changed,
    })
}

/// Reads where the session `name` stands, as [`resume`] does, but writes
/// nothing: no resume event, no harness change, no activity, and no start
/// instruction made pending (spec FR-051). It finds the session as `resume`
/// does, and reads a closed one too, since reading changes nothing.
pub fn show(conn: &Connection, workspace: &Workspace, name: &str) -> Result<SessionView> {
    let found = session::find(conn, workspace, name)?;
    view(conn, workspace, &found)
}
