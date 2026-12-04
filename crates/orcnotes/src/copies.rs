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
    let mut store = Store::open(&dir)?;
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
            Operation::MachineSnapshot(body) => {
                let result = store.write_unscoped(|tx| {
                    orcnotes_core::sync::snapshot::mirror_machine(tx, &body.args)
                });
                (store, result)
            }
            // Replay replaces a workspace the copy received with a newer
            // snapshot of it in one transaction (issue #84, review B M1).
            _ => operations::replay(store, applying, &op.received_at),
        }
    });
    match result {
        Ok(()) => {
            // An operation that wrote nothing here, as one already so,
            // still moves the copy's cursor; a whole sent in parts lets its
            // parts go.
            store.write_unscoped(|tx| {
                advance(tx, COPY_CURSOR, op.seq)?;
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
    let stopped = Stopped {
        machine: envelope.machine.clone(),
        seq,
        why,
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

/// Lets every copy that stopped start again: removes it and moves this
/// machine's cursor back to the start, so the next catch-up rebuilds it,
/// as an update that reads what it stopped on can (review B L3 of PR #101).
/// The other copies skip what they already applied. Returns how many it
/// restarted.
pub fn restart_stopped(data: &Path) -> Result<usize> {
    let stopped = stopped(data)?;
    for copy in &stopped {
        if is_machine_id(&copy.machine) {
            std::fs::remove_dir_all(copy_dir(data, &copy.machine))?;
        }
    }
    if !stopped.is_empty() {
        let mut store = Store::open(data)?;
        store.write(|tx| {
            tx.execute(
                "DELETE FROM sync_state WHERE key IN (?1, ?2)",
                rusqlite::params![CURSOR, CURSOR_OP],
            )?;
            Ok(())
        })?;
    }
    Ok(stopped.len())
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
    let mut caught = CaughtUp {
        rebuilt: ensure_cursor_current(data, &client, &token).map_err(failed)?,
        ..CaughtUp::default()
    };
    loop {
        let after = cursor(data)?;
        let answer = client.catch_up(&token, after).map_err(failed)?;
        let count = answer.ops.len();
        let mut ops = Vec::with_capacity(count);
        for raw in answer.ops {
            let seq = raw["seq"].as_i64().unwrap_or(after);
            let machine = raw["envelope"]["machine"].as_str().unwrap_or_default();
            if machine != connection.machine.id {
                caught.received += 1;
            }
            match Envelope::from_json(&raw["envelope"].to_string()) {
                Ok(envelope) => ops.push(Relayed {
                    seq,
                    received_at: raw["received_at"].as_str().unwrap_or_default().to_owned(),
                    envelope,
                }),
                Err(error) => {
                    if is_machine_id(machine) && machine != connection.machine.id {
                        caught
                            .stopped
                            .push(stop(data, machine, seq, &error.message)?);
                    }
                    set_cursor(data, seq)?;
                }
            }
        }
        let applied = apply(data, &connection.machine.id, &ops)?;
        caught.applied += applied.applied;
        caught.stopped.extend(applied.stopped);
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

fn set_cursor(data: &Path, seq: i64) -> Result<()> {
    let mut store = Store::open(data)?;
    store.write(|tx| advance(tx, CURSOR, seq))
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
