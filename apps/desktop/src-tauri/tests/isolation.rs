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
    "AppState::from_env",
    "store::data_dir",
    "skill::path()",
    "\"HOME\"",
    "\"SHELL\"",
    "\"CLAUDE_CONFIG_DIR\"",
    "\"ORCNOTES_DATA_DIR\"",
    "home_dir",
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
            let skill_path = PathBuf::from(versions["skills"][0]["path"].as_str().unwrap());
            assert_eq!(
                (
                    skill_path.starts_with(seeded.home.path()),
                    versions["cli"]["found"].clone(),
                    versions["cli"]["path"].clone(),
                ),
                (true, Value::Bool(false), Value::Null)
            );
        }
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
