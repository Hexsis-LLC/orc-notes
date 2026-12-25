//! The window on each platform (release-arch-linux FR-008, AC-007). macOS
//! keeps its app menu and unified title bar. Linux keeps the system's
//! decorations and shows no in-window menu bar, and its WebKit data goes in a
//! folder of its own inside the data folder, so the data folder holds only
//! Orc Notes' own files beside the database (ADR 0014). Windows does as Linux
//! does.

use orcnotes_desktop::{commands, menu, state};
use std::path::Path;

fn config() -> serde_json::Value {
    serde_json::from_str(include_str!("../tauri.conf.json")).unwrap()
}

#[test]
fn given_the_main_window_s_config_then_the_app_builds_it_itself() {
    assert_eq!(config()["app"]["windows"][0]["create"], false);
}

// On Linux the window's Wayland app ID is the identifier, which the desktop
// file `com.hexsis.orcnotes.desktop` matches, so the compositor and the
// launcher find its name and icon. GTK takes it from the program name, which
// main sets before the app runs (ADR 0014).
#[test]
fn given_linux_s_app_id_then_it_is_the_identifier() {
    assert_eq!(orcnotes_desktop::app_id::APP_ID, "com.hexsis.orcnotes");
}

#[test]
fn given_main_then_it_sets_the_program_name_before_the_app_runs() {
    let main = include_str!("../src/main.rs");
    let set = main.find("glib::set_prgname(Some(orcnotes_desktop::app_id::APP_ID))");
    let run = main.find("orcnotes_desktop::run()");
    assert!(
        matches!((set, run), (Some(set), Some(run)) if set < run),
        "{main}"
    );
}

#[test]
fn given_the_main_window_s_config_then_it_keeps_the_system_s_decorations() {
    assert_ne!(config()["app"]["windows"][0]["decorations"], false);
}

#[cfg(target_os = "linux")]
mod given_linux {
    use super::*;

    #[test]
    fn then_the_platform_is_linux() {
        assert_eq!(commands::platform()["platform"], "linux");
    }

    #[test]
    fn then_no_app_menu_is_built() {
        let built = menu::APP_MENU;
        assert!(!built);
    }

    #[test]
    fn then_webkit_s_data_goes_in_the_data_folder_s_webview_folder() {
        assert_eq!(
            state::webview_data_dir(Path::new("/data/com.hexsis.orcnotes")),
            Some(Path::new("/data/com.hexsis.orcnotes/webview").to_path_buf())
        );
    }
}

#[cfg(windows)]
mod given_windows {
    use super::*;

    #[test]
    fn then_the_platform_is_windows() {
        assert_eq!(commands::platform()["platform"], "windows");
    }

    #[test]
    fn then_no_app_menu_is_built() {
        let built = menu::APP_MENU;
        assert!(!built);
    }

    #[test]
    fn then_the_webview_s_data_goes_in_the_data_folder_s_webview_folder() {
        assert_eq!(
            state::webview_data_dir(Path::new(r"C:\data\com.hexsis.orcnotes")),
            Some(Path::new(r"C:\data\com.hexsis.orcnotes\webview").to_path_buf())
        );
    }
}

#[cfg(target_os = "macos")]
mod given_macos {
    use super::*;

    #[test]
    fn then_the_platform_is_macos() {
        assert_eq!(commands::platform()["platform"], "macos");
    }

    #[test]
    fn then_the_app_menu_is_built() {
        let built = menu::APP_MENU;
        assert!(built);
    }

    // WKWebView keeps its own data store; it takes no folder.
    #[test]
    fn then_webkit_s_data_folder_is_left_to_the_system() {
        assert_eq!(state::webview_data_dir(Path::new("/data")), None);
    }
}
