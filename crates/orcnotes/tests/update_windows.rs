//! On Windows the user updates Orc Notes by running its newest installer, and
//! the app has no updater, so `orcnotes update` and `orcnotes update checks`
//! refuse with `UPDATES_FROM_INSTALLER`, reading and writing no
//! `settings.json` (windows-release FR-005). `commands/update.rs` pins the
//! message on every platform.
#![cfg(windows)]

mod support;

use orcnotes_core::updates;
use support::Env;

mod given_windows_when_update_runs {
    use super::*;

    fn act() -> (Env, support::Run) {
        let env = Env::new();
        let run = env.run(&["--json", "update"]);
        (env, run)
    }

    #[test]
    fn then_it_is_refused_with_updates_from_installer() {
        assert_eq!(act().1.json()["error"]["code"], "UPDATES_FROM_INSTALLER");
    }

    #[test]
    fn then_no_settings_file_is_written() {
        let (env, _run) = act();
        assert!(!updates::settings_path(&env.data).exists());
    }
}

mod given_windows_when_update_checks_are_turned_off {
    use super::*;

    fn act() -> (Env, support::Run) {
        let env = Env::new();
        let run = env.run(&["--json", "update", "checks", "off"]);
        (env, run)
    }

    #[test]
    fn then_it_is_refused_with_updates_from_installer() {
        assert_eq!(act().1.json()["error"]["code"], "UPDATES_FROM_INSTALLER");
    }

    #[test]
    fn then_no_settings_file_is_written() {
        let (env, _run) = act();
        assert!(!updates::settings_path(&env.data).exists());
    }
}
