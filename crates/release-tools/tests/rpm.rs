//! The `.rpm`, written from the folder the Linux build stages for its
//! tarball (release-deb-rpm FR-002, FR-003, AC-002 to AC-004).

use release_tools::rpm_package::{BUILD_HOST, PackagedFile, build, files, parse};
use tempfile::TempDir;

const MTIME: u64 = 1_764_600_000;

fn requires() -> Vec<String> {
    vec![
        "libc.so.6()(64bit)".to_owned(),
        "libc.so.6(GLIBC_2.34)(64bit)".to_owned(),
        "xdg-utils".to_owned(),
    ]
}

mod given_a_staged_folder {
    use super::*;

    mod when_the_rpm_is_built {
        use super::*;

        fn act() -> Vec<u8> {
            let stage = stage();
            build(stage.path(), "0.4.0", 1, &requires(), MTIME).unwrap()
        }

        #[test]
        fn then_it_is_orc_notes_0_4_0_release_1_for_x86_64() {
            let package = parse(&act()).unwrap();
            let metadata = &package.metadata;
            assert_eq!(
                (
                    metadata.get_name().unwrap(),
                    metadata.get_version().unwrap(),
                    metadata.get_release().unwrap(),
                    metadata.get_arch().unwrap(),
                ),
                ("orc-notes", "0.4.0", "1", "x86_64")
            );
        }

        #[test]
        fn then_its_packager_is_hexsis_and_its_build_host_names_no_machine() {
            let package = parse(&act()).unwrap();
            let metadata = &package.metadata;
            assert_eq!(
                (
                    metadata.get_packager().unwrap(),
                    metadata.get_vendor().unwrap(),
                    metadata.get_build_host().unwrap(),
                ),
                (
                    "Hexsis Limited <no-reply@hexsis.com>",
                    "Hexsis Limited",
                    BUILD_HOST
                )
            );
        }

        #[test]
        fn then_it_requires_exactly_what_it_was_given_beside_rpm_s_own_features() {
            let package = parse(&act()).unwrap();
            let names: Vec<String> = package
                .metadata
                .get_requires()
                .unwrap()
                .into_iter()
                .map(|dependency| dependency.name)
                .filter(|name| !name.starts_with("rpmlib("))
                .collect();
            assert_eq!(names, requires());
        }

        #[test]
        fn then_it_installs_exactly_the_app_the_cli_the_desktop_file_the_icons_and_the_licence() {
            let mut listed: Vec<(String, u16)> = files(&act())
                .unwrap()
                .into_iter()
                .filter(|file| !file.is_dir)
                .map(|file| (file.path, file.permissions))
                .collect();
            listed.sort();
            assert_eq!(
                listed,
                [
                    ("/usr/bin/orc-notes".to_owned(), 0o755),
                    ("/usr/bin/orcnotes".to_owned(), 0o755),
                    (
                        "/usr/share/applications/com.hexsis.orcnotes.desktop".to_owned(),
                        0o644
                    ),
                    (
                        "/usr/share/icons/hicolor/128x128/apps/com.hexsis.orcnotes.png".to_owned(),
                        0o644
                    ),
                    (
                        "/usr/share/icons/hicolor/256x256/apps/com.hexsis.orcnotes.png".to_owned(),
                        0o644
                    ),
                    (
                        "/usr/share/icons/hicolor/32x32/apps/com.hexsis.orcnotes.png".to_owned(),
                        0o644
                    ),
                    (
                        "/usr/share/icons/hicolor/512x512/apps/com.hexsis.orcnotes.png".to_owned(),
                        0o644
                    ),
                    ("/usr/share/licenses/orc-notes/LICENSE".to_owned(), 0o644),
                ]
            );
        }

        #[test]
        fn then_it_owns_the_licence_s_folder() {
            let folders: Vec<String> = files(&act())
                .unwrap()
                .into_iter()
                .filter(|file| file.is_dir)
                .map(|file| file.path)
                .collect();
            assert_eq!(folders, ["/usr/share/licenses/orc-notes"]);
        }

        #[test]
        fn then_only_the_licence_is_marked_as_the_licence() {
            let licences: Vec<String> = files(&act())
                .unwrap()
                .into_iter()
                .filter(|file| file.license)
                .map(|file| file.path)
                .collect();
            assert_eq!(licences, ["/usr/share/licenses/orc-notes/LICENSE"]);
        }

        #[test]
        fn then_every_file_is_owned_by_root() {
            assert!(
                files(&act())
                    .unwrap()
                    .iter()
                    .all(|file| file.user == "root" && file.group == "root")
            );
        }

        #[test]
        fn then_the_app_holds_the_staged_bytes() {
            let app: PackagedFile = files(&act())
                .unwrap()
                .into_iter()
                .find(|file| file.path == "/usr/bin/orc-notes")
                .unwrap();
            assert_eq!(app.bytes, b"the app");
        }

        #[test]
        fn then_its_build_time_is_the_commit_s() {
            let package = parse(&act()).unwrap();
            assert_eq!(package.metadata.get_build_time().unwrap(), MTIME);
        }
    }

    #[test]
    fn when_it_is_built_twice_then_the_bytes_are_the_same() {
        let stage = stage();
        let build_once = || build(stage.path(), "0.4.0", 1, &requires(), MTIME).unwrap();
        assert!(build_once() == build_once());
    }

    #[test]
    fn when_it_is_built_at_release_2_then_its_release_is_2() {
        let stage = stage();
        let rpm = build(stage.path(), "0.4.0", 2, &requires(), MTIME).unwrap();
        assert_eq!(parse(&rpm).unwrap().metadata.get_release().unwrap(), "2");
    }
}

#[test]
fn given_a_staged_folder_without_the_app_when_the_rpm_is_built_then_it_is_refused_naming_the_file()
{
    let stage = stage();
    std::fs::remove_file(stage.path().join("orc-notes")).unwrap();
    let error = build(stage.path(), "0.4.0", 1, &requires(), MTIME)
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with(&format!(
            "can't read {}",
            stage.path().join("orc-notes").display()
        )),
        "{error}"
    );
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
