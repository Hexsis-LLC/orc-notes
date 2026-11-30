//! The app's updater (ADR 0011, release-homebrew FR-010): Tauri's updater
//! plugin, with the endpoint and public key the core names. The plugin's
//! requests run in Rust; the webview reaches no remote origin. It's the only
//! part of Orc Notes that reaches the network, and only through
//! [`orcnotes_core::updates::check`], while update checks are on, or when
//! the person asks Settings to install an update.

use crate::error::CommandError;
use crate::state::AppState;
use orcnotes_core::updates::{self, Release, ReleaseSource};
use orcnotes_core::{Error, ErrorCode};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_updater::UpdaterExt;

/// Managed once the app registers the updater plugin, so a build without it,
/// such as a test's mock app, refuses an update instead of failing to find
/// the plugin.
pub struct Loaded;

const NOT_LOADED: &str = "the updater isn't loaded in this build of Orc Notes";

fn loaded<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.try_state::<Loaded>().is_some()
}

/// The event that reports an install's download progress to Settings.
pub const PROGRESS_EVENT: &str = "update-progress";

/// `update-progress`'s payload: bytes downloaded so far, and the total when
/// the server says it.
#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub downloaded: usize,
    pub total: Option<u64>,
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
        let updater = self.app.updater().map_err(failed)?;
        let found = tauri::async_runtime::block_on(updater.check()).map_err(failed)?;
        // No update means the newest release is the one running.
        Ok(Release {
            version: found
                .map(|update| update.version)
                .unwrap_or_else(|| orcnotes_core::VERSION.to_owned()),
        })
    }
}

/// Checks for, downloads, verifies, and installs the newest release, and
/// returns its version, or `None` when this version is the newest. The
/// plugin refuses an update whose signature doesn't verify with the public
/// key. It never restarts the app: Settings asks the person to.
pub async fn install<R: Runtime>(app: &AppHandle<R>) -> Result<Option<String>, CommandError> {
    let failed = |error: tauri_plugin_updater::Error| {
        CommandError::new("IO", format!("couldn't install the update: {error}"))
    };
    if !loaded(app) {
        return Err(CommandError::new("IO", NOT_LOADED));
    }
    let updater = app.updater().map_err(failed)?;
    let found = updater.check().await.map_err(failed)?;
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
        return Ok(None);
    };
    let version = update.version.clone();
    let progress = app.clone();
    let mut downloaded = 0;
    update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk;
                let _ = progress.emit(PROGRESS_EVENT, Progress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(failed)?;
    crate::applog::line(format!(
        "installed Orc Notes {version}; waiting for a restart"
    ));
    Ok(Some(version))
}

/// The updater plugin, built with the public key the app embeds.
pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R, tauri_plugin_updater::Config> {
    tauri_plugin_updater::Builder::new()
        .pubkey(updates::UPDATER_PUBLIC_KEY)
        .build()
}
