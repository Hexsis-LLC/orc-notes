//! `release-tools deb` and `package-files`, run as `build-linux.sh` runs
//! them, on a folder staged with real ELF binaries: copies of this test
//! (release-deb-rpm FR-004, FR-008, AC-005).

use assert_cmd::Command;
use release_tools::elf;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

mod given_a_table_that_maps_exactly_the_libraries_the_binaries_link {
    use super::*;

    mod when_the_deb_is_written {
        use super::*;

        fn act() -> (TempDir, std::process::Output) {
            let dir = stage();
            std::fs::write(dir.path().join("shlibs"), table_for_this_test()).unwrap();
            let output = deb(dir.path());
            (dir, output)
        }

        #[test]
        fn then_it_succeeds() {
            let (_dir, output) = act();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        #[test]
        fn then_package_files_lists_the_eight_files_with_the_app_s_digest() {
            let (dir, _output) = act();
            let listed = Command::cargo_bin("release-tools")
                .unwrap()
                .arg("package-files")
                .arg(dir.path().join("out.deb"))
                .output()
                .unwrap();
            let text = String::from_utf8(listed.stdout).unwrap();
            let app = format!("755 /usr/bin/orc-notes {}", sha256_of(&this_test()));
            assert_eq!(
                (text.lines().count(), text.lines().any(|line| line == app)),
                (8, true),
                "{text}"
            );
        }
    }
}

#[test]
fn given_the_release_table_and_binaries_that_link_fewer_libraries_when_the_deb_is_written_then_it_is_refused_naming_the_stale_entries()
 {
    let dir = stage();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/deb/shlibs"),
        dir.path().join("shlibs"),
    )
    .unwrap();

    let output = deb(dir.path());

    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        !output.status.success() && stderr.contains("which no binary links"),
        "{stderr}"
    );
}

#[test]
fn given_staged_binaries_when_the_rpm_is_written_then_package_files_lists_the_eight_files_with_the_cli_s_digest()
 {
    let dir = stage();
    Command::cargo_bin("release-tools")
        .unwrap()
        .arg("rpm")
        .arg("--stage")
        .arg(dir.path().join("stage"))
        .args(["--mtime", "1764600000", "--out"])
        .arg(dir.path().join("out.rpm"))
        .assert()
        .success();

    let listed = Command::cargo_bin("release-tools")
        .unwrap()
        .arg("package-files")
        .arg(dir.path().join("out.rpm"))
        .output()
        .unwrap();

    let text = String::from_utf8(listed.stdout).unwrap();
    let cli = format!("755 /usr/bin/orcnotes {}", sha256_of(&this_test()));
    assert_eq!(
        (text.lines().count(), text.lines().any(|line| line == cli)),
        (8, true),
        "{text}"
    );
}

#[test]
fn given_a_file_that_isn_t_a_package_when_its_files_are_listed_then_it_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.txt");
    std::fs::write(&path, "text").unwrap();
    Command::cargo_bin("release-tools")
        .unwrap()
        .arg("package-files")
        .arg(&path)
        .assert()
        .code(1);
}

fn this_test() -> PathBuf {
    std::env::current_exe().unwrap()
}

/// A folder staged as the Linux build stages it, with this test as both
/// binaries.
fn stage() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let stage = dir.path().join("stage");
    std::fs::create_dir_all(stage.join("icons")).unwrap();
    for name in ["orc-notes", "orcnotes"] {
        std::fs::copy(this_test(), stage.join(name)).unwrap();
    }
    std::fs::write(
        stage.join("com.hexsis.orcnotes.desktop"),
        "[Desktop Entry]\n",
    )
    .unwrap();
    for size in ["32x32", "128x128", "256x256", "512x512"] {
        std::fs::write(stage.join(format!("icons/{size}.png")), size).unwrap();
    }
    std::fs::write(stage.join("LICENSE"), "MIT License\n").unwrap();
    dir
}

/// Runs `release-tools deb` on the folder `stage` makes, with its `shlibs`.
fn deb(dir: &Path) -> std::process::Output {
    Command::cargo_bin("release-tools")
        .unwrap()
        .arg("deb")
        .arg("--stage")
        .arg(dir.join("stage"))
        .arg("--control")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/deb/control.in"))
        .arg("--shlibs")
        .arg(dir.join("shlibs"))
        .args(["--mtime", "1764600000", "--out"])
        .arg(dir.join("out.deb"))
        .output()
        .unwrap()
}

/// A soname table mapping each library this test links.
fn table_for_this_test() -> String {
    let needs = elf::read("this test", &std::fs::read(this_test()).unwrap()).unwrap();
    needs
        .sonames
        .iter()
        .map(|soname| format!("{soname}\tpackage-of-{soname}\n"))
        .collect()
}

fn sha256_of(path: &Path) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(std::fs::read(path).unwrap())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
