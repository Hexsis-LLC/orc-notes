//! Closing the main window, and the tray icon on Linux (release-arch-linux
//! FR-019, AC-015, ADR 0014). macOS hides the window, and its Dock icon
//! brings it back. Linux hides it to the tray icon while a
//! StatusNotifierItem host, such as Omarchy's bar, shows the icon, and quits
//! when none does, so the window is never left where nothing can bring it
//! back. The host check is a closure here, so no test needs a session bus.

use orcnotes_desktop::tray::{self, CloseAction};
use std::cell::Cell;

mod given_linux {
    use super::*;

    #[test]
    fn when_the_window_closes_while_a_host_shows_the_icon_then_it_hides() {
        assert_eq!(tray::close_action(true, || true), CloseAction::Hide);
    }

    #[test]
    fn when_the_window_closes_with_no_host_then_the_app_quits() {
        assert_eq!(tray::close_action(true, || false), CloseAction::Quit);
    }
}

mod given_macos {
    use super::*;

    mod when_the_window_closes {
        use super::*;

        fn act() -> (CloseAction, usize) {
            let asked = Cell::new(0);
            let action = tray::close_action(false, || {
                asked.set(asked.get() + 1);
                false
            });
            (action, asked.get())
        }

        #[test]
        fn then_it_hides() {
            assert_eq!(act().0, CloseAction::Hide);
        }

        #[test]
        fn then_no_host_is_looked_for() {
            assert_eq!(act().1, 0);
        }
    }
}

// Pinned: the tray's menu is Show, then Quit.
#[test]
fn given_the_tray_s_menu_then_it_is_show_then_quit() {
    assert_eq!(
        tray::MENU,
        [
            (tray::SHOW, "Show Orc Notes"),
            (tray::QUIT, "Quit Orc Notes")
        ]
    );
}

// desktop-layout-linux FR-023: bars name the item by its title, not "main".
#[test]
fn given_the_tray_then_its_title_is_the_product_s_name() {
    assert_eq!(tray::TITLE, "Orc Notes");
}

// desktop-layout-linux FR-024: bars scale a large icon down, sharp.
#[test]
fn given_the_tray_then_its_icon_is_256_px_square() {
    assert_eq!((tray::ICON.width(), tray::ICON.height()), (256, 256));
}

// A left click on the icon, once released, shows the window; other clicks
// don't (release-arch-linux FR-019). Tauri's `linux-ksni` tray delivers them.
#[cfg(target_os = "linux")]
mod given_a_click_on_the_tray_icon {
    use orcnotes_desktop::tray::click_shows_window;
    use tauri::tray::{MouseButton, MouseButtonState};

    #[test]
    fn when_it_is_a_left_click_released_then_it_shows_the_window() {
        assert!(click_shows_window(MouseButton::Left, MouseButtonState::Up));
    }

    #[test]
    fn when_it_is_a_middle_click_then_it_shows_nothing() {
        assert!(!click_shows_window(
            MouseButton::Middle,
            MouseButtonState::Up
        ));
    }

    #[test]
    fn when_the_left_button_is_only_pressed_then_it_shows_nothing() {
        assert!(!click_shows_window(
            MouseButton::Left,
            MouseButtonState::Down
        ));
    }
}

// The tray speaks StatusNotifierItem itself, which delivers clicks, and the
// window takes its Wayland app ID from the identifier, which matches the
// desktop file (ADR 0014).
#[test]
fn given_the_manifest_then_linux_s_tauri_has_the_ksni_tray() {
    let manifest = include_str!("../Cargo.toml");
    assert!(manifest.contains(r#"features = ["tray-icon", "linux-ksni"]"#));
}

// The tray needs the session bus. Without one the app still starts, and
// closing the window quits it, so a failed tray never stops the app
// (release-arch-linux FR-019).
#[test]
fn given_the_app_s_setup_then_a_tray_that_fails_to_build_doesnt_stop_it() {
    let lib = include_str!("../src/lib.rs");
    assert!(
        lib.contains("if let Err(error) = tray::build(app.handle())")
            && !lib.contains("tray::build(app.handle())?"),
        "the tray's build error must be logged, not returned from setup"
    );
}

// Closing the window asks the session bus for a tray host on the main thread,
// so a bar that never answers must not freeze the window: past a time limit,
// the answer counts as no host, and closing quits (review #60 round 1).
mod given_a_time_limit_on_the_host_check {
    use orcnotes_desktop::tray::answer_within;
    use std::time::{Duration, Instant};

    #[test]
    fn when_the_bus_answers_in_time_then_its_answer_counts() {
        assert!(answer_within(Duration::from_millis(500), || true));
    }

    mod when_the_bus_never_answers {
        use super::*;

        fn act() -> (bool, Duration) {
            let started = Instant::now();
            let answer = answer_within(Duration::from_millis(100), || {
                std::thread::sleep(Duration::from_secs(5));
                true
            });
            (answer, started.elapsed())
        }

        #[test]
        fn then_it_counts_as_no_host() {
            assert!(!act().0);
        }

        #[test]
        fn then_it_gives_up_at_the_limit() {
            assert!(act().1 < Duration::from_secs(2));
        }
    }
}
