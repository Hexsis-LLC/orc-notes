//! scripts/release/try-windows-installer.sh, run with stand-ins for the
//! installer, the CLI it installs, its uninstaller, Windows' `reg`, and
//! PowerShell, and with temporary folders for `%LOCALAPPDATA%` and
//! `%APPDATA%`:
//! - it runs nowhere but on one of GitHub's own Actions runners;
//! - each thing the installer, an update over it, or the uninstaller can get
//!   wrong fails it.
//!
//! Not on Windows: there Git Bash finds only the first of the two folders of
//! stand-ins that `check` puts on `PATH`, so the real `pwsh` would run,
//! which can replace the PATH of the person running the tests.
#![cfg(not(windows))]

mod support;

use std::path::{Path, PathBuf};
use support::{Run, Sandbox, git, run, script};

const STAND_INS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/support/windows-install-stand-ins"
);
const UNAME: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/support/windows-build-stand-ins/uname"
);

mod given_a_github_actions_runner {
    use super::*;

    #[test]
    fn when_the_installer_works_then_the_check_passes() {
        let result = check(&Sandbox::new(), &[]);
        assert!(result.success, "{}{}", result.stdout, result.stderr);
    }

    #[test]
    fn when_the_installer_works_then_it_is_run_twice_then_as_the_updater_does_then_by_hand_then_uninstalled()
     {
        let sandbox = Sandbox::new();
        check(&sandbox, &[]);
        let calls = sandbox.calls();
        let programs: Vec<&str> = calls
            .lines()
            .filter(|call| !call.starts_with("reg "))
            .collect();
        assert_eq!(
            programs,
            [
                "setup.exe /S",
                "setup.exe /S",
                "setup.exe /S /UPDATE",
                "setup.exe /S",
                "uninstall.exe /S"
            ]
        );
    }

    #[test]
    fn when_an_install_leaves_a_program_out_then_it_fails_naming_it() {
        let result = check(&Sandbox::new(), &[("STAND_IN_FAULT", "no-app")]);
        assert_failed(&result, "left no orcnotes-desktop.exe");
    }

    #[test]
    fn when_the_cli_is_another_version_then_it_fails_giving_both() {
        let result = check(&Sandbox::new(), &[("STAND_IN_VERSION", "0.0.1")]);
        assert_failed(
            &result,
            "reports \"orcnotes 0.0.1\", not \"orcnotes 9.8.7\"",
        );
    }

    #[test]
    fn when_no_program_opens_the_links_then_it_fails() {
        let result = check(&Sandbox::new(), &[("STAND_IN_FAULT", "no-scheme")]);
        assert_failed(&result, "no orcnotes:// link scheme");
    }

    #[test]
    fn when_an_install_cuts_path_short_then_it_fails() {
        let result = check(&Sandbox::new(), &[("STAND_IN_FAULT", "path-is-cut")]);
        assert_failed(&result, "after the first install PATH should be String of");
    }

    #[test]
    fn when_an_install_changes_the_type_of_path_then_it_fails() {
        let result = check(&Sandbox::new(), &[("STAND_IN_FAULT", "path-type-changes")]);
        assert_failed(&result, "after the first install PATH should be String of");
    }

    #[test]
    fn when_an_install_leaves_its_folder_off_path_then_it_fails() {
        let result = check(&Sandbox::new(), &[("STAND_IN_FAULT", "path-is-left-alone")]);
        assert_failed(&result, "after the first install a new terminal finds \"\"");
    }

    #[test]
    fn when_the_second_install_adds_its_folder_to_path_again_then_it_fails() {
        let result = check(
            &Sandbox::new(),
            &[("STAND_IN_FAULT", "path-gets-a-second-one")],
        );
        assert_failed(&result, "after the second install PATH should be String of");
    }

    // Where every harness looks on Windows, whatever HOME says (issue #351).
    #[test]
    fn when_the_skill_is_written_into_home_too_then_it_fails() {
        let result = check(&Sandbox::new(), &[("STAND_IN_FAULT", "skill-goes-to-home")]);
        assert_failed(&result, "wrote into HOME, where no harness looks");
    }

    #[test]
    fn when_the_skill_misses_the_shared_folder_then_it_fails_naming_the_copy() {
        let result = check(&Sandbox::new(), &[("STAND_IN_FAULT", "no-shared-skill")]);
        assert_failed(&result, "left no copy at");
    }

    // The person may have taken it out on purpose.
    #[test]
    fn when_an_update_puts_its_folder_on_path_then_it_fails() {
        let result = check(
            &Sandbox::new(),
            &[("STAND_IN_FAULT", "update-adds-to-path")],
        );
        assert_failed(&result, "after the update PATH should be ExpandString of");
    }

    #[test]
    fn when_the_uninstall_leaves_its_folder_on_path_then_it_fails() {
        let result = check(
            &Sandbox::new(),
            &[("STAND_IN_FAULT", "uninstall-leaves-path")],
        );
        assert_failed(
            &result,
            "after the uninstall PATH should be ExpandString of",
        );
    }

    #[test]
    fn when_the_second_install_loses_the_entry_then_it_fails() {
        let result = check(
            &Sandbox::new(),
            &[("STAND_IN_FAULT", "second-install-deletes-data")],
        );
        assert_failed(&result, "after the second install the entry");
    }

    // Agents run the CLI at any moment (windows-updater FR-004).
    #[test]
    fn when_the_second_install_ends_a_running_cli_then_it_fails_saying_so() {
        let result = check(
            &Sandbox::new(),
            &[("STAND_IN_FAULT", "second-install-ends-the-cli")],
        );
        assert_failed(&result, "ended the orcnotes.exe that was running");
    }

    #[test]
    fn when_the_second_install_moves_no_cli_aside_then_it_fails_as_it_checked_nothing() {
        let result = check(
            &Sandbox::new(),
            &[("STAND_IN_FAULT", "second-install-moves-nothing")],
        );
        assert_failed(&result, "moved no orcnotes.exe aside");
    }

    #[test]
    fn when_the_uninstall_leaves_the_moved_cli_then_it_fails_naming_it() {
        let result = check(
            &Sandbox::new(),
            &[("STAND_IN_FAULT", "uninstall-leaves-the-moved-cli")],
        );
        assert_failed(&result, "orcnotes.exe.old1");
    }

    #[test]
    fn when_the_uninstall_leaves_the_programs_then_it_fails_naming_them() {
        let result = check(
            &Sandbox::new(),
            &[("STAND_IN_FAULT", "uninstall-leaves-files")],
        );
        assert_failed(&result, "orcnotes.exe orcnotes-desktop.exe uninstall.exe");
    }

    #[test]
    fn when_the_uninstall_deletes_the_data_then_it_fails() {
        let result = check(
            &Sandbox::new(),
            &[("STAND_IN_FAULT", "uninstall-deletes-data")],
        );
        assert_failed(&result, "the uninstall deleted the data");
    }
}

/// Such as a test that sets `GITHUB_ACTIONS` there and misses its stand-ins.
mod given_a_persons_pc_that_says_its_a_runner {
    use super::*;

    fn act() -> (Sandbox, Run) {
        let sandbox = Sandbox::new();
        let result = check(&sandbox, &[("STAND_IN_ACCOUNT", "someone")]);
        (sandbox, result)
    }

    #[test]
    fn then_it_refuses_naming_the_account_and_the_dry_run_to_start_instead() {
        let (_sandbox, result) = act();
        assert_failed(&result, "the account here is \"someone\"");
        assert_failed(&result, "-f dry_run=true");
    }

    #[test]
    fn then_it_leaves_path_alone() {
        let (sandbox, _result) = act();
        assert!(!sandbox.path().join("path").exists());
    }

    #[test]
    fn then_it_runs_no_installer() {
        let (sandbox, _result) = act();
        assert_eq!(sandbox.calls(), "");
    }
}

mod given_any_other_machine {
    use super::*;

    fn act() -> (Sandbox, Run) {
        let sandbox = Sandbox::new();
        let result = check(&sandbox, &[("GITHUB_ACTIONS", "")]);
        (sandbox, result)
    }

    #[test]
    fn then_it_refuses_and_names_the_dry_run_to_start_instead() {
        let (_sandbox, result) = act();
        assert_failed(&result, "-f dry_run=true");
    }

    #[test]
    fn then_it_runs_no_installer() {
        let (sandbox, _result) = act();
        assert_eq!(sandbox.calls(), "");
    }
}

/// Runs the check in a temporary repository at version 9.8.7 that holds a
/// built installer.
fn check(sandbox: &Sandbox, env: &[(&str, &str)]) -> Run {
    let repo = repository(sandbox);
    let bin = sandbox.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::copy(UNAME, bin.join("uname")).unwrap();
    sandbox.answer("stand-ins", STAND_INS);
    let mut command = sandbox.command(&script("try-windows-installer.sh"), &[]);
    command
        .current_dir(&repo)
        .env(
            "PATH",
            format!(
                "{}:{STAND_INS}:{}",
                bin.display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .env("LOCALAPPDATA", sandbox.path().join("local"))
        .env("APPDATA", sandbox.path().join("roaming"))
        .env("USERPROFILE", sandbox.path().join("profile"))
        .env("GITHUB_ACTIONS", "true")
        .env("STAND_IN_VERSION", "9.8.7")
        .env("TRY_START_SECONDS", "1")
        .env("TRY_UNINSTALL_SECONDS", "1");
    for (name, value) in env {
        command.env(name, value);
    }
    run(command)
}

fn repository(sandbox: &Sandbox) -> PathBuf {
    let repo = sandbox.path().join("repo");
    let build = repo.join("target/release-bundle-windows");
    std::fs::create_dir_all(&build).unwrap();
    git(&repo, &["init", "--quiet"]);
    std::fs::write(
        repo.join("Cargo.toml"),
        "[workspace.package]\nversion = \"9.8.7\"\n",
    )
    .unwrap();
    std::fs::copy(
        Path::new(STAND_INS).join("setup.exe"),
        build.join("orc-notes_x64-setup.exe"),
    )
    .unwrap();
    repo
}

fn assert_failed(result: &Run, why: &str) {
    assert!(!result.success, "{}", result.stdout);
    assert!(result.stderr.contains(why), "{}", result.stderr);
}
