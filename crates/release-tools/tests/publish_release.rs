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

    /// The draft holds exactly this build's files.
    fn setup() -> Sandbox {
        let sandbox = real_build();
        sandbox.answer("release-state", "draft");
        sandbox.answer("release-sums", "sums of this build\n");
        sandbox.answer(
            "release-assets",
            &format!("{ARCHIVE}\n{ARCHIVE}.sig\nSHA256SUMS\nlatest.json\n"),
        );
        sandbox.answer(&format!("release-files/{ARCHIVE}"), "archive");
        sandbox.answer(&format!("release-files/{ARCHIVE}.sig"), "signature");
        sandbox.answer("release-files/latest.json", "{}");
        sandbox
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

// The Linux files publish-linux.sh attaches to the draft: --publish accepts
// exactly these two beside the Mac's four, when the tarball's digest is the
// one its checksum file gives (release-arch-linux FR-014, AC-011).
const LINUX_TARBALL: &str = "Orc.Notes_0.3.0_linux_x86_64.tar.gz";
const LINUX_SUMS: &str = "SHA256SUMS-linux-x86_64";
/// The Linux tarball's bytes in these tests, and their SHA-256 digest.
const LINUX_BYTES: &str = "linux archive";
const LINUX_SHA256: &str = "17654c6329451477f47d7282ae377c716cb7dff6641a53819dbaa1a7fa19470e";

/// A real build, and its draft holding the Mac's four files and the Linux
/// pair, with the tarball's digest in its checksum file.
fn drafted_with_linux() -> Sandbox {
    let sandbox = real_build();
    sandbox.answer("release-state", "draft");
    sandbox.answer("release-sums", "sums of this build\n");
    sandbox.answer(
        "release-assets",
        &format!(
            "{ARCHIVE}\n{ARCHIVE}.sig\nSHA256SUMS\nlatest.json\n{LINUX_TARBALL}\n{LINUX_SUMS}\n"
        ),
    );
    sandbox.answer(&format!("release-files/{ARCHIVE}"), "archive");
    sandbox.answer(&format!("release-files/{ARCHIVE}.sig"), "signature");
    sandbox.answer("release-files/latest.json", "{}");
    sandbox.answer(&format!("release-files/{LINUX_TARBALL}"), LINUX_BYTES);
    sandbox.answer(
        &format!("release-files/{LINUX_SUMS}"),
        &format!("{LINUX_SHA256}  {LINUX_TARBALL}\n"),
    );
    sandbox
}

mod given_the_draft_with_the_linux_files {
    use super::*;

    #[test]
    fn when_publishing_with_publish_then_it_makes_the_draft_the_latest_release() {
        let sandbox = drafted_with_linux();
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(result.success && published(&sandbox), "{}", result.stderr);
    }

    #[test]
    fn when_the_linux_tarball_isnt_what_its_sums_give_then_publish_refuses_naming_them() {
        let sandbox = drafted_with_linux();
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
    fn when_the_draft_holds_the_tarball_without_its_sums_then_publish_refuses_naming_publish_linux()
    {
        let sandbox = drafted_with_linux();
        sandbox.answer(
            "release-assets",
            &format!("{ARCHIVE}\n{ARCHIVE}.sig\nSHA256SUMS\nlatest.json\n{LINUX_TARBALL}\n"),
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
    fn when_the_draft_also_holds_another_file_then_publish_refuses() {
        let sandbox = drafted_with_linux();
        sandbox.answer(
            "release-assets",
            &format!(
                "{ARCHIVE}\n{ARCHIVE}.sig\nSHA256SUMS\nlatest.json\n{LINUX_TARBALL}\n{LINUX_SUMS}\nnotes.txt\n"
            ),
        );
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(
            !result.success && result.stderr.contains("beyond") && !published(&sandbox),
            "{}",
            result.stderr
        );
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
    let sandbox = drafted_with_linux();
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
