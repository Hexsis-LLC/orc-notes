//! The OR Notes desktop app: a read-only view of what orchestrator agents
//! track (`docs/design/desktop-app.md`). The commands read through a
//! read-only store (ADR 0007); only the skill commands write, and only the
//! skill's file.

pub mod applog;
pub mod commands;
pub mod deep_link;
pub mod error;
pub mod ipc;
pub mod menu;
pub mod state;
pub mod versions;
pub mod watcher;

use state::AppState;
use tauri::{Emitter, Manager};
use tauri_plugin_deep_link::DeepLinkExt;

/// Starts the app and blocks until it quits. Closing the window hides it,
/// the Dock icon brings it back, and Quit exits (FR-020).
pub fn run() {
    let state = AppState::from_env().unwrap_or_else(|error| {
        // Without an app-data folder there's nothing to read; the commands
        // report the missing database at a placeholder path.
        eprintln!("[ornotes] {}", error.message);
        AppState::new(std::env::temp_dir().join("ornotes-missing"))
    });
    if applog::open(state.dir()).is_ok() {
        applog::line(format!(
            "OR Notes {} started; data folder {}",
            ornotes_core::VERSION,
            state.dir().display()
        ));
    }
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .menu(menu::build)
        .on_menu_event(|handle, event| menu::handle(handle, event.id().as_ref()))
        .on_window_event(|window, event| {
            // Closing the window hides it; the app keeps running (FR-020).
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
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
        .build(tauri::generate_context!())
        .expect("the OR Notes app failed to start");
    app.run(|handle, event| {
        // The Dock icon brings a hidden window back.
        if let tauri::RunEvent::Reopen { .. } = event {
            deep_link::show_main(handle);
        }
    });
}
