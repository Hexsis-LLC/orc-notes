//! `orcnotes update` hands the update to the app the CLI is inside, by
//! opening `orcnotes://app/update` with it, and refuses with advice that works:
//! `NOT_BUNDLED_CLI` outside an Orc Notes app, `UPDATES_OFF` while update
//! checks are off, and `NO_CHANGE` when the app's last check found nothing
//! newer (release-homebrew FR-011, AC-006). The CLI never reaches the
//! network: it reads what the app's last check wrote to `settings.json`.
//!
//! Each test copies the built CLI into a temporary `Orc Notes.app`, and puts
//! a stand-in `open` first on `PATH` that records what it was asked to open,
//! so no app is ever launched.
//!
//! The hand-off is macOS's: on Linux the system package manager updates Orc
//! Notes, so these tests run on macOS only. They also write their stand-in
//! `open` and run it at once, which on Linux races another test's fork
//! holding the file open for writing and fails with `ETXTBSY` ("Text file
//! busy").
#![cfg(target_os = "macos")]

mod support;

use orcnotes_core::updates;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{Env, built_binary};

/// A version newer than any this CLI could be.
const NEWER: &str = "99.0.0";

/// An Orc Notes app in a temporary folder with the built CLI inside it, and
/// a stand-in `open` that logs its arguments.
struct Bundle {
    env: Env,
    app: PathBuf,
}

impl Bundle {
    fn new() -> Bundle {
        let env = Env::without_skill();
        let app = env.root.path().join("Applications/Orc Notes.app");
        let macos = app.join("Contents/MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        let cli = macos.join("orcnotes");
        if std::fs::hard_link(built_binary(), &cli).is_err() {
            std::fs::copy(built_binary(), &cli).unwrap();
        }
        let open = env.bin.join("open");
        std::fs::write(
            &open,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n",
                env.root.path().join("opened").display()
            ),
        )
        .unwrap();
        make_executable(&open);
        Bundle { env, app }
    }

    fn cli(&self) -> PathBuf {
        self.app.join("Contents/MacOS/orcnotes")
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

    fn checks_off(&self) {
        updates::set_check_for_updates(&updates::settings_path(&self.env.data), false).unwrap();
    }

    /// Runs the CLI inside the app with `--json`.
    fn run(&self, args: &[&str]) -> Value {
        run_json(&self.env, &self.cli(), args)
    }

    /// The arguments the stand-in `open` was given, if it ran.
    fn opened(&self) -> Option<Vec<String>> {
        std::fs::read_to_string(self.env.root.path().join("opened"))
            .ok()
            .map(|text| text.lines().map(str::to_owned).collect())
    }
}

fn run_json(env: &Env, cli: &Path, args: &[&str]) -> Value {
    let output = Command::new(cli)
        .current_dir(&env.repo)
        .arg("--json")
        .args(args)
        .env("HOME", env.home())
        .env("ORCNOTES_DATA_DIR", &env.data)
        .env("CLAUDE_CONFIG_DIR", &env.claude)
        .env("CODEX_HOME", env.codex())
        .env("PATH", format!("{}:/usr/bin:/bin", env.bin.display()))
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

fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The one command an advice names in backticks that starts with `orcnotes`.
fn advised_command(message: &str) -> Vec<String> {
    message
        .split('`')
        .skip(1)
        .step_by(2)
        .find(|quoted| quoted.starts_with("orcnotes "))
        .unwrap_or_else(|| panic!("no orcnotes command in: {message}"))
        .split(' ')
        .skip(1)
        .map(str::to_owned)
        .collect()
}

mod given_the_cli_inside_an_orc_notes_app_with_a_newer_release_found {
    use super::*;

    fn setup() -> Bundle {
        let bundle = Bundle::new();
        bundle.app_found(NEWER);
        bundle
    }

    mod when_update_runs {
        use super::*;

        fn act() -> (Bundle, Value) {
            let bundle = setup();
            let result = bundle.run(&["update"]);
            (bundle, result)
        }

        #[test]
        fn then_it_opens_orcnotes_update_with_the_app_its_inside() {
            let (bundle, _) = act();
            let app = bundle.app.canonicalize().unwrap();
            assert_eq!(
                bundle.opened(),
                Some(vec![
                    "-a".to_owned(),
                    app.display().to_string(),
                    "orcnotes://app/update".to_owned()
                ])
            );
        }

        #[test]
        fn then_it_returns_that_it_handed_off_from_this_version_to_the_newer_one() {
            let (_, result) = act();
            assert_eq!(
                result["data"],
                serde_json::json!({"handed_off": true, "from": orcnotes_core::VERSION, "to": NEWER})
            );
        }
    }
}

#[test]
fn given_no_check_yet_when_update_runs_then_it_hands_off_with_no_version_to_go_to() {
    let bundle = Bundle::new();
    let result = bundle.run(&["update"]);
    assert_eq!(
        (
            result["data"]["handed_off"].clone(),
            result["data"]["to"].clone()
        ),
        (Value::Bool(true), Value::Null)
    );
}

mod given_update_checks_turned_off {
    use super::*;

    fn setup() -> Bundle {
        let bundle = Bundle::new();
        bundle.app_found(NEWER);
        bundle.checks_off();
        bundle
    }

    #[test]
    fn when_update_runs_then_it_is_refused_with_updates_off_and_nothing_opens() {
        let bundle = setup();
        let result = bundle.run(&["update"]);
        assert_eq!(
            (result["error"]["code"].clone(), bundle.opened()),
            (Value::from("UPDATES_OFF"), None)
        );
    }

    #[test]
    fn when_the_advice_is_run_then_update_hands_off() {
        let bundle = setup();
        let refused = bundle.run(&["update"]);
        let advice = advised_command(refused["error"]["message"].as_str().unwrap());
        let advice: Vec<&str> = advice.iter().map(String::as_str).collect();
        bundle.run(&advice);
        assert_eq!(
            bundle.run(&["update"])["data"]["handed_off"],
            Value::Bool(true)
        );
    }
}

#[test]
fn given_checks_off_when_update_checks_on_runs_then_the_shared_setting_is_on() {
    let bundle = Bundle::new();
    bundle.checks_off();
    bundle.run(&["update", "checks", "on"]);
    assert!(
        updates::read(&updates::settings_path(&bundle.env.data))
            .unwrap()
            .check_for_updates
    );
}

mod given_the_app_found_this_version_is_the_newest {
    use super::*;

    fn act() -> (Bundle, Value) {
        let bundle = Bundle::new();
        bundle.app_found(orcnotes_core::VERSION);
        let result = bundle.run(&["update"]);
        (bundle, result)
    }

    #[test]
    fn when_update_runs_then_it_is_refused_with_no_change() {
        assert_eq!(act().1["error"]["code"], "NO_CHANGE");
    }

    #[test]
    fn when_update_runs_then_the_refusal_names_the_version_found() {
        let (_, result) = act();
        let message = result["error"]["message"].as_str().unwrap();
        assert!(message.contains(orcnotes_core::VERSION), "{message}");
    }

    #[test]
    fn when_update_runs_then_nothing_opens() {
        assert_eq!(act().0.opened(), None);
    }

    // The advice is something an agent can do: carry on, and try again once
    // the app has checked again, a day after its last check.
    #[test]
    fn when_update_runs_then_the_advice_names_the_retry_and_when() {
        let (_, result) = act();
        let message = result["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("`orcnotes update` again after 20"),
            "{message}"
        );
    }
}

// The app checks only while it's open, so its last check can be days old;
// a retry time in the past would be no advice at all (review round 2).
mod given_the_apps_last_check_three_days_old {
    use super::*;

    fn act() -> String {
        let bundle = Bundle::new();
        bundle.app_found_seconds_ago(orcnotes_core::VERSION, 3 * 86_400);
        let result = bundle.run(&["update"]);
        result["error"]["message"].as_str().unwrap().to_owned()
    }

    #[test]
    fn when_update_runs_then_the_advice_is_to_check_now_and_retry() {
        let message = act();
        assert!(
            message.contains("Check now") && message.contains("`orcnotes update` again"),
            "{message}"
        );
    }

    #[test]
    fn when_update_runs_then_the_advice_names_no_time_to_wait_for() {
        assert!(!act().contains(" after 20"), "{}", act());
    }
}

mod given_a_cli_outside_any_app {
    use super::*;

    fn act() -> Value {
        let env = Env::without_skill();
        run_json(&env, &built_binary(), &["update"])
    }

    #[test]
    fn when_update_runs_then_it_is_refused_with_not_bundled_cli() {
        assert_eq!(act()["error"]["code"], "NOT_BUNDLED_CLI");
    }

    #[test]
    fn when_update_runs_then_the_advice_names_the_homebrew_install() {
        let refused = act();
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("`brew install --cask hexsis-llc/tap/orc-notes`"),
            "{message}"
        );
    }
}
