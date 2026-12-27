//! Acknowledging the skill (FR-007): after the CLI refreshes or installs the
//! skill, writes wait for `orcnotes skills ack`, once per version and content
//! hash.

mod support;

use serde_json::Value;
use std::path::{Path, PathBuf};
use support::{Env, Run};

// A copy the CLI just refreshed to a version and content hash nobody has
// acknowledged yet, as on the first run of a new CLI.
mod given_a_copy_the_cli_just_refreshed {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.sql("DELETE FROM skill_acks");
        place(&global_path(&env), &copy_at("0.0.1"));
        env.ok(&["entry", "list"]);
        env
    }

    mod when_a_write_runs {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = write(&env);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_skill_ack_required() {
            assert_eq!(code(&act().1), "SKILL_ACK_REQUIRED");
        }

        #[test]
        fn then_the_message_says_to_run_skills_ack() {
            let run = act().1;
            assert!(
                message(&run).contains("`orcnotes skills ack`"),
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

    mod when_the_skill_is_acknowledged {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let envelope = env.json(&["skills", "ack"]);
            (env, envelope)
        }

        #[test]
        fn then_it_succeeds() {
            assert_eq!(act().1["ok"], true);
        }

        #[test]
        fn then_the_data_reports_the_cli_version() {
            assert_eq!(act().1["data"]["version"], CLI_VERSION);
        }

        #[test]
        fn then_a_write_succeeds() {
            let (env, _) = act();
            let run = write(&env);
            assert_eq!(run.code, 0, "{}", run.stdout);
        }

        #[test]
        fn then_the_status_reports_it_acknowledged() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["skills", "status"])["data"]["acknowledged"],
                true
            );
        }
    }

    #[test]
    fn when_the_skill_is_acknowledged_twice_then_the_second_is_refused_with_no_change() {
        let env = setup();
        env.ok(&["skills", "ack"]);

        let run = env.run(&["--json", "skills", "ack"]);

        assert_eq!(code(&run), "NO_CHANGE");
    }

    #[test]
    fn when_its_status_is_read_then_it_reports_it_not_acknowledged() {
        let env = setup();

        let envelope = env.json(&["skills", "status"]);

        assert_eq!(envelope["data"]["acknowledged"], false);
    }

    #[test]
    fn when_its_status_is_read_in_text_mode_then_it_says_it_is_not_acknowledged() {
        let env = setup();

        let run = env.ok(&["skills", "status"]);

        assert!(run.stdout.contains("isn't acknowledged"), "{}", run.stdout);
    }
}

// The write itself refreshes the copy, so its refusal stands in for the
// refresh's notice (FR-009).
mod given_an_older_copy_and_no_acknowledgement_of_this_cli {
    use super::*;

    mod when_a_write_runs {
        use super::*;

        fn act() -> Run {
            let env = Env::with_session();
            env.sql("DELETE FROM skill_acks");
            place(&global_path(&env), &copy_at("0.0.1"));
            write(&env)
        }

        #[test]
        fn then_it_is_refused_with_skill_ack_required() {
            assert_eq!(code(&act()), "SKILL_ACK_REQUIRED");
        }

        #[test]
        fn then_no_notice_is_reported() {
            let run = act();
            assert_eq!(run.json()["notices"], serde_json::json!([]));
        }
    }
}

// An older copy over this CLI's acknowledged version and content, as after
// switching installed builds A, B, then A again at one version: the refresh
// restores a copy already acknowledged (PR #27 round 1, review 6101208011
// Low 2).
mod given_an_older_copy_and_this_clis_skill_acknowledged {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        place(&global_path(&env), &copy_at("0.0.1"));
        env
    }

    mod when_a_write_runs {
        use super::*;

        fn act() -> Run {
            write(&setup())
        }

        #[test]
        fn then_it_succeeds() {
            let run = act();
            assert_eq!(run.code, 0, "{}", run.stdout);
        }

        #[test]
        fn then_the_notice_says_the_copy_needs_no_acknowledgement() {
            let notices = act().json()["notices"].to_string();
            assert!(notices.contains("needs no acknowledgement"), "{notices}");
        }

        #[test]
        fn then_the_notice_does_not_ask_for_skills_ack() {
            let notices = act().json()["notices"].to_string();
            assert!(!notices.contains("skills ack"), "{notices}");
        }
    }

    #[test]
    fn when_the_skill_is_acknowledged_then_it_is_refused_with_no_change() {
        let env = setup();

        let run = env.run(&["--json", "skills", "ack"]);

        assert_eq!(code(&run), "NO_CHANGE");
    }
}

mod given_a_freshly_installed_skill {
    use super::*;

    fn setup() -> Env {
        let env = Env::without_skill();
        env.ok(&["skills", "install", "--harness", "claude-code"]);
        env
    }

    #[test]
    fn when_the_repository_is_initialised_then_it_is_refused_with_skill_ack_required() {
        let env = setup();

        let run = env.run(&["--json", "init"]);

        assert_eq!(code(&run), "SKILL_ACK_REQUIRED");
    }

    #[test]
    fn when_the_skill_is_acknowledged_outside_a_repository_then_it_succeeds() {
        let env = setup();

        let run = env.run_with(&env.outside(), &["skills", "ack"], &[]);

        assert_eq!(run.code, 0, "{}", run.stderr);
    }

    #[test]
    fn when_the_skill_is_acknowledged_then_the_repository_can_be_initialised() {
        let env = setup();
        env.ok(&["skills", "ack"]);

        let run = env.run(&["init"]);

        assert_eq!(run.code, 0, "{}", run.stderr);
    }
}

// `skills ack` refreshes an out-of-date copy like any command, and a copy it
// refreshes now hasn't been read yet.
mod given_an_older_copy_and_no_acknowledgement {
    use super::*;

    fn setup() -> Env {
        let env = Env::without_skill();
        place(&global_path(&env), &copy_at("0.0.1"));
        env
    }

    mod when_the_skill_is_acknowledged {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&["--json", "skills", "ack"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_skill_ack_required() {
            assert_eq!(code(&act().1), "SKILL_ACK_REQUIRED");
        }

        #[test]
        fn then_the_copy_is_refreshed() {
            let (env, _) = act();
            assert!(read(&global_path(&env)).starts_with(SKILL.trim_end()));
        }

        #[test]
        fn then_nothing_is_acknowledged() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["skills", "status"])["data"]["acknowledged"],
                false
            );
        }
    }

    #[test]
    fn when_the_skill_is_acknowledged_twice_then_the_second_succeeds() {
        let env = setup();
        env.run(&["skills", "ack"]);

        let run = env.run(&["skills", "ack"]);

        assert_eq!(run.code, 0, "{}", run.stderr);
    }
}

mod given_a_copy_that_is_not_current {
    use super::*;

    #[test]
    fn when_the_skill_is_acknowledged_with_no_copy_then_it_is_refused_with_skill_missing() {
        let env = Env::without_skill();

        let run = env.run(&["--json", "skills", "ack"]);

        assert_eq!(code(&run), "SKILL_MISSING");
    }

    #[test]
    fn when_the_skill_is_acknowledged_with_a_newer_copy_then_it_is_refused_with_skill_newer_than_cli()
     {
        let env = Env::without_skill();
        place(
            &global_path(&env),
            &copy_at("9.9.9 content: 0000000000000000"),
        );

        let run = env.run(&["--json", "skills", "ack"]);

        assert_eq!(code(&run), "SKILL_NEWER_THAN_CLI");
    }

    #[test]
    fn when_the_skill_is_acknowledged_with_an_older_project_copy_then_it_is_refused_with_skill_project_copy_outdated()
     {
        let env = Env::without_skill();
        env.ok(&["skills", "install", "--harness", "claude-code"]);
        place(&project_path(&env.repo), &copy_at("0.0.1"));

        let run = env.run(&["--json", "skills", "ack"]);

        assert_eq!(code(&run), "SKILL_PROJECT_COPY_OUTDATED");
    }
}

const SKILL: &str = include_str!("../../../skills/orcnotes/SKILL.md");
const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Writes a line in the session log of `s1`.
fn write(env: &Env) -> Run {
    env.run(&["--json", "--session", "s1", "log", "add", "A line."])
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
