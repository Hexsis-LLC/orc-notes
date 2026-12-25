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
        assert_eq!(config()["identifier"], "com.hexsis.orcnotes");
    }

    #[test]
    fn then_the_product_name_is_orc_notes() {
        assert_eq!(config()["productName"], "Orc Notes");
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

    // desktop-layout-linux FR-001: every view works from a phone's width.
    #[test]
    fn then_the_window_can_narrow_to_a_phone_s_360_px() {
        assert_eq!(config()["app"]["windows"][0]["minWidth"], 360);
    }

    #[test]
    fn then_the_window_keeps_its_480_px_minimum_height() {
        assert_eq!(config()["app"]["windows"][0]["minHeight"], 480);
    }

    #[test]
    fn then_the_category_is_developer_tools() {
        assert_eq!(config()["bundle"]["category"], "DeveloperTool");
    }

    #[test]
    fn then_the_minimum_macos_is_13() {
        assert_eq!(config()["bundle"]["macOS"]["minimumSystemVersion"], "13.0");
    }

    // Pinned: the app opens orcnotes:// references, and old ornotes:// links
    // from before the rename, which it rewrites (rename track FR-007).
    #[test]
    fn then_it_registers_the_orcnotes_scheme_and_the_old_ornotes_one() {
        assert_eq!(
            config()["plugins"]["deep-link"]["desktop"]["schemes"],
            serde_json::json!(["orcnotes", "ornotes"])
        );
    }

    // The updater's config is read when the plugin loads, so it must carry
    // the key the app embeds and the endpoint the core names
    // (release-homebrew FR-010).
    #[test]
    fn then_the_updaters_public_key_is_the_one_the_app_embeds() {
        assert_eq!(
            config()["plugins"]["updater"]["pubkey"],
            orcnotes_core::updates::UPDATER_PUBLIC_KEY
        );
    }

    #[test]
    fn then_the_updater_reads_the_core_s_endpoint() {
        assert_eq!(
            config()["plugins"]["updater"]["endpoints"],
            serde_json::json!([orcnotes_core::updates::UPDATER_ENDPOINT])
        );
    }

    #[test]
    fn then_the_icons_are_the_icns_the_pngs_and_the_icon_composer_file() {
        assert_eq!(
            config()["bundle"]["icon"],
            serde_json::json!([
                "icons/32x32.png",
                "icons/128x128.png",
                "icons/128x128@2x.png",
                "icons/icon.icns",
                "icons/icon.png",
                "icons/Icon.icon"
            ])
        );
    }

    #[test]
    fn then_every_listed_icon_exists() {
        let missing: Vec<String> = config()["bundle"]["icon"]
            .as_array()
            .expect("bundle.icon is a list")
            .iter()
            .map(|icon| icon.as_str().expect("an icon path").to_owned())
            .filter(|icon| {
                !std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join(icon)
                    .exists()
            })
            .collect();
        assert_eq!(missing, Vec::<String>::new());
    }
}

/// The Icon Composer file macOS 26 and later read for the light and dark
/// icons (FR-045): its fill and its mark each have a dark variant, written
/// as the first entry's default and an `appearance` entry, the form `actool`
/// compiles.
mod given_the_icon_composer_file {
    fn icon() -> serde_json::Value {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/icons/Icon.icon/icon.json"
        ))
        .expect("icon.json is readable");
        serde_json::from_str(&text).expect("icon.json is JSON")
    }

    #[test]
    fn then_its_fill_has_a_dark_variant() {
        let appearances: Vec<serde_json::Value> = icon()["fill-specializations"]
            .as_array()
            .expect("fill-specializations is a list")
            .iter()
            .map(|entry| entry["appearance"].clone())
            .collect();
        assert_eq!(appearances, [serde_json::Value::Null, "dark".into()]);
    }

    #[test]
    fn then_its_mark_has_a_dark_variant_and_both_files_exist() {
        let layer = &icon()["groups"][0]["layers"][0];
        let images: Vec<String> = layer["image-name-specializations"]
            .as_array()
            .expect("image-name-specializations is a list")
            .iter()
            .map(|entry| entry["value"].as_str().expect("an image name").to_owned())
            .filter(|name| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("icons/Icon.icon/Assets")
                    .join(name)
                    .exists()
            })
            .collect();
        assert_eq!(images, ["mark-light.svg", "mark-dark.svg"]);
    }
}

// Windows' own config, which Tauri merges over `tauri.conf.json` there
// (ADR 0032).
mod given_windows_s_tauri_config {
    fn bundle() -> serde_json::Value {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tauri.windows.conf.json"
        ))
        .expect("tauri.windows.conf.json is readable");
        let config: serde_json::Value =
            serde_json::from_str(&text).expect("tauri.windows.conf.json is JSON");
        config["bundle"].clone()
    }

    #[test]
    fn then_the_installer_needs_no_administrator() {
        assert_eq!(bundle()["windows"]["nsis"]["installMode"], "currentUser");
    }

    // Without them, an update while an agent runs the CLI leaves half an
    // install (windows-updater FR-004). try-windows-installer.sh checks what
    // they do.
    #[test]
    fn then_its_hooks_run_before_an_install_and_before_an_uninstall() {
        let hooks = bundle()["windows"]["nsis"]["installerHooks"]
            .as_str()
            .expect("the installer has hooks")
            .to_owned();
        let text =
            std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(hooks))
                .expect("the hooks' file is readable");
        for hook in ["NSIS_HOOK_PREINSTALL", "NSIS_HOOK_PREUNINSTALL"] {
            assert!(text.contains(&format!("!macro {hook}\n")), "{hook}");
        }
    }

    #[test]
    fn then_every_icon_it_names_exists() {
        let missing: Vec<String> = bundle()["icon"]
            .as_array()
            .expect("the bundle names its icons")
            .iter()
            .map(|icon| icon.as_str().unwrap().to_owned())
            .filter(|icon| {
                !std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join(icon)
                    .exists()
            })
            .collect();
        assert_eq!(missing, Vec::<String>::new());
    }
}
