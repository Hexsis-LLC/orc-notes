//! Builds the app's context and its command manifest (ADR 0007): tauri-build
//! generates an `allow-<command>` permission for each command here, and
//! `capabilities/default.json` grants exactly these to the main window.
//! `tests/boundary.rs` pins this list against `ipc::COMMANDS`.

const COMMANDS: &[&str] = &[
    "database_status",
    "workspaces",
    "waiting_on_you",
    "workspace",
    "entries",
    "map",
    "entry",
    "human_note",
    "history",
    "version",
    "compare",
    "activity",
    "session_log",
    "session_overview",
    "harnesses",
    "machine_instructions",
    "workspace_instructions",
    "build_reference",
    "resolve_reference",
    "setup_prompt",
    "app_versions",
    "skill_install",
    "skill_update",
    "skill_remove",
    "update_status",
    "set_update_check",
    "check_for_updates",
    "install_update",
    "restart_app",
    "reveal_data_folder",
    "data_move_record",
    "platform",
    "quit_app",
    "sync_status",
    "sync_connect",
    "sync_disconnect",
    "other_machines",
    "sync_now",
    "workspace_delete_preview",
    "workspace_delete",
    "close_behaviour",
    "set_close_behaviour",
    "answer_close",
];

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("tauri-build failed");
}
