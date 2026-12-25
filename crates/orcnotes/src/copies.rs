//! Read-only copies of the other machines (sync-service FR-018, phase 3): a
//! connected machine applies every other machine's operations, in the
//! service's order, into a copy of that machine in its data folder,
//! `sync/machines/<machine>/`, and never into its own database. The app
//! shows them, labelled with their machine; agents write only to their own
//! machine's workspaces. Phase 4 folds the copies into the main database.
//!
//! Each copy keeps its cursor, the last `seq` it applied, in the same
//! transaction as the operation, so an operation that comes again is
//! skipped. An operation a copy can't apply stops that copy, which then
//! applies nothing more, and says why; the machine's own cursor still moves
//! on, so one stopped copy never holds up the others.
//!
//! A linked workspace (sync-service FR-040) is held once on each machine: an
//! operation of it applies into this machine's own database when it's
//! linked here, and otherwise into the copy of the machine that holds it,
//! whichever linked machine wrote it ([`route`]).

use crate::operations;
use orcnotes_core::sync::SHARING;
use orcnotes_core::sync::operation::{Envelope, Operation};
use orcnotes_core::{Result, Store};
use orcnotes_sync_client::pages::Pages;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The `sync_state` key of a copy's cursor, in the copy.
pub(crate) const COPY_CURSOR: &str = "copy_cursor";
/// The `sync_state` key holding why a copy stopped, in the copy.
pub const STOPPED: &str = "copy_stopped";
/// The `sync_state` key holding when the service received the last
/// operation the copy applied, in the copy: how current it is
/// (sync-service FR-026).
pub const COPY_AS_OF: &str = "copy_as_of";
/// The `sync_state` key holding the `seq` a copy pulls its machine's
/// operations again after, in the copy: set when a rewritten part meets
/// earlier parts of the same operation (workspace-delete FR-011). Until the
/// pull, the copy applies nothing more.
pub(crate) const REPULL: &str = "copy_repull_after";
/// The `sync_state` key, in the copy, saying a pull again has begun.
const REPULL_STARTED: &str = "copy_repull_started";
/// The `sync_state` key, in a copy, holding the delete it waits to apply
/// again because writing this machine's own database failed: a
/// [`Retrying`] (workspace-delete FR-011).
const RETRYING: &str = "copy_delete_retrying";
/// How many tries a delete whose write to this machine's own database
/// fails gets before its copy stops, to be rebuilt, and the delete tried
/// again, at the next Sync now.
pub const DELETE_TRIES: u32 = 5;
/// The `sync_state` key, in a copy rebuilt after it stopped under
/// [`REBUILD`], holding the `seq` it stopped at: a delete that runs out of
/// tries again at that `seq` shows a rebuild didn't help.
const REBUILT_FOR: &str = "copy_rebuilt_for";
/// The version a copy is stopped under when a delete ran out of tries
/// again after a rebuild: this machine's own database can't be written.
/// Each Sync now tries the delete once more, never rebuilding the copy.
pub const OWN_DATABASE: &str = "own-database";
/// The version a copy is stopped under to be rebuilt at the next Sync now,
/// which rebuilds any copy stopped under another version than this one.
pub const REBUILD: &str = "rebuild";

/// The `sync_state` key, in a copy, of its machine's name as its last
/// operation's writer gave it.
pub const COPY_MACHINE_NAME: &str = "copy_machine_name";
/// The `sync_state` key of this machine's own cursor, in its database: the
/// last `seq` it has seen, which its operations carry as `base_seq` and
/// it reports to the service.
pub const CURSOR: &str = "cursor";
/// The `sync_state` key, in this machine's database, of the operation it
/// stopped at because this build can't read it: an [`UpdateRequired`]
/// (sync-service FR-021). Until that operation reads, nothing after it
/// applies.
pub const UPDATE_REQUIRED: &str = "update_required";

/// The first operation the service relayed that this build can't read: an
/// unknown kind, or an envelope or body version newer than it reads. This
/// machine's cursor stays before it and nothing after it applies, in its
/// own database or a copy, until a build that reads it takes it
/// (sync-service FR-021, FR-050).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateRequired {
    /// The service's sequence number of the operation.
    pub seq: i64,
    /// The operation's global ID.
    pub op: String,
    /// The writing machine's global ID.
    pub machine: String,
    /// The operation's kind, as its envelope gives it.
    pub kind: String,
    /// Why this build can't read it.
    pub why: String,
    /// The Orc Notes version that stopped at it.
    pub version: String,
}

/// The operation this machine stopped at because this build can't read it,
/// if it did. Every reader of the stop reads it here, so a stop at or below
/// this machine's cursor, which another process applied past, reads as
/// none: it ends no rebuild or pull of a copy, and no notice or status
/// gives it (review round 2 of PR #240, M).
pub fn update_required(data: &Path) -> Result<Option<UpdateRequired>> {
    if !data.join(orcnotes_core::store::DATABASE_FILE).exists() {
        return Ok(None);
    }
    let store = Store::open(data)?;
    update_required_in(store.connection())
}

/// [`update_required`], read through `conn`, as the app reads it read-only.
/// The stop and the cursor are read in one statement, so one snapshot, never
/// a cursor another process moved between two reads (review round 3 of PR
/// #240, L1).
pub fn update_required_in(conn: &rusqlite::Connection) -> Result<Option<UpdateRequired>> {
    use rusqlite::OptionalExtension;
    let read: Option<(String, i64)> = conn
        .query_row(
            "SELECT stop.value,
                    COALESCE((SELECT CAST(cursor.value AS INTEGER)
                                FROM sync_state AS cursor WHERE cursor.key = ?2), 0)
               FROM sync_state AS stop WHERE stop.key = ?1",
            [UPDATE_REQUIRED, CURSOR],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(read.and_then(|(text, at)| {
        serde_json::from_str::<UpdateRequired>(&text)
            .ok()
            .filter(|stop| stop.seq > at)
    }))
}

/// The stop as recorded, stale or not: only applying operations reads it
/// so, to clear a stale one.
fn recorded_stop(conn: &rusqlite::Connection) -> Result<Option<UpdateRequired>> {
    Ok(read_text(conn, UPDATE_REQUIRED)?.and_then(|text| serde_json::from_str(&text).ok()))
}

/// Clears the recorded stop.
fn clear_update_required(data: &Path) -> Result<()> {
    let mut store = Store::open(data)?;
    store.write_unscoped(|tx| {
        tx.execute("DELETE FROM sync_state WHERE key = ?1", [UPDATE_REQUIRED])?;
        Ok(())
    })
}

/// Records `stop` while this machine's cursor is still before it, checked
/// in the same transaction, and says whether it did. A cursor at or past
/// it means another process already applied the operation, as a newer CLI
/// does beside an older app during an update, so there's nothing to stop
/// at (review round 1 of PR #240, M3).
fn record_update_required(data: &Path, stop: &UpdateRequired) -> Result<bool> {
    let mut store = Store::open(data)?;
    store.write_unscoped(|tx| {
        if read_key(tx, CURSOR)?.unwrap_or(0) >= stop.seq {
            return Ok(false);
        }
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![UPDATE_REQUIRED, serde_json::to_string(stop)?],
        )?;
        Ok(true)
    })
}

/// Why the whole of an operation sent in parts can't apply, once its parts
/// are joined: this build can't read it, so this machine stops at its last
/// part, or its text isn't an envelope at all.
pub(crate) enum Unjoined {
    UpdateRequired(Box<UpdateRequired>),
    Malformed(String),
}

/// Reads the whole that the parts of an operation, the last of them `op`,
/// join into as `text`, as [`readable`] reads a relayed envelope: one this
/// build can't read stops this machine at `op`, as a whole relayed at
/// once would (review round 1 of PR #240, M2).
pub(crate) fn read_joined(op: &Relayed, text: &str) -> std::result::Result<Envelope, Unjoined> {
    let raw: serde_json::Value = serde_json::from_str(text)
        .map_err(|error| Unjoined::Malformed(format!("stored data is malformed: {error}")))?;
    readable(&raw).map_err(|why| {
        let of = match &op.envelope.operation {
            Operation::OperationPart(body) => body.args.of.clone(),
            _ => op.envelope.op.clone(),
        };
        Unjoined::UpdateRequired(Box::new(UpdateRequired {
            seq: op.seq,
            op: raw["op"].as_str().map_or(of, str::to_owned),
            machine: op.envelope.machine.clone(),
            kind: raw["kind"].as_str().unwrap_or_default().to_owned(),
            why,
            version: orcnotes_core::VERSION.to_owned(),
        }))
    })
}

/// Reads the envelope the service relayed in `raw`, or says why this build
/// can't: a kind or field it doesn't know, or an envelope or body version
/// newer than it reads (ADR 0019). The body version is checked against the
/// newest this build reads for the kind, so a version a later build adds is
/// refused here, before any of it applies.
pub(crate) fn readable(raw: &serde_json::Value) -> std::result::Result<Envelope, String> {
    let envelope = Envelope::from_json(&raw.to_string()).map_err(|error| error.message)?;
    if envelope.v != orcnotes_core::sync::operation::ENVELOPE_VERSION {
        return Err(format!(
            "its envelope is version {}, which this build doesn't read",
            envelope.v
        ));
    }
    let version = envelope.operation.common(|common| common.v);
    let newest = envelope.operation.readable_body_version();
    if version == 0 || version > newest {
        return Err(format!(
            "its body is version {version}, which this build doesn't read: it reads up to version {newest}"
        ));
    }
    Ok(envelope)
}

/// One operation as the service relays it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Relayed {
    pub seq: i64,
    pub received_at: String,
    pub envelope: Envelope,
}

/// A copy that stopped: its machine, the service's `seq` of the operation
/// it stopped at, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stopped {
    pub machine: String,
    /// The service's sequence number of the operation, not the machine's
    /// own count.
    pub seq: i64,
    pub why: String,
    /// The Orc Notes version that stopped it: a copy starts again only on
    /// another version, which may read or apply what this one couldn't.
    #[serde(default)]
    pub version: String,
    /// What kind of stop it is, read from `why`, for the plain line people
    /// read (review of PR #129).
    #[serde(default)]
    pub cause: Cause,
}

/// What kind of stop a copy's is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// This build can't read the operation: its envelope, body, kind,
    /// fields, or schema are newer. Another version usually can.
    Unreadable,
    /// Replay re-judged the holds the operation recorded, as copies did
    /// before 0.5.1; the copy starts again by itself (issue #114).
    HoldsDiffered,
    /// Anything else, such as a row the operation names that the copy
    /// doesn't hold.
    #[default]
    Other,
}

impl Cause {
    /// The kind of a stop for the reason `why`.
    pub fn of(why: &str) -> Cause {
        if why.starts_with(crate::operations::HOLDS_DIFFER) {
            return Cause::HoldsDiffered;
        }
        let unreadable = [
            "this build doesn't",
            "this version doesn't",
            "can't be applied at schema",
            "unknown variant",
            "unknown field",
        ];
        if unreadable.iter().any(|sign| why.contains(sign)) {
            Cause::Unreadable
        } else {
            Cause::Other
        }
    }
}

impl Stopped {
    /// The stop as one plain line for the CLI's text, naming the machine as
    /// `name`, chosen by its [`Cause`] (issue #114); the reason itself, which
    /// may be a long technical message, stays in the JSON as `why`.
    pub fn line(&self, name: &str) -> String {
        let what = match self.cause {
            Cause::Unreadable => {
                "this version of Orc Notes can't read it. Updating Orc Notes usually fixes it: the copy starts again at the next `orcnotes sync now` under another version"
            }
            Cause::HoldsDiffered => {
                "an earlier version of Orc Notes couldn't apply it. It starts again at the next `orcnotes sync now`"
            }
            Cause::Other if self.version == OWN_DATABASE => {
                "writing this machine's own database failed while applying a workspace's delete, even after the copy was rebuilt. Fix the database; each `orcnotes sync now` tries the delete again"
            }
            Cause::Other if self.version == REBUILD => {
                "this copy couldn't apply it. It's rebuilt at the next `orcnotes sync now`"
            }
            Cause::Other => "this copy couldn't apply it",
        };
        format!(
            "The copy of {name} stopped at the service's operation {}: {what}. `--json` gives the full reason.",
            self.seq
        )
    }

    fn new(machine: &str, seq: i64, why: impl Into<String>) -> Stopped {
        let why = why.into();
        Stopped {
            machine: machine.to_owned(),
            seq,
            cause: Cause::of(&why),
            why,
            version: orcnotes_core::VERSION.to_owned(),
        }
    }
}

/// A copy waiting to apply its machine's delete again, because writing
/// this machine's own database failed: the copy's machine, the delete's
/// `seq`, how many tries failed so far, and why the last did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retrying {
    pub machine: String,
    pub seq: i64,
    pub tries: u32,
    pub why: String,
}

/// What applying a batch did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    /// How many operations a copy applied.
    pub applied: usize,
    /// This machine's cursor after the batch.
    pub cursor: i64,
    /// The copies that stopped in this batch.
    pub stopped: Vec<Stopped>,
    /// The deletes ignored in this batch, each saying which: one a machine
    /// sent of a workspace its copy doesn't hold (workspace-delete FR-011).
    pub ignored: Vec<String>,
    /// The deletes that wait to be tried again in this batch.
    pub retrying: Vec<Retrying>,
    /// How many operations this machine's own database applied or took back
    /// in this batch, each arrival, rewind and operation applied again
    /// counted once.
    pub replays: usize,
    /// The operation sent in parts whose joined whole this build can't
    /// read: the batch ended before it, this machine's cursor before it.
    pub update_required: Option<UpdateRequired>,
}

/// Where the copy of the machine `machine` lives in the data folder `data`.
pub fn copy_dir(data: &Path, machine: &str) -> PathBuf {
    data.join("sync").join("machines").join(machine)
}

/// The file in a copy's folder that says the copy is being rebuilt, so
/// readers leave it out until it's whole (sync-service FR-026).
pub const REBUILDING: &str = "rebuilding";

/// The folder that holds every copy.
pub fn copies_dir(data: &Path) -> PathBuf {
    data.join("sync").join("machines")
}

/// Whether `machine` is a machine's global ID: hex digits and dashes only,
/// so it names a folder inside the copies and nowhere else.
fn is_machine_id(machine: &str) -> bool {
    !machine.is_empty()
        && machine.len() <= 64
        && machine.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// This machine's cursor, the last `seq` it has seen; 0 before the first.
pub fn cursor(data: &Path) -> Result<i64> {
    let store = Store::open(data)?;
    read_key(store.connection(), CURSOR).map(|value| value.unwrap_or(0))
}

pub(crate) fn read_key(conn: &rusqlite::Connection, key: &str) -> Result<Option<i64>> {
    use rusqlite::OptionalExtension;
    let value: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()?;
    Ok(value.and_then(|value| value.parse().ok()))
}

/// Every copy that has stopped, and why.
pub fn stopped(data: &Path) -> Result<Vec<Stopped>> {
    let mut all = Vec::new();
    let Ok(entries) = std::fs::read_dir(copies_dir(data)) else {
        return Ok(all);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.join(orcnotes_core::store::DATABASE_FILE).exists() {
            continue;
        }
        // A copy that won't open, as one mid-rebuild or at a newer schema,
        // is left out rather than failing every read (review of PR #129).
        if let Some(stopped) = read_stop(&path) {
            all.push(stopped);
        }
    }
    Ok(all)
}

/// The stop recorded in the copy in `dir`, with its [`Cause`] read from its
/// reason; none when it isn't stopped or won't open. It reads the copy
/// read-only, so it never creates, backs up, or migrates a copy, which only
/// its applier does under `apply.lock` (review of the phase-4 PR).
fn read_stop(dir: &Path) -> Option<Stopped> {
    use orcnotes_core::read_only::{self, Opened};
    use rusqlite::OptionalExtension;
    let Ok(Opened::Ready(store)) = read_only::open(dir) else {
        return None;
    };
    let text: String = store
        .connection()
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [STOPPED],
            |row| row.get(0),
        )
        .optional()
        .ok()??;
    let mut stopped: Stopped = serde_json::from_str(&text).ok()?;
    stopped.cause = Cause::of(&stopped.why);
    Some(stopped)
}

/// The `sync_state` key holding the ID of the operation at this machine's
/// cursor, so a service restored from an earlier backup, which numbers new
/// operations with `seq`s it gave before, is noticed (review B M2 of PR
/// #101).
const CURSOR_OP: &str = "cursor_op";

/// This machine's identities, `this_machine`, the one it connects as, and
/// every earlier one its database recorded (issue #235); opening no
/// database that isn't there.
pub(crate) fn own_identities(
    data: &Path,
    this_machine: &str,
) -> Result<std::collections::HashSet<String>> {
    if !data.join(orcnotes_core::store::DATABASE_FILE).exists() {
        return Ok([this_machine.to_owned()].into());
    }
    orcnotes_core::sync::identity::own(Store::open(data)?.connection(), this_machine)
}

/// Stores `seq` under `key` unless what's stored is already past it, so a
/// cursor never moves back except by [`reset`].
pub(crate) fn advance(tx: &rusqlite::Connection, key: &str, seq: i64) -> Result<()> {
    tx.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE
           SET value = CAST(MAX(CAST(value AS INTEGER), CAST(excluded.value AS INTEGER)) AS TEXT)",
        rusqlite::params![key, seq.to_string()],
    )?;
    Ok(())
}

/// Applies `ops`, a page of them, in order: each other machine's into the
/// copy of the machine that holds its workspace, or, for a workspace held
/// here, into this machine's own database ([`crate::linked::Own`]), where
/// this machine's own operations, relayed back, are confirmed.
///
/// The copies are saved in one go: each stays open, its `apply.lock` and one
/// transaction held, until the page ends, or until they've been held for
/// [`MOST_HELD`] ([`OpenCopies`]). This machine's cursor moves last, once
/// every copy is saved, so a process that ends anywhere before leaves a page
/// that comes again, and each copy passes by what it saved. When applying an
/// operation fails here, as on a full disk, what came before it is saved and
/// the cursor stays, so the next catch-up goes on from it.
///
/// This machine's own database commits as it goes, at most
/// [`crate::linked::PER_TRANSACTION`] operations a transaction, or as many
/// as it rewound, the operations applied into copies meanwhile counted too;
/// and before an operation applied into a copy whose `apply.lock` another
/// applier holds, so this database's write lock is never held while it waits
/// for one; that names instructions, which it reads from this database as
/// committed; or that creates or shares a workspace, or is a share's part,
/// which may build a whole workspace in the copy.
pub fn apply(data: &Path, this_machine: &str, ops: &[Relayed]) -> Result<Applied> {
    let mut own = crate::linked::Own::new(data);
    let mut open = OpenCopies::new(data);
    let ran = apply_page(data, this_machine, ops, &mut own, &mut open);
    let (mut applied, done) = open.saved(ran)?;
    end_here_in_a_test("saved");
    applied.replays = own.replays();
    own.finish(ops[..done].iter().max_by_key(|op| op.seq))?;
    applied.cursor = cursor(data)?;
    Ok(applied)
}

/// [`apply`]'s operations, their copies left in `open` to be saved: what it
/// did, and how many of `ops` this machine's cursor passes.
fn apply_page(
    data: &Path,
    this_machine: &str,
    ops: &[Relayed],
    own: &mut crate::linked::Own<'_>,
    open: &mut OpenCopies,
) -> Result<(Applied, usize)> {
    let mut applied = Applied::default();
    if SHARING {
        own.rejoin()?;
    }
    // This machine's own, under the identity it connects as or an earlier
    // one the admin removed (issue #235).
    let mine = own_identities(data, this_machine)?;
    for (index, op) in ops.iter().enumerate() {
        let machine = op.envelope.machine.as_str();
        if mine.contains(machine) {
            // Only a shared workspace's writes are held until they're back.
            if SHARING {
                own.echo(op)?;
            }
            continue;
        }
        if !is_machine_id(machine) {
            applied.stopped.push(Stopped::new(
                machine,
                op.seq,
                "the operation names a machine that isn't a machine's ID",
            ));
            continue;
        }
        // A delete writes this machine's own database through a connection
        // of its own, so what the catch-up applied there so far commits
        // first, and so does every copy, none held while it waits.
        if matches!(op.envelope.operation, Operation::WorkspaceDelete(_)) {
            own.commit_so_far()?;
            open.save()?;
        }
        let outcome = match route(data, &op.envelope) {
            Route::Own => own.arrive(op)?,
            // A copy that's free applies at once, beside the open
            // transaction here, so the next arrival here needn't rewind this
            // machine's backlog again (round 3 of PR #210's review, M). One
            // another applier holds is waited for only once what the
            // catch-up applied here has committed, so this database's write
            // lock is never held meanwhile. So is a create, a share, or a
            // share's part, which may build a whole workspace in the copy
            // (round 1 of PR #215's review, L2).
            Route::Copy(copy) => {
                own.alongside()?;
                if !instruction_gids(&op.envelope)?.is_empty()
                    || applies_into(&op.envelope.operation) == AppliesInto::KnownHolder
                {
                    own.commit_so_far()?;
                }
                apply_one(data, &copy, op, own, open)?
            }
            Route::Unsettled(copies) => {
                own.commit_so_far()?;
                settle(data, &copies, op, own, open)?
            }
        };
        match outcome {
            Outcome::Applied => applied.applied += 1,
            Outcome::Skipped => {}
            Outcome::Retry(retrying) => applied.retrying.push(retrying),
            Outcome::Stopped(stopped) => applied.stopped.push(stopped),
            Outcome::Ignored(why) => applied.ignored.push(why),
            // Nothing from it on applies, and the cursor stays before it.
            Outcome::UpdateRequired(stop) => {
                applied.update_required = Some(stop);
                return Ok((applied, index));
            }
        }
        end_here_in_a_test(&format!("applied:{}", op.seq));
        open.save_when_due()?;
    }
    Ok((applied, ops.len()))
}

/// Ends the process at `point`, with nothing closed or cleaned up, as a kill
/// does, when `ORCNOTES_TEST_END_AT` names it: how the tests end one in the
/// middle of a page. At the point `ORCNOTES_TEST_WAIT_AT` names it creates
/// the file `ORCNOTES_TEST_WAIT_FILE` names instead, and goes on once the
/// test deletes it. Only a debug build, as the tests run, reads them.
fn end_here_in_a_test(point: &str) {
    #[cfg(debug_assertions)]
    {
        let named = |name| std::env::var(name).is_ok_and(|at| at == point);
        if named("ORCNOTES_TEST_END_AT") {
            std::process::exit(ENDED_IN_A_TEST);
        }
        if named("ORCNOTES_TEST_WAIT_AT")
            && let Some(file) = std::env::var_os("ORCNOTES_TEST_WAIT_FILE").map(PathBuf::from)
        {
            let _ = std::fs::write(&file, "");
            while file.exists() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }
    let _ = point;
}

/// The exit code of a process [`end_here_in_a_test`] ended.
#[doc(hidden)]
pub const ENDED_IN_A_TEST: i32 = 86;

/// Moves this machine's cursor to `last`, unless it's already past it,
/// naming its operation.
pub(crate) fn move_cursor(tx: &rusqlite::Connection, last: &Relayed) -> Result<()> {
    let before = read_key(tx, CURSOR)?.unwrap_or(0);
    advance(tx, CURSOR, last.seq)?;
    if last.seq >= before {
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![CURSOR_OP, last.envelope.op],
        )?;
    }
    Ok(())
}

pub(crate) enum Outcome {
    Applied,
    Skipped,
    Stopped(Stopped),
    /// Applied as nothing, and logged.
    Ignored(String),
    /// Not applied: the copy waits and pulls the operation again at the
    /// next sync.
    Retry(Retrying),
    /// Not applied: the whole of an operation sent in parts, joined at its
    /// last part, is one this build can't read, so this machine stops at it.
    UpdateRequired(UpdateRequired),
}

/// The longest the copies a page is applied into stay held, their
/// `apply.lock`s and transactions, before they're saved and let go: what
/// another process's command that catches up too waits at most, beyond the
/// operation being applied. Measured on 2026-12-25 (docs/adr/0016-sync-transport.md).
const MOST_HELD: std::time::Duration = std::time::Duration::from_millis(100);

/// How long the copies are let go for once they've been held for
/// [`MOST_HELD`], so a process waiting for one gets it: a lock taken again at
/// once would go to this applier each time.
const LET_GO: std::time::Duration = std::time::Duration::from_millis(5);

/// The copies a page is being applied into, each with its `apply.lock` and a
/// transaction of its own, so applying an operation costs no opening,
/// closing, or waiting for the disk.
///
/// An applier waits for an `apply.lock` only while it holds none and no
/// transaction ([`OpenCopies::save`] first), so two never wait for each
/// other. Within a copy the `apply.lock` comes first, then its database's
/// write lock.
///
/// The copies commit one after another, so a process that ends in between
/// leaves some ahead of others. That changes nothing when the page comes
/// again, as long as no operation still to be applied again reads another
/// copy: the one thing that does is an instruction brought in from the copy
/// of the machine that owns it ([`import_instructions`]), so the other copies
/// are committed as they stand before it, and every copy after it. With
/// workspaces shared ([`SHARING`]), where routing reads every copy too, each
/// operation commits by itself.
struct OpenCopies {
    data: PathBuf,
    open: std::collections::BTreeMap<String, OpenCopy>,
    /// When the first of them was opened.
    since: Option<std::time::Instant>,
    /// Whether an operation read another copy since they were last saved.
    read_another: bool,
}

/// One copy of [`OpenCopies`]. The database closes before the lock goes.
struct OpenCopy {
    dir: PathBuf,
    /// Opened at its first operation; out of here only while a replay,
    /// which takes a store and gives it back, has it.
    store: Option<Store>,
    /// The operation sent in parts whose parts held here are known to be
    /// none from before a rewrite, so a rewritten part doesn't read them all
    /// again.
    rewritten: Option<String>,
    /// Its `apply.lock`; none when the caller holds it, as a rebuild does.
    _lock: Option<std::fs::File>,
}

impl OpenCopies {
    fn new(data: &Path) -> OpenCopies {
        OpenCopies {
            data: data.to_owned(),
            open: Default::default(),
            since: None,
            read_another: false,
        }
    }

    /// Whether the copy of `machine` is open here.
    fn holds(&self, machine: &str) -> bool {
        self.open.contains_key(machine)
    }

    /// Opens the copy of `machine`, whose `apply.lock` is `lock`, or the
    /// caller's to hold.
    fn add(&mut self, machine: &str, lock: Option<std::fs::File>) {
        self.since.get_or_insert_with(std::time::Instant::now);
        self.open.insert(
            machine.to_owned(),
            OpenCopy {
                dir: copy_dir(&self.data, machine),
                store: None,
                rewritten: None,
                _lock: lock,
            },
        );
    }

    /// Applies `op` into the copy of `machine`, open here or its lock held by
    /// the caller; `pulling` while the copy pulls its machine's operations
    /// again, which it otherwise waits for.
    fn apply(&mut self, machine: &str, op: &Relayed, pulling: bool) -> Result<Outcome> {
        if !self.holds(machine) {
            self.add(machine, None);
        }
        let mut copy = self.open.remove(machine).expect("added above");
        let outcome = copy.apply(op, pulling, self);
        self.open.insert(machine.to_owned(), copy);
        outcome
    }

    /// Commits every copy's transaction, keeping it open and locked. When
    /// one fails, the others still commit, and the first failure is given.
    fn commit(&mut self) -> Result<()> {
        let mut committed = Ok(());
        for copy in self.open.values_mut() {
            let one = copy.commit();
            if committed.is_ok() {
                committed = one;
            }
            #[cfg(debug_assertions)]
            {
                use std::sync::atomic::{AtomicUsize, Ordering};
                static COMMITS: AtomicUsize = AtomicUsize::new(1);
                let commit = COMMITS.fetch_add(1, Ordering::Relaxed);
                end_here_in_a_test(&format!("committed:{commit}"));
            }
        }
        committed
    }

    /// Commits every copy and lets go of it.
    fn save(&mut self) -> Result<()> {
        let committed = self.commit();
        self.open.clear();
        self.since = None;
        self.read_another = false;
        committed
    }

    /// Saves the copies after an operation when they're due: after each one
    /// that read another copy, after every one with workspaces shared, and
    /// once they've been held for [`MOST_HELD`].
    fn save_when_due(&mut self) -> Result<()> {
        self.save_when_read()?;
        if self.since.is_some_and(|since| since.elapsed() >= MOST_HELD) {
            self.save()?;
            std::thread::sleep(LET_GO);
        }
        Ok(())
    }

    /// [`OpenCopies::save_when_due`] for copies whose `apply.lock`s the
    /// caller holds throughout, so saving them early lets no one in.
    fn save_when_read(&mut self) -> Result<()> {
        if SHARING || self.read_another {
            return self.save();
        }
        Ok(())
    }

    /// Saves the copies whatever `ran`, applying operations into them, came
    /// to, and gives that: an operation that fails keeps what came before it.
    fn saved<T>(&mut self, ran: Result<T>) -> Result<T> {
        let saved = self.save();
        let ran = ran?;
        saved?;
        Ok(ran)
    }
}

/// Applies `op` into the copy of `machine`, or where it turns out to apply
/// once that copy's `apply.lock` is this applier's. While another applier
/// holds it, this one saves and lets go of everything it holds before it
/// waits.
fn apply_one(
    data: &Path,
    machine: &str,
    op: &Relayed,
    own: &mut crate::linked::Own<'_>,
    open: &mut OpenCopies,
) -> Result<Outcome> {
    let mut machine = machine.to_owned();
    let mut settled = false;
    while !open.holds(&machine) {
        let dir = copy_dir(data, &machine);
        std::fs::create_dir_all(&dir)?;
        let lock = match try_lock_copy(&dir)? {
            Some(lock) => lock,
            None => {
                own.commit_so_far()?;
                open.save()?;
                lock_copy(&dir)?
            }
        };
        // Where it applies is settled once the copy is this applier's:
        // linked here while this waited, it applies here now; and a copy that
        // was being rebuilt, or couldn't be read, may turn out not to hold the
        // workspace after all (review of PR #209, L2).
        match route(data, &op.envelope) {
            Route::Own if !settled => {
                drop(lock);
                return own.arrive(op);
            }
            Route::Copy(elsewhere) if !settled && elsewhere != machine => {
                drop(lock);
                machine = elsewhere;
                settled = true;
            }
            Route::Unsettled(copies) if !settled => {
                drop(lock);
                own.commit_so_far()?;
                return settle(data, &copies, op, own, open);
            }
            _ => open.add(&machine, Some(lock)),
        }
    }
    open.apply(&machine, op, false)
}

/// Applies `op`, which none of `copies` could say it holds, once each is
/// whole: each copy's `apply.lock` is waited for in turn, as a rebuild
/// holds it, and the route read again. One still unsettled is left only
/// while one of `copies` has the rebuilding marker, a rebuild that ended
/// partway: the copies that can't say are rebuilt from the service's first
/// operation at the next Sync now, which routes it again, rather than one
/// that doesn't hold its workspace stopping on it while the one that does
/// misses it (round 3 of PR #209's review, L). With no marker, nothing
/// would rebuild them, so it fails before this machine's cursor moves, and
/// the next sync tries the operation again (round 1 of PR #215's review,
/// L1). The caller holds no transaction of `own`.
fn settle(
    data: &Path,
    copies: &[String],
    op: &Relayed,
    own: &mut crate::linked::Own<'_>,
    open: &mut OpenCopies,
) -> Result<Outcome> {
    // Nothing is held while this waits, its own copies' locks included.
    open.save()?;
    for copy in copies {
        let dir = copy_dir(data, copy);
        if try_lock_copy(&dir)?.is_none() {
            waiting_to_settle();
            drop(lock_copy(&dir)?);
        }
    }
    match route(data, &op.envelope) {
        Route::Own => own.arrive(op),
        Route::Copy(copy) => apply_one(data, &copy, op, own, open),
        Route::Unsettled(copies)
            if copies
                .iter()
                .any(|copy| copy_dir(data, copy).join(REBUILDING).exists()) =>
        {
            Ok(Outcome::Skipped)
        }
        Route::Unsettled(copies) => Err(orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::Storage,
            format!(
                "the service's operation {} can't be applied yet: none of the copies here of the machines {} can be read to say whether it holds the operation's workspace, and none is being rebuilt, so this machine's cursor stays before it; run `orcnotes sync now` again, and if this repeats, tell the user what this message says",
                op.seq,
                copies.join(", ")
            ),
        )
        .with_details(serde_json::json!({"seq": op.seq, "copies": copies}))),
    }
}

/// Says [`settle`] is about to wait for a copy's `apply.lock` that another
/// applier holds. A debug build, as the tests run, creates the file
/// `ORCNOTES_TEST_SETTLE_WAITING` names, so a test holding that lock lets
/// go only once the wait has begun; a release build ignores the variable.
fn waiting_to_settle() {
    #[cfg(debug_assertions)]
    if let Some(file) = std::env::var_os("ORCNOTES_TEST_SETTLE_WAITING").filter(|f| !f.is_empty()) {
        let _ = std::fs::write(file, "");
    }
}

/// Where another machine's operation applies on this machine
/// (sync-service FR-040).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Route {
    /// This machine's own database, which holds its workspace: linked here.
    Own,
    /// The copy of this machine, by its global ID.
    Copy(String),
    /// One of these copies, by their machines' global IDs, the writer's
    /// first: none of them can say whether it holds the workspace, being
    /// rebuilt or unreadable, and no other copy is known to (round 3 of PR
    /// #209's review, L).
    Unsettled(Vec<String>),
}

/// Where `envelope`, another machine's operation, applies: into this
/// machine's own database when it holds the workspace, linked here; into
/// its writer's copy when that copy holds it, the writer's own; into the
/// copy of another machine that holds it, the machine that first shared it;
/// and otherwise into its writer's copy, as a machine-level operation and a
/// delete always do.
fn route(data: &Path, envelope: &Envelope) -> Route {
    route_during(data, envelope, None)
}

/// [`route`] while the copy of `rebuilding` is rebuilt, its partly built
/// database read as it stands: what a rebuild of that copy applies.
fn route_during(data: &Path, envelope: &Envelope, rebuilding: Option<&str>) -> Route {
    route_of(
        data,
        &envelope.machine,
        envelope.workspace.as_deref(),
        applies_into(&envelope.operation),
        rebuilding,
    )
}

/// Which copy `operation`'s kind lets it apply into.
fn applies_into(operation: &Operation) -> AppliesInto {
    match operation {
        Operation::WorkspaceDelete(_) | Operation::MachineSnapshot(_) => AppliesInto::Writer,
        Operation::WorkspaceCreate(_) | Operation::WorkspaceSnapshot(_) => AppliesInto::KnownHolder,
        Operation::OperationPart(body) if body.args.workspace_name.is_some() => {
            AppliesInto::KnownHolder
        }
        _ => AppliesInto::Holder,
    }
}

/// Where an operation that this build can't read would apply, from its
/// envelope as relayed: its writer, workspace, and kind.
fn route_raw(data: &Path, raw: &serde_json::Value, rebuilding: Option<&str>) -> Route {
    let machine = raw["machine"].as_str().unwrap_or_default();
    let applies = match raw["kind"].as_str() {
        Some("workspace.delete" | "machine.snapshot") => AppliesInto::Writer,
        Some("workspace.create" | "workspace.snapshot") => AppliesInto::KnownHolder,
        Some("operation.part") if raw["body"]["workspace_name"].is_string() => {
            AppliesInto::KnownHolder
        }
        _ => AppliesInto::Holder,
    };
    route_of(
        data,
        machine,
        raw["workspace"].as_str(),
        applies,
        rebuilding,
    )
}

/// Which copy an operation's kind lets it apply into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppliesInto {
    /// Its writer's copy always: a machine-level operation, and a delete.
    Writer,
    /// The copy known to hold its workspace, or its writer's, never one
    /// that can't say: a workspace's first operation, and a share, which
    /// makes or replaces it, and the share's parts.
    KnownHolder,
    /// The copy that holds its workspace.
    Holder,
}

/// Where an operation by `machine` of the workspace `gid` applies, as its
/// kind's `applies` lets it. The writer's own copy wins whenever it holds
/// the workspace. A copy being rebuilt, or one that can't be read, may hold
/// the workspace: with no copy known to hold it and the writer's copy known
/// not to, the operation goes to that copy, whose applier settles the route
/// once the copy is whole (review of PR #209, L2); with the writer's copy
/// unable to say too, the route is [`Route::Unsettled`] (round 3 of that
/// review, L). Neither decides an
/// operation the writer's copy may hold, nor a share or a workspace's first
/// operation: one copy rebuilt while the writer writes never takes the
/// writer's workspace (review round 2 of PR #209, H2). The copy of
/// `rebuilding`, when given, is read as it stands. With no workspace shared
/// ([`SHARING`]), each machine's operations apply only into its own copy.
fn route_of(
    data: &Path,
    machine: &str,
    gid: Option<&str>,
    applies: AppliesInto,
    rebuilding: Option<&str>,
) -> Route {
    let sender = Route::Copy(machine.to_owned());
    let Some(gid) = gid else {
        return sender;
    };
    if !SHARING || applies == AppliesInto::Writer {
        return sender;
    }
    if linked_here(data, gid) {
        return Route::Own;
    }
    let holds = |copy: &str| holds_workspace(&copy_dir(data, copy), gid, rebuilding == Some(copy));
    let writers = holds(machine);
    if writers == Some(true) {
        return sender;
    }
    let Ok(entries) = std::fs::read_dir(copies_dir(data)) else {
        return sender;
    };
    let mut holders = Vec::new();
    let mut unknown = Vec::new();
    for entry in entries.flatten() {
        let Some(copy) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !is_machine_id(&copy) || copy == machine {
            continue;
        }
        match holds(&copy) {
            Some(true) => holders.push(copy),
            Some(false) => {}
            None => unknown.push(copy),
        }
    }
    holders.sort();
    unknown.sort();
    if let Some(holder) = holders.into_iter().next() {
        return Route::Copy(holder);
    }
    if applies != AppliesInto::Holder || unknown.is_empty() {
        return sender;
    }
    // The writer's copy can't say either: which copy holds it is settled
    // once each is whole, never by guessing the writer's.
    if writers.is_none() {
        let mut copies = vec![machine.to_owned()];
        copies.extend(unknown);
        return Route::Unsettled(copies);
    }
    unknown.into_iter().next().map_or(sender, Route::Copy)
}

/// Whether this machine's own database, in `data`, holds the workspace
/// with global ID `gid` as its own or linked here: one it made, or one a
/// checkout here links. A workspace received before copies (schema 6) that
/// no checkout links leaves its operations to its owner's copy (review of
/// PR #209, M2).
fn linked_here(data: &Path, gid: &str) -> bool {
    let Some(conn) = open_read_only(data) else {
        return false;
    };
    conn.query_row(
        "SELECT 1 FROM workspaces
          WHERE gid = ?1 AND (received_at IS NULL OR repo_root IS NOT NULL)",
        [gid],
        |_| Ok(()),
    )
    .is_ok()
}

/// A read-only connection to the database in `dir`, which never creates or
/// migrates it; `None` when there's none, or it can't be opened.
pub(crate) fn open_read_only(dir: &Path) -> Option<rusqlite::Connection> {
    let path = dir.join(orcnotes_core::store::DATABASE_FILE);
    if !path.exists() {
        return None;
    }
    let conn = rusqlite::Connection::open_with_flags(
        &path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let _ = conn.busy_timeout(orcnotes_core::store::BUSY_TIMEOUT);
    Some(conn)
}

/// Whether the copy in `dir` holds the workspace with global ID `gid`:
/// `None` when it can't tell, because the copy is being rebuilt or can't be
/// read. A copy being rebuilt is read as it stands when `as_it_stands`,
/// as its own rebuild reads it.
fn holds_workspace(dir: &Path, gid: &str, as_it_stands: bool) -> Option<bool> {
    if !as_it_stands && dir.join(REBUILDING).exists() {
        return None;
    }
    if !dir.join(orcnotes_core::store::DATABASE_FILE).exists() {
        return Some(false);
    }
    let conn = open_read_only(dir)?;
    match conn.query_row("SELECT 1 FROM workspaces WHERE gid = ?1", [gid], |_| Ok(())) {
        Ok(()) => Some(true),
        Err(rusqlite::Error::QueryReturnedNoRows) => Some(false),
        Err(_) => None,
    }
}

/// Whether `envelope` applies into the copy of `machine` on this machine,
/// with data folder `data`: what a rebuild or a pull again of that copy
/// applies.
fn routes_to(data: &Path, machine: &str, envelope: &Envelope) -> bool {
    route(data, envelope) == Route::Copy(machine.to_owned())
}

/// [`routes_to`] for a rebuild of the copy of `machine`, which reads that
/// copy as it stands.
fn routes_to_rebuilt(data: &Path, machine: &str, envelope: &Envelope) -> bool {
    route_during(data, envelope, Some(machine)) == Route::Copy(machine.to_owned())
}

/// The folder whose `apply.lock` serializes applying other machines'
/// operations into this machine's own database.
pub(crate) fn linked_dir(data: &Path) -> PathBuf {
    data.join("sync").join("linked")
}

/// Takes the copy in `dir`'s `apply.lock`: one applier at a time per copy,
/// across processes and threads, since the app's worker and a Sync now may
/// both apply the same operation, and the cursor is read before the
/// operation's own transaction. Released when the file is dropped.
pub(crate) fn lock_copy(dir: &Path) -> Result<std::fs::File> {
    std::fs::create_dir_all(dir)?;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("apply.lock"))?;
    lock.lock()?;
    Ok(lock)
}

/// Takes the copy in `dir`'s `apply.lock` if no one holds it, or `None`
/// while another process or thread does, such as a rebuild that's running.
fn try_lock_copy(dir: &Path) -> Result<Option<std::fs::File>> {
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("apply.lock"))?;
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => Err(error.into()),
    }
}

/// Records, in the database in `data`, that this machine is `machine`,
/// named `name`, as the connection says, so a copy that takes in one of its
/// own instructions knows it as this machine's ([`import_instructions`]).
/// Before, only a CLI command's keeping of other machines' instructions
/// recorded it, so a machine that ran only `sync connect`, `sync now`, or
/// the app wrote its own instructions into copies with no owner, as the
/// copy's machine's own (issue #173). Each copy that holds such a row gets
/// its owner back; one being applied or rebuilt now is left for the next
/// time. Sync now and the app's worker, when its stream opens, call it.
pub fn know_this_machine(data: &Path, machine: &str, name: &str) -> Result<()> {
    if !data.join(orcnotes_core::store::DATABASE_FILE).exists() {
        return Ok(());
    }
    let mut store = Store::open(data)?;
    let own: Vec<String> = store.write_unscoped(|tx| {
        orcnotes_core::instruction::record_this_machine(tx, machine, name)?;
        let mut stmt = tx.prepare(
            "SELECT gid FROM instructions
              WHERE workspace_id IS NULL AND owner_machine IS NULL AND gid IS NOT NULL",
        )?;
        let own = stmt
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(own)
    })?;
    if own.is_empty() {
        return Ok(());
    }
    let Ok(entries) = std::fs::read_dir(copies_dir(data)) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let is_copy = entry
            .file_name()
            .to_str()
            .is_some_and(|id| is_machine_id(id) && id != machine);
        if !is_copy || !dir.join(orcnotes_core::store::DATABASE_FILE).exists() {
            continue;
        }
        // A copy whose lock is held, or can't be taken at all, is left for
        // the next time, never failing the sync (review of PR #175).
        let Ok(Some(_lock)) = try_lock_copy(&dir) else {
            continue;
        };
        // A copy this build can't open, as one at a newer schema, keeps
        // its rows; its own stop says why. One that can't be written now,
        // as one busy, is tried again the next time, never failing the sync.
        let Ok(mut copy) = Store::open(&dir) else {
            continue;
        };
        let _ = copy.write_unscoped(|tx| {
            for gid in &own {
                tx.execute(
                    "UPDATE instructions SET owner_machine = ?1
                      WHERE gid = ?2 AND workspace_id IS NULL AND owner_machine IS NULL",
                    rusqlite::params![machine, gid],
                )?;
            }
            Ok(())
        });
    }
    Ok(())
}

/// The machines whose copy carries the rebuilding marker: being rebuilt
/// now, or left mid-rebuild by a process that ended (review round 3 of
/// #132, M1).
pub fn rebuilding(data: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(copies_dir(data)) else {
        return Vec::new();
    };
    let mut machines: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().join(REBUILDING).exists())
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .filter(|machine| is_machine_id(machine))
        .collect();
    machines.sort();
    machines
}

/// Applies `op` by itself into the copy in `dir`, whose `apply.lock` the
/// caller holds.
fn apply_locked(data: &Path, machine: &str, op: &Relayed) -> Result<Outcome> {
    let mut open = OpenCopies::new(data);
    let ran = open.apply(machine, op, false);
    open.saved(ran)
}

/// Why a copy's transaction can't go on: SQLite rolled all of it back, as it
/// does when the disk is full.
const ROLLED_BACK: &str = "saving another machine's work failed, and all of it since the copy was last saved was taken back";

impl OpenCopy {
    /// The copy's database, opened if it isn't yet.
    fn store(&mut self) -> Result<&mut Store> {
        if self.store.is_none() {
            let mut store = Store::open(&self.dir)?;
            // Whose copy this is, for a replay that asks which machine owns a
            // workspace the copy holds (round 1 of #245's review, L1).
            if let Some(machine) = self.dir.file_name().and_then(|name| name.to_str())
                && read_text(store.connection(), orcnotes_core::sync::links::COPY_MACHINE)?
                    .is_none()
            {
                store.write_unscoped(|tx| {
                    tx.execute(
                        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                        rusqlite::params![orcnotes_core::sync::links::COPY_MACHINE, machine],
                    )?;
                    Ok(())
                })?;
            }
            self.store = Some(store);
        }
        Ok(self.store.as_mut().expect("opened above"))
    }

    /// Commits the copy's transaction, if one is open.
    fn commit(&mut self) -> Result<()> {
        match self.store.as_mut() {
            Some(store) => store.end_catch_up(true),
            None => Ok(()),
        }
    }

    /// Runs `f`, which takes the store by value and gives it back.
    fn with_store<T>(&mut self, f: impl FnOnce(Store) -> (Store, T)) -> Result<T> {
        self.store()?;
        let (store, value) = f(self.store.take().expect("opened above"));
        self.store = Some(store);
        Ok(value)
    }

    /// Applies `op` into the copy, whose `apply.lock` is held, in the copy's
    /// transaction: all of it or, when that fails, none of it. `pulling`
    /// while the copy pulls its machine's operations again; `others`, the
    /// other copies open beside it.
    fn apply(&mut self, op: &Relayed, pulling: bool, others: &mut OpenCopies) -> Result<Outcome> {
        let store = self.store()?;
        if !store.catching_up() {
            store.begin_catch_up()?;
        }
        if self.passes_by(op, pulling)? {
            return Ok(Outcome::Skipped);
        }
        match &op.envelope.operation {
            // Another machine's delete of its own workspace (workspace-delete
            // FR-011), applied in place of replay. It clears the log of what
            // it removed, which no open transaction allows.
            Operation::WorkspaceDelete(_) => {
                self.commit()?;
                return self.apply_delete(op);
            }
            Operation::OperationPart(body) => {
                if let Some(outcome) = self.drop_older_parts(op, body)? {
                    return Ok(outcome);
                }
            }
            _ => {}
        }
        let atomic = self.store()?.begin_atomic()?;
        let applied = self.apply_whole(op, others);
        let store = self.store()?;
        if store.connection().is_autocommit() {
            // Nothing to keep or take back: the copy starts again from what
            // it last saved.
            self.store = None;
            return Err(match applied {
                Err(error) => error,
                Ok(_) => orcnotes_core::Error::new(orcnotes_core::ErrorCode::Storage, ROLLED_BACK),
            });
        }
        let ended = store.end_atomic(atomic, applied.is_ok());
        let outcome = applied?;
        ended?;
        Ok(outcome)
    }

    /// Whether the copy takes nothing from `op`: one it applied already, one
    /// that comes while it's stopped or waits to pull its machine's
    /// operations again, or one that isn't its to apply, which its cursor
    /// passes.
    fn passes_by(&mut self, op: &Relayed, pulling: bool) -> Result<bool> {
        let data = self.data();
        let store = self.store()?;
        if read_key(store.connection(), COPY_CURSOR)?.is_some_and(|seq| op.seq <= seq) {
            return Ok(true);
        }
        if read_text(store.connection(), STOPPED)?.is_some()
            || (!pulling && read_key(store.connection(), REPULL)?.is_some())
        {
            return Ok(true);
        }
        let envelope = &op.envelope;
        // An operation a later share held, logged as its conflict settled, is
        // passed by, as in this machine's own database (round 10 of #268's
        // review, R10-H1).
        if orcnotes_core::sync::undo::state_of(store.connection(), &envelope.op)?.is_some() {
            store.write_unscoped(|tx| advance(tx, COPY_CURSOR, op.seq))?;
            return Ok(true);
        }
        // An operation of a workspace linked here applies into this machine's
        // own database, never a copy (sync-service FR-040): a rebuild or a pull
        // again passes it by.
        if matches!(route(&data, envelope), Route::Own) {
            store.write_unscoped(|tx| advance(tx, COPY_CURSOR, op.seq))?;
            return Ok(true);
        }
        Ok(false)
    }

    /// This machine's data folder, which the copy is in.
    fn data(&self) -> PathBuf {
        self.dir.ancestors().nth(3).unwrap_or(&self.dir).to_owned()
    }

    /// Applies the delete `op` of a workspace of the copy's machine, outside
    /// any transaction of the copy.
    fn apply_delete(&mut self, op: &Relayed) -> Result<Outcome> {
        let data = self.data();
        let store = self.store()?;
        let envelope = &op.envelope;
        match orcnotes_core::sync::apply_workspace_delete(store, &data, envelope) {
            // This machine's own database failed: the copy waits and pulls
            // the delete again at the next sync, which retries it, up to
            // `DELETE_TRIES` tries; then it stops, saying why, and is
            // rebuilt at the next Sync now, which tries again.
            Ok(applied) if applied.own_failed.is_some() => {
                let why = applied.own_failed.unwrap_or_default();
                let earlier: Option<Retrying> = read_text(store.connection(), RETRYING)?
                    .and_then(|text| serde_json::from_str(&text).ok());
                let tries = earlier
                    .filter(|earlier| earlier.seq == op.seq)
                    .map_or(1, |earlier| earlier.tries + 1);
                if tries >= DELETE_TRIES {
                    store.write_unscoped(|tx| {
                        tx.execute(
                            "DELETE FROM sync_state WHERE key IN (?1, ?2, ?3)",
                            rusqlite::params![RETRYING, REPULL, REPULL_STARTED],
                        )?;
                        Ok(())
                    })?;
                    let workspace = envelope.workspace.as_deref().unwrap_or("?");
                    // Rebuilt once for this delete already, the copy isn't
                    // what fails: it stops until the database is fixed,
                    // rather than being fetched again at every Sync now.
                    let rebuilt = read_key(store.connection(), REBUILT_FOR)? == Some(op.seq);
                    let (why, version) = if rebuilt {
                        (
                            format!(
                                "writing this machine's own database failed {tries} times applying the delete of the workspace {workspace}, and rebuilding the copy didn't help, so this machine's database can't be written: {why}; fix it, then run `orcnotes sync now`, which tries the delete again"
                            ),
                            OWN_DATABASE,
                        )
                    } else {
                        (
                            format!(
                                "writing this machine's own database failed {tries} times applying the delete of the workspace {workspace}: {why}; the copy is rebuilt at the next Sync now, which tries the delete again"
                            ),
                            REBUILD,
                        )
                    };
                    let mut stopped = Stopped::new(&envelope.machine, op.seq, why);
                    stopped.version = version.to_owned();
                    record_stop(store, &stopped)?;
                    return Ok(Outcome::Stopped(stopped));
                }
                let retrying = Retrying {
                    machine: envelope.machine.clone(),
                    seq: op.seq,
                    tries,
                    why,
                };
                let text = serde_json::to_string(&retrying)?;
                store.write_unscoped(|tx| {
                    for (key, value) in [(REPULL, (op.seq - 1).to_string()), (RETRYING, text)] {
                        tx.execute(
                            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                            rusqlite::params![key, value],
                        )?;
                    }
                    Ok(())
                })?;
                Ok(Outcome::Retry(retrying))
            }
            Ok(applied) => {
                store.write_unscoped(|tx| {
                    advance(tx, COPY_CURSOR, op.seq)?;
                    tx.execute(
                        "DELETE FROM sync_state WHERE key IN (?1, ?2)",
                        [RETRYING, REBUILT_FOR],
                    )?;
                    Ok(())
                })?;
                let last = matches!(&envelope.operation,
                    Operation::WorkspaceDelete(body) if body.args.part >= body.args.parts);
                Ok(match (applied.removed.is_some() || applied.linked, last) {
                    (false, true) => Outcome::Ignored(format!(
                        "a delete from {} of the workspace {} its copy doesn't hold",
                        envelope.machine,
                        envelope.workspace.as_deref().unwrap_or("?")
                    )),
                    _ => Outcome::Applied,
                })
            }
            Err(error) => stop_copy(store, envelope, op.seq, error.message),
        }
    }

    /// Drops the parts held here of the operation the part `op`, `body`, is
    /// of, when `op` was rewritten by its machine's delete of a workspace
    /// (workspace-delete FR-010) and they come from before that: they'd join
    /// old slices to new ones, so the copy pulls its machine's operations
    /// again from the first of them (FR-011). `None` when there are none, so
    /// `op` applies. The parts are read only for a rewritten one, and once
    /// for each operation while the copy stays open, or a large share, sent
    /// in many parts, would be read again at each.
    fn drop_older_parts(
        &mut self,
        op: &Relayed,
        body: &orcnotes_core::sync::operation::Body<orcnotes_core::sync::operation::OperationPart>,
    ) -> Result<Option<Outcome>> {
        let part = &body.args;
        if body.v <= orcnotes_core::sync::operation::BODY_VERSION {
            self.rewritten = None;
            return Ok(None);
        }
        if self.rewritten.as_deref() == Some(part.of.as_str()) {
            return Ok(None);
        }
        let held = held_parts(self.store()?.connection(), &part.of)?;
        if held
            .iter()
            .all(|held| held.v > orcnotes_core::sync::operation::BODY_VERSION)
        {
            self.rewritten = Some(part.of.clone());
            return Ok(None);
        }
        let Some(first) = held.iter().map(|held| held.seq).min().flatten() else {
            // Parts from an earlier Orc Notes kept no sequence numbers to
            // pull from, so the copy is rebuilt from the start at the next
            // Sync now, as a copy an earlier version stopped is.
            let mut stopped = Stopped::new(
                &op.envelope.machine,
                op.seq,
                format!(
                    "the operation {} was rewritten while this copy held parts of it from an earlier Orc Notes, which kept no sequence numbers; the copy is rebuilt",
                    part.of
                ),
            );
            stopped.version = REBUILD.to_owned();
            record_stop(self.store()?, &stopped)?;
            return Ok(Some(Outcome::Stopped(stopped)));
        };
        // The old parts' text goes from the copy's files too (review of
        // #184), which clears its log: no open transaction allows that.
        self.commit()?;
        orcnotes_core::sync::receive::drop_securely(self.store()?, |tx| {
            tx.execute(
                "DELETE FROM sync_state WHERE key LIKE ?1",
                [format!("part:{}:%", part.of)],
            )?;
            tx.execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                rusqlite::params![REPULL, (first - 1).to_string()],
            )?;
            Ok(())
        })?;
        Ok(Some(Outcome::Skipped))
    }

    /// Keeps the part `op` of an operation until the last arrives, which
    /// applies the whole (review B H1 of PR #101): the whole its parts make,
    /// when it's the last, or else what became of it.
    fn join(
        &mut self,
        op: &Relayed,
        body: &orcnotes_core::sync::operation::Body<orcnotes_core::sync::operation::OperationPart>,
    ) -> Result<std::result::Result<Envelope, Outcome>> {
        let part = &body.args;
        let store = self.store()?;
        if part.part < part.parts {
            let key = format!("part:{}:{}", part.of, part.part);
            let value = serde_json::json!({"seq": op.seq, "v": body.v, "text": part.text});
            orcnotes_core::sync::scope::with_cursor(COPY_CURSOR, op.seq, || {
                store.write_unscoped(|tx| {
                    tx.execute(
                        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                        rusqlite::params![key, value.to_string()],
                    )?;
                    Ok(())
                })
            })?;
            return Ok(Err(Outcome::Skipped));
        }
        let held = held_parts(store.connection(), &part.of)?;
        let mut text = String::new();
        for number in 1..part.parts {
            match held.iter().find(|held| held.number == number) {
                Some(held) => text.push_str(&held.text),
                None => {
                    return stop_copy(
                        store,
                        &op.envelope,
                        op.seq,
                        format!("part {number} of the operation {} never arrived", part.of),
                    )
                    .map(Err);
                }
            }
        }
        text.push_str(&part.text);
        match read_joined(op, &text) {
            // A whole is the sending machine's own operation; one that names
            // another machine is refused (review round 2).
            Ok(whole) if whole.machine != op.envelope.machine => stop_copy(
                store,
                &op.envelope,
                op.seq,
                format!(
                    "the operation {} sent in parts names the machine {}, not the one that sent its parts",
                    part.of, whole.machine
                ),
            )
            .map(Err),
            Ok(whole) => Ok(Ok(whole)),
            Err(Unjoined::UpdateRequired(stop)) => Ok(Err(Outcome::UpdateRequired(*stop))),
            Err(Unjoined::Malformed(why)) => {
                stop_copy(store, &op.envelope, op.seq, why).map(Err)
            }
        }
    }

    /// Applies `op`, or the whole the last part of one joins into, by
    /// replaying it.
    fn apply_whole(&mut self, op: &Relayed, others: &mut OpenCopies) -> Result<Outcome> {
        let data = self.data();
        let dir = self.dir.clone();
        let dir = dir.as_path();
        let envelope = &op.envelope;
        let whole = match &envelope.operation {
            Operation::OperationPart(body) => match self.join(op, body)? {
                Ok(whole) => Some(whole),
                Err(outcome) => return Ok(outcome),
            },
            _ => None,
        };
        let applying = whole.as_ref().unwrap_or(envelope);
        // The share of a new switch of service, whole or joined from parts, in
        // a copy holding the workspace by the switch the share was made from,
        // where the route takes it while its writer's copy doesn't hold the
        // workspace, or can't say, being rebuilt: this copy gives the workspace
        // up, and the share builds it in its writer's copy (issue #266; round 1
        // of #268's review, L1; the extra round, F3, F4).
        if let Some(gid) = applying.workspace.as_deref()
            && from_earlier_switch(dir, applying)?
        {
            give_up(self.store()?, gid)?;
            let lock = lock_copy(&copy_dir(&data, &applying.machine))?;
            let outcome = apply_locked(
                &data,
                &applying.machine,
                &Relayed {
                    seq: op.seq,
                    received_at: op.received_at.clone(),
                    envelope: applying.clone(),
                },
            )?;
            drop(lock);
            applied_in_copy(self.store()?, dir, envelope, applying, op)?;
            return Ok(outcome);
        }
        // On another service, the first snapshot of a workspace the service
        // numbered decides where every machine holds it: a later one, by a
        // machine the service lists beside the one whose copy holds it, applies
        // as nothing, logged (sync-service FR-041, AC-036).
        if let Some(ignored) = later_snapshot(dir, applying)? {
            // What a later share of the switch holds beyond the copy's is a
            // sync conflict, as on every machine (round 4 of #268's review,
            // N2).
            self.store()?.write_unscoped(|tx| {
                orcnotes_core::sync::later::raise_if_beyond(tx, applying, op.seq, &op.received_at)
            })?;
            applied_in_copy(self.store()?, dir, envelope, applying, op)?;
            return Ok(Outcome::Ignored(ignored));
        }
        // A session on that machine may act under an instruction another
        // machine owns, kept there: the copy holds it too, with its owner, so
        // the holds, acknowledgements, and carried-out instructions naming it
        // replay (review round 1 of #142, H2).
        let sessionless = without_missing_session(self.store()?, applying)?;
        let applying = sessionless.as_ref().unwrap_or(applying);
        import_instructions(self.store()?, dir, applying, others)?;
        let (without, answered) = match without_unheld_instructions(self.store()?, applying)? {
            Naming::AsWritten => (None, None),
            Naming::Without(envelope, answered) => (Some(envelope), answered),
            Naming::Nothing => {
                return applied_in_copy(self.store()?, dir, envelope, applying, op);
            }
        };
        let applying = without.as_deref().unwrap_or(applying);
        // A workspace other machines link records a conflict rather than stop,
        // as every machine that links it does (sync-service FR-020).
        let kind = applying.operation.kind();
        if crate::conflicts::applies_with_conflicts(&kind) && linked_in(self.store()?, applying)? {
            let applied = self.with_store(|store| {
                orcnotes_core::sync::scope::with_cursor(COPY_CURSOR, op.seq, || {
                    crate::conflicts::apply(store, applying, Some(op.seq), &op.received_at)
                })
            })?;
            if let Err(error) = applied {
                return stop_copy(self.store()?, envelope, op.seq, error.message);
            }
            return applied_in_copy(self.store()?, dir, envelope, applying, op);
        }
        let result = orcnotes_core::sync::scope::with_cursor(COPY_CURSOR, op.seq, || {
            match &applying.operation {
                // A machine's own instructions and policies, mirrored as rows, so
                // its later changes to them replay in its copy.
                // A share from an older schema is brought to this one first, and
                // one from a newer schema stops the copy (workspace-rename FR-016).
                Operation::MachineSnapshot(body) => {
                    let mut share = body.args.clone();
                    let store = self.store()?;
                    Ok(
                        orcnotes_core::sync::snapshot::migrate_machine(&mut share, applying.schema)
                            .and_then(|()| {
                                store.write_unscoped(|tx| {
                                    orcnotes_core::sync::snapshot::mirror_machine(tx, &share)
                                })
                            }),
                    )
                }
                // Replay replaces a workspace the copy received with a newer
                // snapshot of it in one transaction (issue #84, review B M1).
                // A copy keeps the holds each operation recorded as facts
                // (issue #114).
                _ => self.with_store(|store| {
                    operations::replay_into_copy(store, applying, &op.received_at)
                }),
            }
        })?;
        // An operation already so, or one clearing a hold that's gone, applies
        // as nothing (sync-service FR-020).
        let result = match operations::verdict(&applying.operation.kind(), result) {
            operations::Verdict::Conflict(error) => Err(error),
            _ => Ok(()),
        };
        match result {
            Ok(()) => {
                if let Some(missing) = &answered {
                    self.store()?
                        .write_unscoped(|tx| record_missing(tx, &applying.op, missing))?;
                }
                // The share the copy took, numbered by the service this machine
                // is on now (round 15 of #268's review, M2).
                if SHARING
                    && matches!(applying.operation, Operation::WorkspaceSnapshot(_))
                    && let Some(mark) = connection_mark(&data)?
                {
                    self.store()?.write_unscoped(|tx| {
                        orcnotes_core::sync::switch::record_numbered_as(tx, &applying.op, &mark)
                    })?;
                }
                let outcome = applied_in_copy(self.store()?, dir, envelope, applying, op)?;
                // A share puts its foreign keys off until its transaction
                // commits, so it's saved at once: one that names nothing stops
                // this copy, not every catch-up from here on.
                if matches!(
                    applying.operation,
                    Operation::MachineSnapshot(_) | Operation::WorkspaceSnapshot(_)
                ) && let Err(error) = self.store()?.commit_unit()
                {
                    let unnamed =
                        error.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation);
                    let error = orcnotes_core::Error::from(error);
                    if !unnamed {
                        return Err(error);
                    }
                    return stop_copy(self.store()?, envelope, op.seq, error.message);
                }
                Ok(outcome)
            }
            Err(error) => stop_copy(self.store()?, envelope, op.seq, error.message),
        }
    }
}

/// Whether the copy in `dir`, not the writer's, holds the workspace the
/// share `applying` is of, a connect's from another service, by a switch
/// the share was made from: the last switch the copy holds it by is among
/// those the share names ([`orcnotes_core::sync::switch`]). The share of a
/// new switch decides where every machine holds the workspace, as on the
/// first switch, so it goes to its writer's copy, and this copy gives the
/// workspace up (sync-service FR-041, issue #266), whether the copy still
/// holds it as the machines that stayed on a service its writer returns to
/// do (the extra round of #268's review, F3, F4) or from a share of an
/// earlier switch numbered before. A share of the same switch as the one
/// the copy holds it by, or one naming none, is left to
/// [`later_snapshot`]. A copy being rebuilt is read as it stands.
fn from_earlier_switch(dir: &Path, applying: &Envelope) -> Result<bool> {
    let Operation::WorkspaceSnapshot(body) = &applying.operation else {
        return Ok(false);
    };
    let Some(gid) = applying.workspace.as_deref() else {
        return Ok(false);
    };
    if body.args.prior.is_empty()
        || dir.file_name().and_then(|name| name.to_str()) == Some(applying.machine.as_str())
        || holds_workspace(dir, gid, true) != Some(true)
    {
        return Ok(false);
    }
    let Some(conn) = open_read_only(dir) else {
        return Ok(false);
    };
    let held = orcnotes_core::sync::switch::held(&conn, gid)?;
    if orcnotes_core::sync::switch::follows(
        &body.args.prior,
        &orcnotes_core::sync::switch::last(&conn, gid)?,
    ) {
        return Ok(true);
    }
    // The first share of a switch made apart from the one the copy holds
    // the workspace by, while no share this service numbered decided it
    // here, decides it, as on a linking machine whose share is due or that
    // waits for one (round 15 of #268's review, M2).
    Ok(apart(dir, &conn, applying, &held)? == Some(false))
}

/// Whether the share `applying`, by another machine than the copy's in
/// `dir`, is of a switch made apart from the switches `held` the copy
/// holds its workspace by ([`orcnotes_core::sync::switch::diverged`]):
/// `Some(true)` when a share this service numbered since this machine
/// connected decided the workspace in the copy, so it's a later share of
/// that switch, `Some(false)` while none did, and `None` when it isn't.
fn apart(
    dir: &Path,
    conn: &rusqlite::Connection,
    applying: &Envelope,
    held: &[String],
) -> Result<Option<bool>> {
    let Operation::WorkspaceSnapshot(body) = &applying.operation else {
        return Ok(None);
    };
    if body.args.prior.is_empty()
        || !orcnotes_core::sync::switch::diverged(&body.args.prior, &applying.op, held)
    {
        return Ok(None);
    }
    let Some(copy) = dir.file_name().and_then(|name| name.to_str()) else {
        return Ok(None);
    };
    let data = dir.ancestors().nth(3).unwrap_or(dir);
    if copy == applying.machine
        || open_read_only(data).is_some_and(|own| {
            orcnotes_core::sync::identity::same_machine(&own, copy, &applying.machine)
                .unwrap_or(false)
        })
    {
        return Ok(None);
    }
    let Some(mark) = connection_mark(data)? else {
        return Ok(None);
    };
    Ok(Some(orcnotes_core::sync::switch::decided_as(
        conn, held, &mark,
    )?))
}

/// What names this machine's stay, in the data folder `data`, on the
/// service it's on: the service's ID and when it came to it, which a pause
/// and resume there, or leaving sync and connecting there again, keeps
/// ([`orcnotes_core::sync::settings::Settings::stay`], rounds 16 and 17 of
/// #268's review). A copy marks each share it takes with it
/// ([`orcnotes_core::sync::switch::record_numbered_as`]).
fn connection_mark(data: &Path) -> Result<Option<String>> {
    Ok(orcnotes_core::sync::settings::Files::in_dir(data)
        .connection()?
        .map(|connection| format!("{}@{}", connection.service.id, connection.arrived())))
}

/// Gives up the workspace with global ID `gid` in the copy `store`, which
/// holds it by a switch an arriving share was made from
/// ([`from_earlier_switch`]).
fn give_up(store: &mut Store, gid: &str) -> Result<()> {
    store.write_unscoped(|tx| {
        orcnotes_core::sync::snapshot::remove_received(tx, gid)?;
        orcnotes_core::sync::switch::forget(tx, gid)
    })
}

/// Why `applying`, applied into the copy in `dir`, applies as nothing, if
/// it does: the share of a workspace linked on another service, which the
/// copy holds, by another machine than the copy's, which the service lists
/// beside it. The first such snapshot of a workspace a service numbers
/// decides where every machine holds it; a later one leaves it
/// (sync-service FR-041, AC-036). A snapshot by a machine the copy's is
/// now, or by one replacing a machine the service no longer lists, still
/// replaces it, as does any snapshot of a workspace not linked on another
/// service (#251's review, H2).
fn later_snapshot(dir: &Path, applying: &Envelope) -> Result<Option<String>> {
    let Operation::WorkspaceSnapshot(body) = &applying.operation else {
        return Ok(None);
    };
    let Some(copy) = dir.file_name().and_then(|name| name.to_str()) else {
        return Ok(None);
    };
    let Some(gid) = applying.workspace.as_deref() else {
        return Ok(None);
    };
    // The share of what a machine wrote after it left sync never replaces
    // the workspace, nor makes one here (issue #285).
    if body.args.left.is_some() {
        return Ok(Some(format!(
            "the snapshot {} from {} of the workspace {gid} applied as nothing: it holds what {} wrote after it left sync, and what the workspace lacks of it is a sync conflict",
            applying.op, body.writer.name, body.writer.name
        )));
    }
    if copy == applying.machine || holds_workspace(dir, gid, true) != Some(true) {
        return Ok(None);
    }
    // A share of a switch made apart from one this service numbered first
    // in the copy is a later share of that switch, whether its machine
    // linked the workspace where it was or not, as on every linking
    // machine (round 15 of #268's review, M2).
    let decided = match open_read_only(dir) {
        Some(conn) => {
            let held = orcnotes_core::sync::switch::held(&conn, gid)?;
            apart(dir, &conn, applying, &held)? == Some(true)
        }
        None => false,
    };
    if !body.args.linked && !decided {
        return Ok(None);
    }
    let data = dir.ancestors().nth(3).unwrap_or(dir);
    let listed = orcnotes_core::sync::settings::Files::in_dir(data)
        .connection()?
        .is_some_and(|connection| connection.machines.iter().any(|machine| machine.id == copy));
    if !listed {
        return Ok(None);
    }
    if let Some(conn) = open_read_only(data)
        && orcnotes_core::sync::identity::same_machine(&conn, copy, &applying.machine)?
    {
        return Ok(None);
    }
    Ok(Some(format!(
        "the snapshot {} from {} of the workspace {gid} applied as nothing: this service numbered another machine's snapshot of it first, which decides where every machine holds it",
        applying.op, body.writer.name
    )))
}

/// After `applying`, the operation `op` or the whole its parts make, applied
/// in the copy in `dir`, as written or as nothing: moves the copy's cursor,
/// keeps the time it's as of and its machine's name, and lets the parts go.
fn applied_in_copy(
    store: &mut Store,
    dir: &Path,
    envelope: &Envelope,
    applying: &Envelope,
    op: &Relayed,
) -> Result<Outcome> {
    // An operation that wrote nothing here, as one already so,
    // still moves the copy's cursor; a whole sent in parts lets its
    // parts go.
    store.write_unscoped(|tx| {
        advance(tx, COPY_CURSOR, op.seq)?;
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![COPY_AS_OF, op.received_at],
        )?;
        // The machine's name as it wrote it, so the copy names it once
        // the service no longer lists it (review round 3 of PR #142);
        // another machine's operation of a workspace it holds, linked
        // there, names that machine (FR-040).
        let own = dir
            .file_name()
            .is_some_and(|machine| machine.to_str() == Some(applying.machine.as_str()));
        if let Some(name) = own
            .then(|| serde_json::to_value(applying).ok())
            .flatten()
            .and_then(|value| value["body"]["writer"]["name"].as_str().map(str::to_owned))
        {
            tx.execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                rusqlite::params![COPY_MACHINE_NAME, name],
            )?;
        }
        if let Operation::OperationPart(body) = &envelope.operation {
            tx.execute(
                "DELETE FROM sync_state WHERE key LIKE ?1",
                [format!("part:{}:%", body.args.of)],
            )?;
        }
        // A machine sends an operation's parts one after another, so any
        // still held when its full copy applies are of one that never
        // finishes: the service dropped the rest for a newer copy
        // (prune-old-work FR-004). With sharing, another machine's may wait
        // here too.
        if !SHARING
            && matches!(
                applying.operation,
                Operation::WorkspaceSnapshot(_) | Operation::MachineSnapshot(_)
            )
        {
            tx.execute(
                "DELETE FROM sync_state WHERE key >= 'part:' AND key < 'part;'",
                [],
            )?;
        }
        Ok(())
    })?;
    Ok(Outcome::Applied)
}

/// `envelope` as the copy `store` applies it, when it names no workspace and
/// its acting session isn't one the copy holds, as when its machine was
/// removed and added again, so the copy has only that machine's snapshots:
/// with no acting session, no holds, and nothing carried out, as a scrubbed
/// one applies (issue #303). `None` applies it as written.
fn without_missing_session(store: &Store, envelope: &Envelope) -> Result<Option<Envelope>> {
    let session = envelope
        .operation
        .common(|common| Some(common.session.as_ref()?.gid.clone()));
    let Some(session) = session.filter(|_| envelope.workspace.is_none()) else {
        return Ok(None);
    };
    if store.connection().query_row(
        "SELECT EXISTS (SELECT 1 FROM sessions WHERE gid = ?1)",
        [session],
        |row| row.get(0),
    )? {
        return Ok(None);
    }
    let mut value = serde_json::to_value(envelope)?;
    let body = &mut value["body"];
    // The acknowledgements it carried out took the first of its new rows'
    // global IDs.
    let acks = body["carry_out"].as_array().map_or(0, Vec::len);
    if let Some(gids) = body["new"]["gids"].as_array_mut() {
        gids.drain(..acks.min(gids.len()));
    }
    body["session"] = serde_json::Value::Null;
    body["carry_out"] = serde_json::json!([]);
    body["effects"] = serde_json::json!({"pending": [], "checkpoints": [], "friction_pending": []});
    Envelope::from_json(&value.to_string()).map(Some)
}

/// What [`without_unheld_instructions`] makes of an operation.
enum Naming {
    /// It names no instruction the copy lacks.
    AsWritten,
    /// It applies without the ones the copy lacks. An answer to a context
    /// check that named some still records them all, by short ID
    /// ([`record_missing`]).
    Without(Box<Envelope>, Option<Vec<String>>),
    /// It's only about instructions the copy lacks, so it applies as
    /// nothing.
    Nothing,
}

/// `envelope` without the instructions it names that the copy `store`
/// doesn't hold, or doesn't hold as the operation needs (prune-old-work
/// FR-004). The service may have dropped the operation that made a global,
/// harness, or machine one, for a newer machine share that comes later, and
/// a workspace's full copy carries none of those that is pending. A
/// workspace's own instruction is always in its copy, so an operation of a
/// workspace that names one the copy lacks is a fault, and is left to stop
/// at it. One that names no workspace may name one too, raised or carried
/// out in its session, and the service keeps it when a full copy of the
/// workspace, which comes later, replaces the making. So, for the others:
///
/// - a hold on one the copy lacks isn't raised;
/// - one carried out or acknowledged that isn't pending here is left out,
///   with the global ID recorded for its acknowledgement, or the rows after
///   it would take each other's;
/// - an answer to a context check asks for the rest, but records every one
///   it named, and a retro leaves out one that's lacking.
fn without_unheld_instructions(store: &Store, envelope: &Envelope) -> Result<Naming> {
    if envelope.operation.is_scrubbed() || instruction_gids(envelope)?.is_empty() {
        return Ok(Naming::AsWritten);
    }
    let conn = store.connection();
    let session = envelope
        .operation
        .common(|common| common.session.as_ref().map(|session| session.gid.clone()));
    let is = |sql: &str, reference: &serde_json::Value| -> Result<bool> {
        Ok(conn.query_row(
            &format!("SELECT EXISTS ({sql})"),
            rusqlite::named_params! {":gid": reference["gid"].as_str(), ":session": session},
            |row| row.get(0),
        )?)
    };
    const HELD: &str = "SELECT 1 FROM instructions WHERE gid = :gid AND :session IS :session";
    const STANDING: &str = "SELECT 1 FROM instructions
          WHERE gid = :gid AND removed_at IS NULL AND :session IS :session";
    const PENDING: &str = "SELECT 1 FROM pending_instructions p
           JOIN sessions s ON s.id = p.session_id
           JOIN instructions i ON i.id = p.instruction_id
          WHERE i.gid = :gid AND s.gid = :session";

    let mut value = serde_json::to_value(envelope)?;
    let written = value.clone();
    let body = &mut value["body"];
    // Whether the copy may lack the instruction `reference` names.
    let may_lack =
        |reference: &serde_json::Value| envelope.workspace.is_none() || machine_level(reference);
    // The list `key` of the body without what `sql` finds nothing for, each
    // with its place in it.
    let left_out = |body: &serde_json::Value, key: &str, sql: &str| -> Result<Vec<usize>> {
        let mut out = Vec::new();
        for (index, reference) in body[key].as_array().into_iter().flatten().enumerate() {
            if may_lack(reference) && !is(sql, reference)? {
                out.push(index);
            }
        }
        Ok(out)
    };
    if body["instruction"].is_object()
        && may_lack(&body["instruction"])
        && !is(HELD, &body["instruction"])?
    {
        return Ok(Naming::Nothing);
    }
    let pending = body["effects"]["pending"].take();
    let mut held = Vec::new();
    for hold in pending.as_array().into_iter().flatten() {
        if !may_lack(&hold["instruction"]) || is(HELD, &hold["instruction"])? {
            held.push(hold.clone());
        }
    }
    body["effects"]["pending"] = held.into();
    // The acknowledgements of what a write carries out are its first rows,
    // and those of an `instructions.ack` its only ones.
    let acknowledges = envelope.operation.kind() == "instructions.ack";
    let lists = [
        ("carry_out", PENDING, true),
        ("missing", STANDING, false),
        if acknowledges {
            ("instructions", PENDING, true)
        } else {
            ("instructions", HELD, false)
        },
    ];
    for (key, sql, recorded) in lists {
        for index in left_out(body, key, sql)?.into_iter().rev() {
            remove_at(&mut body[key], index);
            if recorded {
                remove_at(&mut body["new"]["gids"], index);
            }
        }
    }
    if value == written {
        return Ok(Naming::AsWritten);
    }
    let emptied = |key: &str| {
        let len = |body: &serde_json::Value| body[key].as_array().map_or(0, Vec::len);
        len(&written["body"]) > 0 && len(&value["body"]) == 0
    };
    if acknowledges && emptied("instructions") {
        return Ok(Naming::Nothing);
    }
    let answered = (value["body"]["missing"] != written["body"]["missing"]).then(|| {
        let mut missing: Vec<String> = Vec::new();
        for reference in written["body"]["missing"].as_array().into_iter().flatten() {
            let id = number_of(reference).map(|number| format!("i{number}"));
            missing.extend(id.filter(|id| !missing.contains(id)));
        }
        missing
    });
    // An answer asks for at least one instruction, or for none by saying
    // that all are there.
    if emptied("missing") {
        value["body"]["answer"] = "have-all".into();
    }
    Envelope::from_json(&value.to_string())
        .map(|envelope| Naming::Without(Box::new(envelope), answered))
}

/// The number of the instruction `reference` names, as its writer had it.
fn number_of(reference: &serde_json::Value) -> Option<i64> {
    orcnotes_core::instruction::parse_id(reference["was"].as_str()?.trim()).ok()
}

/// Whether `reference` names a global, harness, or machine instruction: a
/// connected machine gives those numbers that end in 0, and a workspace's
/// ones that don't (ADR 0003).
fn machine_level(reference: &serde_json::Value) -> bool {
    number_of(reference).is_some_and(|number| number % 10 == 0)
}

/// Makes the answer to a context check that the operation `op` just recorded
/// in a copy the one its writer gave: that the instructions `missing`, by
/// short ID, weren't in its context.
fn record_missing(tx: &rusqlite::Connection, op: &str, missing: &[String]) -> Result<()> {
    tx.execute(
        "UPDATE session_events
            SET details = json_set(details, '$.answer', 'missing', '$.missing', json(?2))
          WHERE op = ?1 AND kind = 'context_checked'",
        rusqlite::params![op, serde_json::to_string(missing)?],
    )?;
    Ok(())
}

/// Removes the item at `index` of the JSON list `list`, if it's there.
fn remove_at(list: &mut serde_json::Value, index: usize) {
    if let Some(list) = list.as_array_mut()
        && index < list.len()
    {
        list.remove(index);
    }
}

/// Whether the copy holds the workspace `envelope` acts in as one other
/// machines link (sync-service FR-040).
fn linked_in(store: &Store, envelope: &Envelope) -> Result<bool> {
    if !SHARING {
        return Ok(false);
    }
    let Some(gid) = &envelope.workspace else {
        return Ok(false);
    };
    let linked: bool = store.connection().query_row(
        "SELECT EXISTS (SELECT 1 FROM workspace_links l JOIN workspaces w ON w.id = l.workspace_id
                         WHERE w.gid = ?1)",
        [gid],
        |row| row.get(0),
    )?;
    // A workspace a share of a switch of service set up holds no link of a
    // machine that stayed, which sends none again, but the machines that
    // link it still write to it: a write that no longer fits is a conflict
    // here too, as on them, rather than a stop (round 5 of #268's review,
    // H4).
    Ok(linked || orcnotes_core::sync::switch::held(store.connection(), gid)?.len() > 1)
}

/// A part a copy holds of an unfinished operation: its number, the `seq` it
/// arrived at, its body version, and its slice. A part an earlier release
/// kept as bare text has no `seq` and counts as version 1.
pub(crate) struct HeldPart {
    pub(crate) number: u32,
    seq: Option<i64>,
    v: u32,
    pub(crate) text: String,
}

/// The parts the copy holds of the operation `of`.
pub(crate) fn held_parts(conn: &rusqlite::Connection, of: &str) -> Result<Vec<HeldPart>> {
    let prefix = format!("part:{of}:");
    // By the key's index, which `LIKE` can't use: `;` comes after `:`.
    let mut stmt =
        conn.prepare("SELECT key, value FROM sync_state WHERE key >= ?1 AND key < ?2")?;
    let rows: Vec<(String, String)> = stmt
        .query_map([&prefix, &format!("part:{of};")], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(key, value)| {
            let number = key.strip_prefix(&prefix)?.parse().ok()?;
            Some(match serde_json::from_str::<serde_json::Value>(&value) {
                Ok(held) if held["text"].is_string() => HeldPart {
                    number,
                    seq: held["seq"].as_i64(),
                    v: held["v"].as_u64().unwrap_or(1) as u32,
                    text: held["text"].as_str().unwrap_or_default().to_owned(),
                },
                _ => HeldPart {
                    number,
                    seq: None,
                    v: 1,
                    text: value,
                },
            })
        })
        .collect())
}

/// Pulls again the operations of each copy waiting to (workspace-delete
/// FR-011): with its `apply.lock` held, its cursor goes back to just before
/// the first part it dropped, and every operation of its machine the
/// service holds after that is applied in order, as `rebuild_copies` applies
/// them from the first. Operations it had already applied come before
/// that point, so none applies twice. Returns what it pulled.
///
/// It leaves out the copies of the machines in `tried`, whose delete was
/// just tried and failed, so a failure uses one try per sync (review of
/// #184); a folder with no database; and a copy that won't open, as one at
/// a newer schema, which the next catch-up meets again.
pub fn repull(
    data: &Path,
    client: &orcnotes_sync_client::Client,
    token: &str,
    tried: &[String],
) -> std::result::Result<Pulled, orcnotes_sync_client::Failure> {
    let local = |error: orcnotes_core::Error| orcnotes_sync_client::Failure::Invalid(error.message);
    let mut pulled = Pulled::default();
    // Nothing at or after an operation this machine stopped at applies, in
    // a copy either (review round 1 of PR #240, L2).
    let stop = update_required(data).map_err(local)?;
    let Ok(entries) = std::fs::read_dir(copies_dir(data)) else {
        return Ok(pulled);
    };
    'copies: for entry in entries.flatten() {
        let Some(machine) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !is_machine_id(&machine) || tried.contains(&machine) {
            continue;
        }
        let dir = copy_dir(data, &machine);
        if !dir.join(orcnotes_core::store::DATABASE_FILE).exists() {
            continue;
        }
        // A copy whose lock can't be taken at all is left for the next
        // catch-up, never failing the sync (review of PR #175); its `REPULL`
        // stays, so nothing is lost.
        let Ok(_lock) = lock_copy(&dir) else {
            continue;
        };
        let Ok(mut store) = Store::open(&dir) else {
            continue;
        };
        let Some(after) = read_key(store.connection(), REPULL).map_err(local)? else {
            continue;
        };
        // `REPULL` stays until the pull finishes, so one that fails part
        // way is pulled again at the next catch-up, losing nothing.
        let set = |store: &mut Store, key: &str, seq: i64| {
            store.write_unscoped(|tx| {
                tx.execute(
                    "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    rusqlite::params![key, seq.to_string()],
                )?;
                Ok(())
            })
        };
        // The first pull moves the copy's cursor back to just before the
        // first part it dropped; one resumed after a failure goes on from
        // where the cursor stands, so nothing applies twice.
        let mut from = if read_key(store.connection(), REPULL_STARTED)
            .map_err(local)?
            .is_some()
        {
            read_key(store.connection(), COPY_CURSOR)
                .map_err(local)?
                .unwrap_or(after)
        } else {
            set(&mut store, COPY_CURSOR, after).map_err(local)?;
            set(&mut store, REPULL_STARTED, after).map_err(local)?;
            after
        };
        let mut pages = Pages::default();
        loop {
            let Some(answer) = pages.next(client, token, from)? else {
                continue;
            };
            let mut open = OpenCopies::new(data);
            let ran = pull_page(
                &mut open,
                &machine,
                &answer.ops,
                &mut from,
                stop.as_ref(),
                &mut pulled,
            );
            match open.saved(ran).map_err(local)? {
                Pulling::On => {}
                Pulling::Ended => break,
                Pulling::Waits => continue 'copies,
            }
            if answer.last {
                break;
            }
        }
        store
            .write_unscoped(|tx| {
                // A rewritten part met during the pull asks for another,
                // from its own point: that marker stays.
                tx.execute(
                    "DELETE FROM sync_state WHERE key = ?1 AND value = ?2",
                    rusqlite::params![REPULL, after.to_string()],
                )?;
                tx.execute("DELETE FROM sync_state WHERE key = ?1", [REPULL_STARTED])?;
                Ok(())
            })
            .map_err(local)?;
        pulled.machines.push(machine);
    }
    Ok(pulled)
}

/// How a page of a pull leaves it.
enum Pulling {
    /// The next page goes on.
    On,
    /// The copy stopped, so the pull is over.
    Ended,
    /// The pull waits where it is, its markers kept, for the next sync.
    Waits,
}

/// Applies the page `raws` of a pull again of the copy of `machine`, open in
/// `open`, moving `from` along with it.
fn pull_page(
    open: &mut OpenCopies,
    machine: &str,
    raws: &[serde_json::Value],
    from: &mut i64,
    stop: Option<&UpdateRequired>,
    pulled: &mut Pulled,
) -> Result<Pulling> {
    let data = open.data.clone();
    for raw in raws {
        let seq = raw["seq"].as_i64().unwrap_or(*from);
        // The pull waits there, its markers kept, until the machine goes on
        // past the stop.
        if stop.is_some_and(|stop| seq >= stop.seq) {
            return Ok(Pulling::Waits);
        }
        *from = seq;
        let theirs = raw["envelope"]["machine"].as_str() == Some(machine);
        // Read as a catch-up reads it, so a newer body version stops the
        // copy too.
        let op = match readable(&raw["envelope"]) {
            Ok(envelope) => Relayed {
                seq,
                received_at: raw["received_at"].as_str().unwrap_or_default().to_owned(),
                envelope,
            },
            // Another machine's that this copy holds stops it too (review of
            // PR #209, L3).
            Err(_)
                if !theirs
                    && route_raw(&data, &raw["envelope"], None)
                        != Route::Copy(machine.to_owned()) =>
            {
                continue;
            }
            Err(why) => {
                open.save()?;
                write_stopped(&copy_dir(&data, machine), &Stopped::new(machine, seq, why))?;
                return Ok(Pulling::Ended);
            }
        };
        // The copy's own machine's operations, and any other linked
        // machine's of a workspace it holds (FR-040).
        if !routes_to(&data, machine, &op.envelope) {
            continue;
        }
        match open.apply(machine, &op, true)? {
            Outcome::Stopped(stopped) => {
                pulled.stopped.push(stopped);
                return Ok(Pulling::Ended);
            }
            // The pull ends here and keeps its markers, so the next sync
            // resumes it from this operation: the marker it set may equal the
            // one it started from.
            Outcome::Retry(retrying) => {
                pulled.retrying.push(retrying);
                return Ok(Pulling::Waits);
            }
            // So does a whole this build can't read, which the catch-up stops
            // this machine at.
            Outcome::UpdateRequired(_) => return Ok(Pulling::Waits),
            Outcome::Ignored(why) => pulled.ignored.push(why),
            Outcome::Applied | Outcome::Skipped => {}
        }
        open.save_when_read()?;
    }
    Ok(Pulling::On)
}

/// What pulling the copies' operations again did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pulled {
    /// The machines whose copies it pulled for, to the end.
    pub machines: Vec<String>,
    /// The deletes ignored, each saying which.
    pub ignored: Vec<String>,
    /// The deletes that wait to be tried again.
    pub retrying: Vec<Retrying>,
    /// The copies that stopped.
    pub stopped: Vec<Stopped>,
}

/// Every copy waiting to apply its machine's delete again, and why.
pub fn retrying(data: &Path) -> Result<Vec<Retrying>> {
    let mut all = Vec::new();
    let Ok(entries) = std::fs::read_dir(copies_dir(data)) else {
        return Ok(all);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.join(orcnotes_core::store::DATABASE_FILE).exists() {
            continue;
        }
        // Read read-only, as stops are: a copy that won't open, as one
        // mid-rebuild or at a newer schema, is left out rather than failing
        // every read, and nothing here creates or migrates a copy.
        if let Some(retrying) = read_retrying(&path) {
            all.push(retrying);
        }
    }
    Ok(all)
}

/// The delete the copy in `dir` waits to apply again; none when it waits
/// for none or won't open.
fn read_retrying(dir: &Path) -> Option<Retrying> {
    use orcnotes_core::read_only::{self, Opened};
    let Ok(Opened::Ready(store)) = read_only::open(dir) else {
        return None;
    };
    let text = read_text(store.connection(), RETRYING).ok()??;
    serde_json::from_str(&text).ok()
}

/// Stops the copy in `store` at `seq`, for `why`. A copy whose transaction
/// SQLite rolled back isn't stopped, since what came before went too: that
/// fails, with `why`, and the operations come again.
fn stop_copy(store: &mut Store, envelope: &Envelope, seq: i64, why: String) -> Result<Outcome> {
    if store.catching_up() && store.connection().is_autocommit() {
        return Err(orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::Storage,
            format!("{ROLLED_BACK}: {why}"),
        ));
    }
    let stopped = Stopped::new(&envelope.machine, seq, why);
    record_stop(store, &stopped)?;
    Ok(Outcome::Stopped(stopped))
}

/// Records `stopped` in the copy `store`.
fn record_stop(store: &mut Store, stopped: &Stopped) -> Result<()> {
    let text = serde_json::to_string(stopped)?;
    store.write_unscoped(|tx| {
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![STOPPED, text],
        )?;
        Ok(())
    })
}

fn read_text(conn: &rusqlite::Connection, key: &str) -> Result<Option<String>> {
    use rusqlite::OptionalExtension;
    Ok(conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()?)
}

/// Records, before the copies go, each one's machine as a former owner of
/// every workspace it holds: on another service, where the first snapshot
/// of a workspace the service numbers decides its owning machine, a
/// reference qualified with that machine still resolves to the workspace
/// wherever this machine holds it then (sync-service FR-041, AC-036).
fn former_owners(data: &Path) -> Result<()> {
    let Ok(entries) = std::fs::read_dir(copies_dir(data)) else {
        return Ok(());
    };
    let listed = orcnotes_core::sync::settings::Files::in_dir(data)
        .read()
        .ok()
        .and_then(|settings| {
            settings
                .connection
                .or_else(|| settings.last_disconnect.and_then(|last| last.paused))
        })
        .map(|connection| connection.machines)
        .unwrap_or_default();
    let mut owned = Vec::new();
    for entry in entries.flatten() {
        let Some(machine) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !is_machine_id(&machine) {
            continue;
        }
        let Some(conn) = open_read_only(&entry.path()) else {
            continue;
        };
        let name = read_text(&conn, COPY_MACHINE_NAME)?
            .or_else(|| {
                listed
                    .iter()
                    .find(|listed| listed.id == machine)
                    .map(|listed| listed.name.clone())
            })
            .unwrap_or(machine);
        let mut stmt = conn.prepare("SELECT gid FROM workspaces WHERE gid IS NOT NULL")?;
        let gids = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        owned.extend(gids.into_iter().map(|gid| (gid, name.clone())));
    }
    if owned.is_empty() {
        return Ok(());
    }
    let mut store = Store::open(data)?;
    store.write_unscoped(|tx| {
        for (gid, name) in &owned {
            orcnotes_core::sync::awaiting::record_former_owner(tx, gid, name)?;
        }
        Ok(())
    })
}

/// Forgets every copy and this machine's cursor, so the next catch-up
/// rebuilds the copies from the service's first operation: what a machine
/// does when the service no longer holds what its cursor names.
pub fn reset(data: &Path) -> Result<()> {
    reset_with(data, false)
}

/// [`reset`], as where the copies' databases are in use and can't be
/// deleted, so a test on any platform runs it.
#[doc(hidden)]
pub fn reset_in_place(data: &Path) -> Result<()> {
    reset_with(data, true)
}

fn reset_with(data: &Path, in_place: bool) -> Result<()> {
    if SHARING {
        former_owners(data)?;
    }
    if forget_copies(data, in_place)? {
        remove_folder(&copies_dir(data))?;
    }
    let mut store = Store::open(data)?;
    store.write(|tx| {
        tx.execute(
            "DELETE FROM sync_state WHERE key IN (?1, ?2, ?3)",
            rusqlite::params![CURSOR, CURSOR_OP, UPDATE_REQUIRED],
        )?;
        Ok(())
    })
}

/// Whether a delete worked, or there was nothing to delete; `false` when the
/// file is in use, which only Windows refuses to delete.
fn deleted(delete: std::io::Result<()>) -> Result<bool> {
    /// Windows' `ERROR_SHARING_VIOLATION`.
    const IN_USE: i32 = 32;
    match delete {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(error) if cfg!(windows) && error.raw_os_error() == Some(IN_USE) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Deletes the folder `dir` and everything in it, if it's there.
fn remove_folder(dir: &Path) -> Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Deletes each copy's folder, its database first; whether they all went.
/// Where the database is in use, or when `in_place`, it's emptied, then the
/// rest of its folder goes, the backups its migrations made and a rebuilding
/// marker included, but `apply.lock`: another process may hold it, and a new
/// one would let both write the copy (review of PR #343).
fn forget_copies(data: &Path, in_place: bool) -> Result<bool> {
    let Ok(copies) = std::fs::read_dir(copies_dir(data)) else {
        return Ok(true);
    };
    let mut all = true;
    for copy in copies.flatten().filter(|copy| copy.path().is_dir()) {
        let dir = copy.path();
        if clear_database(&dir, in_place)? {
            remove_folder(&dir)?;
            continue;
        }
        all = false;
        for file in std::fs::read_dir(&dir)? {
            let file = file?;
            let name = file.file_name();
            let name = name.to_string_lossy();
            if name != "apply.lock" && !database_files().any(|database| *name == database) {
                std::fs::remove_file(file.path())?;
            }
        }
    }
    Ok(all)
}

/// The names of a copy's database and its log's two files, the database
/// first.
fn database_files() -> impl Iterator<Item = String> {
    ["", "-wal", "-shm"]
        .into_iter()
        .map(|suffix| format!("{}{suffix}", orcnotes_core::store::DATABASE_FILE))
}

/// Deletes the database of the copy in `dir`, or empties it when it's in use
/// and can't be deleted, or when `in_place`; whether it's gone.
fn clear_database(dir: &Path, in_place: bool) -> Result<bool> {
    let mut gone = !in_place;
    for file in database_files() {
        // The database goes first, so one in use keeps its log.
        gone = gone && deleted(std::fs::remove_file(dir.join(file)))?;
    }
    if !gone {
        empty_in_place(dir)?;
    }
    Ok(gone)
}

/// [`receive::empty_in_place`](orcnotes_core::sync::receive::empty_in_place),
/// whose failure says what a person can do: with the app quit, the database
/// is deleted.
fn empty_in_place(dir: &Path) -> Result<()> {
    orcnotes_core::sync::receive::empty_in_place(dir).map_err(|error| {
        orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::DatabaseBusy,
            format!(
                "the copy of another machine's work in {} is in use, so it can't be rebuilt ({}); quit Orc Notes and run `orcnotes sync now`",
                dir.display(),
                error.message
            ),
        )
    })
}

/// The copies that stopped under another Orc Notes version than this one,
/// which may read or apply what stopped them: they're cleared and rebuilt
/// from the service's first operation, each with its own cursor, holding
/// each one's `apply.lock` throughout, so the app's worker waits rather than
/// applying a later operation into an empty copy. They're rebuilt together,
/// in the service's order: one copy's operations may name a global
/// instruction another's made, so a copy rebuilt while that one is still
/// stopped before it would stop again, under this version. This machine's
/// cursor stays where it is, so nothing the app moved past is missed
/// (review round 2 of PR #101). A copy this version stopped stays stopped,
/// unless replay re-judging an operation's recorded holds stopped it, which
/// copies no longer do (issue #114). Sync now and the app's worker, when its
/// stream opens, call it. Returns the machines it restarted.
pub fn restart_stopped(
    files: &orcnotes_core::sync::settings::Files,
    timeouts: orcnotes_sync_client::Timeouts,
) -> Result<Vec<String>> {
    restart_stopped_with(files, timeouts, false)
}

/// [`restart_stopped`], as where the copies' databases are in use and can't
/// be deleted, so a test on any platform runs it.
#[doc(hidden)]
pub fn restart_stopped_in_place(
    files: &orcnotes_core::sync::settings::Files,
    timeouts: orcnotes_sync_client::Timeouts,
) -> Result<Vec<String>> {
    restart_stopped_with(files, timeouts, true)
}

fn restart_stopped_with(
    files: &orcnotes_core::sync::settings::Files,
    timeouts: orcnotes_sync_client::Timeouts,
    in_place: bool,
) -> Result<Vec<String>> {
    let data = files.dir();
    let mut restarted = Vec::new();
    // Every lock is taken without waiting, and a busy one waited for only
    // once the others are let go, so two processes restarting the copies
    // never wait for each other.
    let rebuilds = 'gather: loop {
        let mut rebuilds = left_part_way(data)?;
        for copy in stopped(data)? {
            // A copy stopped because replay re-judged an operation's recorded
            // holds can apply now that copies keep them as facts, whatever
            // version stopped it (issue #114).
            let holds_differed = copy.why.starts_with(crate::operations::HOLDS_DIFFER);
            if (copy.version == orcnotes_core::VERSION && !holds_differed)
                || !is_machine_id(&copy.machine)
                || rebuilds
                    .iter()
                    .any(|rebuild| rebuild.machine == copy.machine)
            {
                continue;
            }
            let dir = copy_dir(data, &copy.machine);
            let Some(lock) = try_lock_copy(&dir)? else {
                drop(rebuilds);
                drop(lock_copy(&dir)?);
                continue 'gather;
            };
            // Another Sync now or the app may have rebuilt it meanwhile
            // (review of PR #129).
            if read_stop(&dir).as_ref() != Some(&copy) {
                continue;
            }
            if copy.version == OWN_DATABASE {
                try_delete_again(&dir, &copy)?;
                restarted.push(copy.machine);
                continue;
            }
            rebuilds.push(Rebuild {
                machine: copy.machine.clone(),
                dir,
                stop: copy,
                _lock: lock,
            });
        }
        break rebuilds;
    };
    rebuild_locked(files, timeouts, &rebuilds, in_place)?;
    restarted.extend(rebuilds.into_iter().map(|rebuild| rebuild.machine));
    Ok(restarted)
}

/// A copy to rebuild, its `apply.lock` held, with the stop it goes back to
/// if the rebuild fails.
struct Rebuild {
    machine: String,
    dir: PathBuf,
    stop: Stopped,
    _lock: std::fs::File,
}

/// The rebuilds left part-way, whose marker stayed because the process ended
/// first, or because the copy's stop couldn't be written when the rebuild
/// failed: no one holds the copy's lock, so it's rebuilt again from the stop
/// the marker kept (review round 3 of #132, M1). One whose lock is held is
/// still being rebuilt, and is left alone.
fn left_part_way(data: &Path) -> Result<Vec<Rebuild>> {
    let mut left = Vec::new();
    for machine in rebuilding(data) {
        let dir = copy_dir(data, &machine);
        let Some(lock) = try_lock_copy(&dir)? else {
            continue;
        };
        let Ok(marker) = std::fs::read_to_string(dir.join(REBUILDING)) else {
            continue;
        };
        // A marker that won't parse keeps no stop, so the rebuild stands in
        // one no version wrote: if this rebuild fails too, the copy is left
        // stopped with it, and the next Sync now tries again rather than
        // waiting for another version (review of #132, L-a).
        let stop = serde_json::from_str(&marker).unwrap_or_else(|_| Stopped {
            version: String::new(),
            ..Stopped::new(&machine, 0, "a rebuild of this copy was interrupted")
        });
        left.push(Rebuild {
            machine,
            dir,
            stop,
            _lock: lock,
        });
    }
    Ok(left)
}

/// Sets the copy in `dir`, stopped under [`OWN_DATABASE`] at its delete,
/// to pull that delete again at this sync, with one try left: one that
/// fails again stops it the same way, and one that works goes on.
fn try_delete_again(dir: &Path, copy: &Stopped) -> Result<()> {
    let retrying = Retrying {
        machine: copy.machine.clone(),
        seq: copy.seq,
        tries: DELETE_TRIES - 1,
        why: copy.why.clone(),
    };
    let text = serde_json::to_string(&retrying)?;
    let mut store = Store::open(dir)?;
    store.write_unscoped(|tx| {
        tx.execute(
            "DELETE FROM sync_state WHERE key IN (?1, ?2)",
            [STOPPED, REPULL_STARTED],
        )?;
        for (key, value) in [(REPULL, (copy.seq - 1).to_string()), (RETRYING, text)] {
            tx.execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                rusqlite::params![key, value],
            )?;
        }
        Ok(())
    })
}

/// Clears the copies in `rebuilds` and rebuilds them together from the
/// service's first operation. Each one's rebuilding marker holds its stop
/// throughout, so a process that ends part-way leaves markers the next
/// [`restart_stopped`] resumes from. A marker goes once its copy is whole or
/// stopped again; one whose stop can't be written, as on a full disk, keeps
/// it, so that copy is resumed too rather than left part-built with nothing
/// to say so (review of PR #337).
fn rebuild_locked(
    files: &orcnotes_core::sync::settings::Files,
    timeouts: orcnotes_sync_client::Timeouts,
    rebuilds: &[Rebuild],
    in_place: bool,
) -> Result<()> {
    if rebuilds.is_empty() {
        return Ok(());
    }
    // Read before anything is cleared, so without them the stopped copies
    // stay readable as they are (review of PR #343).
    let service = connected(files)?;
    mark_rebuilding(rebuilds)?;
    let rebuilt = rebuilds
        .iter()
        .try_for_each(|rebuild| clear_copy(rebuild, in_place))
        .and_then(|()| rebuild_copies(files, &service, timeouts, rebuilds));
    for Rebuild { dir, stop, .. } in rebuilds {
        // Stopped again as they were, so the next Sync now tries again
        // rather than applying later operations into a part-built copy.
        if rebuilt.is_ok() || write_stopped(dir, stop).is_ok() {
            let _ = std::fs::remove_file(dir.join(REBUILDING));
        }
    }
    rebuilt
}

/// Writes each copy's rebuilding marker, holding its stop. When one can't be
/// written, those this call added go again, their copies untouched, and one
/// an interrupted rebuild left stays, the only sign that its copy isn't
/// whole.
fn mark_rebuilding(rebuilds: &[Rebuild]) -> Result<()> {
    let mut added = Vec::new();
    let marked = rebuilds.iter().try_for_each(|Rebuild { dir, stop, .. }| {
        // Readers leave the copy out while it's rebuilt (sync-service
        // FR-026). The marker is written whole or not at all: a process that
        // ends while writing it leaves no half-written one (review of #132,
        // L-a).
        let marker = dir.join(REBUILDING);
        let left = marker.exists();
        let partial = dir.join(format!("{REBUILDING}.partial"));
        std::fs::write(&partial, serde_json::to_string(stop)?)?;
        std::fs::rename(&partial, &marker)?;
        if !left {
            added.push(marker);
        }
        Ok(())
    });
    if marked.is_err() {
        for marker in added {
            let _ = std::fs::remove_file(marker);
        }
    }
    marked
}

/// Clears the copy's database, for its rebuild ([`clear_database`]).
fn clear_copy(Rebuild { dir, stop, .. }: &Rebuild, in_place: bool) -> Result<()> {
    clear_database(dir, in_place)?;
    if stop.version == REBUILD {
        // Kept in the fresh copy, so a delete that runs out of tries at the
        // same `seq` after the rebuild stops for good (workspace-delete
        // FR-011).
        let mut store = Store::open(dir)?;
        store.write_unscoped(|tx| {
            tx.execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                rusqlite::params![REBUILT_FOR, stop.seq.to_string()],
            )?;
            Ok(())
        })?;
    }
    Ok(())
}

/// Applies every operation the service holds of the machines of `rebuilds`
/// into their copies, from the first, in the service's order, leaving this
/// machine's cursor where it is. A copy that stops takes no more, while the
/// others go on.
fn rebuild_copies(
    files: &orcnotes_core::sync::settings::Files,
    Connected { url, token, .. }: &Connected,
    timeouts: orcnotes_sync_client::Timeouts,
    rebuilds: &[Rebuild],
) -> Result<()> {
    let client = orcnotes_sync_client::Client::new(url, timeouts);
    // Nothing at or after an operation this machine stopped at applies, in
    // a copy either: the rebuild ends there, and the catch-up goes on from
    // it once Orc Notes is updated (review round 1 of PR #240, L2).
    let stop = update_required(files.dir())?;
    let mut going: Vec<&Rebuild> = rebuilds.iter().collect();
    let mut after = 0;
    let mut pages = Pages::default();
    loop {
        let answer = pages
            .next(&client, token, after)
            .map_err(|failure| crate::sync_now::refusal(files, url.as_str(), failure, None))?;
        let Some(answer) = answer else {
            continue;
        };
        let mut open = OpenCopies::new(files.dir());
        let ran = rebuild_page(
            &mut open,
            &mut going,
            &mut after,
            &answer.ops,
            stop.as_ref(),
        );
        if !open.saved(ran)? {
            return Ok(());
        }
        if answer.last {
            return Ok(());
        }
    }
}

/// Applies the page `raws` into the copies in `going` that are being
/// rebuilt, moving `after` along with it. Returns whether the rebuild takes
/// the pages after it.
fn rebuild_page(
    open: &mut OpenCopies,
    going: &mut Vec<&Rebuild>,
    after: &mut i64,
    raws: &[serde_json::Value],
    stop: Option<&UpdateRequired>,
) -> Result<bool> {
    for raw in raws {
        *after = raw["seq"].as_i64().unwrap_or(*after);
        let seq = *after;
        if stop.is_some_and(|stop| seq >= stop.seq) || going.is_empty() {
            return Ok(false);
        }
        // Read as a catch-up reads it, so a newer body version stops the
        // copy too; another machine's that this copy holds stops it as the
        // copy's own machine's does.
        let op = readable(&raw["envelope"]).map(|envelope| Relayed {
            seq,
            received_at: raw["received_at"].as_str().unwrap_or_default().to_owned(),
            envelope,
        });
        let mut still = Vec::new();
        for rebuild in going.drain(..) {
            if rebuild_with(open, rebuild, seq, raw, &op)? {
                still.push(rebuild);
            }
        }
        *going = still;
        end_here_in_a_test(&format!("rebuilt:{seq}"));
        open.save_when_read()?;
    }
    Ok(true)
}

/// Applies the operation `op`, relayed at `seq` as `raw`, into the copy
/// `rebuild` rebuilds, when it's one the copy holds: the copy's own
/// machine's, or any other linked machine's of a workspace it holds
/// (FR-040). Returns whether the copy takes the operations after it.
fn rebuild_with(
    open: &mut OpenCopies,
    rebuild: &Rebuild,
    seq: i64,
    raw: &serde_json::Value,
    op: &std::result::Result<Relayed, String>,
) -> Result<bool> {
    let Rebuild { machine, dir, .. } = rebuild;
    let data = &open.data.clone();
    match op {
        Ok(op) => {
            if !routes_to_rebuilt(data, machine, &op.envelope) {
                return Ok(true);
            }
            Ok(!matches!(
                open.apply(machine, op, false)?,
                Outcome::Stopped(_) | Outcome::Retry(_) | Outcome::UpdateRequired(_)
            ))
        }
        Err(why) => {
            let theirs = raw["envelope"]["machine"].as_str() == Some(machine);
            if !theirs
                && route_raw(data, &raw["envelope"], Some(machine)) != Route::Copy(machine.clone())
            {
                return Ok(true);
            }
            open.save()?;
            write_stopped(dir, &Stopped::new(machine, seq, why.as_str()))?;
            Ok(false)
        }
    }
}

/// What a catch-up did: how many of the other machines' operations it
/// received and applied, this machine's cursor after, the copies that
/// stopped, and whether it rebuilt the copies because the service no longer
/// held what this machine's cursor named.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CaughtUp {
    pub received: usize,
    pub applied: usize,
    pub cursor: i64,
    pub stopped: Vec<Stopped>,
    pub rebuilt: bool,
    /// The deletes ignored, each saying which (workspace-delete FR-011).
    pub ignored: Vec<String>,
    /// How many operations this machine's own database applied or took
    /// back, as [`Applied::replays`] counts them.
    pub replays: usize,
    /// The operation this build can't read that this machine stopped at.
    pub update_required: Option<UpdateRequired>,
}

/// The service this machine is connected to: its own ID there, the service's
/// address, and its token.
struct Connected {
    machine: String,
    url: orcnotes_sync_client::ServiceUrl,
    token: String,
}

/// This machine's connection, refused with `SYNC_NOT_CONNECTED` without one
/// or without its token.
fn connected(files: &orcnotes_core::sync::settings::Files) -> Result<Connected> {
    use orcnotes_core::{Error, ErrorCode};
    let connection = files.connection()?.ok_or_else(|| {
        Error::new(
            ErrorCode::SyncNotConnected,
            "this machine isn't connected to a sync service",
        )
    })?;
    let token = files.token()?.ok_or_else(|| {
        Error::new(
            ErrorCode::SyncNotConnected,
            "this machine has no token for its sync service",
        )
    })?;
    Ok(Connected {
        machine: connection.machine.id,
        url: orcnotes_sync_client::ServiceUrl::parse(&connection.service.url)
            .map_err(|why| Error::new(ErrorCode::Storage, why))?,
        token,
    })
}

/// Fetches every operation the service holds after this machine's cursor,
/// 500 at a time, applies each other machine's into its copy, and reports
/// the cursor (sync-service FR-016, FR-018): what the app's worker does from
/// the stream, for a machine to catch up on request. At an operation this
/// build can't read, the machine stops ([`UpdateRequired`]): what came
/// before it is applied, and nothing after it is fetched. When the
/// service no longer holds the operation at this machine's cursor, as after
/// a restore from an earlier backup, the copies are rebuilt from the start.
pub fn catch_up(
    files: &orcnotes_core::sync::settings::Files,
    timeouts: orcnotes_sync_client::Timeouts,
) -> Result<CaughtUp> {
    let Connected {
        machine,
        url,
        token,
    } = connected(files)?;
    catch_up_within(
        files.dir(),
        &machine,
        &url,
        &token,
        Limits::Fixed(timeouts),
        None,
    )
    .map_err(|failed| match failed {
        Failed::Local(error) => error,
        Failed::Network { failure, .. } => {
            crate::sync_now::refusal(files, url.as_str(), failure, None)
        }
    })
}

/// The time limits of a catch-up's requests: the same for each, as `sync
/// now` and the app keep, or what's left of a command's budget.
#[derive(Clone, Copy)]
enum Limits<'a> {
    Fixed(orcnotes_sync_client::Timeouts),
    Budget(&'a orcnotes_sync_client::Budget),
}

impl Limits<'_> {
    /// A client for the next request, or `None` when too little of the
    /// budget is left to try one.
    fn client(
        self,
        url: &orcnotes_sync_client::ServiceUrl,
    ) -> Option<orcnotes_sync_client::Client> {
        let timeouts = match self {
            Limits::Fixed(timeouts) => Some(timeouts),
            Limits::Budget(budget) => budget.timeouts(),
        }?;
        Some(orcnotes_sync_client::Client::new(url, timeouts))
    }
}

/// Why a catch-up stopped before it was done.
enum Failed {
    /// Something here failed, such as the database.
    Local(orcnotes_core::Error),
    /// A request failed; `answered` says whether one before it in this
    /// catch-up got its answer.
    Network {
        failure: orcnotes_sync_client::Failure,
        answered: bool,
    },
}

impl From<orcnotes_core::Error> for Failed {
    fn from(error: orcnotes_core::Error) -> Failed {
        Failed::Local(error)
    }
}

/// What the app does after each page of its catch-up ([`catch_up_paged`]),
/// and after what the copies pulled again, if that did anything: given what
/// it did and this machine's cursor after it, whether the catch-up goes on.
pub type AfterPage<'a> = &'a mut dyn FnMut(&Page, i64) -> bool;

/// Why [`catch_up_paged`] ended before it was done.
#[derive(Debug)]
pub enum PagedFailure {
    /// Something here failed, such as saving a page: this machine's cursor
    /// stays before what wasn't saved.
    Local(orcnotes_core::Error),
    /// A request to the service failed.
    Network(orcnotes_sync_client::Failure),
}

/// [`catch_up`] for the app, before its stream goes live: the same pages,
/// applied the same way, `after_page` called once each is saved, which
/// reports the cursor. Every page is reported by then, so this makes no
/// report of its own. The catch-up ends early, keeping what it saved, when
/// `after_page` says so.
pub fn catch_up_paged(
    data: &Path,
    this_machine: &str,
    url: &orcnotes_sync_client::ServiceUrl,
    token: &str,
    timeouts: orcnotes_sync_client::Timeouts,
    after_page: AfterPage<'_>,
) -> std::result::Result<CaughtUp, PagedFailure> {
    catch_up_within(
        data,
        this_machine,
        url,
        token,
        Limits::Fixed(timeouts),
        Some(after_page),
    )
    .map_err(|failed| match failed {
        Failed::Local(error) => PagedFailure::Local(error),
        Failed::Network { failure, .. } => PagedFailure::Network(failure),
    })
}

/// The catch-up [`catch_up`], [`catch_up_paged`], and [`before_command`]
/// share, each request within `limits`. When a budget runs out before a request, it ends there,
/// keeping what it applied: each page commits as it goes (FR-019), so the
/// next catch-up goes on from this machine's cursor.
fn catch_up_within(
    data: &Path,
    this_machine: &str,
    url: &orcnotes_sync_client::ServiceUrl,
    token: &str,
    limits: Limits<'_>,
    mut after_page: Option<AfterPage<'_>>,
) -> std::result::Result<CaughtUp, Failed> {
    let failed = |answered: bool| move |failure| Failed::Network { failure, answered };
    // Only what's past the cursor counts as received: a rebuild fetches
    // again what this machine had already seen.
    let seen = cursor(data)?;
    // Whether the service has answered a request of this catch-up: the
    // check of the cursor asks it nothing at cursor 0, so then the first
    // page is the first request (review round 1 of PR #240, L1).
    let mut answered = false;
    let mut caught = CaughtUp {
        cursor: seen,
        ..CaughtUp::default()
    };
    let Some(client) = limits.client(url) else {
        return Ok(caught);
    };
    caught.rebuilt = ensure_cursor_current(data, &client, token).map_err(failed(false))?;
    answered |= seen != 0;
    let mut tried = Vec::new();
    let mut pages = Pages::default();
    loop {
        let Some(client) = limits.client(url) else {
            caught.cursor = cursor(data)?;
            return Ok(caught);
        };
        let after = cursor(data)?;
        let answer = pages
            .next(&client, token, after)
            .map_err(failed(answered))?;
        answered = true;
        let Some(answer) = answer else {
            continue;
        };
        let page = apply_relayed(data, this_machine, &answer.ops, seen)?;
        caught.received += page.received;
        caught.applied += page.applied;
        caught.replays += page.replays;
        if let Some(after_page) = &mut after_page {
            caught.cursor = cursor(data)?;
            if !after_page(&page, caught.cursor) {
                return Ok(caught);
            }
        }
        caught.stopped.extend(page.stopped);
        caught.ignored.extend(page.ignored);
        tried.extend(page.retrying.into_iter().map(|retrying| retrying.machine));
        if page.update_required.is_some() {
            caught.update_required = page.update_required;
            break;
        }
        if answer.last {
            break;
        }
    }
    // Once the pages are applied, so a copy whose delete just failed waits
    // for the next sync (review of #184). A machine stopped at an operation
    // it can't read pulls nothing again, since what it would pull may come
    // after it.
    if caught.update_required.is_none()
        && let Some(client) = limits.client(url)
    {
        let pulled = repull(data, &client, token, &tried).map_err(failed(true))?;
        let pulled = Page {
            stopped: pulled.stopped,
            ignored: pulled.ignored,
            retrying: pulled.retrying,
            ..Page::default()
        };
        if pulled != Page::default()
            && let Some(after_page) = &mut after_page
        {
            after_page(&pulled, cursor(data)?);
        }
        caught.stopped.extend(pulled.stopped);
        caught.ignored.extend(pulled.ignored);
    }
    caught.cursor = cursor(data)?;
    if after_page.is_none()
        && let Some(client) = limits.client(url)
    {
        client
            .report_cursor(token, caught.cursor)
            .map_err(failed(true))?;
    }
    Ok(caught)
}

/// The file a live app holds locked in the data folder, while its worker
/// applies the other machines' operations as they arrive.
pub const LIVE_LOCK: &str = "sync-live.lock";

/// Whether an app holds [`LIVE_LOCK`] in the data folder `data`.
pub fn app_is_live(data: &Path) -> bool {
    let Ok(file) = std::fs::OpenOptions::new()
        .read(true)
        .open(data.join(LIVE_LOCK))
    else {
        return false;
    };
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(std::fs::TryLockError::WouldBlock) => true,
        Err(std::fs::TryLockError::Error(_)) => false,
    }
}

/// The CLI's catch-up before a command (sync-service FR-021, FR-038): on a
/// connected machine where no app is live, within what's left of the
/// command's network `budget`, which it starts, and not within 30 seconds
/// of a request that failed. It never refuses the command: what it can't
/// do waits for the next command, and the notices it returns say what the
/// command should know, such as a stop at an operation this build can't
/// read. A request that gets no answer, or fails, before the service
/// answered one starts the 30-second skip; running out of budget after an
/// answer starts none. A stop this machine recorded is said whenever it
/// stands, even when the catch-up doesn't run, as while an app is live
/// (review round 1 of PR #240, M1).
pub fn before_command(
    files: &orcnotes_core::sync::settings::Files,
    budget: &orcnotes_sync_client::Budget,
) -> Vec<String> {
    let Ok(Some(connection)) = files.connection() else {
        return Vec::new();
    };
    if connection.removed_at.is_some() {
        return Vec::new();
    }
    let mut notices = catch_up_before(files, &connection, budget);
    let code = orcnotes_core::ErrorCode::SyncUpdateRequired.as_str();
    if !notices.iter().any(|notice| notice.starts_with(code))
        && let Ok(Some(stop)) = update_required(files.dir())
    {
        notices.push(update_required_notice(files, &stop));
    }
    notices
}

/// The notice of the stop `stop`.
fn update_required_notice(
    files: &orcnotes_core::sync::settings::Files,
    stop: &UpdateRequired,
) -> String {
    let refusal = crate::sync_now::update_required(files, stop);
    format!("{}: {}", refusal.code.as_str(), refusal.message)
}

/// [`before_command`]'s catch-up, on the connected machine `connection`.
fn catch_up_before(
    files: &orcnotes_core::sync::settings::Files,
    connection: &orcnotes_core::sync::settings::Connection,
    budget: &orcnotes_sync_client::Budget,
) -> Vec<String> {
    use orcnotes_sync_client::ServiceUrl;
    let data = files.dir();
    if app_is_live(data) {
        return Vec::new();
    }
    let (Ok(Some(token)), Ok(url)) = (files.token(), ServiceUrl::parse(&connection.service.url))
    else {
        return Vec::new();
    };
    if skipping(data) {
        return Vec::new();
    }
    budget.start();
    if let Err(error) = know_this_machine(data, &connection.machine.id, &connection.machine.name) {
        return vec![couldnt(&error.message)];
    }
    match catch_up_within(
        data,
        &connection.machine.id,
        &url,
        &token,
        Limits::Budget(budget),
        None,
    ) {
        Ok(caught) => caught
            .update_required
            .map(|stop| update_required_notice(files, &stop))
            .into_iter()
            .collect(),
        Err(Failed::Local(error)) => vec![couldnt(&error.message)],
        Err(Failed::Network { failure, answered }) => {
            // A removed machine is marked so, as `sync now` marks it, so
            // its writes are refused from the next command on.
            let _ = crate::sync_now::refusal(files, url.as_str(), failure, None);
            if !answered {
                start_skip(data);
            }
            Vec::new()
        }
    }
}

/// The notice for a catch-up before a command that failed here, `why`.
fn couldnt(why: &str) -> String {
    format!(
        "this machine couldn't catch up with the other machines before this command ({why}); the command went ahead on what it holds, and `orcnotes sync now` tries again"
    )
}

/// Whether a request failed within the last 30 seconds, so commands skip
/// the network.
fn skipping(data: &Path) -> bool {
    let Ok(store) = Store::open(data) else {
        return false;
    };
    let Ok(Some(failed)) = orcnotes_core::sync::outbox::send_failed_at(store.connection()) else {
        return false;
    };
    let since = orcnotes_core::clock::seconds_since(&failed).unwrap_or(i64::MAX);
    (0..orcnotes_sync_client::send::SKIP_AFTER_FAILURE.as_secs() as i64).contains(&since)
}

/// Starts the 30-second skip, once and without waiting: after a request
/// only the budget's reserve is left, so one another process holds the
/// database for is left out, and the next command tries the service again.
fn start_skip(data: &Path) {
    if let Ok(mut store) = Store::open(data) {
        let now = orcnotes_core::clock::system_now();
        let _ = store.write_within(std::time::Duration::ZERO, |tx| {
            orcnotes_core::sync::outbox::set_send_failed_at(tx, Some(&now))
        });
    }
}

/// What applying operations as the service relayed them did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    /// How many were other machines' and past `seen`.
    pub received: usize,
    /// How many a copy applied.
    pub applied: usize,
    /// The copies that stopped.
    pub stopped: Vec<Stopped>,
    /// The deletes ignored, each saying which.
    pub ignored: Vec<String>,
    /// The deletes that wait to be tried again.
    pub retrying: Vec<Retrying>,
    /// How many operations this machine's own database applied or took
    /// back, as [`Applied::replays`] counts them.
    pub replays: usize,
    /// The operation this build can't read that this machine stopped at,
    /// when it stopped in this page.
    pub update_required: Option<UpdateRequired>,
}

/// Applies operations as the service relays them, `{seq, received_at,
/// envelope}` each, in order: what a catch-up's page and the app's stream
/// both hand over (review round 3 of PR #101). Each envelope is read as
/// [`readable`] reads it, so an unknown kind or field, or a newer envelope
/// or body version, is unreadable, not dropped: the operations before it
/// are applied first, then this machine stops at it, its cursor staying
/// before it, and applies nothing after it, in its own database or a copy,
/// until a build that reads it takes it (sync-service FR-021). The stop is
/// recorded, so the app's stream, which hands over one operation at a time,
/// skips what follows too. `seen` is the cursor before, for counting what's
/// new.
pub fn apply_relayed(
    data: &Path,
    this_machine: &str,
    raws: &[serde_json::Value],
    seen: i64,
) -> Result<Page> {
    let mut page = Page::default();
    let mut ops = Vec::new();
    // Applies what's gathered, and says whether this machine stopped in it,
    // at a whole sent in parts that this build can't read.
    let flush = |ops: &mut Vec<Relayed>, page: &mut Page| -> Result<bool> {
        let applied = apply(data, this_machine, ops)?;
        page.applied += applied.applied;
        page.replays += applied.replays;
        page.stopped.extend(applied.stopped);
        page.ignored.extend(applied.ignored);
        page.retrying.extend(applied.retrying);
        ops.clear();
        match applied.update_required {
            Some(stop) if record_update_required(data, &stop)? => {
                page.update_required = Some(stop);
                Ok(true)
            }
            _ => Ok(false),
        }
    };
    // A stop at or below the cursor is stale: another process applied the
    // operation, so this machine goes on (review round 1 of PR #240, M3).
    let mine = own_identities(data, this_machine)?;
    let mut stopped_at = recorded_stop(Store::open(data)?.connection())?;
    if stopped_at
        .as_ref()
        .is_some_and(|stop| cursor(data).is_ok_and(|at| stop.seq <= at))
    {
        clear_update_required(data)?;
        stopped_at = None;
    }
    for raw in raws {
        let seq = raw["seq"].as_i64().unwrap_or_default();
        if stopped_at.as_ref().is_some_and(|stop| seq > stop.seq) {
            continue;
        }
        let machine = raw["envelope"]["machine"].as_str().unwrap_or_default();
        if !mine.contains(machine) && seq > seen {
            page.received += 1;
        }
        match readable(&raw["envelope"]) {
            Ok(envelope) => {
                if stopped_at.as_ref().is_some_and(|stop| stop.seq == seq) {
                    clear_update_required(data)?;
                    stopped_at = None;
                }
                ops.push(Relayed {
                    seq,
                    received_at: raw["received_at"].as_str().unwrap_or_default().to_owned(),
                    envelope,
                });
            }
            Err(why) => {
                if flush(&mut ops, &mut page)? {
                    return Ok(page);
                }
                let stop = UpdateRequired {
                    seq,
                    op: raw["envelope"]["op"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    machine: machine.to_owned(),
                    kind: raw["envelope"]["kind"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    why,
                    version: orcnotes_core::VERSION.to_owned(),
                };
                // Applied already, by another process: it's passed by.
                if !record_update_required(data, &stop)? {
                    continue;
                }
                page.update_required = Some(stop);
                return Ok(page);
            }
        }
    }
    flush(&mut ops, &mut page)?;
    Ok(page)
}

/// Checks that the service still holds the operation at this machine's
/// cursor, and rebuilds the copies from the start when it doesn't: a
/// service restored from an earlier backup holds fewer operations, and
/// numbers its next ones with `seq`s it gave before, which this machine
/// would otherwise skip. Returns whether it rebuilt them.
pub fn ensure_cursor_current(
    data: &Path,
    client: &orcnotes_sync_client::Client,
    token: &str,
) -> std::result::Result<bool, orcnotes_sync_client::Failure> {
    let local = |error: orcnotes_core::Error| orcnotes_sync_client::Failure::Invalid(error.message);
    let after = cursor(data).map_err(local)?;
    if after == 0 {
        return Ok(false);
    }
    let held = {
        let store = Store::open(data).map_err(local)?;
        read_text(store.connection(), CURSOR_OP).map_err(local)?
    };
    let answer = client.catch_up_at_most(token, after - 1, 1)?;
    let found = answer
        .ops
        .first()
        .filter(|op| op["seq"].as_i64() == Some(after));
    let current = answer.service.last_seq >= after
        && match (&held, found) {
            (Some(held), Some(op)) => op["envelope"]["op"].as_str() == Some(held.as_str()),
            (None, Some(_)) => true,
            (_, None) => false,
        };
    if current {
        return Ok(false);
    }
    reset(data).map_err(local)?;
    Ok(true)
}

/// Records `stopped` in the copy in `dir`, which isn't open here.
fn write_stopped(dir: &Path, stopped: &Stopped) -> Result<()> {
    record_stop(&mut Store::open(dir)?, stopped)
}

/// The global IDs of the instructions `envelope` names: those its write
/// carried out with `--for`, those its holds made pending, and those its
/// arguments name (`instruction`, `instructions`, `missing`) (review round 2
/// of PR #142, L1).
fn instruction_gids(envelope: &Envelope) -> Result<Vec<String>> {
    let value = serde_json::to_value(envelope)?;
    let body = &value["body"];
    let mut gids = Vec::new();
    let mut take = |reference: &serde_json::Value| {
        if let Some(gid) = reference["gid"].as_str() {
            gids.push(gid.to_owned());
        }
    };
    let each = |list: &serde_json::Value| list.as_array().cloned().unwrap_or_default();
    for reference in each(&body["carry_out"]) {
        take(&reference);
    }
    for pending in each(&body["effects"]["pending"]) {
        take(&pending["instruction"]);
    }
    take(&body["instruction"]);
    for key in ["instructions", "missing"] {
        for reference in each(&body[key]) {
            take(&reference);
        }
    }
    gids.sort();
    gids.dedup();
    Ok(gids)
}

/// One instruction row as another database holds it, with its owner.
type Held = (
    String,
    i64,
    String,
    Option<String>,
    Option<String>,
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// The global, harness, or machine instruction `gid` in `conn`, owned by
/// its `owner_machine`, or by `own` for the database's own.
fn held_instruction(
    conn: &rusqlite::Connection,
    gid: &str,
    own: Option<&str>,
) -> Result<Option<Held>> {
    use rusqlite::OptionalExtension;
    Ok(conn
        .query_row(
            "SELECT gid, number, layer, harness, scope_machine, cadence, text, created_at,
                    updated_at, removed_at, removed_reason, COALESCE(owner_machine, ?2)
               FROM instructions WHERE gid = ?1 AND workspace_id IS NULL",
            rusqlite::params![gid, own],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                    row.get(10)?,
                    row.get(11)?,
                ))
            },
        )
        .optional()?)
}

/// Brings into the copy in `dir` each global, harness, or machine
/// instruction `envelope` names that the copy doesn't hold: another
/// machine's, which the copy's machine kept. It's read from this machine's
/// own database, which holds its own and every one it keeps, or else from
/// the copy of the machine that owns it, and written with its owner, so the
/// copy never takes it for its machine's own (review round 1 of #142, H2).
///
/// The other copies open beside it, `others`, are committed first, so it
/// reads them as this operation found them, and are saved with this one once
/// it's applied ([`OpenCopies`]).
fn import_instructions(
    store: &mut Store,
    dir: &Path,
    envelope: &Envelope,
    others: &mut OpenCopies,
) -> Result<()> {
    let gids = instruction_gids(envelope)?;
    if gids.is_empty() {
        return Ok(());
    }
    let missing: Vec<String> = {
        let conn = store.connection();
        gids.into_iter()
            .filter(|gid| {
                !conn
                    .query_row(
                        "SELECT EXISTS (SELECT 1 FROM instructions WHERE gid = ?1)",
                        [gid],
                        |row| row.get::<_, bool>(0),
                    )
                    .unwrap_or(true)
            })
            .collect()
    };
    if missing.is_empty() {
        return Ok(());
    }
    others.commit()?;
    others.read_another = true;
    let Some(data) = dir.parent().and_then(Path::parent).and_then(Path::parent) else {
        return Ok(());
    };
    let mut sources: Vec<(PathBuf, Option<String>)> = Vec::new();
    sources.push((data.to_owned(), None));
    if let Ok(entries) = std::fs::read_dir(copies_dir(data)) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path != dir {
                let id = path.file_name().and_then(|n| n.to_str()).map(str::to_owned);
                sources.push((path, id));
            }
        }
    }
    let mut found: Vec<Held> = Vec::new();
    for (source, owner) in &sources {
        if found.len() == missing.len() {
            break;
        }
        let Ok(orcnotes_core::read_only::Opened::Ready(mut other)) =
            orcnotes_core::read_only::open(source)
        else {
            continue;
        };
        let rows = other.read(|tx| {
            // This machine's own carry its global ID once it has connected.
            let own = match owner {
                Some(id) => Some(id.clone()),
                None => orcnotes_core::instruction::this_machine(tx)?,
            };
            let mut rows = Vec::new();
            for gid in &missing {
                if found.iter().any(|row| &row.0 == gid) {
                    continue;
                }
                if let Some(row) = held_instruction(tx, gid, own.as_deref())? {
                    rows.push(row);
                }
            }
            Ok(rows)
        })?;
        found.extend(rows);
    }
    if found.is_empty() {
        return Ok(());
    }
    store.write_unscoped(|tx| {
        for row in &found {
            tx.execute(
                "INSERT OR IGNORE INTO instructions
                     (gid, number, layer, harness, scope_machine, cadence, text, created_at,
                      updated_at, removed_at, removed_reason, owner_machine)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                rusqlite::params![
                    row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8, row.9, row.10,
                    row.11
                ],
            )?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WRITER: &str = "0193b000-0000-7000-8000-0000000000a1";
    const OWNER: &str = "0193b000-0000-7000-8000-0000000000a2";
    const GID: &str = "0193b000-0000-7000-8000-0000000000f1";

    /// Review of PR #209, L2: a copy being rebuilt can't say whether it
    /// holds the workspace.
    #[cfg(feature = "sharing")]
    mod given_a_copy_being_rebuilt_and_none_known_to_hold_the_workspace {
        use super::*;

        #[test]
        fn when_an_operation_is_routed_then_it_goes_to_that_copy_not_its_writers() {
            let data = tempfile::tempdir().unwrap();
            let rebuilding = copy_dir(data.path(), OWNER);
            std::fs::create_dir_all(&rebuilding).unwrap();
            std::fs::write(rebuilding.join(REBUILDING), "").unwrap();

            let routed = route_of(data.path(), WRITER, Some(GID), AppliesInto::Holder, None);

            assert_eq!(routed, Route::Copy(OWNER.to_owned()));
        }
    }

    /// The copy of `machine` in `data`, open and locked as a page holds it.
    fn held_copy(data: &Path) -> (OpenCopies, PathBuf) {
        let dir = copy_dir(data, WRITER);
        std::fs::create_dir_all(&dir).unwrap();
        let mut open = OpenCopies::new(data);
        open.add(WRITER, try_lock_copy(&dir).unwrap());
        (open, dir)
    }

    mod given_a_page_holding_a_copy {
        use super::*;

        #[test]
        fn when_it_has_held_it_for_the_limit_then_another_applier_can_take_it() {
            let data = tempfile::tempdir().unwrap();
            let (mut open, dir) = held_copy(data.path());
            open.since = std::time::Instant::now().checked_sub(MOST_HELD);

            open.save_when_due().unwrap();

            assert!(try_lock_copy(&dir).unwrap().is_some());
        }

        #[test]
        fn when_it_has_only_begun_then_it_goes_on_holding_it() {
            let data = tempfile::tempdir().unwrap();
            let (mut open, dir) = held_copy(data.path());
            open.since = Some(std::time::Instant::now() + MOST_HELD);

            open.save_when_due().unwrap();

            // A shared workspace's routing reads every copy, so there each
            // operation is saved by itself.
            assert_eq!(try_lock_copy(&dir).unwrap().is_some(), SHARING);
        }
    }

    /// A copy of `machine` in `data` whose database holds the workspaces
    /// with global IDs `gids`, and nothing else.
    fn copy_holding(data: &Path, machine: &str, gids: &[&str]) -> PathBuf {
        let dir = copy_dir(data, machine);
        std::fs::create_dir_all(&dir).unwrap();
        let conn =
            rusqlite::Connection::open(dir.join(orcnotes_core::store::DATABASE_FILE)).unwrap();
        conn.execute("CREATE TABLE workspaces (gid TEXT)", [])
            .unwrap();
        for gid in gids {
            conn.execute("INSERT INTO workspaces (gid) VALUES (?1)", [gid])
                .unwrap();
        }
        dir
    }

    /// Review round 2 of PR #209, H2: the writer's own copy holds the
    /// workspace while another copy is rebuilt.
    mod given_a_copy_being_rebuilt_and_the_writers_copy_holding_the_workspace {
        use super::*;

        fn data() -> tempfile::TempDir {
            let data = tempfile::tempdir().unwrap();
            copy_holding(data.path(), WRITER, &[GID]);
            let rebuilding = copy_holding(data.path(), OWNER, &[]);
            std::fs::write(rebuilding.join(REBUILDING), "").unwrap();
            data
        }

        #[test]
        fn when_an_operation_is_routed_then_it_goes_to_its_writers_copy() {
            let data = data();

            let routed = route_of(data.path(), WRITER, Some(GID), AppliesInto::Holder, None);

            assert_eq!(routed, Route::Copy(WRITER.to_owned()));
        }

        #[test]
        fn when_the_rebuild_routes_an_operation_then_it_goes_to_its_writers_copy() {
            let data = data();

            let routed = route_of(
                data.path(),
                WRITER,
                Some(GID),
                AppliesInto::Holder,
                Some(OWNER),
            );

            assert_eq!(routed, Route::Copy(WRITER.to_owned()));
        }
    }

    /// Review round 2 of PR #209, H2, and round 3, L: neither the writer's
    /// copy nor the copy being rebuilt can say whether it holds the
    /// workspace.
    #[cfg(feature = "sharing")]
    mod given_a_copy_being_rebuilt_and_the_writers_copy_unreadable {
        use super::*;

        #[test]
        fn when_an_operation_is_routed_then_it_waits_to_be_settled_between_the_two() {
            let data = tempfile::tempdir().unwrap();
            let writers = copy_dir(data.path(), WRITER);
            std::fs::create_dir_all(&writers).unwrap();
            std::fs::write(
                writers.join(orcnotes_core::store::DATABASE_FILE),
                "not a database",
            )
            .unwrap();
            let rebuilding = copy_holding(data.path(), OWNER, &[]);
            std::fs::write(rebuilding.join(REBUILDING), "").unwrap();

            let routed = route_of(data.path(), WRITER, Some(GID), AppliesInto::Holder, None);

            assert_eq!(
                routed,
                Route::Unsettled(vec![WRITER.to_owned(), OWNER.to_owned()])
            );
        }
    }

    /// Review round 2 of PR #209, H2: a copy being rebuilt whose partly
    /// built database doesn't hold the workspace, which the writer's copy
    /// doesn't hold either.
    mod given_a_copy_being_rebuilt_that_doesnt_yet_hold_the_workspace {
        use super::*;

        #[test]
        fn when_its_rebuild_routes_an_operation_then_it_goes_to_its_writers_copy() {
            let data = tempfile::tempdir().unwrap();
            let rebuilding = copy_holding(data.path(), OWNER, &[]);
            std::fs::write(rebuilding.join(REBUILDING), "").unwrap();

            let routed = route_of(
                data.path(),
                WRITER,
                Some(GID),
                AppliesInto::Holder,
                Some(OWNER),
            );

            assert_eq!(routed, Route::Copy(WRITER.to_owned()));
        }
    }

    /// Review round 2 of PR #209, H2: a share goes to its writer's copy,
    /// whatever another copy holds.
    mod given_a_copy_being_rebuilt_and_a_share {
        use super::*;

        #[test]
        fn when_the_share_is_routed_then_it_goes_to_its_writers_copy() {
            let data = tempfile::tempdir().unwrap();
            let rebuilding = copy_holding(data.path(), OWNER, &[]);
            std::fs::write(rebuilding.join(REBUILDING), "").unwrap();

            let routed = route_of(
                data.path(),
                WRITER,
                Some(GID),
                AppliesInto::KnownHolder,
                None,
            );

            assert_eq!(routed, Route::Copy(WRITER.to_owned()));
        }
    }

    mod given_no_copy_that_could_hold_the_workspace {
        use super::*;

        #[test]
        fn when_an_operation_is_routed_then_it_goes_to_its_writers_copy() {
            let data = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(copy_dir(data.path(), OWNER)).unwrap();

            let routed = route_of(data.path(), WRITER, Some(GID), AppliesInto::Holder, None);

            assert_eq!(routed, Route::Copy(WRITER.to_owned()));
        }
    }
}

#[cfg(test)]
mod update_required_tests {
    use super::*;
    use rusqlite::trace::{TraceEvent, TraceEventCodes};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Review round 3 of PR #240, L1: the cursor and the stop are read in
    /// one statement, one snapshot, so a stop is never judged against a
    /// cursor another process moved in between.
    #[test]
    fn given_a_stop_above_the_cursor_when_it_is_read_then_one_statement_reads_both() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            r#"CREATE TABLE sync_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
               INSERT INTO sync_state (key, value) VALUES
                 ('cursor', '4'),
                 ('update_required', '{"seq":5,"op":"o","machine":"m","kind":"entry.teleport","why":"w","version":"0.6.0"}');"#,
        )
        .unwrap();
        let statements = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&statements);
        conn.trace_v2(
            TraceEventCodes::SQLITE_TRACE_STMT,
            Some(move |event: TraceEvent<'_>| {
                if let TraceEvent::Stmt(..) = event {
                    counted.fetch_add(1, Ordering::SeqCst);
                }
            }),
        )
        .unwrap();

        update_required_in(&conn).unwrap();

        assert_eq!(statements.load(Ordering::SeqCst), 1);
    }
}
