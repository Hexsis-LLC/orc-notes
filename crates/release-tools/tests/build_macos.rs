//! scripts/release/build-macos.sh, run in a temporary Git repository with
//! stand-ins for `cargo`, `rustup`, `pnpm`, `lipo`, and `codesign`, so no
//! test builds anything: only a real release carries the release mark that
//! lets the app move data from before the rename, the signing key reaches
//! only the signing step, not
//! the app's build, and a release refuses a changed tree or a missing public
//! key before it builds (release-homebrew FR-005, FR-009).

mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use support::{Run, Sandbox, git, run, script};

const STAND_INS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/build-stand-ins");

/// A repository holding the build script and the few files it reads,
/// committed, and the owner's key files in the sandbox's home.
fn repository() -> (Sandbox, PathBuf) {
    let sandbox = Sandbox::new();
    let repo = sandbox.path().join("repo");
    let write = |path: &str, text: &str| {
        let path = repo.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "scripts/release/build-macos.sh",
        &std::fs::read_to_string(script("build-macos.sh")).unwrap(),
    );
    write(
        "apps/desktop/src-tauri/tauri.conf.json",
        r#"{"productName": "Orc Notes"}"#,
    );
    write("packaging/updater/update-key.pub", "THE-PUBLIC-KEY");
    write("packaging/homebrew/orc-notes.rb.in", "cask template\n");
    write(".gitignore", "target/\n");
    // asdf's shims, such as node's, read the tools' versions from here.
    write(
        ".tool-versions",
        &std::fs::read_to_string(std::path::Path::new(support::ROOT).join(".tool-versions"))
            .unwrap(),
    );
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "A release"]);
    sandbox.answer("home/.orcnotes-release/updater.key", "THE-PRIVATE-KEY");
    sandbox.answer(
        "home/.orcnotes-release/updater.key.password",
        "THE-PASSWORD",
    );
    (sandbox, repo)
}

fn build(sandbox: &Sandbox, repo: &Path, env: &[(&str, &str)]) -> Run {
    let mut command: Command = sandbox.command(&repo.join("scripts/release/build-macos.sh"), &[]);
    command.current_dir(repo).env(
        "PATH",
        format!("{STAND_INS}:{}", std::env::var("PATH").unwrap()),
    );
    for (name, value) in env {
        command.env(name, value);
    }
    run(command)
}

/// What the stand-in `pnpm` saw for one command, as `NAME=value` lines:
/// empty when the command never ran.
fn seen(sandbox: &Sandbox, step: &str) -> String {
    std::fs::read_to_string(sandbox.path().join(step)).unwrap_or_default()
}

// The script builds only on macOS: past its refusals it checks `uname`,
// and reads the bundle's Info.plist with `/usr/libexec/PlistBuddy`, which no
// stand-in on PATH replaces. So the tests of a whole build run on macOS;
// the refusals before the build run everywhere.
#[cfg(target_os = "macos")]
mod given_a_dry_run {
    use super::*;

    fn act() -> (Sandbox, Run) {
        let (sandbox, repo) = repository();
        let throwaway = sandbox.path().join("throwaway.pub");
        std::fs::write(&throwaway, "A-THROWAWAY-KEY").unwrap();
        let result = build(
            &sandbox,
            &repo,
            &[
                ("RELEASE_DRY_RUN", "1"),
                ("RELEASE_PUBLIC_KEY_FILE", throwaway.to_str().unwrap()),
            ],
        );
        (sandbox, result)
    }

    #[test]
    fn then_it_builds() {
        let (_, result) = act();
        assert!(result.success, "{}\n{}", result.stdout, result.stderr);
    }

    // An unmarked bundle can never move real data, even if it's opened.
    #[test]
    fn then_the_app_is_built_without_the_release_mark() {
        let (sandbox, _) = act();
        assert!(
            seen(&sandbox, "tauri-build").contains("ORCNOTES_RELEASE_BUILD=unset"),
            "{}",
            seen(&sandbox, "tauri-build")
        );
    }
}

// The script builds only on macOS: past its refusals it checks `uname`,
// and reads the bundle's Info.plist with `/usr/libexec/PlistBuddy`, which no
// stand-in on PATH replaces. So the tests of a whole build run on macOS;
// the refusals before the build run everywhere.
#[cfg(target_os = "macos")]
mod given_a_release_from_a_clean_tree {
    use super::*;

    fn act() -> (Sandbox, Run) {
        let (sandbox, repo) = repository();
        let result = build(&sandbox, &repo, &[]);
        (sandbox, result)
    }

    #[test]
    fn then_it_builds() {
        let (_, result) = act();
        assert!(result.success, "{}\n{}", result.stdout, result.stderr);
    }

    #[test]
    fn then_the_app_carries_the_release_mark() {
        let (sandbox, _) = act();
        assert!(seen(&sandbox, "tauri-build").contains("ORCNOTES_RELEASE_BUILD=1"));
    }

    // The app's build runs its front end's tools; only the signing step
    // needs the key.
    #[test]
    fn then_the_apps_build_never_sees_the_signing_key_or_password() {
        let (sandbox, _) = act();
        let build = seen(&sandbox, "tauri-build");
        assert!(
            build.contains("TAURI_SIGNING_PRIVATE_KEY=unset")
                && build.contains("TAURI_SIGNING_PRIVATE_KEY_PASSWORD=unset"),
            "{build}"
        );
    }

    #[test]
    fn then_the_signing_step_gets_the_password_from_its_file() {
        let (sandbox, _) = act();
        assert!(
            seen(&sandbox, "tauri-sign")
                .contains("TAURI_SIGNING_PRIVATE_KEY_PASSWORD=THE-PASSWORD"),
            "{}",
            seen(&sandbox, "tauri-sign")
        );
    }

    #[test]
    fn then_the_signature_is_bound_to_the_version() {
        let (sandbox, _) = act();
        assert!(seen(&sandbox, "tauri-sign").contains("--app-version 0.3.0"));
    }
}

#[test]
fn given_uncommitted_changes_when_building_a_release_then_it_refuses_before_building() {
    let (sandbox, repo) = repository();
    std::fs::write(repo.join("packaging/homebrew/orc-notes.rb.in"), "changed\n").unwrap();
    let result = build(&sandbox, &repo, &[]);
    assert!(
        !result.success && result.stderr.contains("uncommitted"),
        "{}",
        result.stderr
    );
    assert!(seen(&sandbox, "tauri-build").is_empty());
}

// Only RELEASE_DRY_RUN=1 asks for a dry run, and only an empty value for a
// release: any other value, such as "true", must not quietly give a marked
// build, since the mark lets an installed app move user data (review #61).
#[test]
fn given_release_dry_run_set_to_true_when_building_then_it_refuses_before_building() {
    let (sandbox, repo) = repository();
    let result = build(&sandbox, &repo, &[("RELEASE_DRY_RUN", "true")]);
    assert!(
        !result.success && result.stderr.contains("RELEASE_DRY_RUN is \"true\""),
        "{}",
        result.stderr
    );
    assert!(seen(&sandbox, "tauri-build").is_empty());
}

#[test]
fn given_no_committed_public_key_when_building_a_release_then_it_refuses_naming_it() {
    let (sandbox, repo) = repository();
    git(&repo, &["rm", "-q", "packaging/updater/update-key.pub"]);
    git(&repo, &["commit", "-q", "-m", "Lose the key"]);
    let result = build(&sandbox, &repo, &[]);
    assert!(
        !result.success && result.stderr.contains("packaging/updater/update-key.pub"),
        "{}",
        result.stderr
    );
    assert!(seen(&sandbox, "tauri-build").is_empty());
}

// The workspace-delete track's release gate comes first in the preflight,
// so it refuses on any platform, before the build checks the system. The
// stand-in `cargo` refuses when the sandbox holds `release-gate-refuses`;
// tests/release_gate.rs checks the real check.
mod given_a_tree_the_release_gate_refuses {
    use super::*;

    fn act() -> (Sandbox, PathBuf, Run) {
        let (sandbox, repo) = repository();
        sandbox.answer(
            "release-gate-refuses",
            "release-tools: the workspace-delete track's release gate holds\n",
        );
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
