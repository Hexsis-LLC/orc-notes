//! On Windows the installer adds nothing to Path, so the installed CLI run by
//! its full path refuses with `NOT_INSTALLED_CLI` until its folder is there
//! (windows-release FR-006). `src/skill.rs` pins the messages on every
//! platform.
#![cfg(windows)]

mod support;

use serde_json::Value;
use std::path::PathBuf;
use support::Env;

mod given_the_installed_cli_whose_folder_is_not_on_path_when_a_command_runs {
    use super::*;

    #[test]
    fn then_it_is_refused_with_not_installed_cli() {
        assert_eq!(act().1["error"]["code"], "NOT_INSTALLED_CLI");
    }

    #[test]
    fn then_the_details_give_the_folder_to_add() {
        let (folder, envelope, _env) = act();
        assert_eq!(
            envelope["error"]["details"]["add_to_path"],
            folder.display().to_string()
        );
    }
}

/// Runs a copy of the CLI beside the files the installer puts there, with an
/// empty PATH and no variable that isolates it, and returns its folder and
/// the envelope.
fn act() -> (PathBuf, Value, Env) {
    let env = Env::without_skill();
    let folder = env.root.path().join("Orc Notes");
    let empty = env.root.path().join("empty");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&empty).unwrap();
    for name in ["orcnotes-desktop.exe", "uninstall.exe"] {
        std::fs::write(folder.join(name), "").unwrap();
    }
    let cli = folder.join(support::binary_name());
    std::fs::copy(support::built_binary(), &cli).unwrap();
    // The refusal comes before any data folder is opened, so nothing here
    // reads or writes the user's; HOME and the app folders are temporary too.
    let output = std::process::Command::new(&cli)
        .args(["--json", "workspace", "list"])
        .current_dir(&env.repo)
        .env("PATH", &empty)
        .env("HOME", env.root.path())
        .env("USERPROFILE", env.root.path())
        .env("LOCALAPPDATA", env.root.path())
        .env("APPDATA", env.root.path())
        .env_remove("ORCNOTES_DATA_DIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .output()
        .unwrap();
    let envelope = serde_json::from_slice(&output.stdout).unwrap();
    (folder, envelope, env)
}
