//! Instructions: global, harness, machine, and workspace layers, each with a
//! cadence that says when it is due, and the instructions view (spec FR-024
//! to FR-027). On connected machines, global and harness instructions apply
//! on every machine, and one can be scoped to one machine; another
//! machine's are kept here from its copy (sync-service phase 5, FR-032 to
//! FR-036). Due instructions stay pending in a session until acknowledged,
//! and hold its writes until then, or, for close instructions a refused close
//! stored, its next close (ADR 0006).

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::machine::MachineRef;
use crate::place;
use crate::renamed::{advised, advised_span, code_span, flag};
use crate::session::{self, Session};
use crate::sync::scope::judged_by_its_writer;
use crate::types::{Reason, StalenessRule, validate_slug};
use crate::workflow_reference::{WorkflowReference, workflow_reference};
use crate::workspace::Workspace;
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{Connection, OptionalExtension, Row, ToSql, params};
use serde::{Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

/// The layer an instruction belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// Every session on the machine.
    Global,
    /// Every session in one harness.
    Harness,
    /// Every session on one machine, in any harness (sync-service phase 5,
    /// FR-032).
    Machine,
    /// Every session in one workspace.
    Workspace,
}

impl Layer {
    pub const ALL: [Layer; 4] = [
        Layer::Global,
        Layer::Harness,
        Layer::Machine,
        Layer::Workspace,
    ];

    /// The JSON and CLI form: `global`, `harness`, `machine`, or
    /// `workspace`.
    pub fn as_str(self) -> &'static str {
        match self {
            Layer::Global => "global",
            Layer::Harness => "harness",
            Layer::Machine => "machine",
            Layer::Workspace => "workspace",
        }
    }

    /// The stored form: a machine instruction is stored as `global` with
    /// its `scope_machine`, so the layer's `CHECK` stays as it is (ADR
    /// 0002's 2026-12-04 note).
    fn stored(self) -> &'static str {
        match self {
            Layer::Machine => "global",
            layer => layer.as_str(),
        }
    }
}

impl fmt::Display for Layer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Layer {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        Layer::ALL
            .into_iter()
            .find(|layer| layer.as_str() == text)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    format!("'{text}' isn't a layer; use global, harness, machine, or workspace"),
                )
            })
    }
}

impl FromSql for Layer {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        value
            .as_str()?
            .parse()
            .map_err(|error| FromSqlError::Other(Box::new(error)))
    }
}

/// When an instruction is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cadence {
    /// When a session starts or resumes.
    Start,
    /// When a session closes, or tries to.
    Close,
    /// Every N writes in a session, for N of at least 1.
    Every(u32),
    /// At the first write at which at least `writes` writes and at least
    /// `within` have passed since it last came due in the session, or, the
    /// first time, since the session's latest start (spec FR-053). Written
    /// `every:<N>/<duration>`, such as `every:10/30m`, and shown with the
    /// duration in `unit`, the unit it was written in, so `every:2/60m`
    /// stays `every:2/60m`.
    EveryWithin {
        writes: u32,
        within: StalenessRule,
        unit: DurationUnit,
    },
}

/// The unit a combined cadence's duration was written in: `s`, `m`, `h`,
/// or `d`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DurationUnit {
    Seconds,
    Minutes,
    Hours,
    Days,
}

impl DurationUnit {
    pub const ALL: [DurationUnit; 4] = [
        DurationUnit::Seconds,
        DurationUnit::Minutes,
        DurationUnit::Hours,
        DurationUnit::Days,
    ];

    /// The suffix it is written with: `s`, `m`, `h`, or `d`.
    pub fn as_str(self) -> &'static str {
        match self {
            DurationUnit::Seconds => "s",
            DurationUnit::Minutes => "m",
            DurationUnit::Hours => "h",
            DurationUnit::Days => "d",
        }
    }

    /// The seconds in one of it.
    pub fn secs(self) -> i64 {
        match self {
            DurationUnit::Seconds => 1,
            DurationUnit::Minutes => 60,
            DurationUnit::Hours => 3_600,
            DurationUnit::Days => 86_400,
        }
    }

    /// The unit `duration`, such as `30m`, is written in.
    fn of(duration: &str) -> Option<DurationUnit> {
        DurationUnit::ALL
            .into_iter()
            .find(|unit| duration.ends_with(unit.as_str()))
    }
}

impl Cadence {
    /// Whether this cadence is due at a moment, for the cadences that depend
    /// on the moment alone: `start` and `close`. An `every:<N>` or
    /// `every:<N>/<duration>` cadence counts from its latest acknowledgement
    /// in the session, so this never finds it due; [`make_pending`] finds it
    /// (retro-findings FR-044, issue #43).
    pub fn is_due(self, moment: Moment) -> bool {
        matches!(
            (self, moment),
            (Cadence::Start, Moment::Start) | (Cadence::Close, Moment::Close)
        )
    }
}

impl fmt::Display for Cadence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Cadence::Start => f.write_str("start"),
            Cadence::Close => f.write_str("close"),
            Cadence::Every(n) => write!(f, "every:{n}"),
            Cadence::EveryWithin {
                writes,
                within,
                unit,
            } => write!(
                f,
                "every:{writes}/{}{}",
                within.secs() / unit.secs(),
                unit.as_str()
            ),
        }
    }
}

impl FromStr for Cadence {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let every = |count: &str| {
            Some(count)
                .filter(|count| !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|count| count.parse::<u32>().ok())
                .filter(|n| *n >= 1)
        };
        let within = |duration: &str| {
            let unit = DurationUnit::of(duration)?;
            crate::clock::parse_duration(duration)
                .and_then(|duration| StalenessRule::from_secs(duration.whole_seconds()).ok())
                .map(|within| (within, unit))
        };
        let parsed = match text {
            "start" => Some(Cadence::Start),
            "close" => Some(Cadence::Close),
            _ => text
                .strip_prefix("every:")
                .and_then(|rest| match rest.split_once('/') {
                    None => every(rest).map(Cadence::Every),
                    Some((count, duration)) => {
                        let (within, unit) = within(duration)?;
                        Some(Cadence::EveryWithin {
                            writes: every(count)?,
                            within,
                            unit,
                        })
                    }
                }),
        };
        parsed.ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "'{text}' isn't a cadence; use start, close, every:<N> with N of at least 1, or every:<N>/<duration> with a duration of at least 1s, such as every:10/30m"
                ),
            )
            .with_details(serde_json::json!({
                "cadence": text,
                "valid": ["start", "close", "every:<N>", "every:<N>/<duration>"],
            }))
        })
    }
}

impl Serialize for Cadence {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl FromSql for Cadence {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        value
            .as_str()?
            .parse()
            .map_err(|error| FromSqlError::Other(Box::new(error)))
    }
}

/// A moment in a session when instructions can be due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// The session started or resumed.
    Start,
    /// The session made a write, bringing its write count to `count`.
    Write { count: i64 },
    /// The session closed, or tried to.
    Close,
}

impl Moment {
    /// The stored and JSON form: `start`, `write`, or `close`.
    pub fn as_str(self) -> &'static str {
        match self {
            Moment::Start => "start",
            Moment::Write { .. } => "write",
            Moment::Close => "close",
        }
    }
}

/// An instruction as agents see it: `{id, layer, harness, cadence, text,
/// scope, owner}`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Instruction {
    #[serde(skip)]
    pub row_id: i64,
    #[serde(skip)]
    pub workspace_id: Option<i64>,
    /// The ID agents type, such as `i3`.
    pub id: String,
    pub layer: Layer,
    /// The harness, set only for the harness layer.
    pub harness: Option<String>,
    pub cadence: Cadence,
    pub text: String,
    /// Which sessions it applies to: its layer, its harness, and the one
    /// machine it applies on, if any (sync-service phase 5, FR-036).
    pub scope: Scope,
    /// The machine that owns it: this machine for its own once this machine
    /// has connected, the other machine for one kept here from that
    /// machine's copy, and none for a workspace instruction or on a machine
    /// that never connected (FR-036).
    pub owner: Option<MachineRef>,
    /// Whether this machine owns it, so it can change here (FR-033).
    #[serde(skip)]
    pub owned_here: bool,
    /// Whether it applies on every machine: a global or harness instruction
    /// with no machine, on a machine that is or was connected (FR-036).
    #[serde(skip)]
    pub everywhere: bool,
    /// Why another machine's instruction kept here doesn't apply here:
    /// `removed`, when the sync service no longer lists its machine, or
    /// `held back`, while its update clashes with this machine's numbers
    /// (review round 1 of #142, L4, L5).
    #[serde(skip)]
    pub not_applied: Option<String>,
    /// Another instruction that says exactly this and applies here too, once
    /// [`mark_copies`] has looked: JSON gives its ID, or null when there's
    /// none, and leaves the field out where nothing has looked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub same_as: Option<Option<SameAs>>,
    /// How it was removed; only a removed instruction carries it, as the
    /// fields `removed_at`, `removed_reason`, and `removed_session`.
    #[serde(flatten)]
    pub removal: Option<Removal>,
}

/// The exact copy of an instruction that [`mark_copies`] names
/// (agent-paper-cuts FR-032). JSON gives its ID alone.
#[derive(Debug, Clone, PartialEq)]
pub struct SameAs {
    pub id: String,
    /// The machine that owns it, when this one doesn't.
    pub owner: Option<MachineRef>,
    pub spare: Spare,
}

impl Serialize for SameAs {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.id)
    }
}

/// Which of two copies to remove: the one with the higher number, as every
/// machine that holds both numbers them alike. So two agents that each take
/// the advice on their own machine never remove both.
#[derive(Debug, Clone, PartialEq)]
pub struct Spare {
    pub id: String,
    pub layer: Layer,
    /// The machine that owns it, the only one where it can be removed, when
    /// this one doesn't.
    pub owner: Option<MachineRef>,
    /// Whether it's pending in an open session of the machine that owns it,
    /// which refuses its removal until it's acknowledged there. False for
    /// another machine's kept here, since that isn't known here.
    pub pending: bool,
}

/// Where the instructions a machine shares apply, as every text that shows
/// them says it (agent-paper-cuts FR-033).
pub const WHERE_THEY_APPLY: &str = "global and harness instructions apply on every connected machine, and those kept to one machine only there";

/// Which sessions an instruction applies to (sync-service phase 5, FR-032):
/// `layer` and `harness` as the instruction has them, and `machine`, the one
/// machine it applies on, for a machine instruction and for one harness on
/// one machine.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scope {
    pub layer: Layer,
    pub harness: Option<String>,
    pub machine: Option<MachineRef>,
}

/// An instruction given a new number when its machine connected, so global
/// and harness instructions and synced workspace ones never share a number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Renumbered {
    pub from: String,
    pub to: String,
}

/// One move [`plan_renumbering`] plans: the instruction's row, the
/// workspace it's in (none for a global or harness one), and its number
/// before and after.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Move {
    row: i64,
    workspace: Option<i64>,
    from: i64,
    to: i64,
}

/// The moves connecting makes (ADR 0003), in order: every global and harness
/// instruction whose number doesn't end in 0 takes the next number above
/// every instruction's that does; then every instruction in the workspaces
/// `sharing` whose number ends in 0 takes the next number in that workspace,
/// above its own and this machine's global and harness numbers, that
/// doesn't. Numbers ending in 0 then belong to this machine's global and
/// harness instructions, which no other machine's slot takes, and no shared
/// workspace holds one. The plan doesn't depend on the slot the service
/// gives, so it can be shown before connecting.
fn moves(conn: &Connection, sharing: &[i64]) -> Result<Vec<Move>> {
    let numbers: Vec<(i64, Option<i64>, i64)> = {
        let mut stmt =
            conn.prepare("SELECT id, workspace_id, number FROM instructions ORDER BY number, id")?;
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    // The numbers as the plan moves them.
    let mut now: BTreeMap<i64, (Option<i64>, i64)> = numbers
        .iter()
        .map(|(row, workspace, number)| (*row, (*workspace, *number)))
        .collect();
    let mut moves = Vec::new();
    for (row, workspace, number) in &numbers {
        if workspace.is_none() && number % 10 != 0 {
            let highest = now.values().map(|(_, n)| *n).max().unwrap_or(0);
            let to = crate::sync::scope::number_after(highest, Some(0))?;
            now.insert(*row, (None, to));
            moves.push(Move {
                row: *row,
                workspace: None,
                from: *number,
                to,
            });
        }
    }
    for (row, workspace, number) in &numbers {
        let Some(workspace) = workspace else {
            continue;
        };
        if !sharing.contains(workspace) || number % 10 != 0 {
            continue;
        }
        let highest = now
            .values()
            .filter(|(w, _)| w.is_none() || *w == Some(*workspace))
            .map(|(_, n)| *n)
            .max()
            .unwrap_or(0);
        let next = crate::sync::scope::number_after(highest, None)?;
        let to = if next % 10 == 0 {
            crate::sync::scope::number_after(next, None)?
        } else {
            next
        };
        now.insert(*row, (Some(*workspace), to));
        moves.push(Move {
            row: *row,
            workspace: Some(*workspace),
            from: *number,
            to,
        });
    }
    Ok(moves)
}

/// What connecting would renumber, sharing the workspaces `sharing`, before
/// anything is changed: for Settings › Sync and `sync connect` to show first.
pub fn plan_renumbering(conn: &Connection, sharing: &[i64]) -> Result<Vec<Renumbered>> {
    Ok(moves(conn, sharing)?
        .into_iter()
        .map(|planned| Renumbered {
            from: format!("i{}", planned.from),
            to: format!("i{}", planned.to),
        })
        .collect())
}

/// Makes the moves [`plan_renumbering`] plans, in `conn`'s transaction, and
/// records each in `instruction_renumbers`, so the old number is refused
/// with a pointer to the new one ([`ensure_current`]). Each instruction keeps
/// its global ID, its acknowledgements, and everything else. The caller
/// backs the database up first.
pub fn renumber_for_sync(conn: &Connection, sharing: &[i64]) -> Result<Vec<Renumbered>> {
    let planned = moves(conn, sharing)?;
    let now = clock::now();
    // Every move first to a number no instruction has, so no two rows meet
    // on the unique index halfway.
    for planned in &planned {
        conn.execute(
            "UPDATE instructions SET number = -id WHERE id = ?1",
            [planned.row],
        )?;
    }
    for planned in &planned {
        conn.execute(
            "UPDATE instructions SET number = ?1 WHERE id = ?2",
            params![planned.to, planned.row],
        )?;
        conn.execute(
            "INSERT INTO instruction_renumbers (workspace_id, from_number, instruction_id, renumbered_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![planned.workspace, planned.from, planned.row, now],
        )?;
    }
    // No machine may number an instruction of a workspace held here at an
    // old global or harness number, which an agent may still use: the
    // workspace's floor rises past the highest, and its snapshot carries it.
    if let Some(highest) = planned
        .iter()
        .filter(|planned| planned.workspace.is_none())
        .map(|planned| planned.from)
        .max()
    {
        conn.execute(
            "UPDATE workspaces SET instruction_floor = MAX(instruction_floor, ?1)
             WHERE received_at IS NULL",
            [highest],
        )?;
    }
    Ok(planned
        .into_iter()
        .map(|planned| Renumbered {
            from: format!("i{}", planned.from),
            to: format!("i{}", planned.to),
        })
        .collect())
}

/// Moves this machine's own global, harness, and machine instructions to
/// the numbers its slot takes (sync-service phase 5, FR-035; the owner's
/// "Number by machine slot"): each whose number doesn't end in the slot and
/// 0 takes the next that does, above every number. Each move is kept in
/// `instruction_renumbers`, so the old number answers
/// `INSTRUCTION_RENUMBERED`, naming the new one. Another machine's
/// instructions kept here keep theirs. The caller backs the database up
/// first.
pub fn renumber_to_slot(conn: &Connection, slot: u8) -> Result<Vec<Renumbered>> {
    let own: Vec<(i64, i64)> = {
        let mut stmt = conn.prepare(
            "SELECT id, number FROM instructions
              WHERE workspace_id IS NULL AND owner_machine IS NULL ORDER BY number, id",
        )?;
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    let moving: Vec<(i64, i64)> = own
        .into_iter()
        .filter(|(_, number)| !crate::sync::scope::in_machine_numbers(*number, slot))
        .collect();
    let mut highest: i64 = conn.query_row(
        "SELECT IFNULL(MAX(number), 0) FROM instructions",
        [],
        |row| row.get(0),
    )?;
    let now = clock::now();
    for (row, _) in &moving {
        conn.execute("UPDATE instructions SET number = -id WHERE id = ?1", [row])?;
    }
    let mut moved = Vec::new();
    for (row, from) in moving {
        let to = crate::sync::scope::machine_number_after(highest, slot)?;
        highest = to;
        conn.execute(
            "UPDATE instructions SET number = ?1 WHERE id = ?2",
            params![to, row],
        )?;
        conn.execute(
            "INSERT INTO instruction_renumbers (workspace_id, from_number, instruction_id, renumbered_at)
             VALUES (NULL, ?1, ?2, ?3)",
            params![from, row, now],
        )?;
        moved.push(Renumbered {
            from: format!("i{from}"),
            to: format!("i{to}"),
        });
    }
    Ok(moved)
}

/// Every instruction connecting renumbered on this machine, from its old
/// number to its number now, in the order it moved.
pub fn renumbered(conn: &Connection) -> Result<Vec<Renumbered>> {
    let mut stmt = conn.prepare(
        "SELECT r.from_number, i.number FROM instruction_renumbers r
         JOIN instructions i ON i.id = r.instruction_id ORDER BY r.id",
    )?;
    let moved = stmt
        .query_map([], |row| {
            Ok(Renumbered {
                from: format!("i{}", row.get::<_, i64>(0)?),
                to: format!("i{}", row.get::<_, i64>(1)?),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(moved)
}

/// Refuses the short ID `i<number>` when connecting renumbered the
/// instruction it named, here, with `INSTRUCTION_RENUMBERED` and the
/// instruction's number now. A move in a workspace counts in that
/// workspace. A global or harness instruction's move counts outside any
/// workspace, and in a workspace only where the old number can still mean
/// it: one this machine held when it renumbered, not one it received from
/// another machine, nor one it made afterwards, whose sessions only ever
/// knew the new numbers. No instruction of a workspace held then ever takes
/// the old number, since its floor rises past it ([`renumber_for_sync`]); a
/// workspace made afterwards has no floor, so another machine may number an
/// instruction there with an old global number, and the number names that
/// instruction. A replay names its rows by global ID, checked before it
/// runs, so it's never refused; a full reference names whatever holds the
/// number now.
pub fn ensure_current(conn: &Connection, number: i64, workspace: Option<i64>) -> Result<()> {
    if crate::sync::scope::replaying() {
        return Ok(());
    }
    // A live instruction that holds the number now, this machine's own or
    // one kept from another machine, wins over a pointer from it: another
    // machine's instruction can take a number this machine's moved off
    // (review round 1 of #142, H1).
    let held: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM instructions
                         WHERE number = ?1 AND removed_at IS NULL
                           AND (workspace_id = ?2 OR workspace_id IS NULL))",
        params![number, workspace],
        |row| row.get(0),
    )?;
    if held {
        return Ok(());
    }
    let moved = moved_to(conn, number, workspace)?;
    match moved {
        Some(now) => Err(renumbered_error(number, now)),
        None => Ok(()),
    }
}

/// Where this machine's own number `number` moved to, when a renumbering
/// moved it, in `workspace` or among global and harness instructions.
pub fn moved_to(conn: &Connection, number: i64, workspace: Option<i64>) -> Result<Option<i64>> {
    let moved: Option<i64> = conn
        .query_row(
            "SELECT i.number FROM instruction_renumbers r
             JOIN instructions i ON i.id = r.instruction_id
             WHERE r.from_number = ?1
               AND (r.workspace_id = ?2
                    OR (r.workspace_id IS NULL
                        AND (?2 IS NULL
                             OR EXISTS (SELECT 1 FROM workspaces w
                                         WHERE w.id = ?2 AND w.received_at IS NULL
                                           AND w.created_at <= r.renumbered_at))))
             ORDER BY r.workspace_id IS NULL LIMIT 1",
            params![number, workspace],
            |row| row.get(0),
        )
        .optional()?;
    Ok(moved)
}

/// The refusal of an old number `number`, now `now`. Connecting moved it,
/// so a global, harness, or synced instruction never shares a number, or,
/// since phase 5 of sync-service, the upgrade moved a global, harness, or
/// machine one to this machine's slot (review round 1 of #142, L2).
pub fn renumbered_error(number: i64, now: i64) -> Error {
    Error::new(
        ErrorCode::InstructionRenumbered,
        format!(
            "i{number} is now i{now}: this machine renumbered it, on connecting to a sync service or on moving its instructions to numbers ending in its slot, so no two instructions share a number; use i{now}"
        ),
    )
    .with_details(serde_json::json!({
        "instruction": format!("i{number}"),
        "now": format!("i{now}"),
    }))
}

/// How an instruction was removed (FR-019).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Removal {
    pub removed_at: String,
    pub removed_reason: String,
    /// The session that removed it; null for a change that named none.
    pub removed_session: Option<String>,
}

impl Instruction {
    /// The scope as text output names it (ADR 0004): `global`, `harness
    /// <name>`, `machine <machine>`, or `workspace`; then, on a connected
    /// machine, `· every machine` for a global or harness one with no
    /// machine, or `· on <machine>` for one harness on one machine; then
    /// `· from <machine>` for another machine's (sync-service FR-036), such
    /// as `harness t3-code · every machine · from MacBook Pro`.
    pub fn layer_label(&self) -> String {
        let mut label = match (&self.layer, &self.harness, &self.scope.machine) {
            (Layer::Harness, Some(harness), _) => format!("harness {harness}"),
            (Layer::Machine, _, Some(machine)) => format!("machine {}", machine.name),
            (layer, _, _) => layer.as_str().to_owned(),
        };
        match (&self.layer, &self.scope.machine) {
            (Layer::Harness, Some(machine)) => label.push_str(&format!(" · on {}", machine.name)),
            (Layer::Global | Layer::Harness, None) if self.everywhere => {
                label.push_str(" · every machine");
            }
            _ => {}
        }
        if !self.owned_here
            && let Some(owner) = &self.owner
        {
            label.push_str(&format!(" · from {}", owner.name));
            if let Some(why) = &self.not_applied {
                label.push_str(&format!(", {why}; not applied"));
            }
        }
        label
    }

    /// Whether it applies on the machine `here` (its global ID, or `None`
    /// on a machine that never connected): it has no machine, or `here` is
    /// its machine (FR-034).
    pub fn applies_on(&self, here: Option<&str>) -> bool {
        self.scope
            .machine
            .as_ref()
            .is_none_or(|machine| Some(machine.id.as_str()) == here)
    }
}

/// The columns [`from_row`] reads, from the `instructions` table unaliased.
macro_rules! columns {
    () => {
        "instructions.id, instructions.layer, instructions.harness, instructions.workspace_id,
         instructions.cadence, instructions.text, instructions.removed_at,
         instructions.removed_reason,
         (SELECT name FROM sessions WHERE sessions.id = instructions.removed_session_id),
         instructions.number, instructions.scope_machine,
         COALESCE((SELECT value FROM sync_state WHERE key = 'machine_name:' || instructions.scope_machine), (SELECT name FROM machines WHERE machines.gid = instructions.scope_machine ORDER BY machines.id DESC LIMIT 1)),
         instructions.owner_machine,
         COALESCE((SELECT value FROM sync_state WHERE key = 'machine_name:' || instructions.owner_machine), (SELECT name FROM machines WHERE machines.gid = instructions.owner_machine ORDER BY machines.id DESC LIMIT 1)),
         (SELECT value FROM sync_state WHERE key = 'this_machine'),
         (SELECT value FROM sync_state WHERE key = 'this_machine_name'),
         (CASE WHEN instructions.owner_machine IS NULL THEN NULL
               WHEN EXISTS (SELECT 1 FROM sync_state
                             WHERE key = 'unlisted_owner:' || instructions.owner_machine)
                 THEN 'removed'
               WHEN EXISTS (SELECT 1 FROM sync_state
                             WHERE key = 'held_instruction:' || instructions.gid)
                 THEN 'held back' END)"
    };
}

/// The `sync_state` key holding this machine's global ID once it has
/// connected, which says which machine instructions apply here, even while
/// the connection is paused (sync-service phase 5, FR-034).
pub const THIS_MACHINE: &str = "this_machine";

/// The SQL that's true of a row that applies on this machine: it has no
/// machine, or its machine is this one.
const APPLIES_HERE: &str = "(scope_machine IS NULL
      OR scope_machine = (SELECT value FROM sync_state WHERE key = 'this_machine'))
     AND NOT (owner_machine IS NOT NULL
              AND (EXISTS (SELECT 1 FROM sync_state WHERE key = 'unlisted_owner:' || owner_machine)
                   OR EXISTS (SELECT 1 FROM sync_state WHERE key = 'held_instruction:' || gid)))";

/// The `sync_state` key saying the sync service no longer lists the
/// machine `owner`, so the instructions kept from it don't apply here
/// (review round 1 of #142, L4).
pub fn unlisted_key(owner: &str) -> String {
    format!("unlisted_owner:{owner}")
}

/// The `sync_state` key saying the kept instruction `gid`'s update is held
/// back, its new number clashing with this machine's, so it doesn't apply
/// here until its machine is updated (review round 1 of #142, L5).
fn held_key(gid: &str) -> String {
    format!("held_instruction:{gid}")
}

/// The layer a row's columns make, as SQL: `machine` for one stored as
/// `global` with a machine.
const LAYER_OF_ROW: &str =
    "(CASE WHEN layer = 'global' AND scope_machine IS NOT NULL THEN 'machine' ELSE layer END)";

const SELECT: &str = concat!("SELECT ", columns!(), " FROM instructions");

/// How many columns [`columns!`] names, so a query that adds its own after
/// them reads those from here.
const COLUMN_COUNT: usize = 17;

const ORDER: &str = "ORDER BY CASE layer WHEN 'global' THEN 0 WHEN 'harness' THEN 1 ELSE 2 END, id";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Instruction> {
    let row_id: i64 = row.get(0)?;
    // `i<N>` names the instruction's number, which a connected machine takes
    // from its slot; for every instruction from before schema 6 it's the row
    // ID (ADR 0003's 2026-12-01 note).
    let number: i64 = row.get(9)?;
    let machine = |id: Option<String>, name: Option<String>| {
        id.map(|id| MachineRef {
            name: name.unwrap_or_else(|| id.clone()),
            id,
        })
    };
    let stored: Layer = row.get(1)?;
    let harness: Option<String> = row.get(2)?;
    let scope_machine = machine(row.get(10)?, row.get(11)?);
    let owner_machine = machine(row.get(12)?, row.get(13)?);
    let this = machine(row.get(14)?, row.get(15)?);
    let layer = match (stored, &scope_machine) {
        (Layer::Global, Some(_)) => Layer::Machine,
        (layer, _) => layer,
    };
    let owned_here = owner_machine.is_none();
    let everywhere = this.is_some()
        && matches!(layer, Layer::Global | Layer::Harness)
        && scope_machine.is_none();
    Ok(Instruction {
        row_id,
        id: format!("i{number}"),
        layer,
        harness: harness.clone(),
        scope: Scope {
            layer,
            harness,
            machine: scope_machine,
        },
        owner: match layer {
            Layer::Workspace => None,
            _ if owned_here => this,
            _ => owner_machine,
        },
        owned_here,
        everywhere,
        not_applied: row.get(16)?,
        same_as: None,
        workspace_id: row.get(3)?,
        cadence: row.get(4)?,
        text: row.get(5)?,
        removal: match row.get::<_, Option<String>>(6)? {
            Some(removed_at) => Some(Removal {
                removed_at,
                removed_reason: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
                removed_session: row.get(8)?,
            }),
            None => None,
        },
    })
}

fn query(conn: &Connection, filter: &str, params: &[&dyn ToSql]) -> Result<Vec<Instruction>> {
    let mut stmt = conn.prepare(&format!("{SELECT} WHERE {filter} {ORDER}"))?;
    let rows = stmt.query_map(params, from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Parses an instruction ID such as `i3` into its number.
pub fn parse_id(text: &str) -> Result<i64> {
    text.strip_prefix('i')
        .filter(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|number| number.parse::<i64>().ok())
        .filter(|number| *number >= 1)
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidInput,
                format!("'{text}' isn't an instruction ID; use one such as i3"),
            )
        })
}

fn not_found(id: &str) -> Error {
    Error::new(
        ErrorCode::InstructionNotFound,
        format!(
            "no instruction is {id} here; run {}",
            advised_span("orcnotes instructions list", &[])
        ),
    )
}

/// Finds a live instruction by ID, treating another workspace's instruction
/// as missing and refusing a removed one, which can't change again.
pub fn get(conn: &Connection, id: &str, workspace: Option<&Workspace>) -> Result<Instruction> {
    let number = parse_id(id)?;
    ensure_current(conn, number, workspace.map(|workspace| workspace.id))?;
    get_number(conn, number, workspace)
}

/// [`get`] by number, without refusing a number connecting renumbered: for a
/// full reference, which names whatever holds the number now.
pub fn get_number(
    conn: &Connection,
    number: i64,
    workspace: Option<&Workspace>,
) -> Result<Instruction> {
    let instruction = get_even_removed(conn, number, workspace)?;
    if let Some(removal) = &instruction.removal {
        let id = &instruction.id;
        return Err(Error::new(
            ErrorCode::InstructionNotFound,
            format!(
                "{id} was removed ({}), so it can't change; run {} to see removed instructions, or add a new one",
                removal.removed_reason,
                advised_span("orcnotes instructions list --removed", &[])
            ),
        ));
    }
    Ok(instruction)
}

/// The instruction of row `row`, removed or not: a number alone can name
/// both a workspace's and a global one.
pub(crate) fn of_row(conn: &Connection, row: i64) -> Result<Instruction> {
    Ok(conn.query_row(&format!("{SELECT} WHERE id = ?1"), [row], from_row)?)
}

/// [`get_number`], giving a removed instruction too.
pub(crate) fn get_even_removed(
    conn: &Connection,
    number: i64,
    workspace: Option<&Workspace>,
) -> Result<Instruction> {
    let id = format!("i{number}");
    let id = id.as_str();
    // Workspace instructions are numbered per workspace: this workspace's
    // comes before a global or harness one of the same number.
    let instruction = conn
        .query_row(
            &format!(
                "{SELECT} WHERE number = ?1 AND (workspace_id = ?2 OR workspace_id IS NULL)
                 ORDER BY workspace_id IS NULL LIMIT 1"
            ),
            rusqlite::params![number, workspace.map(|workspace| workspace.id)],
            from_row,
        )
        .optional()?
        .ok_or_else(|| not_found(id))?;
    if instruction.layer == Layer::Workspace
        && instruction.workspace_id != workspace.map(|workspace| workspace.id)
    {
        return Err(not_found(id));
    }
    Ok(instruction)
}

fn validate_text(text: &str) -> Result<&str> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "an instruction's text can't be empty",
        ));
    }
    Ok(text)
}

/// Adds an instruction, recording an `added` event made by `acting`, if any.
/// The harness layer needs a harness, the workspace layer a workspace, and
/// no other layer takes a harness. An exact copy of one that applies here is
/// refused ([`ensure_no_copy`]). [`add_scoped`] adds one for one machine.
pub fn add(
    conn: &Connection,
    layer: Layer,
    harness: Option<&str>,
    workspace: Option<&Workspace>,
    cadence: Cadence,
    text: &str,
    acting: Option<&Session>,
) -> Result<Instruction> {
    add_scoped(conn, layer, harness, None, workspace, cadence, text, acting)
}

/// Refuses a machine the layer doesn't take, or a machine layer without one,
/// with `INVALID_INPUT` (sync-service FR-032): `--layer machine` needs
/// `--machine`, the harness layer takes one for one harness on one machine,
/// and the global and workspace layers take none. Run before the machine's
/// name is looked up, so the flags' shape is refused first.
pub fn check_scope(layer: Layer, harness: Option<&str>, machine: bool) -> Result<()> {
    match (layer, machine) {
        (Layer::Machine, false) => Err(Error::new(
            ErrorCode::InvalidInput,
            "a machine instruction needs its machine; give --machine <name>",
        )),
        (Layer::Machine, true) if harness.is_some() => Err(Error::new(
            ErrorCode::InvalidInput,
            "a machine instruction takes no harness; for one harness on one machine use --layer harness --harness <harness> --machine <name>",
        )),
        (Layer::Global, true) => Err(Error::new(
            ErrorCode::InvalidInput,
            "a global instruction applies on every machine, so it takes no --machine; use --layer machine --machine <name> for one machine, or drop --machine",
        )),
        (Layer::Workspace, true) => Err(Error::new(
            ErrorCode::InvalidInput,
            "a workspace instruction applies in its workspace on every machine, so it takes no --machine; drop --machine, or use --layer machine --machine <name> for every session on one machine",
        )),
        _ => Ok(()),
    }
}

/// [`add`], scoped to the machine `machine` names by its global ID: a
/// machine instruction, or a harness one for one harness on that machine
/// (sync-service FR-032). The caller has checked the machine is one this
/// machine knows.
#[allow(clippy::too_many_arguments)]
pub fn add_scoped(
    conn: &Connection,
    layer: Layer,
    harness: Option<&str>,
    machine: Option<&str>,
    workspace: Option<&Workspace>,
    cadence: Cadence,
    text: &str,
    acting: Option<&Session>,
) -> Result<Instruction> {
    let text = validate_text(text)?;
    check_scope(layer, harness, machine.is_some())?;
    let (harness, workspace_id) = match layer {
        Layer::Harness => {
            let harness = harness.ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    "a harness instruction needs a harness; give --harness <harness>",
                )
            })?;
            crate::harness::check(conn, harness)?;
            (Some(harness), None)
        }
        Layer::Global | Layer::Workspace if harness.is_some() => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!("a {layer} instruction takes no harness; use --layer harness"),
            ));
        }
        Layer::Global | Layer::Machine => (None, None),
        Layer::Workspace => {
            let workspace = workspace.ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    "a workspace instruction needs a workspace; run it in a repository or give --workspace",
                )
            })?;
            (None, Some(workspace.id))
        }
    };
    // Two machines may each add it before they hear of each other, and
    // releases to 0.11.0 add it twice, so a copy takes both.
    judged_by_its_writer(|| {
        let same = [&layer.stored() as &dyn ToSql, &harness, &machine];
        ensure_no_copy(conn, same, workspace_id, cadence, text)
    })?;
    conn.execute(
        "INSERT INTO instructions
             (layer, harness, workspace_id, cadence, text, created_at, updated_at, scope_machine)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7)",
        params![
            layer.stored(),
            harness,
            workspace_id,
            cadence.to_string(),
            text,
            clock::now(),
            machine
        ],
    )?;
    let added = conn.query_row(
        &format!("{SELECT} WHERE id = ?1"),
        [conn.last_insert_rowid()],
        from_row,
    )?;
    record_event(
        conn,
        &Event {
            instruction: &added,
            kind: "added",
            old: None,
            new: Some(&added),
            reason: None,
            details: cadence_start(conn, &added, acting)?,
            acting,
        },
    )?;
    Ok(added)
}

/// What an `INSTRUCTION_EXISTS` refusal says to do comes after this, so
/// `friction settle` puts there what has to come before it.
pub(crate) const DONT_ADD: &str = "so don't add it again: ";

/// When the instruction `id`, pending in an open session, can be edited or
/// removed ([`ensure_not_pending_in_open_sessions`]). It names `id`, since a
/// copy of it or a pending friction key may be named just before.
pub fn once_acknowledged(id: &str) -> String {
    format!("once each open session {id} is pending in has acknowledged it")
}

/// Refuses to add the instruction these six parts make when a live one that
/// applies here has all six, with `INSTRUCTION_EXISTS` naming it and its
/// machine (agent-paper-cuts FR-030). `place` holds its stored layer, its
/// harness, and its one machine.
///
/// Each part is compared as it's stored, and nothing looser (FR-031). A text
/// is stored without the space around it and a cadence in its written form,
/// so `every:010` is `every:10`; but `every:10/30m` and `every:10/1800s` are
/// stored, and shown, as two cadences, and so are two instructions.
fn ensure_no_copy(
    conn: &Connection,
    place: [&dyn ToSql; 3],
    workspace_id: Option<i64>,
    cadence: Cadence,
    text: &str,
) -> Result<()> {
    let [layer, harness, machine] = place;
    let copies = query(
        conn,
        &format!(
            "layer = ?1 AND harness IS ?2 AND scope_machine IS ?3 AND workspace_id IS ?4
             AND cadence = ?5 AND text = ?6 AND {APPLIES_HERE} AND removed_at IS NULL"
        ),
        &[
            layer,
            harness,
            machine,
            &workspace_id,
            &cadence.to_string(),
            &text,
        ],
    )?;
    // One of this machine's own, if any, since that one can change here.
    let own = copies.iter().find(|copy| copy.owned_here);
    let Some(copy) = own.or(copies.first()) else {
        return Ok(());
    };
    let (from, there) = match &copy.owner {
        Some(owner) if !copy.owned_here => (
            format!(" from {}", owner.name),
            format!(" on {}", owner.name),
        ),
        Some(_) => (" from this machine".to_owned(), String::new()),
        None => Default::default(),
    };
    let edit = || match copy.layer {
        Layer::Workspace => advised_span(
            "orcnotes instructions edit {} --text <text> --session <name>",
            &[&copy.id],
        ),
        _ => advised_span("orcnotes instructions edit {} --text <text>", &[&copy.id]),
    };
    let edit = if there.is_empty() {
        edit()
    } else {
        crate::place::elsewhere(edit)
    };
    // Its edit is refused until then. What it waits for on another machine
    // isn't known here, and the refusal there says it.
    let once = if copy.owned_here && !open_sessions_pending(conn, copy)?.is_empty() {
        format!(", {},", once_acknowledged(&copy.id))
    } else {
        String::new()
    };
    let id = &copy.id;
    Err(Error::new(
        ErrorCode::InstructionExists,
        format!(
            "{id}{from} is this instruction already, with the same layer, harness, machine, workspace, cadence, and text, and it applies here, {DONT_ADD}follow {id}, or{once} change what it says with {edit}{there}"
        ),
    )
    .with_details(serde_json::json!({"instruction": id, "machine": copy.owner})))
}

/// Changes an instruction's text, cadence, or both, recording an `edited`
/// event with the old and new text and cadence, made by `acting`, if any.
pub fn edit(
    conn: &Connection,
    id: &str,
    workspace: Option<&Workspace>,
    text: Option<&str>,
    cadence: Option<Cadence>,
    acting: Option<&Session>,
) -> Result<Instruction> {
    edit_scoped(conn, id, workspace, text, cadence, None, acting)
}

/// How `instructions edit` changes an instruction's machine (sync-service
/// FR-032).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rescope<'a> {
    /// Applies on the one machine this global ID names (`--machine`).
    Machine(&'a str),
    /// Applies on every machine again (`--any-machine`).
    AnyMachine,
}

/// Refuses a change to `instruction` when another machine owns it, with
/// `INSTRUCTION_ON_OTHER_MACHINE` naming that machine (sync-service FR-033).
fn ensure_owned_here(instruction: &Instruction, verb: &str, flags: &str) -> Result<()> {
    if instruction.owned_here {
        return Ok(());
    }
    let machine = instruction
        .owner
        .as_ref()
        .map_or("another machine", |owner| owner.name.as_str());
    Err(Error::new(
        ErrorCode::InstructionOnOtherMachine,
        format!(
            "{} is {machine}'s instruction, kept here from its copy, so it changes only on {machine}; run {} there",
            instruction.id,
            place::elsewhere(|| advised_span(
                "orcnotes instructions {+} {} {+}",
                &[&verb, &instruction.id, &flags]
            )),
        ),
    )
    .with_details(serde_json::json!({
        "instruction": instruction.id,
        "machine": instruction.owner,
    })))
}

/// [`edit`], also rescoping a global or harness instruction to one machine,
/// or back to every machine, with `rescope` (sync-service FR-032). Another
/// machine's instruction is refused with `INSTRUCTION_ON_OTHER_MACHINE`.
pub fn edit_scoped(
    conn: &Connection,
    id: &str,
    workspace: Option<&Workspace>,
    text: Option<&str>,
    cadence: Option<Cadence>,
    rescope: Option<Rescope<'_>>,
    acting: Option<&Session>,
) -> Result<Instruction> {
    let instruction = get(conn, id, workspace)?;
    if !instruction.owned_here {
        // The same change, as it runs on the owning machine (review round 1
        // of #142, L3).
        let mut flags = String::new();
        if let Some(text) = text {
            flags.push_str(&format!(" {}", flag("text", text)));
        }
        if let Some(cadence) = cadence {
            flags.push_str(&format!(" {}", flag("cadence", &cadence.to_string())));
        }
        match rescope {
            Some(Rescope::Machine(gid)) => {
                let name: String = conn
                    .query_row(
                        "SELECT name FROM machines WHERE gid = ?1 ORDER BY id DESC LIMIT 1",
                        [gid],
                        |row| row.get(0),
                    )
                    .optional()?
                    .unwrap_or_else(|| gid.to_owned());
                flags.push_str(&format!(" {}", flag("machine", &name)));
            }
            Some(Rescope::AnyMachine) => flags.push_str(" --any-machine"),
            None => {}
        }
        ensure_owned_here(&instruction, "edit", &flags)?;
    }
    if text.is_none() && cadence.is_none() && rescope.is_none() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "give new text, a new cadence, a machine with --machine, or --any-machine",
        ));
    }
    if rescope.is_some() && instruction.layer == Layer::Workspace {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{} is a workspace instruction, which applies in its workspace on every machine, so --machine and --any-machine don't change it",
                instruction.id
            ),
        ));
    }
    let text = text.map(validate_text).transpose()?;
    let old_machine = instruction.scope.machine.as_ref().map(|m| m.id.as_str());
    let new_machine = match rescope {
        Some(Rescope::Machine(machine)) => Some(machine),
        Some(Rescope::AnyMachine) => None,
        None => old_machine,
    };
    if text.is_none_or(|text| text == instruction.text)
        && cadence.is_none_or(|cadence| cadence == instruction.cadence)
        && new_machine == old_machine
    {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "{} already has this text, cadence, and machine; nothing changed",
                instruction.id
            ),
        )
        .with_details(serde_json::json!({"instruction": instruction.id})));
    }
    ensure_not_pending_in_open_sessions(conn, &instruction, "edit")?;
    conn.execute(
        "UPDATE instructions SET text = COALESCE(?2, text), cadence = COALESCE(?3, cadence),
                updated_at = ?4, scope_machine = ?5 WHERE id = ?1",
        params![
            instruction.row_id,
            text,
            cadence.map(|cadence| cadence.to_string()),
            clock::now(),
            new_machine
        ],
    )?;
    let edited = conn.query_row(
        &format!("{SELECT} WHERE id = ?1"),
        [instruction.row_id],
        from_row,
    )?;
    let mut details = if edited.cadence == instruction.cadence {
        None
    } else {
        cadence_start(conn, &edited, acting)?
    };
    if new_machine != old_machine {
        let details = details.get_or_insert_with(|| serde_json::json!({}));
        details["machine"] = serde_json::json!({"from": old_machine, "to": new_machine});
    }
    record_event(
        conn,
        &Event {
            instruction: &edited,
            kind: "edited",
            old: Some(&instruction),
            new: Some(&edited),
            reason: None,
            details,
            acting,
        },
    )?;
    Ok(edited)
}

/// Removes an instruction: marks it removed with its reason and `acting`,
/// keeping its ID, so it is never due again. An instruction pending in any
/// open session is refused with `INSTRUCTIONS_PENDING` (see
/// [`ensure_not_pending_in_open_sessions`]), so removing it can't stand in
/// for acknowledging it. Any pending rows left can then belong only to
/// closed or deleted sessions, from data written before that rule; they are
/// cleared, and the `removed` event lists those sessions (usually none).
/// Returns the removed instruction.
pub fn remove(
    conn: &Connection,
    id: &str,
    workspace: Option<&Workspace>,
    reason: &Reason,
    acting: Option<&Session>,
) -> Result<Instruction> {
    let instruction = get(conn, id, workspace)?;
    ensure_owned_here(
        &instruction,
        "remove",
        &format!(" {}", flag("reason", reason.as_str())),
    )?;
    ensure_not_pending_in_open_sessions(conn, &instruction, "remove")?;
    let pending_in: Vec<String> = {
        let mut stmt = conn.prepare(
            "SELECT s.name FROM pending_instructions p JOIN sessions s ON s.id = p.session_id
              WHERE p.instruction_id = ?1 ORDER BY s.name",
        )?;
        stmt.query_map([instruction.row_id], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    conn.execute(
        "DELETE FROM pending_instructions WHERE instruction_id = ?1",
        [instruction.row_id],
    )?;
    let now = clock::now();
    conn.execute(
        "UPDATE instructions SET removed_at = ?2, removed_reason = ?3, removed_session_id = ?4,
                updated_at = ?2 WHERE id = ?1",
        params![
            instruction.row_id,
            now,
            reason.as_str(),
            acting.map(|acting| acting.id)
        ],
    )?;
    let removed = conn.query_row(
        &format!("{SELECT} WHERE id = ?1"),
        [instruction.row_id],
        from_row,
    )?;
    record_event(
        conn,
        &Event {
            instruction: &removed,
            kind: "removed",
            old: Some(&instruction),
            new: None,
            reason: Some(reason),
            details: Some(serde_json::json!({ "sessions": pending_in })),
            acting,
        },
    )?;
    Ok(removed)
}

/// Refuses to `verb` (`edit` or `remove`) an instruction while it is pending
/// in any open, non-deleted session of any workspace, with
/// `INSTRUCTIONS_PENDING` naming each session: an agent acknowledges a due
/// instruction, and can't make it stop being due by changing it (spec
/// FR-016, FR-019). Called before the change, which the pending rows it
/// reads don't depend on.
fn ensure_not_pending_in_open_sessions(
    conn: &Connection,
    instruction: &Instruction,
    verb: &str,
) -> Result<()> {
    let sessions = open_sessions_pending(conn, instruction)?;
    if sessions.is_empty() {
        return Ok(());
    }
    let listed: Vec<String> = sessions
        .iter()
        .map(|(name, workspace)| format!("{name} (workspace '{workspace}')"))
        .collect();
    let id = &instruction.id;
    // One command for every session listed, so it names no workspace.
    let ack = crate::place::elsewhere(|| {
        advised_span("orcnotes instructions ack {} --session <name>", &[&id])
    });
    Err(Error::new(
        ErrorCode::InstructionsPending,
        format!(
            "{id} is pending in the open {} {}, and an instruction that is due is acknowledged, not changed; do what it says and run {} in each session's workspace first, then {verb} it",
            if sessions.len() == 1 { "session" } else { "sessions" },
            listed.join(", "),
            ack,
        ),
    )
    .with_details(serde_json::json!({
        "instruction": id,
        "sessions": sessions
            .iter()
            .map(|(name, workspace)| serde_json::json!({"name": name, "workspace": workspace}))
            .collect::<Vec<_>>(),
    })))
}

/// The open, non-deleted sessions `instruction` is pending in, each with its
/// workspace.
fn open_sessions_pending(
    conn: &Connection,
    instruction: &Instruction,
) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT s.name, w.name FROM pending_instructions p
           JOIN sessions s ON s.id = p.session_id
           JOIN workspaces w ON w.id = s.workspace_id
          WHERE p.instruction_id = ?1 AND s.closed_at IS NULL AND s.deleted_at IS NULL
          ORDER BY w.name, s.name",
    )?;
    let sessions = stmt.query_map([instruction.row_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(sessions.collect::<rusqlite::Result<_>>()?)
}

/// The key, in the details of the `added` or `edited` event that gave an
/// instruction an `every:<N>/<duration>` cadence, of each open session's
/// write count at that moment, by session row: before the instruction
/// first comes due in a session that was open then, its writes count from
/// there ([`due_within`]). It is bookkeeping no read shows.
const SESSION_WRITE_COUNTS: &str = "session_write_counts";

/// The details of the event that gives `instruction` its cadence: for an
/// `every:<N>` or `every:<N>/<duration>` cadence, the write count of each open session it
/// can apply to (every open session, or the workspace's for a workspace
/// instruction), under [`SESSION_WRITE_COUNTS`]; for any other cadence,
/// none. The adding or editing command is itself a session write of
/// `acting`, counted after its work, so that session's count is recorded as
/// the count after it: the instruction then waits N writes after the
/// command, as it does in a session the command didn't act in.
fn cadence_start(
    conn: &Connection,
    instruction: &Instruction,
    acting: Option<&Session>,
) -> Result<Option<serde_json::Value>> {
    if !matches!(
        instruction.cadence,
        Cadence::Every(_) | Cadence::EveryWithin { .. }
    ) {
        return Ok(None);
    }
    let mut stmt = conn.prepare(
        "SELECT s.id, s.write_count FROM sessions s
           JOIN instructions i ON i.id = ?1
          WHERE s.closed_at IS NULL AND s.deleted_at IS NULL
            AND (i.workspace_id IS NULL OR s.workspace_id = i.workspace_id)",
    )?;
    let counts: serde_json::Map<String, serde_json::Value> = stmt
        .query_map([instruction.row_id], |row| {
            let session: i64 = row.get(0)?;
            let count: i64 = row.get(1)?;
            let after = if acting.is_some_and(|acting| acting.id == session) {
                count + 1
            } else {
                count
            };
            Ok((session.to_string(), after.into()))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Some(serde_json::json!({ SESSION_WRITE_COUNTS: counts })))
}

/// One change to an instruction, for `instruction_events` (ADR 0005).
struct Event<'a> {
    instruction: &'a Instruction,
    /// `added`, `edited`, or `removed`.
    kind: &'static str,
    old: Option<&'a Instruction>,
    new: Option<&'a Instruction>,
    reason: Option<&'a Reason>,
    details: Option<serde_json::Value>,
    acting: Option<&'a Session>,
}

fn record_event(conn: &Connection, event: &Event<'_>) -> Result<()> {
    conn.execute(
        "INSERT INTO instruction_events
             (instruction_id, kind, old_text, new_text, old_cadence, new_cadence, reason,
              details, session_id, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            event.instruction.row_id,
            event.kind,
            event.old.map(|old| old.text.as_str()),
            event.new.map(|new| new.text.as_str()),
            event.old.map(|old| old.cadence.to_string()),
            event.new.map(|new| new.cadence.to_string()),
            event.reason.map(Reason::as_str),
            event.details.as_ref().map(|details| details.to_string()),
            event.acting.map(|acting| acting.id),
            clock::now()
        ],
    )?;
    Ok(())
}

/// Records an `added` event, made by no session, for each instruction of a
/// workspace `orcnotes init` just created from the baseline or a copy.
pub(crate) fn record_added_in_workspace(conn: &Connection, workspace_id: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO instruction_events (instruction_id, kind, new_text, new_cadence, at)
         SELECT id, 'added', text, cadence, ?2 FROM instructions WHERE workspace_id = ?1",
        params![workspace_id, clock::now()],
    )?;
    Ok(())
}

/// Lists the global instructions, the harness instructions (all, or only
/// `harness`'s), and `workspace`'s, optionally of one layer; ordered global,
/// harness, workspace, then by ID. It lists live instructions, or only
/// removed ones with `removed`.
pub fn list(
    conn: &Connection,
    workspace: Option<&Workspace>,
    layer: Option<Layer>,
    harness: Option<&str>,
    removed: bool,
) -> Result<Vec<Instruction>> {
    if let Some(harness) = harness {
        crate::harness::check(conn, harness)?;
    }
    listed(conn, workspace, layer, harness, removed)
}

/// [`list`] over another machine's read-only copy: the caller has checked
/// `harness` against this machine, which accepts every harness the copy's
/// machine does and more, so this checks only its shape. The copy holds
/// only its own machine's registrations, so checking against it would
/// refuse a harness this machine accepts (review round 1 of #205).
pub fn list_in_copy(
    conn: &Connection,
    workspace: Option<&Workspace>,
    layer: Option<Layer>,
    harness: Option<&str>,
    removed: bool,
) -> Result<Vec<Instruction>> {
    if let Some(harness) = harness {
        crate::harness::validate_id(harness)?;
    }
    listed(conn, workspace, layer, harness, removed)
}

fn listed(
    conn: &Connection,
    workspace: Option<&Workspace>,
    layer: Option<Layer>,
    harness: Option<&str>,
    removed: bool,
) -> Result<Vec<Instruction>> {
    query(
        conn,
        &format!(
            "(layer = 'global'
               OR (layer = 'harness' AND (?1 IS NULL OR harness = ?1))
               OR (layer = 'workspace' AND workspace_id = ?2))
             AND (?3 IS NULL OR {LAYER_OF_ROW} = ?3)
             AND (removed_at IS NOT NULL) = ?4"
        ),
        &[
            &harness,
            &workspace.map(|workspace| workspace.id),
            &layer.map(Layer::as_str),
            &removed,
        ],
    )
}

/// Marks each of `listed` that is live, applies here, and has an exact copy
/// that is and does too, as [`ensure_no_copy`] compares them, with the copy
/// ([`Instruction::same_as`], agent-paper-cuts FR-032). Of several copies the
/// one with the lowest number is the one to keep: each other names it, and it
/// names the next. The mark only advises: both stay due, pending, and
/// acknowledged each on its own.
///
/// In the read-only copy of the machine `copy_of`, a global ID, only that
/// machine's own are compared, those with no machine and those kept to it.
/// What it kept from others is there as it was when a session last acted
/// under it, even one removed since, and the advice would then remove the only
/// one left.
pub fn mark_copies(
    conn: &Connection,
    listed: &mut [Instruction],
    copy_of: Option<&str>,
) -> Result<()> {
    let mut here = match copy_of {
        None => query(conn, &format!("{APPLIES_HERE} AND removed_at IS NULL"), &[])?,
        Some(machine) => query(
            conn,
            "(scope_machine IS NULL OR scope_machine = ?1)
             AND owner_machine IS NULL AND removed_at IS NULL",
            &[&machine],
        )?,
    };
    here.sort_by_key(|it| parse_id(&it.id).unwrap_or(i64::MAX));
    let mut copies: BTreeMap<_, Vec<&Instruction>> = BTreeMap::new();
    for instruction in &here {
        copies
            .entry(stored(instruction))
            .or_default()
            .push(instruction);
    }
    let theirs = |it: &Instruction| it.owner.clone().filter(|_| !it.owned_here);
    for instruction in listed {
        let same = copies
            .get(&stored(instruction))
            .map_or(&[][..], Vec::as_slice);
        // One that doesn't apply here isn't among them, though a copy of it
        // may be.
        let at = same.iter().position(|it| it.row_id == instruction.row_id);
        let other = at.and_then(|at| same.get(usize::from(at == 0)));
        let Some(other) = other else {
            instruction.same_as = Some(None);
            continue;
        };
        let spare = if at == Some(0) { *other } else { &*instruction };
        let pending = spare.owned_here && !open_sessions_pending(conn, spare)?.is_empty();
        instruction.same_as = Some(Some(SameAs {
            id: other.id.clone(),
            owner: theirs(other),
            spare: Spare {
                id: spare.id.clone(),
                layer: spare.layer,
                owner: theirs(spare),
                pending,
            },
        }));
    }
    Ok(())
}

/// The parts two copies share, as they're stored, for [`mark_copies`].
fn stored(instruction: &Instruction) -> impl Ord + use<> {
    let machine = instruction.scope.machine.as_ref();
    (
        instruction.layer.as_str(),
        instruction.harness.clone(),
        machine.map(|machine| machine.id.clone()),
        instruction.workspace_id,
        instruction.cadence.to_string(),
        instruction.text.clone(),
    )
}

/// The live instructions that apply to a session in `workspace` and
/// `harness` on this machine: the global ones, `harness`'s, and
/// `workspace`'s, this machine's own and other machines' alike, each with no
/// machine or with this one (sync-service FR-034), ordered by layer then ID.
/// A removed instruction never applies, so it is never due.
pub fn applicable(
    conn: &Connection,
    workspace: Option<&Workspace>,
    harness: Option<&str>,
) -> Result<Vec<Instruction>> {
    if let Some(harness) = harness {
        validate_slug(harness, "harness")?;
    }
    query(
        conn,
        &format!(
            "(layer = 'global'
               OR (layer = 'harness' AND harness = ?1)
               OR (layer = 'workspace' AND workspace_id = ?2))
             AND {APPLIES_HERE}
             AND removed_at IS NULL"
        ),
        &[&harness, &workspace.map(|workspace| workspace.id)],
    )
}

/// The live global, harness, and machine instructions this database holds
/// that apply to a session in `harness` on the machine `machine` (its global
/// ID, or `None` for a machine that never connected), ordered by layer then
/// ID: for another machine's session read from its copy (the track
/// `session-overview-harness`, FR-020). Instructions kept from a machine the
/// sync service no longer lists, or whose update is held back, don't apply.
pub fn applicable_on(
    conn: &Connection,
    harness: &str,
    machine: Option<&str>,
) -> Result<Vec<Instruction>> {
    validate_slug(harness, "harness")?;
    let mut instructions = query(
        conn,
        "(layer = 'global' OR (layer = 'harness' AND harness = ?1))
         AND NOT (owner_machine IS NOT NULL
                  AND (EXISTS (SELECT 1 FROM sync_state WHERE key = 'unlisted_owner:' || owner_machine)
                       OR EXISTS (SELECT 1 FROM sync_state WHERE key = 'held_instruction:' || gid)))
         AND removed_at IS NULL",
        &[&harness],
    )?;
    instructions.retain(|instruction| instruction.applies_on(machine));
    instructions.sort_by_key(|instruction| match instruction.layer {
        Layer::Global => 0,
        Layer::Harness => 1,
        Layer::Machine => 2,
        Layer::Workspace => 3,
    });
    Ok(instructions)
}

/// The instructions due at a moment in a session in `workspace` and
/// `harness` (FR-026).
pub fn due(
    conn: &Connection,
    workspace: &Workspace,
    harness: &str,
    moment: Moment,
) -> Result<Vec<Instruction>> {
    let mut instructions = applicable(conn, Some(workspace), Some(harness))?;
    instructions.retain(|instruction| instruction.cadence.is_due(moment));
    Ok(instructions)
}

/// What `orcnotes instructions` prints: the instructions that apply, grouped
/// by layer, and the workspace's live workflow reference (FR-027).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InstructionsView {
    pub global: Vec<Instruction>,
    pub harness: Vec<Instruction>,
    /// The machine instructions for this machine (sync-service FR-032).
    pub machine: Vec<Instruction>,
    pub workspace: Vec<Instruction>,
    /// Other machines' instructions kept here that would apply but don't:
    /// their machine was removed from the sync service, or their update is
    /// held back (review round 1 of #142, L4, L5).
    pub not_applied: Vec<Instruction>,
    pub workflows: Vec<WorkflowReference>,
}

/// The instructions view for a session, or for a harness when `harness` is
/// given without a session. With no harness, the harness list is empty.
pub fn view(
    conn: &Connection,
    workspace: &Workspace,
    harness: Option<&str>,
) -> Result<InstructionsView> {
    let mut view = InstructionsView {
        global: Vec::new(),
        harness: Vec::new(),
        machine: Vec::new(),
        workspace: Vec::new(),
        not_applied: query(
            conn,
            "(layer = 'global' OR (layer = 'harness' AND harness = ?1))
             AND (scope_machine IS NULL
                  OR scope_machine = (SELECT value FROM sync_state WHERE key = 'this_machine'))
             AND owner_machine IS NOT NULL AND removed_at IS NULL
             AND (EXISTS (SELECT 1 FROM sync_state WHERE key = 'unlisted_owner:' || owner_machine)
                  OR EXISTS (SELECT 1 FROM sync_state WHERE key = 'held_instruction:' || gid))",
            &[&harness],
        )?,
        workflows: workflow_reference(conn, workspace)?,
    };
    for instruction in applicable(conn, Some(workspace), harness)? {
        match instruction.layer {
            Layer::Global => view.global.push(instruction),
            Layer::Harness => view.harness.push(instruction),
            Layer::Machine => view.machine.push(instruction),
            Layer::Workspace => view.workspace.push(instruction),
        }
    }
    for list in [
        &mut view.global,
        &mut view.harness,
        &mut view.machine,
        &mut view.workspace,
        &mut view.not_applied,
    ] {
        mark_copies(conn, list, None)?;
    }
    Ok(view)
}

/// An instruction pending in a session: due, and not yet acknowledged
/// (ADR 0006).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PendingInstruction {
    #[serde(flatten)]
    pub instruction: Instruction,
    /// When it came due: `start`, `write`, or `close` (stored by a refused
    /// `session close`).
    pub moment: String,
    /// The session's write count when it came due.
    pub write_count: i64,
    pub due_at: String,
}

/// Makes the instructions due at `moment` pending in `session`, and returns
/// them. An instruction already pending stays one row, as it first came due.
/// `Moment::Close` makes nothing pending and returns none: which close
/// instructions are due depends on the session's acknowledgements
/// ([`close_due`]), and only a refused `session close` stores them, through
/// [`make_close_pending`].
pub fn make_pending(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    moment: Moment,
) -> Result<Vec<Instruction>> {
    if moment == Moment::Close {
        return Ok(Vec::new());
    }
    let mut due = due(conn, workspace, &session.harness, moment)?;
    let write_count = match moment {
        Moment::Write { count } => {
            due.extend(due_within(conn, workspace, session, count)?);
            count
        }
        _ => session.write_count,
    };
    insert_pending(conn, session, moment, write_count, &due)?;
    Ok(due)
}

/// The `every:<N>` and `every:<N>/<duration>` instructions due at the
/// session write that brings `session`'s write count to `count`: those not
/// pending in it for which at least N writes have passed since they were
/// last acknowledged in the session, and, for a duration, at least the
/// duration too. Both are read from the instruction's latest
/// acknowledgement in the session, its `write_count` (the session's count
/// when it was acknowledged, which `instructions ack` finds where it came
/// due, since no write is counted while it is pending, or the write that
/// carried it out with `--for`, which isn't one of the next N) and its
/// `acked_at`, unless its cadence was set after that acknowledgement. So an
/// instruction never comes due on the write that acknowledges it (the
/// owner's "Count from the ack", retro-findings FR-044, issue #43). Without such an acknowledgement, or with one
/// from before schema version 5 without a `write_count`, both count from
/// the later of the session's latest start or reopen, whose event keeps the
/// write count it happened at (a resume or a context check never restarts
/// it, FR-125), and the instruction's addition or
/// latest cadence edit, whose event keeps each open session's write count
/// then; with no start event, from the session's first write and creation
/// time (spec FR-053, ADR 0010).
fn due_within(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    count: i64,
) -> Result<Vec<Instruction>> {
    let mut candidates = applicable(conn, Some(workspace), Some(&session.harness))?;
    candidates.retain(|instruction| {
        matches!(
            instruction.cadence,
            Cadence::Every(_) | Cadence::EveryWithin { .. }
        )
    });
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let start = latest_start(conn, session)?;
    let mut pending = conn.prepare(
        "SELECT 1 FROM pending_instructions WHERE session_id = ?1 AND instruction_id = ?2",
    )?;
    let mut acked = conn.prepare(
        "SELECT write_count, acked_at FROM instruction_acks
          WHERE session_id = ?1 AND instruction_id = ?2 ORDER BY id DESC LIMIT 1",
    )?;
    let mut cadence_set = conn.prepare(
        "SELECT at, details FROM instruction_events
          WHERE instruction_id = ?1
            AND (kind = 'added' OR (kind = 'edited' AND old_cadence IS NOT new_cadence))
          ORDER BY id DESC LIMIT 1",
    )?;
    let mut due = Vec::new();
    for instruction in candidates {
        let (writes, within_secs) = match instruction.cadence {
            Cadence::Every(writes) => (writes, 0),
            Cadence::EveryWithin { writes, within, .. } => (writes, within.secs()),
            _ => continue,
        };
        if pending.exists(params![session.id, instruction.row_id])? {
            continue;
        }
        let last: Option<(Option<i64>, String)> = acked
            .query_row(params![session.id, instruction.row_id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;
        let set: Option<(String, Option<String>)> = cadence_set
            .query_row([instruction.row_id], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        let (since_count, since_at) = match (last, set) {
            (Some((Some(write_count), acked_at)), set)
                if set.as_ref().is_none_or(|(at, _)| *at <= acked_at) =>
            {
                (write_count, acked_at)
            }
            (_, Some((at, details))) if at > start.1 => (
                count_at_set(details.as_deref(), session).unwrap_or(start.0),
                at,
            ),
            _ => start.clone(),
        };
        if count - since_count >= i64::from(writes) && since_at <= clock::seconds_ago(within_secs) {
            due.push(instruction);
        }
    }
    Ok(due)
}

/// The write count `session` had when an instruction's cadence was set, from
/// that event's `details`, if it was recorded then.
fn count_at_set(details: Option<&str>, session: &Session) -> Option<i64> {
    let details: serde_json::Value = serde_json::from_str(details?).ok()?;
    details
        .get(SESSION_WRITE_COUNTS)?
        .get(session.id.to_string())?
        .as_i64()
}

/// The write count and time of the session's latest start or reopen, which
/// an `every:<N>` count with no acknowledgement since counts from. A resume
/// or a context check never restarts it: the context check comes due every
/// 25 writes or hour of writing, which would keep a long cadence from ever
/// coming due (retro-findings FR-044, FR-125, review finding H3). An event from
/// before its write count was recorded counts from the session's first
/// write. A session with no such event, one started before schema version
/// 3, counts from its first write and its creation time.
fn latest_start(conn: &Connection, session: &Session) -> Result<(i64, String)> {
    let latest: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT at, details FROM session_events
              WHERE session_id = ?1 AND kind IN ('started', 'reopened')
              ORDER BY id DESC LIMIT 1",
            [session.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((at, details)) = latest else {
        return Ok((0, session.created_at.clone()));
    };
    let write_count = details
        .and_then(|details| serde_json::from_str::<serde_json::Value>(&details).ok())
        .and_then(|details| {
            details
                .get(session::START_WRITE_COUNT)
                .and_then(|count| count.as_i64())
        })
        .unwrap_or(0);
    Ok((write_count, at))
}

/// Stores `close`, the close instructions a refused `session close` found
/// unacknowledged (see [`close_due`]), as pending in `session` with the
/// moment `close`: from then on they hold its next close, though not its
/// other writes, and can't be removed or edited, until `instructions ack`
/// clears each (spec FR-017, ADR 0006).
pub(crate) fn make_close_pending(
    conn: &Connection,
    session: &Session,
    close: &[Instruction],
) -> Result<()> {
    insert_pending(conn, session, Moment::Close, session.write_count, close)
}

fn insert_pending(
    conn: &Connection,
    session: &Session,
    moment: Moment,
    write_count: i64,
    instructions: &[Instruction],
) -> Result<()> {
    let now = clock::now();
    for instruction in instructions {
        conn.execute(
            "INSERT OR IGNORE INTO pending_instructions
                 (session_id, instruction_id, moment, write_count, due_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                session.id,
                instruction.row_id,
                moment.as_str(),
                write_count,
                now
            ],
        )?;
    }
    Ok(())
}

/// Counts one session write and makes the `every:<N>` instructions it brings
/// due pending, returning them. Call it after the write's own work, in the
/// same transaction, so a refused write counts nothing.
pub fn count_write(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
) -> Result<Vec<Instruction>> {
    let count = session::record_write(conn, session.id)?;
    make_pending(conn, workspace, session, Moment::Write { count })
}

/// The instructions pending in a session, ordered by layer then ID.
pub fn pending(conn: &Connection, session: &Session) -> Result<Vec<PendingInstruction>> {
    let mut stmt = conn.prepare(
        concat!(
            "SELECT ",
            columns!(),
            ", p.moment, p.write_count, p.due_at
               FROM pending_instructions p JOIN instructions ON instructions.id = p.instruction_id
              WHERE p.session_id = ?1
              ORDER BY CASE instructions.layer WHEN 'global' THEN 0 WHEN 'harness' THEN 1 ELSE 2 END,
                       instructions.id"
        ),
    )?;
    let rows = stmt.query_map([session.id], |row| {
        Ok(PendingInstruction {
            instruction: from_row(row)?,
            moment: row.get(COLUMN_COUNT)?,
            write_count: row.get(COLUMN_COUNT + 1)?,
            due_at: row.get(COLUMN_COUNT + 2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Refuses with `INSTRUCTIONS_PENDING` while any start or write instruction
/// is pending in the session, listing each in `details.instructions`. Every
/// session write meets it inside its transaction, before its own work, so a
/// refused write changes nothing; `instructions ack` skips it. Close
/// instructions a refused close stored don't hold the session's writes, only
/// its next close (see [`ensure_none_pending_before_close`]), so an agent can
/// do what they ask before it acknowledges them (spec FR-016, FR-017).
pub fn ensure_none_pending(conn: &Connection, session: &Session) -> Result<()> {
    // Judged once, by the machine that wrote: a replay never refuses over it
    // (sync-service FR-019).
    if crate::sync::scope::replaying() {
        return Ok(());
    }
    let pending: Vec<Instruction> = pending(conn, session)?
        .into_iter()
        .filter(|pending| pending.moment != Moment::Close.as_str())
        .map(|pending| pending.instruction)
        .collect();
    if pending.is_empty() {
        return Ok(());
    }
    Err(pending_error(session, &pending, "write again"))
}

/// A command that settles or opens a hold and isn't counted as a write, so
/// it can't carry out an instruction: `checkpoint settle`, `checkpoint run`,
/// or `friction settle`. Pending instructions refuse it, and the write that
/// would carry them out is held until the settling is done, so the way out
/// is to acknowledge each first (ADR 0006).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settling {
    /// `checkpoint settle`.
    CheckpointItem,
    /// `checkpoint run`.
    CheckpointRun,
    /// `friction settle`.
    Friction,
}

/// Refuses `settling` with `INSTRUCTIONS_PENDING` while any start or write
/// instruction is pending in the session, as [`ensure_none_pending`] does,
/// with advice in the order that works: acknowledge each now, run the
/// command again and settle what holds the session's writes, then do what
/// each asked (spec FR-043).
pub fn ensure_none_pending_to_settle(
    conn: &Connection,
    session: &Session,
    settling: Settling,
) -> Result<()> {
    // Judged once, by the machine that wrote: a replay never refuses over it
    // (sync-service FR-019).
    if crate::sync::scope::replaying() {
        return Ok(());
    }
    let pending: Vec<Instruction> = pending(conn, session)?
        .into_iter()
        .filter(|pending| pending.moment != Moment::Close.as_str())
        .map(|pending| pending.instruction)
        .collect();
    if pending.is_empty() {
        return Ok(());
    }
    let name = &session.name;
    let ack = code_span(&ack_command(session, &pending));
    let (what, order) = match settling {
        Settling::CheckpointItem => (
            "settle a checkpoint item",
            format!(
                "the open checkpoint holds the writes that would carry them out, so acknowledge each now with {ack}, then run this command again and settle the checkpoint's other items, and only then do what each says"
            ),
        ),
        Settling::CheckpointRun => (
            "open a checkpoint",
            format!(
                "acknowledge each now with {ack}, then run this command again and settle each item of the checkpoint it opens, which holds the session's writes, and only then do what each says"
            ),
        ),
        Settling::Friction => (
            "settle friction",
            format!(
                "the pending friction holds the writes that would carry them out, so acknowledge each now with {ack}, then run this command again, and only then do what each says"
            ),
        ),
    };
    Err(Error::new(
        ErrorCode::InstructionsPending,
        format!(
            "the session '{name}' has instructions to acknowledge before it can {what}: {}; {order} (reads still work)",
            joined_ids(&pending),
        ),
    )
    .with_details(serde_json::json!({ "instructions": pending })))
}

/// The one `instructions ack` command that acknowledges every one of
/// `instructions` in `session`.
pub(crate) fn ack_command(session: &Session, instructions: &[Instruction]) -> String {
    let ids: Vec<&str> = instructions
        .iter()
        .map(|instruction| instruction.id.as_str())
        .collect();
    advised(
        "orcnotes instructions ack {+} --session {}",
        &[&ids.join(" "), &session.name],
    )
}

/// Refuses `session close` with `INSTRUCTIONS_PENDING` while any instruction
/// is pending in the session, close instructions an earlier refused close
/// stored among them, listing each in `details.instructions`.
pub(crate) fn ensure_none_pending_before_close(conn: &Connection, session: &Session) -> Result<()> {
    // Judged once, by the machine that wrote: a replay never refuses over it
    // (sync-service FR-019).
    if crate::sync::scope::replaying() {
        return Ok(());
    }
    let pending = pending(conn, session)?;
    if pending.is_empty() {
        return Ok(());
    }
    let only_close = pending
        .iter()
        .all(|pending| pending.moment == Moment::Close.as_str());
    let pending: Vec<Instruction> = pending
        .into_iter()
        .map(|pending| pending.instruction)
        .collect();
    Err(close_pending_error(session, &pending, only_close))
}

/// The close instructions that apply to a session and have no
/// acknowledgement since its latest start, resume, or reopen, ordered by
/// layer then ID. Each close attempt computes them; one they refuse stores
/// them as pending (see `session_work::close`), and acknowledging a stored
/// one records an acknowledgement this then finds (ADR 0006).
pub fn close_due(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
) -> Result<Vec<Instruction>> {
    let since: Option<String> = conn.query_row(
        "SELECT MAX(at) FROM session_events
          WHERE session_id = ?1 AND kind IN ('started', 'resumed', 'reopened')",
        [session.id],
        |row| row.get(0),
    )?;
    let mut acknowledged = conn.prepare(
        "SELECT 1 FROM instruction_acks
          WHERE session_id = ?1 AND instruction_id = ?2 AND moment = 'close'
            AND (?3 IS NULL OR acked_at >= ?3)",
    )?;
    let mut due = Vec::new();
    for instruction in self::due(conn, workspace, &session.harness, Moment::Close)? {
        if !acknowledged.exists(params![session.id, instruction.row_id, since])? {
            due.push(instruction);
        }
    }
    Ok(due)
}

/// The `INSTRUCTIONS_PENDING` refusal for `instructions`, which the session
/// must acknowledge before it can do `what`.
pub(crate) fn pending_error(session: &Session, instructions: &[Instruction], what: &str) -> Error {
    Error::new(
        ErrorCode::InstructionsPending,
        format!(
            "the session '{}' has instructions to acknowledge before it can {what}: {}; do what each says, then run {} for each, or name each with `--for <id>` on the write that carries it out (reads still work)",
            session.name,
            joined_ids(instructions),
            advised_span("orcnotes instructions ack <id> --session {}", &[&session.name]),
        ),
    )
    .with_details(serde_json::json!({ "instructions": instructions }))
    .with_hold(
        format!(
            "instructions:{}@{}",
            joined_ids(instructions),
            session.write_count
        ),
        format!(
            "Refused: instructions {} are still pending in this session. See {}.",
            joined_ids(instructions),
            advised_span("orcnotes instructions pending --session {}", &[&session.name]),
        ),
    )
}

/// The `INSTRUCTIONS_PENDING` refusal of `session close` for `instructions`,
/// which the session must acknowledge before it closes. When `only_close`,
/// every one is a close instruction, which holds only the close, so the
/// session's other writes still work while the agent does what they say.
pub(crate) fn close_pending_error(
    session: &Session,
    instructions: &[Instruction],
    only_close: bool,
) -> Error {
    let name = &session.name;
    let writes = if only_close {
        "the session's other writes and reads still work"
    } else {
        "reads still work"
    };
    Error::new(
        ErrorCode::InstructionsPending,
        format!(
            "the session '{name}' has instructions to acknowledge before it can close: {}; do what each says ({writes}), then run {} for each, then run {} again",
            joined_ids(instructions),
            advised_span("orcnotes instructions ack <id> --session {}", &[&name]),
            advised_span("orcnotes session close {}", &[&name]),
        ),
    )
    .with_details(serde_json::json!({ "instructions": instructions }))
}

fn joined_ids(instructions: &[Instruction]) -> String {
    instructions
        .iter()
        .map(|instruction| instruction.id.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// One acknowledgement of an instruction in a session.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Acknowledgement {
    pub instruction: Instruction,
    pub session: String,
    /// When the instruction came due: `start`, `write`, or `close`.
    pub moment: String,
    /// When it came due, for a pending instruction.
    pub due_at: Option<String>,
    pub acked_at: String,
    pub note: Option<String>,
}

/// Acknowledges instruction `id` in `session`, moving it from the session's
/// pending instructions to its acknowledgements, a close instruction a
/// refused close stored among them. It isn't counted as a write, so it never
/// makes another instruction due. An instruction that isn't pending is
/// refused with `INSTRUCTION_NOT_PENDING`: a close instruction is pending
/// only once a `session close` refused over it stored it, so before then
/// the refusal says to run `session close` (spec FR-016, FR-017).
pub fn ack(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    id: &str,
    note: Option<&Reason>,
) -> Result<Acknowledgement> {
    let mut acknowledged = ack_many(conn, workspace, session, &[id], note)?;
    Ok(acknowledged.remove(0))
}

/// Acknowledges each of the instructions `ids` in `session`, as [`ack`]
/// does, each with the shared `note`, in the order named. Naming one twice
/// is refused with `INVALID_INPUT`, and when any named instruction isn't
/// pending the whole call is refused with `INSTRUCTION_NOT_PENDING`,
/// listing each such ID in `details.not_pending`, and acknowledges none
/// (spec FR-050).
pub fn ack_many(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    ids: &[&str],
    note: Option<&Reason>,
) -> Result<Vec<Acknowledgement>> {
    let named = pending_named(conn, workspace, session, ids)?;
    let note = note.map(|note| note.as_str().to_owned());
    named
        .into_iter()
        .map(|pending| {
            remove_pending(conn, session, &pending)?;
            record_ack(conn, session, pending, note.clone(), None)
        })
        .collect()
}

/// A named instruction's pending row in a session.
pub(crate) struct Named {
    instruction: Instruction,
    moment: String,
    due_at: String,
    /// The session's write count when it came due.
    write_count: i64,
}

/// The acknowledgements [`take_carried_out`] recorded for the instructions
/// a session write carries out, which [`record_carried_out`] gives their
/// evidence once the write is done.
pub(crate) struct CarriedOut {
    acks: Vec<i64>,
}

/// Takes the instructions `ids` that a session write carries out (`--for`)
/// off the session's pending instructions, so the write passes the pending
/// check, and acknowledges each before the write's work, in the same
/// transaction. Each acknowledgement counts the instruction as last due at
/// the write that carries it out: its `write_count` is the count that write
/// brings the session to, and its `due_at` is now, so an `every:<N>/<duration>`
/// instruction doesn't come due again until N more writes and the duration
/// have passed (spec FR-052, FR-053). [`record_carried_out`] fills in the
/// evidence once the write is done. Refuses as [`ack_many`] does an ID that
/// names nothing, one named twice, or one that isn't pending, and with
/// `INSTRUCTIONS_PENDING`, listing each, while any start or write
/// instruction pending in the session isn't named.
pub(crate) fn take_carried_out(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    ids: &[&str],
) -> Result<CarriedOut> {
    // A replay carries out what's still pending of what its write named,
    // and is held by nothing else (sync-service FR-019).
    if crate::sync::scope::replaying() {
        let mut acks = Vec::new();
        let this_write: i64 = conn.query_row(
            "SELECT write_count + 1 FROM sessions WHERE id = ?1",
            [session.id],
            |row| row.get(0),
        )?;
        for id in ids {
            let Ok(mut named) = pending_named(conn, workspace, session, &[id]) else {
                continue;
            };
            let Some(pending) = named.pop() else {
                continue;
            };
            remove_pending(conn, session, &pending)?;
            let due_at_this_write = Named {
                write_count: this_write,
                due_at: clock::now(),
                ..pending
            };
            record_ack(conn, session, due_at_this_write, None, None)?;
            acks.push(conn.last_insert_rowid());
        }
        return Ok(CarriedOut { acks });
    }
    let named = pending_named(conn, workspace, session, ids)?;
    let unnamed: Vec<Instruction> = pending(conn, session)?
        .into_iter()
        .filter(|pending| pending.moment != Moment::Close.as_str())
        .filter(|pending| {
            !named
                .iter()
                .any(|named| named.instruction.row_id == pending.instruction.row_id)
        })
        .map(|pending| pending.instruction)
        .collect();
    if !unnamed.is_empty() {
        return Err(pending_error(session, &unnamed, "write again"));
    }
    let this_write: i64 = conn.query_row(
        "SELECT write_count + 1 FROM sessions WHERE id = ?1",
        [session.id],
        |row| row.get(0),
    )?;
    let now = clock::now();
    let mut acks = Vec::new();
    for pending in named {
        remove_pending(conn, session, &pending)?;
        let due_at_this_write = Named {
            write_count: this_write,
            due_at: now.clone(),
            ..pending
        };
        record_ack(conn, session, due_at_this_write, None, None)?;
        acks.push(conn.last_insert_rowid());
    }
    Ok(CarriedOut { acks })
}

/// Gives each acknowledgement [`take_carried_out`] recorded `evidence`, what
/// the write that carried it out did.
pub(crate) fn record_carried_out(
    conn: &Connection,
    carried: CarriedOut,
    evidence: &serde_json::Value,
) -> Result<()> {
    let evidence = evidence.to_string();
    for ack in carried.acks {
        conn.execute(
            "UPDATE instruction_acks SET evidence = ?2 WHERE id = ?1",
            params![ack, evidence],
        )?;
    }
    Ok(())
}

/// Finds the pending row of each named instruction in `session`, in the
/// order named, refusing an ID that names nothing, one named twice
/// (`INVALID_INPUT`), and, listing every one, those not pending
/// (`INSTRUCTION_NOT_PENDING`).
fn pending_named(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    ids: &[&str],
) -> Result<Vec<Named>> {
    let mut instructions: Vec<Instruction> = Vec::new();
    for id in ids {
        // The instruction pending in the session with that number comes
        // first, whatever else the number once named (review round 1 of
        // #142, H1).
        let number = parse_id(id)?;
        let pending: Option<Instruction> = conn
            .query_row(
                &format!(
                    "{SELECT} JOIN pending_instructions p ON p.instruction_id = instructions.id
                      WHERE p.session_id = ?1 AND instructions.number = ?2
                        AND (instructions.workspace_id = ?3 OR instructions.workspace_id IS NULL)
                      ORDER BY instructions.workspace_id IS NULL LIMIT 1"
                ),
                params![session.id, number, workspace.id],
                from_row,
            )
            .optional()?;
        let instruction = match pending {
            Some(found) => found,
            None => get(conn, id, Some(workspace))?,
        };
        if instructions
            .iter()
            .any(|named| named.row_id == instruction.row_id)
        {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{} is named more than once; name each instruction once",
                    instruction.id
                ),
            )
            .with_details(serde_json::json!({ "instruction": instruction.id })));
        }
        instructions.push(instruction);
    }
    let mut stmt = conn.prepare(
        "SELECT moment, due_at, write_count FROM pending_instructions
          WHERE session_id = ?1 AND instruction_id = ?2",
    )?;
    let mut named = Vec::new();
    let mut not_pending = Vec::new();
    for instruction in instructions {
        let row: Option<(String, String, i64)> = stmt
            .query_row(params![session.id, instruction.row_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .optional()?;
        match row {
            Some((moment, due_at, write_count)) => named.push(Named {
                instruction,
                moment,
                due_at,
                write_count,
            }),
            None => not_pending.push(instruction),
        }
    }
    if !not_pending.is_empty() {
        return Err(not_pending_error(
            conn,
            workspace,
            session,
            &not_pending,
            ids.len(),
        )?);
    }
    Ok(named)
}

/// Deletes one named instruction's pending row in the session.
fn remove_pending(conn: &Connection, session: &Session, named: &Named) -> Result<()> {
    conn.execute(
        "DELETE FROM pending_instructions WHERE session_id = ?1 AND instruction_id = ?2",
        params![session.id, named.instruction.row_id],
    )?;
    Ok(())
}

/// Records the acknowledgement of one named instruction whose pending row
/// [`remove_pending`] deleted, with its note and `evidence`, if any.
fn record_ack(
    conn: &Connection,
    session: &Session,
    named: Named,
    note: Option<String>,
    evidence: Option<&serde_json::Value>,
) -> Result<Acknowledgement> {
    let Named {
        instruction,
        moment,
        due_at,
        write_count,
    } = named;
    let due_at = Some(due_at);
    let acked_at = clock::now();
    conn.execute(
        "INSERT INTO instruction_acks
             (session_id, instruction_id, moment, due_at, acked_at, note, evidence, write_count)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            session.id,
            instruction.row_id,
            moment,
            due_at,
            acked_at,
            note,
            evidence.map(|evidence| evidence.to_string()),
            write_count
        ],
    )?;
    Ok(Acknowledgement {
        instruction,
        session: session.name.clone(),
        moment,
        due_at,
        acked_at,
        note,
    })
}

/// The `INSTRUCTION_NOT_PENDING` refusal for `not_pending`, the named
/// instructions that aren't pending, of `named` named in all, listing each
/// in `details.not_pending`. A close instruction the session has yet to
/// acknowledge becomes pending only when a close is refused over it, so for
/// one the refusal says to run `session close`.
fn not_pending_error(
    conn: &Connection,
    workspace: &Workspace,
    session: &Session,
    not_pending: &[Instruction],
    named: usize,
) -> Result<Error> {
    let name = &session.name;
    let close_due = close_due(conn, workspace, session)?;
    let close_to_come: Vec<&Instruction> = not_pending
        .iter()
        .filter(|instruction| {
            instruction.cadence == Cadence::Close
                && close_due.iter().any(|due| due.row_id == instruction.row_id)
        })
        .collect();
    let close_advice = |id: &str| {
        format!(
            "{id} is a close instruction that isn't pending in the session '{name}' yet: it becomes pending only when {} is refused over it; run {} first, do what that refusal asks, and once a close is refused over {id}, acknowledge it",
            advised_span("orcnotes session close {}", &[&name]),
            advised_span("orcnotes session close {}", &[&name])
        )
    };
    let message = match (named, not_pending, close_to_come.as_slice()) {
        (1, [instruction], [_]) => close_advice(&instruction.id),
        (1, [instruction], _) => format!(
            "{} isn't pending in the session '{name}', so there is nothing to acknowledge; run {} to see what is",
            instruction.id,
            advised_span("orcnotes instructions pending --session {}", &[&name])
        ),
        _ => {
            let mut message = format!(
                "{} {} pending in the session '{name}', so none of the {named} instructions named was acknowledged; name only pending ones (run {} to see them)",
                joined_ids(not_pending),
                if not_pending.len() == 1 {
                    "isn't"
                } else {
                    "aren't"
                },
                advised_span("orcnotes instructions pending --session {}", &[&name])
            );
            for instruction in close_to_come {
                message.push_str(". ");
                message.push_str(&close_advice(&instruction.id));
            }
            message
        }
    };
    Ok(
        Error::new(ErrorCode::InstructionNotPending, message).with_details(serde_json::json!({
            "not_pending": not_pending
                .iter()
                .map(|instruction| instruction.id.as_str())
                .collect::<Vec<_>>(),
        })),
    )
}

/// Records `machine` as this machine's global ID, under [`THIS_MACHINE`], so
/// machine instructions apply here even while the connection is paused
/// (sync-service phase 5, FR-034). Writes only when it changed.
pub fn record_this_machine(conn: &Connection, machine: &str, name: &str) -> Result<()> {
    for (key, value) in [(THIS_MACHINE, machine), (THIS_MACHINE_NAME, name)] {
        conn.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value WHERE value IS NOT excluded.value",
            params![key, value],
        )?;
    }
    Ok(())
}

/// This machine's name as the sync service last gave it, with
/// [`THIS_MACHINE`].
const THIS_MACHINE_NAME: &str = "this_machine_name";

/// This machine's global ID and name, once it has connected.
pub fn this_machine_named(conn: &Connection) -> Result<Option<(String, String)>> {
    Ok(conn
        .query_row(
            "SELECT a.value, b.value FROM sync_state a, sync_state b
              WHERE a.key = ?1 AND b.key = ?2",
            [THIS_MACHINE, THIS_MACHINE_NAME],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

/// This machine's global ID, once it has connected.
pub fn this_machine(conn: &Connection) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [THIS_MACHINE],
            |row| row.get(0),
        )
        .optional()?)
}

/// One of a machine's own global, harness, or machine instructions as its
/// database holds it: what another machine keeps from that machine's copy
/// (sync-service phase 5, FR-033).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    pub gid: String,
    pub number: i64,
    /// The stored layer, `global` or `harness`.
    pub layer: String,
    pub harness: Option<String>,
    pub scope_machine: Option<String>,
    pub cadence: String,
    pub text: String,
    pub created_at: String,
    pub updated_at: String,
    pub removed_at: Option<String>,
    pub removed_reason: Option<String>,
}

/// The database's own global, harness, and machine instructions, removed
/// ones included: read from another machine's copy, what this machine
/// keeps of it.
pub fn own_for_others(conn: &Connection) -> Result<Vec<Copied>> {
    let mut stmt = conn.prepare(
        "SELECT gid, number, layer, harness, scope_machine, cadence, text, created_at,
                updated_at, removed_at, removed_reason
           FROM instructions
          WHERE workspace_id IS NULL AND owner_machine IS NULL AND gid IS NOT NULL
          ORDER BY number",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Copied {
            gid: row.get(0)?,
            number: row.get(1)?,
            layer: row.get(2)?,
            harness: row.get(3)?,
            scope_machine: row.get(4)?,
            cadence: row.get(5)?,
            text: row.get(6)?,
            created_at: row.get(7)?,
            updated_at: row.get(8)?,
            removed_at: row.get(9)?,
            removed_reason: row.get(10)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What [`keep_from`] did: the notices for sessions here, and the IDs held
/// back because their numbers clash with this machine's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    pub notices: Vec<String>,
    pub held: Vec<String>,
}

/// The names of the open sessions `instruction` is pending in, with their
/// workspaces.
fn pending_in_open_sessions(conn: &Connection, instruction: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT s.name || ' (workspace ''' || w.name || ''')' FROM pending_instructions p
           JOIN sessions s ON s.id = p.session_id
           JOIN workspaces w ON w.id = s.workspace_id
          WHERE p.instruction_id = ?1 AND s.closed_at IS NULL AND s.deleted_at IS NULL
          ORDER BY w.name, s.name",
    )?;
    let rows = stmt.query_map([instruction], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Keeps `machine`'s own global, harness, and machine instructions,
/// `copied` from its copy, as rows this machine doesn't own, by global ID
/// (sync-service phase 5, FR-033, FR-034, FR-035):
///
/// - a new one is added, unless its number is one this machine already
///   uses, which happens while that machine isn't updated: it's held back,
///   and its ID is in [`Kept::held`];
/// - a changed one is changed. One pending in a session here stays pending,
///   with a notice, while it still applies here; one removed, or kept to
///   another machine, stops being pending, with a notice.
///
/// Changes and additions record their events, so an `every:<N>` cadence
/// counts as it does for this machine's own. This machine's own
/// instructions are never touched.
pub fn keep_from(
    conn: &Connection,
    machine: &crate::sync::scope::Machine,
    copied: &[Copied],
    listed: bool,
) -> Result<Kept> {
    // A machine the sync service no longer lists, `listed` false, is kept
    // under its global ID, so its name stays free for `machine add` and
    // `--runs-on` never names it; its name shows from `machine_name:<id>`
    // only (review of PR #142, L1).
    if !listed {
        crate::machine::remember(
            conn,
            &crate::sync::scope::Machine {
                gid: machine.gid.clone(),
                name: machine.gid.clone(),
                slot: machine.slot,
            },
        )?;
    } else {
        crate::machine::remember(conn, machine)?;
    }
    let here = this_machine(conn)?;
    let mut kept = Kept::default();
    for copy in copied {
        let existing = conn
            .query_row(&format!("{SELECT} WHERE gid = ?1"), [&copy.gid], from_row)
            .optional()?;
        if existing.as_ref().is_some_and(|found| found.owned_here) {
            continue;
        }
        let clash: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM instructions
                             WHERE workspace_id IS NULL AND number = ?1 AND gid IS NOT ?2)",
            params![copy.number, copy.gid],
            |row| row.get(0),
        )?;
        if clash {
            kept.held.push(format!("i{}", copy.number));
            // The row kept from before stops applying while its update is
            // held back (review round 1 of #142, L5).
            if let Some(old) = &existing {
                conn.execute(
                    "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO NOTHING",
                    params![held_key(&copy.gid), clock::now()],
                )?;
                conn.execute(
                    "DELETE FROM pending_instructions WHERE instruction_id = ?1",
                    [old.row_id],
                )?;
            }
            continue;
        }
        conn.execute(
            "DELETE FROM sync_state WHERE key = ?1",
            [held_key(&copy.gid)],
        )?;
        let Some(old) = existing else {
            conn.execute(
                "INSERT INTO instructions
                     (gid, number, layer, harness, cadence, text, created_at, updated_at,
                      removed_at, removed_reason, scope_machine, owner_machine)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    copy.gid,
                    copy.number,
                    copy.layer,
                    copy.harness,
                    copy.cadence,
                    copy.text,
                    copy.created_at,
                    copy.updated_at,
                    copy.removed_at,
                    copy.removed_reason,
                    copy.scope_machine,
                    machine.gid
                ],
            )?;
            if copy.removed_at.is_none() {
                let added = conn.query_row(
                    &format!("{SELECT} WHERE id = ?1"),
                    [conn.last_insert_rowid()],
                    from_row,
                )?;
                record_event(
                    conn,
                    &Event {
                        instruction: &added,
                        kind: "added",
                        old: None,
                        new: Some(&added),
                        reason: None,
                        details: cadence_start(conn, &added, None)?,
                        acting: None,
                    },
                )?;
            }
            continue;
        };
        let stored_layer = match old.layer {
            Layer::Machine => "global",
            layer => layer.as_str(),
        };
        let unchanged = old.id == format!("i{}", copy.number)
            && stored_layer == copy.layer
            && old.harness == copy.harness
            && old.scope.machine.as_ref().map(|m| &m.id) == copy.scope_machine.as_ref()
            && old.cadence.to_string() == copy.cadence
            && old.text == copy.text
            && old.removal.as_ref().map(|r| &r.removed_at) == copy.removed_at.as_ref()
            // A machine added again shares under its new identity.
            && old.owner.as_ref().map(|owner| &owner.id) == Some(&machine.gid);
        if unchanged {
            continue;
        }
        let pending = pending_in_open_sessions(conn, old.row_id)?;
        conn.execute(
            "UPDATE instructions SET number = ?2, layer = ?3, harness = ?4, cadence = ?5,
                    text = ?6, updated_at = ?7, removed_at = ?8, removed_reason = ?9,
                    scope_machine = ?10, owner_machine = ?11
              WHERE id = ?1",
            params![
                old.row_id,
                copy.number,
                copy.layer,
                copy.harness,
                copy.cadence,
                copy.text,
                copy.updated_at,
                copy.removed_at,
                copy.removed_reason,
                copy.scope_machine,
                machine.gid
            ],
        )?;
        let new = conn.query_row(&format!("{SELECT} WHERE id = ?1"), [old.row_id], from_row)?;
        let worded = old.text != new.text || old.cadence != new.cadence;
        if worded && old.removal.is_none() && new.removal.is_none() {
            record_event(
                conn,
                &Event {
                    instruction: &new,
                    kind: "edited",
                    old: Some(&old),
                    new: Some(&new),
                    reason: None,
                    details: if old.cadence == new.cadence {
                        None
                    } else {
                        cadence_start(conn, &new, None)?
                    },
                    acting: None,
                },
            )?;
        }
        let applies = new.removal.is_none() && new.applies_on(here.as_deref());
        if !applies {
            conn.execute(
                "DELETE FROM pending_instructions WHERE instruction_id = ?1",
                [old.row_id],
            )?;
        }
        if pending.is_empty() {
            continue;
        }
        let sessions = pending.join(", ");
        let notice = match (&new.removal, applies) {
            (Some(removal), _) => format!(
                "{} removed {} ({}), which was pending in {sessions} here; it's no longer pending",
                machine.name, new.id, removal.removed_reason
            ),
            (None, false) => format!(
                "{} kept {} to {}, so it no longer applies here and isn't pending in {sessions} any more",
                machine.name,
                new.id,
                new.scope
                    .machine
                    .as_ref()
                    .map_or("another machine", |other| other.name.as_str())
            ),
            (None, true) if worded => format!(
                "{} changed {}, which is pending in {sessions} here; it stays pending, and now says: {} ({})",
                machine.name, new.id, new.text, new.cadence
            ),
            (None, true) => continue,
        };
        kept.notices.push(notice);
    }
    Ok(kept)
}

/// The `sync_state` key set once this machine has said which of its
/// instructions now apply on every machine (sync-service phase 5, FR-036).
const SCOPES_NOTICE: &str = "instruction_scopes_notice";

/// Whether [`now_everywhere`] has said its instructions, so a read can tell
/// whether a write is due.
pub fn everywhere_said(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sync_state WHERE key = ?1)",
        [SCOPES_NOTICE],
        |row| row.get(0),
    )?)
}

/// Once, on a connected machine: this machine's own live global and harness
/// instructions with no machine, which now apply on every machine
/// (sync-service phase 5, FR-036), or `None` once it has been said. The
/// caller says them in a notice.
pub fn now_everywhere(conn: &Connection) -> Result<Option<Vec<Instruction>>> {
    if everywhere_said(conn)? {
        return Ok(None);
    }
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
        params![SCOPES_NOTICE, clock::now()],
    )?;
    let everywhere = query(
        conn,
        "workspace_id IS NULL AND owner_machine IS NULL AND scope_machine IS NULL
         AND removed_at IS NULL",
        &[],
    )?;
    Ok(Some(everywhere))
}

/// The `sync_state` key holding the name of a machine the sync service no
/// longer lists, `gid`, for display only: the machine itself is kept under
/// its global ID (review of PR #142, L1).
pub fn display_key(gid: &str) -> String {
    format!("machine_name:{gid}")
}
