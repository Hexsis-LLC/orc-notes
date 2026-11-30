//! The app's updater (ADR 0011): Tauri's updater plugin, registered only
//! while `orcnotes_core::updates::ENABLED` is on, which it isn't until the
//! release track. Until then the plugin never loads and nothing here reaches
//! the network.

use orcnotes_core::updates::{self, Release, ReleaseSource};
use orcnotes_core::{Error, ErrorCode};

/// Where the app finds releases: the updater plugin's check, which the
/// release track wires in when it turns updates on. Until then a check never
/// gets this far ([`updates::check`] returns `Disabled` first), and asking it
/// directly says why.
pub struct AppReleaseSource;

impl ReleaseSource for AppReleaseSource {
    fn latest(&self) -> orcnotes_core::Result<Release> {
        Err(Error::new(
            ErrorCode::InvalidInput,
            updates::DISABLED_REASON,
        ))
    }
}

/// The updater plugin, built with the release track's public key, for the
/// app to register only while updates are on.
pub fn plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R, tauri_plugin_updater::Config> {
    tauri_plugin_updater::Builder::new()
        .pubkey(updates::UPDATER_PUBLIC_KEY)
        .build()
}
