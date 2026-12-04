//! scripts/release/build-linux.sh, run in a temporary Git repository with
//! stand-ins for `cargo`, `pnpm`, `uname`, `readelf`, `ldconfig`, `pacman`,
//! `desktop-file-validate`, `pkg-config`, and `docker`, so no test builds the
//! real app or installs anything (release-arch-linux FR-010, FR-011, NFR-006,
//! AC-009; release-deb-rpm FR-008, FR-010, AC-002, AC-010):
//! - only a real release carries the release mark;
//! - the package's `depends` must be exactly what the binaries link, plus
//!   the reviewed extras;
//! - the tarball holds exactly what the package installs, and the .deb and
//!   the .rpm the same files;
//! - the .deb and the .rpm are checked in each container before anything is
//!   written to publish;
//! - each refusal comes before anything is built.
//!
//! The stand-in `cargo` and `pnpm` compile tiny binaries with `cc`, because
//! `release-tools` reads the binaries it packages; they link only libc, which
//! the test repository's soname table maps.

mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use support::{Run, Sandbox, git, run};

const STAND_INS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/support/linux-build-stand-ins"
);

/// The libraries the stand-in binaries link, and the package owning each,
/// matching packaging/aur/PKGBUILD.in's depends.
const OWNERS: &str = "libcairo.so.2=cairo
libdbus-1.so.3=dbus
libgdk_pixbuf-2.0.so.0=gdk-pixbuf2
libglib-2.0.so.0=glib2
libc.so.6=glibc
libgtk-3.so.0=gtk3
libgcc_s.so.1=libgcc
libsoup-3.0.so.0=libsoup3
libwebkit2gtk-4.1.so.0=webkit2gtk-4.1
";

/// A repository holding the build script and the files it packages,
/// committed, with the stand-ins' answers in the sandbox.
fn repository() -> (Sandbox, PathBuf) {
    let sandbox = Sandbox::new();
    let repo = sandbox.path().join("repo");
    let copy = |path: &str| {
        let to = repo.join(path);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(Path::new(support::ROOT).join(path), to).unwrap();
    };
    for path in [
        "scripts/release/build-linux.sh",
        "scripts/release/try-linux-packages.sh",
        "scripts/release/linux-package-check.sh",
        "packaging/deb/control.in",
        "packaging/aur/PKGBUILD.in",
        "packaging/aur/SRCINFO.in",
        "packaging/linux/com.hexsis.orcnotes.desktop",
        "LICENSE",
        "apps/desktop/src-tauri/icons/32x32.png",
        "apps/desktop/src-tauri/icons/128x128.png",
        "apps/desktop/src-tauri/icons/128x128@2x.png",
        "apps/desktop/src-tauri/icons/icon.png",
    ] {
        copy(path);
    }
    std::fs::write(repo.join("packaging/deb/shlibs"), "libc.so.6\tlibc6\n").unwrap();
    // A CLI without `workspace delete`, so the release gate passes.
    let cli = repo.join("crates/orcnotes/src/cli.rs");
    std::fs::create_dir_all(cli.parent().unwrap()).unwrap();
    std::fs::write(&cli, "pub enum WorkspaceCommand {\n    List,\n}\n").unwrap();
    std::fs::write(repo.join(".gitignore"), "target/\n").unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "A release"]);
    sandbox.answer("owners", OWNERS);
    sandbox.answer(
        "needed-orcnotes-desktop",
        &OWNERS
            .lines()
            .map(|line| line.split('=').next().unwrap())
            .collect::<Vec<_>>()
            .join("\n"),
    );
    sandbox.answer("needed-orcnotes", "libc.so.6\nlibgcc_s.so.1\n");
    (sandbox, repo)
}

fn build(sandbox: &Sandbox, repo: &Path, env: &[(&str, &str)]) -> Run {
    let command = sandbox.command(&repo.join("scripts/release/build-linux.sh"), &[]);
    build_with(command, repo, env)
}

/// Runs the build under `umask`, through a wrapper that sets it and then
/// runs the script with bash.
#[cfg(target_os = "linux")]
fn build_under_umask(sandbox: &Sandbox, repo: &Path, umask: &str, env: &[(&str, &str)]) -> Run {
    let wrapper = sandbox.path().join("with-umask");
    std::fs::write(&wrapper, "umask \"$1\"\nshift\nexec bash \"$@\"\n").unwrap();
    let script = repo.join("scripts/release/build-linux.sh");
    let command = sandbox.command(&wrapper, &[umask, script.to_str().unwrap()]);
    build_with(command, repo, env)
}

fn build_with(mut command: Command, repo: &Path, env: &[(&str, &str)]) -> Run {
    command
        .current_dir(repo)
        .env(
            "PATH",
            format!("{STAND_INS}:{}", std::env::var("PATH").unwrap()),
        )
        .env("RELEASE_TOOLS", env!("CARGO_BIN_EXE_release-tools"));
    for (name, value) in env {
        command.env(name, value);
    }
    run(command)
}

// Used only by the whole builds below, which run on Linux only, so they are
// gated with them: on macOS, clippy's -D warnings would fail on dead code.
#[cfg(target_os = "linux")]
const DRY_RUN: &[(&str, &str)] = &[("RELEASE_DRY_RUN", "1")];

#[cfg(target_os = "linux")]
fn out(repo: &Path) -> PathBuf {
    repo.join("target/release-bundle-linux")
}

#[cfg(target_os = "linux")]
fn version() -> &'static str {
    release_tools::WORKSPACE_VERSION
}

#[cfg(target_os = "linux")]
fn asset() -> String {
    format!("Orc.Notes_{}_linux_x86_64.tar.gz", version())
}

/// The SHA-256 of a file, as sha256sum prints it.
#[cfg(target_os = "linux")]
fn sha256(path: &Path) -> String {
    let output = Command::new("sha256sum").arg(path).output().unwrap();
    String::from_utf8(output.stdout)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned()
}

// A whole build runs on Linux only: it needs GNU tar and sha256sum, as the
// Linux release does.
#[cfg(target_os = "linux")]
mod given_a_dry_run {
    use super::*;

    fn act() -> (Sandbox, PathBuf, Run) {
        let (sandbox, repo) = repository();
        let result = build(&sandbox, &repo, DRY_RUN);
        (sandbox, repo, result)
    }

    #[test]
    fn then_it_builds() {
        let (_sandbox, _repo, result) = act();
        assert!(result.success, "{}", result.stderr);
    }

    // Pinned: the tarball holds exactly what the package installs (FR-011).
    #[test]
    fn then_the_tarball_holds_exactly_what_the_package_installs() {
        let (_sandbox, repo, _result) = act();
        let listing = Command::new("tar")
            .args(["-tzf"])
            .arg(out(&repo).join(asset()))
            .output()
            .unwrap();
        let mut files: Vec<String> = String::from_utf8(listing.stdout)
            .unwrap()
            .lines()
            .filter(|line| !line.ends_with('/'))
            .map(str::to_owned)
            .collect();
        files.sort();
        let top = format!("orc-notes-{}", version());
        assert_eq!(
            files,
            [
                "LICENSE",
                "com.hexsis.orcnotes.desktop",
                "icons/128x128.png",
                "icons/256x256.png",
                "icons/32x32.png",
                "icons/512x512.png",
                "orc-notes",
                "orcnotes",
            ]
            .map(|file| format!("{top}/{file}"))
        );
    }

    #[test]
    fn then_the_checksum_file_names_the_tarball_the_deb_and_the_rpm_with_their_digests() {
        let (_sandbox, repo, _result) = act();
        let sums = std::fs::read_to_string(out(&repo).join("SHA256SUMS-linux-x86_64")).unwrap();
        let line = |name: &str| format!("{}  {name}\n", sha256(&out(&repo).join(name)));
        assert_eq!(
            sums,
            format!(
                "{}{}{}",
                line(&asset()),
                line("orc-notes_amd64.deb"),
                line("orc-notes.x86_64.rpm")
            )
        );
    }

    #[test]
    fn then_the_deb_and_the_rpm_each_install_the_eight_files() {
        let (_sandbox, repo, _result) = act();
        let counts: Vec<usize> = ["orc-notes_amd64.deb", "orc-notes.x86_64.rpm"]
            .iter()
            .map(|name| {
                let output = Command::new(env!("CARGO_BIN_EXE_release-tools"))
                    .arg("package-files")
                    .arg(out(&repo).join(name))
                    .output()
                    .unwrap();
                String::from_utf8(output.stdout).unwrap().lines().count()
            })
            .collect();
        assert_eq!(counts, [8, 8]);
    }

    #[test]
    fn then_it_checks_the_packages_in_each_supported_distribution_s_container() {
        let (sandbox, _repo, _result) = act();
        let images: Vec<String> = docker_calls(&sandbox)
            .lines()
            .filter(|call| call.starts_with("run "))
            .map(|call| {
                call.split_whitespace()
                    .skip_while(|word| !word.ends_with(":/try:ro"))
                    .nth(1)
                    .unwrap()
                    .to_owned()
            })
            .collect();
        assert_eq!(
            images,
            [
                "debian:12",
                "debian:13",
                "ubuntu:22.04",
                "ubuntu:24.04",
                "fedora:41",
                "fedora:latest",
                "almalinux:10"
            ]
        );
    }

    #[test]
    fn then_the_pkgbuild_names_the_version_and_the_tarball_s_digest() {
        let (_sandbox, repo, _result) = act();
        let pkgbuild = std::fs::read_to_string(out(&repo).join("aur/PKGBUILD")).unwrap();
        let digest = sha256(&out(&repo).join(asset()));
        assert_eq!(
            (
                pkgbuild.contains(&format!("\npkgver={}\n", version())),
                pkgbuild.contains(&format!("sha256sums_x86_64=('{digest}')"))
            ),
            (true, true)
        );
    }

    #[test]
    fn then_the_srcinfo_names_the_tarball_s_digest() {
        let (_sandbox, repo, _result) = act();
        let srcinfo = std::fs::read_to_string(out(&repo).join("aur/.SRCINFO")).unwrap();
        let digest = sha256(&out(&repo).join(asset()));
        assert!(srcinfo.contains(&format!("sha256sums_x86_64 = {digest}")));
    }

    #[test]
    fn then_the_build_record_says_it_is_a_dry_run_of_linux() {
        let (_sandbox, repo, _result) = act();
        let record = std::fs::read_to_string(out(&repo).join("build-info")).unwrap();
        assert!(
            record.contains("platform=linux-x86_64\n") && record.contains("dry_run=true\n"),
            "{record}"
        );
    }
}

// A failed container check leaves nothing to publish (release-deb-rpm FR-008,
// AC-010).
#[cfg(target_os = "linux")]
mod given_a_package_that_fails_in_a_container {
    use super::*;

    fn act() -> (Sandbox, PathBuf, Run) {
        let (sandbox, repo) = repository();
        sandbox.answer("docker-fail", "fedora:41\n");
        let result = build(&sandbox, &repo, DRY_RUN);
        (sandbox, repo, result)
    }

    #[test]
    fn then_it_refuses_naming_the_container() {
        let (_sandbox, _repo, result) = act();
        assert!(
            !result.success && result.stderr.contains("failed in fedora:41"),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn then_it_leaves_no_build_record_package_or_checksum_file() {
        let (_sandbox, repo, _result) = act();
        let left: Vec<String> = [
            "build-info".to_owned(),
            asset(),
            "orc-notes_amd64.deb".to_owned(),
            "orc-notes.x86_64.rpm".to_owned(),
            "SHA256SUMS-linux-x86_64".to_owned(),
        ]
        .into_iter()
        .filter(|name| out(&repo).join(name).exists())
        .collect();
        assert_eq!(left, Vec::<String>::new());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn given_docker_s_daemon_unreachable_when_building_then_it_refuses_before_building_naming_the_fix()
{
    let (sandbox, repo) = repository();
    sandbox.answer("docker-unreachable", "");
    let result = build(&sandbox, &repo, DRY_RUN);
    assert_eq!(
        (
            result.success,
            built(&sandbox),
            result.stderr.contains("sudo usermod -aG docker")
        ),
        (false, false, true),
        "{}",
        result.stderr
    );
}

#[cfg(target_os = "linux")]
fn docker_calls(sandbox: &Sandbox) -> String {
    std::fs::read_to_string(sandbox.path().join("docker-calls")).unwrap_or_default()
}

// Even when the shell already sets the mark, a dry run is never marked: the
// script unsets it (review #61). A whole build runs on Linux only.
#[cfg(target_os = "linux")]
#[test]
fn given_the_release_mark_set_in_the_shell_when_building_a_dry_run_then_the_app_is_built_without_it()
 {
    let (sandbox, repo) = repository();
    build(
        &sandbox,
        &repo,
        &[("RELEASE_DRY_RUN", "1"), ("ORCNOTES_RELEASE_BUILD", "1")],
    );
    let seen = std::fs::read_to_string(sandbox.path().join("tauri-build")).unwrap();
    assert!(seen.contains("ORCNOTES_RELEASE_BUILD=unset"), "{seen}");
}

// The tarball is the same bytes whatever the umask, so the digest the
// PKGBUILD names doesn't depend on the shell it was built in (review #61).
#[cfg(target_os = "linux")]
#[test]
fn given_one_commit_when_it_is_built_under_two_umasks_then_the_tarballs_digest_is_the_same() {
    let (sandbox, repo) = repository();
    let digest_under = |umask: &str| {
        let result = build_under_umask(&sandbox, &repo, umask, DRY_RUN);
        assert!(result.success, "{}", result.stderr);
        sha256(&out(&repo).join(asset()))
    };
    let usual = digest_under("022");
    let strict = digest_under("077");
    assert_eq!(usual, strict);
}

#[cfg(target_os = "linux")]
mod given_a_release_from_a_clean_tree {
    use super::*;

    fn act() -> (Sandbox, PathBuf, Run) {
        let (sandbox, repo) = repository();
        let result = build(&sandbox, &repo, &[]);
        (sandbox, repo, result)
    }

    #[test]
    fn then_it_builds() {
        let (_sandbox, _repo, result) = act();
        assert!(result.success, "{}", result.stderr);
    }

    #[test]
    fn then_the_app_carries_the_release_mark() {
        let (sandbox, _repo, _result) = act();
        let seen = std::fs::read_to_string(sandbox.path().join("tauri-build")).unwrap();
        assert!(seen.contains("ORCNOTES_RELEASE_BUILD=1"), "{seen}");
    }

    #[test]
    fn then_the_build_record_says_it_is_a_clean_release() {
        let (_sandbox, repo, _result) = act();
        let record = std::fs::read_to_string(out(&repo).join("build-info")).unwrap();
        assert!(
            record.contains("clean=true\n") && record.contains("dry_run=false\n"),
            "{record}"
        );
    }
}

// The package's depends must be what the binaries link, plus the reviewed
// extras, so a library added or dropped can't go unnoticed (FR-010).
#[cfg(target_os = "linux")]
mod given_depends_that_dont_match_the_binaries {
    use super::*;

    #[test]
    fn when_the_app_links_a_library_no_dependency_owns_then_it_refuses_naming_the_package() {
        let (sandbox, repo) = repository();
        sandbox.answer("owners", &format!("{OWNERS}libnotify.so.4=libnotify\n"));
        let needed =
            std::fs::read_to_string(sandbox.path().join("needed-orcnotes-desktop")).unwrap();
        sandbox.answer(
            "needed-orcnotes-desktop",
            &format!("{needed}\nlibnotify.so.4\n"),
        );
        let result = build(&sandbox, &repo, DRY_RUN);
        assert!(
            !result.success && result.stderr.contains("depends lacks libnotify"),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_a_dependency_owns_no_library_the_binaries_link_then_it_refuses_naming_it() {
        let (sandbox, repo) = repository();
        let needed =
            std::fs::read_to_string(sandbox.path().join("needed-orcnotes-desktop")).unwrap();
        sandbox.answer(
            "needed-orcnotes-desktop",
            &needed.replace("libdbus-1.so.3", ""),
        );
        let result = build(&sandbox, &repo, DRY_RUN);
        assert!(
            !result.success && result.stderr.contains("depends lists dbus"),
            "{}",
            result.stderr
        );
    }
}

/// Whether the build ran: a refusal comes before the app is built.
fn built(sandbox: &Sandbox) -> bool {
    sandbox.path().join("tauri-build").exists()
}

#[test]
fn given_uncommitted_changes_when_building_a_release_then_it_refuses_before_building() {
    let (sandbox, repo) = repository();
    std::fs::write(repo.join("LICENSE"), "changed\n").unwrap();
    let result = build(&sandbox, &repo, &[]);
    assert_eq!(
        (
            result.success,
            result.stderr.contains("uncommitted changes"),
            built(&sandbox)
        ),
        (false, true, false),
        "{}",
        result.stderr
    );
}

// Only RELEASE_DRY_RUN=1 asks for a dry run, and only an empty value for a
// release: any other value, such as "true", must not quietly give a marked
// build, since the mark lets an installed app move user data (review #61).
#[test]
fn given_release_dry_run_set_to_true_when_building_then_it_refuses_before_building() {
    let (sandbox, repo) = repository();
    let result = build(&sandbox, &repo, &[("RELEASE_DRY_RUN", "true")]);
    assert_eq!(
        (
            result.success,
            result.stderr.contains("RELEASE_DRY_RUN is \"true\""),
            built(&sandbox)
        ),
        (false, true, false),
        "{}",
        result.stderr
    );
}

#[test]
fn given_macos_when_building_then_it_refuses_naming_linux_x86_64() {
    let (sandbox, repo) = repository();
    let result = build(
        &sandbox,
        &repo,
        &[("RELEASE_DRY_RUN", "1"), ("STAND_IN_UNAME_S", "Darwin")],
    );
    assert_eq!(
        (
            result.success,
            result.stderr.contains("only on Linux x86_64"),
            built(&sandbox)
        ),
        (false, true, false),
        "{}",
        result.stderr
    );
}

#[test]
fn given_arm64_linux_when_building_then_it_refuses_naming_linux_x86_64() {
    let (sandbox, repo) = repository();
    let result = build(
        &sandbox,
        &repo,
        &[("RELEASE_DRY_RUN", "1"), ("STAND_IN_UNAME_M", "aarch64")],
    );
    assert_eq!(
        (
            result.success,
            result.stderr.contains("only on Linux x86_64"),
            built(&sandbox)
        ),
        (false, true, false),
        "{}",
        result.stderr
    );
}

/// Whether the build's tool check can pass here: it needs sha256sum, which
/// Linux and macOS 14 and later have. Without it, the tests of refusals past
/// that check skip, saying so.
fn sha256sum_on_path() -> bool {
    let found = std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| dir.join("sha256sum").is_file())
    });
    if !found {
        eprintln!(
            "sha256sum isn't on PATH, so the build stops at its tool check and this refusal isn't reached"
        );
    }
    found
}

#[test]
fn given_webkitgtk_missing_when_building_then_it_names_the_pacman_command_and_builds_nothing() {
    if !sha256sum_on_path() {
        return;
    }
    let (sandbox, repo) = repository();
    let result = build(
        &sandbox,
        &repo,
        &[
            ("RELEASE_DRY_RUN", "1"),
            ("STAND_IN_MISSING_MODULES", "webkit2gtk-4.1"),
        ],
    );
    assert_eq!(
        (
            result.success,
            result
                .stderr
                .contains("`sudo pacman -S --needed webkit2gtk-4.1`"),
            built(&sandbox)
        ),
        (false, true, false),
        "{}",
        result.stderr
    );
}

#[test]
fn given_an_invalid_desktop_file_when_building_then_it_refuses_before_building() {
    if !sha256sum_on_path() {
        return;
    }
    let (sandbox, repo) = repository();
    let result = build(
        &sandbox,
        &repo,
        &[("RELEASE_DRY_RUN", "1"), ("STAND_IN_DESKTOP_INVALID", "1")],
    );
    assert_eq!(
        (
            result.success,
            result.stderr.contains("desktop-file-validate refuses"),
            built(&sandbox)
        ),
        (false, true, false),
        "{}",
        result.stderr
    );
}

#[test]
fn given_an_output_folder_outside_target_when_building_then_it_refuses() {
    let (sandbox, repo) = repository();
    let result = build(
        &sandbox,
        &repo,
        &[("RELEASE_DRY_RUN", "1"), ("RELEASE_OUT", "dist")],
    );
    assert_eq!(
        (
            result.success,
            result.stderr.contains("must be a folder under target/")
        ),
        (false, true),
        "{}",
        result.stderr
    );
}

// scripts/release/try-linux-packages.sh run alone on a dry run's folder, as
// the owner can (release-deb-rpm FR-010).
#[cfg(target_os = "linux")]
mod given_a_dry_run_s_folder {
    use super::*;

    fn dry_run() -> (Sandbox, PathBuf) {
        let (sandbox, repo) = repository();
        let result = build(&sandbox, &repo, DRY_RUN);
        assert!(result.success, "{}", result.stderr);
        std::fs::remove_file(sandbox.path().join("docker-calls")).unwrap();
        (sandbox, repo)
    }

    fn try_packages(sandbox: &Sandbox, repo: &Path) -> Run {
        let script = repo.join("scripts/release/try-linux-packages.sh");
        let out = out(repo);
        let command = sandbox.command(&script, &[out.to_str().unwrap()]);
        build_with(command, repo, &[])
    }

    mod when_the_packages_are_tried {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let (sandbox, repo) = dry_run();
            let result = try_packages(&sandbox, &repo);
            (sandbox, result)
        }

        #[test]
        fn then_it_passes() {
            let (_sandbox, result) = act();
            assert!(result.success, "{}", result.stderr);
        }

        #[test]
        fn then_each_container_mounts_only_the_packages_the_check_and_the_desktop_file() {
            let (sandbox, _result) = act();
            let mounted = std::fs::read_to_string(sandbox.path().join("docker-mount")).unwrap();
            assert_eq!(
                mounted.lines().collect::<Vec<_>>(),
                [
                    "./com.hexsis.orcnotes.desktop",
                    "./linux-package-check.sh",
                    "./orc-notes.x86_64.rpm",
                    "./orc-notes_amd64.deb",
                    "./upgrade/orc-notes.x86_64.rpm",
                    "./upgrade/orc-notes_amd64.deb",
                ]
            );
        }

        #[test]
        fn then_every_container_is_removed_after_it_runs_and_mounts_read_only() {
            let (sandbox, _result) = act();
            let runs: Vec<String> = docker_calls(&sandbox)
                .lines()
                .filter(|call| call.starts_with("run "))
                .map(str::to_owned)
                .collect();
            assert!(
                runs.len() == 7
                    && runs
                        .iter()
                        .all(|call| call.starts_with("run --rm ") && call.contains(":/try:ro ")),
                "{runs:?}"
            );
        }

        #[test]
        fn then_it_lists_each_image_s_digest_as_passed() {
            let (_sandbox, result) = act();
            assert!(
                result
                    .stdout
                    .contains("PASS debian:12 debian:12@sha256:0000"),
                "{}",
                result.stdout
            );
        }
    }

    #[test]
    fn when_its_deb_is_missing_then_it_refuses_naming_the_build() {
        let (sandbox, repo) = dry_run();
        std::fs::remove_file(out(&repo).join("orc-notes_amd64.deb")).unwrap();
        let result = try_packages(&sandbox, &repo);
        assert!(
            !result.success && result.stderr.contains("`scripts/release/build-linux.sh`"),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_docker_isn_t_on_path_then_it_refuses_naming_how_to_install_it() {
        let (sandbox, repo) = dry_run();
        let bin = sandbox.path().join("only-git");
        std::fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink(which("git"), bin.join("git")).unwrap();
        let script = repo.join("scripts/release/try-linux-packages.sh");
        let mut command = Command::new(which("bash"));
        command
            .arg(&script)
            .arg(out(&repo))
            .current_dir(&repo)
            .env_clear()
            .env("PATH", &bin)
            .env("HOME", sandbox.home());
        let result = run(command);
        assert!(
            !result.success && result.stderr.contains("`sudo pacman -S --needed docker`"),
            "{}",
            result.stderr
        );
    }
}

/// The absolute path of `program` on this machine's PATH.
#[cfg(target_os = "linux")]
fn which(program: &str) -> PathBuf {
    let output = Command::new("sh")
        .args(["-c", &format!("command -v {program}")])
        .output()
        .unwrap();
    PathBuf::from(String::from_utf8(output.stdout).unwrap().trim())
}

// Only a dry run may check fewer systems' containers (release-deb-rpm FR-010,
// review round 1 L3).
#[cfg(target_os = "linux")]
#[test]
fn given_try_linux_images_set_when_building_a_release_then_it_refuses_before_building_naming_the_unset()
 {
    let (sandbox, repo) = repository();
    let result = build(&sandbox, &repo, &[("TRY_LINUX_IMAGES", "debian:12=debian")]);
    assert_eq!(
        (
            result.success,
            built(&sandbox),
            result.stderr.contains("`unset TRY_LINUX_IMAGES`")
        ),
        (false, false, true),
        "{}",
        result.stderr
    );
}

#[cfg(target_os = "linux")]
#[test]
fn given_try_linux_images_set_when_building_a_dry_run_then_it_checks_only_those_images() {
    let (sandbox, repo) = repository();
    let result = build(
        &sandbox,
        &repo,
        &[
            ("RELEASE_DRY_RUN", "1"),
            ("TRY_LINUX_IMAGES", "debian:12=debian"),
        ],
    );
    assert!(result.success, "{}", result.stderr);
    let runs = docker_calls(&sandbox)
        .lines()
        .filter(|call| call.starts_with("run "))
        .count();
    assert_eq!(runs, 1);
}

// With no docker on PATH, the build names the pacman command and builds
// nothing (release-deb-rpm FR-008, review round 1 L9). This machine may have
// a real docker, so PATH is a folder of links to every other program.
#[cfg(target_os = "linux")]
#[test]
fn given_no_docker_on_path_when_building_then_it_refuses_naming_the_pacman_command_and_builds_nothing()
 {
    let (sandbox, repo) = repository();
    let bin = path_without_docker(&sandbox);
    let mut command = Command::new(which("bash"));
    command
        .arg(repo.join("scripts/release/build-linux.sh"))
        .current_dir(&repo)
        .env("PATH", &bin)
        .env("STAND_IN_DIR", sandbox.path())
        .env("HOME", sandbox.home())
        .env("RELEASE_TOOLS", env!("CARGO_BIN_EXE_release-tools"))
        .env("RELEASE_DRY_RUN", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("TRY_LINUX_IMAGES");
    let result = run(command);
    assert_eq!(
        (
            result.success,
            built(&sandbox),
            result.stderr.contains("`sudo pacman -S --needed docker`")
        ),
        (false, false, true),
        "{}",
        result.stderr
    );
}

/// A folder of links to every program on this machine's PATH, the build's
/// stand-ins first, leaving out `docker`.
#[cfg(target_os = "linux")]
fn path_without_docker(sandbox: &Sandbox) -> PathBuf {
    let bin = sandbox.path().join("path-without-docker");
    std::fs::create_dir_all(&bin).unwrap();
    let path = format!("{STAND_INS}:{}", std::env::var("PATH").unwrap());
    for dir in std::env::split_paths(&path) {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let link = bin.join(&name);
            if name == "docker" || link.exists() || link.is_symlink() {
                continue;
            }
            let _ = std::os::unix::fs::symlink(entry.path(), link);
        }
    }
    bin
}

// The workspace-delete track's release gate comes first in the preflight,
// so it refuses on any platform, before the build checks the system.
mod given_a_tree_with_a_local_only_delete {
    use super::*;

    fn act() -> (Sandbox, PathBuf, Run) {
        let (sandbox, repo) = repository();
        let cli = repo.join("crates/orcnotes/src/cli.rs");
        std::fs::create_dir_all(cli.parent().unwrap()).unwrap();
        std::fs::write(
            &cli,
            "pub enum WorkspaceCommand {\n    Delete {\n        name: String,\n    },\n}\n",
        )
        .unwrap();
        let run = build(&sandbox, &repo, &[("RELEASE_DRY_RUN", "1")]);
        (sandbox, repo, run)
    }

    #[test]
    fn when_it_is_built_then_it_is_refused_at_the_release_gate() {
        let (_, _, run) = act();
        assert!(!run.success);
        assert!(
            run.stderr
                .contains("the workspace-delete track's release gate holds"),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_it_is_built_then_nothing_is_built() {
        let (_, repo, _) = act();
        assert!(!repo.join("target").exists());
    }
}
