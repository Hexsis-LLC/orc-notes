//! `orcnotes update` hands the update to the app the CLI is inside, by
//! opening `orcnotes://app/update` with it, and refuses with advice that works:
//! `NOT_BUNDLED_CLI` outside an Orc Notes app, `UPDATES_OFF` while update
//! checks are off, and `NO_CHANGE` when the app looked in the last few minutes
//! and found nothing newer (release-homebrew FR-011, AC-006, issue #370). The
//! CLI never reaches the network: it reads what the app's last check wrote to
//! `settings.json`.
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

    /// What the CLI inside the app prints in text.
    fn text(&self, args: &[&str]) -> String {
        let output = command(&self.env, &self.cli()).args(args).output().unwrap();
        String::from_utf8(output.stdout).unwrap()
    }

    /// The arguments the stand-in `open` was given, if it ran.
    fn opened(&self) -> Option<Vec<String>> {
        std::fs::read_to_string(self.env.root.path().join("opened"))
            .ok()
            .map(|text| text.lines().map(str::to_owned).collect())
    }
}

/// The CLI at `cli`, on temporary data, with the stand-in `open` first on
/// `PATH`.
fn command(env: &Env, cli: &Path) -> Command {
    let mut command = Command::new(cli);
    command
        .current_dir(&env.repo)
        .env("HOME", env.home())
        .env("ORCNOTES_DATA_DIR", &env.data)
        .env("CLAUDE_CONFIG_DIR", &env.claude)
        .env_remove("CODEX_HOME")
        .env_remove("GROK_HOME")
        .env("PATH", format!("{}:/usr/bin:/bin", env.bin.display()))
        .env_remove("ORCNOTES_SESSION");
    command
}

fn run_json(env: &Env, cli: &Path, args: &[&str]) -> Value {
    let output = command(env, cli).arg("--json").args(args).output().unwrap();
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

#[test]
fn given_checks_off_when_update_checks_on_runs_then_it_says_update_has_the_app_look_at_once() {
    let bundle = Bundle::new();
    bundle.checks_off();
    let text = bundle.text(&["update", "checks", "on"]);
    assert!(
        text.contains("by itself at most once a day")
            && text.contains("at once when `orcnotes update` hands over to it"),
        "{text}"
    );
}

mod given_the_app_found_nothing_newer_a_minute_ago {
    use super::*;

    mod when_update_runs {
        use super::*;

        fn act() -> (Bundle, Value) {
            let bundle = Bundle::new();
            bundle.app_found_seconds_ago(orcnotes_core::VERSION, 60);
            let result = bundle.run(&["update"]);
            (bundle, result)
        }

        fn message() -> String {
            act().1["error"]["message"].as_str().unwrap().to_owned()
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().1["error"]["code"], "NO_CHANGE");
        }

        #[test]
        fn then_the_refusal_names_the_version_found() {
            assert!(message().contains(orcnotes_core::VERSION), "{}", message());
        }

        #[test]
        fn then_nothing_opens() {
            assert_eq!(act().0.opened(), None);
        }

        // The app looks again as soon as its last check is a few minutes old,
        // so the advice never sends an agent away for a day.
        #[test]
        fn then_the_advice_names_a_retry_at_most_five_minutes_away() {
            let message = message();
            let (_, after) = message
                .split_once("`orcnotes update` again after ")
                .unwrap_or_else(|| panic!("no retry time in: {message}"));
            let retry = after.split_inclusive('Z').next().unwrap();
            assert!(
                retry.starts_with("20")
                    && retry <= orcnotes_core::clock::seconds_ago(-300).as_str(),
                "{message}"
            );
        }
    }

    #[test]
    fn when_the_retry_time_comes_then_update_hands_off() {
        let bundle = Bundle::new();
        bundle.app_found_seconds_ago(orcnotes_core::VERSION, 60);
        bundle.run(&["update"]);
        // The check has aged past the advised time.
        bundle.app_found_seconds_ago(orcnotes_core::VERSION, 301);
        assert_eq!(
            bundle.run(&["update"])["data"]["handed_off"],
            Value::Bool(true)
        );
    }
}

// The app's daily check is hours old for most of the day, and a release may
// have come out since (issue #370).
mod given_the_app_found_nothing_newer_an_hour_ago {
    use super::*;

    fn setup() -> Bundle {
        let bundle = Bundle::new();
        bundle.app_found(orcnotes_core::VERSION);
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
        fn then_the_app_gets_the_update_link() {
            assert_eq!(
                act().0.opened().and_then(|args| args.last().cloned()),
                Some("orcnotes://app/update".to_owned())
            );
        }

        #[test]
        fn then_it_returns_that_it_handed_off_with_no_version_to_go_to() {
            assert_eq!(
                act().1["data"],
                serde_json::json!({
                    "handed_off": true,
                    "from": orcnotes_core::VERSION,
                    "to": null
                })
            );
        }
    }

    mod when_update_runs_in_text {
        use super::*;

        fn act() -> String {
            setup().text(&["update"])
        }

        #[test]
        fn then_it_says_the_app_looks_for_the_newest_release_now() {
            assert!(
                act().contains("looks for the newest release now"),
                "{}",
                act()
            );
        }

        #[test]
        fn then_it_says_how_to_see_afterwards_whether_it_updated() {
            let text = act();
            assert!(
                text.contains("`orcnotes --version`") && text.contains("`orcnotes update` again"),
                "{text}"
            );
        }

        #[test]
        fn then_it_says_the_user_restarts_the_app() {
            assert!(act().contains("asks the user to restart"), "{}", act());
        }
    }
}

// The app can't reach GitHub, so it records no check and `settings.json` stays
// as it was. Without an end to the advice, an agent would hand over forever.
#[test]
fn given_an_app_that_couldnt_finish_looking_when_update_runs_again_then_it_says_to_stop_and_ask_the_user()
 {
    let bundle = Bundle::new();
    bundle.app_found(orcnotes_core::VERSION);
    bundle.text(&["update"]);
    let second = bundle.text(&["update"]);
    assert!(
        second.contains("hands over with no version again, the app couldn't finish looking")
            && second.contains("don't run it again")
            && second.contains("ask the user to look at Settings › Updates"),
        "{second}"
    );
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
