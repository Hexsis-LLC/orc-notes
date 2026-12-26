//! On Windows the installed CLI, run by its full path from a program whose
//! Path lacks its folder, refuses with `NOT_INSTALLED_CLI`
//! (windows-release FR-006). `src/skill.rs` pins the messages on every
//! platform.
//!
//! They run the CLI with `ORCNOTES_DATA_DIR` unset, and no other variable moves
//! its data folder on Windows. So if the refusal ever broke, it would open the
//! person's real database. They run only on GitHub's runners, where the Windows
//! job in `check.yml` names them: never run them on your own PC.
#![cfg(windows)]

mod support;

use serde_json::Value;
use std::path::PathBuf;
use support::Env;

mod given_the_installed_cli_whose_folder_is_not_on_path_when_a_command_runs {
    use super::*;

    #[test]
    #[ignore = "runs only on GitHub's runners: it could open the person's real data"]
    fn then_it_is_refused_with_not_installed_cli() {
        assert_eq!(act().1["error"]["code"], "NOT_INSTALLED_CLI");
    }

    #[test]
    #[ignore = "runs only on GitHub's runners: it could open the person's real data"]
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
    only_on_githubs_runners();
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
    // The refusal comes before any data folder is opened.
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

/// Stops the test anywhere but on one of GitHub's own runners, as
/// `scripts/release/try-windows-installer.sh` does: it asks Windows which
/// account this is, since a variable such as `GITHUB_ACTIONS` can be set on
/// any machine.
fn only_on_githubs_runners() {
    let output = std::process::Command::new("whoami").output().unwrap();
    let account = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    assert!(
        std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true")
            && account.ends_with("\\runneradmin"),
        "this could open the person's real data, so it runs only on GitHub's runners, not as {account}"
    );
}
