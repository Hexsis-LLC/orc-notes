//! The OR Notes desktop app: a read-only view of what orchestrator agents
//! track (`docs/design/desktop-app.md`). The commands read through a
//! read-only store (ADR 0007); only the skill commands write, and only the
//! skill's file.

pub mod commands;
pub mod deep_link;
pub mod error;
pub mod ipc;
pub mod state;
pub mod versions;
pub mod watcher;

use state::AppState;
use tauri::{Emitter, Manager};
use tauri_plugin_deep_link::DeepLinkExt;

/// Starts the app and blocks until it quits.
pub fn run() {
    let state = AppState::from_env().unwrap_or_else(|error| {
        // Without an app-data folder there's nothing to read; the commands
        // report the missing database at a placeholder path.
        eprintln!("[ornotes] {}", error.message);
        AppState::new(std::env::temp_dir().join("ornotes-missing"))
    });
    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // Every commit, from the CLI or anywhere, reaches the views (ADR 0008).
            let handle = app.handle().clone();
            let dir = app.state::<AppState>().dir().to_path_buf();
            watcher::spawn(dir, move || {
                let _ = handle.emit("data-changed", ());
            });
            // The reference that launched the app, then each one opened later
            // (ADR 0009).
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                deep_link::open(app.handle(), &urls);
            }
            let handle = app.handle().clone();
            app.deep_link()
                .on_open_url(move |event| deep_link::open(&handle, &event.urls()));
            Ok(())
        })
        .manage(state)
        .invoke_handler(ipc::handler())
        .run(tauri::generate_context!())
        .expect("the OR Notes app failed to start");
}
