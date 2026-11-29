//! The OR Notes desktop app: a read-only view of what orchestrator agents
//! track. Phase 1 opens an empty window; the commands, the read-only store,
//! live updates, and deep links arrive in later phases (see
//! `docs/design/desktop-app.md`).

/// Starts the app and blocks until it quits.
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("the OR Notes app failed to start");
}
