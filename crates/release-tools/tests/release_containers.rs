//! The two scripts the release workflow runs containers with:
//! scripts/release/release-tools-in-container.sh, which keeps a program built
//! from dependencies away from the updater's key, and
//! scripts/release/build-linux-in-container.sh, which builds the Linux release
//! on GitHub's runner. A stand-in `docker` records its arguments, one per
//! line.
//!
//! Not on Windows, where Git Bash finds the stand-in only through how it
//! happens to read a `PATH` joined with `:`. Were it missed, the real one
//! would download an image and start a container.
#![cfg(not(windows))]

mod support;

use support::{Run, Sandbox, run, script};

/// A stand-in `docker` first on `PATH`, which records what `docker run` got.
fn sandbox() -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.answer(
        "bin/docker",
        "#!/bin/sh\n[ \"$1\" = run ] || exit 0\nprintf '%s\\n' \"$@\" >\"$STAND_IN_DIR/docker-run\"\n",
    );
    let made = std::process::Command::new("chmod")
        .arg("+x")
        .arg(sandbox.path().join("bin/docker"))
        .status()
        .unwrap();
    assert!(made.success());
    sandbox
}

fn act(sandbox: &Sandbox, name: &str, args: &[&str], env: &[(&str, &str)]) -> Run {
    let mut command = sandbox.command(&script(name), args);
    command.current_dir(support::ROOT).env(
        "PATH",
        format!(
            "{}:{}",
            sandbox.path().join("bin").display(),
            std::env::var("PATH").unwrap()
        ),
    );
    for (name, value) in env {
        command.env(name, value);
    }
    run(command)
}

/// What `docker run` got, one argument per line.
fn docker_run(sandbox: &Sandbox) -> String {
    std::fs::read_to_string(sandbox.path().join("docker-run")).unwrap_or_default()
}

mod given_a_built_release_tools {
    use super::*;

    fn docker_got() -> String {
        let sandbox = sandbox();
        let result = act(
            &sandbox,
            "release-tools-in-container.sh",
            &["version"],
            &[("RELEASE_TOOLS_BINARY", "/tools/release-tools")],
        );
        assert!(result.success, "{}", result.stderr);
        docker_run(&sandbox)
    }

    #[test]
    fn when_it_runs_then_it_has_no_network_and_no_write_access() {
        let got = docker_got();
        assert!(
            got.contains("--network\nnone\n") && got.contains("--read-only\n"),
            "{got}"
        );
        let mounts: Vec<&str> = got
            .lines()
            .skip_while(|argument| *argument != "--volume")
            .skip(1)
            .step_by(2)
            .take(1)
            .collect();
        assert_eq!(got.matches("--volume\n").count(), 1, "{got}");
        assert!(mounts[0].ends_with(":ro"), "{got}");
    }

    #[test]
    fn when_it_runs_then_nothing_of_the_jobs_environment_reaches_it() {
        assert!(!docker_got().contains("--env"));
    }

    #[test]
    fn when_it_runs_then_it_gets_the_scripts_arguments() {
        assert!(docker_got().ends_with("/tools/release-tools\nversion\n"));
    }
}

// The script reads the Docker socket's group with GNU stat.
#[cfg(target_os = "linux")]
mod given_a_linux_machine_with_docker {
    use super::*;

    fn docker_got(env: &[(&str, &str)]) -> String {
        let sandbox = sandbox();
        sandbox.answer("bin/asdf", "");
        let made = std::process::Command::new("chmod")
            .arg("+x")
            .arg(sandbox.path().join("bin/asdf"))
            .status()
            .unwrap();
        assert!(made.success());
        sandbox.answer("docker.sock", "");
        let socket = sandbox.path().join("docker.sock");
        let mut all = vec![("DOCKER_SOCKET", socket.to_str().unwrap())];
        all.extend_from_slice(env);
        let result = act(&sandbox, "build-linux-in-container.sh", &[], &all);
        assert!(result.success, "{}", result.stderr);
        docker_run(&sandbox)
    }

    // The containers that check the packages mount folders this one names, so
    // each must be at the same path on the machine.
    #[test]
    fn when_building_then_every_folder_is_mounted_at_its_own_path() {
        let got = docker_got(&[]);
        let mounts: Vec<&str> = got
            .lines()
            .zip(got.lines().skip(1))
            .filter(|(flag, _)| *flag == "--volume")
            .map(|(_, mount)| mount)
            .filter(|mount| !mount.ends_with("docker.sock"))
            .collect();
        assert!(!mounts.is_empty(), "{got}");
        for mount in mounts {
            let (here, there) = mount.split_once(':').unwrap();
            assert_eq!(here, there);
        }
    }

    // In the checkout, the store makes the build one of a changed tree, which
    // is never attached.
    #[test]
    fn when_building_then_pnpms_store_is_outside_the_checkout() {
        let got = docker_got(&[]);
        let store = got
            .lines()
            .find_map(|line| line.strip_prefix("pnpm_config_store_dir="))
            .unwrap();
        let root = std::fs::canonicalize(support::ROOT).unwrap();
        assert!(!std::path::Path::new(store).starts_with(root), "{store}");
    }

    #[test]
    fn when_building_a_dry_run_then_the_build_is_told() {
        assert!(docker_got(&[("RELEASE_DRY_RUN", "1")]).contains("--env\nRELEASE_DRY_RUN\n"));
    }
}
