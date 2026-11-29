//! The app's identity in `tauri.conf.json` (FR-001): the identifier ADR 0002
//! names, the product name people see, and the Cargo workspace's version, so
//! the app, the CLI, and the skill share one number.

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
}
