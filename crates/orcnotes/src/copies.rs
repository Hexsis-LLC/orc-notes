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
const STOPPED: &str = "copy_stopped";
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

/// A copy that stopped: its machine, the `seq` it stopped at, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stopped {
    pub machine: String,
    pub seq: i64,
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
}

/// Where the copy of the machine `machine` lives in the data folder `data`.
pub fn copy_dir(data: &Path, machine: &str) -> PathBuf {
    data.join("sync").join("machines").join(machine)
}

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
    use rusqlite::OptionalExtension;
    let mut all = Vec::new();
    let Ok(entries) = std::fs::read_dir(copies_dir(data)) else {
        return Ok(all);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.join(orcnotes_core::store::DATABASE_FILE).exists() {
            continue;
        }
        let store = Store::open(&path)?;
        let why: Option<String> = store
            .connection()
            .query_row(
                "SELECT value FROM sync_state WHERE key = ?1",
                [STOPPED],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(stopped) = why.and_then(|text| serde_json::from_str(&text).ok()) {
            all.push(stopped);
        }
    }
    Ok(all)
}

/// Applies `ops`, in order, into the copies of the machines that wrote
/// them, skipping `this_machine`'s own, and moves this machine's cursor
/// past them.
pub fn apply(data: &Path, this_machine: &str, ops: &[Relayed]) -> Result<Applied> {
    let mut applied = Applied::default();
    let mut last = cursor(data)?;
    for op in ops {
        last = last.max(op.seq);
        let machine = op.envelope.machine.as_str();
        if machine == this_machine {
            continue;
        }
        if !is_machine_id(machine) {
            applied.stopped.push(Stopped {
                machine: machine.to_owned(),
                seq: op.seq,
                why: "the operation names a machine that isn't a machine's ID".to_owned(),
            });
            continue;
        }
        match apply_one(data, op)? {
            Outcome::Applied => applied.applied += 1,
            Outcome::Skipped => {}
            Outcome::Stopped(stopped) => applied.stopped.push(stopped),
        }
    }
    let mut store = Store::open(data)?;
    store.write(|tx| {
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![CURSOR, last.to_string()],
        )?;
        Ok(())
    })?;
    applied.cursor = last;
    Ok(applied)
}

enum Outcome {
    Applied,
    Skipped,
    Stopped(Stopped),
}

fn apply_one(data: &Path, op: &Relayed) -> Result<Outcome> {
    let dir = copy_dir(data, &op.envelope.machine);
    std::fs::create_dir_all(&dir)?;
    // One applier at a time per copy, across processes: the app's worker and
    // a Sync now may both apply the same operation, and the cursor is read
    // before the operation's own transaction. Released when dropped.
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("apply.lock"))?;
    lock.lock()?;
    let store = Store::open(&dir)?;
    if read_key(store.connection(), COPY_CURSOR)?.is_some_and(|seq| op.seq <= seq) {
        return Ok(Outcome::Skipped);
    }
    let stopped: Option<String> = {
        use rusqlite::OptionalExtension;
        store
            .connection()
            .query_row(
                "SELECT value FROM sync_state WHERE key = ?1",
                [STOPPED],
                |row| row.get(0),
            )
            .optional()?
    };
    if stopped.is_some() {
        return Ok(Outcome::Skipped);
    }
    let envelope = &op.envelope;
    let result = orcnotes_core::sync::scope::with_cursor(COPY_CURSOR, op.seq, || {
        match &envelope.operation {
            // A machine's own instructions and policies, mirrored as rows, so
            // its later changes to them replay in its copy.
            Operation::MachineSnapshot(body) => {
                let mut store = store;
                let result = store.write_unscoped(|tx| {
                    orcnotes_core::sync::snapshot::mirror_machine(tx, &body.args)
                });
                (store, result)
            }
            // A snapshot of a workspace the copy holds means its machine
            // connected afresh: the newer one replaces it (issue #84).
            Operation::WorkspaceSnapshot(_) => {
                let mut store = store;
                let removed = match &envelope.workspace {
                    Some(gid) => store.write_unscoped(|tx| {
                        orcnotes_core::sync::snapshot::remove_received(tx, gid)
                    }),
                    None => Ok(()),
                };
                match removed {
                    Ok(()) => operations::replay(store, envelope, &op.received_at),
                    Err(error) => (store, Err(error)),
                }
            }
            _ => operations::replay(store, envelope, &op.received_at),
        }
    });
    let (mut store, result) = result;
    match result {
        Ok(()) => {
            // An operation that wrote nothing here, as one already so,
            // still moves the copy's cursor.
            store.write_unscoped(|tx| {
                tx.execute(
                    "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    rusqlite::params![COPY_CURSOR, op.seq.to_string()],
                )?;
                Ok(())
            })?;
            Ok(Outcome::Applied)
        }
        Err(error) => {
            let stopped = Stopped {
                machine: envelope.machine.clone(),
                seq: op.seq,
                why: error.message,
            };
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
    }
}

/// What a catch-up did: how many operations it received and applied, this
/// machine's cursor after, and the copies that stopped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CaughtUp {
    pub received: usize,
    pub applied: usize,
    pub cursor: i64,
    pub stopped: Vec<Stopped>,
}

/// Fetches every operation the service holds after this machine's cursor,
/// 500 at a time, applies each other machine's into its copy, and reports
/// the cursor (sync-service FR-016, FR-018): what the app's worker does from
/// the stream, for a machine to catch up on request. An operation this build
/// can't read stops its machine's copy, as one it can't apply does.
pub fn catch_up(
    files: &orcnotes_core::sync::settings::Files,
    timeouts: orcnotes_sync_client::Timeouts,
) -> Result<CaughtUp> {
    use orcnotes_core::{Error, ErrorCode};
    use orcnotes_sync_client::{Client, Failure, ServiceUrl};
    let data = files.dir();
    let connection = files.connection()?.ok_or_else(|| {
        Error::new(
            ErrorCode::Storage,
            "this machine isn't connected to a sync service",
        )
    })?;
    let token = files.token()?.ok_or_else(|| {
        Error::new(
            ErrorCode::Storage,
            "this machine has no token for its sync service",
        )
    })?;
    let url = ServiceUrl::parse(&connection.service.url)
        .map_err(|why| Error::new(ErrorCode::Storage, why))?;
    let client = Client::new(&url, timeouts);
    let failed = |failure: Failure| match failure {
        Failure::Refused { code, .. } if code == "MACHINE_REMOVED" => Error::new(
            ErrorCode::SyncMachineRemoved,
            "the sync service says this machine was removed",
        ),
        other => Error::new(ErrorCode::SyncServiceUnreachable, other.to_string()),
    };
    let mut caught = CaughtUp::default();
    loop {
        let after = cursor(data)?;
        let answer = client.catch_up(&token, after).map_err(failed)?;
        let count = answer.ops.len();
        caught.received += count;
        let mut ops = Vec::with_capacity(count);
        for raw in answer.ops {
            let seq = raw["seq"].as_i64().unwrap_or(after);
            match orcnotes_core::sync::operation::Envelope::from_json(&raw["envelope"].to_string())
            {
                Ok(envelope) => ops.push(Relayed {
                    seq,
                    received_at: raw["received_at"].as_str().unwrap_or_default().to_owned(),
                    envelope,
                }),
                Err(error) => {
                    let machine = raw["envelope"]["machine"].as_str().unwrap_or_default();
                    if is_machine_id(machine) && machine != connection.machine.id {
                        caught
                            .stopped
                            .push(stop(data, machine, seq, &error.message)?);
                    }
                }
            }
        }
        let last = ops.last().map(|op| op.seq);
        let applied = apply(data, &connection.machine.id, &ops)?;
        caught.applied += applied.applied;
        caught.stopped.extend(applied.stopped);
        if let Some(last) = last.filter(|last| *last > cursor(data).unwrap_or(0)) {
            // An unreadable last operation still moves the cursor past it.
            set_cursor(data, last)?;
        }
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

fn set_cursor(data: &Path, seq: i64) -> Result<()> {
    let mut store = Store::open(data)?;
    store.write(|tx| {
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![CURSOR, seq.to_string()],
        )?;
        Ok(())
    })
}

/// Stops the copy of `machine` at `seq`, for `why`.
fn stop(data: &Path, machine: &str, seq: i64, why: &str) -> Result<Stopped> {
    let stopped = Stopped {
        machine: machine.to_owned(),
        seq,
        why: why.to_owned(),
    };
    let dir = copy_dir(data, machine);
    std::fs::create_dir_all(&dir)?;
    let mut store = Store::open(&dir)?;
    let text = serde_json::to_string(&stopped)?;
    store.write_unscoped(|tx| {
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![STOPPED, text],
        )?;
        Ok(())
    })?;
    Ok(stopped)
}
