//! The OR Notes desktop app: a read-only view of what orchestrator agents
//! track (`docs/design/desktop-app.md`). The commands read through a
//! read-only store (ADR 0007); only the skill commands write, and only the
//! skill's file.

pub mod commands;
pub mod error;
pub mod ipc;
pub mod state;
pub mod versions;

use state::AppState;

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
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .invoke_handler(ipc::handler())
        .run(tauri::generate_context!())
        .expect("the OR Notes app failed to start");
}
