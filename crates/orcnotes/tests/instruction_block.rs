//! The instruction block through the CLI (retro-findings FR-080 to FR-088,
//! AC-019): `skills install` writes it into Claude Code's and Codex's
//! user-level files under `CLAUDE_CONFIG_DIR` and `CODEX_HOME`, session and
//! instruction changes refresh it, a hand edit is refused, `skills remove`
//! restores the files byte for byte, and no file in the repository changes.

mod support;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use support::Env;

const CLAUDE_TEXT: &str = "# My Claude rules\n\nBe brief.\n";
const CODEX_TEXT: &str = "# My Codex rules\n\nNo trailing newline";

fn claude_file(env: &Env) -> PathBuf {
    env.claude.join("CLAUDE.md")
}

fn codex_file(env: &Env) -> PathBuf {
    env.codex().join("AGENTS.md")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// An environment whose Claude Code and Codex folders hold instruction
/// files of their own, before the skill is installed.
fn with_own_files() -> Env {
    let env = Env::without_skill();
    std::fs::create_dir_all(env.codex()).unwrap();
    std::fs::write(claude_file(&env), CLAUDE_TEXT).unwrap();
    std::fs::write(codex_file(&env), CODEX_TEXT).unwrap();
    env
}

/// [`with_own_files`] with the skill installed and acknowledged, the
/// workspace initialised, and s1 started in Claude Code.
fn installed() -> Env {
    let env = with_own_files();
    env.ok(&["skills", "install"]);
    env.ok(&["skills", "ack"]);
    env.ok(&["init"]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env.ack_pending("s1");
    env
}

/// The files in the repository, by path, with their bytes.
fn repository_files(env: &Env) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(dir: &Path, found: &mut Vec<(PathBuf, Vec<u8>)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else {
                found.push((path.clone(), std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut found = Vec::new();
    walk(&env.repo, &mut found);
    found.sort();
    found
}

mod given_instruction_files_of_their_own {
    use super::*;

    #[test]
    fn when_the_skill_is_installed_then_claude_codes_file_keeps_its_text_before_the_block() {
        let env = with_own_files();
        env.ok(&["skills", "install"]);
        let text = read(&claude_file(&env));
        assert!(
            text.starts_with(CLAUDE_TEXT) && text.contains("<!-- orcnotes:block:start"),
            "{text}"
        );
    }

    #[test]
    fn when_the_skill_is_installed_then_codexs_file_holds_the_block() {
        let env = with_own_files();
        env.ok(&["skills", "install"]);
        let text = read(&codex_file(&env));
        assert!(
            text.starts_with(CODEX_TEXT) && text.contains("<!-- orcnotes:block:end -->"),
            "{text}"
        );
    }

    #[test]
    fn when_the_skill_is_installed_then_the_block_holds_the_rule_to_resume() {
        let env = with_own_files();
        env.ok(&["skills", "install"]);
        assert!(
            read(&claude_file(&env))
                .contains("run `orcnotes session resume <name>` before your next write"),
            "{}",
            read(&claude_file(&env))
        );
    }

    #[test]
    fn when_the_skill_is_installed_then_no_database_is_created() {
        let env = with_own_files();
        env.ok(&["skills", "install"]);
        assert!(!env.data.join("orcnotes.db").exists());
    }

    #[test]
    fn when_the_skill_is_installed_and_removed_then_both_files_are_their_old_bytes() {
        let env = with_own_files();
        env.ok(&["skills", "install"]);
        env.ok(&["skills", "remove"]);
        assert_eq!(
            (read(&claude_file(&env)), read(&codex_file(&env))),
            (CLAUDE_TEXT.to_owned(), CODEX_TEXT.to_owned())
        );
    }
}

mod given_no_instruction_files {
    use super::*;

    #[test]
    fn when_the_skill_is_installed_and_removed_then_neither_file_is_left() {
        let env = Env::without_skill();
        env.ok(&["skills", "install"]);
        env.ok(&["skills", "remove"]);
        assert_eq!(
            (claude_file(&env).exists(), codex_file(&env).exists()),
            (false, false)
        );
    }
}

mod given_the_block_installed_and_a_session_started {
    use super::*;

    #[test]
    fn when_the_session_has_started_then_claude_codes_block_lists_it() {
        let env = installed();
        assert!(
            read(&claude_file(&env)).contains("session s1, claude-code"),
            "{}",
            read(&claude_file(&env))
        );
    }

    #[test]
    fn when_the_session_has_started_then_codexs_block_doesnt_list_it() {
        let env = installed();
        assert!(!read(&codex_file(&env)).contains("session s1"));
    }

    #[test]
    fn when_a_start_instruction_is_added_then_the_block_holds_it() {
        let env = installed();
        env.write(&[
            "instructions",
            "add",
            "Read the plan first.",
            "--layer",
            "workspace",
            "--cadence",
            "start",
        ]);
        assert!(
            read(&claude_file(&env)).contains("Read the plan first."),
            "{}",
            read(&claude_file(&env))
        );
    }

    #[test]
    fn when_the_session_closes_then_the_block_no_longer_lists_it() {
        let env = installed();
        env.ack_close("s1");
        env.ok(&["session", "close", "s1"]);
        assert!(!read(&claude_file(&env)).contains("session s1"));
    }

    #[test]
    fn when_an_entry_is_added_then_the_block_holds_no_entry_title() {
        let env = installed();
        env.write(&[
            "entry",
            "add",
            "Secret title",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        assert!(!read(&claude_file(&env)).contains("Secret title"));
    }

    #[test]
    fn when_the_skill_is_installed_again_then_neither_file_changes() {
        let env = installed();
        let before = (read(&claude_file(&env)), read(&codex_file(&env)));
        env.ok(&["skills", "install"]);
        assert_eq!(before, (read(&claude_file(&env)), read(&codex_file(&env))));
    }

    #[test]
    fn when_skills_status_runs_then_both_blocks_are_current() {
        let env = installed();
        let blocks = env.json(&["skills", "status"])["data"]["blocks"].clone();
        let states: Vec<Value> = blocks
            .as_array()
            .unwrap()
            .iter()
            .map(|block| json!([block["harness"], block["state"]]))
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
    fn when_it_works_then_no_file_in_the_repository_changes() {
        let env = with_own_files();
        let before = repository_files(&env);
        env.ok(&["skills", "install"]);
        env.ok(&["skills", "ack"]);
        env.ok(&["init"]);
        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        env.ack_pending("s1");
        env.write(&["log", "add", "A line."]);
        env.ok(&["skills", "remove"]);
        assert_eq!(repository_files(&env), before);
    }
}

mod given_a_block_edited_by_hand {
    use super::*;

    fn edited() -> Env {
        let env = installed();
        let path = claude_file(&env);
        let text = read(&path).replace("before your next write", "whenever");
        std::fs::write(&path, text).unwrap();
        env
    }

    #[test]
    fn when_the_skill_is_installed_then_it_is_refused_as_instruction_block_edited() {
        let run = edited().run(&["--json", "skills", "install"]);
        assert_eq!(
            run.json()["error"]["code"],
            json!("INSTRUCTION_BLOCK_EDITED")
        );
    }

    #[test]
    fn when_a_write_runs_then_it_is_refused_as_instruction_block_edited() {
        let env = edited();
        let run = env.run(&["--json", "--session", "s1", "log", "add", "A line."]);
        assert_eq!(
            run.json()["error"]["code"],
            json!("INSTRUCTION_BLOCK_EDITED")
        );
    }

    #[test]
    fn when_skills_status_runs_then_its_block_is_edited() {
        let env = edited();
        let blocks = env.json(&["skills", "status"])["data"]["blocks"].clone();
        assert_eq!(blocks[0]["state"], json!("edited"));
    }

    #[test]
    fn when_the_refusals_advice_is_followed_then_the_skill_installs_again() {
        let env = edited();
        let path = claude_file(&env);
        let text = read(&path);
        let start = text.find("<!-- orcnotes:block:start").unwrap();
        std::fs::write(&path, &text[..start]).unwrap();
        let run = env.run(&["skills", "install"]);
        assert_eq!(run.code, 0, "{}", run.stderr);
    }
}

mod given_the_skill_installed_but_claude_codes_block_missing {
    use super::*;

    #[test]
    fn when_a_write_runs_then_the_block_is_installed_with_a_notice() {
        let env = installed();
        std::fs::write(claude_file(&env), CLAUDE_TEXT).unwrap();
        let run = env.run(&["--session", "s1", "log", "add", "A line."]);
        assert!(
            run.stdout
                .contains("notice: Installed the Orc Notes instruction block in")
                && read(&claude_file(&env)).contains("<!-- orcnotes:block:start"),
            "{}",
            run.stdout
        );
    }
}

mod given_a_codex_override_file_with_text {
    use super::*;

    #[test]
    fn when_the_skill_is_installed_then_the_block_goes_into_the_override_file() {
        let env = with_own_files();
        let over = env.codex().join("AGENTS.override.md");
        std::fs::write(&over, "Override.\n").unwrap();
        env.ok(&["skills", "install"]);
        assert_eq!(
            (
                read(&over).contains("<!-- orcnotes:block:start"),
                read(&codex_file(&env))
            ),
            (true, CODEX_TEXT.to_owned())
        );
    }
}
