//! On Windows `orcnotes update` hands the update to the app the installer put
//! beside the CLI, by starting it with `orcnotes://app/update`, and refuses as
//! macOS's does (windows-updater FR-003): `NOT_BUNDLED_CLI` for a CLI that
//! isn't the installed one, `UPDATES_OFF`, and `NO_CHANGE` when the app looked in
//! the last few minutes (issue #370).
//!
//! Each test copies the built CLI into a temporary folder beside the files the
//! installer puts there. The app is a stand-in the tests compile, which writes
//! down its arguments and keeps running with no window, and the CLI starts it
//! by its full path, so no installed app and no registered link is touched.
//!
//! Windows only, so CI's Ubuntu runner doesn't run them.
#![cfg(windows)]

mod support;

use orcnotes_core::updates;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use support::{Env, built_binary};

/// A version newer than any this CLI could be.
const NEWER: &str = "99.0.0";

/// How long the stand-in app runs unless it's told to stop: far longer than
/// the hand-off takes, and short enough that a failed test ends.
const APP_RUNS_SECONDS: u64 = 15;

mod given_the_installed_cli_with_a_newer_release_found {
    use super::*;

    fn setup() -> Installed {
        let installed = Installed::new();
        installed.app_found(NEWER);
        installed
    }

    mod when_update_runs_with_its_output_captured {
        use super::*;

        fn act() -> (Installed, Value) {
            let installed = setup();
            let result = installed.run(&["update"]);
            installed.opened_with();
            (installed, result)
        }

        // A process that inherited the pipe would hold it open, so the run
        // would last as long as the app does.
        #[test]
        fn then_it_returns_while_the_app_it_started_still_runs() {
            let (installed, _) = act();
            assert!(!installed.folder.join("ended").exists());
        }

        #[test]
        fn then_the_app_gets_the_update_link() {
            assert_eq!(act().0.opened_with(), "orcnotes://app/update");
        }

        // Windows won't delete or rename a folder a program runs in, so an app
        // left in the caller's would keep an agent's worktree from going.
        #[test]
        fn then_the_app_runs_in_its_own_folder_not_the_callers() {
            let (installed, _) = act();
            let runs_in = std::fs::read_to_string(installed.folder.join("directory")).unwrap();
            assert_eq!(
                Path::new(&runs_in).canonicalize().unwrap(),
                installed.folder.canonicalize().unwrap()
            );
        }

        #[test]
        fn then_it_returns_that_it_handed_off_from_this_version_to_the_newer_one() {
            let (_installed, result) = act();
            assert_eq!(
                result["data"],
                json!({"handed_off": true, "from": orcnotes_core::VERSION, "to": NEWER})
            );
        }
    }
}

mod given_the_installed_cli_with_update_checks_off {
    use super::*;

    fn act() -> (Installed, Value) {
        let installed = Installed::new();
        installed.app_found(NEWER);
        installed.run(&["update", "checks", "off"]);
        let result = installed.run(&["update"]);
        (installed, result)
    }

    #[test]
    fn when_update_runs_then_it_is_refused_with_updates_off() {
        assert_eq!(act().1["error"]["code"], "UPDATES_OFF");
    }

    #[test]
    fn when_update_checks_are_turned_on_then_the_shared_setting_is_on() {
        let (installed, _) = act();
        installed.run(&["update", "checks", "on"]);
        assert!(
            updates::read(&updates::settings_path(&installed.env.data))
                .unwrap()
                .check_for_updates
        );
    }
}

#[test]
fn given_the_app_found_nothing_newer_a_minute_ago_when_update_runs_then_it_is_refused_with_no_change()
 {
    let installed = Installed::new();
    installed.app_found_seconds_ago(orcnotes_core::VERSION, 60);
    assert_eq!(
        installed.run(&["update"])["error"]["code"],
        Value::from("NO_CHANGE")
    );
}

// A release may have come out since the app's daily check (issue #370).
#[test]
fn given_the_app_found_nothing_newer_an_hour_ago_when_update_runs_then_it_hands_off_with_no_version_to_go_to()
 {
    let installed = Installed::new();
    installed.app_found(orcnotes_core::VERSION);
    let result = installed.run(&["update"]);
    installed.opened_with();
    assert_eq!(
        result["data"],
        json!({"handed_off": true, "from": orcnotes_core::VERSION, "to": null})
    );
}

#[test]
fn given_a_cli_with_no_app_beside_it_when_update_runs_then_it_is_refused_with_not_bundled_cli() {
    let env = Env::without_skill();
    let result = run_json(&env, &built_binary(), &["update"]);
    assert_eq!(result["error"]["code"], "NOT_BUNDLED_CLI");
}

/// The CLI in a temporary folder beside the files the installer puts there,
/// with the stand-in app. Dropping it stops the app.
struct Installed {
    env: Env,
    folder: PathBuf,
}

impl Installed {
    fn new() -> Installed {
        let env = Env::without_skill();
        // A space, as in the installer's own folder.
        let folder = env.root.path().join("Orc Notes");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::copy(built_binary(), folder.join(support::binary_name())).unwrap();
        std::fs::write(folder.join("uninstall.exe"), "").unwrap();
        compile_app(&folder.join("orcnotes-desktop.exe"));
        Installed { env, folder }
    }

    /// Writes what the app's last check, an hour ago, found.
    fn app_found(&self, version: &str) {
        self.app_found_seconds_ago(version, 3600);
    }

    /// Writes what the app's last check, `seconds` ago, found.
    fn app_found_seconds_ago(&self, version: &str, seconds: i64) {
        let path = updates::settings_path(&self.env.data);
        let mut settings = updates::read(&path).unwrap();
        settings.latest_release = Some(version.to_owned());
        settings.last_checked_at = Some(orcnotes_core::clock::seconds_ago(seconds));
        updates::write(&path, &settings).unwrap();
    }

    fn run(&self, args: &[&str]) -> Value {
        run_json(&self.env, &self.folder.join(support::binary_name()), args)
    }

    /// The arguments the app was started with, once it has written them.
    fn opened_with(&self) -> String {
        let written = self.folder.join("opened");
        let deadline = Instant::now() + Duration::from_secs(APP_RUNS_SECONDS);
        while !written.exists() {
            assert!(Instant::now() < deadline, "the app never started");
            std::thread::sleep(Duration::from_millis(20));
        }
        std::fs::read_to_string(written).unwrap()
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        // The app's own file can't be deleted while it runs, so the
        // temporary folder goes only once it has ended.
        let _ = std::fs::write(self.folder.join("stop"), "");
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.folder.join("opened").exists()
            && !self.folder.join("ended").exists()
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Runs `cli` with `--json`, its output read through pipes until every copy
/// of them is closed, as an agent's shell tool reads it.
fn run_json(env: &Env, cli: &Path, args: &[&str]) -> Value {
    let output = Command::new(cli)
        .current_dir(&env.repo)
        .arg("--json")
        .args(args)
        .env("HOME", env.home())
        .env("USERPROFILE", env.home())
        .env("APPDATA", env.home())
        .env("LOCALAPPDATA", env.home())
        .env("ORCNOTES_DATA_DIR", &env.data)
        .env("CLAUDE_CONFIG_DIR", &env.claude)
        .env_remove("CODEX_HOME")
        .env_remove("GROK_HOME")
        .env_remove("ORCNOTES_SESSION")
        .output()
        .unwrap();
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "not one JSON object ({error}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

/// Compiles the stand-in app: a program with no window that writes the folder
/// it runs in to `directory` beside itself and its arguments to `opened`, waits for `stop` there or for
/// [`APP_RUNS_SECONDS`], then writes `ended`.
fn compile_app(exe: &Path) {
    static APP: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let app = APP.get_or_init(|| {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("app.rs");
        let built = folder.path().join("app.exe");
        std::fs::write(
            &source,
            format!(
                r#"#![windows_subsystem = "windows"]
fn main() {{
    let folder = std::env::current_exe().unwrap().parent().unwrap().to_owned();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let runs_in = std::env::current_dir().unwrap();
    std::fs::write(folder.join("directory"), runs_in.to_str().unwrap()).unwrap();
    std::fs::write(folder.join("opening"), args.join("\n")).unwrap();
    std::fs::rename(folder.join("opening"), folder.join("opened")).unwrap();
    for _ in 0..{APP_RUNS_SECONDS} * 50 {{
        if folder.join("stop").exists() {{
            break;
        }}
        std::thread::sleep(std::time::Duration::from_millis(20));
    }}
    std::fs::write(folder.join("ended"), "").unwrap();
}}
"#
            ),
        )
        .unwrap();
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let compiled = Command::new(rustc)
            .arg(&source)
            .arg("-o")
            .arg(&built)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "{}",
            String::from_utf8_lossy(&compiled.stderr)
        );
        std::fs::read(built).unwrap()
    });
    std::fs::write(exe, app).unwrap();
}
