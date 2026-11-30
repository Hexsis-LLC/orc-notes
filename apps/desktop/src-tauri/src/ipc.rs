//! The Tauri command wrappers: each takes the named arguments the contract
//! gives it and calls the plain function in `commands.rs`. They're async so
//! a read never blocks the window's main thread.

use crate::commands::{self, FilterArgs, ScopeArgs, SetupArgs, TargetArgs};
use crate::error::CommandResult;
use crate::state::AppState;
use tauri::State;

/// Every command the app registers, in the contract's order. The front end
/// pins the same list (ADR 0007): adding one needs review against the
/// read-only boundary.
pub const COMMANDS: [&str; 27] = [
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
    "reveal_data_folder",
    "data_move_record",
];

#[tauri::command(rename_all = "snake_case")]
pub async fn database_status(state: State<'_, AppState>) -> CommandResult {
    commands::database_status(&state)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn workspaces(state: State<'_, AppState>) -> CommandResult {
    commands::workspaces(&state)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn waiting_on_you(state: State<'_, AppState>) -> CommandResult {
    commands::waiting_on_you(&state)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn workspace(state: State<'_, AppState>, workspace: String) -> CommandResult {
    commands::workspace(&state, &workspace)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn entries(
    state: State<'_, AppState>,
    workspace: String,
    filter: Option<FilterArgs>,
) -> CommandResult {
    commands::entries(&state, &workspace, &filter.unwrap_or_default())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn map(
    state: State<'_, AppState>,
    workspace: String,
    scope: Option<ScopeArgs>,
) -> CommandResult {
    commands::map(&state, &workspace, &scope.unwrap_or_default())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn entry(state: State<'_, AppState>, workspace: String, entry: String) -> CommandResult {
    commands::entry(&state, &workspace, &entry)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn human_note(
    state: State<'_, AppState>,
    workspace: String,
    entry: String,
    version: Option<i64>,
) -> CommandResult {
    commands::human_note(&state, &workspace, &entry, version)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn history(
    state: State<'_, AppState>,
    workspace: String,
    entry: String,
) -> CommandResult {
    commands::history(&state, &workspace, &entry)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn version(
    state: State<'_, AppState>,
    workspace: String,
    entry: String,
    version: i64,
) -> CommandResult {
    commands::version(&state, &workspace, &entry, version)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn compare(
    state: State<'_, AppState>,
    workspace: String,
    entry: String,
    from: i64,
    to: i64,
) -> CommandResult {
    commands::compare(&state, &workspace, &entry, from, to)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn activity(
    state: State<'_, AppState>,
    workspace: String,
    session: Option<String>,
    before: Option<i64>,
) -> CommandResult {
    commands::activity(&state, &workspace, session.as_deref(), before)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn session_log(
    state: State<'_, AppState>,
    workspace: String,
    session: String,
    before: Option<i64>,
) -> CommandResult {
    commands::session_log(&state, &workspace, &session, before)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn machine_instructions(state: State<'_, AppState>) -> CommandResult {
    commands::machine_instructions(&state)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn workspace_instructions(
    state: State<'_, AppState>,
    workspace: String,
) -> CommandResult {
    commands::workspace_instructions(&state, &workspace)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn build_reference(target: TargetArgs) -> CommandResult {
    commands::build_reference(&target)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn resolve_reference(state: State<'_, AppState>, reference: String) -> CommandResult {
    commands::resolve_reference(&state, &reference)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn setup_prompt(options: SetupArgs) -> CommandResult {
    commands::setup_prompt(&options)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn app_versions(state: State<'_, AppState>) -> CommandResult {
    commands::app_versions(&state)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn skill_install(state: State<'_, AppState>, harness: String) -> CommandResult {
    let result = commands::skill_install(&state, &harness);
    if result.is_ok() {
        crate::applog::line(format!("installed the {harness} skill"));
    }
    result
}

#[tauri::command(rename_all = "snake_case")]
pub async fn skill_update(state: State<'_, AppState>, harness: String) -> CommandResult {
    let result = commands::skill_update(&state, &harness);
    if result.is_ok() {
        crate::applog::line(format!("updated the {harness} skill"));
    }
    result
}

#[tauri::command(rename_all = "snake_case")]
pub async fn skill_remove(state: State<'_, AppState>, harness: String) -> CommandResult {
    let result = commands::skill_remove(&state, &harness);
    if result.is_ok() {
        crate::applog::line(format!("removed the {harness} skill"));
    }
    result
}

#[tauri::command(rename_all = "snake_case")]
pub async fn update_status(state: State<'_, AppState>) -> CommandResult {
    commands::update_status(&state)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_update_check(state: State<'_, AppState>, enabled: bool) -> CommandResult {
    let result = commands::set_update_check(&state, enabled);
    if result.is_ok() {
        crate::applog::line(format!(
            "turned update checks {}",
            if enabled { "on" } else { "off" }
        ));
    }
    result
}

#[tauri::command(rename_all = "snake_case")]
pub async fn check_for_updates(state: State<'_, AppState>) -> CommandResult {
    commands::check_for_updates(&state)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reveal_data_folder(state: State<'_, AppState>) -> CommandResult {
    commands::reveal_data_folder(&state)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn data_move_record(state: State<'_, AppState>) -> CommandResult {
    commands::data_move_record(&state)
}

/// The invoke handler for every command in [`COMMANDS`].
pub fn handler<R: tauri::Runtime>() -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static
{
    tauri::generate_handler![
        database_status,
        workspaces,
        waiting_on_you,
        workspace,
        entries,
        map,
        entry,
        human_note,
        history,
        version,
        compare,
        activity,
        session_log,
        machine_instructions,
        workspace_instructions,
        build_reference,
        resolve_reference,
        setup_prompt,
        app_versions,
        skill_install,
        skill_update,
        skill_remove,
        update_status,
        set_update_check,
        check_for_updates,
        reveal_data_folder,
        data_move_record,
    ]
}
