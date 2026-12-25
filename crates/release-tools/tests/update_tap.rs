//! scripts/release/update-tap.sh shows, or with --push commits and pushes,
//! the rendered cask to the tap with the owner's own `gh` login, and refuses
//! with the command that fixes a missing tap or a logged-out `gh`, or
//! unless the cask names the published release's archive (release-homebrew
//! FR-008). A stand-in `gh` answers, and a local bare
//! repository stands in for the tap.

mod support;

use std::path::PathBuf;
use support::{Run, Sandbox, git, run, script};

const CASK: &str = "cask \"orc-notes\" do\n  version \"0.3.0\"\n  sha256 \"abc\"\nend\n";

/// A sandbox with a rendered cask, `gh` logged in, release v0.3.0 published
/// with the cask's archive in its `SHA256SUMS`, and the tap on GitHub, stood
/// in for by a bare repository holding a README.
fn with_tap() -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.answer("orc-notes.rb", CASK);
    sandbox.answer("repos/Hexsis-LLC__homebrew-tap", "PUBLIC\n");
    sandbox.answer("release-state", "published");
    sandbox.answer(
        "release-sums",
        "abc  Orc.Notes_0.3.0_universal.app.tar.gz\ndef  Orc.Notes_0.3.0_universal.app.tar.gz.sig\n",
    );
    let seed = sandbox.path().join("seed");
    std::fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    std::fs::write(seed.join("README.md"), "# Hexsis tap\n").unwrap();
    git(&seed, &["add", "README.md"]);
    git(&seed, &["commit", "-q", "-m", "Add a README"]);
    git(
        sandbox.path(),
        &["clone", "-q", "--bare", "seed", "tap.git"],
    );
    sandbox
}

fn tap(sandbox: &Sandbox) -> PathBuf {
    sandbox.path().join("tap.git")
}

fn update(sandbox: &Sandbox, args: &[&str]) -> Run {
    let cask = sandbox.path().join("orc-notes.rb");
    let mut all = vec![cask.to_str().unwrap()];
    all.extend_from_slice(args);
    let mut command = sandbox.command(&script("update-tap.sh"), &all);
    command.env("TAP_REMOTE", tap(sandbox));
    run(command)
}

fn tap_log(sandbox: &Sandbox) -> String {
    git(&tap(sandbox), &["log", "--format=%s", "main"])
}

#[test]
fn given_no_tap_when_pushing_then_it_refuses_naming_gh_repo_create() {
    let sandbox = with_tap();
    std::fs::remove_file(sandbox.path().join("repos/Hexsis-LLC__homebrew-tap")).unwrap();
    let result = update(&sandbox, &["--push"]);
    assert!(
        !result.success
            && result
                .stderr
                .contains("`gh repo create Hexsis-LLC/homebrew-tap --public"),
        "{}",
        result.stderr
    );
}

#[test]
fn given_gh_logged_out_when_pushing_then_it_refuses_naming_gh_auth_login() {
    let sandbox = with_tap();
    sandbox.answer("logged-out", "");
    let result = update(&sandbox, &["--push"]);
    assert!(
        !result.success && result.stderr.contains("`gh auth login`"),
        "{}",
        result.stderr
    );
}

#[test]
fn given_a_cask_with_a_placeholder_when_pushing_then_it_refuses() {
    let sandbox = with_tap();
    sandbox.answer("orc-notes.rb", &CASK.replace("abc", "{{sha256}}"));
    let result = update(&sandbox, &["--push"]);
    assert!(
        !result.success && result.stderr.contains("placeholder"),
        "{}",
        result.stderr
    );
}

mod given_the_tap {
    use super::*;

    #[test]
    fn when_showing_then_the_tap_is_unchanged() {
        let sandbox = with_tap();
        let result = update(&sandbox, &[]);
        assert!(result.success, "{}", result.stderr);
        assert_eq!(tap_log(&sandbox).lines().count(), 1);
    }

    mod when_pushing {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = with_tap();
            let result = update(&sandbox, &["--push"]);
            (sandbox, result)
        }

        #[test]
        fn then_the_tap_holds_the_cask() {
            let (sandbox, result) = act();
            assert!(result.success, "{}", result.stderr);
            let held = git(&tap(&sandbox), &["show", "main:Casks/orc-notes.rb"]);
            assert_eq!(held, CASK);
        }

        #[test]
        fn then_the_commit_names_the_cask_and_its_version() {
            let (sandbox, _) = act();
            assert_eq!(tap_log(&sandbox).lines().next(), Some("orc-notes 0.3.0"));
        }

        #[test]
        fn then_it_signs_in_through_gh() {
            let (sandbox, _) = act();
            assert!(
                sandbox.calls().contains("gh auth status"),
                "{}",
                sandbox.calls()
            );
        }
    }

    #[test]
    fn when_pushing_the_cask_it_already_holds_then_it_succeeds_adding_no_commit() {
        let sandbox = with_tap();
        update(&sandbox, &["--push"]);
        let result = update(&sandbox, &["--push"]);
        assert!(result.success, "{}", result.stderr);
        assert_eq!(tap_log(&sandbox).lines().count(), 2);
    }
}

mod given_the_release_not_yet_published {
    use super::*;

    #[test]
    fn when_pushing_without_the_release_then_it_refuses_naming_the_publish() {
        let sandbox = with_tap();
        std::fs::remove_file(sandbox.path().join("release-state")).unwrap();
        let result = update(&sandbox, &["--push"]);
        assert!(
            !result.success && result.stderr.contains("publish-release.sh"),
            "{}",
            result.stderr
        );
        assert_eq!(tap_log(&sandbox).lines().count(), 1);
    }

    #[test]
    fn when_pushing_while_the_release_is_a_draft_then_it_refuses_naming_publish() {
        let sandbox = with_tap();
        sandbox.answer("release-state", "draft");
        let result = update(&sandbox, &["--push"]);
        assert!(
            !result.success && result.stderr.contains("--publish"),
            "{}",
            result.stderr
        );
        assert_eq!(tap_log(&sandbox).lines().count(), 1);
    }
}

#[test]
fn given_a_cask_whose_digest_the_release_doesnt_list_when_pushing_then_it_refuses() {
    let sandbox = with_tap();
    sandbox.answer("orc-notes.rb", &CASK.replace("\"abc\"", "\"fff\""));
    let result = update(&sandbox, &["--push"]);
    assert!(
        !result.success && result.stderr.contains("SHA256SUMS"),
        "{}",
        result.stderr
    );
    assert_eq!(tap_log(&sandbox).lines().count(), 1);
}

#[test]
fn given_a_cask_for_another_token_when_pushing_then_it_refuses_naming_orc_notes() {
    let sandbox = with_tap();
    sandbox.answer(
        "orc-notes.rb",
        &CASK.replace("cask \"orc-notes\"", "cask \"other\""),
    );
    let result = update(&sandbox, &["--push"]);
    assert!(
        !result.success && result.stderr.contains("orc-notes"),
        "{}",
        result.stderr
    );
    assert_eq!(tap_log(&sandbox).lines().count(), 1);
}

// Only the archive's own line counts: a digest that matches the signature's
// line names no archive anyone can install (review round 2).
#[test]
fn given_a_cask_whose_digest_is_the_signatures_when_pushing_then_it_refuses() {
    let sandbox = with_tap();
    sandbox.answer("orc-notes.rb", &CASK.replace("\"abc\"", "\"def\""));
    let result = update(&sandbox, &["--push"]);
    assert!(!result.success, "{}", result.stdout);
    assert_eq!(tap_log(&sandbox).lines().count(), 1);
}

// After a rebuild, the advice renders the cask from what was published.
#[test]
fn given_a_cask_from_a_rebuild_when_pushing_then_the_advice_renders_it_from_the_published_digest() {
    let sandbox = with_tap();
    sandbox.answer("orc-notes.rb", &CASK.replace("\"abc\"", "\"fff\""));
    let result = update(&sandbox, &["--push"]);
    assert!(
        result.stderr.contains(
            "release-tools -- cask --template packaging/homebrew/orc-notes.rb.in --sha256 abc"
        ),
        "{}",
        result.stderr
    );
}

// From the tag alone, with no build folder: the cask is rendered from the
// published release's checksum file. The checkout is this repository's, at
// the workspace's version.
mod given_the_published_release_and_no_build_folder {
    use super::*;
    use release_tools::WORKSPACE_VERSION;

    const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn update_from(tag: &str) -> (Sandbox, Run) {
        let sandbox = with_tap();
        sandbox.answer(
            "release-sums",
            &format!("{DIGEST}  Orc.Notes_{WORKSPACE_VERSION}_universal.app.tar.gz\n"),
        );
        let mut command = sandbox.command(&script("update-tap.sh"), &[tag, "--push"]);
        command
            .env("TAP_REMOTE", tap(&sandbox))
            .env("RELEASE_TOOLS", env!("CARGO_BIN_EXE_release-tools"));
        let result = run(command);
        (sandbox, result)
    }

    #[test]
    fn when_pushing_its_tag_then_the_tap_holds_its_version_and_published_digest() {
        let (sandbox, result) = update_from(&format!("v{WORKSPACE_VERSION}"));
        assert!(result.success, "{}", result.stderr);
        let held = git(&tap(&sandbox), &["show", "main:Casks/orc-notes.rb"]);
        assert!(
            held.contains(&format!("version \"{WORKSPACE_VERSION}\""))
                && held.contains(&format!("sha256 \"{DIGEST}\"")),
            "{held}"
        );
    }

    #[test]
    fn when_pushing_another_versions_tag_then_it_refuses_naming_the_checkout() {
        let (sandbox, result) = update_from("v0.0.1");
        assert!(
            !result.success && result.stderr.contains("check out v0.0.1"),
            "{}",
            result.stderr
        );
        assert_eq!(tap_log(&sandbox).lines().count(), 1);
    }
}
