//! One running app on Linux and on Windows (release-arch-linux FR-009, AC-008,
//! ADR 0014; windows-release FR-002): a second launch, from the launcher or
//! through an `orcnotes://` link, hands its arguments to the running app, over
//! the session bus on Linux and in a window message on Windows, whose deep-link
//! plugin routes any link through `deep_link::open`, and the running app shows
//! its window. The app never registers a scheme at runtime: the package's
//! desktop file or the installer does. A second launch needs a second process,
//! so these tests pin the wiring.

const CARGO: &str = include_str!("../Cargo.toml");
const LIB: &str = include_str!("../src/lib.rs");

#[test]
fn given_the_manifest_then_single_instance_is_a_linux_dependency_with_its_deep_link_feature() {
    let linux = dependencies("cfg(target_os = \"linux\")");
    assert!(
        linux.contains("tauri-plugin-single-instance") && linux.contains("\"deep-link\""),
        "{linux}"
    );
}

#[test]
fn given_the_manifest_then_single_instance_is_a_windows_dependency_with_its_deep_link_feature() {
    let windows = dependencies("cfg(windows)");
    assert!(
        windows.contains("tauri-plugin-single-instance") && windows.contains("\"deep-link\""),
        "{windows}"
    );
}

#[test]
fn given_the_app_s_plugins_then_single_instance_is_registered_before_any_other() {
    let single = LIB.find("tauri_plugin_single_instance::init");
    let first_other = LIB.find(".plugin(tauri_plugin_clipboard_manager::init())");
    assert!(
        matches!((single, first_other), (Some(single), Some(other)) if single < other),
        "single-instance must come first"
    );
}

#[test]
fn given_a_second_launch_then_the_running_app_shows_its_window() {
    assert!(LIB.contains("deep_link::second_launch(app)"));
}

#[test]
fn given_the_app_s_source_then_it_never_registers_a_scheme_at_runtime() {
    let source: String = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))
        .unwrap()
        .map(|item| std::fs::read_to_string(item.unwrap().path()).unwrap_or_default())
        .collect();
    assert!(!source.contains(".register_all(") && !source.contains("deep_link().register("));
}

/// The manifest's dependencies for one target.
fn dependencies(target: &str) -> &'static str {
    CARGO
        .split_once(&format!("[target.'{target}'.dependencies]"))
        .map(|(_, rest)| rest.split("\n[").next().unwrap_or_default())
        .unwrap_or_default()
}
