//! The skill gate (FR-006): every write is refused while the skill isn't
//! present, current, and not newer than the CLI; reads and the `skills`
//! commands still run.

mod support;

use serde_json::Value;
use std::path::{Path, PathBuf};
use support::{Env, Run};

mod given_no_copy_of_the_skill {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&["skills", "remove", "--all"]);
        env
    }

    mod when_a_write_runs {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = write(&env, &env.repo);
            (env, run)
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().1.code, 1);
        }

        #[test]
        fn then_it_is_refused_with_skill_missing() {
            assert_eq!(code(&act().1), "SKILL_MISSING");
        }

        #[test]
        fn then_nothing_is_written() {
            let (env, _) = act();
            assert!(log_lines(&env).is_empty());
        }
    }

    #[test]
    fn when_entry_list_runs_then_it_succeeds() {
        let env = setup();

        let run = env.run(&["entry", "list"]);

        assert_eq!(run.code, 0, "{}", run.stderr);
    }

    #[test]
    fn when_the_skill_is_installed_then_it_succeeds() {
        let env = setup();

        let run = env.run(&["skills", "install", "--harness", "claude-code"]);

        assert_eq!(run.code, 0, "{}", run.stderr);
    }
}

// A per-project copy that is current stands in for a missing global one.
mod given_a_current_project_copy_and_no_global_copy {
    use super::*;

    #[test]
    fn when_a_write_runs_then_it_succeeds() {
        let env = Env::with_session();
        let current = std::fs::read_to_string(global_path(&env)).unwrap();
        place(&project_path(&env.repo), &current);
        env.ok(&["skills", "remove", "--all"]);

        let run = write(&env, &env.repo);

        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}

// The order of refusals puts a missing copy first (ADR 0006).
mod given_no_global_copy_and_an_older_project_copy {
    use super::*;

    // A copy is there, so it isn't missing; the advice clears both at once.
    fn act() -> (Env, Run) {
        let env = Env::with_session();
        place(&project_path(&env.repo), &copy_at("0.0.1"));
        env.ok(&["skills", "remove", "--all"]);
        let run = write(&env, &env.repo);
        (env, run)
    }

    #[test]
    fn when_a_write_runs_then_it_is_refused_with_skill_project_copy_outdated() {
        assert_eq!(code(&act().1), "SKILL_PROJECT_COPY_OUTDATED");
    }

    #[test]
    fn when_a_write_runs_then_the_advice_is_to_remove_the_copy_and_install_the_skill() {
        let message = message(&act().1);
        assert!(
            message.contains(": remove it, run `orcnotes skills install --harness claude-code`"),
            "{message}"
        );
    }
}

// Someone else's file where the skill goes, such as one installed with
// `npx skills add`, has no marker (harness-agent-skills FR-024).
mod given_a_global_file_without_a_marker {
    use super::*;

    const FOREIGN: &str = "---\nname: orcnotes\n---\nSomeone else's.\n";

    fn setup() -> Env {
        let env = Env::with_session();
        place(&global_path(&env), FOREIGN);
        env
    }

    mod when_a_write_runs {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = write(&env, &env.repo);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_skill_foreign_copy() {
            assert_eq!(code(&act().1), "SKILL_FOREIGN_COPY");
        }

        #[test]
        fn then_the_file_is_unchanged() {
            let (env, _) = act();
            assert_eq!(read(&global_path(&env)), FOREIGN);
        }

        #[test]
        fn then_nothing_is_written() {
            let (env, _) = act();
            assert!(log_lines(&env).is_empty());
        }
    }

    #[test]
    fn when_a_read_runs_then_it_succeeds() {
        let env = setup();

        let run = env.run(&["entry", "list"]);

        assert_eq!(run.code, 0, "{}", run.stderr);
    }
}

// `npx skills add` links Claude Code's folder for a skill to the shared one,
// whose copy other harnesses read.
mod given_a_skill_folder_linked_to_a_file_without_a_marker {
    use super::*;

    const FOREIGN: &str = "---\nname: orcnotes\n---\nSomeone else's.\n";

    fn setup() -> (Env, PathBuf) {
        let env = Env::with_session();
        let shared = env.home().join(".agents").join("skills").join("orcnotes");
        place(&shared.join("SKILL.md"), FOREIGN);
        let folder = global_path(&env).parent().unwrap().to_path_buf();
        std::fs::remove_dir_all(&folder).unwrap();
        support::link_folder(&shared, &folder);
        (env, shared.join("SKILL.md"))
    }

    #[test]
    fn when_a_write_runs_then_the_refusal_names_the_link() {
        let (env, _) = setup();
        let error = write(&env, &env.repo).json()["error"].clone();
        let link = global_path(&env).parent().unwrap().display().to_string();
        assert_eq!(
            (
                &error["code"],
                &error["details"]["link"],
                error["message"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("remove that link, {link}, "))
            ),
            (&Value::from("SKILL_FOREIGN_COPY"), &Value::from(link), true),
            "{error}"
        );
    }

    mod when_the_refusals_advice_is_followed {
        use super::*;

        /// Removes the link the refusal names, then runs the command it gives.
        fn act() -> (Env, PathBuf, Run) {
            let (env, shared) = setup();
            let error = write(&env, &env.repo).json()["error"].clone();
            let link = error["details"]["link"].as_str().expect("it names a link");
            support::remove_link(Path::new(link));
            let command = error["message"].as_str().unwrap().split('`').nth(1);
            let words = support::shell_words(command.unwrap());
            let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
            let run = env.run(&args);
            (env, shared, run)
        }

        #[test]
        fn then_the_skill_is_installed() {
            let (_env, _, run) = act();
            assert_eq!(run.code, 0, "{}", run.stderr);
        }

        #[test]
        fn then_the_file_the_link_led_to_is_kept() {
            let (_env, shared, _) = act();
            assert_eq!(read(&shared), FOREIGN);
        }
    }
}

mod given_a_global_copy_newer_than_the_cli {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        place(&global_path(&env), &copy_at(NEWER));
        env
    }

    mod when_a_write_runs {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = write(&env, &env.repo);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_skill_newer_than_cli() {
            assert_eq!(code(&act().1), "SKILL_NEWER_THAN_CLI");
        }

        #[test]
        fn then_the_message_says_how_users_get_the_newest_release() {
            let message = message(&act().1);
            assert!(message.contains(&newest_release_advice()), "{message}");
        }

        #[test]
        fn then_the_copy_is_unchanged() {
            let (env, _) = act();
            assert_eq!(read(&global_path(&env)), copy_at(NEWER));
        }
    }

    #[test]
    fn when_its_status_is_read_in_text_mode_then_it_says_how_users_get_the_newest_release() {
        let env = setup();

        let run = env.ok(&["skills", "status"]);

        assert!(
            run.stdout.contains(&newest_release_advice()),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_its_status_is_read_in_text_mode_then_it_says_the_copy_is_newer_than_the_cli() {
        let env = setup();

        let run = env.ok(&["skills", "status"]);

        assert!(
            run.stdout
                .contains("- Claude Code: newer than this CLI (9.9.9), at "),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_a_read_runs_then_the_copy_is_unchanged() {
        let env = setup();

        env.ok(&["entry", "list"]);

        assert_eq!(read(&global_path(&env)), copy_at(NEWER));
    }

    mod when_the_skill_is_installed {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&["--json", "skills", "install", "--harness", "claude-code"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_skill_newer_than_cli() {
            assert_eq!(code(&act().1), "SKILL_NEWER_THAN_CLI");
        }

        #[test]
        fn then_the_message_says_how_users_get_the_newest_release() {
            let message = message(&act().1);
            assert!(message.contains(&newest_release_advice()), "{message}");
        }

        #[test]
        fn then_the_copy_is_unchanged() {
            let (env, _) = act();
            assert_eq!(read(&global_path(&env)), copy_at(NEWER));
        }
    }
}

// On a Debian or Fedora system, a skill copy newer than the CLI says to install
// the newest `.deb` or `.rpm` (release-deb-rpm FR-007, AC-007).
#[cfg(target_os = "linux")]
mod given_a_global_copy_newer_than_the_cli_on_debian_or_fedora {
    use super::*;
    use orcnotes_core::updates::{LinuxFamily, linux_newest_release_advice};

    /// The `SKILL_NEWER_THAN_CLI` refusal's message on a system whose
    /// os-release file is `os_release`.
    fn act(os_release: &str) -> String {
        let env = Env::with_session();
        place(&global_path(&env), &copy_at(NEWER));
        let file = env.root.path().join("os-release");
        std::fs::write(&file, os_release).unwrap();
        let run = env.run_with(
            &env.repo,
            &["--json", "--session", "s1", "log", "add", "A line."],
            &[("ORCNOTES_TEST_OS_RELEASE", file.to_str().unwrap())],
        );
        message(&run)
    }

    #[test]
    fn when_debian_runs_a_write_then_it_says_to_install_the_newest_deb() {
        let message = act("ID=debian\n");
        assert!(
            message.contains(&linux_newest_release_advice(LinuxFamily::Debian)),
            "{message}"
        );
    }

    #[test]
    fn when_fedora_runs_a_write_then_it_says_to_install_the_newest_rpm() {
        let message = act("ID=fedora\n");
        assert!(
            message.contains(&linux_newest_release_advice(LinuxFamily::Fedora)),
            "{message}"
        );
    }
}

mod given_an_older_project_copy {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        place(&project_path(&env.repo), &copy_at("0.0.1"));
        env
    }

    mod when_a_write_runs {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = write(&env, &env.repo);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_skill_project_copy_outdated() {
            assert_eq!(code(&act().1), "SKILL_PROJECT_COPY_OUTDATED");
        }

        #[test]
        fn then_the_message_names_the_copy() {
            let (env, run) = act();
            let path = project_path(&orcnotes_core::detect::canonical(&env.repo).unwrap());
            assert!(
                message(&run).contains(&path.display().to_string()),
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_nothing_is_written() {
            let (env, _) = act();
            assert!(log_lines(&env).is_empty());
        }
    }

    #[test]
    fn when_a_read_runs_then_it_succeeds() {
        let env = setup();

        let run = env.run(&["entry", "list"]);

        assert_eq!(run.code, 0, "{}", run.stderr);
    }
}

mod given_a_project_copy_newer_than_the_cli {
    use super::*;

    #[test]
    fn when_a_write_runs_then_it_is_refused_with_skill_newer_than_cli() {
        let env = Env::with_session();
        place(&project_path(&env.repo), &copy_at(NEWER));

        let run = write(&env, &env.repo);

        assert_eq!(code(&run), "SKILL_NEWER_THAN_CLI");
    }
}

// The CLI checks the copies in the worktree it runs in and in the main
// worktree, which may differ.
mod given_a_linked_worktree {
    use super::*;

    /// A real repository at `main` with a session, and a linked worktree of
    /// it at `linked`.
    fn setup() -> (Env, PathBuf, PathBuf) {
        let env = Env::new();
        let main = env.root.path().join("main");
        let linked = env.root.path().join("linked");
        std::fs::create_dir_all(&main).unwrap();
        git(&main, &["init", "-q"]);
        git(&main, &["commit", "-q", "--allow-empty", "-m", "start"]);
        git(
            &main,
            &[
                "worktree",
                "add",
                "-q",
                linked.to_str().unwrap(),
                "-b",
                "side",
            ],
        );
        let ok = |args: &[&str]| {
            let run = env.run_with(&main, args, &[]);
            assert_eq!(run.code, 0, "{args:?}: {}", run.stderr);
        };
        ok(&["init"]);
        ok(&["session", "start", "s1", "--harness", "claude-code"]);
        (env, main, linked)
    }

    #[test]
    fn when_a_write_runs_in_it_with_an_older_copy_in_the_main_worktree_then_it_is_refused_with_skill_project_copy_outdated()
     {
        let (env, main, linked) = setup();
        place(&project_path(&main), &copy_at("0.0.1"));

        let run = write(&env, &linked);

        assert_eq!(code(&run), "SKILL_PROJECT_COPY_OUTDATED");
    }

    #[test]
    fn when_a_write_runs_in_it_with_an_older_copy_in_it_then_it_is_refused_with_skill_project_copy_outdated()
     {
        let (env, _, linked) = setup();
        place(&project_path(&linked), &copy_at("0.0.1"));

        let run = write(&env, &linked);

        assert_eq!(code(&run), "SKILL_PROJECT_COPY_OUTDATED");
    }
}

#[cfg(unix)]
mod given_an_out_of_date_global_copy_that_cannot_be_rewritten {
    use super::*;

    /// The skill folder links to a checkout holding an older copy, and Orc
    /// Notes won't write through a symbolic link.
    fn setup() -> Env {
        let env = Env::with_session();
        let target = env.root.path().join("checkout");
        place(&target.join("SKILL.md"), &copy_at("0.0.1"));
        let folder = global_path(&env).parent().unwrap().to_path_buf();
        std::fs::remove_dir_all(&folder).unwrap();
        std::os::unix::fs::symlink(&target, &folder).unwrap();
        env
    }

    mod when_a_write_runs {
        use super::*;

        fn act() -> Run {
            let env = setup();
            write(&env, &env.repo)
        }

        #[test]
        fn then_it_is_refused_with_skill_refresh_failed() {
            assert_eq!(code(&act()), "SKILL_REFRESH_FAILED");
        }

        #[test]
        fn then_the_message_names_the_cause() {
            let run = act();
            assert!(message(&run).contains("symbolic link"), "{}", run.stdout);
        }
    }

    #[test]
    fn when_a_read_runs_then_it_succeeds() {
        let env = setup();

        let run = env.run(&["entry", "list"]);

        assert_eq!(run.code, 0, "{}", run.stderr);
    }
}

mod given_a_global_copy_that_cannot_be_read {
    use super::*;

    /// The installed path is a folder, so reading it as a file fails.
    #[test]
    fn when_a_write_runs_then_it_is_refused_with_skill_refresh_failed() {
        let env = Env::with_session();
        std::fs::remove_file(global_path(&env)).unwrap();
        std::fs::create_dir_all(global_path(&env)).unwrap();

        let run = write(&env, &env.repo);

        assert_eq!(code(&run), "SKILL_REFRESH_FAILED");
    }
}

/// A version newer than any CLI this test runs against.
const NEWER: &str = "9.9.9 content: 0000000000000000";

/// How users get the newest Orc Notes on the platform the tests run on.
fn newest_release_advice() -> String {
    orcnotes_core::updates::newest_release_advice(orcnotes_core::updates::DELIVERY)
}

/// Writes a line in the session log of `s1`, a write that every test
/// environment allows, from `dir`.
fn write(env: &Env, dir: &Path) -> Run {
    env.run_with(
        dir,
        &["--json", "--session", "s1", "log", "add", "A line."],
        &[],
    )
}

fn log_lines(env: &Env) -> Vec<Value> {
    env.json(&["log"])["data"]["log_lines"]
        .as_array()
        .unwrap()
        .clone()
}

fn code(run: &Run) -> String {
    run.json()["error"]["code"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn message(run: &Run) -> String {
    run.json()["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn global_path(env: &Env) -> PathBuf {
    env.claude.join("skills").join("orcnotes").join("SKILL.md")
}

fn project_path(root: &Path) -> PathBuf {
    root.join(".claude")
        .join("skills")
        .join("orcnotes")
        .join("SKILL.md")
}

fn place(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// A copy whose marker names `marker`: a version, optionally followed by
/// ` content: <hash>`.
fn copy_at(marker: &str) -> String {
    format!(
        "---\nname: orcnotes\ndescription: Another skill.\n---\nAnother body.\n<!-- orcnotes-skill-version: {marker} -->\n"
    )
}

/// Runs `git` in `dir`, panicking when it fails.
fn git(dir: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=Orc Notes Tests",
            "-c",
            "user.email=tests@example.invalid",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
