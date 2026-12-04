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

use crate::operations;
use orcnotes_core::sync::operation::{Envelope, Operation};
use orcnotes_core::{Result, Store};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The `sync_state` key of a copy's cursor, in the copy.
const COPY_CURSOR: &str = "copy_cursor";
/// The `sync_state` key holding why a copy stopped, in the copy.
pub const STOPPED: &str = "copy_stopped";
/// The `sync_state` key holding when the service received the last
/// operation the copy applied, in the copy: how current it is
/// (sync-service FR-026).
pub const COPY_AS_OF: &str = "copy_as_of";
/// The `sync_state` key of this machine's own cursor, in its database: the
/// last `seq` it has seen, which its operations carry as `base_seq` and
/// it reports to the service.
pub const CURSOR: &str = "cursor";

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

/// What applying a batch did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    /// How many operations a copy applied.
    pub applied: usize,
    /// This machine's cursor after the batch.
    pub cursor: i64,
    /// The copies that stopped in this batch.
    pub stopped: Vec<Stopped>,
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

fn read_key(conn: &rusqlite::Connection, key: &str) -> Result<Option<i64>> {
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

/// Stores `seq` under `key` unless what's stored is already past it, so a
/// cursor never moves back except by [`reset`].
fn advance(tx: &rusqlite::Transaction<'_>, key: &str, seq: i64) -> Result<()> {
    tx.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE
           SET value = CAST(MAX(CAST(value AS INTEGER), CAST(excluded.value AS INTEGER)) AS TEXT)",
        rusqlite::params![key, seq.to_string()],
    )?;
    Ok(())
}

/// Applies `ops`, in order, into the copies of the machines that wrote
/// them, skipping `this_machine`'s own, and moves this machine's cursor
/// past them.
pub fn apply(data: &Path, this_machine: &str, ops: &[Relayed]) -> Result<Applied> {
    let mut applied = Applied::default();
    for op in ops {
        let machine = op.envelope.machine.as_str();
        if machine == this_machine {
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
        match apply_one(data, op)? {
            Outcome::Applied => applied.applied += 1,
            Outcome::Skipped => {}
            Outcome::Stopped(stopped) => applied.stopped.push(stopped),
        }
    }
    if let Some(last) = ops.iter().max_by_key(|op| op.seq) {
        let mut store = Store::open(data)?;
        store.write(|tx| {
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
        })?;
    }
    applied.cursor = cursor(data)?;
    Ok(applied)
}

enum Outcome {
    Applied,
    Skipped,
    Stopped(Stopped),
}

fn apply_one(data: &Path, op: &Relayed) -> Result<Outcome> {
    let dir = copy_dir(data, &op.envelope.machine);
    let _lock = lock_copy(&dir)?;
    apply_locked(&dir, op)
}

/// Takes the copy in `dir`'s `apply.lock`: one applier at a time per copy,
/// across processes and threads, since the app's worker and a Sync now may
/// both apply the same operation, and the cursor is read before the
/// operation's own transaction. Released when the file is dropped.
fn lock_copy(dir: &Path) -> Result<std::fs::File> {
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

/// Applies `op` into the copy in `dir`, whose `apply.lock` the caller holds.
fn apply_locked(dir: &Path, op: &Relayed) -> Result<Outcome> {
    let mut store = Store::open(dir)?;
    if read_key(store.connection(), COPY_CURSOR)?.is_some_and(|seq| op.seq <= seq) {
        return Ok(Outcome::Skipped);
    }
    if read_text(store.connection(), STOPPED)?.is_some() {
        return Ok(Outcome::Skipped);
    }
    let envelope = &op.envelope;
    // A part of an operation sent in parts is kept until the last arrives,
    // which applies the whole (review B H1 of PR #101).
    let whole = match &envelope.operation {
        Operation::OperationPart(body) => {
            let part = &body.args;
            if part.part < part.parts {
                let key = format!("part:{}:{}", part.of, part.part);
                orcnotes_core::sync::scope::with_cursor(COPY_CURSOR, op.seq, || {
                    store.write_unscoped(|tx| {
                        tx.execute(
                            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                            rusqlite::params![key, part.text],
                        )?;
                        Ok(())
                    })
                })?;
                return Ok(Outcome::Skipped);
            }
            let mut text = String::new();
            for number in 1..part.parts {
                match read_text(store.connection(), &format!("part:{}:{number}", part.of))? {
                    Some(piece) => text.push_str(&piece),
                    None => {
                        return stop_copy(
                            store,
                            envelope,
                            op.seq,
                            format!("part {number} of the operation {} never arrived", part.of),
                        );
                    }
                }
            }
            text.push_str(&part.text);
            match Envelope::from_json(&text) {
                // A whole is the sending machine's own operation; one that
                // names another machine is refused (review round 2).
                Ok(whole) if whole.machine != envelope.machine => {
                    return stop_copy(
                        store,
                        envelope,
                        op.seq,
                        format!(
                            "the operation {} sent in parts names the machine {}, not the one that sent its parts",
                            part.of, whole.machine
                        ),
                    );
                }
                Ok(whole) => Some(whole),
                Err(error) => return stop_copy(store, envelope, op.seq, error.message),
            }
        }
        _ => None,
    };
    let applying = whole.as_ref().unwrap_or(envelope);
    let (mut store, result) = orcnotes_core::sync::scope::with_cursor(COPY_CURSOR, op.seq, || {
        match &applying.operation {
            // A machine's own instructions and policies, mirrored as rows, so
            // its later changes to them replay in its copy.
            // A share from an older schema is brought to this one first, and
            // one from a newer schema stops the copy (workspace-rename FR-016).
            Operation::MachineSnapshot(body) => {
                let mut share = body.args.clone();
                let result =
                    orcnotes_core::sync::snapshot::migrate_machine(&mut share, applying.schema)
                        .and_then(|()| {
                            store.write_unscoped(|tx| {
                                orcnotes_core::sync::snapshot::mirror_machine(tx, &share)
                            })
                        });
                (store, result)
            }
            // Replay replaces a workspace the copy received with a newer
            // snapshot of it in one transaction (issue #84, review B M1).
            // A copy keeps the holds each operation recorded as facts
            // (issue #114).
            _ => operations::replay_into_copy(store, applying, &op.received_at),
        }
    });
    match result {
        Ok(()) => {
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
                if let Operation::OperationPart(body) = &envelope.operation {
                    tx.execute(
                        "DELETE FROM sync_state WHERE key LIKE ?1",
                        [format!("part:{}:%", body.args.of)],
                    )?;
                }
                Ok(())
            })?;
            Ok(Outcome::Applied)
        }
        Err(error) => stop_copy(store, envelope, op.seq, error.message),
    }
}

/// Stops the copy in `store` at `seq`, for `why`.
fn stop_copy(mut store: Store, envelope: &Envelope, seq: i64, why: String) -> Result<Outcome> {
    let stopped = Stopped::new(&envelope.machine, seq, why);
    let text = serde_json::to_string(&stopped)?;
    store.write_unscoped(|tx| {
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![STOPPED, text],
        )?;
        Ok(())
    })?;
    Ok(Outcome::Stopped(stopped))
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

/// Forgets every copy and this machine's cursor, so the next catch-up
/// rebuilds the copies from the service's first operation: what a machine
/// does when the service no longer holds what its cursor names.
pub fn reset(data: &Path) -> Result<()> {
    match std::fs::remove_dir_all(copies_dir(data)) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let mut store = Store::open(data)?;
    store.write(|tx| {
        tx.execute(
            "DELETE FROM sync_state WHERE key IN (?1, ?2)",
            rusqlite::params![CURSOR, CURSOR_OP],
        )?;
        Ok(())
    })
}

/// The copies that stopped under another Orc Notes version than this one,
/// which may read or apply what stopped them: each is cleared and rebuilt
/// from the service's first operation with its own cursor, holding its
/// `apply.lock` throughout, so the app's worker waits rather than applying a
/// later operation into an empty copy. This machine's cursor stays where it
/// is, so nothing the app moved past is missed (review round 2 of PR #101).
/// A copy this version stopped stays stopped, unless replay re-judging an
/// operation's recorded holds stopped it, which copies no longer do (issue
/// #114). Sync now and the app's worker, when its stream opens, call it.
/// Returns the machines it restarted.
pub fn restart_stopped(
    files: &orcnotes_core::sync::settings::Files,
    timeouts: orcnotes_sync_client::Timeouts,
) -> Result<Vec<String>> {
    let data = files.dir();
    let mut restarted = Vec::new();
    // A rebuild a process left part-way, ended before its guard removed the
    // marker: no one holds the copy's lock, so it's rebuilt again from the
    // stop the marker kept (review round 3 of #132, M1). One whose lock is
    // held is still being rebuilt, and is left alone.
    for machine in rebuilding(data) {
        let dir = copy_dir(data, &machine);
        let Some(_lock) = try_lock_copy(&dir)? else {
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
        rebuild_locked(files, timeouts, &machine, &dir, &stop)?;
        restarted.push(machine);
    }
    for copy in stopped(data)? {
        // A copy stopped because replay re-judged an operation's recorded
        // holds can apply now that copies keep them as facts, whatever
        // version stopped it (issue #114).
        let holds_differed = copy.why.starts_with(crate::operations::HOLDS_DIFFER);
        if (copy.version == orcnotes_core::VERSION && !holds_differed)
            || !is_machine_id(&copy.machine)
        {
            continue;
        }
        let dir = copy_dir(data, &copy.machine);
        let _lock = lock_copy(&dir)?;
        // Another Sync now or the app may have rebuilt it while this one
        // waited for the lock (review of PR #129).
        if read_stop(&dir).as_ref() != Some(&copy) {
            continue;
        }
        rebuild_locked(files, timeouts, &copy.machine, &dir, &copy)?;
        restarted.push(copy.machine);
    }
    Ok(restarted)
}

/// Clears the copy in `dir` and rebuilds it from the service's first
/// operation of `machine`, the caller holding its `apply.lock`. The
/// rebuilding marker holds `stop` throughout, so a process that ends
/// part-way leaves a marker the next [`restart_stopped`] resumes from; the
/// marker goes once the copy is whole or stopped again.
fn rebuild_locked(
    files: &orcnotes_core::sync::settings::Files,
    timeouts: orcnotes_sync_client::Timeouts,
    machine: &str,
    dir: &Path,
    stop: &Stopped,
) -> Result<()> {
    // Readers leave the copy out while it's rebuilt (sync-service FR-026).
    // The marker is written whole or not at all: a process that ends while
    // writing it leaves no half-written one (review of #132, L-a).
    let partial = dir.join(format!("{REBUILDING}.partial"));
    std::fs::write(&partial, serde_json::to_string(stop)?)?;
    std::fs::rename(&partial, dir.join(REBUILDING))?;
    let _rebuilt = Rebuilt(dir.join(REBUILDING));
    for suffix in ["", "-wal", "-shm"] {
        let path = dir.join(format!("{}{suffix}", orcnotes_core::store::DATABASE_FILE));
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    if let Err(error) = rebuild_copy(files, timeouts, machine, dir) {
        // Stopped again as it was, so the next Sync now tries again rather
        // than applying later operations into a part-built copy.
        write_stopped(dir, stop)?;
        return Err(error);
    }
    Ok(())
}

/// Removes a copy's rebuilding marker when the rebuild ends, however it
/// ends.
struct Rebuilt(PathBuf);

impl Drop for Rebuilt {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Applies every operation of `machine` the service holds into its copy in
/// `dir`, from the first, leaving this machine's cursor where it is. The
/// caller holds the copy's `apply.lock`.
fn rebuild_copy(
    files: &orcnotes_core::sync::settings::Files,
    timeouts: orcnotes_sync_client::Timeouts,
    machine: &str,
    dir: &Path,
) -> Result<()> {
    use orcnotes_core::{Error, ErrorCode};
    use orcnotes_sync_client::{Client, ServiceUrl};
    let (Some(connection), Some(token)) = (files.connection()?, files.token()?) else {
        return Ok(());
    };
    let url = ServiceUrl::parse(&connection.service.url)
        .map_err(|why| Error::new(ErrorCode::Storage, why))?;
    let client = Client::new(&url, timeouts);
    let mut after = 0;
    loop {
        let answer = client
            .catch_up(&token, after)
            .map_err(|failure| crate::sync_now::refusal(files, url.as_str(), failure, None))?;
        let count = answer.ops.len();
        for raw in answer.ops {
            after = raw["seq"].as_i64().unwrap_or(after);
            if raw["envelope"]["machine"].as_str() != Some(machine) {
                continue;
            }
            let op = match Envelope::from_json(&raw["envelope"].to_string()) {
                Ok(envelope) => Relayed {
                    seq: after,
                    received_at: raw["received_at"].as_str().unwrap_or_default().to_owned(),
                    envelope,
                },
                Err(error) => {
                    write_stopped(dir, &Stopped::new(machine, after, error.message))?;
                    return Ok(());
                }
            };
            if let Outcome::Stopped(_) = apply_locked(dir, &op)? {
                return Ok(());
            }
        }
        if count < orcnotes_sync_client::send::CATCH_UP_PAGE {
            return Ok(());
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
}

/// Fetches every operation the service holds after this machine's cursor,
/// 500 at a time, applies each other machine's into its copy, and reports
/// the cursor (sync-service FR-016, FR-018): what the app's worker does from
/// the stream, for a machine to catch up on request. An operation this build
/// can't read stops its machine's copy, as one it can't apply does. When the
/// service no longer holds the operation at this machine's cursor, as after
/// a restore from an earlier backup, the copies are rebuilt from the start.
pub fn catch_up(
    files: &orcnotes_core::sync::settings::Files,
    timeouts: orcnotes_sync_client::Timeouts,
) -> Result<CaughtUp> {
    use orcnotes_core::{Error, ErrorCode};
    use orcnotes_sync_client::{Client, ServiceUrl};
    let data = files.dir();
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
    let url = ServiceUrl::parse(&connection.service.url)
        .map_err(|why| Error::new(ErrorCode::Storage, why))?;
    let client = Client::new(&url, timeouts);
    let failed = |failure| crate::sync_now::refusal(files, url.as_str(), failure, None);
    // Only what's past the cursor counts as received: a rebuild fetches
    // again what this machine had already seen.
    let seen = cursor(data)?;
    let mut caught = CaughtUp {
        rebuilt: ensure_cursor_current(data, &client, &token).map_err(failed)?,
        ..CaughtUp::default()
    };
    loop {
        let after = cursor(data)?;
        let answer = client.catch_up(&token, after).map_err(failed)?;
        let count = answer.ops.len();
        let page = apply_relayed(data, &connection.machine.id, &answer.ops, seen)?;
        caught.received += page.received;
        caught.applied += page.applied;
        caught.stopped.extend(page.stopped);
        if count < orcnotes_sync_client::send::CATCH_UP_PAGE {
            break;
        }
    }
    caught.cursor = cursor(data)?;
    client
        .report_cursor(&token, caught.cursor)
        .map_err(failed)?;
    Ok(caught)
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
}

/// Applies operations as the service relays them, `{seq, received_at,
/// envelope}` each, in order: what a catch-up's page and the app's stream
/// both hand over (review round 3 of PR #101). Each envelope is read as
/// [`Envelope::from_json`] reads it, so an unknown kind or field is
/// unreadable, not dropped: the operations before it are applied first, then
/// its machine's copy stops and this machine's cursor moves past it, naming
/// it, so nothing earlier is skipped if applying fails. `seen` is the cursor
/// before, for counting what's new.
pub fn apply_relayed(
    data: &Path,
    this_machine: &str,
    raws: &[serde_json::Value],
    seen: i64,
) -> Result<Page> {
    let mut page = Page::default();
    let mut ops = Vec::new();
    let flush = |ops: &mut Vec<Relayed>, page: &mut Page| -> Result<()> {
        let applied = apply(data, this_machine, ops)?;
        page.applied += applied.applied;
        page.stopped.extend(applied.stopped);
        ops.clear();
        Ok(())
    };
    for raw in raws {
        let seq = raw["seq"].as_i64().unwrap_or_default();
        let machine = raw["envelope"]["machine"].as_str().unwrap_or_default();
        if machine != this_machine && seq > seen {
            page.received += 1;
        }
        match Envelope::from_json(&raw["envelope"].to_string()) {
            Ok(envelope) => ops.push(Relayed {
                seq,
                received_at: raw["received_at"].as_str().unwrap_or_default().to_owned(),
                envelope,
            }),
            Err(error) => {
                flush(&mut ops, &mut page)?;
                if is_machine_id(machine) && machine != this_machine {
                    page.stopped.push(stop(data, machine, seq, &error.message)?);
                }
                let op = raw["envelope"]["op"].as_str().unwrap_or_default();
                set_cursor(data, seq, op)?;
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

/// Moves this machine's cursor to `seq`, the operation `op`, unless it's
/// already past it.
fn set_cursor(data: &Path, seq: i64, op: &str) -> Result<()> {
    let mut store = Store::open(data)?;
    store.write(|tx| {
        let before = read_key(tx, CURSOR)?.unwrap_or(0);
        advance(tx, CURSOR, seq)?;
        if seq >= before {
            tx.execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                rusqlite::params![CURSOR_OP, op],
            )?;
        }
        Ok(())
    })
}

/// Stops the copy of `machine` at `seq`, for `why`.
fn stop(data: &Path, machine: &str, seq: i64, why: &str) -> Result<Stopped> {
    let stopped = Stopped::new(machine, seq, why);
    write_stopped(&copy_dir(data, machine), &stopped)?;
    Ok(stopped)
}

/// Records `stopped` in the copy in `dir`.
fn write_stopped(dir: &Path, stopped: &Stopped) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut store = Store::open(dir)?;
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
