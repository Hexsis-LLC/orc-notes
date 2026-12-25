//! The app's updater (ADR 0011, release-homebrew FR-010): Tauri's updater
//! plugin, with the endpoint and public key the core names, on macOS and
//! Windows. The plugin's requests run in Rust; the webview reaches no remote origin. It's
//! the only part of Orc Notes that reaches the network, and only through
//! [`orcnotes_core::updates::check`], while update checks are on, or when
//! the person asks Settings to install an update.
//!
//! On Linux the system package manager updates Orc Notes, so the plugin
//! isn't built in: nothing here reaches the network, and the check and the
//! install refuse with `UPDATES_FROM_PACKAGE_MANAGER` (release-arch-linux
//! FR-006, ADR 0014).
//!
//! On macOS an update installs while the app runs, and the restart only starts
//! the new version. On Windows the plugin's install starts the newest
//! installer and ends the app at once, so the app keeps the verified download
//! and installs it when the person presses Restart (windows-updater FR-002,
//! ADR 0032).

use crate::error::CommandError;
use orcnotes_core::updates;
use serde::Serialize;

#[cfg(windows)]
pub use with_plugin::install_downloaded;
#[cfg(any(target_os = "macos", windows))]
pub use with_plugin::{
    AppReleaseSource, Loaded, TIMEOUTS, Timeouts, client, configured, diagnose, explain, install,
    plugin,
};
#[cfg(not(any(target_os = "macos", windows)))]
pub use without_plugin::{NoReleaseSource, install};

/// Refuses an update action where the app has no updater, with how
/// `delivery` brings each release instead.
pub fn refuse_without_updater(delivery: updates::Delivery) -> Result<(), CommandError> {
    match delivery {
        updates::Delivery::AppUpdater | updates::Delivery::Installer => Ok(()),
        updates::Delivery::PackageManager => Err(from_package_manager()),
    }
}

/// The refusal of every update action where the system package manager
/// updates Orc Notes: its reason, and the commands that update the package
/// on this system's Linux family (release-deb-rpm FR-007).
pub fn from_package_manager() -> CommandError {
    from_package_manager_on(updates::linux_family())
}

/// [`from_package_manager`] on a Linux system of `family`.
pub fn from_package_manager_on(family: updates::LinuxFamily) -> CommandError {
    let mut error = CommandError::new(
        orcnotes_core::ErrorCode::UpdatesFromPackageManager.as_str(),
        updates::PACKAGE_MANAGER_REASON,
    );
    error.details = Some(serde_json::json!({ "commands": family.update_commands() }));
    error
}

/// Where the app's one update install stands, which Settings reads when it
/// opens, so a reopened Settings shows the download or the restart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Install {
    /// No install is running or waiting for a restart.
    Idle,
    /// Downloading, verifying, or installing: bytes so far, and the total
    /// when the server says it.
    Installing {
        downloaded: usize,
        total: Option<u64>,
    },
    /// Installed; the person restarts to use it.
    Installed { version: String },
    /// Downloaded and verified; restarting installs it, on Windows.
    Downloaded { version: String },
}

/// The app's install state, shared by every command and window.
#[derive(Debug)]
pub struct Installs(std::sync::Mutex<Install>);

impl Default for Installs {
    fn default() -> Self {
        Installs(std::sync::Mutex::new(Install::Idle))
    }
}

impl Installs {
    fn lock(&self) -> std::sync::MutexGuard<'_, Install> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Starts an install, refusing while one is running or one waits for a
    /// restart.
    pub fn begin(&self) -> Result<(), CommandError> {
        let mut install = self.lock();
        match &*install {
            Install::Installing { .. } => Err(CommandError::new(
                "UPDATE_IN_PROGRESS",
                "an update is already downloading and installing; Settings shows its progress",
            )),
            Install::Installed { version } => Err(CommandError::new(
                "UPDATE_INSTALLED",
                format!("Orc Notes {version} is already installed; restart Orc Notes to use it"),
            )),
            Install::Downloaded { version } => Err(CommandError::new(
                "UPDATE_DOWNLOADED",
                format!(
                    "Orc Notes {version} is already downloaded; restart Orc Notes to install it"
                ),
            )),
            Install::Idle => {
                *install = Install::Installing {
                    downloaded: 0,
                    total: None,
                };
                Ok(())
            }
        }
    }

    /// Records the download so far.
    pub fn progress(&self, downloaded: usize, total: Option<u64>) {
        let mut install = self.lock();
        if matches!(*install, Install::Installing { .. }) {
            *install = Install::Installing { downloaded, total };
        }
    }

    /// Ends the install where it stands: installed, downloaded, or idle when
    /// there was nothing newer to install.
    pub fn finish(&self, install: Install) {
        *self.lock() = install;
    }

    /// Ends an install that failed, so the person can try again.
    pub fn fail(&self) {
        *self.lock() = Install::Idle;
    }

    pub fn current(&self) -> Install {
        self.lock().clone()
    }
}

/// The app's one update check: whether a check, by hand or automatic, is
/// asking for the newest release now, so a second never starts beside it.
#[derive(Debug, Default)]
pub struct Checks(std::sync::atomic::AtomicBool);

impl Checks {
    /// Takes the check, or gives nothing while another check holds it. The
    /// check is free again when the returned [`Checking`] drops.
    pub fn begin(&self) -> Option<Checking<'_>> {
        use std::sync::atomic::Ordering;
        self.0
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Checking(self))
    }

    /// Whether a check is asking now.
    pub fn running(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Acquire)
    }
}

/// A check that's running; dropping it ends the check.
#[derive(Debug)]
pub struct Checking<'a>(&'a Checks);

impl Drop for Checking<'_> {
    fn drop(&mut self) {
        (self.0)
            .0
            .store(false, std::sync::atomic::Ordering::Release);
    }
}

/// What a check that asks for the newest release tells every window, so the
/// sidebar and every open Settings show it as it happens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckEvent {
    /// A check started asking.
    Started,
    /// The check ended: it recorded what it found, or failed with `error`.
    Finished { error: Option<String> },
}

impl CheckEvent {
    /// The event's name.
    pub fn name(&self) -> &'static str {
        match self {
            CheckEvent::Started => CHECK_STARTED_EVENT,
            CheckEvent::Finished { .. } => CHECK_FINISHED_EVENT,
        }
    }

    /// The event's payload: none for a start, `{error}` for an end.
    pub fn payload(&self) -> serde_json::Value {
        match self {
            CheckEvent::Started => serde_json::Value::Null,
            CheckEvent::Finished { error } => serde_json::json!({ "error": error }),
        }
    }
}

/// The event that says a check started asking for the newest release.
pub const CHECK_STARTED_EVENT: &str = "update-check-started";

/// The event that says a check ended, so every window reloads the update
/// status: `{error}`, null when the check recorded what it found.
pub const CHECK_FINISHED_EVENT: &str = "update-check-finished";

/// The event that says the update settings changed: the switch in Settings,
/// or `settings.json` written from outside, as `orcnotes update checks`
/// does, so the sidebar and every open Settings reload the update status.
pub const SETTINGS_CHANGED_EVENT: &str = "update-settings-changed";

/// The event that says an install started, so every open Settings clears a
/// failure it shows from an earlier install and reloads the status.
pub const STARTED_EVENT: &str = "update-started";

/// The event that says an install ended, installed or failed, so every open
/// Settings reloads the update status: `{installed, error}`.
pub const FINISHED_EVENT: &str = "update-finished";

/// The event that reports an install's download progress to Settings.
pub const PROGRESS_EVENT: &str = "update-progress";

/// `update-progress`'s payload: bytes downloaded so far, and the total when
/// the server says it.
#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub downloaded: usize,
    pub total: Option<u64>,
}

#[cfg(any(target_os = "macos", windows))]
mod with_plugin {
    use super::{Install, PROGRESS_EVENT, Progress};
    use crate::error::CommandError;
    use crate::state::AppState;
    use orcnotes_core::updates::{self, Release, ReleaseSource};
    use orcnotes_core::{Error, ErrorCode};
    use std::time::Duration;
    use tauri::{AppHandle, Emitter, Manager, Runtime};
    use tauri_plugin_updater::{Updater, UpdaterBuilder, UpdaterExt};

    /// Managed once the app registers the updater plugin, so a build without
    /// it, such as a test's mock app, refuses an update instead of failing to
    /// find the plugin.
    #[derive(Default)]
    pub struct Loaded {
        /// The verified update a restart installs.
        #[cfg(windows)]
        downloaded: std::sync::Mutex<Option<(tauri_plugin_updater::Update, Vec<u8>)>>,
    }

    const NOT_LOADED: &str = "the updater isn't loaded in this build of Orc Notes";

    fn loaded<R: Runtime>(app: &AppHandle<R>) -> bool {
        app.try_state::<Loaded>().is_some()
    }

    /// How long the updater's requests wait on the network.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Timeouts {
        /// How long connecting may take: resolving the host, the TCP connect,
        /// and the TLS handshake together. hyper-util splits it evenly across
        /// the addresses the host resolves to, so an address that never
        /// answers gives up after its share and the next one is tried.
        pub connect: Duration,
        /// How long a request may go without a byte, waiting for the response
        /// or for the next piece of the download.
        pub read: Duration,
    }

    /// The updater's timeouts. GitHub's release download host resolves to
    /// four addresses, so an address that never answers costs 2.5 s, not
    /// macOS's 75 s (`net.inet.tcp.keepinit`). There is no total limit: a
    /// slow download that keeps arriving runs to the end, and only one that
    /// sends nothing for a minute fails.
    pub const TIMEOUTS: Timeouts = Timeouts {
        connect: Duration::from_secs(10),
        read: Duration::from_secs(60),
    };

    /// The updater's HTTP client: `builder` with `timeouts`. The plugin builds
    /// its client per request and calls this last, for the check and the
    /// download alike.
    pub fn client(builder: reqwest::ClientBuilder, timeouts: Timeouts) -> reqwest::ClientBuilder {
        builder
            .connect_timeout(timeouts.connect)
            .read_timeout(timeouts.read)
    }

    /// The plugin's updater, with the app's [`TIMEOUTS`]. The plugin's own
    /// builder can't configure the client, so each check and install builds
    /// its updater here.
    fn updater<R: Runtime>(app: &AppHandle<R>) -> tauri_plugin_updater::Result<Updater> {
        configured(app.updater_builder(), |client| client).build()
    }

    /// `builder` with the app's [`TIMEOUTS`] on its HTTP client, then
    /// `extra`, which the app leaves as it is and a test uses to say where a
    /// host resolves.
    pub fn configured(
        builder: UpdaterBuilder,
        extra: impl Fn(reqwest::ClientBuilder) -> reqwest::ClientBuilder + Send + Sync + 'static,
    ) -> UpdaterBuilder {
        builder.configure_client(move |builder| extra(client(builder, TIMEOUTS)))
    }

    /// Why an update failed, in words the person can act on: the cause
    /// without the request's URL, which is a long signed download link, and,
    /// when the network failed, what to do about it. `retry` names what they
    /// press to try again.
    pub fn explain(error: &tauri_plugin_updater::Error, retry: &str) -> String {
        let tauri_plugin_updater::Error::Reqwest(error) = error else {
            return error.to_string();
        };
        let cause = innermost(error);
        let what = if error.is_timeout() {
            "GitHub didn't answer in time".to_owned()
        } else if error.is_connect() {
            format!("couldn't connect to GitHub ({cause})")
        } else if error.is_body() {
            format!("the download stopped ({cause})")
        } else if error.is_decode() {
            // A broken or cut-short release: the connection itself may be fine.
            return format!(
                "GitHub sent an update Orc Notes couldn't read ({cause}); {retry} to try again"
            );
        } else {
            return format!("{cause}; {retry} to try again");
        };
        format!("{what}. Check your internet connection, then {retry} to try again")
    }

    /// What the app log keeps of a failed update request, to diagnose it:
    /// the kind of failure, the host, and every cause in the chain, without
    /// the request's URL, whose path and query hold a signed download link.
    pub fn diagnose(error: &tauri_plugin_updater::Error) -> String {
        let tauri_plugin_updater::Error::Reqwest(error) = error else {
            return error.to_string();
        };
        let kinds = [
            ("connect", error.is_connect()),
            ("timeout", error.is_timeout()),
            ("request", error.is_request()),
            ("body", error.is_body()),
            ("decode", error.is_decode()),
            ("redirect", error.is_redirect()),
            ("status", error.is_status()),
        ];
        let kinds: Vec<_> = kinds
            .iter()
            .filter(|(_, is)| *is)
            .map(|(kind, _)| *kind)
            .collect();
        let host = error
            .url()
            .and_then(|url| url.host_str())
            .unwrap_or("an unknown host");
        let mut chain = vec![without_url(error)];
        let mut cause = std::error::Error::source(error);
        while let Some(source) = cause {
            chain.push(match source.downcast_ref::<reqwest::Error>() {
                Some(inner) => without_url(inner),
                None => source.to_string(),
            });
            cause = source.source();
        }
        format!(
            "{} error from {host}: {}",
            if kinds.is_empty() {
                "other".to_owned()
            } else {
                kinds.join(", ")
            },
            chain.join(": ")
        )
    }

    /// `error`'s own message, without the URL reqwest appends to it.
    fn without_url(error: &reqwest::Error) -> String {
        let url = error.url().map(|url| format!(" for url ({url})"));
        error.to_string().replace(&url.unwrap_or_default(), "")
    }

    /// The most specific cause in `error`'s chain, without its URL.
    fn innermost(error: &reqwest::Error) -> String {
        let Some(mut cause) = std::error::Error::source(error) else {
            return without_url(error);
        };
        while let Some(source) = cause.source() {
            cause = source;
        }
        cause.to_string()
    }

    /// Where the app finds releases: the updater plugin's check against
    /// [`updates::UPDATER_ENDPOINT`]. It blocks while it asks, so it runs off the
    /// async runtime's threads, as [`crate::ipc::check_for_updates`] and the
    /// automatic check do.
    pub struct AppReleaseSource<R: Runtime> {
        app: AppHandle<R>,
    }

    impl<R: Runtime> AppReleaseSource<R> {
        pub fn new(app: AppHandle<R>) -> Self {
            AppReleaseSource { app }
        }
    }

    fn failed(error: impl std::fmt::Display) -> Error {
        Error::new(
            ErrorCode::Io,
            format!("couldn't check for updates: {error}"),
        )
    }

    impl<R: Runtime> ReleaseSource for AppReleaseSource<R> {
        fn latest(&self) -> orcnotes_core::Result<Release> {
            if !loaded(&self.app) {
                return Err(failed(NOT_LOADED));
            }
            let updater = updater(&self.app).map_err(failed)?;
            let found = tauri::async_runtime::block_on(updater.check()).map_err(|error| {
                crate::applog::line(format!("the update check failed: {}", diagnose(&error)));
                failed(explain(&error, "press Check now"))
            })?;
            // No update means the newest release is the one running.
            Ok(Release {
                version: found
                    .map(|update| update.version)
                    .unwrap_or_else(|| orcnotes_core::VERSION.to_owned()),
            })
        }
    }

    /// Checks for, downloads, verifies, and installs the newest release, and
    /// returns where the install then stands: idle when this version is the
    /// newest. On Windows it stops once the download is verified, and
    /// [`install_downloaded`] does the rest. The plugin refuses an update
    /// whose signature doesn't verify with the public key. It never restarts
    /// the app: Settings asks the person to. The log records how it ended.
    pub async fn install<R: Runtime>(app: &AppHandle<R>) -> Result<Install, CommandError> {
        let installed = download_and_install(app).await;
        if let Err(error) = &installed {
            crate::applog::line(format!("the update failed: {}", error.message));
        }
        installed
    }

    async fn download_and_install<R: Runtime>(app: &AppHandle<R>) -> Result<Install, CommandError> {
        // The log keeps the details; the person gets what to do.
        let failed = |step: &'static str| {
            move |error: tauri_plugin_updater::Error| {
                crate::applog::line(format!("the update's {step} failed: {}", diagnose(&error)));
                CommandError::new(
                    "IO",
                    format!(
                        "couldn't install the update: {}",
                        explain(&error, "press Update app")
                    ),
                )
            }
        };
        if !loaded(app) {
            return Err(CommandError::new("IO", NOT_LOADED));
        }
        let updater = updater(app).map_err(failed("setup"))?;
        let found = updater.check().await.map_err(failed("check"))?;
        // The install's check is a check like any other: the CLI reads it.
        let latest = found
            .as_ref()
            .map_or(orcnotes_core::VERSION, |update| update.version.as_str());
        updates::record_check(
            &updates::settings_path(app.state::<AppState>().dir()),
            latest,
            time::OffsetDateTime::now_utc(),
        )?;
        let Some(update) = found else {
            return Ok(Install::Idle);
        };
        let version = update.version.clone();
        crate::applog::line(format!("downloading Orc Notes {version}"));
        let progress = app.clone();
        let mut downloaded = 0;
        let report = move |chunk, total| {
            downloaded += chunk;
            progress
                .state::<AppState>()
                .install()
                .progress(downloaded, total);
            let _ = progress.emit(PROGRESS_EVENT, Progress { downloaded, total });
        };
        #[cfg(windows)]
        {
            let bytes = update
                .download(report, || {})
                .await
                .map_err(failed("download"))?;
            *app.state::<Loaded>()
                .downloaded
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((update, bytes));
            crate::applog::line(format!(
                "downloaded Orc Notes {version}; a restart installs it"
            ));
            Ok(Install::Downloaded { version })
        }
        #[cfg(not(windows))]
        {
            update
                .download_and_install(report, || {})
                .await
                .map_err(failed("download or install"))?;
            crate::applog::line(format!(
                "installed Orc Notes {version}; waiting for a restart"
            ));
            Ok(Install::Installed { version })
        }
    }

    /// Starts the installer of the downloaded update, which updates the app
    /// and the CLI and opens the app again, and ends this process. It returns
    /// only when it couldn't, and the download then stays for another try, or
    /// when nothing is downloaded.
    #[cfg(windows)]
    pub fn install_downloaded<R: Runtime>(app: &AppHandle<R>) -> Result<(), CommandError> {
        let Some(loaded) = app.try_state::<Loaded>() else {
            return Ok(());
        };
        let downloaded = loaded
            .downloaded
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some((update, bytes)) = downloaded.as_ref() else {
            return Ok(());
        };
        crate::applog::line(format!("installing Orc Notes {}", update.version));
        update.install(bytes).map_err(|error| {
            crate::applog::line(format!("the installer didn't start: {}", diagnose(&error)));
            CommandError::new(
                "IO",
                format!(
                    "couldn't start the installer: {}",
                    explain(&error, "press Restart Orc Notes")
                ),
            )
        })
    }

    /// The updater plugin, built with the public key the app embeds.
    pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R, tauri_plugin_updater::Config> {
        tauri_plugin_updater::Builder::new()
            .pubkey(updates::UPDATER_PUBLIC_KEY)
            .build()
    }
}

/// Where the system package manager updates Orc Notes: no plugin, no release
/// source that reaches the network, and an install that refuses.
#[cfg(not(any(target_os = "macos", windows)))]
mod without_plugin {
    use super::Install;
    use crate::error::CommandError;
    use orcnotes_core::ErrorCode;
    use orcnotes_core::updates::{DELIVERY, Release, ReleaseSource};
    use tauri::{AppHandle, Runtime};

    /// A release source that never reaches the network. The core refuses a
    /// check before it asks one where the app has no updater, so this is
    /// never asked.
    pub struct NoReleaseSource;

    impl ReleaseSource for NoReleaseSource {
        fn latest(&self) -> orcnotes_core::Result<Release> {
            Err(orcnotes_core::Error::new(
                ErrorCode::UpdatesFromPackageManager,
                DELIVERY.no_updater_reason().unwrap_or_default(),
            ))
        }
    }

    /// Refuses: the app installs no release here.
    pub async fn install<R: Runtime>(_app: &AppHandle<R>) -> Result<Install, CommandError> {
        super::refuse_without_updater(DELIVERY).map(|()| Install::Idle)
    }
}
