//! Closing the main window (close-to-menu-bar, issue #192): the close
//! behaviour in `window.json`, the decision a close request gets, the
//! commands Settings › General and the close prompt call, and the Dock icon
//! on macOS. The tray host check is a closure here, so no test needs a
//! session bus; every file lives in a temporary data folder.

mod support;

use orcnotes_desktop::close::{
    self, Choice, CloseAction, CloseBehaviour, DockIcon, can_keep_running, decide,
};
use orcnotes_desktop::commands;
use std::cell::Cell;
use tempfile::TempDir;

// FR-003, AC-001: what each setting does where the window can be kept
// running, and that every setting quits where it can't.
mod given_the_window_can_be_kept_running {
    use super::*;

    #[test]
    fn when_the_setting_is_ask_then_the_close_asks() {
        assert_eq!(decide(CloseBehaviour::Ask, || true), CloseAction::Ask);
    }

    #[test]
    fn when_the_setting_is_keep_running_then_the_window_hides() {
        assert_eq!(
            decide(CloseBehaviour::KeepRunning, || true),
            CloseAction::Hide
        );
    }

    #[test]
    fn when_the_setting_is_quit_then_the_app_quits() {
        assert_eq!(decide(CloseBehaviour::Quit, || true), CloseAction::Quit);
    }
}

mod given_the_window_cant_be_kept_running {
    use super::*;

    #[test]
    fn when_the_setting_is_ask_then_the_app_quits_without_asking() {
        assert_eq!(decide(CloseBehaviour::Ask, || false), CloseAction::Quit);
    }

    #[test]
    fn when_the_setting_is_keep_running_then_the_app_quits() {
        assert_eq!(
            decide(CloseBehaviour::KeepRunning, || false),
            CloseAction::Quit
        );
    }
}

// FR-002: quitting never waits on the session bus.
#[test]
fn given_the_setting_quit_when_a_close_is_decided_then_no_host_is_looked_for() {
    let asked = Cell::new(false);
    decide(CloseBehaviour::Quit, || {
        asked.set(true);
        true
    });
    assert!(!asked.get());
}

// FR-002: on Linux the window can be kept running only while a bar hosts the
// tray icon; on macOS while its menu bar item exists, and the host isn't
// looked for.
mod given_linux_with_its_tray_icon_built {
    use super::*;

    #[test]
    fn when_a_bar_hosts_the_tray_icon_then_the_window_can_be_kept_running() {
        assert!(can_keep_running(true, true, || true));
    }

    #[test]
    fn when_no_bar_hosts_the_tray_icon_then_the_window_cant_be_kept_running() {
        assert!(!can_keep_running(true, true, || false));
    }
}

// Review of #199, L1: an icon that failed to build at launch brings nothing
// back, so the window can't be kept running, and no host is looked for.
mod given_linux_with_no_tray_icon_built {
    use super::*;

    mod when_it_is_asked_whether_the_window_can_be_kept_running {
        use super::*;

        fn act() -> (bool, bool) {
            let asked = Cell::new(false);
            let can = can_keep_running(true, false, || {
                asked.set(true);
                true
            });
            (can, asked.get())
        }

        #[test]
        fn then_it_cant() {
            assert!(!act().0);
        }

        #[test]
        fn then_no_host_is_looked_for() {
            assert!(!act().1);
        }
    }
}

#[test]
fn given_macos_with_no_menu_bar_item_built_when_it_is_asked_whether_the_window_can_be_kept_running_then_it_cant()
 {
    assert!(!can_keep_running(false, false, || true));
}

mod given_macos {
    use super::*;

    mod when_it_is_asked_whether_the_window_can_be_kept_running_with_its_menu_bar_item_built {
        use super::*;

        fn act() -> (bool, bool) {
            let asked = Cell::new(false);
            let can = can_keep_running(false, true, || {
                asked.set(true);
                false
            });
            (can, asked.get())
        }

        #[test]
        fn then_it_can() {
            assert!(act().0);
        }

        #[test]
        fn then_no_host_is_looked_for() {
            assert!(!act().1);
        }
    }

    // FR-007: the Dock icon shows with the window and hides while the app
    // keeps running in the menu bar alone.
    #[test]
    fn when_the_window_is_shown_then_the_dock_icon_is_shown() {
        assert_eq!(close::dock_icon(true), DockIcon::Shown);
    }

    #[test]
    fn when_the_window_is_hidden_then_the_dock_icon_is_hidden() {
        assert_eq!(close::dock_icon(false), DockIcon::Hidden);
    }
}

// FR-001, AC-002: the stored setting, and what a damaged file reads as.
mod given_a_data_folder_with_no_window_file {
    use super::*;

    #[test]
    fn then_the_setting_reads_as_ask() {
        let dir = TempDir::new().unwrap();
        assert_eq!(close::read(dir.path()), CloseBehaviour::Ask);
    }

    mod when_each_setting_is_written {
        use super::*;

        fn act(behaviour: CloseBehaviour) -> CloseBehaviour {
            let dir = TempDir::new().unwrap();
            close::write(dir.path(), behaviour).unwrap();
            close::read(dir.path())
        }

        #[test]
        fn then_ask_reads_back() {
            assert_eq!(act(CloseBehaviour::Ask), CloseBehaviour::Ask);
        }

        #[test]
        fn then_keep_running_reads_back() {
            assert_eq!(
                act(CloseBehaviour::KeepRunning),
                CloseBehaviour::KeepRunning
            );
        }

        #[test]
        fn then_quit_reads_back() {
            assert_eq!(act(CloseBehaviour::Quit), CloseBehaviour::Quit);
        }
    }

    #[test]
    fn when_a_setting_is_written_then_the_file_names_it_as_on_close() {
        let dir = TempDir::new().unwrap();
        close::write(dir.path(), CloseBehaviour::KeepRunning).unwrap();
        let stored: serde_json::Value =
            serde_json::from_slice(&std::fs::read(close::path(dir.path())).unwrap()).unwrap();
        assert_eq!(stored["on_close"], "keep_running");
    }
}

mod given_a_window_file_that_names_no_setting {
    use super::*;

    #[test]
    fn when_it_is_empty_then_the_setting_reads_as_ask() {
        assert_eq!(read_from(""), CloseBehaviour::Ask);
    }

    #[test]
    fn when_it_isnt_json_then_the_setting_reads_as_ask() {
        assert_eq!(read_from("quit"), CloseBehaviour::Ask);
    }

    #[test]
    fn when_it_holds_another_value_then_the_setting_reads_as_ask() {
        assert_eq!(
            read_from(r#"{"on_close": "minimise"}"#),
            CloseBehaviour::Ask
        );
    }

    #[test]
    fn when_it_has_no_on_close_field_then_the_setting_reads_as_ask() {
        assert_eq!(read_from("{}"), CloseBehaviour::Ask);
    }

    #[test]
    fn when_it_holds_another_value_then_the_reason_names_the_file() {
        let dir = TempDir::new().unwrap();
        std::fs::write(close::path(dir.path()), r#"{"on_close": 1}"#).unwrap();
        let why = close::read_checked(dir.path()).unwrap_err();
        assert!(why.contains(close::FILE), "{why}");
    }
}

// FR-011, AC-002: Settings › General's commands.
mod given_the_close_behaviour_commands {
    use super::*;

    #[test]
    fn when_the_behaviour_is_read_then_it_says_whether_the_window_can_be_kept_running() {
        let dir = TempDir::new().unwrap();
        let (state, _home) = support::state(dir.path());
        let read = commands::close_behaviour(&state, false).unwrap();
        assert_eq!(read["can_keep_running"], false);
    }

    mod when_keep_running_is_set {
        use super::*;

        fn act() -> (serde_json::Value, CloseBehaviour) {
            let dir = TempDir::new().unwrap();
            let (state, _home) = support::state(dir.path());
            let answer = commands::set_close_behaviour(&state, "keep_running", true).unwrap();
            (answer, close::read(dir.path()))
        }

        #[test]
        fn then_it_is_stored() {
            assert_eq!(act().1, CloseBehaviour::KeepRunning);
        }

        #[test]
        fn then_the_answer_reads_it_back() {
            assert_eq!(act().0["on_close"], "keep_running");
        }
    }

    mod when_a_value_that_names_no_behaviour_is_set {
        use super::*;

        fn act() -> (String, bool) {
            let dir = TempDir::new().unwrap();
            let (state, _home) = support::state(dir.path());
            let error = commands::set_close_behaviour(&state, "minimise", true).unwrap_err();
            (error.code, close::path(dir.path()).exists())
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().0, "INVALID_INPUT");
        }

        #[test]
        fn then_no_file_is_written() {
            assert!(!act().1);
        }
    }
}

// FR-005, review of #199 L2: the prompt's Keep running checks again that
// the window can be kept running, and quits where it no longer can.
mod given_the_close_prompt_answered_keep_running {
    use super::*;

    #[test]
    fn when_the_window_can_still_be_kept_running_then_it_hides() {
        assert_eq!(
            close::answer(Choice::KeepRunning, || true),
            CloseAction::Hide
        );
    }

    #[test]
    fn when_the_window_can_no_longer_be_kept_running_then_the_app_quits() {
        assert_eq!(
            close::answer(Choice::KeepRunning, || false),
            CloseAction::Quit
        );
    }
}

mod given_the_close_prompt_answered_quit {
    use super::*;

    mod when_the_answer_is_decided {
        use super::*;

        fn act() -> (CloseAction, bool) {
            let asked = Cell::new(false);
            let action = close::answer(Choice::Quit, || {
                asked.set(true);
                true
            });
            (action, asked.get())
        }

        #[test]
        fn then_the_app_quits() {
            assert_eq!(act().0, CloseAction::Quit);
        }

        #[test]
        fn then_no_host_is_looked_for() {
            assert!(!act().1);
        }
    }
}

// FR-005, AC-002: the close prompt's answer remembers it only when asked.
mod given_the_close_prompt {
    use super::*;

    mod when_quit_is_answered_with_dont_ask_again {
        use super::*;

        fn act() -> (Choice, CloseBehaviour) {
            let dir = TempDir::new().unwrap();
            let (state, _home) = support::state(dir.path());
            let choice = commands::answer_close(&state, "quit", true).unwrap();
            (choice, close::read(dir.path()))
        }

        #[test]
        fn then_the_answer_is_quit() {
            assert_eq!(act().0, Choice::Quit);
        }

        #[test]
        fn then_quit_is_stored() {
            assert_eq!(act().1, CloseBehaviour::Quit);
        }
    }

    mod when_keep_running_is_answered_without_dont_ask_again {
        use super::*;

        fn act() -> (Choice, bool) {
            let dir = TempDir::new().unwrap();
            let (state, _home) = support::state(dir.path());
            let choice = commands::answer_close(&state, "keep_running", false).unwrap();
            (choice, close::path(dir.path()).exists())
        }

        #[test]
        fn then_the_answer_is_keep_running() {
            assert_eq!(act().0, Choice::KeepRunning);
        }

        #[test]
        fn then_nothing_is_stored() {
            assert!(!act().1);
        }
    }

    #[test]
    fn when_the_answer_names_no_choice_then_it_is_refused_as_invalid_input() {
        let dir = TempDir::new().unwrap();
        let (state, _home) = support::state(dir.path());
        let error = commands::answer_close(&state, "ask", true).unwrap_err();
        assert_eq!(error.code, "INVALID_INPUT");
    }
}

/// The setting read from a `window.json` holding `text`.
fn read_from(text: &str) -> CloseBehaviour {
    let dir = TempDir::new().unwrap();
    std::fs::write(close::path(dir.path()), text).unwrap();
    close::read(dir.path())
}
