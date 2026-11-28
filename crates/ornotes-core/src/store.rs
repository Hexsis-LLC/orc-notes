//! The SQLite store: where the database lives, how connections are set up, and
//! how each command runs in one transaction (ADR 0002).

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::schema;
use rusqlite::{Connection, Transaction, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The app identifier the database folder is named after, shared with the
/// desktop app.
pub const APP_IDENTIFIER: &str = "com.exaby73.ornotes";

/// The environment variable that replaces the data folder.
pub const DATA_DIR_ENV: &str = "ORNOTES_DATA_DIR";

/// The database's file name inside the data folder.
pub const DATABASE_FILE: &str = "ornotes.db";

/// How long a command waits for another writer before giving up.
pub const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// The data folder: `ORNOTES_DATA_DIR` when set, else the OS app-data folder
/// joined with [`APP_IDENTIFIER`].
pub fn data_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os(DATA_DIR_ENV).filter(|dir| !dir.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    dirs::data_dir()
        .map(|dir| dir.join(APP_IDENTIFIER))
        .ok_or_else(|| {
            Error::new(
                ErrorCode::Io,
                format!("couldn't find the app-data folder; set {DATA_DIR_ENV} to choose one"),
            )
        })
}

/// An open OR Notes database.
#[derive(Debug)]
pub struct Store {
    conn: Connection,
    path: PathBuf,
}

impl Store {
    /// Opens the database in [`data_dir`].
    pub fn open_default() -> Result<Store> {
        Store::open(&data_dir()?)
    }

    /// Opens (creating if needed) the database in `dir`, migrating it to the
    /// newest schema and backing it up first when it already existed.
    pub fn open(dir: &Path) -> Result<Store> {
        let path = dir.join(DATABASE_FILE);
        let existed = std::fs::metadata(&path)
            .map(|meta| meta.len() > 0)
            .unwrap_or(false);
        if !existed {
            create_private_dir(dir)?;
        }
        let mut conn = Connection::open(&path)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.pragma_update(None, "foreign_keys", true)?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version != schema::SCHEMA_VERSION {
            if version > schema::SCHEMA_VERSION {
                return Err(Error::new(
                    ErrorCode::DatabaseTooNew,
                    format!(
                        "the database at {} uses schema {version}, newer than this CLI's {}; upgrade ornotes",
                        path.display(),
                        schema::SCHEMA_VERSION
                    ),
                ));
            }
            conn.pragma_update(None, "journal_mode", "WAL")?;
            if existed {
                backup(&conn, dir, version)?;
            }
            schema::migrate(&mut conn)?;
        }
        Ok(Store { conn, path })
    }

    /// The database file's path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The underlying connection, for reads outside a command transaction.
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Runs `f` in one read transaction.
    pub fn read<T>(&mut self, f: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }

    /// Runs `f` in one `BEGIN IMMEDIATE` transaction, committing only when it
    /// succeeds, so a failed command leaves the database as it was.
    pub fn write<T>(&mut self, f: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }
}

fn create_private_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn backup(conn: &Connection, dir: &Path, version: i64) -> Result<()> {
    let stamp: String = clock::now()
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    let target = dir.join(format!("{DATABASE_FILE}.backup-v{version}-{stamp}"));
    conn.execute("VACUUM INTO ?1", [target.to_string_lossy().into_owned()])?;
    Ok(())
}
