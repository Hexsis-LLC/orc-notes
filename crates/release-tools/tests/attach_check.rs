//! `--check`, which publish-linux.sh, publish-macos.sh, and
//! publish-windows.sh share through scripts/release/attach-files.sh. The
//! release workflow's dry run passes it, so a build that a release would
//! refuse to attach fails there, before an owner approves one. A stand-in
//! `gh` answers; nothing reaches GitHub.
//!
//! Not on Windows: the release workflow runs the script on Ubuntu, and a person
//! on a Mac or on Linux.
#![cfg(not(windows))]

mod support;

use std::path::Path;
use support::{Run, Sandbox, git, run, script};

const INSTALLER: &str = "orc-notes_x64-setup.exe";
const INSTALLER_SHA256: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const SIGNATURE_SHA256: &str = "1a2fc26dc7ea5a2a4748b7cb2b1ef193d96ab2c99f93092f69e63075b28d1278";
const SUMS: &str = "SHA256SUMS-windows-x86_64";

/// The commit of the checkout the scripts are in.
fn head() -> String {
    git(Path::new(support::ROOT), &["rev-parse", "HEAD"])
        .trim()
        .to_owned()
}

/// A dry run's Windows build of `commit`, and no tag or release on GitHub.
fn dry_run(commit: &str, clean: bool) -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.answer(&format!("out/{INSTALLER}"), "test");
    sandbox.answer(&format!("out/{INSTALLER}.sig"), "signature");
    sandbox.answer(
        &format!("out/{SUMS}"),
        &format!("{INSTALLER_SHA256}  {INSTALLER}\n{SIGNATURE_SHA256}  {INSTALLER}.sig\n"),
    );
    sandbox.answer(
        "out/build-info",
        &format!(
            "platform=windows-x86_64\nversion=0.3.0\ncommit={commit}\nclean={clean}\ndry_run=true\n"
        ),
    );
    sandbox.answer("repos/Hexsis-LLC__orc-notes", "PUBLIC\n");
    sandbox
}

fn check(sandbox: &Sandbox) -> Run {
    let out = sandbox.path().join("out");
    run(sandbox.command(
        &script("publish-windows.sh"),
        &[out.to_str().unwrap(), "v0.3.0", "--check"],
    ))
}

fn assert_refused(result: &Run, why: &str) {
    assert!(
        !result.success && result.stderr.contains(why),
        "{}{}",
        result.stdout,
        result.stderr
    );
}

mod given_a_dry_runs_build_of_this_commit {
    use super::*;

    #[test]
    fn when_checking_then_it_passes() {
        let result = check(&dry_run(&head(), true));
        assert!(result.success, "{}", result.stderr);
    }

    #[test]
    fn when_checking_then_it_neither_reads_nor_changes_a_release() {
        let sandbox = dry_run(&head(), true);
        check(&sandbox);
        assert!(
            !sandbox.calls().contains("gh release"),
            "{}",
            sandbox.calls()
        );
    }

    #[test]
    fn when_a_file_isnt_the_one_its_sums_give_then_it_refuses() {
        let sandbox = dry_run(&head(), true);
        sandbox.answer(&format!("out/{INSTALLER}"), "other bytes");
        assert_refused(
            &check(&sandbox),
            "doesn't give orc-notes_x64-setup.exe's digest",
        );
    }
}

// The Linux build in a container did this, and two green dry runs hid it.
#[test]
fn given_a_dry_runs_build_of_a_changed_tree_when_checking_then_it_refuses() {
    assert_refused(&check(&dry_run(&head(), false)), "uncommitted changes");
}

#[test]
fn given_a_dry_runs_build_of_another_commit_when_checking_then_it_refuses() {
    let other = "1111111111111111111111111111111111111111";
    assert_refused(&check(&dry_run(other, true)), other);
}
