mod support;

use ornotes_core::ErrorCode;
use support::Env;

// The skill must teach the strict CLI in the same change as the CLI (FR-042):
// an agent reads only the skill, so a command or refusal it doesn't name is
// one the agent meets unprepared.
mod given_the_repository_skill {
    use super::*;

    #[test]
    fn then_it_names_every_top_level_command() {
        let missing: Vec<String> = top_level_commands()
            .into_iter()
            .filter(|command| !SKILL.contains(&format!("`ornotes {command}")))
            .collect();
        assert!(missing.is_empty(), "the skill doesn't name {missing:?}");
    }

    #[test]
    fn then_it_names_every_error_code_the_strict_cli_added() {
        let missing: Vec<&str> = strict_cli_codes()
            .into_iter()
            .filter(|code| !SKILL.contains(&format!("`{code}`")))
            .collect();
        assert!(missing.is_empty(), "the skill doesn't name {missing:?}");
    }

    #[test]
    fn then_it_has_a_human_notes_section() {
        assert!(SKILL.lines().any(|line| line == "## Human notes"));
    }

    #[test]
    fn then_its_human_notes_section_names_the_style_rule() {
        assert!(skill_section("## Human notes").contains("ASD-STE100"));
    }

    #[test]
    fn then_it_mentions_ornotes_session_only_to_say_it_was_removed() {
        let other: Vec<&str> = SKILL
            .lines()
            .filter(|line| line.contains("ORNOTES_SESSION") && !line.contains("was removed"))
            .collect();
        assert!(other.is_empty(), "{other:?}");
    }
}

const SKILL: &str = include_str!("../../../skills/ornotes/SKILL.md");

/// The top-level commands `ornotes --help` lists, leaving out clap's `help`.
fn top_level_commands() -> Vec<String> {
    let help = Env::without_skill().ok(&["--help"]).stdout;
    let commands: Vec<String> = help
        .lines()
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .take_while(|line| !line.trim().is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_owned)
        .collect();
    assert!(!commands.is_empty(), "no commands in: {help}");
    commands
}

/// The codes the strict-CLI track added, `NOT_INSTALLED_CLI` to
/// `STALE_SESSIONS` in [`ErrorCode::ALL`].
fn strict_cli_codes() -> Vec<&'static str> {
    let codes: Vec<&'static str> = ErrorCode::ALL.iter().map(|code| code.as_str()).collect();
    let first = codes.iter().position(|code| *code == "NOT_INSTALLED_CLI");
    let last = codes.iter().position(|code| *code == "STALE_SESSIONS");
    let (Some(first), Some(last)) = (first, last) else {
        panic!("the strict-CLI codes moved: {codes:?}");
    };
    codes[first..=last].to_vec()
}

/// The text of a `## ` section of the skill, up to the next one.
fn skill_section(heading: &str) -> &'static str {
    let start = SKILL.find(heading).expect("the skill has the section");
    let rest = &SKILL[start + heading.len()..];
    &rest[..rest.find("\n## ").unwrap_or(rest.len())]
}
