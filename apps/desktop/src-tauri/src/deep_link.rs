//! Deep links (ADR 0009, FR-017): macOS opens `orcnotes://` references in the
//! app. The app brings its window forward and emits `open-reference`, and the
//! front end routes the reference through the core's `resolve_reference`, as
//! the Open reference field does. The front end also reads the launch URL
//! itself, since an event emitted during setup arrives before it listens.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, Url};

/// The event the front end routes a reference from.
pub const EVENT: &str = "open-reference";

/// `open-reference`'s payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OpenReference {
    pub reference: String,
}

/// The `orcnotes://` references among the URLs macOS opened, as text, and any
/// old `ornotes://` one, which the front end rewrites and explains (rename
/// track FR-007).
pub fn references(urls: &[Url]) -> Vec<String> {
    use orcnotes_core::names::{SCHEME, legacy};
    urls.iter()
        .filter(|url| url.scheme() == SCHEME || url.scheme() == legacy::SCHEME)
        .map(Url::to_string)
        .collect()
}

/// Shows and focuses the main window, with the Dock icon back on macOS
/// first, after closing it kept the app running in the menu bar alone
/// (close-to-menu-bar FR-007).
pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    crate::close::set_dock_icon(app, true);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// What the running app does when it's launched again (Linux and Windows):
/// the deep-link plugin has already routed any link the launch carried,
/// through [`open`], so it brings the window forward, even when it's hidden
/// (release-arch-linux FR-009).
pub fn second_launch<R: Runtime>(app: &AppHandle<R>) {
    crate::applog::line("launched again; showing the window");
    show_main(app);
}

/// Brings the window forward and emits `open-reference` for each reference.
pub fn open<R: Runtime>(app: &AppHandle<R>, urls: &[Url]) {
    let references = references(urls);
    if references.is_empty() {
        return;
    }
    show_main(app);
    crate::applog::line(format!("opened {} deep link(s)", references.len()));
    for reference in references {
        let _ = app.emit(EVENT, OpenReference { reference });
    }
}
