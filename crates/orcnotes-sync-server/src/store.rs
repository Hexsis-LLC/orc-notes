//! The service's SQLite database: its identity, machines, connect tokens,
//! admin sessions, sign-in failures and lockouts, and events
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
    expires_at TEXT NOT NULL,
    previous_sign_in_at TEXT
);
CREATE TABLE sign_in_failures (
    id INTEGER PRIMARY KEY,
    address TEXT NOT NULL,
    at TEXT NOT NULL
);
CREATE INDEX sign_in_failures_at ON sign_in_failures (at);
CREATE TABLE lockouts (
    id INTEGER PRIMARY KEY,
    scope TEXT NOT NULL CHECK (scope IN ('address', 'all')),
    address TEXT,
    started_at TEXT NOT NULL,
    until TEXT NOT NULL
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

/// Every migration, in order; migration `n` brings the schema to version `n`.
pub const MIGRATIONS: &[&str] = &[SCHEMA_1];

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
}

/// A signed-in browser.
#[derive(Debug, Clone)]
pub struct AdminSession {
    pub secret_fingerprint: String,
    pub expires_at: String,
    pub previous_sign_in_at: Option<String>,
}

/// An active or past lockout of sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lockout {
    /// `address` or `all`.
    pub scope: String,
    pub address: Option<String>,
    pub started_at: String,
    pub until: String,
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

    /// Opens a database that is already at this release's schema, migrating
    /// and creating nothing, for a command that runs beside the service.
    pub fn open_current(data_dir: &Path) -> Result<Store> {
        let path = data_dir.join(DB_FILE);
        let conn = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version != MIGRATIONS.len() as i64 {
            return Err(StoreError(format!(
                "{} is at schema version {version}, but this orcnotes-sync knows version {}. Run the orcnotes-sync that serves this database.",
                path.display(),
                MIGRATIONS.len()
            )));
        }
        Ok(Store {
            conn: Mutex::new(conn),
            path,
        })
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
        let previous: Option<String> = tx
            .query_row(
                "SELECT at FROM events WHERE kind = 'sign_in' ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        tx.execute(
            "DELETE FROM admin_sessions WHERE expires_at <= ?1",
            params![at],
        )?;
        tx.execute(
            "INSERT INTO admin_sessions (hash, secret_fingerprint, created_at, expires_at, previous_sign_in_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                cookie_hash,
                secret_fingerprint,
                at,
                clock::format(now + lifetime),
                previous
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
                "SELECT secret_fingerprint, expires_at, previous_sign_in_at FROM admin_sessions
                 WHERE hash = ?1 AND expires_at > ?2",
                params![cookie_hash, clock::format(now)],
                |row| {
                    Ok(AdminSession {
                        secret_fingerprint: row.get(0)?,
                        expires_at: row.get(1)?,
                        previous_sign_in_at: row.get(2)?,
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

    // Sign-in failures and lockouts -----------------------------------------

    /// The lockout that refuses sign-in from `address` now, if any.
    pub fn active_lockout(&self, address: &str, now: OffsetDateTime) -> Result<Option<Lockout>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT scope, address, started_at, until FROM lockouts
                 WHERE until > ?2 AND (scope = 'all' OR address = ?1)
                 ORDER BY until DESC LIMIT 1",
                params![address, clock::format(now)],
                lockout_row,
            )
            .optional()?)
    }

    /// Records a wrong sign-in from `address`, and locks sign-in from that
    /// address for `window` once it has made `per_address` wrong tries within
    /// it. Lockouts are per address only: a lock on everyone would let anyone
    /// keep the owner out, and with them the only way to remove a leaked
    /// machine ([ADR 0018](../../../docs/adr/0018-sync-machine-tokens-and-admin-secret.md)).
    pub fn record_failure(
        &self,
        address: &str,
        now: OffsetDateTime,
        rules: &LockoutRules,
    ) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let at = clock::format(now);
        tx.execute(
            "INSERT INTO sign_in_failures (address, at) VALUES (?1, ?2)",
            params![address, at],
        )?;
        insert_event(&tx, &at, "sign_in_failed", None, Some(address), None)?;

        let since = clock::format(now - rules.window);
        let from_address: i64 = tx.query_row(
            "SELECT COUNT(*) FROM sign_in_failures WHERE address = ?1 AND at > ?2",
            params![address, since],
            |row| row.get(0),
        )?;
        let address_locked: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM lockouts WHERE scope = 'address' AND address = ?1 AND until > ?2)",
            params![address, at],
            |row| row.get(0),
        )?;
        if from_address >= rules.per_address && !address_locked {
            tx.execute(
                "INSERT INTO lockouts (scope, address, started_at, until) VALUES ('address', ?1, ?2, ?3)",
                params![address, at, clock::format(now + rules.window)],
            )?;
            insert_event(&tx, &at, "lockout", None, Some(address), Some("address"))?;
        }
        tx.execute(
            "DELETE FROM sign_in_failures WHERE at <= ?1",
            params![since],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Lifts every active lockout and forgets the wrong tries that led to
    /// them, as the service does at start and `orcnotes-sync unlock` does on
    /// demand: the owner's way back in. Past lockouts stay in the overview's
    /// report, ending now. Returns how many were lifted.
    pub fn lift_lockouts(&self, now: OffsetDateTime, reason: &str) -> Result<usize> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let at = clock::format(now);
        let lifted = tx.execute(
            "UPDATE lockouts SET until = ?1 WHERE until > ?1",
            params![at],
        )?;
        tx.execute("DELETE FROM sign_in_failures", [])?;
        if lifted > 0 {
            insert_event(&tx, &at, "lockouts_lifted", None, None, Some(reason))?;
        }
        tx.commit()?;
        Ok(lifted)
    }

    /// Lockouts that started after `since`, or every one when `since` is
    /// `None`, oldest first.
    pub fn lockouts_since(&self, since: Option<&str>) -> Result<Vec<Lockout>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT scope, address, started_at, until FROM lockouts
             WHERE ?1 IS NULL OR started_at > ?1 ORDER BY started_at",
        )?;
        let rows = stmt
            .query_map(params![since], lockout_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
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

/// When wrong sign-ins lock an address out of sign-in ([ADR 0018](../../../docs/adr/0018-sync-machine-tokens-and-admin-secret.md)).
#[derive(Debug, Clone)]
pub struct LockoutRules {
    /// Wrong tries from one address within `window` that lock it.
    pub per_address: i64,
    /// How far back wrong tries count, and how long a lockout lasts.
    pub window: Duration,
}

impl Default for LockoutRules {
    fn default() -> Self {
        LockoutRules {
            per_address: 5,
            window: Duration::minutes(15),
        }
    }
}

const MACHINE_COLUMNS: &str =
    "id, uid, name, slot, version, added_at, connected_at, last_seen_at, removed_at";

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
    })
}

fn lockout_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Lockout> {
    Ok(Lockout {
        scope: row.get(0)?,
        address: row.get(1)?,
        started_at: row.get(2)?,
        until: row.get(3)?,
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
    tx: &rusqlite::Transaction<'_>,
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
        let stamp = now
            .format(time::macros::format_description!(
                "[year][month][day]T[hour][minute][second]Z"
            ))
            .expect("a UTC time formats");
        let backup = path.with_file_name(format!("{DB_FILE}.backup-v{version}-{stamp}"));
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
