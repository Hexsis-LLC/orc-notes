//! scripts/release/update-aur.sh shows a Linux build's rendered PKGBUILD and
//! .SRCINFO, copies them into packaging/aur/orc-notes-bin/ with --write, or
//! commits and pushes them to the AUR with --push. Each mode first checks
//! the tag's release is published and its SHA256SUMS-linux-x86_64 gives the
//! PKGBUILD's digest; --push also needs SSH access to the AUR
//! (release-arch-linux FR-015, NFR-005, AC-012). A stand-in `gh` answers,
//! and a local bare repository stands in for the AUR's Git remote; nothing
//! reaches GitHub or the AUR.

mod support;

use release_tools::aur::{render_pkgbuild, render_srcinfo};
use std::path::PathBuf;
use support::{ROOT, Run, Sandbox, git, run, script};

const TARBALL: &str = "Orc.Notes_0.3.0_linux_x86_64.tar.gz";
const SUMS: &str = "SHA256SUMS-linux-x86_64";
const SHA256: &str = "17654c6329451477f47d7282ae377c716cb7dff6641a53819dbaa1a7fa19470e";
const OTHER_SHA256: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn template(name: &str) -> String {
    std::fs::read_to_string(format!("{ROOT}/packaging/aur/{name}")).unwrap()
}

fn pkgbuild(sha256: &str) -> String {
    render_pkgbuild(&template("PKGBUILD.in"), "0.3.0", sha256).unwrap()
}

fn srcinfo(sha256: &str) -> String {
    render_srcinfo(&template("SRCINFO.in"), "0.3.0", sha256).unwrap()
}

/// The files of the published release: the Mac's and the Linux pair.
const RELEASE_ASSETS: &str = "Orc.Notes_0.3.0_universal.app.tar.gz\nOrc.Notes_0.3.0_universal.app.tar.gz.sig\nlatest.json\nSHA256SUMS\nOrc.Notes_0.3.0_linux_x86_64.tar.gz\nSHA256SUMS-linux-x86_64\n";

/// A sandbox with a Linux build's rendered files in `out/aur/`, a checkout
/// of Orc Notes to write them into at `repo/`, a stand-in AUR remote at `aur.git`, and
/// the tag's release published holding the tarball, with a
/// SHA256SUMS-linux-x86_64 giving their digest.
fn rendered() -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.answer("out/aur/PKGBUILD", &pkgbuild(SHA256));
    sandbox.answer("out/aur/.SRCINFO", &srcinfo(SHA256));
    sandbox.answer("release-state", "published");
    sandbox.answer("release-assets", RELEASE_ASSETS);
    sandbox.answer(
        &format!("release-files/{SUMS}"),
        &format!("{SHA256}  {TARBALL}\n"),
    );
    // The checkout is Orc Notes': it holds the PKGBUILD's template.
    sandbox.answer("repo/packaging/aur/PKGBUILD.in", &template("PKGBUILD.in"));
    git(&sandbox.path().join("repo"), &["init", "--quiet"]);
    git(
        sandbox.path(),
        &[
            "init",
            "--quiet",
            "--bare",
            "--initial-branch=master",
            "aur.git",
        ],
    );
    sandbox
}

fn update(sandbox: &Sandbox, args: &[&str]) -> Run {
    update_with_remote(sandbox, args, &sandbox.path().join("aur.git"))
}

fn update_with_remote(sandbox: &Sandbox, args: &[&str], remote: &std::path::Path) -> Run {
    let out = sandbox.path().join("out");
    let mut all = vec![out.to_str().unwrap()];
    all.extend_from_slice(args);
    let mut command = sandbox.command(&script("update-aur.sh"), &all);
    command
        .current_dir(sandbox.path().join("repo"))
        .env("AUR_REMOTE", remote);
    run(command)
}

/// The package folder in the checkout.
fn package_dir(sandbox: &Sandbox) -> PathBuf {
    sandbox.path().join("repo/packaging/aur/orc-notes-bin")
}

fn written(sandbox: &Sandbox) -> bool {
    package_dir(sandbox).exists()
}

/// The commits on the stand-in AUR's master branch.
fn aur_commits(sandbox: &Sandbox) -> usize {
    let aur = sandbox.path().join("aur.git");
    let output = std::process::Command::new("git")
        .current_dir(&aur)
        .args(["rev-list", "--count", "master"])
        .output()
        .unwrap();
    if !output.status.success() {
        return 0;
    }
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .unwrap()
}

/// A file on the stand-in AUR's master branch.
fn aur_file(sandbox: &Sandbox, name: &str) -> String {
    git(
        &sandbox.path().join("aur.git"),
        &["show", &format!("master:{name}")],
    )
}

mod given_a_folder_without_the_aur_files {
    use super::*;

    #[test]
    fn when_showing_then_it_refuses_naming_the_build_script() {
        let sandbox = rendered();
        std::fs::remove_file(sandbox.path().join("out/aur/PKGBUILD")).unwrap();
        let result = update(&sandbox, &[]);
        assert!(
            !result.success && result.stderr.contains("`scripts/release/build-linux.sh`"),
            "{}",
            result.stderr
        );
    }
}

mod given_a_pkgbuild_with_a_placeholder {
    use super::*;

    #[test]
    fn when_showing_then_it_refuses_naming_the_placeholder() {
        let sandbox = rendered();
        sandbox.answer("out/aur/PKGBUILD", &template("PKGBUILD.in"));
        let result = update(&sandbox, &[]);
        assert!(
            !result.success && result.stderr.contains("placeholder"),
            "{}",
            result.stderr
        );
    }
}

mod given_a_srcinfo_from_another_build {
    use super::*;

    #[test]
    fn when_showing_then_it_refuses_naming_the_srcinfo() {
        let sandbox = rendered();
        sandbox.answer("out/aur/.SRCINFO", &srcinfo(OTHER_SHA256));
        let result = update(&sandbox, &[]);
        assert!(
            !result.success && result.stderr.contains(".SRCINFO"),
            "{}",
            result.stderr
        );
    }
}

mod given_the_files_of_the_published_release {
    use super::*;

    #[test]
    fn when_gh_is_logged_out_then_it_refuses_naming_gh_auth_login() {
        let sandbox = rendered();
        sandbox.answer("logged-out", "");
        let result = update(&sandbox, &[]);
        assert!(
            !result.success && result.stderr.contains("`gh auth login`"),
            "{}",
            result.stderr
        );
    }

    mod when_showing {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = rendered();
            let result = update(&sandbox, &[]);
            (sandbox, result)
        }

        #[test]
        fn then_it_prints_both_files() {
            let (_, result) = act();
            assert!(
                result.success
                    && result
                        .stdout
                        .contains(&format!("sha256sums_x86_64=('{SHA256}')"))
                    && result
                        .stdout
                        .contains(&format!("sha256sums_x86_64 = {SHA256}")),
                "{}{}",
                result.stdout,
                result.stderr
            );
        }

        #[test]
        fn then_it_writes_nothing() {
            let (sandbox, _) = act();
            assert!(!written(&sandbox));
        }

        #[test]
        fn then_it_pushes_nothing() {
            let (sandbox, _) = act();
            assert_eq!(aur_commits(&sandbox), 0);
        }
    }

    mod when_writing {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = rendered();
            let result = update(&sandbox, &["--write"]);
            (sandbox, result)
        }

        #[test]
        fn then_the_package_folder_holds_both_files() {
            let (sandbox, result) = act();
            assert!(result.success, "{}", result.stderr);
            let read = |name: &str| std::fs::read_to_string(package_dir(&sandbox).join(name)).ok();
            assert_eq!(
                (read("PKGBUILD"), read(".SRCINFO")),
                (Some(pkgbuild(SHA256)), Some(srcinfo(SHA256)))
            );
        }

        #[test]
        fn then_it_pushes_nothing() {
            let (sandbox, _) = act();
            assert_eq!(aur_commits(&sandbox), 0);
        }
    }

    // --write runs from a Git checkout; one that isn't Orc Notes' is refused
    // rather than written into (review #62).
    mod when_writing_in_another_repository {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = rendered();
            std::fs::remove_file(sandbox.path().join("repo/packaging/aur/PKGBUILD.in")).unwrap();
            let result = update(&sandbox, &["--write"]);
            (sandbox, result)
        }

        #[test]
        fn then_it_refuses_naming_the_template_it_looks_for() {
            let (_, result) = act();
            assert!(
                !result.success && result.stderr.contains("packaging/aur/PKGBUILD.in"),
                "{}",
                result.stderr
            );
        }

        #[test]
        fn then_it_writes_nothing() {
            let (sandbox, _) = act();
            assert!(!written(&sandbox));
        }
    }

    #[test]
    fn when_writing_files_the_folder_already_holds_then_it_says_nothing_changed() {
        let sandbox = rendered();
        update(&sandbox, &["--write"]);
        let result = update(&sandbox, &["--write"]);
        assert!(
            result.success && result.stdout.contains("nothing to do"),
            "{}{}",
            result.stdout,
            result.stderr
        );
    }

    mod when_pushing {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = rendered();
            let result = update(&sandbox, &["--push"]);
            (sandbox, result)
        }

        #[test]
        fn then_the_aurs_master_holds_both_files() {
            let (sandbox, result) = act();
            assert!(result.success, "{}", result.stderr);
            assert_eq!(
                (
                    aur_file(&sandbox, "PKGBUILD"),
                    aur_file(&sandbox, ".SRCINFO")
                ),
                (pkgbuild(SHA256), srcinfo(SHA256))
            );
        }

        #[test]
        fn then_the_commit_names_the_package_and_version() {
            let (sandbox, _) = act();
            assert_eq!(
                git(
                    &sandbox.path().join("aur.git"),
                    &["log", "-1", "--format=%s", "master"]
                )
                .trim(),
                "orc-notes-bin 0.3.0"
            );
        }

        #[test]
        fn then_it_writes_nothing_into_the_checkout() {
            let (sandbox, _) = act();
            assert!(!written(&sandbox));
        }
    }

    #[test]
    fn when_pushing_files_the_aur_already_holds_then_it_adds_no_commit() {
        let sandbox = rendered();
        update(&sandbox, &["--push"]);
        let result = update(&sandbox, &["--push"]);
        assert!(result.success, "{}", result.stderr);
        assert_eq!(aur_commits(&sandbox), 1);
    }

    // No AUR account yet: the remote refuses the SSH key (FR-015).
    mod when_pushing_without_access_to_the_aur {
        use super::*;

        fn act() -> Run {
            let sandbox = rendered();
            update_with_remote(&sandbox, &["--push"], &sandbox.path().join("no-access.git"))
        }

        #[test]
        fn then_it_refuses_naming_the_account_setup() {
            let result = act();
            assert!(
                !result.success && result.stderr.contains("docs/operations/release.md"),
                "{}",
                result.stderr
            );
        }

        #[test]
        fn then_it_names_the_install_until_then() {
            let result = act();
            assert!(result.stderr.contains("`makepkg -si`"), "{}", result.stderr);
        }
    }
}

// A newer version already in place is never replaced by an older one
// (review #62).
mod given_a_newer_version_already_in_place {
    use super::*;

    fn newer_pkgbuild() -> String {
        render_pkgbuild(&template("PKGBUILD.in"), "0.4.0", OTHER_SHA256).unwrap()
    }

    mod when_writing {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = rendered();
            std::fs::create_dir_all(package_dir(&sandbox)).unwrap();
            std::fs::write(package_dir(&sandbox).join("PKGBUILD"), newer_pkgbuild()).unwrap();
            let result = update(&sandbox, &["--write"]);
            (sandbox, result)
        }

        #[test]
        fn then_it_refuses_naming_the_newer_version() {
            let (_, result) = act();
            assert!(
                !result.success && result.stderr.contains("0.4.0"),
                "{}",
                result.stderr
            );
        }

        #[test]
        fn then_the_newer_pkgbuild_stays() {
            let (sandbox, _) = act();
            assert_eq!(
                std::fs::read_to_string(package_dir(&sandbox).join("PKGBUILD")).unwrap(),
                newer_pkgbuild()
            );
        }
    }

    mod when_pushing {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = rendered();
            let clone = sandbox.path().join("seed");
            git(
                sandbox.path(),
                &["clone", "--quiet", "aur.git", clone.to_str().unwrap()],
            );
            std::fs::write(clone.join("PKGBUILD"), newer_pkgbuild()).unwrap();
            git(&clone, &["add", "PKGBUILD"]);
            git(&clone, &["commit", "--quiet", "-m", "orc-notes-bin 0.4.0"]);
            git(&clone, &["push", "--quiet", "origin", "HEAD:master"]);
            let result = update(&sandbox, &["--push"]);
            (sandbox, result)
        }

        #[test]
        fn then_it_refuses_naming_the_newer_version() {
            let (_, result) = act();
            assert!(
                !result.success && result.stderr.contains("0.4.0"),
                "{}",
                result.stderr
            );
        }

        #[test]
        fn then_it_adds_no_commit() {
            let (sandbox, _) = act();
            assert_eq!(aur_commits(&sandbox), 1);
        }
    }
}

mod given_no_release_for_the_tag {
    use super::*;

    #[test]
    fn when_showing_then_it_refuses_naming_the_publish() {
        let sandbox = rendered();
        sandbox.answer("release-state", "none");
        let result = update(&sandbox, &[]);
        assert!(
            !result.success
                && result
                    .stderr
                    .contains("`scripts/release/publish-release.sh"),
            "{}",
            result.stderr
        );
    }
}

mod given_the_release_is_a_draft {
    use super::*;

    fn act(args: &[&str]) -> (Sandbox, Run) {
        let sandbox = rendered();
        sandbox.answer("release-state", "draft");
        let result = update(&sandbox, args);
        (sandbox, result)
    }

    #[test]
    fn when_showing_then_it_refuses_naming_the_publish() {
        let (_, result) = act(&[]);
        assert!(
            !result.success && result.stderr.contains("v0.3.0 --publish`"),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_writing_then_it_refuses_writing_nothing() {
        let (sandbox, result) = act(&["--write"]);
        assert!(!result.success && !written(&sandbox), "{}", result.stderr);
    }

    #[test]
    fn when_pushing_then_it_refuses_pushing_nothing() {
        let (sandbox, result) = act(&["--push"]);
        assert!(
            !result.success && aur_commits(&sandbox) == 0,
            "{}",
            result.stderr
        );
    }
}

mod given_a_release_without_the_linux_files {
    use super::*;

    #[test]
    fn when_showing_then_it_refuses_naming_publish_linux() {
        let sandbox = rendered();
        std::fs::remove_file(sandbox.path().join(format!("release-files/{SUMS}"))).unwrap();
        let result = update(&sandbox, &[]);
        assert!(
            !result.success && result.stderr.contains("`scripts/release/publish-linux.sh"),
            "{}",
            result.stderr
        );
    }
}

// A partly failed upload can leave the checksum file without the tarball:
// a PKGBUILD for it would download nothing, so no mode lets it through
// (review #62).
mod given_a_release_whose_sums_list_a_tarball_it_doesnt_hold {
    use super::*;

    fn act(args: &[&str]) -> (Sandbox, Run) {
        let sandbox = rendered();
        sandbox.answer(
            "release-assets",
            &RELEASE_ASSETS.replace(&format!("{TARBALL}\n"), ""),
        );
        let result = update(&sandbox, args);
        (sandbox, result)
    }

    #[test]
    fn when_showing_then_it_refuses_naming_publish_linux() {
        let (_, result) = act(&[]);
        assert!(
            !result.success
                && result.stderr.contains(TARBALL)
                && result.stderr.contains("`scripts/release/publish-linux.sh"),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_writing_then_it_refuses_writing_nothing() {
        let (sandbox, result) = act(&["--write"]);
        assert!(!result.success && !written(&sandbox), "{}", result.stderr);
    }

    #[test]
    fn when_pushing_then_it_refuses_pushing_nothing() {
        let (sandbox, result) = act(&["--push"]);
        assert!(
            !result.success && aur_commits(&sandbox) == 0,
            "{}",
            result.stderr
        );
    }
}

// The PKGBUILD's digest isn't the published tarball's: it would make every
// install fail its sha256 check, so no mode lets it through (NFR-005).
mod given_files_from_another_build {
    use super::*;

    fn act(args: &[&str]) -> (Sandbox, Run) {
        let sandbox = rendered();
        sandbox.answer(
            &format!("release-files/{SUMS}"),
            &format!("{OTHER_SHA256}  {TARBALL}\n"),
        );
        let result = update(&sandbox, args);
        (sandbox, result)
    }

    #[test]
    fn when_showing_then_it_refuses_naming_the_render_from_the_published_digest() {
        let (_, result) = act(&[]);
        assert!(
            !result.success
                && result.stderr.contains(&format!(
                    "`cargo run --quiet --locked -p release-tools -- pkgbuild --template packaging/aur/PKGBUILD.in --sha256 {OTHER_SHA256}"
                )),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_writing_then_it_refuses_writing_nothing() {
        let (sandbox, result) = act(&["--write"]);
        assert!(!result.success && !written(&sandbox), "{}", result.stderr);
    }

    #[test]
    fn when_pushing_then_it_refuses_pushing_nothing() {
        let (sandbox, result) = act(&["--push"]);
        assert!(
            !result.success && aur_commits(&sandbox) == 0,
            "{}",
            result.stderr
        );
    }
}

// From the release that adds the .deb and the .rpm, the Linux checksum file
// lists three packages; the PKGBUILD's digest is still the tarball's line
// (release-deb-rpm FR-009).
#[test]
fn given_a_checksum_file_that_also_lists_the_deb_and_the_rpm_when_showing_then_it_reads_the_tarballs_digest()
 {
    let sandbox = rendered();
    sandbox.answer(
        &format!("release-files/{SUMS}"),
        &format!(
            "{}  orc-notes_amd64.deb\n{SHA256}  {TARBALL}\n{}  orc-notes.x86_64.rpm\n",
            "1".repeat(64),
            "2".repeat(64)
        ),
    );
    let result = update(&sandbox, &[]);
    assert!(result.success, "{}", result.stderr);
}

// From the tag alone, with no build folder: both files are rendered from the
// published release's checksum file.
#[test]
fn given_the_published_release_and_no_build_folder_when_writing_its_tag_then_it_writes_its_published_digest()
 {
    let version = release_tools::WORKSPACE_VERSION;
    let tarball = format!("Orc.Notes_{version}_linux_x86_64.tar.gz");
    let sandbox = rendered();
    std::fs::remove_dir_all(sandbox.path().join("out")).unwrap();
    sandbox.answer("release-assets", &format!("{tarball}\n{SUMS}\n"));
    sandbox.answer(
        &format!("release-files/{SUMS}"),
        &format!("{SHA256}  {tarball}\n"),
    );
    let mut command = sandbox.command(
        &script("update-aur.sh"),
        &[&format!("v{version}"), "--write"],
    );
    command
        .current_dir(sandbox.path().join("repo"))
        .env("RELEASE_TOOLS", env!("CARGO_BIN_EXE_release-tools"));
    let result = run(command);
    assert!(result.success, "{}", result.stderr);
    let written = std::fs::read_to_string(package_dir(&sandbox).join("PKGBUILD")).unwrap();
    assert_eq!(
        written,
        render_pkgbuild(&template("PKGBUILD.in"), version, SHA256).unwrap()
    );
}
