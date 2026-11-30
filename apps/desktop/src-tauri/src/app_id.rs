//! The window's app ID on Linux (ADR 0014). The compositor and the launcher
//! match a window to its desktop file by its Wayland app ID, and the package's
//! desktop file is `com.hexsis.orcnotes.desktop`. GTK 3 takes the app ID from
//! the program name, which is the binary's name, `orc-notes`, unless the app
//! sets it. So `main` sets the program name to the identifier before GTK
//! starts. Tauri's `enableGTKAppId` registers the identifier on the session bus,
//! but leaves the window's app ID at the binary's name, so the app doesn't use
//! it.

/// The program name, and so the Wayland app ID, the app sets on Linux.
pub const APP_ID: &str = orcnotes_core::names::IDENTIFIER;
