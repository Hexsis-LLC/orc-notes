//! The desktop tests never reach the person's own machine: no test runs the
//! login shell or the installed CLI, and none reads or writes the real
//! Claude Code folder (writing-tests.md, "no test reads or writes real
//! data"). Every test builds its state with a fixed host from `support`.

mod support;

use orcnotes_desktop::commands;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// What a test may not name, since each reaches the person's machine: the
/// system host and the login-shell lookup it runs, the state built from the
/// environment and the real data folder, the skill's real path, and the
/// environment variables those read. `task check` also runs these tests
/// with each variable pointing at a folder that doesn't exist, so code that
/// still reaches one fails rather than reading real data.
const REAL_MACHINE: &[&str] = &[
    "Host::System",
    "cli_on_login_shell",
    "cli_here",
    "AppState::from_env",
    "store::data_dir",
    "skill::path()",
    "Place::here",
    "Variables::current",
    "isolation::missing()",
    "\"HOME\"",
    "\"SHELL\"",
    "\"CLAUDE_CONFIG_DIR\"",
    "\"ORCNOTES_DATA_DIR\"",
    "\"XDG_DATA_HOME\"",
    "\"DBUS_SESSION_BUS_ADDRESS\"",
    "home_dir",
    "reveal_item_in_dir",
    "tray::host_registered",
];

/// Every test source in this folder but this one, which names the list.
fn test_sources() -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, found: &mut Vec<(PathBuf, String)>) {
        for item in std::fs::read_dir(dir).unwrap() {
            let path = item.unwrap().path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && path.file_name().is_some_and(|name| name != "isolation.rs")
            {
                let text = std::fs::read_to_string(&path).unwrap();
                found.push((path, text));
            }
        }
    }
    let mut found = Vec::new();
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"),
        &mut found,
    );
    found
}

mod given_every_desktop_test_source {
    use super::*;

    mod when_each_is_searched_for_what_reaches_the_real_machine {
        use super::*;

        #[test]
        fn then_none_names_any_of_it() {
            let sources = test_sources();
            let found: Vec<String> = sources
                .iter()
                .flat_map(|(path, text)| {
                    REAL_MACHINE
                        .iter()
                        .filter(|name| text.contains(*name))
                        .map(move |name| format!("{} names {name}", path.display()))
                })
                .collect();
            assert_eq!((sources.len() > 10, found), (true, Vec::<String>::new()));
        }
    }
}

mod given_the_state_every_test_builds {
    use super::*;

    mod when_settings_reads_the_versions {
        use super::*;

        #[test]
        fn then_the_skill_is_looked_for_in_the_tests_own_folder_and_no_cli_is_run() {
            let seeded = support::seeded();
            let versions = commands::app_versions(&seeded.state).unwrap();
            let skills = versions["skills"].as_array().unwrap();
            let in_the_home = |skill: &Value| {
                Path::new(skill["path"].as_str().unwrap()).starts_with(seeded.home.path())
            };
            assert_eq!(
                (
                    skills.len() == 2 && skills.iter().all(in_the_home),
                    versions["cli"]["found"].clone(),
                    versions["cli"]["path"].clone(),
                ),
                (true, Value::Bool(false), Value::Null)
            );
        }
    }

    // Revealing the data folder opens the person's file manager (on Linux,
    // over the session bus), so the test host records it instead, and the
    // folder is never shown on the person's desktop.
    #[test]
    fn when_the_data_folder_is_revealed_then_the_host_records_it_and_nothing_is_opened() {
        let seeded = support::seeded();
        commands::reveal_data_folder(&seeded.state).unwrap();
        assert_eq!(
            seeded.state.host().revealed(),
            vec![seeded.state.dir().to_path_buf()]
        );
    }

    mod when_the_skill_is_installed {
        use super::*;

        #[test]
        fn then_it_is_written_in_the_tests_own_folder() {
            let seeded = support::seeded();
            let status = commands::skill_install(&seeded.state, "claude-code").unwrap();
            let path = PathBuf::from(status["path"].as_str().unwrap());
            assert_eq!(
                (path.starts_with(seeded.home.path()), path.exists()),
                (true, true)
            );
        }
    }
}

mod given_the_environment_task_check_runs_the_desktop_tests_in {
    /// `scripts/test-desktop.sh` points every folder the app could resolve
    /// on its own inside a regular file. On Linux the app-data folder comes
    /// from `XDG_DATA_HOME` before `HOME`, so moving `HOME` alone left it at
    /// the real `~/.local/share`. Run outside that script, as a bare `cargo
    /// test`, this fails on purpose: run the desktop tests with `task check`.
    ///
    /// Not on Windows, which takes the app-data folder from the person's
    /// profile whatever the environment says, so no script can move it.
    #[cfg(not(windows))]
    #[test]
    fn when_the_app_data_folder_is_resolved_then_it_lies_inside_a_file() {
        let base = orcnotes_core::store::app_data_base();
        let inside_a_file = base
            .as_deref()
            .is_none_or(|base| base.ancestors().skip(1).any(std::path::Path::is_file));
        assert!(
            inside_a_file,
            "the app-data folder resolves to {base:?}, which real data could be in; run the desktop tests through scripts/test-desktop.sh"
        );
    }
}

mod given_the_environment_task_check_runs_the_desktop_tests_in_for_openers {
    /// `scripts/test-desktop.sh` points the session bus inside a regular
    /// file, so nothing a test runs can ask the person's file manager or
    /// browser to open anything over D-Bus (on Linux, `reveal_item_in_dir`
    /// does). Run as a bare `cargo test`, this fails on purpose. Windows has no
    /// session bus.
    #[cfg(not(windows))]
    #[test]
    fn when_the_session_bus_is_resolved_then_it_lies_inside_a_file() {
        let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
        let inside_a_file = address
            .strip_prefix("unix:path=")
            .map(std::path::Path::new)
            .is_some_and(|path| path.ancestors().skip(1).any(std::path::Path::is_file));
        assert!(
            inside_a_file,
            "the session bus is {address:?}, which could reach the person's desktop; run the desktop tests through scripts/test-desktop.sh"
        );
    }

    /// And the openers on PATH are the script's stand-ins, which open
    /// nothing and fail, so a test that runs one fails.
    #[test]
    fn when_xdg_open_is_looked_for_on_path_then_it_is_a_stand_in_that_opens_nothing() {
        let first = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|folder| folder.join("xdg-open"))
            .find(|candidate| candidate.is_file());
        let text = first
            .as_deref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        assert!(text.contains("tests open nothing"), "{first:?}");
    }
}
