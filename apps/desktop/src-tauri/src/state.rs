//! The app's state: the data folder, one read-only store, opened lazily and
//! reopened when the database appears or its schema changes (ADR 0007), and
//! the host: where the app looks outside its data folder.

use crate::error::{CommandError, CommandResult};
use crate::versions::{self, CliVersion};
use orcnotes_core::read_only::{self, DatabaseStatus, Opened, ReadOnlyStore};
use orcnotes_core::skill;
use rusqlite::Transaction;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Where the app looks outside its data folder, for Settings: the Claude
/// Code folder that holds the skill, and the CLI on the login shell's
/// `PATH`. Tests give a fixed host, so none reaches the person's machine.
#[derive(Debug, Clone)]
pub enum Host {
    /// The person's machine: `CLAUDE_CONFIG_DIR` or `~/.claude`, and the CLI
    /// the login shell finds.
    System,
    /// A Claude Code folder at `claude_config`, and `cli` as the CLI found.
    Fixed {
        claude_config: PathBuf,
        cli: CliVersion,
    },
}

impl Host {
    /// Where the skill is installed.
    pub fn skill_path(&self) -> orcnotes_core::Result<PathBuf> {
        match self {
            Host::System => skill::path(),
            Host::Fixed { claude_config, .. } => Ok(skill::path_in(claude_config)),
        }
    }

    /// The CLI and its version.
    pub fn cli(&self) -> CliVersion {
        match self {
            Host::System => versions::cli_on_login_shell(),
            Host::Fixed { cli, .. } => cli.clone(),
        }
    }
}

/// The data folder, the store the commands read, and the host.
#[derive(Debug)]
pub struct AppState {
    dir: PathBuf,
    store: Mutex<Option<ReadOnlyStore>>,
    host: Host,
}

impl AppState {
    /// The state for the data folder `dir` on `host`.
    pub fn new(dir: impl Into<PathBuf>, host: Host) -> AppState {
        AppState {
            dir: dir.into(),
            store: Mutex::new(None),
            host,
        }
    }

    /// The state for the data folder the CLI uses, `ORCNOTES_DATA_DIR` or the
    /// app-data folder, on the person's machine.
    pub fn from_env() -> CommandResult<AppState> {
        Ok(AppState::new(
            orcnotes_core::store::data_dir()?,
            Host::System,
        ))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn host(&self) -> &Host {
        &self.host
    }

    /// The database's state, read afresh.
    pub fn status(&self) -> CommandResult<DatabaseStatus> {
        Ok(read_only::status(&self.dir)?)
    }

    /// Runs `f` in one read transaction, opening the store when it isn't
    /// open, and refusing with the database's state when it isn't ready.
    pub fn read<T>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> orcnotes_core::Result<T>,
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
