//! The debug check of the macOS chrome: the traffic lights' centres must be
//! the unified toolbar band's centre, within 1 pt.
#![cfg(target_os = "macos")]

use orcnotes_desktop::macos::Chrome;

fn chrome(centres: [f64; 3]) -> Chrome {
    Chrome {
        band: 52.0,
        buttons: vec![(19.0, centres[0]), (42.0, centres[1]), (65.0, centres[2])],
        band_click_lands_on: String::new(),
    }
}

mod given_a_52_pt_band {
    use super::*;

    #[test]
    fn when_the_buttons_centre_at_26_then_they_are_centred() {
        assert!(chrome([26.0, 26.0, 26.0]).centred());
    }

    #[test]
    fn when_one_button_is_2_pt_off_then_they_are_not_centred() {
        assert!(!chrome([26.0, 28.0, 26.0]).centred());
    }

    #[test]
    fn when_no_button_was_found_then_they_are_not_centred() {
        let none = Chrome {
            buttons: vec![],
            ..chrome([26.0; 3])
        };
        assert!(!none.centred());
    }
}
