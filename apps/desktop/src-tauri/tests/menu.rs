//! The app menu's items (FR-020, FR-027): Refresh re-reads through the
//! `refresh` event instead of reloading the webview, and the other items the
//! front end acts on reach it as a `menu` event naming the item.

use orcnotes_desktop::menu::{Item, event_for};
use serde_json::json;

mod given_the_menu_items {
    use super::*;

    #[test]
    fn when_refresh_is_chosen_then_the_refresh_event_is_sent() {
        assert_eq!(event_for(Item::Refresh), ("refresh", None));
    }

    #[test]
    fn when_the_others_are_chosen_then_each_is_named_in_a_menu_event() {
        let sent: Vec<(&str, serde_json::Value)> = [
            Item::About,
            Item::Settings,
            Item::OpenReference,
            Item::CopyLink,
        ]
        .into_iter()
        .map(|item| {
            let (name, payload) = event_for(item);
            (name, serde_json::to_value(payload).unwrap())
        })
        .collect();
        assert_eq!(
            sent,
            [
                ("menu", json!({"item": "about"})),
                ("menu", json!({"item": "settings"})),
                ("menu", json!({"item": "open-reference"})),
                ("menu", json!({"item": "copy-link"})),
            ]
        );
    }

    #[test]
    fn when_an_id_is_looked_up_then_it_names_its_item_and_no_other() {
        let found: Vec<Option<Item>> = [
            "about",
            "settings",
            "open-reference",
            "copy-link",
            "refresh",
            "quit",
        ]
        .into_iter()
        .map(Item::from_id)
        .collect();
        assert_eq!(
            found,
            [
                Some(Item::About),
                Some(Item::Settings),
                Some(Item::OpenReference),
                Some(Item::CopyLink),
                Some(Item::Refresh),
                None
            ]
        );
    }
}

mod given_a_data_folder_that_doesnt_exist {
    use orcnotes_desktop::applog;

    #[test]
    fn when_the_log_opens_then_its_folder_is_the_users_alone() {
        let parent = tempfile::tempdir().unwrap();
        let dir = parent.path().join("data");

        applog::open(&dir).unwrap();

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0);
        }
    }
}
