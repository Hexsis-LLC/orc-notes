//! The app's state: the data folder, one read-only store, opened lazily and
//! reopened when the database appears or its schema changes (ADR 0007), and
//! the host: where the app looks outside its data folder.

use crate::error::{CommandError, CommandResult};
use crate::versions::{self, CliVersion};
use orcnotes_core::read_only::{self, DatabaseStatus, Opened, ReadOnlyStore};
use orcnotes_core::renamed::{self, RenamedVariable};
use orcnotes_core::skill::folders::Variables;
use orcnotes_core::skill::isolation;
use orcnotes_core::{data_move, names, store};
use rusqlite::Connection;
use serde::Serialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What the app takes from its build, its environment, and the account it runs
/// as to find the coding agents' folders and decide whether it may change the
/// skill in them.
#[derive(Debug, Clone)]
pub struct Surroundings {
    /// Whether this is a development build, as `task app:dev` makes.
    pub development: bool,
    /// The variables that say where the folders are.
    pub variables: Variables,
    /// The value of `ORCNOTES_DATA_DIR`.
    pub data_dir: Option<OsString>,
    /// The folders that count as the account's home.
    pub accounts: Vec<PathBuf>,
}

/// Where the app looks outside its data folder, for Settings: the coding
/// agents' folders that hold the skill, the CLI on the login shell's `PATH`,
/// and the file manager that shows the data folder. Tests give a fixed
/// host, so none reaches the person's machine or opens anything on their
/// desktop.
#[derive(Debug, Clone)]
pub enum Host {
    /// The person's machine: the folders this process's variables give, the
    /// CLI the login shell finds, and the system's file manager.
    System,
    /// The folders `around` gives, `cli` as the CLI found, and `revealed`
    /// recording each folder shown instead of opening it.
    Fixed {
        around: Box<Surroundings>,
        cli: CliVersion,
        revealed: Revealed,
    },
}

/// The folders a fixed host was asked to show, in order.
#[derive(Debug, Clone, Default)]
pub struct Revealed(std::sync::Arc<Mutex<Vec<PathBuf>>>);

impl Host {
    /// The variables that say where the coding agents' folders are.
    pub fn variables(&self) -> Variables {
        match self {
            Host::System => Variables::current(),
            Host::Fixed { around, .. } => around.variables.clone(),
        }
    }

    /// Why this build may not change the skill in the coding agents' folders,
    /// or `None` when it may: a development build must be kept away from the
    /// person's own, as a CLI that isn't the installed one is
    /// (harness-agent-skills FR-034).
    pub fn skills_held(&self) -> Option<String> {
        match self {
            Host::System if cfg!(debug_assertions) => isolation::missing(),
            Host::Fixed { around, .. } if around.development => {
                isolation::missing_from(&around.variables, &around.data_dir, &around.accounts)
            }
            Host::System | Host::Fixed { .. } => None,
        }
    }

    /// The CLI and its version.
    pub fn cli(&self) -> CliVersion {
        match self {
            Host::System => versions::cli_here(),
            Host::Fixed { cli, .. } => cli.clone(),
        }
    }

    /// Shows `path` in the file manager: the system's, which on Linux it
    /// asks over the session bus, or, for a fixed host, records it.
    pub fn reveal(&self, path: &Path) -> CommandResult<()> {
        match self {
            Host::System => tauri_plugin_opener::reveal_item_in_dir(path)
                .map_err(|error| CommandError::new("IO", error.to_string())),
            Host::Fixed { revealed, .. } => {
                revealed
                    .0
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(path.to_path_buf());
                Ok(())
            }
        }
    }

    /// The folders a fixed host was asked to show; none for the system.
    pub fn revealed(&self) -> Vec<PathBuf> {
        match self {
            Host::System => Vec::new(),
            Host::Fixed { revealed, .. } => revealed
                .0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone(),
        }
    }
}

/// Why the app can't use its data folder yet, said in place of "no database":
/// data from before the rename still to move, or a refusal while resolving
/// the folder (rename track FR-004, review round 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Blocked {
    /// The code: `DATA_NOT_MOVED`, or the core's refusal code.
    pub code: String,
    /// What to do, in words for people.
    pub message: String,
    /// The core's exact message, with the commands it gives, when it has one.
    pub detail: Option<String>,
}

/// How the app resolves its data folder again while it is blocked: the
/// OS app-data folder, whether this build may move data, and the old
/// variables it was started with.
#[derive(Debug, Clone)]
struct Resolver {
    base: PathBuf,
    allow_move: bool,
    renamed: Vec<RenamedVariable>,
}

/// The name of the variable `scripts/release/build-macos.sh` sets to `1`
/// while it builds the release. A macro, because `option_env!` needs a
/// literal: both [`RELEASE_MARK`] and the build-time read use it, so the two
/// can't drift.
macro_rules! release_mark {
    () => {
        "ORCNOTES_RELEASE_BUILD"
    };
}

/// The variable `scripts/release/build-macos.sh` sets to `1` while it builds
/// the release, which the app reads at build time.
pub const RELEASE_MARK: &str = release_mark!();

/// Whether this build may move the data folder from before the rename: only
/// a release build marked by the release script, wherever that script runs,
/// running as the installed app: from an app bundle on macOS, as
/// [`LINUX_INSTALLED_APP`] on Linux. A debug or development build
/// (`task app:dev`), or a bundle from a plain `tauri build` copied into
/// `/Applications` to test deep links, never moves
/// the real folder under an old CLI still in use (rename track, reviews
/// round 1 and 2). The CLI's move comes after `NOT_INSTALLED_CLI` for the
/// same reason.
pub fn may_move_data() -> bool {
    may_move(
        option_env!(release_mark!()) == Some("1"),
        cfg!(debug_assertions),
        std::env::current_exe().ok().as_deref(),
    )
}

/// [`may_move_data`]'s decision from its inputs: whether the release script
/// marked the build, whether it is a debug build, and where the
/// running executable is.
pub fn may_move(release_mark: bool, debug: bool, exe: Option<&Path>) -> bool {
    release_mark && !debug && exe.is_some_and(is_installed_app)
}

/// Where the window's WebKit data (local storage, caches) goes: on Linux, the
/// data folder's `webview` folder, so the data folder holds only Orc Notes'
/// own files beside the database. Tauri would otherwise put WebKit's files
/// in the data folder itself, which is its app-data folder there. Windows
/// does the same, so `ORCNOTES_DATA_DIR` moves WebView2's files too: Tauri
/// would otherwise make a folder in the local app-data folder for them.
/// macOS's WKWebView keeps its own data store and takes no folder (ADR 0014).
pub fn webview_data_dir(data: &Path) -> Option<PathBuf> {
    cfg!(any(target_os = "linux", windows)).then(|| data.join("webview"))
}

/// Where the Linux package installs the app (release-arch-linux FR-004).
pub const LINUX_INSTALLED_APP: &str = "/usr/bin/orc-notes";

/// Whether the running executable is the installed app: on macOS, inside an
/// app bundle; on Linux, the package's `/usr/bin/orc-notes`, which
/// `current_exe` gives with every link resolved.
fn is_installed_app(exe: &Path) -> bool {
    if cfg!(target_os = "macos") {
        exe.to_string_lossy().contains(".app/Contents/MacOS/")
    } else if cfg!(target_os = "linux") {
        exe == Path::new(LINUX_INSTALLED_APP)
    } else {
        false
    }
}

/// The data folder, the store the commands read, and the host.
#[derive(Debug)]
pub struct AppState {
    dir: PathBuf,
    store: Mutex<Option<ReadOnlyStore>>,
    host: Host,
    blocked: Mutex<Option<Blocked>>,
    resolver: Option<Resolver>,
    install: crate::updater::Installs,
    checks: crate::updater::Checks,
    sync: crate::sync::SyncWorker,
}

impl AppState {
    /// The state for the data folder `dir` on `host`.
    pub fn new(dir: impl Into<PathBuf>, host: Host) -> AppState {
        AppState {
            dir: dir.into(),
            store: Mutex::new(None),
            host,
            blocked: Mutex::new(None),
            resolver: None,
            install: crate::updater::Installs::default(),
            checks: crate::updater::Checks::default(),
            sync: crate::sync::SyncWorker::default(),
        }
    }

    /// The sync worker, which holds the live stream on a connected machine.
    pub fn sync(&self) -> &crate::sync::SyncWorker {
        &self.sync
    }

    /// The app's update install: whether one is running or waits for a
    /// restart.
    pub fn install(&self) -> &crate::updater::Installs {
        &self.install
    }

    /// The app's update check: whether one is asking for the newest release
    /// now, by hand or automatically.
    pub fn checks(&self) -> &crate::updater::Checks {
        &self.checks
    }

    /// The state for the default data folder under the OS app-data folder
    /// `base`: it moves the data from before the rename only when
    /// `allow_move`, and otherwise, or when resolving is refused, it is
    /// blocked with what to do, and tries again each time its status is read.
    pub fn resolving(
        base: PathBuf,
        allow_move: bool,
        renamed: Vec<RenamedVariable>,
        host: Host,
    ) -> AppState {
        let resolver = Resolver {
            base: base.clone(),
            allow_move,
            renamed,
        };
        let blocked = resolver.attempt();
        AppState {
            dir: base.join(names::IDENTIFIER),
            store: Mutex::new(None),
            host,
            blocked: Mutex::new(blocked),
            resolver: Some(resolver),
            install: crate::updater::Installs::default(),
            checks: crate::updater::Checks::default(),
            sync: crate::sync::SyncWorker::default(),
        }
    }

    /// Why the data folder couldn't be used when last resolved, without
    /// resolving it again: for startup, which has just resolved it.
    pub fn blocked_now(&self) -> Option<Blocked> {
        self.blocked
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Why the data folder can't be used yet, after resolving it again.
    pub fn blocked(&self) -> Option<Blocked> {
        let mut guard = self
            .blocked
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.is_some()
            && let Some(resolver) = &self.resolver
        {
            *guard = resolver.attempt();
        }
        guard.clone()
    }

    /// The state for the data folder the CLI uses, `ORCNOTES_DATA_DIR` or the
    /// app-data folder, on the person's machine.
    pub fn from_env() -> CommandResult<AppState> {
        let renamed = renamed::renamed_variables(std::env::vars_os());
        if let Some(dir) = std::env::var_os(store::DATA_DIR_ENV).filter(|dir| !dir.is_empty()) {
            // A folder named by the variable: nothing moves.
            let state = AppState::new(PathBuf::from(dir), Host::System);
            *state.blocked.lock().unwrap_or_else(|p| p.into_inner()) =
                renamed::refusal(&renamed).map(|error| Blocked::from_refusal(&error));
            return Ok(state);
        }
        let base = store::app_data_base().ok_or_else(|| {
            CommandError::new(
                "IO",
                format!(
                    "couldn't find the app-data folder; set {} to choose one",
                    store::DATA_DIR_ENV
                ),
            )
        })?;
        Ok(AppState::resolving(
            base,
            may_move_data(),
            renamed,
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
        if let Some(blocked) = self.blocked() {
            return Err(CommandError::new(&blocked.code, blocked.message));
        }
        Ok(read_only::status(&self.dir)?)
    }

    /// Runs `f` in one read transaction, opening the store when it isn't
    /// open, and refusing with the database's state when it isn't ready.
    pub fn read<T>(
        &self,
        f: impl FnOnce(&Connection) -> orcnotes_core::Result<T>,
    ) -> CommandResult<T> {
        if let Some(blocked) = self.blocked() {
            return Err(CommandError::new(&blocked.code, blocked.message));
        }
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

    /// Reads this machine's database, or, with `machine`, another machine's
    /// read-only copy by its global ID (sync-service FR-030), opened
    /// read-only for this read only.
    pub fn read_on<T>(
        &self,
        machine: Option<&str>,
        f: impl FnOnce(&Connection) -> orcnotes_core::Result<T>,
    ) -> CommandResult<T> {
        let Some(machine) = machine else {
            return self.read(f);
        };
        if let Some(blocked) = self.blocked() {
            return Err(CommandError::new(&blocked.code, blocked.message));
        }
        let copy = self.copy(machine)?;
        Ok(copy.open()?.read(f)?)
    }

    /// Another machine's read-only copy, by its global ID.
    pub fn copy(&self, machine: &str) -> CommandResult<orcnotes::holders::Copy> {
        let held = orcnotes::holders::Holdings::read(&self.dir)?;
        held.copies
            .into_iter()
            .find(|copy| copy.machine.id == machine)
            .ok_or_else(|| {
                CommandError::new(
                    "MACHINE_UNKNOWN",
                    format!("this machine holds no copy of the machine {machine}"),
                )
            })
    }

    /// The machine whose work a read with `machine` reads: that machine, or
    /// this one when it's connected.
    pub fn reading(&self, machine: Option<&str>) -> Option<orcnotes::holders::Machine> {
        match machine {
            Some(machine) => self.copy(machine).ok().map(|copy| copy.machine),
            None => orcnotes::holders::this_machine(&self.dir),
        }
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

impl Resolver {
    /// Resolves the folder once: refuses old variables, then moves the data
    /// when this build may, or says it's waiting to move when it may not.
    fn attempt(&self) -> Option<Blocked> {
        if let Some(error) = renamed::refusal(&self.renamed) {
            return Some(Blocked::from_refusal(&error));
        }
        if self.allow_move {
            return data_move::resolve(&self.base)
                .err()
                .map(|error| Blocked::from_refusal(&error));
        }
        match data_move::waiting(&self.base) {
            Ok(false) => None,
            Ok(true) => Some(Blocked {
                code: "DATA_NOT_MOVED".to_owned(),
                message: format!(
                    "Your {} data is still in its old folder, and this build of {} doesn't move it. Run any `{}` command, such as `{} session list`, or open the installed {}, and this window picks it up.",
                    names::legacy::PRODUCT,
                    names::PRODUCT,
                    names::CLI,
                    names::CLI,
                    names::PRODUCT
                ),
                detail: None,
            }),
            Err(error) => Some(Blocked::from_refusal(&error)),
        }
    }
}

impl Blocked {
    /// What the app says for a refusal from resolving the folder, in words
    /// for people, keeping the core's exact message as the detail.
    pub fn from_refusal(error: &orcnotes_core::Error) -> Blocked {
        use orcnotes_core::ErrorCode;
        let message = match error.code {
            ErrorCode::EnvVarRenamed => format!(
                "{} was started with settings from {}, which it no longer reads. Rename them as the details say, then start {} again.",
                names::PRODUCT,
                names::legacy::PRODUCT,
                names::PRODUCT
            ),
            ErrorCode::DataFoldersConflict => format!(
                "Both the old {} folder and {}'s folder hold a database, so {} won't choose between them. Decide which to keep, then do what the details say; this window picks it up after a refresh.",
                names::legacy::PRODUCT,
                names::PRODUCT,
                names::PRODUCT
            ),
            _ => format!(
                "{} couldn't move your {} data yet, and nothing was lost. Do what the details say; this window tries again on a refresh.",
                names::PRODUCT,
                names::legacy::PRODUCT
            ),
        };
        Blocked {
            code: error.code.as_str().to_owned(),
            message,
            detail: Some(error.message.clone()),
        }
    }
}
