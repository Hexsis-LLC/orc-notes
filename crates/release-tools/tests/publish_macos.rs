//! scripts/release/publish-macos.sh attaches the Mac's archive, its update
//! signature, latest.json, and SHA256SUMS to the tag's draft release
//! (release-homebrew FR-007). The rules it shares with publish-linux.sh, in
//! scripts/release/attach-files.sh, are tested in publish_linux.rs; these
//! tests cover what's the Mac's own. A stand-in `gh` answers; nothing reaches
//! GitHub.
//!
//! Not on Windows: the release workflow runs the script on Ubuntu, and a person
//! on a Mac or on Linux.
#![cfg(not(windows))]

mod support;

use support::{Run, Sandbox, run, script};

const COMMIT: &str = "1111111111111111111111111111111111111111";
const ARCHIVE: &str = "Orc.Notes_0.3.0_universal.app.tar.gz";
const ARCHIVE_SHA256: &str = "0eb3e36bfb24dcd9bb1d1bece1531216b59539a8fde17ee80224af0653c92aa3";
const MANIFEST_SHA256: &str = "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a";
const SIGNATURE_SHA256: &str = "1a2fc26dc7ea5a2a4748b7cb2b1ef193d96ab2c99f93092f69e63075b28d1278";

/// A signed Mac build in `out/`, and the tag's empty draft.
fn built(dry_run: bool) -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.answer(&format!("out/{ARCHIVE}"), "archive");
    sandbox.answer(&format!("out/{ARCHIVE}.sig"), "signature");
    sandbox.answer("out/latest.json", "{}");
    sandbox.answer(
        "out/SHA256SUMS",
        &format!("{ARCHIVE_SHA256}  {ARCHIVE}\n{SIGNATURE_SHA256}  {ARCHIVE}.sig\n{MANIFEST_SHA256}  latest.json\n"),
    );
    sandbox.answer("out/orc-notes.rb", "cask");
    sandbox.answer(
        "out/build-info",
        &format!(
            "platform=macos-universal\nversion=0.3.0\ncommit={COMMIT}\nclean=true\ndry_run={dry_run}\n"
        ),
    );
    sandbox.answer("repos/Hexsis-LLC__orc-notes", "PUBLIC\n");
    sandbox.answer("tag-commit", &format!("{COMMIT}\n"));
    sandbox.answer("release-state", "draft");
    sandbox.answer("release-assets", "");
    sandbox
}

fn attach(sandbox: &Sandbox) -> Run {
    let out = sandbox.path().join("out");
    run(sandbox.command(
        &script("publish-macos.sh"),
        &[out.to_str().unwrap(), "v0.3.0"],
    ))
}

fn attached(sandbox: &Sandbox) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_to_string(sandbox.path().join("release-assets"))
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    names.sort_unstable();
    names
}

mod given_a_signed_build_and_the_tags_draft {
    use super::*;

    mod when_attaching {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = built(false);
            let result = attach(&sandbox);
            (sandbox, result)
        }

        // Pinned: exactly these four, so the cask and the build record, which
        // people don't download, never reach the release.
        #[test]
        fn then_the_draft_holds_exactly_the_macs_four_files() {
            let (sandbox, result) = act();
            assert!(result.success, "{}", result.stderr);
            assert_eq!(
                attached(&sandbox),
                [
                    ARCHIVE,
                    &format!("{ARCHIVE}.sig"),
                    "SHA256SUMS",
                    "latest.json"
                ]
            );
        }

        #[test]
        fn then_it_publishes_nothing() {
            let (sandbox, _) = act();
            assert!(!sandbox.calls().contains("gh release edit"));
        }
    }

    #[test]
    fn when_attaching_again_then_it_succeeds_uploading_nothing() {
        let sandbox = built(false);
        attach(&sandbox);
        let result = attach(&sandbox);
        assert!(result.success, "{}", result.stderr);
        assert_eq!(sandbox.calls().matches("gh release upload").count(), 1);
    }
}

#[test]
fn given_a_dry_runs_build_when_attaching_then_it_refuses_uploading_nothing() {
    let sandbox = built(true);
    let result = attach(&sandbox);
    assert!(
        !result.success
            && result.stderr.contains("dry run")
            && !sandbox.calls().contains("gh release upload"),
        "{}",
        result.stderr
    );
}

#[test]
fn given_an_unsigned_build_when_attaching_then_it_refuses_naming_sign_updates() {
    let sandbox = built(false);
    std::fs::remove_file(sandbox.path().join(format!("out/{ARCHIVE}.sig"))).unwrap();
    let result = attach(&sandbox);
    assert!(
        !result.success
            && result.stderr.contains("scripts/release/sign-updates.sh")
            && !sandbox.calls().contains("gh release upload"),
        "{}",
        result.stderr
    );
}
