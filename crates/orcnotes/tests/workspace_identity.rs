mod support;

use std::path::PathBuf;
use support::Env;

/// A folder holding a repository (a `.git` folder) at `<name>/repo`, so its
/// default workspace name is `repo`, like the environment's repository.
fn another_repo_named_repo(env: &Env, name: &str) -> PathBuf {
    let dir = env.root.path().join(name).join("repo");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    dir
}

mod given_a_repository_whose_workspace_is_repo {
    use super::*;

    /// Also creates the workspace beta outside any repository.
    fn setup() -> Env {
        let env = Env::with_session();
        let run = env.run_with(&env.outside(), &["--workspace", "beta", "init"], &[]);
        assert_eq!(run.code, 0, "{}", run.stderr);
        env
    }

    mod when_a_command_names_another_workspace_inside_it {
        use super::*;

        fn act() -> serde_json::Value {
            setup().json(&["--workspace", "beta", "entry", "list"])
        }

        #[test]
        fn then_it_is_refused_as_a_mismatch() {
            assert_eq!(act()["error"]["code"], "WORKSPACE_MISMATCH");
        }

        #[test]
        fn then_the_refusal_names_both_workspaces() {
            let message = act()["error"]["message"].as_str().unwrap().to_owned();
            assert!(
                message.contains("'repo'") && message.contains("'beta'"),
                "{message}"
            );
        }
    }

    #[test]
    fn when_a_command_names_its_own_workspace_inside_it_then_it_succeeds() {
        let env = setup();

        let run = env.run(&["--workspace", "repo", "entry", "list"]);

        assert_eq!(run.code, 0, "{}", run.stderr);
    }

    mod when_another_repository_with_the_same_folder_name_is_initialised {
        use super::*;

        fn act() -> (Env, PathBuf, serde_json::Value) {
            let env = setup();
            let other = another_repo_named_repo(&env, "elsewhere");
            let envelope = env.run_with(&other, &["--json", "init"], &[]).json();
            (env, other, envelope)
        }

        #[test]
        fn then_it_is_refused_as_a_taken_name() {
            assert_eq!(act().2["error"]["code"], "WORKSPACE_NAME_TAKEN");
        }

        #[test]
        fn then_the_refusal_says_to_pass_a_name() {
            let message = act().2["error"]["message"].as_str().unwrap().to_owned();
            assert!(message.contains("--name"), "{message}");
        }

        #[test]
        fn then_it_has_no_workspace() {
            let (env, other, _) = act();
            let envelope = env
                .run_with(&other, &["--json", "workspace", "show"], &[])
                .json();
            assert_eq!(envelope["error"]["code"], "WORKSPACE_NOT_INITIALISED");
        }
    }

    #[test]
    fn when_another_repository_with_the_same_folder_name_is_initialised_with_a_name_then_it_has_that_name()
     {
        let env = setup();
        let other = another_repo_named_repo(&env, "elsewhere");

        let envelope = env
            .run_with(&other, &["--json", "init", "--name", "repo-b"], &[])
            .json();

        assert_eq!(envelope["data"]["workspace"]["name"], "repo-b");
    }

    #[test]
    fn when_one_of_its_entries_is_shown_by_reference_from_outside_any_repository_then_it_is_shown()
    {
        let env = setup();
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);

        let run = env.run_with(
            &env.outside(),
            &["--json", "show", "orcnotes://repo/entry/e1"],
            &[],
        );

        assert_eq!(run.json()["data"]["entry"]["id"], "e1");
    }

    #[test]
    fn when_one_of_its_entries_is_shown_by_reference_from_another_repository_then_it_is_shown() {
        let env = setup();
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        let other = another_repo_named_repo(&env, "other");
        env.run_with(&other, &["init", "--name", "other"], &[]);

        let run = env.run_with(&other, &["--json", "show", "orcnotes://repo/entry/e1"], &[]);

        assert_eq!(run.json()["data"]["entry"]["id"], "e1");
    }
}

#[cfg(unix)]
mod given_a_folder_whose_git_is_a_symlink_that_doesnt_resolve {
    use super::*;

    #[test]
    fn when_a_command_runs_in_it_then_it_is_refused_as_an_invalid_git_layout() {
        let env = Env::new();
        let broken = env.root.path().join("broken");
        std::fs::create_dir_all(&broken).unwrap();
        std::os::unix::fs::symlink(env.root.path().join("nowhere"), broken.join(".git")).unwrap();

        let envelope = env
            .run_with(&broken, &["--json", "session", "list"], &[])
            .json();

        assert_eq!(envelope["error"]["code"], "GIT_LAYOUT_INVALID");
    }
}

mod given_a_folder_whose_git_file_points_nowhere {
    use super::*;

    #[test]
    fn when_a_command_runs_in_it_then_it_is_refused_as_an_invalid_git_layout() {
        let env = Env::new();
        let broken = env.root.path().join("broken");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join(".git"), "gitdir: ../nowhere/.git\n").unwrap();

        let envelope = env
            .run_with(&broken, &["--json", "session", "list"], &[])
            .json();

        assert_eq!(envelope["error"]["code"], "GIT_LAYOUT_INVALID");
    }
}
