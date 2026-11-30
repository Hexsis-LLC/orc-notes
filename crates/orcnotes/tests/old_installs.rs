//! An `ornotes` binary or skill copy left from before the rename to Orc Notes
//! refuses writes with LEGACY_INSTALL_FOUND, naming the exact command that
//! removes each, and never blocks reads or the `skills` commands (rename
//! track FR-008, NFR-004, AC-009).

mod support;

use orcnotes_core::names::legacy;
use std::path::{Path, PathBuf};
use support::Env;

/// An old installed skill copy's last line, as OR Notes 0.2 wrote it.
const OLD_MARKER: &str = "<!-- ornotes-skill-version: 0.2.0 content: abc123 -->\n";

fn write_executable(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn write_skill(folder: &Path, marked: bool) {
    std::fs::create_dir_all(folder).unwrap();
    let text = if marked {
        format!("---\nname: ornotes\n---\n\nThe old skill.\n{OLD_MARKER}")
    } else {
        "---\nname: ornotes\n---\n\nSomeone else's skill.\n".to_owned()
    };
    std::fs::write(folder.join("SKILL.md"), text).unwrap();
}

fn old_binary(env: &Env) -> PathBuf {
    env.bin.join(legacy::CLI)
}

fn old_global_skill(env: &Env) -> PathBuf {
    env.claude.join("skills").join(legacy::SKILL)
}

fn old_project_skill(env: &Env) -> PathBuf {
    env.repo.join(".claude/skills").join(legacy::SKILL)
}

/// The baseline session `s1`, then the three leftovers.
fn with_leftovers() -> Env {
    let env = Env::with_session();
    write_executable(&old_binary(&env));
    write_skill(&old_global_skill(&env), true);
    write_skill(&old_project_skill(&env), true);
    env
}

fn add_entry(env: &Env) -> serde_json::Value {
    env.json(&[
        "--session",
        "s1",
        "entry",
        "add",
        "Ship it",
        "--workflow",
        "work",
        "--status",
        "todo",
    ])
}

mod given_an_old_binary_and_old_skill_copies {
    use super::*;

    mod when_a_write_runs {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = with_leftovers();
            let refused = add_entry(&env);
            (env, refused)
        }

        #[test]
        fn then_it_is_refused_as_a_legacy_install() {
            let (_env, refused) = act();
            assert_eq!(refused["error"]["code"], "LEGACY_INSTALL_FOUND");
        }

        #[test]
        fn then_the_details_list_each_leftover() {
            let (env, refused) = act();
            let paths: Vec<&str> = refused["error"]["details"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| item["path"].as_str().unwrap())
                .collect();
            for leftover in [
                old_binary(&env),
                old_global_skill(&env),
                old_project_skill(&env),
            ] {
                let leftover = leftover.canonicalize().unwrap();
                let listed: Vec<PathBuf> = paths
                    .iter()
                    .map(|path| Path::new(path).canonicalize().unwrap())
                    .collect();
                assert!(
                    listed.contains(&leftover),
                    "{} not in {paths:?}",
                    leftover.display()
                );
            }
        }
    }

    #[test]
    fn when_a_read_runs_then_it_succeeds() {
        let env = with_leftovers();
        assert_eq!(env.run(&["session", "list"]).code, 0);
    }

    #[test]
    fn when_the_skills_status_runs_then_it_succeeds() {
        let env = with_leftovers();
        assert_eq!(env.run(&["skills", "status"]).code, 0);
    }

    // Running each backticked removal command, then retrying, succeeds.
    #[test]
    fn when_its_advice_is_followed_then_the_write_succeeds() {
        let env = with_leftovers();
        let refused = add_entry(&env);
        let message = refused["error"]["message"].as_str().unwrap();
        for advised in message.split('`').skip(1).step_by(2) {
            let status = std::process::Command::new("sh")
                .args(["-c", advised])
                .status()
                .unwrap();
            assert!(status.success(), "`{advised}` failed");
        }
        assert_eq!(add_entry(&env)["ok"], true);
    }
}

mod given_an_old_named_skill_folder_without_the_marker {
    use super::*;

    #[test]
    fn when_a_write_runs_then_it_isnt_refused_for_it() {
        let env = Env::with_session();
        write_skill(&old_global_skill(&env), false);
        assert_eq!(add_entry(&env)["ok"], true);
    }
}

mod given_the_old_cli_installed_by_task_install {
    use super::*;

    // `task install` put the old CLI in ~/.local/bin with `cargo install`, so
    // `cargo uninstall` removes it with its records.
    #[test]
    fn when_a_write_runs_then_the_advice_uninstalls_it_with_cargo() {
        let env = Env::with_session();
        let local_bin = env.home().join(".local/bin");
        write_executable(&local_bin.join(legacy::CLI));
        let mut command = env.command(&env.repo);
        command.env(
            "PATH",
            std::env::join_paths([env.bin.clone(), local_bin]).unwrap(),
        );
        let output = command
            .args([
                "--json",
                "--session",
                "s1",
                "entry",
                "add",
                "Ship it",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                "Write it",
                "--next-by",
                "agent",
            ])
            .output()
            .unwrap();
        let refused: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let expected = format!(
            "`cargo uninstall --root '{}' ornotes`",
            env.home().join(".local").display()
        );
        assert!(
            refused["error"]["message"]
                .as_str()
                .unwrap()
                .contains(&expected),
            "{refused}"
        );
    }
}

mod given_the_old_cli_installed_under_asdfs_rust {
    use super::*;

    // Before `task install`, the old CLI was installed with `cargo install`
    // under an asdf Rust, which leaves a shim `asdf reshim rust` recreates;
    // the advice removes the binary behind it, then the shim.
    #[test]
    fn when_a_write_runs_then_the_advice_uninstalls_it_from_that_rust_and_reshims() {
        let env = Env::with_session();
        let asdf = env.root.path().join("asdf");
        let shims = asdf.join("shims");
        write_executable(&shims.join(legacy::CLI));
        let rust = asdf.join("installs/rust/1.99.0");
        write_executable(&rust.join("bin").join(legacy::CLI));
        let mut command = env.command(&env.repo);
        command.env("ASDF_DATA_DIR", &asdf).env(
            "PATH",
            std::env::join_paths([shims, env.bin.clone()]).unwrap(),
        );
        let output = command
            .args([
                "--json",
                "--session",
                "s1",
                "entry",
                "add",
                "Ship it",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                "Write it",
                "--next-by",
                "agent",
            ])
            .output()
            .unwrap();
        let refused: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(
            message.contains(&format!(
                "`asdf exec cargo uninstall --root '{}' ornotes`",
                rust.display()
            )) && message.contains("`asdf reshim rust`"),
            "{message}"
        );
    }
}
