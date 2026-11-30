//! scripts/release/build-macos.sh reads the updater's private key and its
//! password from the owner's files, never from a key left in the shell, and
//! refuses without printing either (release-homebrew FR-009, NFR-007). Each
//! test runs with a temporary HOME and a PATH without cargo, so a refusal
//! that didn't come would stop at the tools check instead of building.

mod support;

use support::{Run, Sandbox, run, script};

const KEY_TEXT: &str = "THE-PRIVATE-KEY-TEXT";
const PASSWORD_TEXT: &str = "THE-PASSWORD-TEXT";

fn build(sandbox: &Sandbox, env: &[(&str, &str)]) -> Run {
    let mut command = sandbox.command(&script("build-macos.sh"), &[]);
    command.env("PATH", "/usr/bin:/bin");
    for (name, value) in env {
        command.env(name, value);
    }
    run(command)
}

/// A sandbox whose HOME holds the key and its password where the owner keeps
/// them.
fn with_key() -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.answer("home/.orcnotes-release/updater.key", KEY_TEXT);
    sandbox.answer("home/.orcnotes-release/updater.key.password", PASSWORD_TEXT);
    sandbox
}

fn shows_no_secret(result: &Run) -> bool {
    let all = format!("{}{}", result.stdout, result.stderr);
    !all.contains(KEY_TEXT) && !all.contains(PASSWORD_TEXT)
}

#[test]
fn given_a_signing_key_in_the_shell_when_building_then_it_refuses_naming_the_key_file_variable() {
    let sandbox = with_key();
    let result = build(&sandbox, &[("TAURI_SIGNING_PRIVATE_KEY", KEY_TEXT)]);
    assert!(
        !result.success && result.stderr.contains("ORCNOTES_UPDATER_KEY_FILE"),
        "{}",
        result.stderr
    );
    assert!(shows_no_secret(&result), "{}", result.stderr);
}

#[test]
fn given_no_key_where_the_owner_keeps_it_when_building_then_it_refuses_naming_that_file() {
    let sandbox = Sandbox::new();
    let result = build(&sandbox, &[]);
    let expected = sandbox.home().join(".orcnotes-release/updater.key");
    assert!(
        !result.success && result.stderr.contains(expected.to_str().unwrap()),
        "{}",
        result.stderr
    );
}

#[test]
fn given_a_key_file_override_that_doesnt_exist_when_building_then_it_refuses_naming_it() {
    let sandbox = with_key();
    let missing = sandbox.path().join("nowhere/updater.key");
    let result = build(
        &sandbox,
        &[("ORCNOTES_UPDATER_KEY_FILE", missing.to_str().unwrap())],
    );
    assert!(
        !result.success && result.stderr.contains(missing.to_str().unwrap()),
        "{}",
        result.stderr
    );
}

mod given_the_key_without_its_password_file {
    use super::*;

    fn act() -> (Sandbox, Run) {
        let sandbox = with_key();
        std::fs::remove_file(
            sandbox
                .home()
                .join(".orcnotes-release/updater.key.password"),
        )
        .unwrap();
        let result = build(&sandbox, &[]);
        (sandbox, result)
    }

    #[test]
    fn when_building_then_it_refuses_naming_the_password_file() {
        let (sandbox, result) = act();
        let expected = sandbox
            .home()
            .join(".orcnotes-release/updater.key.password");
        assert!(
            !result.success && result.stderr.contains(expected.to_str().unwrap()),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_building_then_it_prints_no_secret() {
        let (_, result) = act();
        assert!(shows_no_secret(&result), "{}", result.stderr);
    }
}

#[test]
fn given_another_public_key_when_building_a_real_release_then_it_refuses_naming_the_committed_one()
{
    let sandbox = with_key();
    sandbox.answer("other.pub", "another public key");
    let other = sandbox.path().join("other.pub");
    let result = build(
        &sandbox,
        &[("RELEASE_PUBLIC_KEY_FILE", other.to_str().unwrap())],
    );
    assert!(
        !result.success && result.stderr.contains("packaging/updater/update-key.pub"),
        "{}",
        result.stderr
    );
    assert!(shows_no_secret(&result), "{}", result.stderr);
}
