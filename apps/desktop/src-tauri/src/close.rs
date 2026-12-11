//! Closing the main window (close-to-menu-bar, issue #192). The person picks
//! what closing does in Settings › General, or in the close prompt: ask
//! every time, keep Orc Notes running in the menu bar (the tray on Linux),
//! or quit. The choice lives in `window.json` in the data folder, the app's
//! alone. Keeping running needs the app's own icon to bring the window
//! back: the menu bar item on macOS, where the Dock icon hides with the
//! window, and on Linux the tray icon while a bar hosts it, checked at each
//! close. If the icon couldn't be built at launch, or no bar hosts it,
//! closing quits whatever the setting, so the window is never left where
//! nothing can bring it back (release-arch-linux FR-019).
//!
//! Quitting never passes through here: ⌘Q, Ctrl+Q, the tray's Quit, and the
//! update's Restart end the app without a close request.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The setting's file in the data folder.
pub const FILE: &str = "window.json";

/// The event that asks the front end to show the close prompt.
pub const CLOSE_REQUESTED_EVENT: &str = "close-requested";

/// The event that tells every open Settings the close behaviour changed.
pub const CHANGED_EVENT: &str = "close-behaviour-changed";

/// What closing the main window does, as the person set it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseBehaviour {
    /// Ask every time, in the close prompt. The default.
    #[default]
    Ask,
    /// Hide the window and keep running in the menu bar or the tray.
    KeepRunning,
    /// Quit the app.
    Quit,
}

impl CloseBehaviour {
    /// The behaviour a stored or sent value names, if it names one.
    pub fn parse(value: &str) -> Option<CloseBehaviour> {
        match value {
            "ask" => Some(CloseBehaviour::Ask),
            "keep_running" => Some(CloseBehaviour::KeepRunning),
            "quit" => Some(CloseBehaviour::Quit),
            _ => None,
        }
    }
}

/// An answer to the close prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    KeepRunning,
    Quit,
}

impl Choice {
    /// The answer a sent value names, if it names one.
    pub fn parse(value: &str) -> Option<Choice> {
        match value {
            "keep_running" => Some(Choice::KeepRunning),
            "quit" => Some(Choice::Quit),
            _ => None,
        }
    }

    /// The setting that remembers this answer.
    pub fn behaviour(self) -> CloseBehaviour {
        match self {
            Choice::KeepRunning => CloseBehaviour::KeepRunning,
            Choice::Quit => CloseBehaviour::Quit,
        }
    }
}

/// What one close request does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    /// Keep the window open and show the close prompt.
    Ask,
    /// Hide the window; the app keeps running.
    Hide,
    /// Quit the app.
    Quit,
}

/// What a close request does, from the setting and whether the window can
/// be kept running. `can_keep_running` is asked only when the setting could
/// keep it, so `quit` never waits on the session bus.
pub fn decide(behaviour: CloseBehaviour, can_keep_running: impl FnOnce() -> bool) -> CloseAction {
    match behaviour {
        CloseBehaviour::Quit => CloseAction::Quit,
        _ if !can_keep_running() => CloseAction::Quit,
        CloseBehaviour::KeepRunning => CloseAction::Hide,
        CloseBehaviour::Ask => CloseAction::Ask,
    }
}

/// What the close prompt's answer does: Quit quits, and Keep running hides
/// the window only if it can still be kept running when the answer comes,
/// and quits otherwise, as a close does with nothing to bring the window
/// back. `can_keep_running` is asked only for Keep running.
pub fn answer(choice: Choice, can_keep_running: impl FnOnce() -> bool) -> CloseAction {
    match choice {
        Choice::KeepRunning if can_keep_running() => CloseAction::Hide,
        Choice::KeepRunning | Choice::Quit => CloseAction::Quit,
    }
}

/// Whether the window can be kept running: only while `has_icon`, the app's
/// own menu bar item or tray icon, exists, since the Dock icon hides with
/// the window; and on Linux only while `host_registered` says a bar shows
/// the tray icon. The host is looked for only on Linux with the icon built.
pub fn can_keep_running(
    linux: bool,
    has_icon: bool,
    host_registered: impl FnOnce() -> bool,
) -> bool {
    has_icon && (!linux || host_registered())
}

/// [`can_keep_running`] on this machine, now.
pub fn can_keep_running_here<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    can_keep_running(
        cfg!(target_os = "linux"),
        has_icon(app),
        crate::tray::host_registered,
    )
}

/// Whether the menu bar item or the tray icon was built at launch.
fn has_icon<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    return app.tray_by_id(crate::tray::ID).is_some();
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = app;
        false
    }
}

/// The setting's file in the data folder `dir`.
pub fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    on_close: CloseBehaviour,
}

/// The setting stored in `dir`, or why it can't be read. A missing file or
/// field is the default, `ask`.
pub fn read_checked(dir: &Path) -> Result<CloseBehaviour, String> {
    let path = path(dir);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice::<Stored>(&bytes)
            .map(|stored| stored.on_close)
            .map_err(|error| format!("{} isn't valid ({error})", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(CloseBehaviour::Ask),
        Err(error) => Err(format!("couldn't read {}: {error}", path.display())),
    }
}

/// The setting stored in `dir`. A file that can't be read, isn't valid, or
/// names no behaviour counts as `ask`, and the log says why, so a damaged
/// file never hides the window or quits the app unasked.
pub fn read(dir: &Path) -> CloseBehaviour {
    read_checked(dir).unwrap_or_else(|why| {
        crate::applog::line(format!("close behaviour read as ask: {why}"));
        CloseBehaviour::Ask
    })
}

/// Stores `behaviour` in `dir`, replacing the file whole.
pub fn write(dir: &Path, behaviour: CloseBehaviour) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut text = serde_json::to_string_pretty(&Stored {
        on_close: behaviour,
    })
    .map_err(std::io::Error::other)?;
    text.push('\n');
    orcnotes_core::whole_file::replace(&path(dir), text.as_bytes())
}

/// Whether the Dock shows the app's icon. macOS only has a Dock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockIcon {
    Shown,
    Hidden,
}

/// The Dock icon while the window is shown or hidden: shown with the window,
/// and hidden while the app keeps running in the menu bar alone.
pub fn dock_icon(window_shown: bool) -> DockIcon {
    if window_shown {
        DockIcon::Shown
    } else {
        DockIcon::Hidden
    }
}

/// Puts the Dock icon in the state [`dock_icon`] gives. Nothing off macOS.
pub fn set_dock_icon<R: tauri::Runtime>(app: &tauri::AppHandle<R>, window_shown: bool) {
    #[cfg(target_os = "macos")]
    {
        let policy = match dock_icon(window_shown) {
            DockIcon::Shown => tauri::ActivationPolicy::Regular,
            DockIcon::Hidden => tauri::ActivationPolicy::Accessory,
        };
        let _ = app.set_activation_policy(policy);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, window_shown);
}

/// Hides the main window and keeps the app running: in the menu bar alone
/// on macOS, with the Dock icon hidden, and in the tray on Linux.
pub fn keep_running<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    set_dock_icon(app, false);
}
