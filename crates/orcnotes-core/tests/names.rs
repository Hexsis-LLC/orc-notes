//! The product's names live in `names`; every other place that states one
//! must agree with it, so a rename changes them together (rename track FR-002).

use orcnotes_core::{names, skill, store, updates};
use std::path::PathBuf;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tauri_config() -> serde_json::Value {
    let text =
        std::fs::read_to_string(workspace_root().join("apps/desktop/src-tauri/tauri.conf.json"))
            .unwrap();
    serde_json::from_str(&text).unwrap()
}

mod given_the_desktop_apps_tauri_config {
    use super::*;

    #[test]
    fn then_its_product_name_is_the_products() {
        assert_eq!(tauri_config()["productName"], names::PRODUCT);
    }

    #[test]
    fn then_its_identifier_is_the_bundle_identifier() {
        assert_eq!(tauri_config()["identifier"], names::IDENTIFIER);
    }

    #[test]
    fn then_its_main_window_is_titled_with_the_products_name() {
        assert_eq!(tauri_config()["app"]["windows"][0]["title"], names::PRODUCT);
    }

    // The app still opens links from before the rename, gently (FR-007).
    #[test]
    fn then_its_deep_links_include_the_old_reference_scheme() {
        let config = tauri_config();
        let schemes = config["plugins"]["deep-link"]["desktop"]["schemes"]
            .as_array()
            .unwrap();
        assert!(schemes.iter().any(|scheme| scheme == names::legacy::SCHEME));
    }

    #[test]
    fn then_its_deep_links_include_the_reference_scheme() {
        let config = tauri_config();
        let schemes = config["plugins"]["deep-link"]["desktop"]["schemes"]
            .as_array()
            .unwrap();
        assert!(schemes.iter().any(|scheme| scheme == names::SCHEME));
    }
}

mod given_the_skill {
    use super::*;

    #[test]
    fn then_its_frontmatter_names_the_skill() {
        let name = skill::SKILL
            .lines()
            .find_map(|line| line.strip_prefix("name: "))
            .unwrap();
        assert_eq!(name, names::SKILL);
    }

    #[test]
    fn then_it_installs_into_a_folder_named_for_the_skill() {
        let path = skill::path_in(std::path::Path::new("/config"));
        assert_eq!(path.parent().unwrap().file_name().unwrap(), names::SKILL);
    }
}

mod given_the_store {
    use super::*;

    #[test]
    fn then_the_data_folder_is_named_for_the_bundle_identifier() {
        assert_eq!(store::APP_IDENTIFIER, names::IDENTIFIER);
    }

    #[test]
    fn then_the_database_file_is_the_named_one() {
        assert_eq!(store::DATABASE_FILE, names::DATABASE_FILE);
    }

    #[test]
    fn then_the_data_folder_variable_is_the_named_one() {
        assert_eq!(store::DATA_DIR_ENV, names::DATA_DIR_ENV);
    }
}

mod given_the_updates_module {
    use super::*;

    #[test]
    fn then_releases_come_from_the_named_repository() {
        assert_eq!(updates::RELEASE_REPOSITORY, names::REPOSITORY);
    }

    #[test]
    fn then_the_repository_page_is_the_named_repositorys() {
        assert_eq!(
            updates::REPOSITORY_URL,
            format!("https://github.com/{}", names::REPOSITORY)
        );
    }
}
