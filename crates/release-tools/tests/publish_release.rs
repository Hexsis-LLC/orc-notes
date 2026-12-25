//! scripts/release/publish-release.sh uploads a built release as a draft,
//! and with --publish makes it the latest release, only for a clean, real
//! build of the tag's commit, into a public repository (release-homebrew
//! FR-007). A stand-in `gh` answers; nothing reaches GitHub.

mod support;

use support::{Run, Sandbox, run, script};

const COMMIT: &str = "1111111111111111111111111111111111111111";
const ARCHIVE: &str = "Orc.Notes_0.3.0_universal.app.tar.gz";

/// A sandbox with a built release in `out/`, a public repository, the tag
/// on GitHub at the built commit, and no release yet.
fn built(record: &str) -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.answer(&format!("out/{ARCHIVE}"), "archive");
    sandbox.answer(&format!("out/{ARCHIVE}.sig"), "signature");
    sandbox.answer("out/latest.json", "{}");
    sandbox.answer("out/SHA256SUMS", "sums of this build\n");
    sandbox.answer("out/build-info", record);
    sandbox.answer("repos/Hexsis-LLC__orc-notes", "PUBLIC\n");
    sandbox.answer("tag-commit", &format!("{COMMIT}\n"));
    sandbox
}

fn real_build() -> Sandbox {
    built(&format!(
        "version=0.3.0\ncommit={COMMIT}\nclean=true\ndry_run=false\n"
    ))
}

fn publish(sandbox: &Sandbox, args: &[&str]) -> Run {
    let out = sandbox.path().join("out");
    let mut all = vec![out.to_str().unwrap()];
    all.extend_from_slice(args);
    run(sandbox.command(&script("publish-release.sh"), &all))
}

fn uploaded(sandbox: &Sandbox) -> bool {
    sandbox.calls().contains("gh release create")
}

fn published(sandbox: &Sandbox) -> bool {
    sandbox.calls().contains("gh release edit")
}

mod given_a_dry_runs_build {
    use super::*;

    #[test]
    fn when_publishing_then_it_refuses_before_uploading() {
        let sandbox = built(&format!(
            "version=0.3.0\ncommit={COMMIT}\nclean=true\ndry_run=true\n"
        ));
        let result = publish(&sandbox, &["v0.3.0"]);
        assert!(
            !result.success && result.stderr.contains("dry run"),
            "{}",
            result.stderr
        );
        assert!(!uploaded(&sandbox));
    }
}

mod given_a_build_from_a_changed_tree {
    use super::*;

    #[test]
    fn when_publishing_then_it_refuses_before_uploading() {
        let sandbox = built(&format!(
            "version=0.3.0\ncommit={COMMIT}\nclean=false\ndry_run=false\n"
        ));
        let result = publish(&sandbox, &["v0.3.0"]);
        assert!(
            !result.success && result.stderr.contains("uncommitted"),
            "{}",
            result.stderr
        );
        assert!(!uploaded(&sandbox));
    }
}

mod given_a_folder_without_a_build_record {
    use super::*;

    #[test]
    fn when_publishing_then_it_refuses_naming_the_build_script() {
        let sandbox = real_build();
        std::fs::remove_file(sandbox.path().join("out/build-info")).unwrap();
        let result = publish(&sandbox, &["v0.3.0"]);
        assert!(
            !result.success && result.stderr.contains("scripts/release/build-macos.sh"),
            "{}",
            result.stderr
        );
    }
}

mod given_a_clean_real_build {
    use super::*;

    #[test]
    fn when_publishing_another_versions_tag_then_it_refuses() {
        let sandbox = real_build();
        let result = publish(&sandbox, &["v0.4.0"]);
        assert!(
            !result.success && result.stderr.contains("v0.3.0"),
            "{}",
            result.stderr
        );
        assert!(!uploaded(&sandbox));
    }

    #[test]
    fn when_gh_is_logged_out_then_it_refuses_naming_gh_auth_login() {
        let sandbox = real_build();
        sandbox.answer("logged-out", "");
        let result = publish(&sandbox, &["v0.3.0"]);
        assert!(
            !result.success && result.stderr.contains("`gh auth login`"),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_the_repository_is_private_then_it_refuses_before_uploading() {
        let sandbox = real_build();
        sandbox.answer("repos/Hexsis-LLC__orc-notes", "PRIVATE\n");
        let result = publish(&sandbox, &["v0.3.0"]);
        assert!(
            !result.success && result.stderr.contains("private"),
            "{}",
            result.stderr
        );
        assert!(!uploaded(&sandbox));
    }

    #[test]
    fn when_the_tag_isnt_on_github_then_it_refuses_naming_the_push() {
        let sandbox = real_build();
        std::fs::remove_file(sandbox.path().join("tag-commit")).unwrap();
        let result = publish(&sandbox, &["v0.3.0"]);
        assert!(
            !result.success && result.stderr.contains("`git push origin v0.3.0`"),
            "{}",
            result.stderr
        );
        assert!(!uploaded(&sandbox));
    }

    #[test]
    fn when_the_tag_points_at_another_commit_then_it_refuses_before_uploading() {
        let sandbox = real_build();
        sandbox.answer("tag-commit", "2222222222222222222222222222222222222222\n");
        let result = publish(&sandbox, &["v0.3.0"]);
        assert!(
            !result.success && result.stderr.contains("2222222"),
            "{}",
            result.stderr
        );
        assert!(!uploaded(&sandbox));
    }

    mod when_uploading {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = real_build();
            let result = publish(&sandbox, &["v0.3.0"]);
            (sandbox, result)
        }

        #[test]
        fn then_it_creates_a_draft_with_every_file() {
            let (sandbox, result) = act();
            assert!(result.success, "{}", result.stderr);
            let create = sandbox
                .calls()
                .lines()
                .find(|line| line.starts_with("gh release create"))
                .unwrap_or_default()
                .to_owned();
            for part in [
                "--draft",
                ARCHIVE,
                &format!("{ARCHIVE}.sig"),
                "latest.json",
                "SHA256SUMS",
            ] {
                assert!(create.contains(part), "{part} missing from {create}");
            }
        }

        #[test]
        fn then_it_doesnt_publish_the_draft() {
            let (sandbox, _) = act();
            assert!(!published(&sandbox));
        }

        #[test]
        fn then_it_never_uploads_the_build_record() {
            let (sandbox, _) = act();
            assert!(!sandbox.calls().contains("build-info"));
        }
    }

    #[test]
    fn when_a_draft_with_other_files_is_left_then_it_refuses_naming_the_delete() {
        let sandbox = real_build();
        sandbox.answer("release-state", "draft");
        sandbox.answer("release-sums", "sums of another build\n");
        let result = publish(&sandbox, &["v0.3.0"]);
        assert!(
            !result.success && result.stderr.contains("gh release delete v0.3.0"),
            "{}",
            result.stderr
        );
        assert!(!uploaded(&sandbox));
    }

    #[test]
    fn when_the_release_is_published_with_these_files_then_it_succeeds_changing_nothing() {
        let sandbox = real_build();
        sandbox.answer("release-state", "published");
        sandbox.answer("release-sums", "sums of this build\n");
        let result = publish(&sandbox, &["v0.3.0"]);
        assert!(result.success && !uploaded(&sandbox), "{}", result.stderr);
    }

    #[test]
    fn when_the_release_is_published_with_other_files_then_it_refuses() {
        let sandbox = real_build();
        sandbox.answer("release-state", "published");
        sandbox.answer("release-sums", "sums of another build\n");
        let result = publish(&sandbox, &["v0.3.0"]);
        assert!(
            !result.success && result.stderr.contains("new version"),
            "{}",
            result.stderr
        );
    }
}

mod given_the_draft_uploaded {
    use super::*;

    /// The draft holds exactly this build's files, the four Linux files, and
    /// the two Windows files, as every release must before it's published.
    fn setup() -> Sandbox {
        drafted_complete()
    }

    #[test]
    fn when_the_drafts_archive_differs_then_publish_refuses_naming_it() {
        let sandbox = setup();
        sandbox.answer(&format!("release-files/{ARCHIVE}"), "another archive");
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(
            !result.success && result.stderr.contains(ARCHIVE),
            "{}",
            result.stderr
        );
        assert!(!published(&sandbox));
    }

    #[test]
    fn when_the_drafts_manifest_differs_then_publish_refuses_naming_it() {
        let sandbox = setup();
        sandbox.answer("release-files/latest.json", "{\"version\": \"9.9.9\"}");
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(
            !result.success && result.stderr.contains("latest.json"),
            "{}",
            result.stderr
        );
        assert!(!published(&sandbox));
    }

    #[test]
    fn when_publishing_with_publish_then_it_makes_the_draft_the_latest_release() {
        let sandbox = setup();
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(result.success, "{}", result.stderr);
        assert!(
            sandbox
                .calls()
                .lines()
                .any(|line| line.starts_with("gh release edit")
                    && line.contains("--draft=false")
                    && line.contains("--latest")),
            "{}",
            sandbox.calls()
        );
    }

    #[test]
    fn when_the_drafts_sums_differ_then_publish_refuses() {
        let sandbox = setup();
        sandbox.answer("release-sums", "sums of another build\n");
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(!result.success, "{}", result.stdout);
        assert!(!published(&sandbox));
    }

    #[test]
    fn when_the_draft_lacks_a_file_then_publish_refuses_naming_it() {
        let sandbox = setup();
        sandbox.answer(
            "release-assets",
            &format!("{ARCHIVE}\n{ARCHIVE}.sig\nSHA256SUMS\n"),
        );
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(
            !result.success && result.stderr.contains("latest.json"),
            "{}",
            result.stderr
        );
        assert!(!published(&sandbox));
    }
}

#[test]
fn given_no_draft_when_publishing_with_publish_then_it_refuses_naming_the_upload() {
    let sandbox = real_build();
    let result = publish(&sandbox, &["v0.3.0", "--publish"]);
    assert!(
        !result.success && result.stderr.contains("without --publish"),
        "{}",
        result.stderr
    );
    assert!(!published(&sandbox));
}

// The Linux files publish-linux.sh attaches to the draft and the Windows files
// publish-windows.sh does: --publish accepts exactly these six beside the
// Mac's four, when each package's digest is the one its platform's checksum
// file gives (release-arch-linux FR-014, AC-011; release-deb-rpm FR-009,
// AC-009; windows-release FR-014, AC-005).
const LINUX_TARBALL: &str = "Orc.Notes_0.3.0_linux_x86_64.tar.gz";
const LINUX_DEB: &str = "orc-notes_amd64.deb";
const LINUX_RPM: &str = "orc-notes.x86_64.rpm";
const LINUX_SUMS: &str = "SHA256SUMS-linux-x86_64";
/// The Linux packages' bytes in these tests, and their SHA-256 digests.
const LINUX_BYTES: &str = "linux archive";
const LINUX_SHA256: &str = "17654c6329451477f47d7282ae377c716cb7dff6641a53819dbaa1a7fa19470e";
const DEB_BYTES: &str = "linux deb";
const DEB_SHA256: &str = "e43c52536b13354d8a81a05424ec3368752b36062efb8a47a033ba363e0f04a2";
const RPM_BYTES: &str = "linux rpm";
const RPM_SHA256: &str = "55d39874ff70810ca0b704d9ba5d415420ed169529057edf0fb651fe76d131e1";

const WINDOWS_INSTALLER: &str = "orc-notes_x64-setup.exe";
const WINDOWS_SUMS: &str = "SHA256SUMS-windows-x86_64";
const WINDOWS_BYTES: &str = "windows installer";
const WINDOWS_SHA256: &str = "ba44ab11d72e5f252946168d931404e49652190eeb702ab97e65b275abd78ab3";

/// Every file the draft holds beside the Mac's.
const ATTACHED: [&str; 6] = [
    LINUX_TARBALL,
    LINUX_DEB,
    LINUX_RPM,
    LINUX_SUMS,
    WINDOWS_INSTALLER,
    WINDOWS_SUMS,
];

/// The draft's file list without `missing`.
fn assets_without(missing: &[&str]) -> String {
    let kept: Vec<&str> = ATTACHED
        .into_iter()
        .filter(|name| !missing.contains(name))
        .collect();
    assets_with(&kept)
}

/// The draft's file list: the Mac's four, then `attached`, one per line.
fn assets_with(attached: &[&str]) -> String {
    let mut assets = format!("{ARCHIVE}\n{ARCHIVE}.sig\nSHA256SUMS\nlatest.json\n");
    for name in attached {
        assets.push_str(name);
        assets.push('\n');
    }
    assets
}

/// A real build, and its draft holding the Mac's four files, the four Linux
/// files, and the two Windows files, with each package's digest in its
/// platform's checksum file.
fn drafted_complete() -> Sandbox {
    let sandbox = real_build();
    sandbox.answer("release-state", "draft");
    sandbox.answer("release-sums", "sums of this build\n");
    sandbox.answer("release-assets", &assets_with(&ATTACHED));
    sandbox.answer(&format!("release-files/{ARCHIVE}"), "archive");
    sandbox.answer(&format!("release-files/{ARCHIVE}.sig"), "signature");
    sandbox.answer("release-files/latest.json", "{}");
    sandbox.answer(&format!("release-files/{LINUX_TARBALL}"), LINUX_BYTES);
    sandbox.answer(&format!("release-files/{LINUX_DEB}"), DEB_BYTES);
    sandbox.answer(&format!("release-files/{LINUX_RPM}"), RPM_BYTES);
    sandbox.answer(
        &format!("release-files/{LINUX_SUMS}"),
        &format!(
            "{LINUX_SHA256}  {LINUX_TARBALL}\n{DEB_SHA256}  {LINUX_DEB}\n{RPM_SHA256}  {LINUX_RPM}\n"
        ),
    );
    sandbox.answer(&format!("release-files/{WINDOWS_INSTALLER}"), WINDOWS_BYTES);
    sandbox.answer(
        &format!("release-files/{WINDOWS_SUMS}"),
        &format!("{WINDOWS_SHA256}  {WINDOWS_INSTALLER}\n"),
    );
    sandbox
}

mod given_the_draft_with_the_linux_and_windows_files {
    use super::*;

    #[test]
    fn when_publishing_with_publish_then_it_makes_the_draft_the_latest_release() {
        let sandbox = drafted_complete();
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(result.success && published(&sandbox), "{}", result.stderr);
    }

    #[test]
    fn when_the_linux_tarball_isnt_what_its_sums_give_then_publish_refuses_naming_them() {
        let sandbox = drafted_complete();
        sandbox.answer(
            &format!("release-files/{LINUX_TARBALL}"),
            "another linux archive",
        );
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(
            !result.success && result.stderr.contains(LINUX_SUMS) && !published(&sandbox),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_the_rpm_isnt_what_its_sums_give_then_publish_refuses_naming_its_delete() {
        let sandbox = drafted_complete();
        sandbox.answer(&format!("release-files/{LINUX_RPM}"), "another rpm");
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(
            !result.success
                && result.stderr.contains(&format!(
                    "`gh release delete-asset v0.3.0 {LINUX_RPM} --repo Hexsis-LLC/orc-notes --yes`"
                ))
                && !published(&sandbox),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_the_draft_holds_the_tarball_and_sums_without_the_deb_and_rpm_then_publish_refuses_naming_them_and_publish_linux()
     {
        let sandbox = drafted_complete();
        sandbox.answer("release-assets", &assets_without(&[LINUX_DEB, LINUX_RPM]));
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(
            !result.success
                && result
                    .stderr
                    .contains(&format!("lacks {LINUX_DEB} {LINUX_RPM},"))
                && result.stderr.contains("`scripts/release/publish-linux.sh")
                && !published(&sandbox),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_the_draft_holds_the_tarball_without_its_sums_then_publish_refuses_naming_publish_linux()
    {
        let sandbox = drafted_complete();
        sandbox.answer(
            "release-assets",
            &assets_without(&[LINUX_DEB, LINUX_RPM, LINUX_SUMS]),
        );
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(
            !result.success
                && result.stderr.contains("`scripts/release/publish-linux.sh")
                && !published(&sandbox),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_the_installer_isnt_what_its_sums_give_then_publish_refuses_naming_its_delete() {
        let sandbox = drafted_complete();
        sandbox.answer(
            &format!("release-files/{WINDOWS_INSTALLER}"),
            "another installer",
        );
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(
            !result.success
                && result.stderr.contains(&format!(
                    "`gh release delete-asset v0.3.0 {WINDOWS_INSTALLER} --repo Hexsis-LLC/orc-notes --yes`"
                ))
                && !published(&sandbox),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_the_draft_holds_the_installer_without_its_sums_then_publish_refuses_naming_them() {
        let sandbox = drafted_complete();
        sandbox.answer("release-assets", &assets_without(&[WINDOWS_SUMS]));
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(
            !result.success
                && result.stderr.contains(&format!("lacks {WINDOWS_SUMS},"))
                && !published(&sandbox),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_the_draft_also_holds_another_file_then_publish_refuses() {
        let sandbox = drafted_complete();
        sandbox.answer(
            "release-assets",
            &format!("{}notes.txt\n", assets_with(&ATTACHED)),
        );
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(
            !result.success && result.stderr.contains("beyond") && !published(&sandbox),
            "{}",
            result.stderr
        );
    }
}

// Every release is published with its Linux files: the owner's "Always
// require Linux" (2026-12-02, release-deb-rpm FR-009, AC-009).
mod given_a_draft_with_the_mac_s_files_only {
    use super::*;

    fn act() -> (Sandbox, Run) {
        let sandbox = drafted_complete();
        sandbox.answer("release-assets", &assets_with(&[]));
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        (sandbox, result)
    }

    #[test]
    fn when_publishing_with_publish_then_it_refuses_naming_the_four_linux_files() {
        let (_sandbox, result) = act();
        assert!(
            !result.success
                && result.stderr.contains(&format!(
                    "lacks {LINUX_TARBALL} {LINUX_DEB} {LINUX_RPM} {LINUX_SUMS},"
                )),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_publishing_with_publish_then_it_names_the_linux_build_and_publish_linux() {
        let (_sandbox, result) = act();
        assert!(
            result.stderr.contains("`scripts/release/build-linux.sh`")
                && result.stderr.contains(
                    "`scripts/release/publish-linux.sh target/release-bundle-linux v0.3.0`"
                ),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_publishing_with_publish_then_it_publishes_nothing() {
        let (sandbox, _result) = act();
        assert!(!published(&sandbox), "{}", sandbox.calls());
    }
}

// Every release ships for Windows too: the owner's "publish as a release
// alongside linux and mac" (2026-12-25, windows-release FR-014, AC-005).
mod given_a_draft_without_the_windows_files {
    use super::*;

    fn act() -> (Sandbox, Run) {
        let sandbox = drafted_complete();
        sandbox.answer(
            "release-assets",
            &assets_without(&[WINDOWS_INSTALLER, WINDOWS_SUMS]),
        );
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        (sandbox, result)
    }

    #[test]
    fn when_publishing_with_publish_then_it_refuses_naming_both_files() {
        let (_sandbox, result) = act();
        assert!(
            !result.success
                && result
                    .stderr
                    .contains(&format!("lacks {WINDOWS_INSTALLER} {WINDOWS_SUMS},")),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_publishing_with_publish_then_it_names_the_windows_build_and_publish_windows() {
        let (_sandbox, result) = act();
        assert!(
            result.stderr.contains("`scripts/release/build-windows.sh`")
                && result.stderr.contains(
                    "`scripts/release/publish-windows.sh target/release-bundle-windows v0.3.0`"
                ),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_publishing_with_publish_then_it_doesn_t_ask_for_the_linux_files() {
        let (_sandbox, result) = act();
        assert!(!result.stderr.contains("build-linux"), "{}", result.stderr);
    }

    #[test]
    fn when_publishing_with_publish_then_it_publishes_nothing() {
        let (sandbox, _result) = act();
        assert!(!published(&sandbox), "{}", sandbox.calls());
    }
}

#[test]
fn given_a_draft_with_a_file_beyond_the_releases_when_publishing_with_publish_then_it_refuses() {
    let sandbox = real_build();
    sandbox.answer("release-state", "draft");
    sandbox.answer("release-sums", "sums of this build\n");
    sandbox.answer(
        "release-assets",
        &format!("{ARCHIVE}\n{ARCHIVE}.sig\nSHA256SUMS\nlatest.json\nnotes.txt\n"),
    );
    let result = publish(&sandbox, &["v0.3.0", "--publish"]);
    assert!(
        !result.success && result.stderr.contains("beyond") && !published(&sandbox),
        "{}",
        result.stderr
    );
}

// A rerun on a published release still recognises it by the Mac's
// SHA256SUMS alone, whatever Linux files it holds (release-arch-linux FR-014).
#[test]
fn given_the_release_published_with_the_linux_files_when_publishing_again_then_it_reads_only_sha256sums()
 {
    let sandbox = drafted_complete();
    sandbox.answer("release-state", "published");
    let result = publish(&sandbox, &["v0.3.0", "--publish"]);
    assert!(result.success, "{}", result.stderr);
    let downloads: Vec<String> = sandbox
        .calls()
        .lines()
        .filter(|line| line.starts_with("gh release download"))
        .map(str::to_owned)
        .collect();
    assert!(
        downloads
            .iter()
            .all(|line| line.contains("--pattern SHA256SUMS ")),
        "{downloads:?}"
    );
}
