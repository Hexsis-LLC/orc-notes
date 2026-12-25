//! scripts/release/build-macos.sh, run in a temporary Git repository with
//! stand-ins for `cargo`, `rustup`, `pnpm`, `lipo`, and `codesign`, so no
//! test builds anything: only a real release carries the release mark that
//! lets the app move data from before the rename, the updater's key is never
//! in the build's reach, and a release refuses a changed tree or a missing
//! or different public key before it builds (release-homebrew FR-005,
//! FR-009).

mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use support::{Run, Sandbox, git, run, script};

const STAND_INS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/build-stand-ins");

/// A repository holding the build script and the few files it reads,
/// committed.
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

    #[test]
    fn then_it_signs_no_update() {
        let (sandbox, _) = act();
        assert!(seen(&sandbox, "tauri-sign").is_empty());
    }

    #[test]
    fn then_it_writes_the_archive_and_the_cask() {
        let (sandbox, _) = act();
        let out = sandbox.path().join("repo/target/release-bundle");
        assert!(
            out.join("Orc.Notes_0.3.0_universal.app.tar.gz").is_file()
                && out.join("orc-notes.rb").is_file()
        );
    }
}

// The app's build runs its dependencies' code, so it refuses to start with
// the updater's key in its environment, whichever variable holds it.
#[test]
fn given_the_updaters_key_in_the_shell_when_building_then_it_refuses_before_building_showing_no_key()
 {
    for name in [
        "TAURI_SIGNING_PRIVATE_KEY",
        "TAURI_SIGNING_PRIVATE_KEY_PASSWORD",
        "ORCNOTES_UPDATER_KEY",
        "ORCNOTES_UPDATER_KEY_PASSWORD",
    ] {
        let (sandbox, repo) = repository();
        let result = build(&sandbox, &repo, &[(name, "A-SECRET")]);
        assert!(
            !result.success && result.stderr.contains(&format!("`unset {name}`")),
            "{}",
            result.stderr
        );
        assert!(!result.stderr.contains("A-SECRET") && !result.stdout.contains("A-SECRET"));
        assert!(seen(&sandbox, "tauri-build").is_empty());
    }
}

#[test]
fn given_another_public_key_when_building_a_release_then_it_refuses_naming_the_committed_one() {
    let (sandbox, repo) = repository();
    sandbox.answer("other.pub", "another public key");
    let other = sandbox.path().join("other.pub");
    let result = build(
        &sandbox,
        &repo,
        &[("RELEASE_PUBLIC_KEY_FILE", other.to_str().unwrap())],
    );
    assert!(
        !result.success && result.stderr.contains("packaging/updater/update-key.pub"),
        "{}",
        result.stderr
    );
    assert!(seen(&sandbox, "tauri-build").is_empty());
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
