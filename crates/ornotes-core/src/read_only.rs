//! Opening the database read-only, for the desktop app (ADR 0007). The app
//! never creates, migrates, or backs up the database: it reports whether the
//! database is missing or at another schema and waits for the CLI, which owns
//! every write, to put it in order.

use crate::error::Result;
use crate::schema::SCHEMA_VERSION;
use crate::store::{BUSY_TIMEOUT, DATABASE_FILE};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The oldest schema the app reads. Schema 4 only adds `entries.checked_at`,
/// the staleness clock, which no read the app makes uses, so the app also
/// reads a database the CLI hasn't migrated yet, one version behind. A
/// schema change past 4 must revisit this: a test pins both numbers.
pub const OLDEST_READABLE: i64 = 3;

/// Whether the app reads a database at `version` as it is.
pub fn readable(version: i64) -> bool {
    (OLDEST_READABLE..=SCHEMA_VERSION).contains(&version)
}

/// What the app finds where the database should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DatabaseState {
    /// At a schema the app reads: this core's, or [`OLDEST_READABLE`] and later.
    Ready,
    /// No database yet: `ornotes init` creates it.
    Missing,
    /// Older than the app reads: the CLI migrates it on its next run.
    Older,
    /// At a newer schema than this core knows: the app needs upgrading.
    Newer,
}

/// The database's state, where it is, and the schemas involved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DatabaseStatus {
    pub state: DatabaseState,
    pub path: PathBuf,
    /// The database's schema version, or `None` when it's missing.
    pub schema_version: Option<i64>,
    /// The schema version this core reads.
    pub app_schema_version: i64,
}

/// The result of opening read-only: a store to read, or why there isn't one.
#[derive(Debug)]
pub enum Opened {
    Ready(ReadOnlyStore),
    Unavailable(DatabaseStatus),
}

/// A read-only connection to a database at a schema the app reads. SQLite opens
/// it read-only and `query_only` refuses writes, so nothing it runs can
/// change the database.
#[derive(Debug)]
pub struct ReadOnlyStore {
    conn: Connection,
    status: DatabaseStatus,
}

/// Opens the database in `dir` read-only, creating nothing when it's
/// missing and changing nothing when it's at another schema.
pub fn open(dir: &Path) -> Result<Opened> {
    let path = dir.join(DATABASE_FILE);
    let exists = std::fs::metadata(&path)
        .map(|meta| meta.is_file() && meta.len() > 0)
        .unwrap_or(false);
    if !exists {
        return Ok(Opened::Unavailable(DatabaseStatus {
            state: DatabaseState::Missing,
            path,
            schema_version: None,
            app_schema_version: SCHEMA_VERSION,
        }));
    }
    let conn = Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    conn.pragma_update(None, "query_only", true)?;
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let state = if readable(version) {
        DatabaseState::Ready
    } else if version < OLDEST_READABLE {
        DatabaseState::Older
    } else {
        DatabaseState::Newer
    };
    let status = DatabaseStatus {
        state,
        path,
        schema_version: Some(version),
        app_schema_version: SCHEMA_VERSION,
    };
    Ok(match state {
        DatabaseState::Ready => Opened::Ready(ReadOnlyStore { conn, status }),
        _ => Opened::Unavailable(status),
    })
}

/// The database's state in `dir`, without keeping a connection.
pub fn status(dir: &Path) -> Result<DatabaseStatus> {
    Ok(match open(dir)? {
        Opened::Ready(store) => store.status,
        Opened::Unavailable(status) => status,
    })
}

impl ReadOnlyStore {
    /// The database's state, which is always ready.
    pub fn status(&self) -> &DatabaseStatus {
        &self.status
    }

    /// The underlying read-only connection.
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Runs `f` in one read transaction, so it sees one consistent state.
    pub fn read<T>(&mut self, f: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }

    /// SQLite's `data_version`, which changes when another connection
    /// commits (ADR 0008).
    pub fn data_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "data_version", |row| row.get(0))?)
    }
}
