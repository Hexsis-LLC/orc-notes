mod support;

use serde_json::Value;
use std::path::{Path, PathBuf};
use support::Env;

mod given_an_empty_claude_config_folder {
    use super::*;

    mod when_the_skill_is_installed {
        use super::*;

        fn act() -> (Env, Value) {
            let env = Env::new();
            let envelope = env.json(&["skills", "install"]);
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
        fn then_the_frontmatter_names_the_skill_ornotes() {
            let (env, _) = act();
            assert!(frontmatter(&installed(&env)).contains(&"name: ornotes"));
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
                envelope["data"]["path"],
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
            assert!(!env.data.join("ornotes.db").exists());
        }
    }

    #[test]
    fn when_the_skill_is_installed_in_text_mode_then_it_prints_the_path() {
        let env = Env::new();

        let run = env.ok(&["skills", "install"]);

        assert!(
            run.stdout
                .contains(&installed_path(&env).display().to_string())
        );
    }

    #[test]
    fn when_the_skill_is_installed_outside_a_repository_then_the_file_is_written() {
        let env = Env::new();

        let run = env.run_with(&env.outside(), &["skills", "install"], &[]);

        assert_eq!(
            (run.code, installed_path(&env).is_file()),
            (0, true),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_any_command_runs_then_no_skill_folder_is_created() {
        let env = Env::new();

        env.ok(&["workspace", "list"]);

        assert!(!env.claude.join("skills").exists());
    }

    mod when_its_status_is_read {
        use super::*;

        fn act() -> Value {
            Env::new().json(&["skills", "status"])
        }

        #[test]
        fn then_it_reports_the_skill_as_not_installed() {
            assert_eq!(act()["data"]["installed"], false);
        }

        #[test]
        fn then_it_reports_no_installed_version() {
            assert_eq!(act()["data"]["installed_version"], Value::Null);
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
        let env = Env::new();
        env.ok(&["skills", "install"]);
        env
    }

    mod when_its_status_is_read {
        use super::*;

        fn act() -> Value {
            setup().json(&["skills", "status"])
        }

        #[test]
        fn then_it_reports_the_skill_as_installed() {
            assert_eq!(act()["data"]["installed"], true);
        }

        #[test]
        fn then_it_reports_the_cli_version_as_the_installed_version() {
            assert_eq!(act()["data"]["installed_version"], CLI_VERSION);
        }
    }

    #[test]
    fn when_its_status_is_read_in_text_mode_then_it_says_the_copy_is_up_to_date() {
        let env = setup();

        let run = env.ok(&["skills", "status"]);

        assert!(run.stdout.contains("It is up to date."));
    }

    #[test]
    fn when_any_command_runs_then_no_notice_is_reported() {
        let env = setup();

        let envelope = env.json(&["workspace", "list"]);

        assert!(notices(&envelope).is_empty());
    }
}

// The environment's PATH links `ornotes` to the build under test, so it runs
// as the installed CLI and refreshes the copy.
mod given_an_older_copy_of_the_skill {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
        place(&env, &old_copy("0.0.0-old"));
        env
    }

    #[test]
    fn when_the_skill_is_installed_then_the_copy_carries_only_the_cli_version_marker() {
        let env = setup();

        env.ok(&["skills", "install"]);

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
            let notice = format!(
                "Refreshed the OR Notes skill at {} to {CLI_VERSION} (content {}).",
                installed_path(&env).display(),
                marker_hash(&installed(&env)).unwrap()
            );
            assert!(notices(&envelope).contains(&notice));
        }
    }

    #[test]
    fn when_a_command_runs_in_text_mode_then_the_notice_goes_to_standard_error() {
        let env = setup();

        let run = env.ok(&["workspace", "list"]);

        assert!(
            run.stderr
                .contains("notice: Refreshed the OR Notes skill at ")
        );
    }

    #[test]
    fn when_its_status_is_read_then_it_reports_the_older_version() {
        let env = setup();

        let envelope = env.json(&["skills", "status"]);

        assert_eq!(envelope["data"]["installed_version"], "0.0.0-old");
    }
}

// A CLI rebuilt with changed skill text keeps its version, so the content hash
// must tell the copies apart (issue #11).
mod given_a_copy_at_the_cli_version_with_other_content {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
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
            let notice = format!(
                "Refreshed the OR Notes skill at {} to {CLI_VERSION} (content {}).",
                installed_path(&env).display(),
                marker_hash(&installed(&env)).unwrap()
            );
            assert!(notices(&envelope).contains(&notice));
        }
    }

    #[test]
    fn when_its_status_is_read_in_text_mode_then_it_says_the_copy_is_out_of_date() {
        let env = setup();

        let run = env.ok(&["skills", "status"]);

        assert!(run.stdout.contains("It is out of date"));
    }
}

// A copy written before the marker carried a content hash.
mod given_a_copy_at_the_cli_version_without_a_content_hash {
    use super::*;

    #[test]
    fn when_any_command_runs_then_the_copy_holds_the_repository_skill() {
        let env = Env::new();
        place(&env, &old_copy(CLI_VERSION));

        env.ok(&["workspace", "list"]);

        assert!(installed(&env).starts_with(SKILL.trim_end()));
    }
}

mod given_a_copy_without_a_marker {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
        place(&env, "---\nname: ornotes\n---\nA copy without a marker.\n");
        env
    }

    #[test]
    fn when_its_status_is_read_then_no_installed_version_is_reported() {
        let env = setup();

        let envelope = env.json(&["skills", "status"]);

        assert_eq!(envelope["data"]["installed_version"], Value::Null);
    }

    #[test]
    fn when_any_command_runs_then_the_copy_carries_the_cli_version_marker() {
        let env = setup();

        env.ok(&["workspace", "list"]);

        assert_eq!(marker_versions(&installed(&env)), vec![CLI_VERSION]);
    }
}

mod given_a_copy_that_cannot_be_read {
    use super::*;

    /// The installed path is a folder, so reading it as a file fails.
    fn setup() -> Env {
        let env = Env::new();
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

        #[test]
        fn then_a_notice_reports_the_failed_refresh() {
            let (env, run) = act();
            let prefix = format!(
                "Couldn't refresh the OR Notes skill at {}: ",
                installed_path(&env).display()
            );
            assert!(
                notices(&run.json())
                    .iter()
                    .any(|notice| notice.starts_with(&prefix))
            );
        }
    }
}

mod given_an_empty_claude_config_dir_variable {
    use super::*;

    #[test]
    fn when_the_skill_is_installed_then_it_is_written_under_home() {
        let env = Env::new();
        let home = home(&env);

        env.run_with(
            &env.repo,
            &["skills", "install"],
            &[("CLAUDE_CONFIG_DIR", ""), ("HOME", home.to_str().unwrap())],
        );

        assert!(home_skill(&home).is_file());
    }
}

mod given_no_claude_config_dir_variable {
    use super::*;

    #[test]
    fn when_the_skill_is_installed_then_it_is_written_under_home() {
        let env = Env::new();
        let home = home(&env);

        env.command(&env.repo)
            .env_remove("CLAUDE_CONFIG_DIR")
            .env("HOME", &home)
            .args(["skills", "install"])
            .output()
            .unwrap();

        assert!(home_skill(&home).is_file());
    }
}

// Only the installed CLI refreshes the copy on its own, so a build run from a
// checkout can't flip the skill back and forth with it (issue #15).
mod given_an_older_copy_and_another_ornotes_on_path {
    use super::*;

    fn setup() -> (Env, PathBuf) {
        let env = Env::new();
        place(&env, &old_copy("0.0.0-old"));
        let path = other_install(&env);
        (env, path)
    }

    mod when_any_command_runs {
        use super::*;

        fn act() -> (Env, PathBuf, Value) {
            let (env, path) = setup();
            let run = env.run_with(
                &env.repo,
                &["--json", "workspace", "list"],
                &[("PATH", path.to_str().unwrap())],
            );
            (env, path, run.json())
        }

        #[test]
        fn then_the_copy_is_unchanged() {
            let (env, _, _) = act();
            assert_eq!(installed(&env), old_copy("0.0.0-old"));
        }

        #[test]
        fn then_a_notice_says_the_skill_was_not_refreshed_because_this_is_not_the_installed_cli() {
            let (env, _, envelope) = act();
            let prefix = format!(
                "Didn't refresh the OR Notes skill at {}: this ornotes isn't the installed CLI",
                installed_path(&env).display()
            );
            assert!(
                notices(&envelope)
                    .iter()
                    .any(|notice| notice.starts_with(&prefix))
            );
        }

        #[test]
        fn then_the_notice_names_the_ornotes_on_path() {
            let (_env, path, envelope) = act();
            let named = format!(
                "the `ornotes` on PATH is {}",
                path.join(support::binary_name()).display()
            );
            assert!(
                notices(&envelope)
                    .iter()
                    .any(|notice| notice.contains(&named)),
                "{envelope}"
            );
        }

        // Typed as written, `ornotes skills install` runs the installed CLI,
        // and this build's own install would flip the global skill back and
        // forth with it, so the notice must not advise it.
        #[test]
        fn then_the_notice_does_not_advise_running_ornotes_skills_install() {
            let (_env, _, envelope) = act();
            assert!(
                !notices(&envelope)
                    .iter()
                    .any(|notice| notice.contains("ornotes skills install")),
                "{envelope}"
            );
        }
    }

    #[test]
    fn when_the_skill_is_installed_then_the_copy_holds_the_repository_skill() {
        let (env, path) = setup();

        env.run_with(
            &env.repo,
            &["skills", "install"],
            &[("PATH", path.to_str().unwrap())],
        );

        assert!(installed(&env).starts_with(SKILL.trim_end()));
    }
}

mod given_an_older_copy_and_no_ornotes_on_path {
    use super::*;

    mod when_any_command_runs {
        use super::*;

        fn act() -> (Env, Value) {
            let env = Env::new();
            place(&env, &old_copy("0.0.0-old"));
            let empty = env.root.path().join("empty");
            std::fs::create_dir_all(&empty).unwrap();
            let run = env.run_with(
                &env.repo,
                &["--json", "workspace", "list"],
                &[("PATH", empty.to_str().unwrap())],
            );
            (env, run.json())
        }

        #[test]
        fn then_the_copy_is_unchanged() {
            let (env, _) = act();
            assert_eq!(installed(&env), old_copy("0.0.0-old"));
        }

        #[test]
        fn then_the_notice_says_no_ornotes_is_on_path() {
            let (_env, envelope) = act();
            assert!(
                notices(&envelope)
                    .iter()
                    .any(|notice| notice.contains("no `ornotes` is on PATH")),
                "{envelope}"
            );
        }
    }
}

mod given_an_installed_skill_and_another_ornotes_on_path {
    use super::*;

    #[test]
    fn when_any_command_runs_then_no_notice_is_reported() {
        let env = Env::new();
        env.ok(&["skills", "install"]);
        let path = other_install(&env);

        let run = env.run_with(
            &env.repo,
            &["--json", "workspace", "list"],
            &[("PATH", path.to_str().unwrap())],
        );

        assert!(notices(&run.json()).is_empty());
    }
}

const SKILL: &str = include_str!("../../../skills/ornotes/SKILL.md");
#[cfg(unix)]
mod given_a_skill_folder_symlinked_into_a_repository {
    use super::*;

    /// `<claude>/skills/ornotes` links to a repository's `skills/ornotes`,
    /// which holds an older copy.
    fn setup() -> (Env, PathBuf) {
        let env = Env::new();
        let target = env
            .root
            .path()
            .join("checkout")
            .join("skills")
            .join("ornotes");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("SKILL.md"), old_copy("0.0.1")).unwrap();
        std::fs::create_dir_all(env.claude.join("skills")).unwrap();
        std::os::unix::fs::symlink(&target, env.claude.join("skills").join("ornotes")).unwrap();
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

        #[test]
        fn then_a_notice_says_the_skill_is_behind_a_symbolic_link() {
            let (_env, _, envelope) = act();
            assert!(
                notices(&envelope)
                    .iter()
                    .any(|notice| notice.contains("symbolic link"))
            );
        }
    }

    mod when_the_skill_is_installed {
        use super::*;

        fn act() -> (Env, PathBuf, support::Run) {
            let (env, target) = setup();
            let run = env.run(&["--json", "skills", "install"]);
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
        let env = Env::new();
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
    env.claude.join("skills").join("ornotes").join("SKILL.md")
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
        "---\nname: ornotes\ndescription: An older skill.\n---\nAn older body.\n<!-- ornotes-skill-version: {version} -->\n"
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
            line.strip_prefix("<!-- ornotes-skill-version: ")?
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

/// A PATH folder whose `ornotes` is a copy of the built binary: another
/// installed CLI, so the build under test isn't the one PATH finds.
fn other_install(env: &Env) -> PathBuf {
    let folder = env.root.path().join("other-bin");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(support::built_binary(), folder.join(support::binary_name())).unwrap();
    folder
}

fn home(env: &Env) -> PathBuf {
    let home = env.root.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    home
}

fn home_skill(home: &Path) -> PathBuf {
    home.join(".claude")
        .join("skills")
        .join("ornotes")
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
