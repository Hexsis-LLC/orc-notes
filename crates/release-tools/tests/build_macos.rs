//! scripts/release/build-macos.sh, run in a temporary Git repository with
//! stand-ins for `cargo`, `rustup`, `pnpm`, `lipo`, and `codesign`, so no
//! test builds anything: a release refuses a changed tree or a missing
//! public key before it builds (release-homebrew FR-005).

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
