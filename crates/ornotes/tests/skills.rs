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
        fn then_the_file_ends_with_the_cli_version_marker() {
            let (env, _) = act();
            assert_eq!(installed(&env).lines().last(), Some(marker().as_str()));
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
}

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
}

#[test]
fn given_a_copy_without_a_marker_when_its_status_is_read_then_no_installed_version_is_reported() {
    let env = Env::new();
    place(&env, "---\nname: ornotes\n---\nA copy without a marker.\n");

    let envelope = env.json(&["skills", "status"]);

    assert_eq!(envelope["data"]["installed_version"], Value::Null);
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

const SKILL: &str = include_str!("../../../skills/ornotes/SKILL.md");
const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

fn marker() -> String {
    format!("<!-- ornotes-skill-version: {CLI_VERSION} -->")
}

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

/// The versions named by every version marker in a copy.
fn marker_versions(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| {
            line.strip_prefix("<!-- ornotes-skill-version: ")?
                .strip_suffix(" -->")
        })
        .collect()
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
