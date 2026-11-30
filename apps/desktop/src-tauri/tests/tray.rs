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
