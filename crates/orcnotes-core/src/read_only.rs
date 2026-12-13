//! Opening the database read-only, for the desktop app (ADR 0007). The app
//! never creates, migrates, or backs up the database: it reports whether the
//! database is missing or at another schema and waits for the CLI, which owns
//! every write, to put it in order.
//!
//! A database at an older schema the app still reads is read through a copy
//! in memory: SQLite's backup API reads the file into memory, the core's
//! migrations bring the copy to this core's schema, and every read runs on
//! the copy, copied again whenever another connection commits. Nothing is
//! written to the file. Beside it appear only SQLite's own index files,
//! `orcnotes.db-shm` and `orcnotes.db-wal`, which opening a WAL database
//! creates when they're missing, as after the CLI exits.

use crate::error::Result;
use crate::schema::{self, SCHEMA_VERSION};
use crate::store::{BUSY_TIMEOUT, DATABASE_FILE};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The oldest schema the app reads. A database at it or later, but older
/// than this core's schema, is read through a copy in memory brought up to
/// this core's schema, so the app reads a database the CLI hasn't migrated
/// yet. A test pins both numbers.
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
    /// No database yet: the first CLI command that needs one creates it,
    /// `orcnotes skills ack` on a fresh install.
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
    /// For a database at an older schema: its copy in memory at this core's
    /// schema, and the file's `data_version` when it was copied.
    upgraded: Option<Box<(Connection, i64)>>,
    /// The file the connection opened, so a file renamed over it or deleted
    /// is noticed: a connection keeps reading the file it opened.
    file: Option<FileIdentity>,
}

/// Which file a path names: its device and inode.
pub type FileIdentity = (u64, u64);

/// The identity of the file at `path`, or `None` when there's none.
#[cfg(unix)]
pub fn file_identity(path: &Path) -> Option<FileIdentity> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path)
        .ok()
        .map(|meta| (meta.dev(), meta.ino()))
}

/// Elsewhere the path's existence stands in for its identity.
#[cfg(not(unix))]
pub fn file_identity(path: &Path) -> Option<FileIdentity> {
    path.exists().then_some((0, 0))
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
    let file = file_identity(&path);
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
        DatabaseState::Ready => Opened::Ready(ReadOnlyStore {
            conn,
            status,
            upgraded: None,
            file,
        }),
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

    /// Whether the file at the database's path is still the one this store
    /// opened: false once it's deleted, or another file is renamed over it.
    pub fn is_current(&self) -> bool {
        self.file.is_some() && file_identity(&self.status.path) == self.file
    }

    /// The identity of the file this store opened.
    pub fn file(&self) -> Option<FileIdentity> {
        self.file
    }

    /// The underlying read-only connection.
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Runs `f` in one read transaction, so it sees one consistent state. A
    /// database at an older schema is read through its copy in memory.
    pub fn read<T>(&mut self, f: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let conn = if self.status.schema_version == Some(SCHEMA_VERSION) {
            &mut self.conn
        } else {
            self.upgraded()?
        };
        let tx = conn.transaction_with_behavior(TransactionBehavior::Deferred)?;
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }

    /// The copy in memory of a database at an older schema, copied again
    /// when another connection has committed to the file since.
    fn upgraded(&mut self) -> Result<&mut Connection> {
        let version = self.data_version()?;
        let fresh = matches!(self.upgraded.as_deref(), Some((_, copied)) if *copied == version);
        if !fresh {
            let mut copy = Connection::open_in_memory()?;
            rusqlite::backup::Backup::new(&self.conn, &mut copy)?.run_to_completion(
                1024,
                std::time::Duration::ZERO,
                None,
            )?;
            crate::sync::scope::register(&copy)?;
            schema::migrate(&mut copy, |_| Ok(()))?;
            copy.pragma_update(None, "query_only", true)?;
            self.upgraded = Some(Box::new((copy, version)));
        }
        Ok(&mut self.upgraded.as_mut().expect("copied above").0)
    }

    /// SQLite's `data_version`, which changes when another connection
    /// commits (ADR 0008).
    pub fn data_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "data_version", |row| row.get(0))?)
    }
}
