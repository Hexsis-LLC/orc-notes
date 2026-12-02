//! The harness hooks (retro-findings FR-090, FR-096, FR-100, NFR-007,
//! AC-020, AC-024): merged into Claude Code's `settings.json` and Codex's
//! `hooks.json` beside every other key and hook, found again by their
//! command, refused in settings that aren't valid JSON, and taken out byte
//! for byte.

use orcnotes_core::ErrorCode;
use orcnotes_core::block::Harness;
use orcnotes_core::hooks::{self, File, State, Wrote};
use serde_json::{Value, json};
use std::path::PathBuf;
use tempfile::TempDir;

const SETTINGS: &str = r#"{
  "model": "opus",
  "hooks": {
    "SessionStart": [
      {"matcher": "startup", "hooks": [{"type": "command", "command": "echo hi"}]}
    ],
    "Stop": [{"hooks": [{"type": "command", "command": "say done"}]}]
  },
  "permissions": {"allow": ["Bash(ls:*)"]}
}
"#;

const CLAUDE_START: &str = "orcnotes session context --harness claude-code";
const CLAUDE_PRE: &str = "orcnotes session context --harness claude-code --pre-compact";

fn file(harness: Harness, text: Option<&str>) -> (TempDir, File) {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join(match harness {
        Harness::ClaudeCode => "settings.json",
        Harness::Codex => "hooks.json",
    });
    if let Some(text) = text {
        std::fs::write(&path, text).unwrap();
    }
    (dir, File { harness, path })
}

fn read(file: &File) -> String {
    std::fs::read_to_string(&file.path).unwrap()
}

fn parsed(file: &File) -> Value {
    serde_json::from_str(&read(file)).unwrap()
}

/// The commands of `event`'s hooks, in order.
fn commands(value: &Value, event: &str) -> Vec<String> {
    value["hooks"][event]
        .as_array()
        .map(|groups| {
            groups
                .iter()
                .flat_map(|group| group["hooks"].as_array().cloned().unwrap_or_default())
                .map(|hook| hook["command"].as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

mod given_claude_code_settings_with_other_keys_and_hooks {
    use super::*;

    fn installed() -> (TempDir, File) {
        let (dir, file) = file(Harness::ClaudeCode, Some(SETTINGS));
        hooks::install(&file).unwrap();
        (dir, file)
    }

    #[test]
    fn when_the_hooks_are_installed_then_session_start_runs_orc_notes_beside_the_other_hook() {
        let (_dir, file) = installed();
        assert_eq!(
            commands(&parsed(&file), "SessionStart"),
            vec![CLAUDE_START.to_owned(), "echo hi".to_owned()]
        );
    }

    #[test]
    fn when_the_hooks_are_installed_then_pre_compact_runs_orc_notes() {
        let (_dir, file) = installed();
        assert_eq!(
            commands(&parsed(&file), "PreCompact"),
            vec![CLAUDE_PRE.to_owned()]
        );
    }

    #[test]
    fn when_the_hooks_are_installed_then_the_session_start_hook_matches_compact() {
        let (_dir, file) = installed();
        assert_eq!(
            parsed(&file)["hooks"]["SessionStart"][0]["matcher"],
            json!("startup|resume|compact")
        );
    }

    #[test]
    fn when_the_hooks_are_installed_then_the_other_keys_and_hooks_are_unchanged() {
        let (_dir, file) = installed();
        let value = parsed(&file);
        assert_eq!(
            (
                value["model"].clone(),
                value["permissions"].clone(),
                value["hooks"]["Stop"].clone()
            ),
            (
                json!("opus"),
                json!({"allow": ["Bash(ls:*)"]}),
                json!([{"hooks": [{"type": "command", "command": "say done"}]}])
            )
        );
    }

    #[test]
    fn when_the_hooks_are_installed_then_their_state_is_current() {
        let (_dir, file) = installed();
        assert_eq!(hooks::state(&file).unwrap(), State::Current);
    }

    #[test]
    fn when_the_hooks_are_installed_twice_then_the_second_install_writes_nothing() {
        let (_dir, file) = installed();
        assert_eq!(hooks::install(&file).unwrap(), Wrote::Nothing);
    }

    #[test]
    fn when_the_hooks_are_installed_and_removed_then_the_file_is_its_old_bytes() {
        let (_dir, file) = installed();
        hooks::remove(&file).unwrap();
        assert_eq!(read(&file), SETTINGS);
    }
}

mod given_settings_with_no_hooks {
    use super::*;

    const PLAIN: &str = "{\n  \"model\": \"opus\"\n}\n";

    #[test]
    fn when_the_hooks_are_installed_then_the_settings_are_valid_json_with_both_hooks() {
        let (_dir, file) = file(Harness::ClaudeCode, Some(PLAIN));
        hooks::install(&file).unwrap();
        let value = parsed(&file);
        assert_eq!(
            (
                commands(&value, "SessionStart"),
                commands(&value, "PreCompact")
            ),
            (vec![CLAUDE_START.to_owned()], vec![CLAUDE_PRE.to_owned()])
        );
    }

    #[test]
    fn when_the_hooks_are_installed_and_removed_then_the_file_is_its_old_bytes() {
        let (_dir, file) = file(Harness::ClaudeCode, Some(PLAIN));
        hooks::install(&file).unwrap();
        hooks::remove(&file).unwrap();
        assert_eq!(read(&file), PLAIN);
    }
}

mod given_empty_settings {
    use super::*;

    #[test]
    fn when_the_hooks_are_installed_and_removed_then_the_file_is_its_old_bytes() {
        let (_dir, file) = file(Harness::ClaudeCode, Some("{}"));
        hooks::install(&file).unwrap();
        hooks::remove(&file).unwrap();
        assert_eq!(read(&file), "{}");
    }
}

mod given_codex_hooks_with_an_empty_hooks_object {
    use super::*;

    #[test]
    fn when_the_hook_is_installed_and_removed_then_the_file_is_its_old_bytes() {
        let (_dir, file) = file(Harness::Codex, Some(r#"{"hooks": {}}"#));
        hooks::install(&file).unwrap();
        hooks::remove(&file).unwrap();
        assert_eq!(read(&file), r#"{"hooks": {}}"#);
    }
}

mod given_settings_whose_hooks_lack_the_events {
    use super::*;

    const OTHER: &str = r#"{"hooks": {"Stop": []}}"#;

    #[test]
    fn when_the_hooks_are_installed_and_removed_then_the_file_is_its_old_bytes() {
        let (_dir, file) = file(Harness::ClaudeCode, Some(OTHER));
        hooks::install(&file).unwrap();
        hooks::remove(&file).unwrap();
        assert_eq!(read(&file), OTHER);
    }
}

mod given_no_settings_file {
    use super::*;

    #[test]
    fn when_the_hooks_are_installed_then_the_file_holds_them() {
        let (_dir, file) = file(Harness::ClaudeCode, None);
        hooks::install(&file).unwrap();
        assert_eq!(
            commands(&parsed(&file), "SessionStart"),
            vec![CLAUDE_START.to_owned()]
        );
    }

    #[test]
    fn when_the_hooks_are_installed_and_removed_then_the_file_is_gone() {
        let (_dir, file) = file(Harness::ClaudeCode, None);
        hooks::install(&file).unwrap();
        hooks::remove(&file).unwrap();
        assert!(!file.path.exists());
    }

    #[test]
    fn when_its_state_is_read_then_it_is_missing() {
        let (_dir, file) = file(Harness::ClaudeCode, None);
        assert_eq!(hooks::state(&file).unwrap(), State::Missing);
    }
}

mod given_settings_that_arent_valid_json {
    use super::*;

    #[test]
    fn when_the_hooks_are_installed_then_it_is_refused_as_harness_settings_invalid() {
        let (_dir, file) = file(Harness::ClaudeCode, Some("{\"model\": "));
        let error = hooks::install(&file).unwrap_err();
        assert_eq!(error.code, ErrorCode::HarnessSettingsInvalid);
    }

    #[test]
    fn when_the_hooks_are_installed_then_nothing_is_written() {
        let (_dir, file) = file(Harness::ClaudeCode, Some("{\"model\": "));
        let _ = hooks::install(&file);
        assert_eq!(read(&file), "{\"model\": ");
    }
}

mod given_settings_whose_hooks_isnt_an_object {
    use super::*;

    #[test]
    fn when_the_hooks_are_installed_then_it_is_refused_as_harness_settings_invalid() {
        let (_dir, file) = file(Harness::ClaudeCode, Some(r#"{"hooks": []}"#));
        let error = hooks::install(&file).unwrap_err();
        assert_eq!(error.code, ErrorCode::HarnessSettingsInvalid);
    }
}

mod given_an_orc_notes_hook_written_differently {
    use super::*;

    const OLD: &str = r#"{"hooks": {"SessionStart": [{"matcher": "compact", "hooks": [{"type": "command", "command": "orcnotes session context --harness claude-code"}]}]}}"#;

    #[test]
    fn when_its_state_is_read_then_it_is_outdated() {
        let (_dir, file) = file(Harness::ClaudeCode, Some(OLD));
        assert_eq!(hooks::state(&file).unwrap(), State::Outdated);
    }

    #[test]
    fn when_the_hooks_are_installed_then_they_are_current() {
        let (_dir, file) = file(Harness::ClaudeCode, Some(OLD));
        hooks::install(&file).unwrap();
        assert_eq!(hooks::state(&file).unwrap(), State::Current);
    }
}

mod given_codex_hooks_with_another_hook {
    use super::*;

    const CODEX: &str = r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "echo codex"}]}]}}"#;

    #[test]
    fn when_the_hook_is_installed_then_session_start_runs_orc_notes_for_codex() {
        let (_dir, file) = file(Harness::Codex, Some(CODEX));
        hooks::install(&file).unwrap();
        assert_eq!(
            commands(&parsed(&file), "SessionStart"),
            vec![
                "orcnotes session context --harness codex".to_owned(),
                "echo codex".to_owned()
            ]
        );
    }

    #[test]
    fn when_the_hook_is_installed_then_no_pre_compact_hook_is_added() {
        let (_dir, file) = file(Harness::Codex, Some(CODEX));
        hooks::install(&file).unwrap();
        assert_eq!(parsed(&file)["hooks"].get("PreCompact"), None);
    }

    #[test]
    fn when_the_hook_is_installed_and_removed_then_the_file_is_its_old_bytes() {
        let (_dir, file) = file(Harness::Codex, Some(CODEX));
        hooks::install(&file).unwrap();
        hooks::remove(&file).unwrap();
        assert_eq!(read(&file), CODEX);
    }
}
