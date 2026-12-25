//! The package's CLI, `/usr/bin/orcnotes` on Linux, is the installed one.
//! When another `orcnotes` comes before it on PATH, such as a `task install`
//! copy, it refuses with `NOT_INSTALLED_CLI` and the command that removes
//! that one, never `task install` (release-arch-linux FR-005, AC-005).
//!
//! The built CLI stands in for the package's: a debug build takes the path
//! that counts as packaged from `ORCNOTES_TEST_PACKAGED_CLI`, so no test needs
//! a file in `/usr/bin`. Every run has `HOME`, `XDG_DATA_HOME`, and
//! `ASDF_DATA_DIR` inside the test's temporary root.
//!
//! Unix only: these runs leave `ORCNOTES_DATA_DIR` unset, and on Windows the
//! app-data folder ignores `HOME`, so they would reach the real one.

#![cfg(unix)]

mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use support::{Env, Run, built_binary, inherited_variables, link_file};

/// A machine with the package's CLI in one folder and another `orcnotes`
/// in a folder before it on PATH.
struct Machine {
    env: Env,
    packaged: PathBuf,
    shadowing: PathBuf,
}

fn setup() -> Machine {
    let env = Env::new();
    let package_bin = env.root.path().join("usr-bin");
    let shadow_bin = env.home().join(".local/bin");
    std::fs::create_dir_all(&package_bin).unwrap();
    std::fs::create_dir_all(&shadow_bin).unwrap();
    let packaged = package_bin.join("orcnotes");
    link_file(&built_binary(), &packaged);
    let shadowing = shadow_bin.join("orcnotes");
    std::fs::write(&shadowing, "#!/bin/sh\nexit 0\n").unwrap();
    make_executable(&shadowing);
    Machine {
        env,
        packaged,
        shadowing,
    }
}

mod given_another_orcnotes_before_the_packaged_one_on_path {
    use super::*;

    mod when_the_packaged_cli_runs {
        use super::*;

        fn act() -> (Machine, Run) {
            let machine = setup();
            let run = run_packaged(&machine, &["--json", "skills", "status"]);
            (machine, run)
        }

        #[test]
        fn then_it_is_refused_with_not_installed_cli() {
            assert_eq!(act().1.json()["error"]["code"], "NOT_INSTALLED_CLI");
        }

        #[test]
        fn then_the_message_names_the_orcnotes_that_comes_first() {
            let (machine, run) = act();
            let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
            assert!(
                message.contains(&machine.shadowing.display().to_string()),
                "{message}"
            );
        }

        #[test]
        fn then_it_does_not_advise_task_install() {
            let message = act().1.json()["error"]["message"]
                .as_str()
                .unwrap()
                .to_owned();
            assert!(!message.contains("task install"), "{message}");
        }

        #[test]
        fn then_the_details_list_the_removal_commands_in_order() {
            let (machine, run) = act();
            let quoted = format!("'{}'", machine.shadowing.display());
            assert_eq!(
                run.json()["error"]["details"]["commands"],
                serde_json::json!([format!("rm {quoted}")])
            );
        }
    }

    #[test]
    fn when_the_advice_is_run_then_the_packaged_cli_runs() {
        let machine = setup();
        let refused = run_packaged(&machine, &["--json", "skills", "status"]);
        let commands: Vec<String> = refused.json()["error"]["details"]["commands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|command| command.as_str().unwrap().to_owned())
            .collect();
        for command in commands {
            let status = Command::new("/bin/sh")
                .args(["-c", &command])
                .env("HOME", machine.env.home())
                .status()
                .unwrap();
            assert!(status.success(), "`{command}` failed");
        }
        let retried = run_packaged(&machine, &["--json", "skills", "status"]);
        assert_eq!(retried.code, 0, "{}{}", retried.stdout, retried.stderr);
    }
}

// An empty PATH entry is the current folder, so an `orcnotes` there comes
// first; the refusal names it in full, never as a bare `orcnotes` that a
// `sudo rm` would then be advised for.
mod given_an_orcnotes_in_the_current_folder_and_an_empty_path_entry_first {
    use super::*;

    fn act() -> (Machine, serde_json::Value) {
        let machine = setup();
        let here = machine.env.repo.join("orcnotes");
        std::fs::write(&here, "#!/bin/sh\nexit 0\n").unwrap();
        make_executable(&here);
        let mut path = std::ffi::OsString::from(":");
        path.push(machine.packaged.parent().unwrap());
        let refused = run_packaged_with_path(&machine, &path, &["--json", "skills", "status"]);
        (machine, refused.json())
    }

    #[test]
    fn when_the_packaged_cli_runs_then_the_message_names_it_by_its_full_path() {
        let (machine, envelope) = act();
        let full = in_the_current_folder(&machine);
        assert_eq!(envelope["error"]["details"]["shadowing"], full.as_str());
    }

    #[test]
    fn when_the_packaged_cli_runs_then_the_advice_removes_it_by_its_full_path_without_sudo() {
        let (machine, envelope) = act();
        let message = envelope["error"]["message"].as_str().unwrap().to_owned();
        let full = in_the_current_folder(&machine);
        assert_eq!(
            (
                message.contains(&format!("`rm '{full}'`")),
                message.contains("sudo")
            ),
            (true, false),
            "{message}"
        );
    }
}

// A `task install` copy, which cargo's records under `~/.local` list, is
// removed with `cargo uninstall`, not `rm`. The advice isn't run: it would
// run cargo against the temporary folder's records.
#[test]
fn given_a_task_install_copy_cargo_lists_when_the_packaged_cli_runs_then_the_advice_is_cargo_uninstall()
 {
    let machine = setup();
    let root = machine.env.home().join(".local");
    std::fs::write(
        root.join(".crates2.json"),
        r#"{"installs":{"orcnotes 0.3.0 (path+file:///checkout/crates/orcnotes)":{}}}"#,
    )
    .unwrap();
    let refused = run_packaged(&machine, &["--json", "skills", "status"]);
    assert_eq!(
        refused.json()["error"]["details"]["commands"],
        serde_json::json!([format!(
            "cargo uninstall --root '{}' orcnotes",
            root.display()
        )])
    );
}

// An `orcnotes` behind asdf's shim is removed from each asdf Rust that holds
// one, then the shim is made again without it. The advice isn't run: it
// would run asdf.
#[test]
fn given_an_asdf_shim_first_when_the_packaged_cli_runs_then_the_advice_uninstalls_it_through_asdf_and_reshims()
 {
    let machine = setup();
    let asdf = machine.env.home().join(".asdf");
    let shims = asdf.join("shims");
    let install = asdf.join("installs/rust/1.100.1");
    std::fs::create_dir_all(&shims).unwrap();
    std::fs::create_dir_all(install.join("bin")).unwrap();
    for script in [shims.join("orcnotes"), install.join("bin/orcnotes")] {
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        make_executable(&script);
    }
    let path = std::env::join_paths([shims.as_path(), machine.packaged.parent().unwrap()]).unwrap();
    let refused = run_packaged_with_path(&machine, &path, &["--json", "skills", "status"]);
    assert_eq!(
        refused.json()["error"]["details"]["commands"],
        serde_json::json!([
            format!(
                "asdf exec cargo uninstall --root '{}' orcnotes",
                install.display()
            ),
            "asdf reshim rust"
        ])
    );
}

/// The `orcnotes` in the folder the CLI runs in, as the CLI names it: the
/// current folder comes from `getcwd`, which resolves symbolic links, such as
/// macOS's `/var`, a link to `/private/var`, where temporary folders are.
fn in_the_current_folder(machine: &Machine) -> String {
    machine
        .env
        .repo
        .canonicalize()
        .unwrap()
        .join("orcnotes")
        .display()
        .to_string()
}

/// Runs the package's CLI, as PATH reaches it after the other folder, with
/// neither isolating variable set, so the installed-CLI check applies.
fn run_packaged(machine: &Machine, args: &[&str]) -> Run {
    let path = std::env::join_paths([
        machine.shadowing.parent().unwrap(),
        machine.packaged.parent().unwrap(),
        Path::new("/usr/bin"),
        Path::new("/bin"),
    ])
    .unwrap();
    run_packaged_with_path(machine, &path, args)
}

/// Runs the package's CLI with `path` as PATH, with neither isolating
/// variable set.
fn run_packaged_with_path(machine: &Machine, path: &std::ffi::OsStr, args: &[&str]) -> Run {
    let mut command = Command::new(&machine.packaged);
    command
        .args(args)
        .current_dir(&machine.env.repo)
        .env("HOME", machine.env.home())
        .env("XDG_DATA_HOME", machine.env.app_data())
        .env("PATH", path)
        .env("ORCNOTES_TEST_PACKAGED_CLI", &machine.packaged)
        .env("ASDF_DATA_DIR", machine.env.home().join(".asdf"))
        .env_remove("ORCNOTES_DATA_DIR")
        .env_remove("CLAUDE_CONFIG_DIR");
    for name in inherited_variables() {
        command.env_remove(name);
    }
    let output = command.output().unwrap();
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}
