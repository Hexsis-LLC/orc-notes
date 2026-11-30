//! On Linux the system package manager updates Orc Notes, and the app has no
//! updater, so `orcnotes update` and `orcnotes update checks` refuse with
//! `UPDATES_FROM_PACKAGE_MANAGER` and give the commands that update the
//! package, reading and writing no `settings.json` (release-arch-linux
//! FR-006, AC-006).
//!
//! The advice installs a system package, which only the user can do with
//! root, so no test runs it (the `actionable-refusals` pattern's limit): the
//! tests pin its exact commands instead.
#![cfg(target_os = "linux")]

mod support;

use orcnotes_core::updates;
use serde_json::Value;
use support::Env;

/// The commands while `orc-notes-bin` isn't on the AUR: rebuild the newest
/// release from the PKGBUILD in the repository. Pinned exactly, because an
/// agent passes them to the user as they are.
const REBUILD: [&str; 4] = [
    "cd \"$(mktemp -d)\"",
    "git clone --depth 1 https://github.com/Hexsis-LLC/orc-notes.git",
    "cd orc-notes/packaging/aur/orc-notes-bin",
    "makepkg -si",
];

fn refusal(args: &[&str]) -> (Env, Value) {
    let env = Env::new();
    let envelope = env.json(args);
    (env, envelope)
}

mod given_linux_when_update_runs {
    use super::*;

    fn act() -> (Env, Value) {
        refusal(&["update"])
    }

    #[test]
    fn then_it_is_refused_with_updates_from_package_manager() {
        let (_env, envelope) = act();
        assert_eq!(envelope["error"]["code"], "UPDATES_FROM_PACKAGE_MANAGER");
    }

    #[test]
    fn then_the_details_list_the_commands_that_rebuild_the_package() {
        let (_env, envelope) = act();
        assert_eq!(
            envelope["error"]["details"]["commands"],
            serde_json::json!(REBUILD)
        );
    }

    #[test]
    fn then_the_message_gives_each_command_in_backticks_in_order() {
        let (_env, envelope) = act();
        let message = envelope["error"]["message"].as_str().unwrap();
        let positions: Vec<Option<usize>> = REBUILD
            .iter()
            .map(|command| message.find(&format!("`{command}`")))
            .collect();
        let mut sorted = positions.clone();
        sorted.sort();
        assert_eq!(
            (positions.iter().all(Option::is_some), positions == sorted),
            (true, true),
            "{message}"
        );
    }

    #[test]
    fn then_no_settings_file_is_written() {
        let (env, _envelope) = act();
        assert!(!updates::settings_path(&env.data).exists());
    }
}

mod given_linux_when_update_checks_are_switched {
    use super::*;

    #[test]
    fn when_turned_on_then_it_is_refused_with_updates_from_package_manager() {
        let (_env, envelope) = refusal(&["update", "checks", "on"]);
        assert_eq!(envelope["error"]["code"], "UPDATES_FROM_PACKAGE_MANAGER");
    }

    #[test]
    fn when_turned_off_then_no_settings_file_is_written() {
        let (env, _envelope) = refusal(&["update", "checks", "off"]);
        assert!(!updates::settings_path(&env.data).exists());
    }
}
