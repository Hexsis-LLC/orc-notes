//! The harness hooks through the CLI (retro-findings FR-090, FR-096,
//! FR-100, AC-020, AC-024): `skills install` merges them into Claude Code's
//! `settings.json` and Codex's `hooks.json`, says Codex must trust its hook,
//! refuses invalid settings, `skills status` reports them, the skill gate
//! restores Claude Code's, and `skills remove` restores the files.

mod support;

use serde_json::{Value, json};
use std::path::PathBuf;
use support::Env;

const SETTINGS: &str = r#"{
  "model": "opus",
  "hooks": {
    "Stop": [{"hooks": [{"type": "command", "command": "say done"}]}]
  }
}
"#;

const CODEX_HOOKS: &str =
    r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "echo codex"}]}]}}"#;

fn settings(env: &Env) -> PathBuf {
    env.claude.join("settings.json")
}

fn codex_hooks(env: &Env) -> PathBuf {
    env.codex().join("hooks.json")
}

fn read(path: &PathBuf) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn with_settings() -> Env {
    let env = Env::without_skill();
    std::fs::create_dir_all(env.codex()).unwrap();
    std::fs::write(settings(&env), SETTINGS).unwrap();
    std::fs::write(codex_hooks(&env), CODEX_HOOKS).unwrap();
    env
}

mod given_settings_with_other_hooks_and_keys {
    use super::*;

    #[test]
    fn when_the_skill_is_installed_then_claude_codes_settings_run_orc_notes_on_session_start() {
        let env = with_settings();
        env.ok(&["skills", "install"]);
        let value: Value = serde_json::from_str(&read(&settings(&env))).unwrap();
        assert_eq!(
            value["hooks"]["SessionStart"][0]["hooks"][0]["command"],
            json!("orcnotes session context --harness claude-code")
        );
    }

    #[test]
    fn when_the_skill_is_installed_then_the_other_hook_and_key_stay() {
        let env = with_settings();
        env.ok(&["skills", "install"]);
        let value: Value = serde_json::from_str(&read(&settings(&env))).unwrap();
        assert_eq!(
            (value["model"].clone(), value["hooks"]["Stop"].clone()),
            (
                json!("opus"),
                json!([{"hooks": [{"type": "command", "command": "say done"}]}])
            )
        );
    }

    #[test]
    fn when_the_skill_is_installed_then_it_says_codex_must_trust_its_hook() {
        let env = with_settings();
        let run = env.ok(&["skills", "install"]);
        assert!(
            run.stdout.contains("open `/hooks` in Codex and trust"),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_skills_status_runs_then_both_harnesses_hooks_are_current() {
        let env = with_settings();
        env.ok(&["skills", "install"]);
        let hooks = env.json(&["skills", "status"])["data"]["hooks"].clone();
        let states: Vec<Value> = hooks
            .as_array()
            .unwrap()
            .iter()
            .map(|hook| json!([hook["harness"], hook["state"]]))
            .collect();
        assert_eq!(
            states,
            vec![
                json!(["claude-code", "current"]),
                json!(["codex", "current"])
            ]
        );
    }

    #[test]
    fn when_the_skill_is_installed_and_removed_then_both_files_are_their_old_bytes() {
        let env = with_settings();
        env.ok(&["skills", "install"]);
        env.ok(&["skills", "remove"]);
        assert_eq!(
            (read(&settings(&env)), read(&codex_hooks(&env))),
            (SETTINGS.to_owned(), CODEX_HOOKS.to_owned())
        );
    }
}

mod given_settings_that_arent_valid_json {
    use super::*;

    fn invalid() -> Env {
        let env = Env::without_skill();
        std::fs::write(settings(&env), "{\"model\": ").unwrap();
        env
    }

    #[test]
    fn when_the_skill_is_installed_then_it_is_refused_as_harness_settings_invalid() {
        let run = invalid().run(&["--json", "skills", "install"]);
        assert_eq!(
            run.json()["error"]["code"],
            json!("HARNESS_SETTINGS_INVALID")
        );
    }

    #[test]
    fn when_the_skill_is_installed_then_nothing_is_written() {
        let env = invalid();
        env.run(&["skills", "install"]);
        assert_eq!(
            (read(&settings(&env)), env.claude.join("CLAUDE.md").exists()),
            ("{\"model\": ".to_owned(), false)
        );
    }
}

mod given_the_skill_installed_but_claude_codes_hooks_missing {
    use super::*;

    #[test]
    fn when_a_write_runs_then_the_hooks_are_installed_with_a_notice() {
        let env = Env::with_session();
        std::fs::write(settings(&env), "{}").unwrap();
        let run = env.run(&["--session", "s1", "log", "add", "A line."]);
        assert!(
            run.stdout
                .contains("notice: Installed the Orc Notes hooks in")
                && read(&settings(&env)).contains("orcnotes session context"),
            "{}",
            run.stdout
        );
    }
}
