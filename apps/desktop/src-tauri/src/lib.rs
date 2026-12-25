//! The Orc Notes desktop app: a read-only view of what orchestrator agents
//! track (`docs/design/desktop-app.md`). The commands read through a
//! read-only store (ADR 0007); only Orc Notes' own management writes: the
//! skill's file, the update settings, and the sync connection.

pub mod app_id;
pub mod applog;
pub mod close;
pub mod commands;
pub mod deep_link;
pub mod error;
pub mod ipc;
pub mod joined;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod menu;
pub mod navigation;
pub mod places;
pub mod state;
pub mod sync;
pub mod tray;
pub mod updater;
pub mod user_path;
pub mod versions;
pub mod watcher;
pub mod webkit;

use state::{AppState, Host};
use tauri::{Emitter, Manager};
use tauri_plugin_deep_link::DeepLinkExt;

/// Starts the app and blocks until it quits. Closing the window asks
/// whether to keep running or quit, or does what the person chose
/// (close-to-menu-bar), and Quit exits (FR-020).
pub fn run() {
    let state = AppState::from_env().unwrap_or_else(|error| {
        // Without an OS app-data folder there's nothing to read; the commands
        // report the missing database at a placeholder path.
        eprintln!("[orcnotes] {}", error.message);
        AppState::new(std::env::temp_dir().join("orcnotes-missing"), Host::System)
    });
    if applog::open(state.dir()).is_ok() {
        applog::line(format!(
            "Orc Notes {} started; data folder {}",
            orcnotes_core::VERSION,
            state.dir().display()
        ));
    }
    // Why the folder can't be used yet goes to the log too; the window says
    // it. `from_env` has just resolved it, so this doesn't again.
    if let Some(blocked) = state.blocked_now() {
        eprintln!("[orcnotes] {}: {}", blocked.code, blocked.message);
        applog::line(format!(
            "data folder blocked: {}: {}",
            blocked.code, blocked.message
        ));
    }
    let builder = tauri::Builder::default();
    // One running app on Linux: a second launch hands its arguments over the
    // session bus to this one, whose deep-link plugin routes any link, and
    // shows the window. It comes before any other plugin (ADR 0014). Windows
    // does the same through a window message.
    #[cfg(any(target_os = "linux", windows))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
        deep_link::second_launch(app)
    }));
    let builder = builder
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        // The webview loads only the app's own pages (ADR 0007).
        .plugin(navigation::plugin());
    // The updater: the only part of the app that reaches the network, in
    // Rust, never from the webview (ADR 0007, ADR 0011). On Linux the
    // app has none: the system package manager updates it (ADR 0014).
    #[cfg(any(target_os = "macos", windows))]
    let builder = if orcnotes_core::updates::ENABLED {
        builder
            .plugin(updater::plugin())
            .manage(updater::Loaded::default())
    } else {
        builder
    };
    // The app menu is macOS's; Linux would show it as a bar in the window.
    let builder = if menu::APP_MENU {
        builder.menu(menu::build)
    } else {
        builder
    };
    let app = builder
        .on_menu_event(|handle, event| menu::handle(handle, event.id().as_ref()))
        .on_window_event(|window, event| {
            // Closing the window does what the close behaviour says: ask in
            // the close prompt, keep running, or quit. It quits whatever the
            // setting where nothing could bring the window back, as on Linux
            // with no bar showing the tray icon (close-to-menu-bar FR-002,
            // FR-003; release-arch-linux FR-019).
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let behaviour = close::read(app.state::<AppState>().dir());
                let action = close::decide(behaviour, || close::can_keep_running_here(app));
                applog::line(format!("window close requested: {action:?}"));
                match action {
                    close::CloseAction::Ask => {
                        api.prevent_close();
                        let _ = window.set_focus();
                        let _ = app.emit(close::CLOSE_REQUESTED_EVENT, ());
                    }
                    close::CloseAction::Hide => {
                        api.prevent_close();
                        close::keep_running(app);
                    }
                    close::CloseAction::Quit => app.exit(0),
                }
            }
        })
        .setup(|app| {
            // The app builds its main window from its config, so it can give
            // WebKit's data a folder of its own on Linux (ADR 0014).
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == "main")
                .cloned()
                .ok_or("the app's config has no main window")?;
            let window = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?;
            let window = match state::webview_data_dir(app.state::<AppState>().dir()) {
                Some(dir) => window.data_directory(dir),
                None => window,
            };
            window.build()?;
            // The tray icon that brings the window back on Linux, and the
            // menu bar item on macOS (close-to-menu-bar FR-006). Without a
            // session bus Linux has none, and the app still runs: closing
            // the window then quits it, as no bar shows a tray (ADR 0014).
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            if let Err(error) = tray::build(app.handle()) {
                applog::line(format!("no tray icon: {error}"));
            }
            // macOS places the window controls in a unified toolbar band.
            #[cfg(target_os = "macos")]
            if let Some(window) = app.get_webview_window("main") {
                macos::unify_toolbar(&window)?;
                macos::allow_swipe_navigation(&window)?;
                // Debug builds measure the chrome once AppKit has laid it out.
                #[cfg(debug_assertions)]
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    let measured = window.clone();
                    let _ = window.run_on_main_thread(move || {
                        if let Ok(Some(chrome)) = macos::measure(&measured) {
                            let verdict = if chrome.centred() {
                                "centred"
                            } else {
                                "NOT CENTRED"
                            };
                            let line = format!("chrome (debug): {verdict} {chrome:?}");
                            eprintln!("[orcnotes] {line}");
                            applog::line(line);
                        }
                    });
                });
            }
            // Every commit, from the CLI or anywhere, reaches the views (ADR
            // 0008), and the sync worker follows a connect or a disconnect
            // made with the CLI (sync-service FR-013), and the sidebar and
            // Settings follow `orcnotes update checks`.
            let handle = app.handle().clone();
            let settings_handle = app.handle().clone();
            let updates_handle = app.handle().clone();
            let dir = app.state::<AppState>().dir().to_path_buf();
            let settings_dir = dir.clone();
            let sync = app.state::<AppState>().sync().clone();
            let database_sync = sync.clone();
            watcher::spawn(
                dir,
                move || {
                    // A worker waiting for the CLI to create or migrate the
                    // database holds the stream once it has (issue #214).
                    database_sync.database_changed();
                    let _ = handle.emit("data-changed", ());
                },
                move |held| {
                    if sync.settings_files_changed(&settings_dir, held) {
                        let _ = settings_handle.emit("sync-changed", ());
                    }
                },
                move || {
                    let _ = updates_handle.emit(updater::SETTINGS_CHANGED_EVENT, ());
                },
            );
            // The sync worker holds the live stream on a connected machine,
            // and tells Settings › Sync when what it knows changes
            // (sync-service FR-013).
            let handle = app.handle().clone();
            let state = app.state::<AppState>();
            state.sync().spawn(state.dir(), move || {
                let _ = handle.emit("sync-changed", ());
            });
            // The automatic update check: it asks only while update checks
            // are on, at most once a day, never beside a check by hand, and
            // only records what it found. On Linux nothing checks.
            #[cfg(any(target_os = "macos", windows))]
            if orcnotes_core::updates::ENABLED {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    loop {
                        let source = updater::AppReleaseSource::new(handle.clone());
                        // The sidebar and every open Settings show the check
                        // running, then reload what it found.
                        let tell = |event: updater::CheckEvent| {
                            let _ = handle.emit(event.name(), event.payload());
                        };
                        let checked = commands::automatic_check_telling(
                            &handle.state::<AppState>(),
                            &source,
                            time::OffsetDateTime::now_utc(),
                            &tell,
                        );
                        if let Err(error) = checked {
                            applog::line(format!(
                                "automatic update check failed: {}",
                                error.message
                            ));
                        }
                        std::thread::sleep(std::time::Duration::from_secs(60 * 60));
                    }
                });
            }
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
        .expect("the Orc Notes app failed to start");
    app.run(|_handle, _event| {
        // The Dock icon brings a hidden window back. Only macOS has a Dock
        // and this event.
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = _event {
            deep_link::show_main(_handle);
        }
    });
}
