//! scripts/release/build-windows.sh, run in a temporary Git repository with
//! stand-ins for `cargo`, `rustc`, `node`, `pnpm`, and `uname`, so no test
//! builds the real app, needs Windows, or downloads NSIS (windows-release
//! FR-012, AC-004):
//! - each refusal that can come before the build does, naming its fix;
//! - what was built is checked before anything is written to publish.
//!
//! The stand-in programs are shell scripts that carry the parts of a Windows
//! program's header the script reads.

mod support;

use std::path::{Path, PathBuf};
use support::{Run, Sandbox, git, run};

const STAND_INS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/support/windows-build-stand-ins"
);
const INSTALLER: &str = "orc-notes_x64-setup.exe";
const SUMS: &str = "SHA256SUMS-windows-x86_64";
const DRY_RUN: (&str, &str) = ("RELEASE_DRY_RUN", "1");

/// The SHA-256 of the stand-in installer's bytes, `the installer` and a
/// newline.
const INSTALLER_SHA256: &str = "4c7ae2b1f805c84fa5287ff22ad3b4f0332181412f0b31f365ac0b86352c53ce";

mod given_a_release_from_a_clean_tree {
    use super::*;

    fn act() -> (Sandbox, PathBuf, Run) {
        let (sandbox, repo) = repository();
        let result = build(&sandbox, &repo, &[]);
        (sandbox, repo, result)
    }

    // Pinned: these three are what publish-windows.sh and the CI release take.
    #[test]
    fn then_it_writes_exactly_the_installer_its_sums_and_the_build_record() {
        let (_sandbox, repo, result) = act();
        assert!(result.success, "{}", result.stderr);
        assert_eq!(written(&repo), [SUMS, "build-info", INSTALLER]);
    }

    #[test]
    fn then_the_checksum_file_gives_the_installer_s_digest() {
        let (_sandbox, repo, _result) = act();
        let sums = std::fs::read_to_string(out(&repo).join(SUMS)).unwrap();
        assert_eq!(sums, format!("{INSTALLER_SHA256}  {INSTALLER}\n"));
    }

    // Pinned: the publish scripts read every field.
    #[test]
    fn then_the_build_record_names_windows_the_version_and_the_commit() {
        let (_sandbox, repo, _result) = act();
        let record = std::fs::read_to_string(out(&repo).join("build-info")).unwrap();
        assert_eq!(
            record,
            format!(
                "platform=windows-x86_64\nversion={}\ncommit={}clean=true\ndry_run=false\n",
                release_tools::WORKSPACE_VERSION,
                git(&repo, &["rev-parse", "HEAD"])
            )
        );
    }

    // The preview's CLI needed the Visual C++ runtime without this flag.
    #[test]
    fn then_the_cli_carries_the_c_runtime() {
        let (sandbox, _repo, _result) = act();
        let seen = seen(&sandbox, "cargo-build");
        assert!(
            seen.contains("RUSTFLAGS=-C target-feature=+crt-static\n"),
            "{seen}"
        );
    }

    #[test]
    fn then_tauri_builds_only_the_nsis_installer() {
        let (sandbox, _repo, _result) = act();
        let seen = seen(&sandbox, "tauri-build");
        assert!(seen.contains("--bundles nsis "), "{seen}");
    }
}

#[test]
fn given_a_changed_tree_when_a_dry_run_is_built_then_the_record_says_both() {
    let (sandbox, repo) = repository();
    std::fs::write(repo.join("LICENSE"), "changed\n").unwrap();
    let result = build(&sandbox, &repo, &[DRY_RUN]);
    let record = std::fs::read_to_string(out(&repo).join("build-info")).unwrap_or_default();
    assert!(
        record.contains("clean=false\ndry_run=true\n"),
        "{record}{}",
        result.stderr
    );
}

// The mark lets an app move a data folder from before the rename, which no
// Windows machine has (ADR 0032).
#[test]
fn given_the_release_mark_set_in_the_shell_when_building_then_the_app_is_built_without_it() {
    let (sandbox, repo) = repository();
    build(&sandbox, &repo, &[("ORCNOTES_RELEASE_BUILD", "1")]);
    let seen = seen(&sandbox, "tauri-build");
    assert!(seen.contains("ORCNOTES_RELEASE_BUILD=unset"), "{seen}");
}

/// Refusals that come before anything is built.
mod given_a_build_that_couldn_t_ship {
    use super::*;

    /// Builds with `env` and gives what it refused with, failing the test if
    /// anything was built.
    fn refusal(env: &[(&str, &str)]) -> String {
        let (sandbox, repo) = repository();
        refusal_in(&sandbox, &repo, env)
    }

    fn refusal_in(sandbox: &Sandbox, repo: &Path, env: &[(&str, &str)]) -> String {
        let result = build(sandbox, repo, env);
        assert!(!result.success, "{}", result.stdout);
        assert!(!sandbox.path().join("cargo-build").exists(), "it built");
        result.stderr
    }

    #[test]
    fn when_the_output_folder_is_outside_target_then_it_refuses() {
        let message = refusal(&[("RELEASE_OUT", "dist")]);
        assert!(
            message.contains("must be a folder under target/"),
            "{message}"
        );
    }

    #[test]
    fn when_the_output_folder_climbs_out_of_target_then_it_refuses() {
        let message = refusal(&[("RELEASE_OUT", "target/../dist")]);
        assert!(message.contains("must not contain .."), "{message}");
    }

    #[test]
    fn when_release_dry_run_is_true_then_it_refuses_naming_the_two_values() {
        let message = refusal(&[("RELEASE_DRY_RUN", "true")]);
        assert!(
            message.contains("RELEASE_DRY_RUN is \"true\"; set it to 1"),
            "{message}"
        );
    }

    #[test]
    fn when_a_release_s_tree_has_changes_then_it_refuses() {
        let (sandbox, repo) = repository();
        std::fs::write(repo.join("LICENSE"), "changed\n").unwrap();
        let message = refusal_in(&sandbox, &repo, &[]);
        assert!(message.contains("uncommitted changes"), "{message}");
    }

    #[test]
    fn when_the_system_is_linux_then_it_refuses_naming_git_bash_on_windows() {
        let message = refusal(&[("STAND_IN_UNAME_S", "Linux")]);
        assert!(
            message.contains("only in Git Bash on Windows x86_64"),
            "{message}"
        );
    }

    // Not on Windows, where a PATH of only these folders doesn't lead to Git
    // Bash.
    #[cfg(not(windows))]
    #[test]
    fn when_pnpm_is_missing_then_it_refuses_naming_the_setup_steps() {
        let (sandbox, repo) = repository();
        let bin = path_without(&sandbox, "pnpm");
        let message = refusal_in(&sandbox, &repo, &[("PATH", &bin)]);
        assert!(
            message.contains("`pnpm` isn't on PATH")
                && message.contains("docs/development/setup.md#build-on-windows"),
            "{message}"
        );
    }

    #[test]
    fn when_rust_isn_t_the_pinned_version_then_it_refuses_naming_the_pinned_one() {
        let message = refusal(&[("STAND_IN_RUST", "1.99.0")]);
        assert!(
            message.contains(&format!("rustc is 1.99.0, not {}", pinned("rust"))),
            "{message}"
        );
    }

    #[test]
    fn when_node_isn_t_the_pinned_version_then_it_refuses_naming_the_pinned_one() {
        let message = refusal(&[("STAND_IN_NODE", "24.0.0")]);
        assert!(
            message.contains(&format!("node is 24.0.0, not {}", pinned("nodejs"))),
            "{message}"
        );
    }

    #[test]
    fn when_pnpm_isn_t_the_pinned_version_then_it_refuses_naming_the_pinned_one() {
        let message = refusal(&[("STAND_IN_PNPM", "11.0.0")]);
        assert!(
            message.contains(&format!("pnpm is 11.0.0, not {}", pinned("pnpm"))),
            "{message}"
        );
    }
}

/// Refusals about what was built, which leave nothing to publish.
mod given_a_build_that_came_out_wrong {
    use super::*;

    /// Builds with `env` and gives what it refused with, failing the test if
    /// anything was left to publish.
    fn refusal(env: &[(&str, &str)]) -> String {
        let (sandbox, repo) = repository();
        let result = build(&sandbox, &repo, env);
        assert!(!result.success, "{}", result.stdout);
        let left: Vec<String> = written(&repo)
            .into_iter()
            .filter(|name| [INSTALLER, SUMS, "build-info"].contains(&name.as_str()))
            .collect();
        assert_eq!(left, Vec::<String>::new());
        result.stderr
    }

    #[test]
    fn when_the_cli_reports_another_version_then_it_refuses_naming_both() {
        let message = refusal(&[("STAND_IN_CLI_VERSION", "0.0.1")]);
        assert!(
            message.contains(&format!(
                "the CLI reports \"orcnotes 0.0.1\", not \"orcnotes {}\"",
                release_tools::WORKSPACE_VERSION
            )),
            "{message}"
        );
    }

    #[test]
    fn when_the_cli_is_for_arm64_then_it_refuses_naming_it() {
        let message = refusal(&[("STAND_IN_CLI_MACHINE", "arm64")]);
        assert!(
            message.contains("orcnotes.exe isn't an x86-64 Windows program"),
            "{message}"
        );
    }

    #[test]
    fn when_the_cli_needs_the_visual_c_runtime_then_it_refuses_naming_it() {
        let message = refusal(&[("STAND_IN_CLI_HOLDS", "VCRUNTIME140.dll")]);
        assert!(
            message.contains("orcnotes.exe needs the Visual C++ runtime"),
            "{message}"
        );
    }

    #[test]
    fn when_the_app_needs_the_visual_c_runtime_then_it_refuses_naming_it() {
        let message = refusal(&[("STAND_IN_APP_HOLDS", "VCRUNTIME140.dll")]);
        assert!(
            message.contains("orcnotes-desktop.exe needs the Visual C++ runtime"),
            "{message}"
        );
    }

    #[test]
    fn when_the_app_is_a_console_program_then_it_refuses() {
        let message = refusal(&[("STAND_IN_APP_SUBSYSTEM", "console")]);
        assert!(message.contains("would open a console window"), "{message}");
    }

    #[test]
    fn when_the_installer_is_named_for_another_version_then_it_refuses_naming_the_right_one() {
        let message = refusal(&[("STAND_IN_INSTALLER_VERSION", "0.0.1")]);
        assert!(
            message.contains(&format!(
                "Orc Notes_{}_x64-setup.exe",
                release_tools::WORKSPACE_VERSION
            )),
            "{message}"
        );
    }

    #[test]
    fn when_the_installer_lacks_the_cli_then_it_refuses() {
        let message = refusal(&[("STAND_IN_NO_CLI", "1")]);
        assert!(message.contains("without the CLI"), "{message}");
    }

    #[test]
    fn when_the_installer_step_fails_then_it_names_the_nsis_folder_and_the_setup_steps() {
        let message = refusal(&[("STAND_IN_TAURI_FAILS", "installer")]);
        assert!(
            message.contains("target/.tauri/NSIS-3.13")
                && message.contains("docs/development/setup.md#build-on-windows"),
            "{message}"
        );
    }

    // A compile error has nothing to do with NSIS.
    #[test]
    fn when_the_app_fails_to_compile_then_it_doesn_t_blame_nsis() {
        let message = refusal(&[("STAND_IN_TAURI_FAILS", "app")]);
        assert!(!message.contains("NSIS"), "{message}");
    }
}

// Tauri leaves earlier installers in its bundle folder, so one from an earlier
// build must not stand for this one.
#[test]
fn given_an_earlier_build_s_installer_when_this_build_makes_none_for_its_version_then_it_refuses() {
    let (sandbox, repo) = repository();
    let first = build(&sandbox, &repo, &[]);
    assert!(first.success, "{}", first.stderr);
    let second = build(&sandbox, &repo, &[("STAND_IN_INSTALLER_VERSION", "0.0.1")]);
    assert!(
        !second.success && second.stderr.contains("Tauri made no"),
        "{}",
        second.stderr
    );
}

/// A repository holding the build script and what it reads, committed.
fn repository() -> (Sandbox, PathBuf) {
    let sandbox = Sandbox::new();
    let repo = sandbox.path().join("repo");
    for path in [
        "scripts/release/build-windows.sh",
        ".tool-versions",
        "LICENSE",
        "apps/desktop/src-tauri/tauri.windows.conf.json",
    ] {
        let to = repo.join(path);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(Path::new(support::ROOT).join(path), to).unwrap();
    }
    std::fs::write(repo.join(".gitignore"), "target/\n").unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "A release"]);
    (sandbox, repo)
}

fn build(sandbox: &Sandbox, repo: &Path, env: &[(&str, &str)]) -> Run {
    let mut command = sandbox.command(&repo.join("scripts/release/build-windows.sh"), &[]);
    command
        .current_dir(repo)
        .env(
            "PATH",
            format!("{STAND_INS}:{}", std::env::var("PATH").unwrap()),
        )
        .env("RELEASE_TOOLS", env!("CARGO_BIN_EXE_release-tools"));
    for (name, value) in env {
        command.env(name, value);
    }
    run(command)
}

fn out(repo: &Path) -> PathBuf {
    repo.join("target/release-bundle-windows")
}

/// The names in the output folder, sorted.
fn written(repo: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(out(repo)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// What a stand-in recorded.
fn seen(sandbox: &Sandbox, name: &str) -> String {
    std::fs::read_to_string(sandbox.path().join(name)).unwrap_or_default()
}

/// The version `.tool-versions` pins for `tool`.
fn pinned(tool: &str) -> String {
    std::fs::read_to_string(Path::new(support::ROOT).join(".tool-versions"))
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{tool} ")).map(str::to_owned))
        .unwrap()
}

/// A PATH of the stand-ins but `missing`, and only the system's own folders,
/// where no real one is.
#[cfg(not(windows))]
fn path_without(sandbox: &Sandbox, missing: &str) -> String {
    let bin = sandbox.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for entry in std::fs::read_dir(STAND_INS).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() != missing {
            std::fs::copy(entry.path(), bin.join(entry.file_name())).unwrap();
        }
    }
    format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", bin.display())
}
