//! The Tauri command wrappers: each takes the named arguments the contract
//! gives it and calls the plain function in `commands.rs`. They're async so
//! a read never blocks the window's main thread.

use crate::commands::{self, FilterArgs, ScopeArgs, SetupArgs, TargetArgs};
use crate::error::{CommandError, CommandResult};
use crate::joined::Before;
use crate::state::AppState;
use crate::updater::{self, Install};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

/// Every command the app registers, in the contract's order. The front end
/// pins the same list (ADR 0007): adding one needs review against the
/// read-only boundary.
pub const COMMANDS: [&str; 43] = [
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
pub async fn workspace(
    state: State<'_, AppState>,
    machine: Option<String>,
    workspace: String,
) -> CommandResult {
    commands::owned(
        &state,
        machine.as_deref(),
        commands::workspace(&state, machine.as_deref(), &workspace),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn entries(
    state: State<'_, AppState>,
    machine: Option<String>,
    workspace: String,
    filter: Option<FilterArgs>,
) -> CommandResult {
    commands::owned(
        &state,
        machine.as_deref(),
        commands::entries(
            &state,
            machine.as_deref(),
            &workspace,
            &filter.unwrap_or_default(),
        ),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn map(
    state: State<'_, AppState>,
    machine: Option<String>,
    workspace: String,
    scope: Option<ScopeArgs>,
) -> CommandResult {
    commands::owned(
        &state,
        machine.as_deref(),
        commands::map(
            &state,
            machine.as_deref(),
            &workspace,
            &scope.unwrap_or_default(),
        ),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn entry(
    state: State<'_, AppState>,
    machine: Option<String>,
    workspace: String,
    entry: String,
) -> CommandResult {
    commands::owned(
        &state,
        machine.as_deref(),
        commands::entry(&state, machine.as_deref(), &workspace, &entry),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn human_note(
    state: State<'_, AppState>,
    machine: Option<String>,
    workspace: String,
    entry: String,
    version: Option<i64>,
) -> CommandResult {
    commands::owned(
        &state,
        machine.as_deref(),
        commands::human_note(&state, machine.as_deref(), &workspace, &entry, version),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn history(
    state: State<'_, AppState>,
    machine: Option<String>,
    workspace: String,
    entry: String,
) -> CommandResult {
    commands::owned(
        &state,
        machine.as_deref(),
        commands::history(&state, machine.as_deref(), &workspace, &entry),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn version(
    state: State<'_, AppState>,
    machine: Option<String>,
    workspace: String,
    entry: String,
    version: i64,
) -> CommandResult {
    commands::owned(
        &state,
        machine.as_deref(),
        commands::version(&state, machine.as_deref(), &workspace, &entry, version),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn compare(
    state: State<'_, AppState>,
    machine: Option<String>,
    workspace: String,
    entry: String,
    from: i64,
    to: i64,
) -> CommandResult {
    commands::owned(
        &state,
        machine.as_deref(),
        commands::compare(&state, machine.as_deref(), &workspace, &entry, from, to),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn activity(
    state: State<'_, AppState>,
    machine: Option<String>,
    workspace: String,
    session: Option<String>,
    before: Option<Before>,
) -> CommandResult {
    commands::owned(
        &state,
        machine.as_deref(),
        commands::activity(
            &state,
            machine.as_deref(),
            &workspace,
            session.as_deref(),
            before.as_ref(),
        ),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn session_log(
    state: State<'_, AppState>,
    machine: Option<String>,
    workspace: String,
    session: String,
    before: Option<i64>,
) -> CommandResult {
    commands::owned(
        &state,
        machine.as_deref(),
        commands::session_log(&state, machine.as_deref(), &workspace, &session, before),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn session_overview(
    state: State<'_, AppState>,
    machine: Option<String>,
    workspace: String,
    session: String,
) -> CommandResult {
    commands::owned(
        &state,
        machine.as_deref(),
        commands::session_overview(&state, machine.as_deref(), &workspace, &session),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn harnesses(state: State<'_, AppState>) -> CommandResult {
    commands::harnesses(&state)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn machine_instructions(state: State<'_, AppState>) -> CommandResult {
    commands::machine_instructions(&state)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn workspace_instructions(
    state: State<'_, AppState>,
    machine: Option<String>,
    workspace: String,
) -> CommandResult {
    commands::owned(
        &state,
        machine.as_deref(),
        commands::workspace_instructions(&state, machine.as_deref(), &workspace),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn build_reference(
    state: State<'_, AppState>,
    machine: Option<String>,
    target: TargetArgs,
) -> CommandResult {
    commands::build_reference(&state, machine.as_deref(), &target)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn resolve_reference(
    state: State<'_, AppState>,
    reference: String,
    written_on: Option<String>,
) -> CommandResult {
    commands::resolve_reference(&state, &reference, written_on.as_deref())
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
pub async fn set_update_check<R: Runtime>(app: AppHandle<R>, enabled: bool) -> CommandResult {
    let result = commands::set_update_check(&app.state::<AppState>(), enabled);
    if result.is_ok() {
        // The sidebar's offer, and every other Settings, follow the switch.
        let _ = app.emit(updater::SETTINGS_CHANGED_EVENT, ());
        crate::applog::line(format!(
            "turned update checks {}",
            if enabled { "on" } else { "off" }
        ));
    }
    result
}

/// Checks for a newer release through the updater plugin, on a blocking
/// thread, since the check waits on the network. While another check is
/// asking, it asks nothing and answers `{outcome: "checking"}`.
#[tauri::command(rename_all = "snake_case")]
pub async fn check_for_updates<R: Runtime>(app: AppHandle<R>) -> CommandResult {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(any(target_os = "macos", windows))]
        let source = updater::AppReleaseSource::new(app.clone());
        #[cfg(not(any(target_os = "macos", windows)))]
        let source = updater::NoReleaseSource;
        // Every window, not only the one that asked, shows the check running,
        // then reloads what it found.
        let tell = |event: updater::CheckEvent| {
            let _ = app.emit(event.name(), event.payload());
        };
        commands::check_for_updates_telling(&app.state::<AppState>(), &source, &tell)
    })
    .await
    .map_err(|error| CommandError::new("IO", error.to_string()))?
}

/// Downloads, verifies, and installs the newest release while update checks
/// are on (release-homebrew FR-010, FR-011), reporting progress as
/// `update-progress`, and returns `{installed, downloaded}`: its version in
/// `installed`, or on Windows, where a restart installs it, in `downloaded`;
/// both null when this version is the newest. It never restarts the app.
#[tauri::command(rename_all = "snake_case")]
pub async fn install_update<R: Runtime>(app: AppHandle<R>) -> CommandResult {
    updater::refuse_without_updater(orcnotes_core::updates::DELIVERY)?;
    let status = commands::update_status(&app.state::<AppState>())?;
    if let Some(reason) = status["reason"].as_str() {
        return Err(CommandError::new("UPDATES_OFF", reason));
    }
    app.state::<AppState>().install().begin()?;
    // Every open Settings, not only the one that asked, drops a failure it
    // shows from an earlier install.
    let _ = app.emit(updater::STARTED_EVENT, ());
    let install = updater::install(&app).await;
    let installs = app.state::<AppState>();
    let error = match &install {
        Ok(install) => {
            installs.install().finish(install.clone());
            None
        }
        Err(error) => {
            installs.install().fail();
            Some(error.message.clone())
        }
    };
    let (installed, downloaded) = match &install {
        Ok(Install::Installed { version }) => (Some(version), None),
        Ok(Install::Downloaded { version }) => (None, Some(version)),
        _ => (None, None),
    };
    // Every open Settings, not only the one that asked, reloads the status.
    let _ = app.emit(
        updater::FINISHED_EVENT,
        json!({ "installed": installed, "downloaded": downloaded, "error": error }),
    );
    let answer = json!({ "installed": installed, "downloaded": downloaded });
    install.map(|_| answer)
}

/// Restarts the app, when the person asks after an update installed. On
/// Windows it installs the downloaded update instead: the installer closes
/// the app, updates it, and opens it again. It refuses only when the
/// installer can't start, and the app then keeps running.
#[tauri::command(rename_all = "snake_case")]
pub fn restart_app<R: Runtime>(app: AppHandle<R>) -> CommandResult {
    #[cfg(windows)]
    updater::install_downloaded(&app)?;
    crate::applog::line("restarting after an update");
    app.restart()
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reveal_data_folder(state: State<'_, AppState>) -> CommandResult {
    commands::reveal_data_folder(&state)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn data_move_record(state: State<'_, AppState>) -> CommandResult {
    commands::data_move_record(&state)
}

/// The platform the app runs on, which picks its shortcuts and its Settings
/// rows (release-arch-linux FR-007, FR-008).
#[tauri::command(rename_all = "snake_case")]
pub fn platform() -> CommandResult {
    Ok(commands::platform())
}

/// Quits the app, for Ctrl+Q where there is no app menu, as on Linux
/// (release-arch-linux FR-008). It ends Orc Notes itself and changes no work.
#[tauri::command(rename_all = "snake_case")]
pub fn quit_app<R: Runtime>(app: AppHandle<R>) {
    crate::applog::line("quitting");
    app.exit(0);
}

/// The close behaviour and whether the window can be kept running now. On
/// Linux that asks the session bus for a tray host, so it runs on a
/// blocking thread (close-to-menu-bar FR-011).
#[tauri::command(rename_all = "snake_case")]
pub async fn close_behaviour<R: Runtime>(app: AppHandle<R>) -> CommandResult {
    let can_keep_running = keep_running_check(&app).await;
    commands::close_behaviour(&app.state::<AppState>(), can_keep_running)
}

/// Sets the close behaviour from Settings › General, and tells every open
/// Settings (close-to-menu-bar FR-009, FR-010).
#[tauri::command(rename_all = "snake_case")]
pub async fn set_close_behaviour<R: Runtime>(app: AppHandle<R>, on_close: String) -> CommandResult {
    let can_keep_running = keep_running_check(&app).await;
    let result =
        commands::set_close_behaviour(&app.state::<AppState>(), &on_close, can_keep_running);
    if result.is_ok() {
        let _ = app.emit(crate::close::CHANGED_EVENT, ());
        crate::applog::line(format!("close behaviour set to {on_close}"));
    }
    result
}

/// The close prompt's answer: remembers it when asked, then hides the
/// window to keep running, or quits (close-to-menu-bar FR-005). Keep running
/// checks again that something brings the window back, since a bar may have
/// gone while the prompt was open, and quits if nothing does, as a close
/// does then.
#[tauri::command(rename_all = "snake_case")]
pub async fn answer_close<R: Runtime>(
    app: AppHandle<R>,
    choice: String,
    remember: bool,
) -> CommandResult {
    let chosen = commands::answer_close(&app.state::<AppState>(), &choice, remember)?;
    crate::applog::line(format!(
        "close prompt answered {choice}{}",
        if remember { ", remembered" } else { "" }
    ));
    if remember {
        let _ = app.emit(crate::close::CHANGED_EVENT, ());
    }
    let can_keep_running = match chosen {
        crate::close::Choice::KeepRunning => keep_running_check(&app).await,
        crate::close::Choice::Quit => false,
    };
    match crate::close::answer(chosen, || can_keep_running) {
        crate::close::CloseAction::Hide => crate::close::keep_running(&app),
        _ => {
            if chosen == crate::close::Choice::KeepRunning {
                crate::applog::line("nothing brings the window back, so keep running quits");
            }
            app.exit(0);
        }
    }
    Ok(json!(null))
}

/// Whether the window can be kept running now, asked on a blocking thread.
async fn keep_running_check<R: Runtime>(app: &AppHandle<R>) -> bool {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || crate::close::can_keep_running_here(&app))
        .await
        .unwrap_or(false)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn sync_status(state: State<'_, AppState>) -> CommandResult {
    commands::sync_status(&state)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn other_machines(state: State<'_, AppState>) -> CommandResult {
    commands::other_machines(&state)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn sync_now<R: Runtime>(app: AppHandle<R>) -> CommandResult {
    tauri::async_runtime::spawn_blocking(move || {
        let result = commands::sync_now(&app.state::<AppState>());
        if result.is_ok() {
            crate::applog::line("synced now");
            // The views of the other machines read what it applied.
            let _ = app.emit("sync-changed", ());
        }
        result
    })
    .await
    .map_err(|error| CommandError::new("IO", error.to_string()))?
}

/// Connects this machine to the sync service, on a blocking thread, since
/// the connect waits on the network.
#[tauri::command(rename_all = "snake_case")]
pub async fn sync_connect<R: Runtime>(
    app: AppHandle<R>,
    url: String,
    token: String,
    workspaces: Vec<String>,
    machine: orcnotes_core::sync::snapshot::MachineShare,
    renumber: Vec<orcnotes_core::instruction::Renumbered>,
    abandon_deletes: Option<Vec<String>>,
) -> CommandResult {
    tauri::async_runtime::spawn_blocking(move || {
        let result = commands::sync_connect(
            &app.state::<AppState>(),
            &url,
            &token,
            workspaces,
            machine,
            renumber,
            &abandon_deletes.unwrap_or_default(),
        );
        if result.is_ok() {
            crate::applog::line(format!("connected to the sync service at {url}"));
        }
        result
    })
    .await
    .map_err(|error| CommandError::new("IO", error.to_string()))?
}

#[tauri::command(rename_all = "snake_case")]
pub async fn sync_disconnect(
    state: State<'_, AppState>,
    reason: String,
    abandon_deletes: Option<Vec<String>>,
) -> CommandResult {
    let result = commands::sync_disconnect(&state, &reason, &abandon_deletes.unwrap_or_default());
    if result.is_ok() {
        crate::applog::line("disconnected from the sync service");
    }
    result
}

/// What deleting a workspace would remove, through the read-only store.
#[tauri::command(rename_all = "snake_case")]
pub async fn workspace_delete_preview(
    state: State<'_, AppState>,
    workspace: String,
    machine: Option<String>,
) -> CommandResult {
    commands::workspace_delete_preview(&state, machine.as_deref(), &workspace)
}

/// Deletes a workspace once `confirm` is its name, on a blocking thread,
/// since the delete's checkpoint may wait for readers.
#[tauri::command(rename_all = "snake_case")]
pub async fn workspace_delete<R: Runtime>(
    app: AppHandle<R>,
    workspace: String,
    confirm: String,
) -> CommandResult {
    tauri::async_runtime::spawn_blocking(move || {
        let result = commands::workspace_delete(&app.state::<AppState>(), &workspace, &confirm);
        if result.is_ok() {
            crate::applog::line(format!("deleted the workspace {workspace}"));
        }
        result
    })
    .await
    .map_err(|error| CommandError::new("IO", error.to_string()))?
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
        session_overview,
        harnesses,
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
        install_update,
        restart_app,
        reveal_data_folder,
        data_move_record,
        platform,
        quit_app,
        sync_status,
        sync_connect,
        sync_disconnect,
        other_machines,
        sync_now,
        workspace_delete_preview,
        workspace_delete,
        close_behaviour,
        set_close_behaviour,
        answer_close,
    ]
}
