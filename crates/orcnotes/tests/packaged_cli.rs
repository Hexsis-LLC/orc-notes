//! The package's CLI, `/usr/bin/orcnotes` on Linux, is the installed one.
//! When another `orcnotes` comes before it on PATH, such as a `task install`
//! copy, it refuses with `NOT_INSTALLED_CLI` and the command that removes
//! that one, never `task install` (release-arch-linux FR-005, AC-005).
//!
//! The built CLI stands in for the package's: a debug build takes the path
//! that counts as packaged from `ORCNOTES_TEST_PACKAGED_CLI`, so no test needs
//! a file in `/usr/bin`. Every run has `HOME` and `XDG_DATA_HOME` inside the
//! test's temporary root.

mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use support::{Env, Run, built_binary, link_file};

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
    }

    #[test]
    fn when_the_advice_is_run_then_the_packaged_cli_runs() {
        let machine = setup();
        let refused = run_packaged(&machine, &["--json", "skills", "status"]);
        let message = refused.json()["error"]["message"]
            .as_str()
            .unwrap()
            .to_owned();
        for command in backticked(&message) {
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
    let output = Command::new(&machine.packaged)
        .args(args)
        .current_dir(&machine.env.repo)
        .env("HOME", machine.env.home())
        .env("XDG_DATA_HOME", machine.env.app_data())
        .env("PATH", path)
        .env("ORCNOTES_TEST_PACKAGED_CLI", &machine.packaged)
        .env_remove("ORCNOTES_DATA_DIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .output()
        .unwrap();
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

/// Each backticked command in `message`, in order.
fn backticked(message: &str) -> Vec<String> {
    message
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|text| text.starts_with("rm ") || text.starts_with("cargo "))
        .map(str::to_owned)
        .collect()
}

fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}
