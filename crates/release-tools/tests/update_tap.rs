//! scripts/release/update-tap.sh shows, or with --push commits and pushes,
//! the rendered cask to the tap, with the owner's own `gh` login or, in the
//! release workflow, with the tap's deploy key. It refuses with the command
//! that fixes a missing tap or a logged-out `gh`, unless the cask names the
//! published release's archive (release-homebrew FR-008), or when the tap
//! holds a newer version. A stand-in `gh` and a stand-in `ssh` answer, and a
//! local bare repository stands in for the tap.
//!
//! Not on Windows, where Git Bash finds a stand-in only through how it happens
//! to read a `PATH` joined with `:`. Were `ssh` missed, the real one would
//! read the person's SSH folder and reach GitHub.
#![cfg(not(windows))]

mod support;

use std::path::PathBuf;
use support::{Run, Sandbox, finds_stand_ins, git, make_tap, run, script};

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
    make_tap(&sandbox);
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
    finds_stand_ins(&command, &["gh", "ssh"]);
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
        finds_stand_ins(&command, &["gh", "ssh"]);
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

// An older release never takes a newer one's place, such as when an old run is
// approved late. Compared as text, 0.9.0 would be the newer one.
mod given_a_tap_that_holds_a_newer_version {
    use super::*;

    fn act() -> (Sandbox, Run) {
        let sandbox = with_tap();
        release(&sandbox, "0.12.0");
        let newer = update(&sandbox, &["--push"]);
        assert!(newer.success, "{}", newer.stderr);
        release(&sandbox, "0.9.0");
        let result = update(&sandbox, &["--push"]);
        (sandbox, result)
    }

    #[test]
    fn when_pushing_then_it_refuses_naming_the_newer_version_and_what_to_do() {
        let (_, result) = act();
        assert!(
            !result.success
                && result.stderr.contains("already holds orc-notes 0.12.0")
                && result
                    .stderr
                    .contains("`scripts/release/update-tap.sh v0.12.0 --push`"),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_pushing_then_the_tap_keeps_the_newer_cask() {
        let (sandbox, _) = act();
        let held = git(&tap(&sandbox), &["show", "main:Casks/orc-notes.rb"]);
        assert!(held.contains("version \"0.12.0\""), "{held}");
    }
}

#[test]
fn given_a_tap_that_holds_an_older_version_when_pushing_then_the_tap_holds_the_newer_one() {
    let sandbox = with_tap();
    for version in ["0.9.0", "0.12.0"] {
        release(&sandbox, version);
        let result = update(&sandbox, &["--push"]);
        assert!(result.success, "{}", result.stderr);
    }
    let held = git(&tap(&sandbox), &["show", "main:Casks/orc-notes.rb"]);
    assert!(held.contains("version \"0.12.0\""), "{held}");
}

// The release workflow passes its environment's secret this way.
mod given_the_taps_deploy_key {
    use super::*;

    const KEY: &str =
        "-----BEGIN OPENSSH PRIVATE KEY-----\nTHE-TAPS-KEY\n-----END OPENSSH PRIVATE KEY-----";

    /// Runs the script with the key and with no remote named, so it uses its
    /// own. The stand-in `ssh` serves the tap.
    fn with_key(sandbox: &Sandbox, args: &[&str], key: &str) -> Run {
        let mut command = sandbox.command(&script("update-tap.sh"), args);
        command
            .env("HOMEBREW_TAP_DEPLOY_KEY", key)
            .env(
                "RELEASE_TOOLS",
                concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/support/release-run-stand-ins/release-tools"
                ),
            )
            .env("BUILT_RELEASE_TOOLS", env!("CARGO_BIN_EXE_release-tools"));
        finds_stand_ins(&command, &["gh", "ssh"]);
        run(command)
    }

    /// What the stand-in `ssh` kept under `name`.
    fn seen(sandbox: &Sandbox, name: &str) -> String {
        std::fs::read_to_string(sandbox.path().join(name)).unwrap()
    }

    mod when_pushing {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = with_tap();
            let cask = sandbox.path().join("orc-notes.rb");
            let result = with_key(&sandbox, &[cask.to_str().unwrap(), "--push"], KEY);
            assert!(result.success, "{}", result.stderr);
            (sandbox, result)
        }

        #[test]
        fn then_the_tap_holds_the_cask() {
            let (sandbox, _) = act();
            let held = git(&tap(&sandbox), &["show", "main:Casks/orc-notes.rb"]);
            assert_eq!(held, CASK);
        }

        #[test]
        fn then_github_actions_bot_is_the_author_and_the_committer() {
            let (sandbox, _) = act();
            let people = git(
                &tap(&sandbox),
                &["log", "-1", "--format=%an <%ae>%n%cn <%ce>", "main"],
            );
            let bot = "github-actions[bot] <41898282+github-actions[bot]@users.noreply.github.com>";
            assert_eq!(people, format!("{bot}\n{bot}\n"));
        }

        #[test]
        fn then_ssh_gets_the_key_whole_in_a_file_only_its_user_can_read() {
            let (sandbox, _) = act();
            assert_eq!(seen(&sandbox, "ssh-key"), format!("{KEY}\n"));
            assert_eq!(seen(&sandbox, "ssh-key-mode"), "-rw-------\n");
        }

        #[test]
        fn then_the_keys_file_is_gone_at_the_end() {
            let (sandbox, _) = act();
            let path = PathBuf::from(seen(&sandbox, "ssh-key-path"));
            assert!(path.is_absolute() && !path.exists(), "{}", path.display());
        }

        #[test]
        fn then_the_key_is_in_no_output_command_line_environment_or_configuration() {
            // From the tag, as the workflow does, so release-tools runs too.
            let sandbox = with_tap();
            let version = release_tools::WORKSPACE_VERSION;
            sandbox.answer(
                "release-sums",
                &format!(
                    "{}  Orc.Notes_{version}_universal.app.tar.gz\n",
                    "a".repeat(64)
                ),
            );
            let result = with_key(&sandbox, &[&format!("v{version}"), "--push"], KEY);
            assert!(result.success, "{}", result.stderr);
            for (place, text) in [
                ("the output", format!("{}{}", result.stdout, result.stderr)),
                ("a command line", sandbox.calls()),
                ("ssh's environment", seen(&sandbox, "ssh-environment")),
                ("gh's environment", seen(&sandbox, "gh-environment")),
                (
                    "release-tools' environment",
                    seen(&sandbox, "release-tools-environment"),
                ),
                (
                    "the clone's configuration",
                    seen(&sandbox, "ssh-git-config"),
                ),
            ] {
                assert!(!text.contains("THE-TAPS-KEY"), "{place} holds the key");
            }
        }

        #[test]
        fn then_ssh_uses_nothing_of_the_persons() {
            let (sandbox, _) = act();
            let calls = sandbox.calls();
            for line in calls.lines().filter(|line| line.starts_with("ssh ")) {
                for option in [
                    "-F /dev/null",
                    "IdentitiesOnly=yes",
                    "IdentityAgent=none",
                    "GlobalKnownHostsFile=/dev/null",
                ] {
                    assert!(line.contains(option), "{option} is missing: {line}");
                }
            }
        }

        // The key is GitHub's own, from its page of SSH key fingerprints.
        #[test]
        fn then_ssh_accepts_only_githubs_pinned_host_key() {
            let (sandbox, _) = act();
            assert_eq!(
                seen(&sandbox, "ssh-known-hosts"),
                "github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl\n"
            );
            assert!(
                sandbox.calls().contains("StrictHostKeyChecking=yes"),
                "{}",
                sandbox.calls()
            );
        }

        #[test]
        fn then_git_never_asks_gh_for_a_login_to_the_tap() {
            let (sandbox, _) = act();
            assert!(!sandbox.calls().contains("gh auth git-credential"));
        }
    }

    // GitHub gives a secret that isn't there as an empty value.
    #[test]
    fn when_it_is_empty_then_it_refuses_naming_the_secret_and_reaches_nothing() {
        let sandbox = with_tap();
        let result = with_key(&sandbox, &["--can-push"], "");
        assert!(
            !result.success
                && result
                    .stderr
                    .contains("HOMEBREW_TAP_DEPLOY_KEY is empty; add it to the `release`"),
            "{}",
            result.stderr
        );
        assert_eq!(sandbox.calls(), "");
    }

    #[test]
    fn when_github_offers_another_host_key_then_it_refuses_naming_the_host_key() {
        let sandbox = with_tap();
        sandbox.answer("ssh-refuses", "");
        let result = with_key(&sandbox, &["--can-push"], KEY);
        assert!(
            !result.success && result.stderr.contains("GitHub's host key"),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_checking_that_it_can_push_then_it_passes_leaving_the_tap_as_it_was() {
        let sandbox = with_tap();
        let result = with_key(&sandbox, &["--can-push"], KEY);
        assert!(result.success, "{}", result.stderr);
        assert_eq!(tap_log(&sandbox).lines().count(), 1);
    }

    #[test]
    fn when_it_can_only_read_then_checking_that_it_can_push_refuses_naming_write_access() {
        let sandbox = with_tap();
        sandbox.answer("ssh-read-only", "");
        let result = with_key(&sandbox, &["--can-push"], KEY);
        assert!(
            !result.success && result.stderr.contains("has write access"),
            "{}",
            result.stderr
        );
    }
}

// From the terminal, nothing changed when the key came.
mod given_no_deploy_key {
    use super::*;

    fn act() -> Sandbox {
        let sandbox = with_tap();
        let result = update(&sandbox, &["--push"]);
        assert!(result.success, "{}", result.stderr);
        sandbox
    }

    #[test]
    fn when_pushing_then_the_commit_is_the_persons_own() {
        let author = git(&tap(&act()), &["log", "-1", "--format=%an", "main"]);
        assert_eq!(author, "Release Tester\n");
    }

    #[test]
    fn when_pushing_then_it_uses_no_ssh() {
        let calls = act().calls();
        assert!(
            !calls.lines().any(|line| line.starts_with("ssh ")),
            "{calls}"
        );
    }
}

// The release workflow's dry run has a cask that no release has.
mod given_a_cask_of_no_release {
    use super::*;

    fn act() -> (Sandbox, Run) {
        let sandbox = with_tap();
        std::fs::remove_file(sandbox.path().join("release-state")).unwrap();
        let result = update(&sandbox, &["--check"]);
        (sandbox, result)
    }

    #[test]
    fn when_checking_then_it_shows_what_would_change() {
        let (_, result) = act();
        assert!(
            result.success && result.stdout.contains("+  version \"0.3.0\""),
            "{}{}",
            result.stdout,
            result.stderr
        );
    }

    #[test]
    fn when_checking_then_the_tap_is_unchanged() {
        let (sandbox, _) = act();
        assert_eq!(tap_log(&sandbox).lines().count(), 1);
    }
}

/// Makes the published release and the rendered cask those of `version`.
fn release(sandbox: &Sandbox, version: &str) {
    sandbox.answer("orc-notes.rb", &CASK.replace("0.3.0", version));
    sandbox.answer(
        "release-sums",
        &format!("abc  Orc.Notes_{version}_universal.app.tar.gz\n"),
    );
}
