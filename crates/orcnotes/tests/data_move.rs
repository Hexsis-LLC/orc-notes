//! The CLI moves the data folder from before the rename once, says so, and
//! refuses when both folders hold a database (rename track FR-004, FR-005,
//! AC-004, AC-006). Every run here has `HOME` inside its temporary root and
//! no `ORCNOTES_DATA_DIR`, so the CLI resolves the data folder as an installed
//! one does, but under that root.
//!
//! Unix only: these runs leave `ORCNOTES_DATA_DIR` unset, and on Windows the
//! app-data folder ignores `HOME`, so they would reach the real one.

#![cfg(unix)]

mod support;

use orcnotes_core::names::{self, legacy};
use serde_json::Value;
use std::path::{Path, PathBuf};
use support::{Env, Run};

fn run(env: &Env, args: &[&str]) -> Run {
    let output = env
        .command_with_home(&env.repo)
        .args(args)
        .output()
        .unwrap();
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

fn old_folder(env: &Env) -> PathBuf {
    env.app_data().join(legacy::IDENTIFIER)
}

fn new_folder(env: &Env) -> PathBuf {
    env.app_data().join(names::IDENTIFIER)
}

/// Fails the test when `path` isn't inside the test's temporary root, so no
/// run can have reached the real data folder (NFR-001).
fn assert_inside_root(env: &Env, path: &Path) {
    assert!(
        path.starts_with(env.root.path()),
        "{} is outside the test's temporary root",
        path.display()
    );
}

/// An environment whose old data folder holds a database with the baseline
/// workspace `repo`: made in a folder of its own, then put where OR Notes
/// kept it, under the old file name.
fn with_old_folder() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    std::fs::create_dir_all(env.app_data()).unwrap();
    std::fs::rename(&env.data, old_folder(&env)).unwrap();
    std::fs::rename(
        old_folder(&env).join(names::DATABASE_FILE),
        old_folder(&env).join(legacy::DATABASE_FILE),
    )
    .unwrap();
    env
}

mod given_an_old_data_folder {
    use super::*;

    mod when_the_first_command_runs {
        use super::*;

        fn act() -> (Env, Run) {
            let env = with_old_folder();
            let run = run(&env, &["--json", "workspace", "list"]);
            (env, run)
        }

        #[test]
        fn then_it_succeeds() {
            let (_env, run) = act();
            assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        }

        #[test]
        fn then_the_envelope_reports_the_new_folder() {
            let (env, run) = act();
            let moved = &run.json()["data_moved"];
            assert_inside_root(&env, Path::new(moved["to"].as_str().unwrap()));
            assert_eq!(moved["to"], new_folder(&env).to_string_lossy().as_ref());
        }

        #[test]
        fn then_the_envelope_names_the_backup() {
            let (env, run) = act();
            let backup = PathBuf::from(run.json()["data_moved"]["backup"].as_str().unwrap());
            assert_inside_root(&env, &backup);
            assert!(backup.join(legacy::DATABASE_FILE).is_file());
        }

        #[test]
        fn then_the_workspace_came_along() {
            let (_env, run) = act();
            let envelope = run.json();
            let names: Vec<&str> = envelope["data"]["workspaces"]
                .as_array()
                .unwrap()
                .iter()
                .map(|workspace| workspace["name"].as_str().unwrap())
                .collect();
            assert!(names.contains(&"repo"), "{names:?}");
        }

        #[test]
        fn then_a_second_command_reports_no_move() {
            let (env, _) = act();
            let again = run(&env, &["--json", "workspace", "list"]);
            assert_eq!(again.json()["data_moved"], Value::Null);
        }
    }

    #[test]
    fn when_the_first_command_runs_in_text_then_it_prints_one_notice_naming_the_new_folder() {
        let env = with_old_folder();
        let run = run(&env, &["workspace", "list"]);
        let notices: Vec<&str> = run
            .stdout
            .lines()
            .filter(|line| line.starts_with("notice:"))
            .collect();
        assert_eq!(notices.len(), 1, "{}", run.stdout);
        assert!(notices[0].contains(&new_folder(&env).display().to_string()));
    }
}

/// A command that starts as the move fails: its message and its last line
/// both say that nothing was changed, where the move knows it, or neither
/// does (agent-paper-cuts FR-010).
mod given_an_old_data_folder_whose_move_fails {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn when_it_fails_before_its_commit_then_each_command_says_nothing_was_changed_in_both() {
        let env = with_old_folder();
        let set = |mode| {
            let mode = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(env.app_data(), mode).unwrap();
        };
        set(0o500);
        let said = said_by_each(&env);
        set(0o700);
        assert_eq!(said, each("DATA_MOVE_FAILED", true));
    }

    #[test]
    fn when_it_fails_after_its_commit_then_no_command_says_it_in_either() {
        let env = with_old_folder();
        let kept = old_folder(&env).join("kept.txt");
        std::fs::write(&kept, "Mine.").unwrap();
        std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(said_by_each(&env), each("DATA_MOVE_FAILED", false));
    }

    #[test]
    fn when_both_folders_hold_a_database_then_each_command_says_it_in_both() {
        let env = with_both();
        assert_eq!(said_by_each(&env), each("DATA_FOLDERS_CONFLICT", true));
    }

    /// Each of them refused with `code`, saying it in both places or neither.
    fn each(code: &str, says: bool) -> [(String, bool, bool); 3] {
        [(); 3].map(|()| (code.to_owned(), says, says))
    }

    /// For a skills, a sync, and an ordinary command, the code it's refused
    /// with, and whether its message and its last line say that nothing was
    /// changed.
    fn said_by_each(env: &Env) -> [(String, bool, bool); 3] {
        [
            &["skills", "status"][..],
            &["sync", "status"],
            &["workspace", "list"],
        ]
        .map(|args| {
            let refused = run(env, args).stderr;
            let (message, last) = refused.trim_end().rsplit_once('\n').unwrap();
            let code = last.trim_start_matches("REFUSED ");
            let code = code.split(['.', ':']).next().unwrap();
            let says = |text: &str| text.contains("nothing was changed");
            assert!(message.matches("nothing").count() <= 1, "{message}");
            (code.to_owned(), says(message), says(last))
        })
    }
}

mod given_both_folders_hold_a_database {
    use super::*;

    #[test]
    fn when_a_command_runs_then_it_is_refused_as_a_conflict() {
        let env = with_both();
        let refused = run(&env, &["--json", "workspace", "list"]);
        assert_eq!(refused.json()["error"]["code"], "DATA_FOLDERS_CONFLICT");
    }

    // The advice's first way out keeps the new folder; following it exactly
    // makes the next command succeed (NFR-004).
    #[test]
    fn when_the_advice_to_keep_the_new_folder_is_followed_then_the_command_succeeds() {
        let env = with_both();
        let refused = run(&env, &["--json", "workspace", "list"]).json();
        let keep_new = refused["error"]["details"]["keep_new"].as_str().unwrap();
        assert!(
            refused["error"]["message"]
                .as_str()
                .unwrap()
                .contains(&format!("`{keep_new}`"))
        );
        let status = std::process::Command::new("sh")
            .args(["-c", keep_new])
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(run(&env, &["workspace", "list"]).code, 0);
    }

    // Keeping the new folder leaves a plain file at the old path too, so an
    // old binary stops there instead of starting an empty database (#51).
    #[test]
    fn when_the_advice_to_keep_the_new_folder_is_followed_then_the_old_path_holds_a_plain_file() {
        let env = with_both();
        let refused = run(&env, &["--json", "workspace", "list"]).json();
        let keep_new = refused["error"]["details"]["keep_new"].as_str().unwrap();
        let status = std::process::Command::new("sh")
            .args(["-c", keep_new])
            .status()
            .unwrap();
        assert!(status.success());
        assert!(old_folder(&env).is_file());
    }
}

// A machine that never had OR Notes, such as a new Linux install, has no old
// folder: the first command moves nothing and leaves only the new data
// folder in the app-data folder (release-arch-linux FR-004, AC-004).
mod given_no_old_data_folder {
    use super::*;

    mod when_the_first_command_runs {
        use super::*;

        fn act() -> (Env, Run) {
            let env = Env::new();
            let run = run(&env, &["--json", "init"]);
            (env, run)
        }

        #[test]
        fn then_the_envelope_reports_no_move() {
            let (_env, run) = act();
            let envelope: Value = serde_json::from_str(&run.stdout).unwrap();
            assert_eq!(envelope["data_moved"], Value::Null);
        }

        #[test]
        fn then_the_app_data_folder_holds_only_the_new_data_folder() {
            let (env, _run) = act();
            assert_inside_root(&env, &env.app_data());
            let names: Vec<_> = std::fs::read_dir(env.app_data())
                .unwrap()
                .map(|item| item.unwrap().file_name())
                .collect();
            assert_eq!(names, vec![std::ffi::OsString::from(names::IDENTIFIER)]);
        }
    }
}

/// [`with_old_folder`], whose new folder holds a database too.
fn with_both() -> Env {
    let env = with_old_folder();
    std::fs::create_dir_all(new_folder(&env)).unwrap();
    std::fs::copy(
        old_folder(&env).join(legacy::DATABASE_FILE),
        new_folder(&env).join(names::DATABASE_FILE),
    )
    .unwrap();
    env
}
