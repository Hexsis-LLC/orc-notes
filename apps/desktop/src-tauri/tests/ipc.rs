//! The commands through Tauri's IPC, in a mock app: each registered name
//! takes the contract's named arguments, and a failure arrives as the
//! contract's error object.

mod support;

use orcnotes_desktop::ipc;
use serde_json::{Value, json};
use tauri::test::{
    INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
};
use tauri::webview::InvokeRequest;

// The app's own pages' address, which Tauri serves differently on Windows.
// A command from any other address is refused.
const APP_URL: &str = if cfg!(windows) {
    "http://tauri.localhost"
} else {
    "tauri://localhost"
};

fn webview(
    state: orcnotes_desktop::state::AppState,
) -> (tauri::App<MockRuntime>, tauri::WebviewWindow<MockRuntime>) {
    // On Linux, Tauri puts a webview's data in the app-data folder unless it
    // is given one, which would reach the real folder, so it gets the test's.
    let webview_data = state.dir().join("webview");
    let app = mock_builder()
        .manage(state)
        .invoke_handler(ipc::handler())
        .build(mock_context(noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .data_directory(webview_data)
        .build()
        .unwrap();
    (app, webview)
}

fn invoke(
    webview: &tauri::WebviewWindow<MockRuntime>,
    cmd: &str,
    body: Value,
) -> Result<Value, Value> {
    get_ipc_response(
        webview,
        InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: APP_URL.parse().unwrap(),
            body: tauri::ipc::InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|response| response.deserialize::<Value>().unwrap())
}

mod given_a_seeded_workspace_in_a_mock_app {
    use super::*;

    #[test]
    fn when_entry_is_invoked_with_its_named_arguments_then_it_returns_the_entry() {
        let seeded = support::seeded();
        let (_app, webview) = webview(seeded.state);
        let shown = invoke(&webview, "entry", json!({"workspace": "ws", "entry": "e2"})).unwrap();
        assert_eq!(shown["entry"]["title"], "Build it");
    }

    #[test]
    fn when_entries_is_invoked_with_a_filter_then_only_matches_come() {
        let seeded = support::seeded();
        let (_app, webview) = webview(seeded.state);
        let listed = invoke(
            &webview,
            "entries",
            json!({"workspace": "ws", "filter": {"needs_human": true}}),
        )
        .unwrap();
        assert_eq!(listed["entries"][0]["id"], "e1");
    }

    #[test]
    fn when_resolve_reference_is_invoked_with_the_machine_that_wrote_it_then_it_opens_there() {
        let seeded = support::seeded();
        let copy = orcnotes::copies::copy_dir(seeded.dir.path(), "id-mac");
        std::fs::create_dir_all(&copy).unwrap();
        rusqlite::Connection::open(seeded.dir.path().join("orcnotes.db"))
            .unwrap()
            .execute(
                "VACUUM INTO ?1",
                [copy.join("orcnotes.db").to_string_lossy().into_owned()],
            )
            .unwrap();
        let (_app, webview) = webview(seeded.state);
        let opened = invoke(
            &webview,
            "resolve_reference",
            json!({"reference": "orcnotes://ws/entry/e1", "written_on": "id-mac"}),
        )
        .unwrap();
        assert_eq!(opened["route"], "/m/id-mac/w/ws/entry/e1");
    }

    #[test]
    fn when_a_command_fails_then_the_error_has_the_contracts_fields() {
        let seeded = support::seeded();
        let (_app, webview) = webview(seeded.state);
        let error = invoke(
            &webview,
            "entry",
            json!({"workspace": "ws", "entry": "e99"}),
        )
        .unwrap_err();
        assert_eq!(
            (
                &error["code"],
                error["message"].is_string(),
                error.get("details").is_some()
            ),
            (&json!("ENTRY_NOT_FOUND"), true, true)
        );
    }
}

mod given_every_command_name {
    use super::*;

    #[test]
    fn when_each_is_invoked_then_none_is_unknown() {
        let seeded = support::seeded();
        let (_app, webview) = webview(seeded.state);
        let unknown: Vec<&str> = ipc::COMMANDS
            .iter()
            .copied()
            .filter(|cmd| !cmd.starts_with("skill_"))
            // Restarting or quitting would end the test itself.
            .filter(|cmd| *cmd != "restart_app" && *cmd != "quit_app")
            .filter(|cmd| {
                invoke(&webview, cmd, json!({}))
                    .err()
                    .is_some_and(|error| error.to_string().contains("not found"))
            })
            .collect();
        assert!(unknown.is_empty(), "unregistered: {unknown:?}");
    }
}

mod given_a_name_no_command_has {
    use super::*;

    #[test]
    fn when_it_is_invoked_then_it_is_refused_as_not_found() {
        let seeded = support::seeded();
        let (_app, webview) = webview(seeded.state);
        let error = invoke(&webview, "drop_everything", json!({})).unwrap_err();
        assert!(error.to_string().contains("not found"), "{error}");
    }
}

// An install that fails, here because a mock app has no updater plugin,
// resets the install's state, so a second attempt is allowed (review round
// 2). Only macOS and Windows install updates themselves.
#[cfg(any(target_os = "macos", windows))]
#[test]
fn given_an_install_that_failed_when_another_is_asked_for_then_it_is_tried_again_not_refused() {
    let seeded = support::seeded();
    let (_app, webview) = webview(seeded.state);
    let first = invoke(&webview, "install_update", json!({}));
    let second = invoke(&webview, "install_update", json!({}));
    assert_eq!(
        (first.is_err(), second.unwrap_err()["code"].clone()),
        (true, json!("IO"))
    );
}

// Every open Settings, not only the one that asked, hears that an install
// ended, so a reopened one leaves "Installing…" (review round 2, M).
#[cfg(any(target_os = "macos", windows))]
#[test]
fn given_an_install_that_fails_then_it_says_it_finished_with_its_failure() {
    use std::sync::{Arc, Mutex};
    use tauri::Listener;
    let seeded = support::seeded();
    let (app, webview) = webview(seeded.state);
    let heard = Arc::new(Mutex::new(Vec::new()));
    let log = heard.clone();
    app.listen(orcnotes_desktop::updater::FINISHED_EVENT, move |event| {
        log.lock().unwrap().push(event.payload().to_owned());
    });
    let _ = invoke(&webview, "install_update", json!({}));
    let heard: Value = serde_json::from_str(&heard.lock().unwrap()[0]).unwrap();
    assert!(heard["error"].is_string(), "{heard}");
}

// Every open Settings hears that an install started, so one still showing an
// earlier failure drops it during the retry (PR #76 review, Medium).
#[cfg(any(target_os = "macos", windows))]
#[test]
fn given_an_install_when_it_is_asked_for_then_it_says_it_started() {
    use std::sync::{Arc, Mutex};
    use tauri::Listener;
    let seeded = support::seeded();
    let (app, webview) = webview(seeded.state);
    let heard = Arc::new(Mutex::new(0));
    let count = heard.clone();
    app.listen(orcnotes_desktop::updater::STARTED_EVENT, move |_| {
        *count.lock().unwrap() += 1;
    });
    let _ = invoke(&webview, "install_update", json!({}));
    assert_eq!(*heard.lock().unwrap(), 1);
}

// The sidebar's update offer follows the switch, so turning update checks
// off hides it and turning them on shows a recorded release (PR #170 review,
// Medium).
#[cfg(any(target_os = "macos", windows))]
#[test]
fn given_update_checks_on_when_they_are_switched_off_then_it_says_the_settings_changed() {
    use std::sync::{Arc, Mutex};
    use tauri::Listener;
    let seeded = support::seeded();
    let (app, webview) = webview(seeded.state);
    let heard = Arc::new(Mutex::new(0));
    let count = heard.clone();
    app.listen(
        orcnotes_desktop::updater::SETTINGS_CHANGED_EVENT,
        move |_| {
            *count.lock().unwrap() += 1;
        },
    );
    invoke(&webview, "set_update_check", json!({ "enabled": false })).unwrap();
    assert_eq!(*heard.lock().unwrap(), 1);
}

// On Linux the system package manager installs each release, so Update app
// is refused with the commands that update the package (release-arch-linux
// FR-006).
#[cfg(target_os = "linux")]
#[test]
fn given_linux_when_an_install_is_asked_for_then_it_is_refused_with_the_package_commands() {
    let seeded = support::seeded();
    let (_app, webview) = webview(seeded.state);
    let error = invoke(&webview, "install_update", json!({})).unwrap_err();
    assert_eq!(
        (error["code"].clone(), error["details"]["commands"].clone()),
        (
            json!("UPDATES_FROM_PACKAGE_MANAGER"),
            json!(orcnotes_core::updates::update_commands())
        )
    );
}
