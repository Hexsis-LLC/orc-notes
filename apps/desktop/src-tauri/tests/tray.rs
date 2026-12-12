//! The tray icon on Linux (release-arch-linux FR-019, AC-015, ADR 0014) and
//! the menu bar item on macOS (close-to-menu-bar FR-006), where the window
//! comes back when closing it kept Orc Notes running.
//! What a close does is `tests/close.rs`'s.

use orcnotes_desktop::tray;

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

// close-to-menu-bar FR-006: the menu bar's 18 pt at 2×.
#[test]
fn given_the_menu_bar_item_then_its_template_image_is_36_px_tall() {
    assert_eq!(tray::MENU_BAR_ICON.height(), 36);
}

// close-to-menu-bar FR-006: macOS draws the template in the menu bar's own
// colour, so the image must be a template and show the mark, not text.
#[test]
fn given_the_app_s_tray_on_macos_then_it_is_a_template_with_no_title() {
    let tray = include_str!("../src/tray.rs");
    let macos = tray
        .split_once(
            r#"#[cfg(target_os = "macos")]
    let tray = tray"#,
        )
        .and_then(|(_, rest)| rest.split_once(';'))
        .map(|(builder, _)| builder)
        .unwrap();
    assert!(macos.contains(".icon_templated(MENU_BAR_ICON)") && !macos.contains(".title("));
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
