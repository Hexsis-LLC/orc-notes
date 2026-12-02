//! The `.deb`, written from the folder the Linux build stages for its
//! tarball (release-deb-rpm FR-002, FR-003, AC-003, AC-004).

use release_tools::deb::{ArchivedFile, archive, build, members, render_control};

use tempfile::TempDir;

const MTIME: u64 = 1_764_600_000;
const DEPENDS: &str = "libc6 (>= 2.34), libwebkit2gtk-4.1-0";

fn control_template() -> String {
    std::fs::read_to_string(format!(
        "{}/../../packaging/deb/control.in",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

mod given_a_staged_folder {
    use super::*;

    mod when_the_deb_is_built {
        use super::*;

        fn act() -> Vec<u8> {
            let stage = stage();
            build(
                stage.path(),
                "0.4.0",
                1,
                &control_template(),
                DEPENDS,
                MTIME,
            )
            .unwrap()
        }

        #[test]
        fn then_its_members_are_debian_binary_control_and_data_in_order() {
            let names: Vec<String> = members(&act())
                .unwrap()
                .into_iter()
                .map(|m| m.name)
                .collect();
            assert_eq!(names, ["debian-binary", "control.tar.gz", "data.tar.gz"]);
        }

        #[test]
        fn then_debian_binary_says_format_2_0() {
            let members = members(&act()).unwrap();
            assert_eq!(members[0].bytes, b"2.0\n");
        }

        #[test]
        fn then_its_control_names_the_package_version_maintainer_and_dependencies() {
            let control = control(&act());
            let fields: Vec<&str> = control
                .lines()
                .filter(|line| {
                    [
                        "Package:",
                        "Version:",
                        "Architecture:",
                        "Maintainer:",
                        "Depends:",
                    ]
                    .iter()
                    .any(|field| line.starts_with(field))
                })
                .collect();
            assert_eq!(
                fields,
                [
                    "Package: orc-notes",
                    "Version: 0.4.0-1",
                    "Architecture: amd64",
                    "Maintainer: Hexsis Limited <no-reply@hexsis.com>",
                    "Depends: libc6 (>= 2.34), libwebkit2gtk-4.1-0, xdg-utils, hicolor-icon-theme",
                ]
            );
        }

        #[test]
        fn then_it_installs_exactly_the_app_the_cli_the_desktop_file_the_icons_and_the_licence() {
            let files: Vec<(String, u32)> = data(&act())
                .into_iter()
                .filter(|file| !file.is_dir)
                .map(|file| (file.path, file.mode))
                .collect();
            assert_eq!(
                files,
                [
                    ("usr/bin/orc-notes".to_owned(), 0o755),
                    ("usr/bin/orcnotes".to_owned(), 0o755),
                    (
                        "usr/share/applications/com.hexsis.orcnotes.desktop".to_owned(),
                        0o644
                    ),
                    ("usr/share/doc/orc-notes/copyright".to_owned(), 0o644),
                    (
                        "usr/share/icons/hicolor/128x128/apps/com.hexsis.orcnotes.png".to_owned(),
                        0o644
                    ),
                    (
                        "usr/share/icons/hicolor/256x256/apps/com.hexsis.orcnotes.png".to_owned(),
                        0o644
                    ),
                    (
                        "usr/share/icons/hicolor/32x32/apps/com.hexsis.orcnotes.png".to_owned(),
                        0o644
                    ),
                    (
                        "usr/share/icons/hicolor/512x512/apps/com.hexsis.orcnotes.png".to_owned(),
                        0o644
                    ),
                ]
            );
        }

        #[test]
        fn then_each_file_holds_the_staged_bytes() {
            let app = data(&act())
                .into_iter()
                .find(|file| file.path == "usr/bin/orc-notes")
                .unwrap();
            assert_eq!(app.bytes, b"the app");
        }

        #[test]
        fn then_every_entry_is_owned_by_root_at_the_commit_s_time() {
            assert!(
                data(&act())
                    .iter()
                    .all(|file| file.uid == 0 && file.gid == 0 && file.mtime == MTIME)
            );
        }

        #[test]
        fn then_md5sums_lists_each_file_by_its_path_without_the_leading_slash() {
            let md5sums = control_file(&act(), "md5sums");
            let paths: Vec<&str> = md5sums
                .lines()
                .map(|line| line.split_once("  ").unwrap().1)
                .collect();
            assert_eq!(paths.len(), 8);
            assert!(paths.contains(&"usr/bin/orcnotes"), "{md5sums}");
        }
    }

    #[test]
    fn when_it_is_built_twice_then_the_bytes_are_the_same() {
        let stage = stage();
        let build_once = || {
            build(
                stage.path(),
                "0.4.0",
                1,
                &control_template(),
                DEPENDS,
                MTIME,
            )
            .unwrap()
        };
        assert!(build_once() == build_once());
    }

    #[test]
    fn when_it_is_built_at_release_2_then_its_version_ends_in_2() {
        let stage = stage();
        let deb = build(
            stage.path(),
            "0.4.0",
            2,
            &control_template(),
            DEPENDS,
            MTIME,
        )
        .unwrap();
        assert!(control(&deb).contains("\nVersion: 0.4.0-2\n"));
    }
}

#[test]
fn given_a_staged_folder_without_the_licence_when_the_deb_is_built_then_it_is_refused_naming_the_file()
 {
    let stage = stage();
    std::fs::remove_file(stage.path().join("LICENSE")).unwrap();
    let error = build(
        stage.path(),
        "0.4.0",
        1,
        &control_template(),
        DEPENDS,
        MTIME,
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.starts_with(&format!(
            "can't read {}",
            stage.path().join("LICENSE").display()
        )),
        "{error}"
    );
}

#[test]
fn given_a_control_template_without_depends_when_it_is_rendered_then_it_is_refused() {
    let template = control_template().replace("{{depends}}, ", "");
    let error = render_control(&template, "0.4.0", 1, 10, DEPENDS)
        .unwrap_err()
        .to_string();
    assert!(error.contains("has no `{{depends}}`"), "{error}");
}

#[test]
fn given_a_control_template_with_an_unknown_placeholder_when_it_is_rendered_then_it_is_refused() {
    let template = format!("{}X-Extra: {{{{other}}}}\n", control_template());
    let error = render_control(&template, "0.4.0", 1, 10, DEPENDS)
        .unwrap_err()
        .to_string();
    assert!(error.contains("`{{other}}`"), "{error}");
}

/// A folder laid out as the Linux build stages the tarball, with stand-in
/// bytes for each file.
fn stage() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let put = |path: &str, bytes: &[u8]| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    put("orc-notes", b"the app");
    put("orcnotes", b"the cli");
    put("com.hexsis.orcnotes.desktop", b"[Desktop Entry]\n");
    for size in ["32x32", "128x128", "256x256", "512x512"] {
        put(&format!("icons/{size}.png"), size.as_bytes());
    }
    put("LICENSE", b"MIT License\n");
    dir
}

fn data(deb: &[u8]) -> Vec<ArchivedFile> {
    archive(deb, "data.tar.gz").unwrap()
}

fn control_file(deb: &[u8], path: &str) -> String {
    let file = archive(deb, "control.tar.gz")
        .unwrap()
        .into_iter()
        .find(|file| file.path == path)
        .unwrap();
    String::from_utf8(file.bytes).unwrap()
}

fn control(deb: &[u8]) -> String {
    control_file(deb, "control")
}
