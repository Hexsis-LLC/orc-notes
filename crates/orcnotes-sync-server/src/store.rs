//! The service's SQLite database: its identity, machines, connect tokens,
//! admin sessions, counts of wrong sign-ins, and events
//! ([ADR 0017](../../../docs/adr/0017-sync-service-stores-and-relays.md)).
//!
//! The database stores hashes of tokens and cookies, never the tokens.

use crate::clock;
use crate::secrets;
use rusqlite::{Connection, OptionalExtension, params};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use time::{Duration, OffsetDateTime};

/// The database's file name in the data folder.
pub const DB_FILE: &str = "orcnotes-sync.db";

/// How long a connect token works.
pub const CONNECT_TOKEN_LIFETIME: Duration = Duration::HOUR;
/// How many days of wrong sign-in counts the database keeps.
pub const WRONG_SIGN_IN_DAYS: i64 = 30;
/// The highest slot; slots run from 1 to this.
pub const MAX_SLOT: u8 = 9;

/// Schema version 1.
const SCHEMA_1: &str = r#"
CREATE TABLE service (
    id TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE TABLE machines (
    id INTEGER PRIMARY KEY,
    uid TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    slot INTEGER NOT NULL CHECK (slot BETWEEN 1 AND 9),
    token_hash TEXT UNIQUE,
    version TEXT,
    added_at TEXT NOT NULL,
    connected_at TEXT,
    last_seen_at TEXT,
    removed_at TEXT
);
CREATE UNIQUE INDEX machines_live_name ON machines (name COLLATE NOCASE) WHERE removed_at IS NULL;
CREATE UNIQUE INDEX machines_live_slot ON machines (slot) WHERE removed_at IS NULL;
CREATE TABLE connect_tokens (
    hash TEXT PRIMARY KEY,
    machine_id INTEGER NOT NULL REFERENCES machines (id),
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    used_at TEXT,
    replaced_at TEXT
);
CREATE TABLE admin_sessions (
    hash TEXT PRIMARY KEY,
    secret_fingerprint TEXT NOT NULL,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);
CREATE TABLE wrong_sign_ins (
    day TEXT PRIMARY KEY,
    count INTEGER NOT NULL
);
CREATE TABLE events (
    id INTEGER PRIMARY KEY,
    at TEXT NOT NULL,
    kind TEXT NOT NULL,
    machine_id INTEGER REFERENCES machines (id),
    address TEXT,
    detail TEXT
);
"#;

/// Schema version 2 (phase 3): the operations machines send, numbered by
/// `seq` in the order the service received them and stored as sent; each
/// machine's cursor, the last `seq` it applied; and each workspace's name,
/// for the web UI. Only [`Store::drop_replaced`] deletes an operation's row,
/// and nothing ties its envelope's text to its other columns, so an erasure
/// can replace the envelope in place under the same `seq`, `op`, and
/// `machine_seq`.
const SCHEMA_2: &str = r#"
CREATE TABLE operations (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    op TEXT NOT NULL UNIQUE,
    machine_id INTEGER NOT NULL REFERENCES machines (id),
    machine_seq INTEGER NOT NULL,
    workspace TEXT,
    kind TEXT NOT NULL,
    envelope TEXT NOT NULL,
    size INTEGER NOT NULL,
    received_at TEXT NOT NULL,
    UNIQUE (machine_id, machine_seq)
);
CREATE INDEX operations_workspace ON operations (workspace);
CREATE TABLE workspaces (
    gid TEXT PRIMARY KEY,
    name TEXT NOT NULL
);
ALTER TABLE machines ADD COLUMN cursor INTEGER NOT NULL DEFAULT 0;
ALTER TABLE machines ADD COLUMN cursor_at TEXT;
"#;

/// Schema version 3 (workspace-delete FR-012): the flag the service keeps
/// while the checkpoint after erasing a deleted workspace is owed, so the
/// erased pages leave the write-ahead log once no reader holds it.
const SCHEMA_3: &str = r#"
CREATE TABLE checkpoint_owed (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    since TEXT NOT NULL
);
"#;

/// Every migration, in order; migration `n` brings the schema to version `n`.
pub const MIGRATIONS: &[&str] = &[SCHEMA_1, SCHEMA_2, SCHEMA_3];

/// A failure reading or writing the database.
#[derive(Debug)]
pub struct StoreError(pub String);

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        StoreError(format!("the database failed: {error}"))
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// What [`Store::drop_replaced`] did.
#[derive(Debug)]
pub struct Dropped {
    /// How many operations that held a change it dropped.
    pub operations: usize,
    /// Why the database couldn't be written afresh after, if it couldn't, so
    /// dropped text may still be readable in its files until the next ask or
    /// start does it.
    pub left_readable: Option<StoreError>,
}

/// A machine the owner added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    pub id: i64,
    pub uid: String,
    pub name: String,
    pub slot: u8,
    pub version: Option<String>,
    pub added_at: String,
    pub connected_at: Option<String>,
    pub last_seen_at: Option<String>,
    pub removed_at: Option<String>,
    /// The last operation's `seq` the machine said it applied.
    pub cursor: i64,
}

/// An operation as the service stores it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredOp {
    pub seq: i64,
    pub received_at: String,
    /// The envelope's JSON, as the machine sent it.
    pub envelope: String,
}

/// A workspace the operations name, by name, with how many there are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceCount {
    pub name: String,
    pub operations: i64,
}

/// A signed-in browser.
#[derive(Debug, Clone)]
pub struct AdminSession {
    pub secret_fingerprint: String,
    pub expires_at: String,
}

/// Why a machine couldn't be added.
#[derive(Debug, PartialEq, Eq)]
pub enum AddMachineError {
    NameTaken,
    NoFreeSlot,
}

/// The service's database.
pub struct Store {
    conn: Mutex<Connection>,
    path: PathBuf,
}

impl Store {
    /// Opens or creates the database in `data_dir`, bringing it to the current
    /// schema.
    pub fn open(data_dir: &Path, now: OffsetDateTime) -> Result<Store> {
        Store::open_with(data_dir, now, MIGRATIONS)
    }

    /// [`Store::open`] with a given list of migrations, so tests can migrate
    /// an older database.
    #[doc(hidden)]
    pub fn open_with(data_dir: &Path, now: OffsetDateTime, migrations: &[&str]) -> Result<Store> {
        let path = data_dir.join(DB_FILE);
        let conn = Connection::open(&path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        migrate(&conn, &path, now, migrations)?;
        let has_service: bool =
            conn.query_row("SELECT EXISTS (SELECT 1 FROM service)", [], |row| {
                row.get(0)
            })?;
        if !has_service {
            conn.execute(
                "INSERT INTO service (id, created_at) VALUES (?1, ?2)",
                params![uuid::Uuid::now_v7().to_string(), clock::format(now)],
            )?;
        }
        // A drop whose rewrite failed, or that the service stopped after,
        // finishes now. One that fails again never stops the service from
        // starting: it stays owed ([`Store::rewrite_owed`]).
        let _ = finish_owed_rewrite(&conn, now);
        // An erase whose checkpoint a reader held off finishes now.
        finish_owed_checkpoint(&conn)?;
        Ok(Store {
            conn: Mutex::new(conn),
            path,
        })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().expect("the database lock")
    }

    /// The database file's path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the database answers.
    pub fn healthy(&self) -> bool {
        self.conn()
            .query_row("SELECT 1", [], |row| row.get::<_, i64>(0))
            .is_ok()
    }

    /// The service's own global ID.
    pub fn service_id(&self) -> Result<String> {
        Ok(self
            .conn()
            .query_row("SELECT id FROM service", [], |row| row.get(0))?)
    }

    /// Copies the live database into `target` with `VACUUM INTO`.
    pub fn backup_into(&self, target: &Path) -> Result<()> {
        let target = target
            .to_str()
            .ok_or_else(|| StoreError("the backup path isn't valid UTF-8".into()))?;
        self.conn().execute("VACUUM INTO ?1", params![target])?;
        Ok(())
    }

    // Machines -------------------------------------------------------------

    /// Adds a machine with the lowest free slot, and returns it with its first
    /// connect token.
    pub fn add_machine(
        &self,
        name: &str,
        now: OffsetDateTime,
    ) -> Result<std::result::Result<(Machine, String), AddMachineError>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let taken: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM machines WHERE removed_at IS NULL AND name = ?1 COLLATE NOCASE)",
            params![name],
            |row| row.get(0),
        )?;
        if taken {
            return Ok(Err(AddMachineError::NameTaken));
        }
        let used: Vec<u8> = {
            let mut stmt = tx.prepare("SELECT slot FROM machines WHERE removed_at IS NULL")?;
            stmt.query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        let Some(slot) = (1..=MAX_SLOT).find(|slot| !used.contains(slot)) else {
            return Ok(Err(AddMachineError::NoFreeSlot));
        };
        let uid = uuid::Uuid::now_v7().to_string();
        let at = clock::format(now);
        tx.execute(
            "INSERT INTO machines (uid, name, slot, added_at) VALUES (?1, ?2, ?3, ?4)",
            params![uid, name, slot, at],
        )?;
        let id = tx.last_insert_rowid();
        let token = insert_connect_token(&tx, id, now)?;
        insert_event(&tx, &at, "machine_added", Some(id), None, None)?;
        tx.commit()?;
        drop(conn);
        let machine = self.machine_by_id(id)?.expect("the machine just added");
        Ok(Ok((machine, token)))
    }

    /// Issues a new connect token for a live machine, replacing any unused one.
    pub fn issue_connect_token(
        &self,
        uid: &str,
        now: OffsetDateTime,
    ) -> Result<Option<(Machine, String)>> {
        let Some(machine) = self.live_machine(uid)? else {
            return Ok(None);
        };
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let at = clock::format(now);
        tx.execute(
            "UPDATE connect_tokens SET replaced_at = ?2 WHERE machine_id = ?1 AND used_at IS NULL AND replaced_at IS NULL",
            params![machine.id, at],
        )?;
        let token = insert_connect_token(&tx, machine.id, now)?;
        insert_event(
            &tx,
            &at,
            "connect_token_issued",
            Some(machine.id),
            None,
            None,
        )?;
        tx.commit()?;
        Ok(Some((machine, token)))
    }

    /// Removes a live machine: its token stops working and its slot is free.
    pub fn remove_machine(&self, uid: &str, now: OffsetDateTime) -> Result<Option<Machine>> {
        let Some(machine) = self.live_machine(uid)? else {
            return Ok(None);
        };
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let at = clock::format(now);
        tx.execute(
            "UPDATE machines SET removed_at = ?2 WHERE id = ?1",
            params![machine.id, at],
        )?;
        tx.execute(
            "UPDATE connect_tokens SET replaced_at = ?2 WHERE machine_id = ?1 AND used_at IS NULL AND replaced_at IS NULL",
            params![machine.id, at],
        )?;
        insert_event(&tx, &at, "machine_removed", Some(machine.id), None, None)?;
        tx.commit()?;
        drop(conn);
        self.machine_by_id(machine.id)
    }

    /// Swaps a connect token, by its hash, for a new machine token. `None`
    /// when the token is unknown, used, replaced, expired, or its machine was
    /// removed.
    pub fn connect(
        &self,
        connect_hash: &str,
        version: Option<&str>,
        address: &str,
        now: OffsetDateTime,
    ) -> Result<Option<(Machine, String)>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let at = clock::format(now);
        let row: Option<(i64, String)> = tx
            .query_row(
                "SELECT t.machine_id, t.expires_at FROM connect_tokens t JOIN machines m ON m.id = t.machine_id
                 WHERE t.hash = ?1 AND t.used_at IS NULL AND t.replaced_at IS NULL AND m.removed_at IS NULL",
                params![connect_hash],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((machine_id, expires_at)) = row else {
            return Ok(None);
        };
        if expires_at <= at {
            return Ok(None);
        }
        let token = secrets::machine_token();
        tx.execute(
            "UPDATE connect_tokens SET used_at = ?2 WHERE hash = ?1",
            params![connect_hash, at],
        )?;
        tx.execute(
            "UPDATE machines SET token_hash = ?2, connected_at = ?3, last_seen_at = ?3, version = COALESCE(?4, version) WHERE id = ?1",
            params![machine_id, secrets::hash(&token), at, version],
        )?;
        insert_event(&tx, &at, "connected", Some(machine_id), Some(address), None)?;
        tx.commit()?;
        drop(conn);
        let machine = self
            .machine_by_id(machine_id)?
            .expect("the machine just connected");
        Ok(Some((machine, token)))
    }

    /// The machine a machine token's hash belongs to, removed or not.
    pub fn machine_by_token(&self, token_hash: &str) -> Result<Option<Machine>> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {MACHINE_COLUMNS} FROM machines WHERE token_hash = ?1"),
                params![token_hash],
                machine_row,
            )
            .optional()?)
    }

    /// Records a machine's request: its last-seen time, and its version when
    /// it sent one.
    pub fn touch(&self, machine_id: i64, version: Option<&str>, now: OffsetDateTime) -> Result<()> {
        self.conn().execute(
            "UPDATE machines SET last_seen_at = ?2, version = COALESCE(?3, version) WHERE id = ?1",
            params![machine_id, clock::format(now), version],
        )?;
        Ok(())
    }

    /// Every live machine, by slot.
    pub fn machines(&self) -> Result<Vec<Machine>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {MACHINE_COLUMNS} FROM machines WHERE removed_at IS NULL ORDER BY slot"
        ))?;
        let rows = stmt
            .query_map([], machine_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// A live machine by its global ID.
    pub fn live_machine(&self, uid: &str) -> Result<Option<Machine>> {
        Ok(self
            .conn()
            .query_row(
                &format!(
                    "SELECT {MACHINE_COLUMNS} FROM machines WHERE uid = ?1 AND removed_at IS NULL"
                ),
                params![uid],
                machine_row,
            )
            .optional()?)
    }

    fn machine_by_id(&self, id: i64) -> Result<Option<Machine>> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {MACHINE_COLUMNS} FROM machines WHERE id = ?1"),
                params![id],
                machine_row,
            )
            .optional()?)
    }

    // Operations -------------------------------------------------------------

    /// Stores a send of the machine `machine`'s operations, oldest first, in
    /// one transaction: each takes the next `seq`, and a repeat of one it
    /// already has gets that one's `seq` again. Each must follow the machine's
    /// last `machine_seq`; a refused send stores none of it. Returns each
    /// operation's `seq`, and whether any was new.
    pub fn store_ops(
        &self,
        machine: &Machine,
        ops: &[crate::ops::Incoming],
        now: OffsetDateTime,
    ) -> Result<std::result::Result<(Vec<i64>, bool), crate::ops::Refusal>> {
        let mut conn = self.conn();
        // Erasing a deleted workspace overwrites what it frees (FR-012).
        let deleting = ops.iter().any(|op| op.kind == "workspace.delete");
        if deleting {
            conn.pragma_update(None, "secure_delete", true)?;
        }
        let stored = store_ops_in(&mut conn, machine, ops, now);
        if deleting {
            conn.pragma_update(None, "secure_delete", false)?;
        }
        // A checkpoint an erase owes is retried after every send (ADR 0017).
        finish_owed_checkpoint(&conn)?;
        stored
    }

    /// Drops the operations of the machine `machine` that the full copies it
    /// names in `asked` replace, in one transaction (prune-old-work FR-001,
    /// FR-002). An ask is refused, and drops nothing, when it names anything
    /// but whole copies this machine sent ([`holds_copy`]), or leaves out one
    /// that something it drops needs ([`needs_share`], [`needs_copy`]).
    ///
    /// Once the drop has committed, the database is written afresh
    /// ([`finish_owed_rewrite`]). The drop stands even if that fails, and the
    /// next ask, even one that drops nothing, tries it again.
    pub fn drop_replaced(
        &self,
        machine: &Machine,
        asked: &crate::ops::Replaced,
        now: OffsetDateTime,
    ) -> Result<std::result::Result<Dropped, crate::ops::Refusal>> {
        let mut conn = self.conn();
        conn.pragma_update(None, "secure_delete", true)?;
        let dropped = drop_replaced_in(&mut conn, machine, asked, now);
        conn.pragma_update(None, "secure_delete", false)?;
        let operations = match dropped? {
            Ok(operations) => operations,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let rewritten = finish_owed_rewrite(&conn, now);
        let left_readable = rewritten.and(finish_owed_checkpoint(&conn)).err();
        Ok(Ok(Dropped {
            operations,
            left_readable,
        }))
    }

    /// Whether the database still has to be written afresh after a drop.
    pub fn rewrite_owed(&self) -> Result<bool> {
        rewrite_owed(&self.conn())
    }

    /// The detail of the latest event of the kind `kind`, for tests.
    #[doc(hidden)]
    pub fn event_detail_for_tests(&self, kind: &str) -> Result<Option<String>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT detail FROM events WHERE kind = ?1 ORDER BY id DESC LIMIT 1",
                [kind],
                |row| row.get(0),
            )
            .optional()?
            .flatten())
    }
}

/// [`Store::store_ops`]'s transaction.
fn store_ops_in(
    conn: &mut Connection,
    machine: &Machine,
    ops: &[crate::ops::Incoming],
    now: OffsetDateTime,
) -> Result<std::result::Result<(Vec<i64>, bool), crate::ops::Refusal>> {
    {
        use crate::ops::Refusal;
        let tx = conn.transaction()?;
        let mut last: i64 = tx.query_row(
            "SELECT IFNULL(MAX(machine_seq), 0) FROM operations WHERE machine_id = ?1",
            params![machine.id],
            |row| row.get(0),
        )?;
        let received_at = clock::format(now);
        let mut seqs = Vec::with_capacity(ops.len());
        let mut stored_any = false;
        for op in ops {
            let same_op: Option<(i64, i64, i64, Option<String>)> = tx
                .query_row(
                    "SELECT seq, machine_id, machine_seq, workspace FROM operations WHERE op = ?1",
                    params![op.op],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()?;
            // An operation marked scrubbed past the limit, which `ops::read`
            // lets through from its own machine within the lone allowance,
            // is taken only as a repeat of the one this service stores (same
            // op ID, machine, and `machine_seq`, and the same or no
            // workspace) or at the next `machine_seq` the service expects
            // from that machine: a delete never renumbers a row, so a row
            // its marker took past the limit goes whole (workspace-delete
            // revision 13). No other operation but a lone delete passes the
            // limit.
            let oversized = op.envelope.len() > crate::ops::MAX_OP_BYTES
                && !crate::ops::lone_delete(&op.envelope);
            let too_large = || {
                Refusal::conflict(
                    "OP_TOO_LARGE",
                    format!(
                        "The operation {} is {} bytes, over the {} an operation may be unless it repeats one this service stores; nothing in this send was stored.",
                        op.op,
                        op.envelope.len(),
                        crate::ops::MAX_OP_BYTES
                    ),
                )
            };
            if let Some((seq, machine_id, machine_seq, workspace)) = same_op {
                let same_workspace = workspace.is_none() || workspace == op.workspace;
                if oversized
                    && machine_id == machine.id
                    && machine_seq == op.machine_seq
                    && !same_workspace
                {
                    return Ok(Err(too_large()));
                }
                if machine_id == machine.id && machine_seq == op.machine_seq {
                    seqs.push(seq);
                    continue;
                }
                return Ok(Err(Refusal::conflict(
                    "OP_CONFLICT",
                    format!(
                        "The operation {} was already received with another machine_seq or from another machine; nothing in this send was stored.",
                        op.op
                    ),
                )));
            }
            if oversized && op.machine_seq != last + 1 {
                return Ok(Err(too_large()));
            }
            // Stored new, it must be the scrubbed form of a row of a
            // workspace this machine first sent: only its own delete marks
            // rows with it.
            if oversized {
                let marked = serde_json::from_str::<serde_json::Value>(&op.envelope)
                    .ok()
                    .and_then(|value| {
                        value["body"]["scrubbed"]["workspace"]
                            .as_str()
                            .map(str::to_owned)
                    });
                let owner = match marked {
                    Some(gid) => first_sender(&tx, &gid)?,
                    None => None,
                };
                if owner != Some(machine.id) {
                    return Ok(Err(too_large()));
                }
            }
            if op.machine_seq <= last {
                return Ok(Err(Refusal::conflict(
                    "SEQ_CONFLICT",
                    format!(
                        "This machine already sent another operation as machine_seq {}; nothing in this send was stored.",
                        op.machine_seq
                    ),
                )));
            }
            if op.machine_seq != last + 1 {
                return Ok(Err(Refusal::conflict(
                    "SEQ_GAP",
                    format!(
                        "The operation {} is machine_seq {}, but the service expects {} next from this machine; send the operations in between first. Nothing in this send was stored.",
                        op.op,
                        op.machine_seq,
                        last + 1
                    ),
                )
                .with_details(serde_json::json!({ "expected": last + 1 }))));
            }
            // A workspace belongs to the machine that first sent its
            // operations: only it renames or deletes the workspace, and only
            // its operations name it here, from every source of a name
            // (workspace-rename FR-013, workspace-delete FR-012). An
            // operation that arrives for a workspace already deleted is
            // stored erased.
            let owner: Option<i64> = match &op.workspace {
                Some(gid) => first_sender(&tx, gid)?,
                None => None,
            };
            let owns = owner.is_none_or(|owner| owner == machine.id);
            if op.kind == "workspace.rename" && !owns {
                return Ok(Err(Refusal::forbidden(
                    "WORKSPACE_ON_OTHER_MACHINE",
                    format!(
                        "The operation {} renames a workspace another machine first sent; only that machine renames it. Nothing in this send was stored.",
                        op.op
                    ),
                )));
            }
            let mut kind = op.kind.clone();
            let mut envelope = op.envelope.clone();
            if let Some(gid) = &op.workspace {
                if op.kind == "workspace.delete" {
                    let Some(owner) = owner else {
                        return Ok(Err(Refusal::conflict(
                            "WORKSPACE_UNKNOWN",
                            format!(
                                "The operation {} deletes the workspace {gid}, which no operation this service stores names; nothing in this send was stored.",
                                op.op
                            ),
                        )
                        .with_details(serde_json::json!({ "workspace": gid }))));
                    };
                    if owner != machine.id {
                        return Ok(Err(Refusal::conflict(
                            "WORKSPACE_ON_OTHER_MACHINE",
                            format!(
                                "The operation {} deletes the workspace {gid}, which another machine first sent; only that machine deletes it, so nothing in this send was stored.",
                                op.op
                            ),
                        )
                        .with_details(serde_json::json!({ "workspace": gid }))));
                    }
                } else if deleted(&tx, gid)? {
                    let value: serde_json::Value = serde_json::from_str(&op.envelope)
                        .map_err(|error| StoreError(error.to_string()))?;
                    envelope = orcnotes_core::sync::delete::erased(&value).to_string();
                    kind = "operation.erased".to_owned();
                }
            }
            tx.execute(
                "INSERT INTO operations (op, machine_id, machine_seq, workspace, kind, envelope, size, received_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    op.op,
                    machine.id,
                    op.machine_seq,
                    op.workspace,
                    kind,
                    envelope,
                    envelope.len() as i64,
                    received_at
                ],
            )?;
            seqs.push(tx.last_insert_rowid());
            stored_any = true;
            last = op.machine_seq;
            if op.kind == "workspace.delete"
                && let Some(gid) = &op.workspace
            {
                let value: serde_json::Value = serde_json::from_str(&op.envelope)
                    .map_err(|error| StoreError(error.to_string()))?;
                let parts = value["body"]["parts"].as_i64().unwrap_or(1);
                if value["body"]["part"].as_i64().unwrap_or(1) >= parts
                    && let Some(refusal) =
                        erase_workspace(&tx, machine, gid, op.machine_seq, parts, &received_at)?
                {
                    return Ok(Err(refusal));
                }
                continue;
            }
            if kind == "operation.erased" {
                continue;
            }
            if let (true, Some(gid), Some(name)) = (owns, &op.workspace, &op.workspace_name) {
                tx.execute(
                    "INSERT INTO workspaces (gid, name) VALUES (?1, ?2)
                     ON CONFLICT(gid) DO UPDATE SET name = excluded.name",
                    params![gid, name],
                )?;
            }
        }
        tx.commit()?;
        Ok(Ok((seqs, stored_any)))
    }
}

/// [`Store::drop_replaced`]'s transaction.
fn drop_replaced_in(
    conn: &mut Connection,
    machine: &Machine,
    asked: &crate::ops::Replaced,
    now: OffsetDateTime,
) -> Result<std::result::Result<usize, crate::ops::Refusal>> {
    let tx = conn.transaction()?;
    let copies: Vec<(Option<&str>, crate::ops::CopyRange)> = asked
        .copies
        .iter()
        .map(|copy| (Some(copy.workspace.as_str()), copy.range))
        .chain(asked.machine.map(|range| (None, range)))
        .collect();
    // Every copy is checked before anything is dropped.
    for (workspace, range) in &copies {
        if !holds_copy(&tx, machine, *workspace, *range)? {
            let named = workspace.map_or("its machine share".to_owned(), |gid| {
                format!("the workspace {gid}'s full copy")
            });
            return Ok(Err(crate::ops::Refusal::conflict(
                "REPLACED_MISMATCH",
                format!(
                    "This service doesn't hold {named} as this machine's operations {} to {}; nothing was dropped.",
                    range.first, range.last
                ),
            )
            .with_details(serde_json::json!({
                "workspace": workspace,
                "first": range.first,
                "last": range.last,
            }))));
        }
    }
    for copy in &asked.copies {
        if let Some(refusal) = needs_share(&tx, machine, copy, asked.machine)? {
            return Ok(Err(refusal));
        }
        if let Some(refusal) = needs_copy(&tx, machine, copy, &asked.copies)? {
            return Ok(Err(refusal));
        }
    }
    let mut dropped = 0;
    for (workspace, range) in &copies {
        dropped += drop_before(&tx, machine, *workspace, range.first)?;
    }
    if dropped > 0 {
        let at = clock::format(now);
        let detail = serde_json::json!({ "dropped": dropped }).to_string();
        insert_event(&tx, &at, DROPPED, Some(machine.id), None, Some(&detail))?;
        owe_checkpoint(&tx, &at)?;
    }
    tx.commit()?;
    Ok(Ok(dropped))
}

/// Whether the machine's operations at `range` are one full copy of
/// `workspace`, or one machine share without one: all there, all with that
/// label, and either the copy itself or every one of its parts, in order,
/// and nothing else. The copy that parts make up must name the workspace and
/// the machine itself, since a machine applies what it says, not the label.
fn holds_copy(
    tx: &rusqlite::Transaction<'_>,
    machine: &Machine,
    workspace: Option<&str>,
    range: crate::ops::CopyRange,
) -> Result<bool> {
    let whole = match workspace {
        Some(_) => "workspace.snapshot",
        None => "machine.snapshot",
    };
    let (held, wholes): (i64, i64) = tx.query_row(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE kind = ?5) FROM operations
          WHERE machine_id = ?1 AND machine_seq BETWEEN ?2 AND ?3
            AND workspace IS ?4 AND kind IN (?5, 'operation.part')",
        params![machine.id, range.first, range.last, workspace, whole],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let asked = range
        .last
        .checked_sub(range.first)
        .and_then(|span| span.checked_add(1));
    if held == 0 || asked != Some(held) {
        return Ok(false);
    }
    if wholes > 0 {
        return Ok(held == 1);
    }
    let mut stmt = tx.prepare(
        "SELECT envelope FROM operations
          WHERE machine_id = ?1 AND machine_seq BETWEEN ?2 AND ?3 ORDER BY machine_seq",
    )?;
    let mut rows = stmt.query(params![machine.id, range.first, range.last])?;
    let mut copy = crate::ops::Joining::default();
    while let Some(row) = rows.next()? {
        if !copy.take(row.get_ref(0)?.as_str().unwrap_or_default()) {
            return Ok(false);
        }
    }
    Ok(copy.whole()
        == Some(crate::ops::Whole {
            kind: whole.to_owned(),
            workspace: workspace.map(str::to_owned),
            machine: machine.uid.clone(),
        }))
}

/// The refusal of an ask whose `copy` replaces a change that may have done
/// something only the machine's share carries ([`crate::ops::NEEDS_SHARE`]),
/// when `share`, the one the ask names, isn't later than it. A large one went
/// in parts, which name no workspace's name as a copy's do.
fn needs_share(
    tx: &rusqlite::Transaction<'_>,
    machine: &Machine,
    copy: &crate::ops::WorkspaceCopy,
    share: Option<crate::ops::CopyRange>,
) -> Result<Option<crate::ops::Refusal>> {
    let last: Option<i64> = tx.query_row(
        &format!(
            "SELECT MAX(machine_seq) FROM operations
              WHERE machine_id = ?1 AND workspace = ?2 AND machine_seq < ?3
                AND (kind IN ('{}')
                     OR (kind = 'operation.part'
                         AND json_extract(envelope, '$.body.workspace_name') IS NULL))",
            crate::ops::NEEDS_SHARE.join("', '")
        ),
        params![machine.id, copy.workspace, copy.range.first],
        |row| row.get(0),
    )?;
    let Some(last) = last.filter(|last| share.is_none_or(|share| share.first < *last)) else {
        return Ok(None);
    };
    Ok(Some(
        crate::ops::Refusal::conflict(
            "REPLACED_NEEDS_SHARE",
            format!(
                "This machine's operation {last} of the workspace {} may have added an instruction that only a machine share carries; name a machine share sent after it too. Nothing was dropped.",
                copy.workspace
            ),
        )
        .with_details(serde_json::json!({
            "workspace": copy.workspace,
            "machine_seq": last,
        })),
    ))
}

/// The refusal of an ask that would leave a workspace's `workspace.create`
/// standing without the workspace it was made from as it was then: one made
/// with `init --from` the one `copy` is of, before the copy, that `copies`
/// names no newer copy of. A machine that hasn't read it yet makes the
/// workspace from the other, which it would only receive later.
fn needs_copy(
    tx: &rusqlite::Transaction<'_>,
    machine: &Machine,
    copy: &crate::ops::WorkspaceCopy,
    copies: &[crate::ops::WorkspaceCopy],
) -> Result<Option<crate::ops::Refusal>> {
    let mut stmt = tx.prepare(
        "SELECT workspace, machine_seq FROM operations
          WHERE machine_id = ?1 AND kind = 'workspace.create' AND machine_seq < ?3
            AND json_extract(envelope, '$.body.source.copy_from.gid') = ?2
          ORDER BY machine_seq",
    )?;
    let made: Vec<(String, i64)> = stmt
        .query_map(
            params![machine.id, copy.workspace, copy.range.first],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?
        .collect::<rusqlite::Result<_>>()?;
    let left = made.into_iter().find(|(gid, made_at)| {
        !copies
            .iter()
            .any(|copy| copy.workspace == *gid && copy.range.first > *made_at)
    });
    Ok(left.map(|(gid, made_at)| {
        crate::ops::Refusal::conflict(
            "REPLACED_NEEDS_COPY",
            format!(
                "The workspace {gid} was made from the workspace {}, by this machine's operation {made_at}; name a full copy of it sent after that too. Nothing was dropped.",
                copy.workspace
            ),
        )
        .with_details(serde_json::json!({
            "workspace": gid,
            "made_from": copy.workspace,
            "machine_seq": made_at,
        }))
    }))
}

/// Drops the machine's operations labelled `workspace` before its
/// `machine_seq` `first`, and returns how many held a change. One of a kind
/// no copy replaces stays ([`crate::ops::ALWAYS_KEPT`]), and an erased
/// operation takes the place of one that a listed machine's cursor is at,
/// which that machine checks by its ID, and of the workspace's first, when
/// dropping it would give the workspace to another machine
/// ([`first_sender`]).
fn drop_before(
    tx: &rusqlite::Transaction<'_>,
    machine: &Machine,
    workspace: Option<&str>,
    first: i64,
) -> Result<usize> {
    let replaced = format!(
        "machine_id = ?1 AND workspace IS ?2 AND machine_seq < ?3 AND kind NOT IN ('{}')",
        crate::ops::ALWAYS_KEPT.join("', '")
    );
    let owned = match workspace {
        Some(gid) => tx
            .query_row(
                "SELECT seq, machine_id FROM operations WHERE workspace = ?1 ORDER BY seq LIMIT 1",
                [gid],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()?
            .filter(|(_, sender)| *sender == machine.id)
            .map(|(seq, _)| seq),
        None => None,
    };
    let places: Vec<(i64, String, String)> = tx
        .prepare(&format!(
            "SELECT seq, kind, envelope FROM operations
              WHERE {replaced}
                AND (seq IN (SELECT cursor FROM machines WHERE removed_at IS NULL)
                     OR (seq = ?4 AND EXISTS (
                         SELECT 1 FROM operations other
                          WHERE other.workspace = ?2 AND other.machine_id <> ?1)))"
        ))?
        .query_map(params![machine.id, workspace, first, owned], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let dropped: i64 = tx.query_row(
        &format!("SELECT COUNT(*) FROM operations WHERE {replaced} AND kind <> 'operation.erased'"),
        params![machine.id, workspace, first],
        |row| row.get(0),
    )?;
    for (seq, kind, text) in &places {
        if kind != "operation.erased" {
            erase_stored(tx, *seq, text)?;
        }
    }
    let kept: Vec<String> = places.iter().map(|(seq, _, _)| seq.to_string()).collect();
    tx.execute(
        &format!(
            "DELETE FROM operations WHERE {replaced} AND seq NOT IN ({})",
            kept.join(", ")
        ),
        params![machine.id, workspace, first],
    )?;
    Ok(usize::try_from(dropped).unwrap_or_default())
}

/// The machine whose stored operation of the workspace `gid` came first.
fn first_sender(tx: &rusqlite::Transaction<'_>, gid: &str) -> Result<Option<i64>> {
    Ok(tx
        .query_row(
            "SELECT machine_id FROM operations WHERE workspace = ?1 ORDER BY seq LIMIT 1",
            [gid],
            |row| row.get(0),
        )
        .optional()?)
}

/// Whether the service holds a delete of the workspace `gid`: its tombstone.
fn deleted(tx: &rusqlite::Transaction<'_>, gid: &str) -> Result<bool> {
    Ok(tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM operations WHERE workspace = ?1 AND kind = 'workspace.delete')",
        [gid],
        |row| row.get(0),
    )?)
}

/// Erases the deleted workspace `gid` (FR-012), in the transaction that
/// stored the last part of its `workspace.delete`, numbered `last` of
/// `parts` from `machine`. It reads only envelope fields: each scrubbed
/// operation replaces its stored copy by op ID when it is `machine`'s own
/// and names no workspace or this one; each listed leftover part that is
/// `machine`'s own is erased; then every other operation of the workspace
/// is, keeping its `seq`, `received_at`, `op`, `machine`, and
/// `machine_seq`. The delete stays as the workspace's tombstone, the
/// workspace's name goes, and a checkpoint is owed.
pub(crate) fn erase_workspace(
    tx: &rusqlite::Transaction<'_>,
    machine: &Machine,
    gid: &str,
    last: i64,
    parts: i64,
    at: &str,
) -> Result<Option<crate::ops::Refusal>> {
    let malformed = |error: serde_json::Error| StoreError(error.to_string());
    let deletes: Vec<String> = tx
        .prepare(
            "SELECT envelope FROM operations
              WHERE machine_id = ?1 AND workspace = ?2 AND kind = 'workspace.delete'
                AND machine_seq BETWEEN ?3 AND ?4
              ORDER BY machine_seq",
        )?
        .query_map(params![machine.id, gid, last - parts + 1, last], |row| {
            row.get(0)
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut scrubbed = Vec::new();
    let mut leftovers = Vec::new();
    for text in deletes {
        let value: serde_json::Value = serde_json::from_str(&text).map_err(malformed)?;
        let body = &value["body"];
        scrubbed.extend(
            body["scrubbed_operations"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
        );
        leftovers.extend(
            body["erased"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|op| op.as_str().map(str::to_owned)),
        );
    }
    for envelope in scrubbed {
        let op = envelope["op"].as_str().unwrap_or_default().to_owned();
        let refused = |why: &str| {
            Some(crate::ops::Refusal::conflict(
                "SCRUBBED_REFUSED",
                format!(
                    "The delete of the workspace {gid} carries the operation {op} in scrubbed form, but {why}; nothing in this send was stored."
                ),
            ))
        };
        let text = envelope.to_string();
        if envelope["machine"].as_str() != Some(machine.uid.as_str()) {
            return Ok(refused("it names another machine"));
        }
        if envelope["kind"] == "workspace.delete" {
            return Ok(refused("it is itself a delete"));
        }
        if text.len() > orcnotes_core::sync::delete::LONE_DELETE_OVER {
            return Ok(refused("it is too large"));
        }
        if !envelope["workspace"].is_null() && envelope["workspace"].as_str() != Some(gid) {
            return Ok(refused("it names another workspace"));
        }
        let stored: Option<(i64, i64, Option<String>)> = tx
            .query_row(
                "SELECT seq, machine_seq, workspace FROM operations WHERE op = ?1 AND machine_id = ?2",
                params![op, machine.id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((seq, machine_seq, workspace)) = stored else {
            continue;
        };
        if workspace.as_deref().is_some_and(|stored| stored != gid) {
            return Ok(refused("the stored operation is of another workspace"));
        }
        if envelope["machine_seq"].as_i64() != Some(machine_seq) {
            return Ok(refused("its machine_seq isn't the stored operation's"));
        }
        tx.execute(
            "UPDATE operations SET kind = ?2, workspace = ?3, envelope = ?4, size = ?5 WHERE seq = ?1",
            params![
                seq,
                envelope["kind"].as_str().unwrap_or_default(),
                envelope["workspace"].as_str(),
                text,
                text.len() as i64
            ],
        )?;
    }
    let mut erased = 0;
    for op in leftovers {
        let stored: Option<(i64, String)> = tx
            .query_row(
                "SELECT seq, envelope FROM operations
                  WHERE op = ?1 AND machine_id = ?2 AND kind = 'operation.part'",
                params![op, machine.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if let Some((seq, text)) = stored {
            erase_stored(tx, seq, &text)?;
            erased += 1;
        }
    }
    let workspace_ops: Vec<(i64, String)> = tx
        .prepare(
            "SELECT seq, envelope FROM operations
              WHERE workspace = ?1 AND kind NOT IN ('workspace.delete', 'operation.erased')",
        )?
        .query_map([gid], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (seq, text) in &workspace_ops {
        erase_stored(tx, *seq, text)?;
    }
    tx.execute("DELETE FROM workspaces WHERE gid = ?1", [gid])?;
    erased += workspace_ops.len();
    let detail = serde_json::json!({"workspace": gid, "erased": erased}).to_string();
    insert_event(
        tx,
        at,
        "workspace_erased",
        Some(machine.id),
        None,
        Some(&detail),
    )?;
    owe_checkpoint(tx, at)?;
    Ok(None)
}

/// Marks that the write-ahead log still holds what a transaction erased
/// ([`finish_owed_checkpoint`]).
fn owe_checkpoint(tx: &Connection, at: &str) -> Result<()> {
    tx.execute(
        "INSERT INTO checkpoint_owed (id, since) VALUES (1, ?1)
         ON CONFLICT(id) DO NOTHING",
        [at],
    )?;
    Ok(())
}

/// The event a drop records in its own transaction, and the one that says
/// the database was written afresh since.
const DROPPED: &str = "replaced_dropped";
const REWRITTEN: &str = "replaced_rewritten";

/// Whether a drop is later than the last time the database was written
/// afresh.
fn rewrite_owed(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT IFNULL(MAX(id) FILTER (WHERE kind = ?1), 0)
              > IFNULL(MAX(id) FILTER (WHERE kind = ?2), 0) FROM events",
        [DROPPED, REWRITTEN],
        |row| row.get(0),
    )?)
}

/// Writes the database afresh when a drop owes it (NFR-002): deleting a row
/// overwrites it where it is, but SQLite leaves what a page held when it
/// moves rows to another, so a dropped operation's text could stay readable
/// in the file. The new file reaches it with the checkpoint this leaves owed
/// ([`finish_owed_checkpoint`]).
fn finish_owed_rewrite(conn: &Connection, now: OffsetDateTime) -> Result<()> {
    if !rewrite_owed(conn)? {
        return Ok(());
    }
    let at = clock::format(now);
    owe_checkpoint(conn, &at)?;
    conn.execute_batch("VACUUM")?;
    insert_event(conn, &at, REWRITTEN, None, None, None)
}

/// Turns the stored operation `seq`, whose envelope is `text`, into its
/// erased operation.
fn erase_stored(tx: &rusqlite::Transaction<'_>, seq: i64, text: &str) -> Result<()> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|error| StoreError(error.to_string()))?;
    let erased = orcnotes_core::sync::delete::erased(&value).to_string();
    tx.execute(
        "UPDATE operations SET kind = 'operation.erased', envelope = ?2, size = ?3 WHERE seq = ?1",
        params![seq, erased, erased.len() as i64],
    )?;
    Ok(())
}

/// Runs the TRUNCATE checkpoint an erase owes, once no reader holds the
/// log, and clears the flag when it succeeds (FR-012). Called after every
/// send, after every drop of replaced operations, and when the service opens
/// its database.
fn finish_owed_checkpoint(conn: &Connection) -> Result<()> {
    // A database opened at an earlier schema, as tests do, has no flag.
    let flagged: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'checkpoint_owed')",
        [],
        |row| row.get(0),
    )?;
    if !flagged {
        return Ok(());
    }
    let owed: Option<String> = conn
        .query_row(
            "SELECT since FROM checkpoint_owed WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    let Some(since) = owed else {
        return Ok(());
    };
    conn.execute("DELETE FROM checkpoint_owed", [])?;
    let busy: i64 = conn
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))
        .unwrap_or(1);
    if busy != 0 {
        conn.execute(
            "INSERT INTO checkpoint_owed (id, since) VALUES (1, ?1) ON CONFLICT(id) DO NOTHING",
            [since],
        )?;
    }
    Ok(())
}

impl Store {
    /// Up to `limit` operations after `seq` `after`, in order.
    pub fn ops_after(&self, after: i64, limit: i64) -> Result<Vec<StoredOp>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT seq, received_at, envelope FROM operations WHERE seq > ?1 ORDER BY seq LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![after, limit], |row| {
                Ok(StoredOp {
                    seq: row.get(0)?,
                    received_at: row.get(1)?,
                    envelope: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// The highest `machine_seq` the service holds of the machine
    /// `machine_id`, or 0 when it holds none.
    pub fn last_machine_seq(&self, machine_id: i64) -> Result<i64> {
        Ok(self.conn().query_row(
            "SELECT IFNULL(MAX(machine_seq), 0) FROM operations WHERE machine_id = ?1",
            params![machine_id],
            |row| row.get(0),
        )?)
    }

    /// The last operation's `seq`, or 0 before the first.
    pub fn last_seq(&self) -> Result<i64> {
        Ok(self
            .conn()
            .query_row("SELECT IFNULL(MAX(seq), 0) FROM operations", [], |row| {
                row.get(0)
            })?)
    }

    /// How many operations each listed machine hasn't applied yet, by the
    /// machine's row: those after its cursor. Their `seq`s have gaps once some
    /// were dropped, so they are counted.
    pub fn behind(&self) -> Result<std::collections::HashMap<i64, i64>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, (SELECT COUNT(*) FROM operations WHERE seq > cursor)
               FROM machines WHERE removed_at IS NULL",
        )?;
        let rows = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Records the last `seq` the machine applied. One past the last
    /// operation is refused.
    pub fn set_cursor(
        &self,
        machine_id: i64,
        seq: i64,
        now: OffsetDateTime,
    ) -> Result<std::result::Result<(), crate::ops::Refusal>> {
        let last = self.last_seq()?;
        if seq < 0 || seq > last {
            return Ok(Err(crate::ops::Refusal::conflict(
                "CURSOR_AHEAD",
                format!("The cursor {seq} isn't an operation the service has; the last is {last}."),
            )));
        }
        self.conn().execute(
            "UPDATE machines SET cursor = ?2, cursor_at = ?3 WHERE id = ?1",
            params![machine_id, seq, clock::format(now)],
        )?;
        Ok(Ok(()))
    }

    /// Every workspace the operations name, by name, with how many
    /// operations each has.
    pub fn workspace_counts(&self) -> Result<Vec<WorkspaceCount>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT w.name, COUNT(o.seq) FROM workspaces w
               LEFT JOIN operations o ON o.workspace = w.gid
              GROUP BY w.gid ORDER BY w.name COLLATE NOCASE",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(WorkspaceCount {
                    name: row.get(0)?,
                    operations: row.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    // Admin sessions ---------------------------------------------------------

    /// Records a good sign-in and its session, by the cookie's hash.
    pub fn create_session(
        &self,
        cookie_hash: &str,
        secret_fingerprint: &str,
        address: &str,
        now: OffsetDateTime,
        lifetime: Duration,
    ) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let at = clock::format(now);
        tx.execute(
            "DELETE FROM admin_sessions WHERE expires_at <= ?1",
            params![at],
        )?;
        tx.execute(
            "INSERT INTO admin_sessions (hash, secret_fingerprint, created_at, expires_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                cookie_hash,
                secret_fingerprint,
                at,
                clock::format(now + lifetime)
            ],
        )?;
        insert_event(&tx, &at, "sign_in", None, Some(address), None)?;
        tx.commit()?;
        Ok(())
    }

    /// A session by its cookie's hash, if it hasn't expired.
    pub fn session(&self, cookie_hash: &str, now: OffsetDateTime) -> Result<Option<AdminSession>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT secret_fingerprint, expires_at FROM admin_sessions
                 WHERE hash = ?1 AND expires_at > ?2",
                params![cookie_hash, clock::format(now)],
                |row| {
                    Ok(AdminSession {
                        secret_fingerprint: row.get(0)?,
                        expires_at: row.get(1)?,
                    })
                },
            )
            .optional()?)
    }

    /// Ends a session.
    pub fn delete_session(&self, cookie_hash: &str) -> Result<()> {
        self.conn().execute(
            "DELETE FROM admin_sessions WHERE hash = ?1",
            params![cookie_hash],
        )?;
        Ok(())
    }

    // Wrong sign-ins ---------------------------------------------------------

    /// Counts a wrong sign-in against today's date, in UTC. Nothing locks
    /// sign-in: the owner chose no lockout, so the admin secret's entropy is
    /// the defence ([ADR 0018](../../../docs/adr/0018-sync-machine-tokens-and-admin-secret.md)).
    /// Guessing must not grow the database or its backups, so a wrong try
    /// writes no row of its own: it adds one to its day's count, and only the
    /// last [`WRONG_SIGN_IN_DAYS`] days are kept.
    pub fn record_wrong_sign_in(&self, now: OffsetDateTime) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let today = day(now);
        tx.execute(
            "INSERT INTO wrong_sign_ins (day, count) VALUES (?1, 1)
             ON CONFLICT (day) DO UPDATE SET count = count + 1",
            params![today],
        )?;
        tx.execute(
            "DELETE FROM wrong_sign_ins WHERE day <= ?1",
            params![day(now - Duration::days(WRONG_SIGN_IN_DAYS))],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Wrong sign-ins over the last `days` days, today included.
    pub fn wrong_sign_ins(&self, now: OffsetDateTime, days: i64) -> Result<i64> {
        Ok(self.conn().query_row(
            "SELECT COALESCE(SUM(count), 0) FROM wrong_sign_ins WHERE day > ?1",
            params![day(now - Duration::days(days))],
            |row| row.get(0),
        )?)
    }

    /// How many rows a table holds, for tests that check it stays bounded.
    #[doc(hidden)]
    pub fn count_rows_for_tests(&self, table: &str) -> Result<i64> {
        Ok(self
            .conn()
            .query_row(&format!("SELECT COUNT(*) FROM \"{table}\""), [], |row| {
                row.get(0)
            })?)
    }

    /// Runs SQL on the database, so a test can break it.
    #[doc(hidden)]
    pub fn execute_for_tests(&self, sql: &str) -> Result<()> {
        self.conn().execute_batch(sql)?;
        Ok(())
    }

    /// Every stored text value in every table, for tests that check no token
    /// or secret is stored.
    #[doc(hidden)]
    pub fn all_text(&self) -> Result<String> {
        let conn = self.conn();
        let tables: Vec<String> = {
            let mut stmt = conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?;
            stmt.query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        let mut out = String::new();
        for table in tables {
            let mut stmt = conn.prepare(&format!("SELECT * FROM \"{table}\""))?;
            let columns = stmt.column_count();
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                for i in 0..columns {
                    if let Ok(Some(text)) = row.get::<_, Option<String>>(i) {
                        out.push_str(&text);
                        out.push('\n');
                    }
                }
            }
        }
        Ok(out)
    }
}

/// A time's date in UTC, `YYYY-MM-DD`, so text order is date order.
fn day(at: OffsetDateTime) -> String {
    at.to_offset(time::UtcOffset::UTC)
        .format(time::macros::format_description!("[year]-[month]-[day]"))
        .expect("a UTC date formats")
}

const MACHINE_COLUMNS: &str =
    "id, uid, name, slot, version, added_at, connected_at, last_seen_at, removed_at, cursor";

fn machine_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Machine> {
    Ok(Machine {
        id: row.get(0)?,
        uid: row.get(1)?,
        name: row.get(2)?,
        slot: row.get(3)?,
        version: row.get(4)?,
        added_at: row.get(5)?,
        connected_at: row.get(6)?,
        last_seen_at: row.get(7)?,
        removed_at: row.get(8)?,
        cursor: row.get(9)?,
    })
}

fn insert_connect_token(
    tx: &rusqlite::Transaction<'_>,
    machine_id: i64,
    now: OffsetDateTime,
) -> Result<String> {
    let token = secrets::connect_token();
    tx.execute(
        "INSERT INTO connect_tokens (hash, machine_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
        params![
            secrets::hash(&token),
            machine_id,
            clock::format(now),
            clock::format(now + CONNECT_TOKEN_LIFETIME)
        ],
    )?;
    Ok(token)
}

fn insert_event(
    tx: &Connection,
    at: &str,
    kind: &str,
    machine_id: Option<i64>,
    address: Option<&str>,
    detail: Option<&str>,
) -> Result<()> {
    tx.execute(
        "INSERT INTO events (at, kind, machine_id, address, detail) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![at, kind, machine_id, address, detail],
    )?;
    Ok(())
}

/// Brings the database to the last migration's version. An existing database
/// that is older is backed up first with `VACUUM INTO`; a newer one is
/// refused, never downgraded.
fn migrate(conn: &Connection, path: &Path, now: OffsetDateTime, migrations: &[&str]) -> Result<()> {
    let target = migrations.len() as i64;
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version > target {
        return Err(StoreError(format!(
            "{} is at schema version {version}, newer than this orcnotes-sync, which knows up to {target}. Deploy the newer orcnotes-sync release that wrote it, or restore a backup from before it.",
            path.display()
        )));
    }
    if version == target {
        return Ok(());
    }
    if version > 0 {
        // Among the nightly backups, named so the rotation lists it in date
        // order, so it ages out with them under ORCNOTES_SYNC_BACKUP_KEEP,
        // as a deleted workspace must (workspace-delete revision 12).
        let stamp = now
            .format(time::macros::format_description!(
                "[year]-[month]-[day]T[hour][minute][second]Z"
            ))
            .expect("a UTC time formats");
        let folder = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(crate::backup::FOLDER);
        std::fs::create_dir_all(&folder).map_err(|error| {
            StoreError(format!("couldn't create {}: {error}", folder.display()))
        })?;
        let backup = folder.join(crate::backup::before_upgrade_name(&stamp, version));
        let target_path = backup
            .to_str()
            .ok_or_else(|| StoreError("the backup path isn't valid UTF-8".into()))?;
        conn.execute("VACUUM INTO ?1", params![target_path])?;
    }
    conn.execute_batch("BEGIN IMMEDIATE")?;
    let result = (|| -> Result<()> {
        for (index, migration) in migrations.iter().enumerate().skip(version as usize) {
            conn.execute_batch(migration)?;
            conn.pragma_update(None, "user_version", index as i64 + 1)?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            conn.execute_batch("COMMIT")?;
            Ok(())
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}
