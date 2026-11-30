//! How the app finds its data folder after the rename (rename track FR-004,
//! review round 1): only an installed release build moves the data from
//! before the rename, and every other build says how to move it. Every test
//! uses a temporary app-data folder.

mod support;

use orcnotes_core::names::{self, legacy};
use orcnotes_core::store::Store;
use orcnotes_desktop::commands;
use orcnotes_desktop::state::AppState;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// A temporary app-data folder whose old data folder holds a database.
fn with_old_folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("app-data");
    let seed = dir.path().join("seed");
    Store::open(&seed).unwrap();
    std::fs::create_dir_all(&base).unwrap();
    let old = base.join(legacy::IDENTIFIER);
    std::fs::rename(&seed, &old).unwrap();
    std::fs::rename(
        old.join(names::DATABASE_FILE),
        old.join(legacy::DATABASE_FILE),
    )
    .unwrap();
    (dir, base)
}

fn state(dir: &Path, base: &Path, allow_move: bool) -> AppState {
    AppState::resolving(
        base.to_path_buf(),
        allow_move,
        Vec::new(),
        support::host(&dir.join("claude")),
    )
}

mod given_a_build_that_may_not_move_the_data {
    use super::*;

    fn act() -> (tempfile::TempDir, PathBuf, Value) {
        let (dir, base) = with_old_folder();
        let app = state(dir.path(), &base, false);
        let status = commands::database_status(&app).unwrap();
        (dir, base, status)
    }

    #[test]
    fn when_it_starts_then_the_old_folder_is_left_where_it_is() {
        let (_dir, base, _) = act();
        assert!(
            base.join(legacy::IDENTIFIER)
                .join(legacy::DATABASE_FILE)
                .is_file()
        );
    }

    #[test]
    fn when_it_starts_then_it_says_the_data_hasnt_moved() {
        let (_dir, _base, status) = act();
        assert_eq!(status["state"], "blocked");
        assert_eq!(status["code"], "DATA_NOT_MOVED");
    }

    #[test]
    fn when_it_starts_then_it_says_to_run_the_cli() {
        let (_dir, _base, status) = act();
        assert!(
            status["message"].as_str().unwrap().contains("orcnotes"),
            "{status}"
        );
    }
}

mod given_an_installed_release_build {
    use super::*;

    #[test]
    fn when_it_starts_then_it_moves_the_data_and_reads_it() {
        let (dir, base) = with_old_folder();
        let app = state(dir.path(), &base, true);
        assert_eq!(commands::database_status(&app).unwrap()["state"], "ready");
        assert!(
            base.join(names::IDENTIFIER)
                .join(names::DATABASE_FILE)
                .is_file()
        );
    }
}

// Only a release build the release script marked, running as the installed
// app, may move the data (review A, round 2): each input to that decision
// can stop it on its own. On macOS the installed app runs from an app
// bundle; on Linux it is `/usr/bin/orc-notes`, where the package puts it
// (release-arch-linux FR-004).
#[cfg(target_os = "macos")]
mod given_how_the_app_was_built_on_macos {
    use orcnotes_desktop::state::may_move;
    use std::path::Path;

    const IN_BUNDLE: &str = "/Applications/Orc Notes.app/Contents/MacOS/orcnotes-desktop";
    const OUTSIDE: &str = "/checkout/target/release/orcnotes-desktop";

    #[test]
    fn when_the_release_script_marked_it_and_it_runs_from_a_bundle_then_it_may_move() {
        assert!(may_move(true, false, Some(Path::new(IN_BUNDLE))));
    }

    #[test]
    fn when_a_plain_tauri_build_made_the_bundle_then_it_may_not_move() {
        assert!(!may_move(false, false, Some(Path::new(IN_BUNDLE))));
    }

    #[test]
    fn when_it_is_a_debug_build_then_it_may_not_move() {
        assert!(!may_move(true, true, Some(Path::new(IN_BUNDLE))));
    }

    #[test]
    fn when_it_runs_outside_a_bundle_then_it_may_not_move() {
        assert!(!may_move(true, false, Some(Path::new(OUTSIDE))));
    }

    #[test]
    fn when_its_path_is_unknown_then_it_may_not_move() {
        assert!(!may_move(true, false, None));
    }
}

#[cfg(target_os = "linux")]
mod given_how_the_app_was_built_on_linux {
    use orcnotes_desktop::state::may_move;
    use std::path::Path;

    const INSTALLED: &str = "/usr/bin/orc-notes";
    const OUTSIDE: &str = "/checkout/target/release/orcnotes-desktop";

    #[test]
    fn when_the_release_script_marked_it_and_it_runs_as_the_installed_app_then_it_may_move() {
        assert!(may_move(true, false, Some(Path::new(INSTALLED))));
    }

    #[test]
    fn when_a_plain_tauri_build_is_installed_then_it_may_not_move() {
        assert!(!may_move(false, false, Some(Path::new(INSTALLED))));
    }

    #[test]
    fn when_it_is_a_debug_build_then_it_may_not_move() {
        assert!(!may_move(true, true, Some(Path::new(INSTALLED))));
    }

    #[test]
    fn when_it_runs_from_a_checkout_then_it_may_not_move() {
        assert!(!may_move(true, false, Some(Path::new(OUTSIDE))));
    }

    #[test]
    fn when_it_runs_from_another_folder_on_path_then_it_may_not_move() {
        assert!(!may_move(
            true,
            false,
            Some(Path::new("/usr/local/bin/orc-notes"))
        ));
    }

    #[test]
    fn when_its_path_is_unknown_then_it_may_not_move() {
        assert!(!may_move(true, false, None));
    }
}

mod given_how_this_build_was_made {
    use orcnotes_desktop::state::{RELEASE_MARK, may_move_data};

    // Tests build without the release script's mark.
    #[test]
    fn when_the_tests_run_then_this_build_may_not_move() {
        assert!(!may_move_data());
    }

    // The app reads the mark through the macro that also names
    // `RELEASE_MARK`, so the name the script is checked against is the one
    // the build reads (#51).
    #[test]
    fn then_the_app_reads_the_mark_by_the_name_the_constant_holds() {
        let state = include_str!("../src/state.rs");
        assert!(state.contains("option_env!(release_mark!())"));
        assert!(state.contains("pub const RELEASE_MARK: &str = release_mark!();"));
    }

    #[test]
    fn then_the_release_script_sets_the_mark_the_app_reads() {
        let script = include_str!("../../../../scripts/release/build-macos.sh");
        assert!(
            script.contains(&format!("export {RELEASE_MARK}=1")),
            "build-macos.sh doesn't export {RELEASE_MARK}=1"
        );
    }
}

// A refusal while finding the folder is said as such, with its code and the
// CLI's exact advice, never as a missing database at a placeholder path, and
// the app finds the data once the cause is cleared (review round 1).
mod given_a_refusal_while_finding_the_folder {
    use super::*;
    use orcnotes_core::renamed::renamed_variables;
    use std::ffi::OsString;

    #[test]
    fn when_started_with_an_old_variable_then_it_reports_env_var_renamed() {
        let (dir, base) = with_old_folder();
        let renamed = renamed_variables([(
            OsString::from("ORNOTES_DATA_DIR"),
            OsString::from("/tmp/old"),
        )]);
        let app = AppState::resolving(
            base,
            true,
            renamed,
            support::host(&dir.path().join("claude")),
        );
        let status = commands::database_status(&app).unwrap();
        assert_eq!(status["code"], "ENV_VAR_RENAMED");
        assert!(
            status["detail"]
                .as_str()
                .unwrap()
                .contains("export ORCNOTES_DATA_DIR=")
        );
    }

    #[cfg(unix)]
    #[test]
    fn when_the_move_is_refused_then_it_reports_data_move_failed_with_the_way_out() {
        let (dir, base) = with_old_folder();
        let old = base.join(legacy::IDENTIFIER);
        let real = base.join("elsewhere");
        std::fs::rename(&old, &real).unwrap();
        std::os::unix::fs::symlink(&real, &old).unwrap();
        let status = commands::database_status(&state(dir.path(), &base, true)).unwrap();
        assert_eq!(status["code"], "DATA_MOVE_FAILED");
        assert!(
            status["detail"].as_str().unwrap().contains("`mv "),
            "{status}"
        );
    }

    fn with_both_folders() -> (tempfile::TempDir, PathBuf) {
        let (dir, base) = with_old_folder();
        Store::open(&base.join(names::IDENTIFIER)).unwrap();
        (dir, base)
    }

    #[test]
    fn when_both_folders_hold_a_database_then_it_reports_the_conflict() {
        let (dir, base) = with_both_folders();
        let status = commands::database_status(&state(dir.path(), &base, true)).unwrap();
        assert_eq!(status["state"], "blocked");
        assert_eq!(status["code"], "DATA_FOLDERS_CONFLICT");
    }

    #[test]
    fn when_the_conflict_is_settled_then_the_next_status_reads_the_database() {
        let (dir, base) = with_both_folders();
        let app = state(dir.path(), &base, true);
        commands::database_status(&app).unwrap();
        std::fs::rename(base.join(legacy::IDENTIFIER), base.join("set-aside")).unwrap();
        assert_eq!(commands::database_status(&app).unwrap()["state"], "ready");
    }
}

// Startup reads why the folder is blocked without resolving it again, so a
// wait on the move's lock happens once, not twice (review A, round 2).
mod given_an_app_started_while_blocked {
    use super::*;

    #[test]
    fn when_the_cause_clears_then_the_stored_block_is_still_what_startup_found() {
        let (dir, base) = with_old_folder();
        Store::open(&base.join(names::IDENTIFIER)).unwrap();
        let app = state(dir.path(), &base, true);
        std::fs::rename(base.join(legacy::IDENTIFIER), base.join("set-aside")).unwrap();
        assert_eq!(
            app.blocked_now().map(|blocked| blocked.code),
            Some("DATA_FOLDERS_CONFLICT".to_owned())
        );
    }
}

// On Linux the core finds the data folder where Tauri's app-data folder is,
// `$XDG_DATA_HOME/com.hexsis.orcnotes`, so the app and the CLI read one
// database (release-arch-linux FR-004).
#[cfg(target_os = "linux")]
#[test]
fn given_linux_when_the_core_and_tauri_resolve_the_app_data_folder_then_they_name_the_same_folder()
{
    use tauri::Manager;
    use tauri::test::{mock_builder, mock_context, noop_assets};
    let mut context = mock_context(noop_assets());
    context.config_mut().identifier = names::IDENTIFIER.to_owned();
    let app = mock_builder().build(context).unwrap();
    assert_eq!(
        app.path().app_data_dir().ok(),
        orcnotes_core::store::app_data_base().map(|base| base.join(names::IDENTIFIER))
    );
}

// A machine that never had OR Notes has no old folder: finding the data
// folder moves nothing and leaves nothing in the app-data folder beyond the
// data folder itself (release-arch-linux FR-004, AC-004).
#[test]
fn given_no_old_folder_when_an_app_that_may_move_reads_its_status_then_the_app_data_folder_holds_no_other_file()
 {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("app-data");
    std::fs::create_dir_all(&base).unwrap();
    commands::database_status(&state(dir.path(), &base, true)).unwrap();
    let others: Vec<_> = std::fs::read_dir(&base)
        .unwrap()
        .map(|item| item.unwrap().file_name())
        .filter(|name| name != names::IDENTIFIER)
        .collect();
    assert_eq!(others, Vec::<std::ffi::OsString>::new());
}

// On Linux the app keeps WebKit's data in the data folder's `webview`
// folder, which an app that may not move the data makes before the CLI
// moves it. The move still goes ahead into that folder (release-arch-linux
// FR-004).
#[test]
fn given_an_old_folder_and_a_new_one_holding_only_webkit_s_data_when_an_installed_release_build_starts_then_it_moves_the_data()
 {
    let (dir, base) = with_old_folder();
    std::fs::create_dir_all(base.join(names::IDENTIFIER).join("webview")).unwrap();
    let app = state(dir.path(), &base, true);
    assert_eq!(commands::database_status(&app).unwrap()["state"], "ready");
}
