//! Full copies of this machine's own work, which let the sync service drop
//! the old changes they replace (prune-old-work FR-005 to FR-007, ADR 0017).
//!
//! In a round, a machine removes for good the deleted work, old log lines and
//! settled checkpoints that are due (FR-014, FR-015), then records a full copy of each workspace that lost some or has
//! many changes since its last one, and its machine share. They're sent as any
//! operation is. Once they are, it asks the service to drop what they
//! replace, and once the service confirms, it empties the same operations in
//! its own outbox. Every step starts from what the database says, so a
//! process stopped between two of them is finished by the next one.
//!
//! `orcnotes sync now` and the app run a round; an ordinary write never does.

use crate::clock::within;
use crate::error::Result;
use crate::removal;
use crate::semver::Version;
use crate::store::Store;
use crate::sync::operation::{Body, MachineInfo, Operation, Writer as WriterInfo};
use crate::sync::settings::Connection;
use crate::sync::{group, locate, outbox, receive, scope, settings, snapshot};
use rusqlite::{Connection as Database, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// A workspace with this many of this machine's changes since its last full
/// copy starts a round (FR-005).
pub const STARTS_A_ROUND: u64 = 2_000;

/// A round that starts also copies each workspace with this many changes
/// since its last full copy, so a small one's changes don't stay for good.
pub const JOINS_A_ROUND: u64 = 200;

/// The least time between two rounds, and between two asks the service
/// confirmed, in seconds.
pub const ROUND_EVERY: i64 = 24 * 60 * 60;

/// The least time between the last round and one that only a removal starts,
/// in seconds (FR-015): the owner chose once a week, whatever it removes. A
/// round that starts for another reason removes what is due whatever this
/// says.
pub const REMOVAL_STARTS_A_ROUND_EVERY: i64 = 7 * ROUND_EVERY;

/// How long an emptied operation stays in the outbox, in seconds, so a
/// service restored from a backup can be sent it again without a gap.
pub const EMPTIED_KEPT: i64 = 30 * 24 * 60 * 60;

/// The first release every other machine has to run before this one sends a
/// full copy (FR-006). It writes copies at schema 16, and an earlier one stops
/// at a copy newer than its own schema until it's updated. Reading one at its
/// own schema, it would stop at the next `--for` on an instruction the copy
/// left out (#316). It was judged against
/// [`READERS_JUDGED_AT_SCHEMA`]: a schema step needs it judged again.
pub const READERS_SINCE: &str = "0.10.0";

/// The first release whose service drops replaced changes.
const DROPS_SINCE: &str = "0.10.0";

/// The database schema [`READERS_SINCE`] was last judged against.
pub const READERS_JUDGED_AT_SCHEMA: i64 = 16;

/// The kinds a full copy never replaces, so the service keeps each one a
/// machine sent, however old (FR-002), and so does the outbox. A workspace's
/// delete is its tombstone, and a machine's share carries no machine that
/// `orcnotes machine add` named, which a later next step may run on: a copy
/// that never met the name stops at it. Every other kind is replaced: a
/// workspace's by the workspace's copy, one naming no workspace by the
/// machine's share.
pub const ALWAYS_KEPT: [&str; 2] = ["workspace.delete", "machine.add"];

/// Whether this machine may send full copies and have the changes they
/// replace dropped (FR-006).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    Open,
    /// The service hasn't said yet whether it drops replaced changes.
    Unknown,
    /// The service doesn't drop replaced changes.
    OldService,
    /// These other machines don't read this build's copies, or have never
    /// said which version they run.
    Machines(Vec<Behind>),
}

/// A machine that keeps the old changes on the service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Behind {
    pub name: String,
    /// The version it last reported; `None` when it has never connected.
    pub version: Option<String>,
}

/// Judges the gate from what the service last said on `connection`.
pub fn gate(connection: &Connection) -> Gate {
    match connection.drops_replaced {
        None => return Gate::Unknown,
        Some(false) => return Gate::OldService,
        Some(true) => {}
    }
    let since = Version::parse(READERS_SINCE);
    let behind: Vec<Behind> = connection
        .machines
        .iter()
        .filter(|machine| machine.id != connection.machine.id)
        .filter(|machine| machine.version.as_deref().and_then(Version::parse) < since)
        .map(|machine| Behind {
            name: machine.name.clone(),
            version: machine.version.clone(),
        })
        .collect();
    if behind.is_empty() {
        Gate::Open
    } else {
        Gate::Machines(behind)
    }
}

/// What this machine knows about its full copies, under [`state_key`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct State {
    /// When the last round was recorded.
    recorded_at: Option<String>,
    /// The lowest `machine_seq` at which some workspace can have enough
    /// changes to start a round: until this machine's reaches it, nothing is
    /// counted.
    count_at: i64,
    /// The operation of the latest machine share.
    share: Option<String>,
    /// Each workspace's global ID, and the operation of its latest copy.
    copies: BTreeMap<String, String>,
    /// When the service last confirmed the drop, unless it has since lost
    /// something or a newer round was recorded.
    confirmed_at: Option<String>,
    /// The service's refusal of the last round, until the next one.
    refused: Option<Refused>,
    /// What was emptied and when, until the emptied rows are deleted.
    emptied: Vec<Emptied>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Refused {
    code: String,
    message: String,
    /// A day later the same round would be refused again: the service still
    /// holds a workspace this machine deleted, whose delete was never sent.
    #[serde(default)]
    for_good: bool,
}

impl State {
    /// Whether the last round was refused and a new one may not be.
    fn to_retry(&self) -> bool {
        self.refused
            .as_ref()
            .is_some_and(|refused| !refused.for_good)
    }
}

/// The operations emptied `at`: those before each `machine_seq`, by the
/// workspace they name, or `None` for those naming none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Emptied {
    at: String,
    before: Vec<(Option<String>, i64)>,
}

/// The `sync_state` key of what the machine `machine` knows about its full
/// copies. An identity keeps its own, as it does its `machine_seq`.
pub fn state_key(machine: &str) -> String {
    format!("full_copies:{machine}")
}

fn read_state(conn: &Database, machine: &str) -> Result<State> {
    let text: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [state_key(machine)],
            |row| row.get(0),
        )
        .optional()?;
    Ok(match text {
        Some(text) => serde_json::from_str(&text)?,
        None => State::default(),
    })
}

fn write_state(tx: &Database, machine: &str, state: &State) -> Result<()> {
    tx.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![state_key(machine), serde_json::to_string(state)?],
    )?;
    Ok(())
}

/// Has the next look count every identity's changes, in `tx`, once unsent
/// operations were dropped: a round's copies may be among them, and each
/// identity's `machine_seq` went back. What was emptied stays recorded, for
/// its rows to be deleted in time.
pub(crate) fn count_afresh(tx: &Database) -> Result<()> {
    tx.execute(
        "UPDATE sync_state SET value = json_set(value, '$.count_at', 0)
          WHERE key LIKE ?1",
        [state_key("%")],
    )?;
    Ok(())
}

/// The first and last `machine_seq` of the operations a full copy was sent
/// as: the same number for one sent whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Range {
    pub first: i64,
    pub last: i64,
}

/// Where the full copy recorded as the operation `op` is, if the outbox
/// still holds it: a deleted workspace's is erased.
fn range(conn: &Database, op: &str) -> Result<Option<Range>> {
    Ok(conn
        .query_row(
            "SELECT machine_seq,
                    CASE kind WHEN 'operation.part'
                         THEN json_extract(envelope, '$.body.parts') ELSE 1 END
               FROM sync_outbox
              WHERE op = ?1
                AND kind IN ('workspace.snapshot', 'machine.snapshot', 'operation.part')",
            [op],
            |row| {
                let (first, parts): (i64, i64) = (row.get(0)?, row.get(1)?);
                Ok(Range {
                    first,
                    last: first + parts - 1,
                })
            },
        )
        .optional()?)
}

/// This machine's own workspaces, by global ID, with each one's row.
fn own_workspaces(conn: &Database) -> Result<BTreeMap<String, i64>> {
    let mut stmt = conn.prepare("SELECT gid, id FROM workspaces WHERE received_at IS NULL")?;
    Ok(stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

/// The kinds that change nothing themselves, as a list for SQL's `IN`: a
/// copy, a part, and an erased operation, with those no copy replaces.
fn not_changes() -> String {
    let mut kinds = vec![
        "workspace.snapshot",
        "machine.snapshot",
        "operation.part",
        "operation.erased",
    ];
    kinds.extend(ALWAYS_KEPT);
    format!("'{}'", kinds.join("', '"))
}

/// The workspaces whose own changes start a round, whatever the time since
/// the last one, and those that join one, each by global ID.
struct Counted {
    start: BTreeSet<String>,
    join: BTreeSet<String>,
    /// Where each workspace's last full copy ends.
    copied: BTreeMap<String, i64>,
    /// The `State::count_at` this count gives, or `None` when nothing was
    /// counted.
    count_at: Option<i64>,
}

/// Counts each workspace's changes since its last full copy: only when some
/// can have enough to start a round, or a round `starts` anyway.
fn count(conn: &Database, machine: &str, state: &State, starts: bool) -> Result<Counted> {
    let mut copied = BTreeMap::new();
    for (gid, op) in &state.copies {
        if let Some(range) = range(conn, op)? {
            copied.insert(gid.clone(), range.last);
        }
    }
    let mut counted = Counted {
        start: BTreeSet::new(),
        join: BTreeSet::new(),
        copied,
        count_at: None,
    };
    // Most looks end here.
    let counter: i64 = conn
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = ?1",
            [format!("machine_seq:{machine}")],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);
    if counter < state.count_at.max(STARTS_A_ROUND as i64) && !starts {
        return Ok(counted);
    }
    let mut changes: BTreeMap<String, u64> = BTreeMap::new();
    let mut stmt = conn.prepare(&format!(
        "SELECT workspace, machine_seq FROM sync_outbox
          WHERE machine = ?1 AND workspace IS NOT NULL AND kind NOT IN ({})",
        not_changes()
    ))?;
    let mut rows = stmt.query([machine])?;
    while let Some(row) = rows.next()? {
        let gid = row.get_ref(0)?.as_str().unwrap_or_default();
        if row.get::<_, i64>(1)? <= counted.copied.get(gid).copied().unwrap_or(0) {
            continue;
        }
        match changes.get_mut(gid) {
            Some(count) => *count += 1,
            None => {
                changes.insert(gid.to_owned(), 1);
            }
        }
    }
    let own = own_workspaces(conn)?;
    changes.retain(|gid, _| own.contains_key(gid));
    let most = changes.values().copied().max().unwrap_or(0);
    counted.count_at = Some(counter + STARTS_A_ROUND.saturating_sub(most) as i64);
    for (gid, count) in changes {
        if count >= STARTS_A_ROUND {
            counted.start.insert(gid.clone());
        }
        if count >= JOINS_A_ROUND {
            counted.join.insert(gid);
        }
    }
    Ok(counted)
}

/// What a round that is due now would start from, or `None` when none is, and
/// then `state` holds what this look settled.
fn due(conn: &Database, machine: &str, state: &mut State) -> Result<Option<Counted>> {
    if within(state.recorded_at.as_deref(), ROUND_EVERY) {
        return Ok(None);
    }
    let starts = state.to_retry() || removal_starts(conn, state)?;
    let counted = count(conn, machine, state, starts)?;
    if counted.start.is_empty() && !starts {
        state.count_at = counted.count_at.unwrap_or(state.count_at);
        return Ok(None);
    }
    Ok(Some(counted))
}

/// Whether anything is due to be removed and starts a round itself. A machine the
/// service refuses for good waits with it for its next round, so the service
/// and the copies never keep what is gone here.
fn removal_starts(conn: &Database, state: &State) -> Result<bool> {
    Ok(state.refused.is_none()
        && !within(state.recorded_at.as_deref(), REMOVAL_STARTS_A_ROUND_EVERY)
        && removal::is_due(conn)?)
}

/// The workspaces a round copies, by global ID, `removed` among them, which
/// something has just been removed from.
fn to_copy(
    conn: &Database,
    machine: &str,
    state: &mut State,
    counted: Counted,
    removed: &BTreeSet<i64>,
) -> Result<BTreeSet<String>> {
    let own = own_workspaces(conn)?;
    let mut copying = counted.join;
    copying.extend(
        own.iter()
            .filter(|(_, id)| removed.contains(id))
            .map(|(gid, _)| gid.clone()),
    );
    // A refused round is tried again with new copies of all it named.
    if state.refused.is_some() {
        copying.extend(
            state
                .copies
                .keys()
                .filter(|gid| own.contains_key(*gid))
                .cloned(),
        );
    }
    let since = since_copied(conn, machine, &counted.copied)?;
    copying.extend(since.changed_global);
    // A machine that hasn't read that far makes a workspace from the one it
    // was made from, so that one's copy needs the copy of the other.
    loop {
        let made: Vec<String> = since
            .made_from
            .iter()
            .filter(|(from, made)| copying.contains(from) && !copying.contains(made))
            .map(|(_, made)| made.clone())
            .collect();
        if made.is_empty() {
            break;
        }
        copying.extend(made);
    }
    copying.retain(|gid| own.contains_key(gid));
    // Every workspace the refused round copied is gone, and no other has
    // enough changes to join one: nothing is left to try again.
    if copying.is_empty() {
        state.refused = None;
        state.share = None;
    }
    Ok(copying)
}

/// What this machine's changes since each workspace's last full copy say
/// about which workspaces go together.
#[derive(Default)]
struct Since {
    /// The workspaces whose sessions changed something outside them, such as
    /// a global instruction. The share replaces that change, which may have
    /// changed the session's workspace too (ADR 0017).
    changed_global: BTreeSet<String>,
    /// Each workspace made with `init --from`, after the one it's from.
    made_from: Vec<(String, String)>,
}

fn since_copied(conn: &Database, machine: &str, copied: &BTreeMap<String, i64>) -> Result<Since> {
    let mut since = Since::default();
    let mut stmt = conn.prepare(&format!(
        "SELECT op, workspace, machine_seq, kind,
                CASE WHEN kind IN ('friction.settle', 'operation.part') THEN NULL
                     ELSE json_extract(envelope, '$.body.session.gid') END,
                CASE kind WHEN 'workspace.create'
                     THEN json_extract(envelope, '$.body.source.copy_from.gid') END
           FROM sync_outbox
          WHERE machine = ?1
            AND ((workspace IS NULL AND kind NOT IN ({}))
                 OR kind IN ('friction.settle', 'workspace.create')
                 OR (kind = 'operation.part' AND json_extract(envelope, '$.body.part') = 1
                     AND json_extract(envelope, '$.body.workspace_name') IS NULL))",
        not_changes()
    ))?;
    let mut rows = stmt.query([machine])?;
    while let Some(row) = rows.next()? {
        let op: String = row.get(0)?;
        let workspace: Option<String> = row.get(1)?;
        let at: i64 = row.get(2)?;
        let mut kind: String = row.get(3)?;
        let mut session: Option<String> = row.get(4)?;
        let mut from: Option<String> = row.get(5)?;
        if kind == "operation.part" {
            // Parts left without the rest, as after a fresh connect dropped
            // the unsent ones, can't be read whole.
            let Ok(whole) = serde_json::from_str::<Value>(&outbox::whole_text(conn, &op)?) else {
                continue;
            };
            let text = |value: &Value| value.as_str().map(str::to_owned);
            kind = text(&whole["kind"]).unwrap_or_default();
            session = text(&whole["body"]["session"]["gid"]);
            from = text(&whole["body"]["source"]["copy_from"]["gid"]);
        }
        let new = |gid: &str| at > copied.get(gid).copied().unwrap_or(0);
        match workspace {
            Some(gid) if !new(&gid) => {}
            Some(gid) if kind == "friction.settle" => {
                since.changed_global.insert(gid);
            }
            Some(gid) if kind == "workspace.create" => {
                since.made_from.extend(from.map(|from| (from, gid)));
            }
            Some(_) => {}
            None => {
                let gid = session
                    .map(|session| workspace_of(conn, &session))
                    .transpose()?;
                since
                    .changed_global
                    .extend(gid.flatten().filter(|gid| new(gid)));
            }
        }
    }
    Ok(since)
}

/// The global ID of the workspace the session `session` is in.
fn workspace_of(conn: &Database, session: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT w.gid FROM sessions s JOIN workspaces w ON w.id = s.workspace_id
              WHERE s.gid = ?1",
            [session],
            |row| row.get(0),
        )
        .optional()?)
}

/// Removes the deleted work that is due and records its round, when a round is
/// due and the gate is open, in one transaction, and returns how many
/// workspaces it copied, or `None` when it recorded nothing. The operations
/// wait to be sent, as any other.
pub fn record_due(store: &mut Store, connection: &Connection) -> Result<Option<usize>> {
    if gate(connection) != Gate::Open {
        return Ok(None);
    }
    let machine = &connection.machine.id;
    let nothing_new = store.read(|conn| {
        let before = read_state(conn, machine)?;
        let mut state = before.clone();
        Ok(due(conn, machine, &mut state)?.is_none() && state == before)
    })?;
    if nothing_new {
        return Ok(None);
    }
    let writer = settings::writer_of(connection);
    let before = store.writer().cloned();
    store.set_writer(Some(writer.clone()));
    // Another process may have recorded it since, so it's judged again under
    // the write lock.
    let recorded = store.write(|tx| {
        let mut state = read_state(tx, machine)?;
        let Some(counted) = due(tx, machine, &mut state)? else {
            write_state(tx, machine, &state)?;
            return Ok(None);
        };
        // Before the copies, which then carry none of it.
        let removed = removal::remove_due(tx)?.workspaces;
        if !removed.is_empty() {
            empty_left(tx, Some(machine))?;
        }
        let copying = to_copy(tx, machine, &mut state, counted, &removed)?;
        if copying.is_empty() {
            write_state(tx, machine, &state)?;
            return Ok(None);
        }
        record(tx, &writer, &copying, state)?;
        Ok(Some(copying.len()))
    });
    store.set_writer(before);
    recorded
}

/// Records the machine share, then a full copy of each workspace in
/// `copying`, then where each is and what it's linked to, which a copy
/// doesn't carry.
fn record(
    tx: &Database,
    writer: &scope::Writer,
    copying: &BTreeSet<String>,
    mut state: State,
) -> Result<()> {
    let machine = &writer.this.gid;
    let own = own_workspaces(tx)?;
    // Each is split as soon as it's recorded, so the ones after it are never
    // renumbered.
    let share = scope::new_gid();
    let operation = Operation::MachineSnapshot(body(writer, snapshot::take_machine(tx)?));
    outbox::record_with_op(tx, None, operation, share.clone())?;
    outbox::split_oversized(tx, machine)?;
    state.share = Some(share);
    for gid in copying {
        let Some(id) = own.get(gid) else { continue };
        let op = scope::new_gid();
        let mut operation = Operation::WorkspaceSnapshot(body(writer, snapshot::take(tx, *id)?));
        operation.set_body_version();
        outbox::record_with_op(tx, Some(gid.clone()), operation, op.clone())?;
        outbox::split_oversized(tx, machine)?;
        tx.execute(
            "DELETE FROM sync_state WHERE key IN (?1, ?2)",
            [locate::located_key(gid), group::sent_key(gid)],
        )?;
        state.copies.insert(gid.clone(), op);
    }
    locate::record_unlocated(tx)?;
    group::record_unsent(tx)?;
    let counter: i64 = tx.query_row(
        "SELECT MAX(machine_seq) FROM sync_outbox WHERE machine = ?1",
        [machine],
        |row| row.get(0),
    )?;
    // Each workspace this round leaves out has fewer than `JOINS_A_ROUND`.
    state.count_at = counter + (STARTS_A_ROUND - JOINS_A_ROUND) as i64;
    state.copies.retain(|gid, _| own.contains_key(gid));
    state.recorded_at = Some(crate::clock::now());
    state.confirmed_at = None;
    state.refused = None;
    write_state(tx, machine, &state)
}

fn body<T>(writer: &scope::Writer, args: T) -> Body<T> {
    Body {
        v: crate::sync::operation::BODY_VERSION,
        session: None,
        carry_out: Vec::new(),
        args,
        new: Default::default(),
        writer: WriterInfo {
            name: writer.this.name.clone(),
            slot: writer.this.slot,
            known: writer
                .known
                .iter()
                .map(|machine| MachineInfo {
                    id: machine.gid.clone(),
                    name: machine.name.clone(),
                    slot: machine.slot,
                })
                .collect(),
        },
        expect: Default::default(),
        effects: Default::default(),
        scrubbed: None,
    }
}

/// What this machine asks the service to drop: its own changes before each
/// of these copies, and, for the share, those that name no workspace. As JSON
/// it's the body of `POST /v1/replaced` (ADR 0016).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ask {
    pub copies: Vec<CopyOf>,
    pub machine: Range,
    /// The share's operation, which tells this round from a later one.
    #[serde(skip)]
    share: String,
}

/// Where the latest full copy of one workspace is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CopyOf {
    pub workspace: String,
    #[serde(flatten)]
    pub range: Range,
}

impl Ask {
    /// The last of the operations it names.
    fn last(&self) -> i64 {
        self.copies
            .iter()
            .map(|copy| copy.range.last)
            .fold(self.machine.last, i64::max)
    }

    /// What it replaces: the operations with each label before each place.
    fn replaces(&self) -> Vec<(Option<String>, i64)> {
        self.copies
            .iter()
            .map(|copy| (Some(copy.workspace.clone()), copy.range.first))
            .chain([(None, self.machine.first)])
            .collect()
    }
}

/// The ask that is due now: the last round is sent whole, the service hasn't
/// confirmed it for a day, and the gate is open. It names the latest copy of
/// every workspace still here, since a workspace's sessions may have changed
/// what the share replaces before an earlier round (ADR 0017). A workspace's
/// delete goes first: until the service has it, it still holds that workspace's
/// changes, and refuses an ask that leaves its copy out.
pub fn next_ask(conn: &Database, connection: &Connection) -> Result<Option<Ask>> {
    if gate(connection) != Gate::Open {
        return Ok(None);
    }
    let machine = &connection.machine.id;
    let state = read_state(conn, machine)?;
    let Some(share) = state.share else {
        return Ok(None);
    };
    if state.refused.is_some() || within(state.confirmed_at.as_deref(), ROUND_EVERY) {
        return Ok(None);
    }
    let deleting: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sync_outbox
                         WHERE machine = ?1 AND kind = 'workspace.delete' AND sent_at IS NULL)",
        [machine],
        |row| row.get(0),
    )?;
    if deleting {
        return Ok(None);
    }
    let Some(shared) = range(conn, &share)? else {
        return Ok(None);
    };
    let own = own_workspaces(conn)?;
    let mut copies = Vec::new();
    for (gid, op) in &state.copies {
        if own.contains_key(gid)
            && let Some(range) = range(conn, op)?
        {
            copies.push(CopyOf {
                workspace: gid.clone(),
                range,
            });
        }
    }
    let ask = Ask {
        copies,
        machine: shared,
        share,
    };
    Ok(sent_up_to(conn, machine, ask.last())?.then_some(ask))
}

/// Whether the service took every operation of the machine `machine` up to
/// its `machine_seq` `last`.
fn sent_up_to(conn: &Database, machine: &str, last: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT NOT EXISTS (SELECT 1 FROM sync_outbox
                             WHERE machine = ?1 AND machine_seq <= ?2 AND sent_at IS NULL)",
        params![machine, last],
        |row| row.get(0),
    )?)
}

/// Records that the service dropped what `ask` names, and empties the same
/// operations in this machine's outbox in the same transaction, overwriting
/// their text (FR-007). SQLite may still hold a few of them in the unused part
/// of a page it had moved a row out of, until the page is reused. Each keeps
/// its IDs and numbers for 30 days, so a service restored from a backup can be
/// sent it again. When the service has lost something since, or a newer round
/// was recorded, it changes nothing: the next ask settles it. Returns how many
/// it emptied.
pub fn confirm(store: &mut Store, connection: &Connection, ask: &Ask) -> Result<usize> {
    let machine = &connection.machine.id;
    let replaces = ask.replaces();
    let any = store.read(|conn| {
        for (workspace, before) in &replaces {
            if !to_empty(conn, machine, workspace.as_deref(), *before)?.is_empty() {
                return Ok(true);
            }
        }
        Ok(false)
    })?;
    let settle = |tx: &Database| {
        let mut state = read_state(tx, machine)?;
        if state.share.as_deref() != Some(ask.share.as_str())
            || !sent_up_to(tx, machine, ask.last())?
        {
            return Ok(0);
        }
        let mut emptied = 0;
        for (workspace, before) in &replaces {
            for id in to_empty(tx, machine, workspace.as_deref(), *before)? {
                empty(tx, id)?;
                emptied += 1;
            }
        }
        let now = crate::clock::now();
        if emptied > 0 {
            state.emptied.push(Emptied {
                at: now.clone(),
                before: replaces.clone(),
            });
        }
        delete_emptied(tx, machine, &mut state)?;
        state.confirmed_at = Some(now);
        write_state(tx, machine, &state)?;
        Ok(emptied)
    };
    if any {
        receive::drop_securely(store, settle)
    } else {
        store.write_unscoped(settle)
    }
}

/// The rows of the machine `machine`'s sent operations before its
/// `machine_seq` `before` that name `workspace`, or none, and still hold
/// something a copy replaces.
fn to_empty(
    conn: &Database,
    machine: &str,
    workspace: Option<&str>,
    before: i64,
) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT id FROM sync_outbox
          WHERE machine = ?1 AND machine_seq < ?2 AND workspace IS ?3 AND sent_at IS NOT NULL
            AND kind NOT IN ('operation.erased', '{}')",
        ALWAYS_KEPT.join("', '")
    ))?;
    Ok(stmt
        .query_map(params![machine, before, workspace], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

/// Empties the operations recorded under any identity but `machine`, which this
/// machine no longer sends as: they may hold what was just removed. Where
/// one of them was still to be sent, the caller has the next connect share the
/// work again.
pub(crate) fn empty_left(tx: &Database, machine: Option<&str>) -> Result<()> {
    let left: Vec<i64> = tx
        .prepare(&format!(
            "SELECT id FROM sync_outbox
              WHERE machine IS NOT ?1 AND kind NOT IN ('operation.erased', '{}')",
            ALWAYS_KEPT.join("', '")
        ))?
        .query_map([machine], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in left {
        empty(tx, id)?;
    }
    Ok(())
}

/// Whether what the last round replaced is gone from this machine's outbox:
/// until then that still holds what the round removed.
pub fn is_settled(conn: &Database, connection: &Connection) -> Result<bool> {
    let state = read_state(conn, &connection.machine.id)?;
    Ok(state.share.is_none() || state.confirmed_at.is_some())
}

/// Turns the outbox row `id` into an erased operation with the same IDs and
/// numbers.
fn empty(tx: &Database, id: i64) -> Result<()> {
    let text: String = tx
        .prepare_cached("SELECT envelope FROM sync_outbox WHERE id = ?1")?
        .query_row([id], |row| row.get(0))?;
    let erased = crate::sync::delete::erased(&serde_json::from_str(&text)?);
    tx.prepare_cached(
        "UPDATE sync_outbox SET kind = 'operation.erased', envelope = ?2 WHERE id = ?1",
    )?
    .execute(params![id, erased.to_string()])?;
    Ok(())
}

/// Deletes the rows emptied 30 days ago or longer. A time ahead of the clock,
/// which was set back since, counts as just now, so they stay.
fn delete_emptied(tx: &Database, machine: &str, state: &mut State) -> Result<()> {
    let (kept, old): (Vec<_>, Vec<_>) =
        std::mem::take(&mut state.emptied)
            .into_iter()
            .partition(|emptied| {
                crate::clock::seconds_since(&emptied.at).is_none_or(|since| since < EMPTIED_KEPT)
            });
    state.emptied = kept;
    for (workspace, before) in old.iter().flat_map(|emptied| &emptied.before) {
        tx.execute(
            "DELETE FROM sync_outbox
              WHERE machine = ?1 AND machine_seq < ?2 AND workspace IS ?3
                AND sent_at IS NOT NULL AND kind = 'operation.erased'",
            params![machine, before, workspace],
        )?;
    }
    Ok(())
}

/// Records that the service refused `ask`, saying `code`, `message` and
/// `details`: nothing is emptied, and a day after the round a new one is due.
/// When it needs the copy of a workspace that's gone from here, no new one is
/// due before enough new changes start it.
pub fn refuse(
    store: &mut Store,
    connection: &Connection,
    ask: &Ask,
    code: &str,
    message: &str,
    details: Option<&Value>,
) -> Result<()> {
    let machine = &connection.machine.id;
    store.write_unscoped(|tx| {
        let mut state = read_state(tx, machine)?;
        if state.share.as_deref() == Some(ask.share.as_str()) {
            let needs = details.and_then(|details| details["workspace"].as_str());
            let own = own_workspaces(tx)?;
            state.refused = Some(Refused {
                code: code.to_owned(),
                message: message.to_owned(),
                for_good: code == "REPLACED_NEEDS_COPY"
                    && needs.is_some_and(|gid| !own.contains_key(gid)),
            });
            write_state(tx, machine, &state)?;
        }
        Ok(())
    })
}

/// Forgets, in `tx`, that the service confirmed the machine `machine`'s last
/// round: it lost something since, as when it was restored from a backup, so
/// it may hold the replaced changes again.
pub(crate) fn unconfirm(tx: &Database, machine: &str) -> Result<()> {
    let mut state = read_state(tx, machine)?;
    if state.confirmed_at.take().is_some() {
        write_state(tx, machine, &state)?;
    }
    Ok(())
}

/// Why old changes stay on the service, though a full copy could replace
/// them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum HeldBack {
    /// These machines don't read the copies yet.
    Machines { machines: Vec<Behind> },
    /// The service doesn't drop replaced changes.
    Service,
    /// The service refused, and a new round is due at `again_at`, or at the
    /// next sync when there's none: a daily repeat is refused long after its
    /// round. One refused `for_good` waits for enough new changes instead.
    Refused {
        code: String,
        message: String,
        again_at: Option<String>,
        #[serde(skip)]
        for_good: bool,
    },
}

/// What keeps old changes on the service now, if anything does: a round is
/// due or not yet confirmed, and the gate is closed, or the service refused.
/// Deleted work that is due waits for the same.
pub fn held_back(conn: &Database, connection: &Connection) -> Result<Option<HeldBack>> {
    let machine = &connection.machine.id;
    let state = read_state(conn, machine)?;
    let reason = match (gate(connection), &state.refused, &state.recorded_at) {
        (Gate::Machines(machines), ..) => HeldBack::Machines { machines },
        (Gate::OldService, ..) => HeldBack::Service,
        (Gate::Open, Some(refused), Some(recorded_at)) => {
            return Ok(Some(HeldBack::Refused {
                code: refused.code.clone(),
                message: refused.message.clone(),
                for_good: refused.for_good,
                again_at: (!refused.for_good && within(Some(recorded_at), ROUND_EVERY))
                    .then(|| crate::clock::later(recorded_at, ROUND_EVERY))
                    .flatten(),
            }));
        }
        (Gate::Open | Gate::Unknown, ..) => return Ok(None),
    };
    let waiting = state.share.is_some() && state.confirmed_at.is_none();
    if waiting
        || removal::is_due(conn)?
        || !count(conn, machine, &state, state.to_retry())?
            .start
            .is_empty()
    {
        Ok(Some(reason))
    } else {
        Ok(None)
    }
}

impl HeldBack {
    /// It as the CLI's JSON and the app have it: the reason and what goes
    /// with it, and the words, with times as stored.
    pub fn json(&self) -> Result<Value> {
        let mut json = serde_json::to_value(self)?;
        json["why"] = Value::from(self.why());
        json["way_out"] = Value::from(self.way_out(str::to_owned));
        Ok(json)
    }

    /// What stays, and why.
    pub fn why(&self) -> String {
        match self {
            HeldBack::Machines { machines } => {
                let (new, old) = by_connected(machines);
                let mut until = Vec::new();
                if !old.is_empty() {
                    let verb = if old.len() == 1 { "updates" } else { "update" };
                    until.push(format!("{} {verb} Orc Notes", listed(&old)));
                }
                if !new.is_empty() {
                    let verb = if new.len() == 1 {
                        "connects"
                    } else {
                        "connect"
                    };
                    until.push(format!(
                        "{} {verb} with Orc Notes {READERS_SINCE} or later",
                        listed(&new)
                    ));
                }
                format!(
                    "Old changes stay on the service until {}.",
                    until.join(", and ")
                )
            }
            HeldBack::Service => "Old changes stay on the service until it's upgraded.".to_owned(),
            HeldBack::Refused { code, message, .. } => format!(
                "The sync service refused to drop old changes ({code}: {}).",
                message.trim_end_matches('.')
            ),
        }
    }

    /// What to do about it, or that nothing is needed; `again` is when a
    /// refused drop is tried again, as the reader reads times.
    pub fn way_out(&self, again: impl FnOnce(&str) -> String) -> String {
        match self {
            HeldBack::Machines { machines } => {
                let (new, old) = by_connected(machines);
                let act = match (old.len(), new.len()) {
                    (1, 0) => format!("Update it to {READERS_SINCE} or later"),
                    (_, 0) => format!("Update each to {READERS_SINCE} or later"),
                    (0, 1) => "Connect it".to_owned(),
                    (0, _) => "Connect each".to_owned(),
                    _ => format!(
                        "Update {} to {READERS_SINCE} or later and connect {}",
                        listed(&old),
                        listed(&new)
                    ),
                };
                if machines.len() == 1 {
                    format!("{act}, or, if it's gone, remove it from the service in its web UI.")
                } else {
                    format!("{act}, or remove any that's gone from the service in its web UI.")
                }
            }
            HeldBack::Service => format!("Upgrade your sync service to {DROPS_SINCE} or later."),
            HeldBack::Refused { for_good: true, .. } => "Nothing is lost. The service still holds a workspace that was deleted here, so this machine tries again only once it has enough new changes.".to_owned(),
            HeldBack::Refused { again_at, .. } => format!(
                "Nothing is lost. This machine tries again with a new copy {}.",
                again_at.as_deref().map_or_else(
                    || "at the next sync".to_owned(),
                    |at| format!("after {}", again(at))
                )
            ),
        }
    }
}

/// The names of the machines that have never connected, and of the others.
fn by_connected(machines: &[Behind]) -> (Vec<&str>, Vec<&str>) {
    let names = |connected: bool| {
        machines
            .iter()
            .filter(|machine| machine.version.is_some() == connected)
            .map(|machine| machine.name.as_str())
            .collect()
    };
    (names(false), names(true))
}

/// `names` as a sentence lists them.
fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [one, two] => format!("{one} and {two}"),
        [first @ .., last] => format!("{}, and {last}", first.join(", ")),
    }
}
