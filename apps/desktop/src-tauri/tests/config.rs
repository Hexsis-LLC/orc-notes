//! The app's identity in `tauri.conf.json` (FR-001, FR-044): the identifier
//! ADR 0002 names, the product name people see, the Cargo workspace's
//! version, so the app, the CLI, and the skill share one number, and the
//! bundle's metadata, which Tauri writes into `Info.plist`.

fn config() -> serde_json::Value {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tauri.conf.json"))
        .expect("tauri.conf.json is readable");
    serde_json::from_str(&text).expect("tauri.conf.json is JSON")
}

mod given_the_tauri_config {
    use super::config;

    #[test]
    fn then_the_identifier_is_the_one_adr_0002_names() {
        assert_eq!(config()["identifier"], "com.exaby73.ornotes");
    }

    #[test]
    fn then_the_product_name_is_or_notes() {
        assert_eq!(config()["productName"], "OR Notes");
    }

    #[test]
    fn then_it_sets_no_version_so_the_workspace_version_applies() {
        assert!(config().get("version").is_none());
    }

    #[test]
    fn then_the_bundle_version_is_left_to_the_workspace_version_too() {
        assert!(config()["bundle"]["macOS"].get("bundleVersion").is_none());
    }

    #[test]
    fn then_the_crate_takes_the_workspace_version() {
        let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
            .expect("Cargo.toml is readable");
        assert!(
            manifest
                .lines()
                .any(|line| line.trim() == "version.workspace = true")
        );
    }

    #[test]
    fn then_the_copyright_matches_the_licence() {
        // The holder and year live in `LICENSE`, so a new holder changes
        // `LICENSE` and `bundle.copyright` together.
        let licence =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../LICENSE"))
                .expect("LICENSE is readable");
        let holder = licence
            .lines()
            .find_map(|line| line.strip_prefix("Copyright (c) "))
            .expect("LICENSE names its copyright holder");
        assert_eq!(
            config()["bundle"]["copyright"],
            format!("© {holder}. MIT License.")
        );
    }

    #[test]
    fn then_the_window_title_is_the_product_name() {
        assert_eq!(
            config()["app"]["windows"][0]["title"],
            config()["productName"]
        );
    }

    #[test]
    fn then_the_category_is_developer_tools() {
        assert_eq!(config()["bundle"]["category"], "DeveloperTool");
    }

    #[test]
    fn then_the_minimum_macos_is_13() {
        assert_eq!(config()["bundle"]["macOS"]["minimumSystemVersion"], "13.0");
    }

    #[test]
    fn then_it_registers_the_ornotes_scheme() {
        assert_eq!(
            config()["plugins"]["deep-link"]["desktop"]["schemes"],
            serde_json::json!(["ornotes"])
        );
    }
}
