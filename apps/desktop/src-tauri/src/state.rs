//! The app's state: the data folder and one read-only store, opened lazily
//! and reopened when the database appears or its schema changes (ADR 0007).

use crate::error::{CommandError, CommandResult};
use ornotes_core::read_only::{self, DatabaseStatus, Opened, ReadOnlyStore};
use rusqlite::Transaction;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The data folder and the store the commands read.
#[derive(Debug)]
pub struct AppState {
    dir: PathBuf,
    store: Mutex<Option<ReadOnlyStore>>,
}

impl AppState {
    /// The state for the data folder `dir`.
    pub fn new(dir: impl Into<PathBuf>) -> AppState {
        AppState {
            dir: dir.into(),
            store: Mutex::new(None),
        }
    }

    /// The state for the data folder the CLI uses: `ORNOTES_DATA_DIR`, or
    /// the app-data folder.
    pub fn from_env() -> CommandResult<AppState> {
        Ok(AppState::new(ornotes_core::store::data_dir()?))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The database's state, read afresh.
    pub fn status(&self) -> CommandResult<DatabaseStatus> {
        Ok(read_only::status(&self.dir)?)
    }

    /// Runs `f` in one read transaction, opening the store when it isn't
    /// open, and refusing with the database's state when it isn't ready.
    pub fn read<T>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> ornotes_core::Result<T>,
    ) -> CommandResult<T> {
        let mut guard = self
            .store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // Reopen when the file was deleted or another was renamed over it,
        // since a connection keeps reading the file it opened, or when the CLI
        // has moved the database to another schema, so a database migrated to
        // this core's schema is read directly again.
        let stale = guard.as_ref().is_some_and(|store| {
            !store.is_current()
                || store
                    .connection()
                    .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                    .ok()
                    != store.status().schema_version
        });
        if stale {
            *guard = None;
        }
        if guard.is_none() {
            match read_only::open(&self.dir)? {
                Opened::Ready(store) => *guard = Some(store),
                Opened::Unavailable(status) => return Err(CommandError::not_ready(&status)),
            }
        }
        let store = guard.as_mut().expect("opened above");
        Ok(store.read(f)?)
    }

    /// The store's `data_version`, or `None` when the database isn't ready,
    /// for the watcher (ADR 0008).
    pub fn data_version(&self) -> Option<i64> {
        self.read(|_| Ok(())).ok()?;
        let guard = self
            .store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.as_ref().and_then(|store| store.data_version().ok())
    }
}
