mod support;

use std::path::Path;
use support::Env;

mod given_a_new_repository {
    use super::*;

    mod when_it_is_initialised {
        use super::*;

        fn act() -> (Env, serde_json::Value) {
            let env = Env::new();
            let envelope = env.json(&["init"]);
            (env, envelope)
        }

        #[test]
        fn then_the_database_is_created_in_the_data_folder() {
            let (env, _) = act();
            assert!(env.data.join("orcnotes.db").is_file());
        }

        #[test]
        fn then_nothing_is_written_into_the_repository() {
            let (env, _) = act();
            let names: Vec<String> = std::fs::read_dir(&env.repo)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            assert_eq!(names, vec![".git"]);
        }

        #[test]
        fn then_the_workspace_is_named_after_the_folder() {
            let (_, envelope) = act();
            assert_eq!(envelope["data"]["workspace"]["name"], "repo");
        }

        #[test]
        fn then_it_has_the_baseline_workflows() {
            let (env, _) = act();
            let view = env.json(&["instructions", "--harness", "claude-code"]);
            let names: Vec<&str> = view["data"]["workflows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|w| w["name"].as_str().unwrap())
                .collect();
            assert_eq!(names, vec!["work", "question", "check"]);
        }
    }

    mod when_it_is_initialised_twice {
        use super::*;

        fn act() -> (Env, support::Run) {
            let env = Env::new();
            env.ok(&["init"]);
            let run = env.run(&["--json", "init"]);
            (env, run)
        }

        #[test]
        fn then_the_second_init_exits_1_as_existing() {
            let (_, run) = act();
            assert_eq!(
                (run.code, run.json()["error"]["code"].clone()),
                (1, "WORKSPACE_EXISTS".into())
            );
        }

        #[test]
        fn then_there_is_still_one_workspace() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["workspace", "list"])["data"]["workspaces"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
        }
    }

    #[test]
    fn when_it_is_initialised_empty_then_it_has_no_workflows() {
        let env = Env::new();
        env.ok(&["init", "--empty"]);

        let view = env.json(&["instructions", "--harness", "claude-code"]);

        assert!(view["data"]["workflows"].as_array().unwrap().is_empty());
    }

    #[test]
    fn when_a_command_needs_its_workspace_before_init_then_it_says_to_run_init() {
        let env = Env::new();

        let run = env.run(&["--json", "workspace", "show"]);

        assert_eq!(run.json()["error"]["code"], "WORKSPACE_NOT_INITIALISED");
    }
}

mod given_a_workspace_with_a_custom_workflow_and_instruction {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "instructions",
            "add",
            "Review often.",
            "--layer",
            "workspace",
            "--cadence",
            "start",
        ]);
        env
    }

    mod when_another_repository_is_initialised_from_it {
        use super::*;

        fn act() -> (Env, std::path::PathBuf) {
            let env = setup();
            let other = env.root.path().join("other");
            std::fs::create_dir_all(other.join(".git")).unwrap();
            let run = env.run_with(&other, &["init", "--from", "repo"], &[]);
            assert_eq!(run.code, 0, "{}", run.stderr);
            (env, other)
        }

        #[test]
        fn then_it_has_the_copied_instruction() {
            let (env, other) = act();
            let view = env
                .run_with(
                    &other,
                    &["--json", "instructions", "--harness", "claude-code"],
                    &[],
                )
                .json();
            let texts: Vec<&str> = view["data"]["workspace"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["text"].as_str().unwrap())
                .collect();
            assert!(texts.contains(&"Review often."));
        }

        #[test]
        fn then_it_has_none_of_the_sessions() {
            let (env, other) = act();
            let sessions = env
                .run_with(&other, &["--json", "session", "list", "--all"], &[])
                .json();
            assert!(sessions["data"]["sessions"].as_array().unwrap().is_empty());
        }
    }
}

mod given_a_repository_with_a_linked_worktree {
    use super::*;

    #[test]
    fn when_the_workspace_is_shown_in_each_worktree_then_both_report_the_same_workspace() {
        let env = Env::new();
        let main = env.root.path().join("main");
        git(env.root.path(), &["init", "-q", "main"]);
        git(&main, &["commit", "-q", "--allow-empty", "-m", "start"]);
        git(
            &main,
            &["worktree", "add", "-q", "../linked", "-b", "linked"],
        );
        env.run_with(&main, &["init"], &[]);

        let from_main = env
            .run_with(&main, &["--json", "workspace", "show"], &[])
            .json();
        let from_linked = env
            .run_with(
                &env.root.path().join("linked"),
                &["--json", "workspace", "show"],
                &[],
            )
            .json();

        assert_eq!(
            from_main["data"]["workspace"],
            from_linked["data"]["workspace"]
        );
    }
}

mod given_a_folder_outside_any_repository {
    use super::*;

    mod when_a_command_runs_without_a_workspace_name {
        use super::*;

        fn act() -> support::Run {
            let env = Env::new();
            env.run_with(&env.outside(), &["--json", "workspace", "show"], &[])
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().code, 1);
        }

        #[test]
        fn then_the_error_names_both_remedies() {
            let message = act().json()["error"]["message"]
                .as_str()
                .unwrap()
                .to_owned();
            assert!(message.contains("--workspace") && message.contains("orcnotes init"));
        }
    }

    #[test]
    fn when_a_command_runs_with_the_name_of_an_existing_workspace_then_it_succeeds() {
        let env = Env::new();
        env.ok(&["init"]);

        let run = env.run_with(
            &env.outside(),
            &["--workspace", "repo", "workspace", "show"],
            &[],
        );

        assert_eq!(run.code, 0);
    }

    #[test]
    fn when_a_named_workspace_is_initialised_there_then_it_has_no_repository() {
        let env = Env::new();

        let envelope = env
            .run_with(
                &env.outside(),
                &["--json", "--workspace", "notes", "init"],
                &[],
            )
            .json();

        assert_eq!(
            envelope["data"]["workspace"]["repo_root"],
            serde_json::Value::Null
        );
    }
}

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
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
