mod support;

use serde_json::Value;
use std::path::{Path, PathBuf};
use support::Env;

mod given_an_empty_claude_config_folder {
    use super::*;

    mod when_the_skill_is_installed {
        use super::*;

        fn act() -> (Env, Value) {
            let env = Env::without_skill();
            let envelope = env.json(&["skills", "install", "--harness", "claude-code"]);
            (env, envelope)
        }

        #[test]
        fn then_the_skill_file_is_written_in_the_claude_config_folder() {
            let (env, _) = act();
            assert!(installed_path(&env).is_file());
        }

        #[test]
        fn then_the_file_holds_the_repository_skill() {
            let (env, _) = act();
            assert!(installed(&env).starts_with(SKILL.trim_end()));
        }

        #[test]
        fn then_the_frontmatter_names_the_skill_orcnotes() {
            let (env, _) = act();
            assert!(frontmatter(&installed(&env)).contains(&"name: orcnotes"));
        }

        #[test]
        fn then_the_file_ends_with_a_marker_naming_the_cli_version() {
            let (env, _) = act();
            let text = installed(&env);
            let last = text.lines().last().unwrap_or_default();
            assert_eq!(marker_versions(last), vec![CLI_VERSION]);
        }

        #[test]
        fn then_the_marker_carries_a_content_hash() {
            let (env, _) = act();
            assert!(marker_hash(&installed(&env)).is_some_and(|hash| !hash.is_empty()));
        }

        #[test]
        fn then_the_data_reports_the_path() {
            let (env, envelope) = act();
            assert_eq!(
                envelope["data"]["folders"][0]["path"],
                installed_path(&env).display().to_string()
            );
        }

        #[test]
        fn then_the_data_reports_the_cli_version() {
            let (_, envelope) = act();
            assert_eq!(envelope["data"]["version"], CLI_VERSION);
        }

        #[test]
        fn then_no_database_is_created() {
            let (env, _) = act();
            assert!(!env.data.join("orcnotes.db").exists());
        }
    }

    #[test]
    fn when_the_skill_is_installed_in_text_mode_then_it_prints_the_path() {
        let env = Env::without_skill();

        let run = env.ok(&["skills", "install", "--harness", "claude-code"]);

        assert!(
            run.stdout
                .contains(&installed_path(&env).display().to_string())
        );
    }

    #[test]
    fn when_the_skill_is_installed_outside_a_repository_then_the_file_is_written() {
        let env = Env::without_skill();

        let run = env.run_with(
            &env.outside(),
            &["skills", "install", "--harness", "claude-code"],
            &[],
        );

        assert_eq!(
            (run.code, installed_path(&env).is_file()),
            (0, true),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_any_command_runs_then_no_skill_folder_is_created() {
        let env = Env::without_skill();

        env.ok(&["workspace", "list"]);

        assert!(!env.claude.join("skills").exists());
    }

    mod when_its_status_is_read {
        use super::*;

        fn act() -> Value {
            Env::without_skill().json(&["skills", "status"])
        }

        #[test]
        fn then_it_reports_claude_codes_copy_as_missing() {
            assert_eq!(claude_codes(&act())["state"], "missing");
        }

        #[test]
        fn then_it_reports_no_version_for_claude_codes_copy() {
            assert_eq!(claude_codes(&act())["version"], Value::Null);
        }

        #[test]
        fn then_it_reports_the_cli_version() {
            assert_eq!(act()["data"]["cli_version"], CLI_VERSION);
        }
    }
}

mod given_an_installed_skill {
    use super::*;

    fn setup() -> Env {
        let env = Env::without_skill();
        env.ok(&["skills", "install", "--harness", "claude-code"]);
        env
    }

    mod when_its_status_is_read {
        use super::*;

        fn act() -> Value {
            setup().json(&["skills", "status"])
        }

        #[test]
        fn then_it_reports_claude_codes_copy_as_current() {
            assert_eq!(claude_codes(&act())["state"], "current");
        }

        #[test]
        fn then_it_reports_the_cli_version_as_that_copys() {
            assert_eq!(claude_codes(&act())["version"], CLI_VERSION);
        }
    }

    #[test]
    fn when_its_status_is_read_in_text_mode_then_it_says_the_copy_is_up_to_date() {
        let env = setup();

        let run = env.ok(&["skills", "status"]);

        assert!(run.stdout.contains("- Claude Code: up to date, at "));
    }

    #[test]
    fn when_any_command_runs_then_no_notice_is_reported() {
        let env = setup();

        let envelope = env.json(&["workspace", "list"]);

        assert!(notices(&envelope).is_empty());
    }
}

// The environment's PATH links `orcnotes` to the build under test, so it runs
// as the installed CLI and refreshes the copy.
mod given_an_older_copy_of_the_skill {
    use super::*;

    fn setup() -> Env {
        let env = Env::without_skill();
        place(&env, &old_copy("0.0.0-old"));
        env
    }

    #[test]
    fn when_the_skill_is_installed_then_the_copy_carries_only_the_cli_version_marker() {
        let env = setup();

        env.ok(&["skills", "install", "--harness", "claude-code"]);

        assert_eq!(marker_versions(&installed(&env)), vec![CLI_VERSION]);
    }

    mod when_any_command_runs {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let envelope = env.json(&["workspace", "list"]);
            (env, envelope)
        }

        #[test]
        fn then_the_copy_carries_only_the_cli_version_marker() {
            let (env, _) = act();
            assert_eq!(marker_versions(&installed(&env)), vec![CLI_VERSION]);
        }

        #[test]
        fn then_the_copy_holds_the_repository_skill() {
            let (env, _) = act();
            assert!(installed(&env).starts_with(SKILL.trim_end()));
        }

        #[test]
        fn then_a_notice_reports_the_refresh() {
            let (env, envelope) = act();
            let refreshed = format!(
                "Refreshed the Orc Notes skill at {} to {CLI_VERSION} (content {}).",
                installed_path(&env).display(),
                marker_hash(&installed(&env)).unwrap()
            );
            assert!(
                notices(&envelope)
                    .iter()
                    .any(|notice| notice.starts_with(&refreshed)),
                "{envelope}"
            );
        }

        #[test]
        fn then_the_notice_says_to_reread_it_and_run_skills_ack() {
            let (_, envelope) = act();
            assert!(
                notices(&envelope)
                    .iter()
                    .any(|notice| notice.contains("Reread it")
                        && notice.contains("`orcnotes skills ack`")),
                "{envelope}"
            );
        }
    }

    // A notice prints on standard output, before the output, so an agent
    // reading only standard output sees it (FR-009, AC-012).
    mod when_a_read_runs_in_text_mode {
        use super::*;

        fn act() -> support::Run {
            setup().ok(&["workspace", "list"])
        }

        #[test]
        fn then_standard_output_starts_with_a_notice_line() {
            let run = act();
            assert!(
                run.stdout
                    .starts_with("notice: Refreshed the Orc Notes skill at "),
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_standard_error_is_empty() {
            assert_eq!(act().stderr, "");
        }
    }

    #[test]
    fn when_its_status_is_read_then_it_reports_the_older_version() {
        let env = setup();

        let envelope = env.json(&["skills", "status"]);

        assert_eq!(claude_codes(&envelope)["version"], "0.0.0-old");
    }
}

// A CLI rebuilt with changed skill text keeps its version, so the content hash
// must tell the copies apart (issue #11).
mod given_a_copy_at_the_cli_version_with_other_content {
    use super::*;

    fn setup() -> Env {
        let env = Env::without_skill();
        place(
            &env,
            &old_copy(&format!("{CLI_VERSION} content: 0000000000000000")),
        );
        env
    }

    mod when_any_command_runs {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let envelope = env.json(&["workspace", "list"]);
            (env, envelope)
        }

        #[test]
        fn then_the_copy_holds_the_repository_skill() {
            let (env, _) = act();
            assert!(installed(&env).starts_with(SKILL.trim_end()));
        }

        #[test]
        fn then_a_notice_reports_the_refresh() {
            let (env, envelope) = act();
            let refreshed = format!(
                "Refreshed the Orc Notes skill at {} to {CLI_VERSION} (content {}).",
                installed_path(&env).display(),
                marker_hash(&installed(&env)).unwrap()
            );
            assert!(
                notices(&envelope)
                    .iter()
                    .any(|notice| notice.starts_with(&refreshed)),
                "{envelope}"
            );
        }
    }

    #[test]
    fn when_its_status_is_read_in_text_mode_then_it_says_the_copy_is_out_of_date() {
        let env = setup();

        let run = env.ok(&["skills", "status"]);

        assert!(run.stdout.contains("- Claude Code: out of date, at "));
    }
}

// A copy written before the marker carried a content hash.
mod given_a_copy_at_the_cli_version_without_a_content_hash {
    use super::*;

    #[test]
    fn when_any_command_runs_then_the_copy_holds_the_repository_skill() {
        let env = Env::without_skill();
        place(&env, &old_copy(CLI_VERSION));

        env.ok(&["workspace", "list"]);

        assert!(installed(&env).starts_with(SKILL.trim_end()));
    }
}

mod given_a_copy_without_a_marker {
    use super::*;

    fn setup() -> Env {
        let env = Env::without_skill();
        place(&env, PLACED);
        env
    }

    #[test]
    fn when_its_status_is_read_then_no_version_is_reported() {
        let env = setup();

        let envelope = env.json(&["skills", "status"]);

        assert_eq!(claude_codes(&envelope)["version"], Value::Null);
    }

    #[test]
    fn when_its_status_is_read_then_it_is_reported_as_foreign() {
        let env = setup();

        let envelope = env.json(&["skills", "status"]);

        assert_eq!(claude_codes(&envelope)["state"], "foreign");
    }

    /// The text [`setup`] placed.
    const PLACED: &str = "---\nname: orcnotes\n---\nA copy without a marker.\n";

    #[test]
    fn when_its_status_is_read_in_text_mode_then_it_says_orc_notes_didnt_write_it() {
        let env = setup();

        let run = env.ok(&["skills", "status"]);

        assert!(
            run.stdout.contains("Orc Notes didn't write the skill at"),
            "{}",
            run.stdout
        );
    }

    mod when_any_command_runs {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let envelope = env.json(&["workspace", "list"]);
            (env, envelope)
        }

        #[test]
        fn then_the_file_is_left_as_it_was() {
            assert_eq!(installed(&act().0), PLACED);
        }

        #[test]
        fn then_no_notice_is_reported() {
            let (_env, envelope) = act();
            assert!(notices(&envelope).is_empty(), "{envelope}");
        }
    }

    mod when_the_skill_is_installed {
        use super::*;

        fn act() -> (Env, support::Run) {
            let env = setup();
            let run = env.run(&["--json", "skills", "install", "--harness", "claude-code"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_skill_foreign_copy() {
            assert_eq!(act().1.json()["error"]["code"], "SKILL_FOREIGN_COPY");
        }

        #[test]
        fn then_the_details_name_the_file() {
            let (env, run) = act();
            assert_eq!(
                run.json()["error"]["details"]["path"],
                installed_path(&env).display().to_string()
            );
        }

        #[test]
        fn then_the_file_is_left_as_it_was() {
            assert_eq!(installed(&act().0), PLACED);
        }
    }

    mod when_the_skill_is_removed {
        use super::*;

        fn act() -> (Env, support::Run) {
            let env = setup();
            let run = env.run(&["--json", "skills", "remove", "--harness", "claude-code"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_skill_foreign_copy() {
            assert_eq!(act().1.json()["error"]["code"], "SKILL_FOREIGN_COPY");
        }

        #[test]
        fn then_the_file_is_left_as_it_was() {
            assert_eq!(installed(&act().0), PLACED);
        }
    }

    // The refusal's advice, carried out: the file goes, then the command runs.
    #[test]
    fn when_the_refusals_advice_is_followed_then_the_skill_is_installed() {
        let env = setup();
        let refused = env.run(&["--json", "skills", "install", "--harness", "claude-code"]);
        let message = error_message(&refused);
        let command = message.split('`').nth(1).unwrap();
        let words = support::shell_words(command);
        assert_eq!(words[0], "orcnotes", "{message}");
        let path = refused.json()["error"]["details"]["path"].clone();
        std::fs::remove_file(path.as_str().unwrap()).unwrap();
        let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();

        env.ok(&args);

        assert!(installed(&env).starts_with(SKILL.trim_end()));
    }
}

mod given_a_copy_that_cannot_be_read {
    use super::*;

    /// The installed path is a folder, so reading it as a file fails.
    fn setup() -> Env {
        let env = Env::without_skill();
        std::fs::create_dir_all(installed_path(&env)).unwrap();
        env
    }

    mod when_any_command_runs {
        use super::*;

        fn act() -> (Env, support::Run) {
            let env = setup();
            let run = env.run(&["--json", "workspace", "list"]);
            (env, run)
        }

        #[test]
        fn then_the_command_succeeds() {
            let (_, run) = act();
            assert_eq!(run.code, 0, "{}", run.stdout);
        }

        // A failed refresh refuses writes with SKILL_REFRESH_FAILED instead
        // of printing a notice (FR-009).
        #[test]
        fn then_no_notice_is_reported() {
            let (_, run) = act();
            assert!(notices(&run.json()).is_empty(), "{}", run.stdout);
        }
    }
}

mod given_an_empty_claude_config_dir_variable {
    use super::*;

    #[test]
    fn when_the_skill_is_installed_then_it_is_written_under_home() {
        let env = Env::without_skill();

        env.run_with(
            &env.repo,
            &["skills", "install", "--harness", "claude-code"],
            &[("CLAUDE_CONFIG_DIR", "")],
        );

        assert!(home_skill(&env.home()).is_file());
    }
}

// On Windows the harnesses find their folders in `USERPROFILE`, whatever
// `HOME` says; everywhere else in `HOME` (harness-agent-skills FR-002, issue
// #351).
mod given_a_home_and_a_user_profile_that_differ {
    use super::*;

    mod when_the_skill_is_installed_without_claude_config_dir {
        use super::*;

        /// The environment, the folder the harnesses use here, and the other.
        fn act() -> (Env, PathBuf, PathBuf) {
            let env = Env::without_skill();
            let [home, profile] = ["home", "profile"].map(|name| env.root.path().join(name));
            std::fs::create_dir_all(&profile).unwrap();
            env.command(&env.repo)
                .env_remove("CLAUDE_CONFIG_DIR")
                .env("HOME", &home)
                .env("USERPROFILE", &profile)
                .args(["skills", "install", "--harness", "claude-code"])
                .output()
                .unwrap();
            if cfg!(windows) {
                (env, profile, home)
            } else {
                (env, home, profile)
            }
        }

        #[test]
        fn then_the_copy_is_in_the_home_the_harnesses_use() {
            let (_env, used, _) = act();
            assert!(home_skill(&used).is_file());
        }

        #[test]
        fn then_nothing_is_written_in_the_other() {
            let (_env, _, other) = act();
            assert!(!other.join(".claude").exists());
        }
    }
}

// Only the installed CLI runs against the real folders, so a build run from a
// checkout can't touch real data or flip the skill back and forth with the
// installed CLI (FR-005, issue #15).
mod given_another_orcnotes_on_path {
    use super::*;

    /// An initialised repository, and a PATH whose `orcnotes` isn't the build
    /// under test.
    fn setup() -> (Env, PathBuf) {
        let env = Env::new();
        env.ok(&["init"]);
        let path = other_install(&env);
        (env, path)
    }

    mod when_entry_list_runs_without_orcnotes_data_dir {
        use super::*;

        fn act() -> (PathBuf, support::Run) {
            let (env, path) = setup();
            let run = run_unisolated(
                &env,
                &path,
                &[("ORCNOTES_DATA_DIR", None)],
                &["--json", "entry", "list"],
            );
            (path, run)
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().1.code, 1);
        }

        #[test]
        fn then_it_is_refused_with_not_installed_cli() {
            assert_eq!(act().1.json()["error"]["code"], "NOT_INSTALLED_CLI");
        }

        #[test]
        fn then_the_message_names_the_missing_variable() {
            let message = error_message(&act().1);
            assert!(message.contains("ORCNOTES_DATA_DIR isn't set"), "{message}");
        }

        // `task install` is for a checkout on macOS or Linux; Windows'
        // messages never name it (windows-release FR-005).
        #[cfg(not(windows))]
        #[test]
        fn then_the_message_names_task_install() {
            let message = error_message(&act().1);
            assert!(message.contains("`task install`"), "{message}");
        }

        #[test]
        fn then_the_message_says_how_users_install_orc_notes() {
            let message = error_message(&act().1);
            let advice = orcnotes_core::updates::install_advice(orcnotes_core::updates::DELIVERY);
            assert!(message.contains(&advice), "{message}");
        }

        #[test]
        fn then_the_message_names_the_orcnotes_on_path() {
            let (path, run) = act();
            let named = format!(
                "the `orcnotes` on PATH is {}",
                path.join(support::binary_name()).display()
            );
            assert!(error_message(&run).contains(&named), "{}", run.stdout);
        }
    }

    #[test]
    fn when_entry_list_runs_without_claude_config_dir_then_it_is_refused_with_not_installed_cli() {
        let (env, path) = setup();

        let run = run_unisolated(
            &env,
            &path,
            &[("CLAUDE_CONFIG_DIR", None)],
            &["--json", "entry", "list"],
        );

        assert_eq!(run.json()["error"]["code"], "NOT_INSTALLED_CLI");
    }

    #[test]
    fn when_entry_list_runs_with_an_empty_claude_config_dir_then_it_is_refused_with_not_installed_cli()
     {
        let (env, path) = setup();

        let run = run_unisolated(
            &env,
            &path,
            &[("CLAUDE_CONFIG_DIR", Some(""))],
            &["--json", "entry", "list"],
        );

        assert_eq!(run.json()["error"]["code"], "NOT_INSTALLED_CLI");
    }

    #[test]
    fn when_the_skill_is_installed_without_claude_config_dir_then_no_copy_is_written() {
        let (env, path) = setup();

        run_unisolated(
            &env,
            &path,
            &[("CLAUDE_CONFIG_DIR", None)],
            &["skills", "install", "--harness", "claude-code"],
        );

        assert!(!home_skill(&env.home()).exists());
    }

    #[test]
    fn when_entry_list_runs_with_every_folder_temporary_then_it_succeeds() {
        let (env, path) = setup();

        let run = env.run_with(
            &env.repo,
            &["entry", "list"],
            &[("PATH", path.to_str().unwrap())],
        );

        assert_eq!(run.code, 0, "{}", run.stderr);
    }

    #[test]
    fn when_the_version_is_printed_without_the_variables_then_it_succeeds() {
        let (env, path) = setup();

        let run = run_unisolated(
            &env,
            &path,
            &[("ORCNOTES_DATA_DIR", None), ("CLAUDE_CONFIG_DIR", None)],
            &["--version"],
        );

        assert_eq!(run.code, 0, "{}", run.stderr);
    }
}

// The refusal's cases are the core's (`skill_isolation.rs` there); here the
// built CLI meets one of each kind, always with a temporary home. The made-up
// account's home is a folder of the test's own.
mod given_a_build_whose_home_may_be_the_accounts {
    use super::*;

    /// What a run of a build that isn't the installed CLI leaves behind.
    struct Ran {
        run: support::Run,
        /// Every file under the test's folder before and after.
        before: Vec<PathBuf>,
        after: Vec<PathBuf>,
        _env: Env,
    }

    /// Runs `skills install` with each variable of `vars` naming that folder
    /// of the test's own, while `account` stands in for the account's home.
    fn act(account: &str, vars: &[(&str, &str)]) -> Ran {
        let env = Env::without_skill();
        let root = env.root.path().to_path_buf();
        std::fs::create_dir_all(root.join("users/ada/.claude")).unwrap();
        support::link_folder(&root.join("users/ada"), &root.join("link"));
        let bin = other_install(&env);
        let paths: Vec<(&str, PathBuf)> = std::iter::once(("ORCNOTES_TEST_ACCOUNT_HOME", account))
            .chain(vars.iter().copied())
            .map(|(name, folder)| (name, root.join(folder)))
            .collect();
        let vars: Vec<(&str, Option<&str>)> = paths
            .iter()
            .map(|(name, path)| (*name, path.to_str()))
            .collect();
        let before = files(&root);
        let run = run_unisolated(
            &env,
            &bin,
            &vars,
            &["--json", "skills", "install", "--harness", "claude-code"],
        );
        Ran {
            run,
            before,
            after: files(&root),
            _env: env,
        }
    }

    /// The home the harnesses use here set to `folder`, and `HOME` with it.
    fn home_at(folder: &str) -> [(&'static str, &str); 2] {
        [("HOME", folder), ("USERPROFILE", folder)]
    }

    #[test]
    fn when_it_is_another_folder_then_the_skill_is_installed() {
        let ran = act("users/ada", &[]);
        assert_eq!(ran.run.code, 0, "{}", ran.run.stdout);
    }

    #[test]
    fn when_it_is_the_accounts_then_it_is_refused_with_not_installed_cli() {
        let ran = act("users/ada", &home_at("users/ada"));
        assert_eq!(ran.run.json()["error"]["code"], "NOT_INSTALLED_CLI");
    }

    #[test]
    fn when_it_is_the_accounts_then_nothing_is_written() {
        let ran = act("users/ada", &home_at("users/ada"));
        assert_eq!(ran.after, ran.before);
    }

    #[test]
    fn when_it_holds_the_accounts_then_it_is_refused_saying_so() {
        let message = error_message(&act("users/ada", &home_at("users")).run);
        assert!(message.contains("holds this account's home"), "{message}");
    }

    #[test]
    fn when_it_is_a_link_to_the_accounts_then_it_is_refused_saying_so() {
        let message = error_message(&act("users/ada", &home_at("link")).run);
        assert!(message.contains("is this account's home"), "{message}");
    }

    #[test]
    fn when_claude_codes_folder_is_in_the_accounts_then_it_is_refused_naming_it() {
        let vars = [("CLAUDE_CONFIG_DIR", "users/ada/.claude")];
        let message = error_message(&act("users/ada", &vars).run);
        assert!(message.contains("CLAUDE_CONFIG_DIR is "), "{message}");
    }

    #[test]
    fn when_codexs_folder_is_in_the_accounts_then_it_is_refused_naming_it() {
        let vars = [("CODEX_HOME", "users/ada/.claude")];
        let message = error_message(&act("users/ada", &vars).run);
        assert!(message.contains("CODEX_HOME is "), "{message}");
    }

    #[test]
    fn when_grok_builds_folder_is_in_the_accounts_then_it_is_refused_naming_it() {
        let vars = [("GROK_HOME", "users/ada/.claude")];
        let message = error_message(&act("users/ada", &vars).run);
        assert!(message.contains("GROK_HOME is "), "{message}");
    }

    // The commands the refusal gives, run as written by the shell they are
    // for: the setup, then the build by the path it names.
    #[test]
    fn when_the_refusals_advice_is_followed_then_the_skill_is_installed_in_the_folders_it_made() {
        let env = Env::without_skill();
        let bin = other_install(&env);
        let refused = run_unisolated(
            &env,
            &bin,
            &[("ORCNOTES_DATA_DIR", None)],
            &["--json", "skills", "install", "--harness", "claude-code"],
        );
        let message = error_message(&refused);
        let setup = message
            .split('`')
            .find(|quoted| quoted.contains("CLAUDE_CONFIG_DIR"))
            .unwrap_or_else(|| panic!("no command sets the folders: {message}"));
        let build = message.split('`').rfind(|quoted| !quoted.is_empty());
        let install = format!(
            "{} --json skills install --harness claude-code",
            build.unwrap()
        );
        let (shell, flags) = if cfg!(windows) {
            ("powershell", ["-NoProfile", "-Command"])
        } else {
            ("/bin/sh", ["-c", ""])
        };
        let mut command = std::process::Command::new(shell);
        command
            .args(flags.iter().filter(|flag| !flag.is_empty()))
            .arg(format!("{setup}; {install}"))
            .current_dir(&env.repo)
            .env("HOME", env.home())
            .env("USERPROFILE", env.home())
            .env("CODEX_HOME", env.home())
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("ORCNOTES_DATA_DIR");
        // The folders it makes go where the test's own do.
        for name in ["TMPDIR", "TMP", "TEMP"] {
            command.env(name, env.root.path());
        }
        let output = command.output().unwrap();
        let printed = String::from_utf8_lossy(&output.stdout).into_owned();
        let envelope: Value = serde_json::from_str(printed.trim())
            .unwrap_or_else(|error| panic!("{error}: {printed} {output:?}"));

        let path = PathBuf::from(
            envelope["data"]["folders"][0]["path"]
                .as_str()
                .unwrap_or_default(),
        );

        assert!(
            path.is_file() && !path.starts_with(env.home()),
            "{envelope}"
        );
    }
}

// On a Debian or Fedora system, the install advice gives the `.deb`'s or the
// `.rpm`'s commands, read from the os-release file (release-deb-rpm FR-007,
// AC-007). Only the person can run them, so they're pinned, not run.
#[cfg(target_os = "linux")]
mod given_another_orcnotes_on_path_on_debian_or_fedora {
    use super::*;
    use orcnotes_core::updates::{LinuxFamily, linux_install_advice};

    /// The `NOT_INSTALLED_CLI` refusal's message on a system whose
    /// os-release file is `os_release`.
    fn act(os_release: &str) -> String {
        let env = Env::new();
        env.ok(&["init"]);
        let path = other_install(&env);
        let file = env.root.path().join("os-release");
        std::fs::write(&file, os_release).unwrap();
        let run = run_unisolated(
            &env,
            &path,
            &[
                ("ORCNOTES_DATA_DIR", None),
                ("ORCNOTES_TEST_OS_RELEASE", file.to_str()),
            ],
            &["--json", "entry", "list"],
        );
        error_message(&run)
    }

    #[test]
    fn when_debian_runs_a_command_then_it_says_to_install_the_deb() {
        let message = act("ID=debian\n");
        assert!(
            message.contains(&linux_install_advice(LinuxFamily::Debian)),
            "{message}"
        );
    }

    #[test]
    fn when_fedora_runs_a_command_then_it_says_to_install_the_rpm() {
        let message = act("ID=fedora\n");
        assert!(
            message.contains(&linux_install_advice(LinuxFamily::Fedora)),
            "{message}"
        );
    }
}

mod given_no_orcnotes_on_path {
    use super::*;

    #[test]
    fn when_entry_list_runs_without_orcnotes_data_dir_then_the_message_says_no_orcnotes_is_on_path()
    {
        let env = Env::without_skill();
        let empty = env.root.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();

        let run = run_unisolated(
            &env,
            &empty,
            &[("ORCNOTES_DATA_DIR", None)],
            &["--json", "entry", "list"],
        );

        assert!(
            error_message(&run).contains("no `orcnotes` is on PATH"),
            "{}",
            run.stdout
        );
    }
}

// With both folders set, a build that isn't the installed CLI refreshes the
// copy in them like the installed CLI (FR-005).
mod given_an_older_copy_and_another_orcnotes_on_path {
    use super::*;

    fn setup() -> (Env, PathBuf) {
        let env = Env::without_skill();
        place(&env, &old_copy("0.0.0-old"));
        let path = other_install(&env);
        (env, path)
    }

    mod when_any_command_runs {
        use super::*;

        fn act() -> (Env, Value) {
            let (env, path) = setup();
            let run = env.run_with(
                &env.repo,
                &["--json", "workspace", "list"],
                &[("PATH", path.to_str().unwrap())],
            );
            (env, run.json())
        }

        #[test]
        fn then_the_copy_holds_the_repository_skill() {
            let (env, _) = act();
            assert!(installed(&env).starts_with(SKILL.trim_end()));
        }

        #[test]
        fn then_a_notice_reports_the_refresh() {
            let (env, envelope) = act();
            let prefix = format!(
                "Refreshed the Orc Notes skill at {}",
                installed_path(&env).display()
            );
            assert!(
                notices(&envelope)
                    .iter()
                    .any(|notice| notice.starts_with(&prefix)),
                "{envelope}"
            );
        }
    }

    #[test]
    fn when_the_skill_is_installed_then_the_copy_holds_the_repository_skill() {
        let (env, path) = setup();

        env.run_with(
            &env.repo,
            &["skills", "install", "--harness", "claude-code"],
            &[("PATH", path.to_str().unwrap())],
        );

        assert!(installed(&env).starts_with(SKILL.trim_end()));
    }
}

mod given_an_installed_skill_and_another_orcnotes_on_path {
    use super::*;

    #[test]
    fn when_any_command_runs_then_no_notice_is_reported() {
        let env = Env::without_skill();
        env.ok(&["skills", "install", "--harness", "claude-code"]);
        let path = other_install(&env);

        let run = env.run_with(
            &env.repo,
            &["--json", "workspace", "list"],
            &[("PATH", path.to_str().unwrap())],
        );

        assert!(notices(&run.json()).is_empty());
    }
}

const SKILL: &str = include_str!("../../../skills/orcnotes/SKILL.md");

mod given_a_skill_folder_symlinked_into_a_repository {
    use super::*;

    /// `<claude>/skills/orcnotes` links to a repository's `skills/orcnotes`,
    /// which holds an older copy.
    fn setup() -> (Env, PathBuf) {
        let env = Env::without_skill();
        let target = env
            .root
            .path()
            .join("checkout")
            .join("skills")
            .join("orcnotes");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("SKILL.md"), old_copy("0.0.1")).unwrap();
        std::fs::create_dir_all(env.claude.join("skills")).unwrap();
        support::link_folder(&target, &env.claude.join("skills").join("orcnotes"));
        (env, target.join("SKILL.md"))
    }

    mod when_any_command_runs {
        use super::*;

        fn act() -> (Env, PathBuf, Value) {
            let (env, target) = setup();
            let envelope = env.json(&["workspace", "list"]);
            (env, target, envelope)
        }

        #[test]
        fn then_the_file_in_the_repository_is_unchanged() {
            let (_env, target, _) = act();
            assert_eq!(std::fs::read_to_string(target).unwrap(), old_copy("0.0.1"));
        }
    }

    mod when_the_skill_is_installed {
        use super::*;

        fn act() -> (Env, PathBuf, support::Run) {
            let (env, target) = setup();
            let run = env.run(&["--json", "skills", "install", "--harness", "claude-code"]);
            (env, target, run)
        }

        #[test]
        fn then_it_exits_1() {
            let (_env, _, run) = act();
            assert_eq!(run.code, 1);
        }

        #[test]
        fn then_the_file_in_the_repository_is_unchanged() {
            let (_env, target, _) = act();
            assert_eq!(std::fs::read_to_string(target).unwrap(), old_copy("0.0.1"));
        }
    }
}

#[cfg(unix)]
mod given_a_skill_file_symlinked_into_a_repository {
    use super::*;

    #[test]
    fn when_any_command_runs_then_the_file_in_the_repository_is_unchanged() {
        let env = Env::without_skill();
        let target = env.root.path().join("checkout").join("SKILL.md");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, old_copy("0.0.1")).unwrap();
        let link = installed_path(&env);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();

        env.run(&["workspace", "list"]);

        assert_eq!(std::fs::read_to_string(target).unwrap(), old_copy("0.0.1"));
    }
}

const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

fn installed_path(env: &Env) -> PathBuf {
    env.claude.join("skills").join("orcnotes").join("SKILL.md")
}

fn installed(env: &Env) -> String {
    std::fs::read_to_string(installed_path(env)).unwrap()
}

/// Puts `text` where the skill is installed, as an earlier install would.
fn place(env: &Env, text: &str) {
    let path = installed_path(env);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A copy an older CLI would have installed.
fn old_copy(version: &str) -> String {
    format!(
        "---\nname: orcnotes\ndescription: An older skill.\n---\nAn older body.\n<!-- orcnotes-skill-version: {version} -->\n"
    )
}

/// The lines between the opening and closing `---` of a skill.
fn frontmatter(text: &str) -> Vec<&str> {
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("---"), "the skill has no frontmatter");
    lines.take_while(|line| *line != "---").collect()
}

/// The insides of every version marker in a copy: `<version>` or
/// `<version> content: <hash>`.
fn markers(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| {
            line.strip_prefix("<!-- orcnotes-skill-version: ")?
                .strip_suffix(" -->")
        })
        .collect()
}

/// The versions named by every version marker in a copy.
fn marker_versions(text: &str) -> Vec<&str> {
    markers(text)
        .into_iter()
        .map(|inside| inside.split(" content: ").next().unwrap_or(inside))
        .collect()
}

/// The content hash in a copy's last marker, if it has one.
fn marker_hash(text: &str) -> Option<&str> {
    markers(text)
        .last()?
        .split_once(" content: ")
        .map(|(_, hash)| hash)
}

/// A PATH folder whose `orcnotes` is a copy of the built binary: another
/// installed CLI, so the build under test isn't the one PATH finds.
fn other_install(env: &Env) -> PathBuf {
    let folder = env.root.path().join("other-bin");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(support::built_binary(), folder.join(support::binary_name())).unwrap();
    folder
}

fn home_skill(home: &Path) -> PathBuf {
    home.join(".claude")
        .join("skills")
        .join("orcnotes")
        .join("SKILL.md")
}

/// The notices of an envelope.
fn notices(envelope: &Value) -> Vec<String> {
    envelope["notices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|notice| notice.as_str().unwrap().to_owned())
        .collect()
}

/// Runs the CLI in the repository with `path` as the whole PATH, removing
/// each variable paired with `None` and setting each paired with a value.
/// `HOME` and `USERPROFILE` name a temporary folder, so a run that wrongly got
/// past the installed-CLI check still can't reach real skill copies; nothing
/// passes `None` for either.
fn run_unisolated(
    env: &Env,
    path: &Path,
    vars: &[(&str, Option<&str>)],
    args: &[&str],
) -> support::Run {
    let mut command = env.command(&env.repo);
    command
        .env("PATH", path)
        .env_remove("XDG_DATA_HOME")
        .args(args);
    for (name, value) in vars {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let output = command.output().unwrap();
    support::Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

/// Every file under `folder`, in order, following no link.
fn files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            found.extend(files(&entry.path()));
        } else {
            found.push(entry.path());
        }
    }
    found.sort();
    found
}

/// Claude Code's row of a `skills status` envelope.
fn claude_codes(envelope: &Value) -> Value {
    envelope["data"]["harnesses"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["harness"] == "claude-code"))
        .unwrap_or_else(|| panic!("no row for claude-code: {envelope}"))
        .clone()
}

/// The error message of a JSON run.
fn error_message(run: &support::Run) -> String {
    run.json()["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

mod given_an_installed_and_acknowledged_skill {
    use super::*;

    mod when_it_is_removed {
        use super::*;

        fn act() -> (Env, Value) {
            let env = Env::without_skill();
            env.ok(&["skills", "install", "--harness", "claude-code"]);
            env.ok(&["skills", "ack"]);
            let envelope = env.json(&["skills", "remove", "--harness", "claude-code"]);
            (env, envelope)
        }

        #[test]
        fn then_its_folder_is_gone() {
            let (env, _) = act();
            assert!(!env.claude.join("skills").join("orcnotes").exists());
        }

        #[test]
        fn then_the_data_reports_the_path_it_removed() {
            let (env, envelope) = act();
            let path = env.claude.join("skills").join("orcnotes").join("SKILL.md");
            let folder = &envelope["data"]["folders"][0];
            assert_eq!(
                (&folder["path"], &folder["removed"]),
                (&Value::from(path.display().to_string()), &Value::from(true))
            );
        }

        #[test]
        fn then_the_next_write_is_refused_as_skill_missing() {
            let (env, _) = act();
            let run = env.run(&["--json", "init"]);
            assert_eq!(run.json()["error"]["code"], "SKILL_MISSING");
        }
    }
}

mod given_no_installed_skill {
    use super::*;

    mod when_it_is_removed {
        use super::*;

        #[test]
        fn then_it_is_refused_as_no_change() {
            let env = Env::without_skill();
            let run = env.run(&["--json", "skills", "remove", "--harness", "claude-code"]);
            assert_eq!(
                (run.code, run.json()["error"]["code"].clone()),
                (1, Value::from("NO_CHANGE"))
            );
        }
    }
}

mod given_a_skill_folder_symlinked_elsewhere {
    use super::*;

    mod when_it_is_removed {
        use super::*;

        fn act() -> (Env, PathBuf, support::Run) {
            let env = Env::without_skill();
            let target = env.root.path().join("checkout").join("orcnotes");
            std::fs::create_dir_all(&target).unwrap();
            std::fs::write(target.join("SKILL.md"), "kept").unwrap();
            std::fs::create_dir_all(env.claude.join("skills")).unwrap();
            support::link_folder(&target, &env.claude.join("skills").join("orcnotes"));
            let run = env.run(&["--json", "skills", "remove", "--harness", "claude-code"]);
            (env, target, run)
        }

        #[test]
        fn then_it_is_refused() {
            let (_env, _, run) = act();
            assert_eq!(run.code, 1);
        }

        #[test]
        fn then_the_file_it_points_to_is_kept() {
            let (_env, target, _) = act();
            assert_eq!(
                std::fs::read_to_string(target.join("SKILL.md")).unwrap(),
                "kept"
            );
        }
    }
}
