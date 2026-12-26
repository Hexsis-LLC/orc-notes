//! scripts/release/publish-windows.sh attaches the Windows installer, its
//! update signature, and its SHA256SUMS-windows-x86_64 to the release made for the tag,
//! under the rules publish-windows.sh follows, whose steps it shares
//! (scripts/release/attach-files.sh): only a clean, real Windows build of the
//! tag's commit, into a public repository, never creating a release or
//! replacing or deleting a file, each upload checked byte for byte
//! (windows-release FR-013, AC-005; windows-updater FR-007). A stand-in `gh` answers; nothing reaches
//! GitHub.
//!
//! Not on Windows: the release workflow runs the script on Ubuntu, and a person
//! on a Mac or on Linux.
#![cfg(not(windows))]

mod support;

use support::{Run, Sandbox, run, script};

const COMMIT: &str = "1111111111111111111111111111111111111111";
const INSTALLER: &str = "orc-notes_x64-setup.exe";
const SIGNATURE: &str = "orc-notes_x64-setup.exe.sig";
const SUMS: &str = "SHA256SUMS-windows-x86_64";
/// The files the Mac's and the Linux flow put on the release.
const OTHER_FILES: &str = "Orc.Notes_0.3.0_universal.app.tar.gz\nOrc.Notes_0.3.0_universal.app.tar.gz.sig\nlatest.json\nSHA256SUMS\nSHA256SUMS-linux-x86_64\n";
/// The installer's bytes in these tests, and their SHA-256 digest.
const INSTALLER_BYTES: &str = "windows installer";
const INSTALLER_SHA256: &str = "ba44ab11d72e5f252946168d931404e49652190eeb702ab97e65b275abd78ab3";
/// The signature's.
const SIGNATURE_BYTES: &str = "signature";
const SIGNATURE_SHA256: &str = "1a2fc26dc7ea5a2a4748b7cb2b1ef193d96ab2c99f93092f69e63075b28d1278";

fn sums_text() -> String {
    format!("{INSTALLER_SHA256}  {INSTALLER}\n{SIGNATURE_SHA256}  {SIGNATURE}\n")
}

/// Puts every Windows file on the release, with this build's bytes.
fn holding_all(sandbox: &Sandbox) {
    holding(sandbox, INSTALLER, INSTALLER_BYTES);
    holding(sandbox, SIGNATURE, SIGNATURE_BYTES);
    holding(sandbox, SUMS, &sums_text());
}

/// A sandbox with a Windows build in `out/`, a public repository, the tag on
/// GitHub at the built commit, and no release yet.
fn built(record: &str) -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.answer(&format!("out/{INSTALLER}"), INSTALLER_BYTES);
    sandbox.answer(&format!("out/{SIGNATURE}"), SIGNATURE_BYTES);
    sandbox.answer(&format!("out/{SUMS}"), &sums_text());
    sandbox.answer("out/build-info", record);
    sandbox.answer("repos/Hexsis-LLC__orc-notes", "PUBLIC\n");
    sandbox.answer("tag-commit", &format!("{COMMIT}\n"));
    sandbox
}

fn real_build() -> Sandbox {
    built(&format!(
        "platform=windows-x86_64\nversion=0.3.0\ncommit={COMMIT}\nclean=true\ndry_run=false\n"
    ))
}

/// A real build, and the tag's release, in `state` (draft
/// or published), holding the other platforms' files.
fn released(state: &str) -> Sandbox {
    let sandbox = real_build();
    sandbox.answer("release-state", state);
    sandbox.answer("release-assets", OTHER_FILES);
    sandbox
}

/// Puts a Windows file on the release, with `bytes`.
fn holding(sandbox: &Sandbox, name: &str, bytes: &str) {
    let assets = std::fs::read_to_string(sandbox.path().join("release-assets")).unwrap();
    sandbox.answer("release-assets", &format!("{assets}{name}\n"));
    sandbox.answer(&format!("release-files/{name}"), bytes);
}

fn publish(sandbox: &Sandbox, tag: &str) -> Run {
    let out = sandbox.path().join("out");
    run(sandbox.command(&script("publish-windows.sh"), &[out.to_str().unwrap(), tag]))
}

fn uploads(sandbox: &Sandbox) -> Vec<String> {
    sandbox
        .calls()
        .lines()
        .filter(|line| line.starts_with("gh release upload"))
        .map(str::to_owned)
        .collect()
}

fn uploaded(sandbox: &Sandbox) -> bool {
    !uploads(sandbox).is_empty()
}

/// The file names one `gh release upload` call was given.
fn uploaded_names(call: &str) -> Vec<String> {
    let mut words = call.split_whitespace().skip(4);
    let mut names = Vec::new();
    while let Some(word) = words.next() {
        if word == "--repo" {
            words.next();
        } else {
            names.push(word.rsplit('/').next().unwrap().to_owned());
        }
    }
    names
}

mod given_a_dry_runs_build {
    use super::*;

    #[test]
    fn when_publishing_then_it_refuses_before_uploading() {
        let sandbox = built(&format!(
            "platform=windows-x86_64\nversion=0.3.0\ncommit={COMMIT}\nclean=true\ndry_run=true\n"
        ));
        sandbox.answer("release-state", "draft");
        let result = publish(&sandbox, "v0.3.0");
        assert!(
            !result.success && result.stderr.contains("dry run") && !uploaded(&sandbox),
            "{}",
            result.stderr
        );
    }
}

mod given_a_build_from_a_changed_tree {
    use super::*;

    #[test]
    fn when_publishing_then_it_refuses_before_uploading() {
        let sandbox = built(&format!(
            "platform=windows-x86_64\nversion=0.3.0\ncommit={COMMIT}\nclean=false\ndry_run=false\n"
        ));
        sandbox.answer("release-state", "draft");
        let result = publish(&sandbox, "v0.3.0");
        assert!(
            !result.success && result.stderr.contains("uncommitted") && !uploaded(&sandbox),
            "{}",
            result.stderr
        );
    }
}

mod given_a_folder_without_a_build_record {
    use super::*;

    #[test]
    fn when_publishing_then_it_refuses_naming_the_build_script() {
        let sandbox = released("draft");
        std::fs::remove_file(sandbox.path().join("out/build-info")).unwrap();
        let result = publish(&sandbox, "v0.3.0");
        assert!(
            !result.success
                && result
                    .stderr
                    .contains("`scripts/release/build-windows.sh && "),
            "{}",
            result.stderr
        );
    }
}

mod given_a_linux_build {
    use super::*;

    #[test]
    fn when_publishing_then_it_refuses_naming_the_windows_build_script() {
        let sandbox = built(&format!(
            "platform=linux-x86_64\nversion=0.3.0\ncommit={COMMIT}\nclean=true\ndry_run=false\n"
        ));
        sandbox.answer("release-state", "draft");
        let result = publish(&sandbox, "v0.3.0");
        assert!(
            !result.success
                && result
                    .stderr
                    .contains("`scripts/release/build-windows.sh && "),
            "{}",
            result.stderr
        );
    }
}

// Without its signature, no installed app could update to it.
#[test]
fn given_an_unsigned_build_when_publishing_then_it_refuses_naming_sign_updates() {
    let sandbox = released("draft");
    std::fs::remove_file(sandbox.path().join(format!("out/{SIGNATURE}"))).unwrap();
    let result = publish(&sandbox, "v0.3.0");
    assert!(
        !result.success
            && result.stderr.contains("scripts/release/sign-updates.sh")
            && !uploaded(&sandbox),
        "{}",
        result.stderr
    );
}

mod given_an_installer_its_sums_dont_list {
    use super::*;

    #[test]
    fn when_publishing_then_it_refuses_naming_the_sums_before_uploading() {
        let sandbox = released("draft");
        sandbox.answer(&format!("out/{INSTALLER}"), "another installer");
        let result = publish(&sandbox, "v0.3.0");
        assert!(
            !result.success && result.stderr.contains(SUMS) && !uploaded(&sandbox),
            "{}",
            result.stderr
        );
    }
}

mod given_a_clean_real_build {
    use super::*;

    #[test]
    fn when_publishing_another_versions_tag_then_it_refuses_naming_the_builds() {
        let sandbox = released("draft");
        let result = publish(&sandbox, "v0.4.0");
        assert!(
            !result.success && result.stderr.contains("v0.3.0") && !uploaded(&sandbox),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_gh_is_logged_out_then_it_refuses_naming_gh_auth_login() {
        let sandbox = released("draft");
        sandbox.answer("logged-out", "");
        let result = publish(&sandbox, "v0.3.0");
        assert!(
            !result.success && result.stderr.contains("`gh auth login`"),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_the_repository_is_private_then_it_refuses_before_uploading() {
        let sandbox = released("draft");
        sandbox.answer("repos/Hexsis-LLC__orc-notes", "PRIVATE\n");
        let result = publish(&sandbox, "v0.3.0");
        assert!(
            !result.success && result.stderr.contains("private") && !uploaded(&sandbox),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_the_tag_isnt_on_github_then_it_refuses_naming_the_push() {
        let sandbox = released("draft");
        std::fs::remove_file(sandbox.path().join("tag-commit")).unwrap();
        let result = publish(&sandbox, "v0.3.0");
        assert!(
            !result.success
                && result.stderr.contains("`git push origin v0.3.0`")
                && !uploaded(&sandbox),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_the_tag_points_at_another_commit_then_it_refuses_before_uploading() {
        let sandbox = released("draft");
        sandbox.answer("tag-commit", "2222222222222222222222222222222222222222\n");
        let result = publish(&sandbox, "v0.3.0");
        assert!(
            !result.success && result.stderr.contains("2222222") && !uploaded(&sandbox),
            "{}",
            result.stderr
        );
    }

    mod when_the_tag_has_no_release {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = real_build();
            let result = publish(&sandbox, "v0.3.0");
            (sandbox, result)
        }

        #[test]
        fn then_it_refuses_naming_how_to_make_the_draft() {
            let (_, result) = act();
            assert!(
                !result.success
                    && result
                        .stderr
                        .contains("`gh release create v0.3.0 --repo Hexsis-LLC/orc-notes --draft"),
                "{}",
                result.stderr
            );
        }

        #[test]
        fn then_it_creates_no_release() {
            let (sandbox, _) = act();
            assert!(!sandbox.calls().contains("gh release create"));
        }
    }
}

mod given_the_macs_draft {
    use super::*;

    mod when_publishing {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = released("draft");
            let result = publish(&sandbox, "v0.3.0");
            (sandbox, result)
        }

        #[test]
        fn then_it_uploads_exactly_the_three_windows_files() {
            let (sandbox, result) = act();
            assert!(result.success, "{}", result.stderr);
            let mut names: Vec<String> = uploads(&sandbox)
                .iter()
                .flat_map(|call| uploaded_names(call))
                .collect();
            names.sort_unstable();
            assert_eq!(names, [SUMS, INSTALLER, SIGNATURE]);
        }

        #[test]
        fn then_it_never_replaces_a_file() {
            let (sandbox, _) = act();
            assert!(
                !sandbox.calls().contains("--clobber"),
                "{}",
                sandbox.calls()
            );
        }

        #[test]
        fn then_it_deletes_nothing() {
            let (sandbox, _) = act();
            assert!(!sandbox.calls().contains("delete"), "{}", sandbox.calls());
        }

        #[test]
        fn then_it_neither_creates_nor_edits_a_release() {
            let (sandbox, _) = act();
            let calls = sandbox.calls();
            assert!(
                !calls.contains("gh release create") && !calls.contains("gh release edit"),
                "{calls}"
            );
        }

        #[test]
        fn then_it_downloads_each_upload_to_compare_it() {
            let (sandbox, _) = act();
            let calls = sandbox.calls();
            let after_upload: Vec<&str> = calls
                .lines()
                .skip_while(|line| !line.starts_with("gh release upload"))
                .filter(|line| line.starts_with("gh release download"))
                .collect();
            for name in [INSTALLER, SIGNATURE, SUMS] {
                assert!(
                    after_upload
                        .iter()
                        .any(|line| line.contains(&format!("--pattern {name} "))),
                    "{name} isn't downloaded after the upload:\n{calls}"
                );
            }
        }
    }

    #[test]
    fn when_an_upload_arrives_with_other_bytes_then_it_refuses_naming_the_delete() {
        let sandbox = released("draft");
        sandbox.answer("upload-corrupts", "");
        let result = publish(&sandbox, "v0.3.0");
        assert!(
            !result.success
                && result.stderr.contains(&format!(
                    "`gh release delete-asset v0.3.0 {INSTALLER} --repo Hexsis-LLC/orc-notes --yes`"
                )),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_it_already_holds_every_file_with_these_bytes_then_it_succeeds_uploading_nothing() {
        let sandbox = released("draft");
        holding_all(&sandbox);
        let result = publish(&sandbox, "v0.3.0");
        assert!(result.success && !uploaded(&sandbox), "{}", result.stderr);
    }

    #[test]
    fn when_it_already_holds_the_installer_with_these_bytes_then_it_uploads_only_the_others() {
        let sandbox = released("draft");
        holding(&sandbox, INSTALLER, INSTALLER_BYTES);
        let result = publish(&sandbox, "v0.3.0");
        assert!(result.success, "{}", result.stderr);
        let names: Vec<String> = uploads(&sandbox)
            .iter()
            .flat_map(|call| uploaded_names(call))
            .collect();
        assert_eq!(names, vec![SIGNATURE, SUMS]);
    }

    mod when_it_holds_an_installer_with_other_bytes {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = released("draft");
            holding(&sandbox, INSTALLER, "another installer");
            let result = publish(&sandbox, "v0.3.0");
            (sandbox, result)
        }

        #[test]
        fn then_it_refuses_naming_the_delete() {
            let (_, result) = act();
            assert!(
                !result.success
                    && result.stderr.contains(&format!(
                        "`gh release delete-asset v0.3.0 {INSTALLER} --repo Hexsis-LLC/orc-notes --yes`"
                    )),
                "{}",
                result.stderr
            );
        }

        #[test]
        fn then_it_uploads_nothing() {
            let (sandbox, _) = act();
            assert!(!uploaded(&sandbox), "{}", sandbox.calls());
        }
    }
}

// A failed download says nothing about the file's bytes, so its refusal
// advises neither deleting a file that may be right nor releasing a new
// version (review #62).
mod given_a_release_whose_installer_cant_be_downloaded {
    use super::*;

    fn act(state: &str) -> Run {
        let sandbox = released(state);
        holding(&sandbox, INSTALLER, INSTALLER_BYTES);
        std::fs::remove_file(sandbox.path().join(format!("release-files/{INSTALLER}"))).unwrap();
        publish(&sandbox, "v0.3.0")
    }

    #[test]
    fn when_publishing_to_the_draft_then_it_refuses_naming_the_failed_download() {
        let result = act("draft");
        assert!(
            !result.success
                && result
                    .stderr
                    .contains(&format!("can't download {INSTALLER}")),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_publishing_to_the_draft_then_it_advises_no_delete() {
        let result = act("draft");
        assert!(!result.stderr.contains("delete-asset"), "{}", result.stderr);
    }

    #[test]
    fn when_publishing_to_the_published_release_then_it_advises_no_new_version() {
        let result = act("published");
        assert!(!result.stderr.contains("new version"), "{}", result.stderr);
    }
}

// After an upload, the files are on the release, so a download back that
// fails mustn't say nothing changed (review #62).
#[test]
fn given_uploads_that_cant_be_downloaded_back_when_publishing_then_it_says_they_were_uploaded() {
    let sandbox = released("draft");
    sandbox.answer("upload-unreadable", "");
    let result = publish(&sandbox, "v0.3.0");
    assert!(
        !result.success
            && result.stderr.contains(&format!("uploaded {INSTALLER}"))
            && !result.stderr.contains("nothing was changed"),
        "{}",
        result.stderr
    );
}

// The draft is published while this run uploads, and an upload arrives with
// other bytes: the advice reads the release's state again, so it never says
// to delete a published file (review #62).
mod given_a_draft_published_during_a_corrupted_upload {
    use super::*;

    fn act() -> Run {
        let sandbox = released("draft");
        sandbox.answer("upload-corrupts", "");
        sandbox.answer("upload-publishes", "");
        publish(&sandbox, "v0.3.0")
    }

    #[test]
    fn when_publishing_then_it_advises_no_delete() {
        let result = act();
        assert!(
            !result.success && !result.stderr.contains("delete-asset"),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_publishing_then_it_says_to_release_a_new_version() {
        let result = act();
        assert!(
            result.stderr.contains("release a new version"),
            "{}",
            result.stderr
        );
    }
}

mod given_the_published_release {
    use super::*;

    #[test]
    fn when_publishing_then_it_uploads_the_three_windows_files() {
        let sandbox = released("published");
        let result = publish(&sandbox, "v0.3.0");
        assert!(result.success, "{}", result.stderr);
        let mut names: Vec<String> = uploads(&sandbox)
            .iter()
            .flat_map(|call| uploaded_names(call))
            .collect();
        names.sort_unstable();
        assert_eq!(names, [SUMS, INSTALLER, SIGNATURE]);
    }

    #[test]
    fn when_it_already_holds_every_file_with_these_bytes_then_it_succeeds_uploading_nothing() {
        let sandbox = released("published");
        holding_all(&sandbox);
        let result = publish(&sandbox, "v0.3.0");
        assert!(result.success && !uploaded(&sandbox), "{}", result.stderr);
    }

    mod when_it_holds_windows_sums_with_other_bytes {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = released("published");
            holding(&sandbox, SUMS, "sums of another build\n");
            let result = publish(&sandbox, "v0.3.0");
            (sandbox, result)
        }

        #[test]
        fn then_it_refuses_naming_a_new_version() {
            let (_, result) = act();
            assert!(
                !result.success && result.stderr.contains("new version"),
                "{}",
                result.stderr
            );
        }

        #[test]
        fn then_it_uploads_nothing() {
            let (sandbox, _) = act();
            assert!(!uploaded(&sandbox), "{}", sandbox.calls());
        }
    }
}
