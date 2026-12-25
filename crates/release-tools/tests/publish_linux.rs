//! scripts/release/publish-linux.sh attaches the Linux tarball, the .deb,
//! the .rpm, and their SHA256SUMS-linux-x86_64 to the release made for the
//! tag, draft or published, only for a clean, real Linux build
//! of the tag's commit, into a public repository. It never creates a
//! release, never replaces or deletes a file, and checks each upload byte
//! for byte (release-arch-linux FR-014, NFR-005, AC-011; release-deb-rpm
//! FR-009, AC-008). A stand-in `gh` answers; nothing reaches GitHub.
//!
//! Not on Windows: the release workflow runs the script on Ubuntu, and a person
//! on a Mac or on Linux.
#![cfg(not(windows))]

mod support;

use support::{Run, Sandbox, run, script};

const COMMIT: &str = "1111111111111111111111111111111111111111";
const TARBALL: &str = "Orc.Notes_0.3.0_linux_x86_64.tar.gz";
const DEB: &str = "orc-notes_amd64.deb";
const RPM: &str = "orc-notes.x86_64.rpm";
const SUMS: &str = "SHA256SUMS-linux-x86_64";
const MAC_FILES: &str = "Orc.Notes_0.3.0_universal.app.tar.gz\nOrc.Notes_0.3.0_universal.app.tar.gz.sig\nlatest.json\nSHA256SUMS\n";
/// The tarball's bytes in these tests, and their SHA-256 digest.
const TARBALL_BYTES: &str = "linux archive";
const TARBALL_SHA256: &str = "17654c6329451477f47d7282ae377c716cb7dff6641a53819dbaa1a7fa19470e";
const DEB_BYTES: &str = "linux deb";
const DEB_SHA256: &str = "e43c52536b13354d8a81a05424ec3368752b36062efb8a47a033ba363e0f04a2";
const RPM_BYTES: &str = "linux rpm";
const RPM_SHA256: &str = "55d39874ff70810ca0b704d9ba5d415420ed169529057edf0fb651fe76d131e1";

/// The four Linux files, in the order the script uploads them.
const LINUX_FILES: [&str; 4] = [TARBALL, DEB, RPM, SUMS];

fn sums_text() -> String {
    format!("{TARBALL_SHA256}  {TARBALL}\n{DEB_SHA256}  {DEB}\n{RPM_SHA256}  {RPM}\n")
}

/// Puts all four Linux files on the release, with this build's bytes.
fn holding_all(sandbox: &Sandbox) {
    holding(sandbox, TARBALL, TARBALL_BYTES);
    holding(sandbox, DEB, DEB_BYTES);
    holding(sandbox, RPM, RPM_BYTES);
    holding(sandbox, SUMS, &sums_text());
}

/// The four Linux files, sorted as the tests sort the uploaded names.
fn sorted_linux_files() -> Vec<&'static str> {
    let mut files = LINUX_FILES.to_vec();
    files.sort_unstable();
    files
}

/// A sandbox with a Linux build in `out/`, a public repository, the tag on
/// GitHub at the built commit, and no release yet.
fn built(record: &str) -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.answer(&format!("out/{TARBALL}"), TARBALL_BYTES);
    sandbox.answer(&format!("out/{DEB}"), DEB_BYTES);
    sandbox.answer(&format!("out/{RPM}"), RPM_BYTES);
    sandbox.answer(&format!("out/{SUMS}"), &sums_text());
    sandbox.answer("out/build-info", record);
    sandbox.answer("repos/Hexsis-LLC__orc-notes", "PUBLIC\n");
    sandbox.answer("tag-commit", &format!("{COMMIT}\n"));
    sandbox
}

fn real_build() -> Sandbox {
    built(&format!(
        "platform=linux-x86_64\nversion=0.3.0\ncommit={COMMIT}\nclean=true\ndry_run=false\n"
    ))
}

/// A real build, and the Mac flow's release for the tag, in `state` (draft
/// or published), holding the Mac's files.
fn released(state: &str) -> Sandbox {
    let sandbox = real_build();
    sandbox.answer("release-state", state);
    sandbox.answer("release-assets", MAC_FILES);
    sandbox
}

/// Puts a Linux file on the release, with `bytes`.
fn holding(sandbox: &Sandbox, name: &str, bytes: &str) {
    let assets = std::fs::read_to_string(sandbox.path().join("release-assets")).unwrap();
    sandbox.answer("release-assets", &format!("{assets}{name}\n"));
    sandbox.answer(&format!("release-files/{name}"), bytes);
}

fn publish(sandbox: &Sandbox, tag: &str) -> Run {
    let out = sandbox.path().join("out");
    run(sandbox.command(&script("publish-linux.sh"), &[out.to_str().unwrap(), tag]))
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
            "platform=linux-x86_64\nversion=0.3.0\ncommit={COMMIT}\nclean=true\ndry_run=true\n"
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
            "platform=linux-x86_64\nversion=0.3.0\ncommit={COMMIT}\nclean=false\ndry_run=false\n"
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
            !result.success && result.stderr.contains("`scripts/release/build-linux.sh`"),
            "{}",
            result.stderr
        );
    }
}

mod given_the_macs_build {
    use super::*;

    #[test]
    fn when_publishing_then_it_refuses_naming_the_linux_build_script() {
        let sandbox = built(&format!(
            "version=0.3.0\ncommit={COMMIT}\nclean=true\ndry_run=false\n"
        ));
        sandbox.answer("release-state", "draft");
        let result = publish(&sandbox, "v0.3.0");
        assert!(
            !result.success && result.stderr.contains("`scripts/release/build-linux.sh`"),
            "{}",
            result.stderr
        );
    }
}

mod given_a_tarball_its_sums_dont_list {
    use super::*;

    #[test]
    fn when_publishing_then_it_refuses_naming_the_sums_before_uploading() {
        let sandbox = released("draft");
        sandbox.answer(&format!("out/{TARBALL}"), "another linux archive");
        let result = publish(&sandbox, "v0.3.0");
        assert!(
            !result.success && result.stderr.contains(SUMS) && !uploaded(&sandbox),
            "{}",
            result.stderr
        );
    }
}

mod given_an_rpm_its_sums_dont_list {
    use super::*;

    #[test]
    fn when_publishing_then_it_refuses_naming_the_sums_before_uploading() {
        let sandbox = released("draft");
        sandbox.answer(&format!("out/{RPM}"), "another rpm");
        let result = publish(&sandbox, "v0.3.0");
        assert!(
            !result.success
                && result
                    .stderr
                    .contains(&format!("doesn't give {RPM}'s digest"))
                && !uploaded(&sandbox),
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
        fn then_it_uploads_exactly_the_four_linux_files() {
            let (sandbox, result) = act();
            assert!(result.success, "{}", result.stderr);
            let mut names: Vec<String> = uploads(&sandbox)
                .iter()
                .flat_map(|call| uploaded_names(call))
                .collect();
            names.sort_unstable();
            assert_eq!(names, sorted_linux_files());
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
            for name in LINUX_FILES {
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
                    "`gh release delete-asset v0.3.0 {TARBALL} --repo Hexsis-LLC/orc-notes --yes`"
                )),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_it_already_holds_all_four_files_with_these_bytes_then_it_succeeds_uploading_nothing() {
        let sandbox = released("draft");
        holding_all(&sandbox);
        let result = publish(&sandbox, "v0.3.0");
        assert!(result.success && !uploaded(&sandbox), "{}", result.stderr);
    }

    #[test]
    fn when_it_already_holds_the_tarball_with_these_bytes_then_it_uploads_only_the_others() {
        let sandbox = released("draft");
        holding(&sandbox, TARBALL, TARBALL_BYTES);
        let result = publish(&sandbox, "v0.3.0");
        assert!(result.success, "{}", result.stderr);
        let names: Vec<String> = uploads(&sandbox)
            .iter()
            .flat_map(|call| uploaded_names(call))
            .collect();
        assert_eq!(names, vec![DEB, RPM, SUMS]);
    }

    mod when_it_holds_a_deb_with_other_bytes {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = released("draft");
            holding(&sandbox, DEB, "another deb");
            let result = publish(&sandbox, "v0.3.0");
            (sandbox, result)
        }

        #[test]
        fn then_it_refuses_naming_the_delete() {
            let (_, result) = act();
            assert!(
                !result.success
                    && result.stderr.contains(&format!(
                        "`gh release delete-asset v0.3.0 {DEB} --repo Hexsis-LLC/orc-notes --yes`"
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

    mod when_it_holds_a_tarball_with_other_bytes {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = released("draft");
            holding(&sandbox, TARBALL, "another linux archive");
            let result = publish(&sandbox, "v0.3.0");
            (sandbox, result)
        }

        #[test]
        fn then_it_refuses_naming_the_delete() {
            let (_, result) = act();
            assert!(
                !result.success
                    && result.stderr.contains(&format!(
                        "`gh release delete-asset v0.3.0 {TARBALL} --repo Hexsis-LLC/orc-notes --yes`"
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
mod given_a_release_whose_tarball_cant_be_downloaded {
    use super::*;

    fn act(state: &str) -> Run {
        let sandbox = released(state);
        holding(&sandbox, TARBALL, TARBALL_BYTES);
        std::fs::remove_file(sandbox.path().join(format!("release-files/{TARBALL}"))).unwrap();
        publish(&sandbox, "v0.3.0")
    }

    #[test]
    fn when_publishing_to_the_draft_then_it_refuses_naming_the_failed_download() {
        let result = act("draft");
        assert!(
            !result.success && result.stderr.contains(&format!("can't download {TARBALL}")),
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

// After an upload, both files are on the release, so a download back that
// fails mustn't say nothing changed (review #62).
#[test]
fn given_uploads_that_cant_be_downloaded_back_when_publishing_then_it_says_they_were_uploaded() {
    let sandbox = released("draft");
    sandbox.answer("upload-unreadable", "");
    let result = publish(&sandbox, "v0.3.0");
    assert!(
        !result.success
            && result.stderr.contains(&format!("uploaded {TARBALL}"))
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
    fn when_publishing_then_it_uploads_the_four_linux_files() {
        let sandbox = released("published");
        let result = publish(&sandbox, "v0.3.0");
        assert!(result.success, "{}", result.stderr);
        let mut names: Vec<String> = uploads(&sandbox)
            .iter()
            .flat_map(|call| uploaded_names(call))
            .collect();
        names.sort_unstable();
        assert_eq!(names, sorted_linux_files());
    }

    #[test]
    fn when_it_already_holds_all_four_files_with_these_bytes_then_it_succeeds_uploading_nothing() {
        let sandbox = released("published");
        holding_all(&sandbox);
        let result = publish(&sandbox, "v0.3.0");
        assert!(result.success && !uploaded(&sandbox), "{}", result.stderr);
    }

    mod when_it_holds_linux_sums_with_other_bytes {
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
