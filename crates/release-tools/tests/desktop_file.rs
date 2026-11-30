//! The Linux package's desktop file, `packaging/linux/com.hexsis.orcnotes.desktop`
//! (release-arch-linux FR-009, AC-008, ADR 0014): it starts the installed app
//! with any `orcnotes://` link, registers both schemes the app opens, and
//! matches the window's app ID, so the launcher and the compositor find its
//! name and icon.

const PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../packaging/linux/com.hexsis.orcnotes.desktop"
);

fn entry(key: &str) -> Option<String> {
    std::fs::read_to_string(PATH)
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{key}=")).map(str::to_owned))
}

#[test]
fn given_the_desktop_file_then_it_starts_the_installed_app_with_the_link() {
    assert_eq!(entry("Exec").as_deref(), Some("orc-notes %u"));
}

#[test]
fn given_the_desktop_file_then_it_opens_both_schemes() {
    assert_eq!(
        entry("MimeType").as_deref(),
        Some("x-scheme-handler/orcnotes;x-scheme-handler/ornotes;")
    );
}

#[test]
fn given_the_desktop_file_then_its_icon_and_window_class_are_the_app_id() {
    assert_eq!(
        (entry("Icon"), entry("StartupWMClass")),
        (
            Some("com.hexsis.orcnotes".to_owned()),
            Some("com.hexsis.orcnotes".to_owned())
        )
    );
}

// desktop-file-validate comes with desktop-file-utils, which Arch Linux
// installs with any desktop; on a system without it this test says so and
// checks nothing.
#[cfg(target_os = "linux")]
#[test]
fn given_the_desktop_file_when_desktop_file_validate_checks_it_then_it_passes() {
    let validate = std::path::Path::new("/usr/bin/desktop-file-validate");
    if !validate.exists() {
        eprintln!("desktop-file-validate isn't installed, so the desktop file isn't validated");
        return;
    }
    let output = std::process::Command::new(validate)
        .arg(PATH)
        .output()
        .unwrap();
    assert!(
        output.status.success() && output.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}
