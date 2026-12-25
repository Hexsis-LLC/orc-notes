//! scripts/release/sign-macos.sh signs the Mac build's update and writes the
//! files that depend on the signature (release-homebrew FR-009, NFR-007). The
//! updater's private key and password come from the workflow's secrets or the
//! owner's files, never from a key left in the shell; only the signer gets
//! them, and nothing prints them. Stand-ins for `cargo` and `pnpm` sign and
//! verify.

mod support;

use std::path::{Path, PathBuf};
use support::{Run, Sandbox, git, run, script};

const STAND_INS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/build-stand-ins");
const KEY: &str = "THE-PRIVATE-KEY";
const PASSWORD: &str = "THE-PASSWORD";
const ASSET: &str = "Orc.Notes_0.3.0_universal.app.tar.gz";

/// A checkout holding a build of 0.3.0, and the owner's key files in the
/// sandbox's home.
fn built(dry_run: bool) -> Sandbox {
    let sandbox = Sandbox::new();
    std::fs::create_dir_all(repo(&sandbox).join("apps/desktop")).unwrap();
    git(&repo(&sandbox), &["init", "-q", "-b", "main"]);
    sandbox.answer("repo/packaging/updater/update-key.pub", "THE-PUBLIC-KEY");
    sandbox.answer(&format!("repo/target/out/{ASSET}"), "archive");
    sandbox.answer(
        "repo/target/out/build-info",
        &format!(
            "platform=macos-universal\nversion=0.3.0\ncommit=1\nclean=true\ndry_run={dry_run}\n"
        ),
    );
    sandbox.answer("home/.orcnotes-release/updater.key", KEY);
    sandbox.answer("home/.orcnotes-release/updater.key.password", PASSWORD);
    sandbox
}

fn repo(sandbox: &Sandbox) -> PathBuf {
    sandbox.path().join("repo")
}

fn out(sandbox: &Sandbox) -> PathBuf {
    repo(sandbox).join("target/out")
}

fn sign(sandbox: &Sandbox, env: &[(&str, &str)]) -> Run {
    let mut command = sandbox.command(&script("sign-macos.sh"), &["target/out"]);
    command.current_dir(repo(sandbox)).env(
        "PATH",
        format!("{STAND_INS}:{}", std::env::var("PATH").unwrap()),
    );
    for (name, value) in env {
        command.env(name, value);
    }
    run(command)
}

/// What the signer saw: its environment and arguments, empty when it never
/// ran.
fn signer(sandbox: &Sandbox) -> String {
    std::fs::read_to_string(sandbox.path().join("tauri-sign")).unwrap_or_default()
}

fn shows_no_secret(result: &Run) -> bool {
    let all = format!("{}{}", result.stdout, result.stderr);
    !all.contains(KEY) && !all.contains(PASSWORD)
}

/// Every file under `folder` holding the key or its password.
fn files_with_a_secret(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files_with_a_secret(&path));
        } else if let Ok(text) = std::fs::read_to_string(&path)
            && (text.contains(KEY) || text.contains(PASSWORD))
        {
            found.push(path);
        }
    }
    found
}

mod given_a_release_build_and_the_owners_key_files {
    use super::*;

    mod when_signing {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = built(false);
            let result = sign(&sandbox, &[]);
            (sandbox, result)
        }

        #[test]
        fn then_it_writes_the_signature_the_manifest_and_the_checksums() {
            let (sandbox, result) = act();
            assert!(result.success, "{}", result.stderr);
            for name in [&format!("{ASSET}.sig"), "latest.json", "SHA256SUMS"] {
                assert!(out(&sandbox).join(name).is_file(), "{name} is missing");
            }
        }

        #[test]
        fn then_the_checksum_file_lists_the_archive_its_signature_and_the_manifest() {
            let (sandbox, _) = act();
            let sums = std::fs::read_to_string(out(&sandbox).join("SHA256SUMS")).unwrap();
            let names: Vec<&str> = sums
                .lines()
                .filter_map(|line| line.split_whitespace().nth(1))
                .collect();
            assert_eq!(names, [ASSET, &format!("{ASSET}.sig"), "latest.json"]);
        }

        #[test]
        fn then_the_signer_gets_the_key_and_password_only_in_its_environment() {
            let (sandbox, _) = act();
            let seen = signer(&sandbox);
            assert!(
                seen.contains(&format!("TAURI_SIGNING_PRIVATE_KEY={KEY}\n"))
                    && seen.contains(&format!("TAURI_SIGNING_PRIVATE_KEY_PASSWORD={PASSWORD}\n")),
                "{seen}"
            );
            let arguments = seen.split("args: ").nth(1).unwrap();
            assert!(
                !arguments.contains(KEY) && !arguments.contains(PASSWORD),
                "{arguments}"
            );
        }

        #[test]
        fn then_the_signature_is_bound_to_the_version() {
            let (sandbox, _) = act();
            assert!(signer(&sandbox).contains("--app-version 0.3.0"));
        }

        #[test]
        fn then_it_prints_no_secret() {
            let (_, result) = act();
            assert!(shows_no_secret(&result));
        }
    }

    #[test]
    fn when_the_signature_doesnt_verify_then_it_refuses_leaving_nothing_to_publish() {
        let sandbox = built(false);
        sandbox.answer("bad-signature", "");
        let result = sign(&sandbox, &[]);
        assert!(
            !result.success && result.stderr.contains("packaging/updater/update-key.pub"),
            "{}",
            result.stderr
        );
        assert!(!out(&sandbox).join(format!("{ASSET}.sig")).exists());
        assert!(!out(&sandbox).join("latest.json").exists());
    }

    #[test]
    fn when_another_public_key_is_named_then_it_refuses_before_signing() {
        let sandbox = built(false);
        sandbox.answer("repo/other.pub", "another public key");
        let result = sign(&sandbox, &[("RELEASE_PUBLIC_KEY_FILE", "other.pub")]);
        assert!(
            !result.success && result.stderr.contains("packaging/updater/update-key.pub"),
            "{}",
            result.stderr
        );
        assert!(signer(&sandbox).is_empty());
    }

    #[test]
    fn when_a_signing_key_is_in_the_shell_then_it_refuses_naming_the_key_file_variable() {
        let sandbox = built(false);
        let result = sign(&sandbox, &[("TAURI_SIGNING_PRIVATE_KEY", KEY)]);
        assert!(
            !result.success && result.stderr.contains("ORCNOTES_UPDATER_KEY_FILE"),
            "{}",
            result.stderr
        );
        assert!(shows_no_secret(&result), "{}", result.stderr);
    }

    #[test]
    fn when_the_password_file_is_missing_then_it_refuses_naming_it() {
        let sandbox = built(false);
        let password = sandbox
            .home()
            .join(".orcnotes-release/updater.key.password");
        std::fs::remove_file(&password).unwrap();
        let result = sign(&sandbox, &[]);
        assert!(
            !result.success && result.stderr.contains(password.to_str().unwrap()),
            "{}",
            result.stderr
        );
        assert!(shows_no_secret(&result), "{}", result.stderr);
    }

    #[test]
    fn when_the_key_file_override_doesnt_exist_then_it_refuses_naming_it() {
        let sandbox = built(false);
        let missing = sandbox.path().join("nowhere/updater.key");
        let result = sign(
            &sandbox,
            &[("ORCNOTES_UPDATER_KEY_FILE", missing.to_str().unwrap())],
        );
        assert!(
            !result.success && result.stderr.contains(missing.to_str().unwrap()),
            "{}",
            result.stderr
        );
    }
}

// The release workflow passes its environment's secrets this way.
mod given_the_key_in_the_workflows_secrets {
    use super::*;

    fn setup() -> Sandbox {
        let sandbox = built(false);
        std::fs::remove_dir_all(sandbox.home().join(".orcnotes-release")).unwrap();
        sandbox
    }

    mod when_signing {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = setup();
            let result = sign(
                &sandbox,
                &[
                    ("ORCNOTES_UPDATER_KEY", KEY),
                    ("ORCNOTES_UPDATER_KEY_PASSWORD", PASSWORD),
                ],
            );
            (sandbox, result)
        }

        #[test]
        fn then_the_signer_signs_with_them() {
            let (sandbox, result) = act();
            assert!(result.success, "{}", result.stderr);
            assert!(signer(&sandbox).contains(&format!("TAURI_SIGNING_PRIVATE_KEY={KEY}\n")));
        }

        #[test]
        fn then_it_writes_them_to_no_file() {
            let (sandbox, _) = act();
            // What the stand-in signer recorded is the test's own.
            std::fs::remove_file(sandbox.path().join("tauri-sign")).unwrap();
            assert_eq!(files_with_a_secret(sandbox.path()), Vec::<PathBuf>::new());
        }

        #[test]
        fn then_it_prints_neither() {
            let (_, result) = act();
            assert!(shows_no_secret(&result));
        }
    }

    // GitHub gives a secret that isn't there as an empty value.
    #[test]
    fn when_one_is_empty_then_it_refuses_naming_it_and_the_environment() {
        let sandbox = setup();
        let result = sign(
            &sandbox,
            &[
                ("ORCNOTES_UPDATER_KEY", KEY),
                ("ORCNOTES_UPDATER_KEY_PASSWORD", ""),
            ],
        );
        assert!(
            !result.success
                && result
                    .stderr
                    .contains("ORCNOTES_UPDATER_KEY_PASSWORD is empty; add it to the `release`"),
            "{}",
            result.stderr
        );
        assert!(signer(&sandbox).is_empty());
    }
}

#[test]
fn given_a_dry_runs_build_when_signing_with_a_throwaway_key_then_it_signs() {
    let sandbox = built(true);
    sandbox.answer("repo/throwaway.pub", "a throwaway key");
    let result = sign(&sandbox, &[("RELEASE_PUBLIC_KEY_FILE", "throwaway.pub")]);
    assert!(result.success, "{}", result.stderr);
}

// Every installed app accepts what the updater's key signs.
mod given_a_build_that_is_never_released {
    use super::*;

    /// The build's folder and no key file, so reading one would be refused as
    /// missing.
    fn sign_without_key_files(dry_run: bool, clean: bool) -> (Sandbox, Run) {
        let sandbox = built(dry_run);
        std::fs::remove_dir_all(sandbox.home().join(".orcnotes-release")).unwrap();
        let record = out(&sandbox).join("build-info");
        let text = std::fs::read_to_string(&record).unwrap();
        std::fs::write(
            &record,
            text.replace("clean=true", &format!("clean={clean}")),
        )
        .unwrap();
        let result = sign(&sandbox, &[]);
        (sandbox, result)
    }

    #[test]
    fn when_its_tree_had_changes_then_it_refuses_before_reading_the_key() {
        let (sandbox, result) = sign_without_key_files(false, false);
        assert!(
            !result.success && result.stderr.contains("uncommitted changes"),
            "{}",
            result.stderr
        );
        assert!(signer(&sandbox).is_empty());
    }

    #[test]
    fn when_it_is_a_dry_runs_and_no_other_key_is_named_then_it_refuses_before_reading_the_key() {
        let (sandbox, result) = sign_without_key_files(true, true);
        assert!(
            !result.success && result.stderr.contains("is a dry run's build"),
            "{}",
            result.stderr
        );
        assert!(signer(&sandbox).is_empty());
    }
}
