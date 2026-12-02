//! The instruction block (retro-findings FR-080 to FR-087, AC-019): what it
//! holds and in what order, its 6,000-character limit, its markers and hash,
//! refusing a block edited by hand, and taking it out byte for byte.

mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::block::{self, Harness, State, Wrote};
use orcnotes_core::instruction::{self, Cadence, Layer};
use orcnotes_core::session;
use std::path::{Path, PathBuf};
use support::TestWorkspace;
use tempfile::TempDir;

/// A workspace at `/repos/test` with the open sessions `s1` in Claude Code
/// and `s2` in Codex.
fn setup() -> TestWorkspace {
    let mut test = TestWorkspace::new();
    let workspace = test.workspace.clone();
    test.write(|tx| session::start(tx, &workspace, "s1", "claude-code"));
    test.write(|tx| session::start(tx, &workspace, "s2", "codex"));
    test
}

fn content(test: &mut TestWorkspace, harness: Harness) -> String {
    test.read(|tx| block::content(tx, harness, None))
}

fn add_instruction(test: &mut TestWorkspace, layer: Layer, harness: Option<&str>, text: &str) {
    let workspace = test.workspace.clone();
    test.write(|tx| {
        instruction::add(
            tx,
            layer,
            harness,
            (layer == Layer::Workspace).then_some(&workspace),
            Cadence::Start,
            text,
            None,
        )
    });
}

/// A temporary folder with the file `name` holding `text`, or no file.
fn file(name: &str, text: Option<&str>) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    if let Some(text) = text {
        std::fs::write(&path, text).unwrap();
    }
    (dir, path)
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

const INNER: &str = "## Orc Notes\n\nThe rule.\n";

mod given_a_workspace_with_sessions_in_two_harnesses {
    use super::*;

    #[test]
    fn when_claude_codes_content_is_built_then_it_opens_with_the_rule() {
        let text = content(&mut setup(), Harness::ClaudeCode);
        let rule = text.find(block::RULE).unwrap();
        let sessions = text.find("Open sessions").unwrap();
        assert!(rule < sessions, "{text}");
    }

    #[test]
    fn when_claude_codes_content_is_built_then_it_lists_its_session_by_the_workspaces_folder() {
        let text = content(&mut setup(), Harness::ClaudeCode);
        assert!(
            text.contains("- /repos/test (workspace test): session s1, claude-code"),
            "{text}"
        );
    }

    #[test]
    fn when_claude_codes_content_is_built_then_it_leaves_out_the_codex_session() {
        let text = content(&mut setup(), Harness::ClaudeCode);
        assert!(!text.contains("session s2"), "{text}");
    }

    #[test]
    fn when_codexs_content_is_built_then_it_lists_the_codex_session() {
        let text = content(&mut setup(), Harness::Codex);
        assert!(text.contains("session s2, codex"), "{text}");
    }

    #[test]
    fn when_a_session_closes_then_the_content_leaves_it_out() {
        let mut test = setup();
        test.write(|tx| {
            Ok(tx.execute(
                "UPDATE sessions SET closed_at = 'now' WHERE name = 's1'",
                [],
            )?)
        });
        let text = content(&mut test, Harness::ClaudeCode);
        assert!(!text.contains("session s1"), "{text}");
    }
}

mod given_start_instructions_on_every_layer {
    use super::*;

    fn setup_instructions() -> TestWorkspace {
        let mut test = setup();
        add_instruction(&mut test, Layer::Global, None, "Global rule.");
        add_instruction(
            &mut test,
            Layer::Harness,
            Some("claude-code"),
            "Claude rule.",
        );
        add_instruction(&mut test, Layer::Harness, Some("codex"), "Codex rule.");
        add_instruction(&mut test, Layer::Workspace, None, "Workspace rule.");
        test
    }

    #[test]
    fn when_claude_codes_content_is_built_then_it_holds_the_global_its_harnesss_and_the_workspaces()
    {
        let text = content(&mut setup_instructions(), Harness::ClaudeCode);
        let held: Vec<bool> = [
            "Global rule.",
            "Claude rule.",
            "Codex rule.",
            "Workspace rule.",
        ]
        .iter()
        .map(|rule| text.contains(rule))
        .collect();
        assert_eq!(held, vec![true, true, false, true], "{text}");
    }

    #[test]
    fn when_claude_codes_content_is_built_then_each_instruction_names_its_id() {
        let text = content(&mut setup_instructions(), Harness::ClaudeCode);
        assert!(
            text.lines()
                .any(|line| line.starts_with("- i") && line.ends_with("Global rule.")),
            "{text}"
        );
    }
}

mod given_a_start_instruction_of_300_characters_over_three_lines {
    use super::*;

    #[test]
    fn when_the_content_is_built_then_it_is_one_line_of_at_most_200_characters() {
        let mut test = setup();
        let long = format!(
            "{}\n{}\n{}",
            "a".repeat(100),
            "b".repeat(100),
            "c".repeat(98)
        );
        add_instruction(&mut test, Layer::Global, None, &long);
        let text = content(&mut test, Harness::ClaudeCode);
        let line = text.lines().find(|line| line.contains("aaaa")).unwrap();
        let instruction = line.split_once("): ").unwrap().1;
        assert!(instruction.chars().count() <= 200, "{line}");
    }
}

mod given_more_start_instructions_than_fit {
    use super::*;

    fn setup_many() -> TestWorkspace {
        let mut test = setup();
        for n in 0..60 {
            add_instruction(
                &mut test,
                Layer::Global,
                None,
                &format!("Rule {n}: {}", "x".repeat(150)),
            );
        }
        test
    }

    #[test]
    fn when_the_block_is_rendered_then_it_is_at_most_6000_characters() {
        let text = content(&mut setup_many(), Harness::ClaudeCode);
        assert!(block::render(&text).chars().count() <= block::LIMIT);
    }

    #[test]
    fn when_the_content_is_built_then_it_counts_the_instructions_left_out_and_names_no_session() {
        let text = content(&mut setup_many(), Harness::ClaudeCode);
        let line = text
            .lines()
            .find(|line| line.contains("left out to keep this block short"))
            .unwrap_or_default();
        assert!(
            line.contains(" start instructions left out")
                && !line.contains("sessions left out")
                && line.contains("`orcnotes instructions --session <name>`"),
            "{line}"
        );
    }
}

mod given_an_entry_with_a_title_and_a_next_step {
    use super::*;

    #[test]
    fn when_the_content_is_built_then_it_holds_neither() {
        let mut test = setup();
        let s1 = test.read(|tx| {
            let workspace = orcnotes_core::workspace::find(
                tx,
                &orcnotes_core::detect::Locator::Repository("/repos/test".into()),
            )?;
            session::find(tx, &workspace, "s1")
        });
        support::add_entry(&mut test, &s1, "Secret title", "work", "doing");
        let text = content(&mut test, Harness::ClaudeCode);
        assert!(
            !text.contains("Secret title") && !text.contains(support::NEXT_STEP),
            "{text}"
        );
    }
}

mod given_a_file_with_text_of_its_own {
    use super::*;

    const MINE: &str = "# My rules\n\nBe kind.\n";

    #[test]
    fn when_the_block_is_written_then_the_files_own_text_is_kept_before_it() {
        let (_dir, path) = file("CLAUDE.md", Some(MINE));
        block::write(&path, INNER).unwrap();
        assert!(read(&path).starts_with(MINE));
    }

    #[test]
    fn when_the_block_is_written_then_it_reads_as_current() {
        let (_dir, path) = file("CLAUDE.md", Some(MINE));
        block::write(&path, INNER).unwrap();
        assert_eq!(block::state(&path, INNER).unwrap(), State::Current);
    }

    #[test]
    fn when_the_block_is_written_twice_then_the_second_write_changes_nothing() {
        let (_dir, path) = file("CLAUDE.md", Some(MINE));
        block::write(&path, INNER).unwrap();
        assert_eq!(block::write(&path, INNER).unwrap(), Wrote::Nothing);
    }

    #[test]
    fn when_the_block_is_written_then_its_start_marker_names_the_version_and_the_hash() {
        let (_dir, path) = file("CLAUDE.md", Some(MINE));
        block::write(&path, INNER).unwrap();
        let marker = format!(
            "<!-- orcnotes:block:start v={} sha256=",
            orcnotes_core::VERSION
        );
        assert!(read(&path).contains(&marker), "{}", read(&path));
    }

    #[test]
    fn when_other_content_is_written_then_the_block_is_replaced_in_place() {
        let (_dir, path) = file("CLAUDE.md", Some(MINE));
        block::write(&path, INNER).unwrap();
        std::fs::write(&path, format!("{}After.\n", read(&path))).unwrap();
        block::write(&path, "## Orc Notes\n\nAnother rule.\n").unwrap();
        let text = read(&path);
        assert!(
            text.starts_with(MINE) && text.ends_with("<!-- orcnotes:block:end -->\nAfter.\n"),
            "{text}"
        );
    }

    #[test]
    fn when_the_block_is_written_and_removed_then_the_file_is_its_old_bytes() {
        let (_dir, path) = file("CLAUDE.md", Some(MINE));
        block::write(&path, INNER).unwrap();
        block::remove(&path).unwrap();
        assert_eq!(read(&path), MINE);
    }

    #[cfg(unix)]
    #[test]
    fn when_the_block_is_written_then_the_files_permissions_are_kept() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, path) = file("CLAUDE.md", Some(MINE));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
        block::write(&path, INNER).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
    }
}

mod given_a_file_whose_text_doesnt_end_in_a_line_break {
    use super::*;

    #[test]
    fn when_the_block_is_written_and_removed_then_the_file_is_its_old_bytes() {
        let (_dir, path) = file("AGENTS.md", Some("No newline at the end"));
        block::write(&path, INNER).unwrap();
        block::remove(&path).unwrap();
        assert_eq!(read(&path), "No newline at the end");
    }
}

mod given_no_file {
    use super::*;

    #[test]
    fn when_the_block_is_written_then_the_file_holds_only_the_block() {
        let (_dir, path) = file("CLAUDE.md", None);
        block::write(&path, INNER).unwrap();
        let text = read(&path);
        assert!(
            text.starts_with("<!-- orcnotes:block:start")
                && text.ends_with("<!-- orcnotes:block:end -->\n")
                && text.contains(INNER),
            "{text}"
        );
    }

    #[test]
    fn when_the_block_is_written_then_it_records_that_orc_notes_created_the_file() {
        let (_dir, path) = file("CLAUDE.md", None);
        block::write(&path, INNER).unwrap();
        assert!(
            read(&path).contains("<!-- orcnotes:block:added created=yes newline=no -->"),
            "{}",
            read(&path)
        );
    }

    #[test]
    fn when_the_block_is_written_and_removed_then_the_file_is_gone() {
        let (_dir, path) = file("CLAUDE.md", None);
        block::write(&path, INNER).unwrap();
        block::remove(&path).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn when_its_state_is_read_then_it_is_missing() {
        let (_dir, path) = file("CLAUDE.md", None);
        assert_eq!(block::state(&path, INNER).unwrap(), State::Missing);
    }
}

mod given_a_block_edited_by_hand {
    use super::*;

    fn edited() -> (TempDir, PathBuf, String) {
        let (dir, path) = file("CLAUDE.md", Some("Mine.\n"));
        block::write(&path, INNER).unwrap();
        let text = read(&path).replace("The rule.", "My rule.");
        std::fs::write(&path, &text).unwrap();
        (dir, path, text)
    }

    #[test]
    fn when_its_state_is_read_then_it_is_edited() {
        let (_dir, path, _) = edited();
        assert_eq!(block::state(&path, INNER).unwrap(), State::Edited);
    }

    #[test]
    fn when_the_block_is_written_then_it_is_refused_as_instruction_block_edited() {
        let (_dir, path, _) = edited();
        let error = block::write(&path, INNER).unwrap_err();
        assert_eq!(error.code, ErrorCode::InstructionBlockEdited);
    }

    #[test]
    fn when_the_block_is_written_then_the_file_is_unchanged() {
        let (_dir, path, text) = edited();
        let _ = block::write(&path, INNER);
        assert_eq!(read(&path), text);
    }

    #[test]
    fn when_the_block_is_removed_then_it_is_refused_as_instruction_block_edited() {
        let (_dir, path, _) = edited();
        let error = block::remove(&path).unwrap_err();
        assert_eq!(error.code, ErrorCode::InstructionBlockEdited);
    }

    #[test]
    fn when_the_advice_is_followed_then_the_block_is_written_again() {
        let (_dir, path, text) = edited();
        let start = text.find("<!-- orcnotes:block:start").unwrap();
        std::fs::write(&path, &text[..start]).unwrap();
        block::write(&path, INNER).unwrap();
        assert_eq!(block::state(&path, INNER).unwrap(), State::Current);
    }
}

mod given_a_start_marker_with_no_end_marker {
    use super::*;

    #[test]
    fn when_its_state_is_read_then_it_is_edited() {
        let broken = block::render(INNER).replace("<!-- orcnotes:block:end -->\n", "");
        let (_dir, path) = file("CLAUDE.md", Some(&broken));
        assert_eq!(block::state(&path, INNER).unwrap(), State::Edited);
    }
}

mod given_two_blocks {
    use super::*;

    #[test]
    fn when_the_block_is_written_then_it_is_refused_as_instruction_block_edited() {
        let twice = format!("{}{}", block::render(INNER), block::render(INNER));
        let (_dir, path) = file("CLAUDE.md", Some(&twice));
        let error = block::write(&path, INNER).unwrap_err();
        assert_eq!(error.code, ErrorCode::InstructionBlockEdited);
    }
}

mod given_a_block_written_by_an_older_version {
    use super::*;

    #[test]
    fn when_its_state_is_read_then_it_is_outdated() {
        let old = block::render(INNER).replace(&format!("v={}", orcnotes_core::VERSION), "v=0.0.1");
        let (_dir, path) = file("CLAUDE.md", Some(&old));
        assert_eq!(block::state(&path, INNER).unwrap(), State::Outdated);
    }
}

#[cfg(unix)]
mod given_an_instruction_file_that_is_a_symbolic_link {
    use super::*;

    #[test]
    fn when_the_block_is_written_then_it_is_refused_and_the_target_is_unchanged() {
        let (dir, target) = file("dotfiles-CLAUDE.md", Some("Mine.\n"));
        let link = dir.path().join("CLAUDE.md");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let refused = block::write(&link, INNER).is_err();
        assert_eq!((refused, read(&target)), (true, "Mine.\n".to_owned()));
    }
}

mod given_a_codex_folder {
    use super::*;

    #[test]
    fn when_its_override_file_is_empty_then_the_block_goes_into_agents_md() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("AGENTS.override.md"), "  \n").unwrap();
        assert_eq!(
            block::codex_file_in(dir.path()),
            dir.path().join("AGENTS.md")
        );
    }

    #[test]
    fn when_its_override_file_has_text_then_the_block_goes_into_the_override_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("AGENTS.override.md"), "Override.\n").unwrap();
        assert_eq!(
            block::codex_file_in(dir.path()),
            dir.path().join("AGENTS.override.md")
        );
    }
}

mod given_a_block_in_a_file_with_crlf_line_endings {
    use super::*;

    #[test]
    fn when_the_block_is_written_into_it_then_the_block_uses_crlf_too() {
        let (_dir, path) = file("CLAUDE.md", Some("Mine.\r\nMore.\r\n"));
        block::write(&path, INNER).unwrap();
        let text = read(&path);
        assert!(
            text.contains("<!-- orcnotes:block:end -->\r\n")
                && !text.replace("\r\n", "").contains('\n'),
            "{text:?}"
        );
    }

    #[test]
    fn when_an_editor_turns_its_line_endings_to_lf_then_it_reads_as_current() {
        let (_dir, path) = file("CLAUDE.md", Some("Mine.\r\nMore.\r\n"));
        block::write(&path, INNER).unwrap();
        std::fs::write(&path, read(&path).replace("\r\n", "\n")).unwrap();
        assert_eq!(block::state(&path, INNER).unwrap(), State::Current);
    }

    #[test]
    fn when_the_block_is_written_and_removed_then_the_file_is_its_old_bytes() {
        let (_dir, path) = file("CLAUDE.md", Some("Mine.\r\nNo break at the end"));
        block::write(&path, INNER).unwrap();
        block::remove(&path).unwrap();
        assert_eq!(read(&path), "Mine.\r\nNo break at the end");
    }
}

#[cfg(unix)]
mod given_a_file_with_two_hard_links {
    use super::*;

    #[test]
    fn when_the_block_is_written_then_it_is_refused_and_both_links_are_unchanged() {
        let (dir, path) = file("CLAUDE.md", Some("Mine.\n"));
        let other = dir.path().join("other.md");
        std::fs::hard_link(&path, &other).unwrap();
        let refused = block::write(&path, INNER).is_err();
        assert_eq!(
            (refused, read(&path), read(&other)),
            (true, "Mine.\n".to_owned(), "Mine.\n".to_owned())
        );
    }
}
