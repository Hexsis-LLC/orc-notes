mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::types::HumanNote;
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
            .filter(|command| !SKILL.contains(&format!("`orcnotes {command}")))
            .collect();
        assert!(missing.is_empty(), "the skill doesn't name {missing:?}");
    }

    // The subcommands 0.3.0 added are as new to an agent as a top-level
    // command (spec AC-047).
    #[test]
    fn then_it_names_every_subcommand_0_3_0_added() {
        let missing: Vec<&str> = SUBCOMMANDS_0_3_0
            .iter()
            .copied()
            .filter(|command| !SKILL.contains(&format!("`orcnotes {command}")))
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
    fn then_its_human_notes_section_names_the_wait_what_style() {
        assert!(skill_section("## Human notes").contains("Wait What"));
    }

    #[test]
    fn then_its_human_note_example_is_a_note_the_cli_accepts() {
        let example = human_note_example();
        assert!(HumanNote::new(example).is_ok(), "{example}");
    }

    // "Check nothing slipped" must mean running a checkpoint and settling
    // each item, never an answer from memory (spec FR-033, FR-044, AC-047).
    #[test]
    fn then_it_names_orcnotes_checkpoint_run_for_checking_that_nothing_slipped() {
        assert!(
            SKILL.lines().any(|line| line.contains("nothing slipped")
                && line.contains("`orcnotes checkpoint run")),
            "no line ties checking that nothing slipped to `orcnotes checkpoint run`"
        );
    }

    // CLI updates never change a workspace, so the agent removes the old
    // every-10 instruction itself (spec FR-045, AC-047).
    #[test]
    fn then_its_pre_0_3_0_section_gives_the_command_that_removes_the_every_10_instruction() {
        assert!(
            skill_section("## Workspaces from before 0.3.0").contains(
                r#"`orcnotes instructions remove <id> --reason "Replaced by the checkpoint in 0.3.0" --session <name>`"#
            )
        );
    }

    // Instruction IDs are numbered across the database, so a second
    // workspace's baseline instructions get other IDs than the first's: an
    // ID the skill names, such as `--for i1`, points at an instruction that
    // isn't pending or belongs to another workspace.
    #[test]
    fn then_it_names_no_fixed_instruction_id() {
        let ids: Vec<&str> = SKILL
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| is_instruction_id(word))
            .collect();
        assert!(ids.is_empty(), "the skill names {ids:?}");
    }

    // Spec FR-043 revision 3: only `entry next` gets past an open checkpoint
    // by giving a next step; the skill's "Holds" bullet names it exactly.
    #[test]
    fn then_its_checkpoint_holds_bullet_lets_only_entry_next_through_by_giving_a_next_step() {
        let holds = SKILL
            .lines()
            .find(|line| line.starts_with("- **Holds.**"))
            .expect("the skill has a checkpoint Holds bullet");
        assert!(
            holds.contains("`entry next` with a new next step on any entry of the session")
                && !holds.contains("any `entry` command that gives an entry a new next step"),
            "{holds}"
        );
    }

    // While anything waits on the human, every update ends with its own
    // "Waiting on you" section, built from `orcnotes waiting`
    // (wake-triggers-deadlines FR-026).
    #[test]
    fn then_its_waiting_on_you_section_has_every_update_end_with_its_own_section() {
        assert!(
            skill_section("## Waiting on you")
                .contains("ends with its own \"Waiting on you\" section")
        );
    }

    #[test]
    fn then_its_waiting_on_you_section_builds_the_section_from_orcnotes_waiting() {
        assert!(skill_section("## Waiting on you").contains("Build it from `orcnotes waiting`"));
    }

    #[test]
    fn then_its_waiting_on_you_section_never_leaves_it_out_because_nothing_changed() {
        assert!(
            skill_section("## Waiting on you")
                .contains("never leave it out because nothing changed")
        );
    }

    #[test]
    fn then_it_mentions_orcnotes_session_only_to_say_it_was_removed() {
        let other: Vec<&str> = SKILL
            .lines()
            .filter(|line| line.contains("ORCNOTES_SESSION") && !line.contains("was removed"))
            .collect();
        assert!(other.is_empty(), "{other:?}");
    }
}

const SKILL: &str = include_str!("../../../skills/orcnotes/SKILL.md");

/// The subcommands of existing and new top-level commands that 0.3.0 added
/// (ADR 0004's 0.3.0 note).
const SUBCOMMANDS_0_3_0: &[&str] = &[
    "entry next",
    "session show",
    "friction add",
    "friction settle",
    "friction list",
    "friction show",
    "friction policy",
    "friction policy set",
    "friction policy clear",
    "friction policy history",
    "checkpoint run",
    "checkpoint settle",
    "checkpoint show",
    "checkpoint list",
];

/// The top-level commands `orcnotes --help` lists, leaving out clap's `help`.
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

/// Whether `word` is an instruction ID, such as `i12`.
fn is_instruction_id(word: &str) -> bool {
    word.strip_prefix('i')
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// The text of a `## ` section of the skill, up to the next one outside a
/// fenced code block, since an example note holds `## ` lines of its own.
fn skill_section(heading: &str) -> &'static str {
    let start = SKILL.find(heading).expect("the skill has the section");
    let rest = &SKILL[start + heading.len()..];
    let mut in_fence = false;
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.starts_with("```") {
            in_fence = !in_fence;
        } else if !in_fence && line.starts_with("## ") {
            return &rest[..offset];
        }
        offset += line.len();
    }
    rest
}

/// The good note the human notes section shows, inside its ```markdown
/// fence.
fn human_note_example() -> &'static str {
    let section = skill_section("## Human notes");
    let open = "```markdown\n";
    let start = section
        .find(open)
        .expect("the section shows an example note")
        + open.len();
    let rest = &section[start..];
    &rest[..rest.find("\n```").expect("the example's fence closes") + 1]
}
