//! What every command shares: the global flags, the store, the workspace, and
//! the acting session for writes.

use crate::cli::Cli;
use ornotes_core::detect::{self, Locator};
use ornotes_core::instruction::{self, Instruction, Moment};
use ornotes_core::session::{self, Session};
use ornotes_core::workspace::{self, Workspace};
use ornotes_core::{Error, ErrorCode, Result, Store};
use rusqlite::Transaction;
use std::path::PathBuf;

/// The environment variable that names the acting session.
pub const SESSION_ENV: &str = "ORNOTES_SESSION";

pub struct Context {
    pub verbose: bool,
    pub workspace_flag: Option<String>,
    pub session_flag: Option<String>,
    store: Option<Store>,
}

impl Context {
    pub fn new(cli: &Cli) -> Context {
        Context {
            verbose: cli.verbose,
            workspace_flag: cli.workspace.clone(),
            session_flag: cli.session.clone(),
            store: None,
        }
    }

    pub fn log(&self, message: impl AsRef<str>) {
        if self.verbose {
            eprintln!("[ornotes] {}", message.as_ref());
        }
    }

    pub fn store(&mut self) -> Result<&mut Store> {
        if self.store.is_none() {
            let store = Store::open_default()?;
            self.log(format!("database: {}", store.path().display()));
            self.store = Some(store);
        }
        Ok(self.store.as_mut().expect("opened above"))
    }

    pub fn cwd(&self) -> Result<PathBuf> {
        Ok(std::env::current_dir()?)
    }

    pub fn locator(&self) -> Result<Locator> {
        let locator = detect::locate(&self.cwd()?, self.workspace_flag.as_deref())?;
        self.log(format!("workspace: {locator:?}"));
        Ok(locator)
    }

    /// The acting session's name for a write: `--session`, else
    /// `ORNOTES_SESSION`.
    pub fn acting_name(&self) -> Result<String> {
        self.session_flag
            .clone()
            .or_else(|| {
                std::env::var(SESSION_ENV)
                    .ok()
                    .filter(|name| !name.is_empty())
            })
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::SessionRequired,
                    format!(
                        "this write needs a session: pass --session <name> or set {SESSION_ENV}"
                    ),
                )
            })
    }

    /// Runs a read against the current workspace.
    pub fn read<T>(
        &mut self,
        f: impl FnOnce(&Transaction<'_>, &Workspace) -> Result<T>,
    ) -> Result<T> {
        let locator = self.locator()?;
        self.store()?.read(|tx| {
            let workspace = workspace::find(tx, &locator)?;
            f(tx, &workspace)
        })
    }

    /// Runs a write against the current workspace that names no session.
    pub fn write<T>(
        &mut self,
        f: impl FnOnce(&Transaction<'_>, &Workspace) -> Result<T>,
    ) -> Result<T> {
        let locator = self.locator()?;
        self.store()?.write(|tx| {
            let workspace = workspace::find(tx, &locator)?;
            f(tx, &workspace)
        })
    }

    /// Runs a write in the acting session, in one transaction: counts the
    /// write and returns the `every:<N>` instructions it makes due.
    pub fn session_write<T>(
        &mut self,
        f: impl FnOnce(&Transaction<'_>, &Workspace, &Session) -> Result<T>,
    ) -> Result<(T, Vec<Instruction>)> {
        let name = self.acting_name()?;
        let locator = self.locator()?;
        self.store()?.write(|tx| {
            let workspace = workspace::find(tx, &locator)?;
            let acting = session::acting(tx, &workspace, &name)?;
            let value = f(tx, &workspace, &acting)?;
            let count = session::record_write(tx, acting.id)?;
            let due = instruction::due(tx, &workspace, &acting.harness, Moment::Write { count })?;
            Ok((value, due))
        })
    }
}
