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

    // On Windows the installer runs only at the restart, so an agent that
    // ran the CLI again before it would meet the old version, unexplained.
    #[test]
    fn then_its_updates_section_says_the_windows_cli_stays_old_until_the_restart() {
        let section = skill_section("## Updates");
        assert!(
            section.contains("On Windows, that restart is what installs it")
                && section.contains("Restart Orc Notes"),
            "{section}"
        );
    }

    #[test]
    fn then_its_sync_update_required_row_waits_for_the_restart_on_windows() {
        let row = SKILL
            .lines()
            .find(|line| line.starts_with("| `SYNC_UPDATE_REQUIRED`"))
            .expect("the skill has the row");
        assert!(
            row.contains("on Windows only after the user has pressed **Restart Orc Notes**"),
            "{row}"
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

    // Asked what is deferred, the agent reports the parked entries and near
    // deadlines from the same `orcnotes waiting` output (FR-026).
    #[test]
    fn then_its_waiting_on_you_section_reports_what_is_deferred_from_the_same_output() {
        assert!(
            skill_section("## Waiting on you").contains(
                "When the user asks what is deferred, report its `Parked` and `Deadlines` sections from the same output"
            )
        );
    }

    // A park that changes but keeps the entry parked doesn't restart how
    // long it has been parked (FR-023; #241 round 1).
    #[test]
    fn then_its_waiting_on_you_section_counts_a_park_from_when_its_unbroken_park_began() {
        assert!(
            skill_section("## Waiting on you")
                .contains("An entry has been parked since its unbroken park began")
        );
    }

    #[test]
    fn then_its_waiting_on_you_section_restarts_the_count_when_a_trigger_finished_before_the_next_write()
     {
        assert!(
            skill_section("## Waiting on you")
                .contains("or a trigger that finished before it, does")
        );
    }

    #[test]
    fn then_its_waiting_on_you_section_gives_the_json_of_the_parked_and_deadlines_sections() {
        let section = skill_section("## Waiting on you");
        assert!(
            section.contains("parked: [{entry, title, session, parked_since, park_reason, revisit_at, wake_on, deadline_at, deadline_state, next_step, next_by, owner}]")
                && section.contains("deadlines: [{entry, title, session, deadline_at, deadline_state, next_step, next_by, owner}]"),
            "{section}"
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

    // agent-friction FR-017, AC-012: the skill names each flag phase 1
    // added in the section it belongs to.
    #[test]
    fn then_its_friction_section_gives_the_one_command_friction_settle() {
        assert!(
            skill_section("## Friction").contains(
                "`orcnotes checkpoint settle <item> --outcome recorded --friction-kind <kind> --friction-key <key> [--friction-note <text>] --session <name>`"
            )
        );
    }

    #[test]
    fn then_its_checkpoints_section_names_each_friction_flag() {
        let section = skill_section("## Checkpoints");
        let missing: Vec<&str> = ["--friction-kind", "--friction-key", "--friction-note"]
            .into_iter()
            .filter(|flag| !section.contains(flag))
            .collect();
        assert!(
            missing.is_empty(),
            "the Checkpoints section doesn't name {missing:?}"
        );
    }

    #[test]
    fn then_its_session_log_section_gives_log_add_with_a_next_step() {
        assert!(
            skill_section("## Session log").contains(
                "`orcnotes log add <text> --entry <entry> --next-step <text> --next-by <owner> --session <name>`"
            )
        );
    }

    // Review round 2 of #222, L1.
    #[test]
    fn then_its_session_log_section_says_what_a_repeat_and_a_missing_runs_on_do() {
        assert!(skill_section("## Session log").contains(
            "A repeat of the current step, owner, and machine gives no new step, so drift holds it; leaving out `--runs-on` on an entry whose step runs on a machine gives a step that runs on none, so it clears the machine and counts as a new step, as `entry next` does."
        ));
    }

    #[test]
    fn then_its_drift_section_names_log_add_with_a_next_step() {
        assert!(skill_section("## Drift").contains("`log add --entry <entry> --next-step"));
    }

    // Review round 1 of #222, L2: the friction form is a session write, so
    // it meets every hold `friction add` meets and skips only the checkpoint.
    #[test]
    fn then_its_order_of_refusals_says_the_friction_form_skips_only_check_9() {
        assert!(skill_section("## The order of refusals").contains(
            "`checkpoint settle` with `--friction-kind` and `--friction-key` is a session write, so it meets checks 6 to 8 and 10, as `friction add` does, and skips only check 9"
        ));
    }

    #[test]
    fn then_its_start_steps_answer_a_context_check_refusal_from_what_it_printed() {
        let start = skill_section("## Start of every agent conversation");
        assert!(
            start.contains("When a write is refused with `CONTEXT_CHECK`, the refusal prints what `orcnotes session check --session <name>` prints and counts as that print: answer it honestly")
                && !start.contains("When a write is refused with `CONTEXT_CHECK`, run `orcnotes session check --session <name>`"),
            "{start}"
        );
    }

    #[test]
    fn then_its_after_compaction_section_says_the_refusal_counts_as_the_print() {
        assert!(skill_section("## After compaction").contains("the refusal counts as that print"));
    }

    // agent-friction FR-017, AC-012: the skill describes each change phase 2
    // made in the section it belongs to.
    #[test]
    fn then_its_workflows_section_says_to_add_a_transition_when_the_same_two_moves_recur() {
        let section = skill_section("## Workflows");
        assert!(
            section.contains(
                "When you keep making the same two moves to get from one status to another"
            ) && section.contains("`needs-human` to `done` through `doing`")
                && section.contains("`answered` to `asked` through `open`"),
            "{section}"
        );
    }

    #[test]
    fn then_its_workflows_section_names_the_refusals_path_and_add_transition() {
        let section = skill_section("## Workflows");
        assert!(
            section.contains("`details.path`") && section.contains("`details.add_transition`"),
            "{section}"
        );
    }

    #[test]
    fn then_its_next_steps_section_says_the_refusal_quotes_the_step() {
        assert!(
            skill_section("## Next steps")
                .contains("its advice gives the `entry status` command with your step quoted")
        );
    }

    #[test]
    fn then_its_human_notes_section_says_how_to_keep_the_note_unchanged() {
        assert!(skill_section("## Human notes").contains(
            "To keep the note as it is, print it to a file with `orcnotes entry human-note <entry> > <path>`, check that the file holds only the note, then run the same `entry edit` with `--human-note-file <path>`"
        ));
    }

    #[test]
    fn then_its_session_log_section_gives_log_add_with_no_promise() {
        assert!(skill_section("## Session log").contains(
            "`orcnotes log add <text> [--entry <entry>]... --no-promise --session <name>`"
        ));
    }

    #[test]
    fn then_its_next_steps_section_gives_entry_next_still_current() {
        assert!(skill_section("## Next steps").contains(
            "`orcnotes entry next <entry> --still-current --note <why> --session <name>`"
        ));
    }

    #[test]
    fn then_its_next_steps_section_says_a_confirmation_with_nothing_to_confirm_checks_an_overdue_entry()
     {
        assert!(skill_section("## Next steps").contains(
            "On an overdue entry with nothing to confirm, `--still-current` counts as a check of it, as a repeat of `entry next` does"
        ));
    }

    // agent-paper-cuts FR-057: a status without a rule never makes an entry
    // overdue, and no rule has a default, so the skill says which to set.
    #[test]
    fn then_its_staleness_section_names_the_list_of_statuses_without_a_rule() {
        assert!(skill_section("## Staleness rules").contains("JSON `no_check_within`"));
    }

    #[test]
    fn then_its_staleness_section_recommends_a_time_for_each_kind_of_status() {
        let section = skill_section("## Staleness rules");
        let advice = [
            "`3h` for one you work in",
            "`6h` for one that waits",
            "`12h` for one that needs the user",
        ];
        let missing: Vec<&str> = advice
            .into_iter()
            .filter(|it| !section.contains(it))
            .collect();
        assert!(missing.is_empty(), "the section doesn't say {missing:?}");
    }

    #[test]
    fn then_its_checkpoints_section_says_a_stale_next_step_counts_changes_and_not_log_lines() {
        assert!(skill_section("## Checkpoints").contains(
            "| `next_step_stale` | An entry that changed since its next step last changed or was confirmed. A log line that only names it doesn't count"
        ));
    }

    #[test]
    fn then_its_checkpoints_section_says_a_stale_next_step_is_confirmed_and_takes_no_outcome() {
        assert!(skill_section("## Checkpoints").contains(
            "`entry next --still-current --note <why>`, one command for each entry; it takes no `--outcome`"
        ));
    }

    #[test]
    fn then_its_checkpoints_section_says_a_line_a_next_step_tracks_isnt_raised() {
        assert!(skill_section("## Checkpoints").contains(
            "| `log_line` | A new log line with no follow-up that doesn't declare `--no-promise`, unless an unfinished entry it names got or confirmed its next step in the same write or since. |"
        ));
    }

    #[test]
    fn then_its_session_log_section_says_to_give_a_tracked_lines_other_promise_a_follow_up() {
        assert!(skill_section("## Session log").contains(
            "When such a line promises anything other than that entry's next step, give it a `--follow-up`"
        ));
    }

    #[test]
    fn then_its_entries_section_gives_the_drift_marker_counting_since_the_next_step_changed_or_was_confirmed()
     {
        assert!(
            skill_section("## Entries").contains(
                "`drifting (<n> log lines since the next step changed or was confirmed)`"
            )
        );
    }

    #[test]
    fn then_its_drift_section_names_the_confirmation() {
        assert!(skill_section("## Drift").contains("`orcnotes entry next <entry> --still-current"));
    }

    #[test]
    fn then_its_human_notes_section_gives_edit_append_human_note_unchanged() {
        assert!(skill_section("## Human notes").contains(
            "`orcnotes entry edit <entry> --append <text> --human-note-unchanged --session <name>`"
        ));
    }

    #[test]
    fn then_its_checkpoint_holds_bullet_lets_a_line_that_declares_its_promise_through() {
        let holds = SKILL
            .lines()
            .find(|line| line.starts_with("- **Holds.**"))
            .unwrap_or_default();
        assert!(
            holds.contains(
                "a `log add` that declares its promise, with `--no-promise` or a `--follow-up`"
            ) && holds.contains("`entry next --still-current` on any entry of the session"),
            "{holds}"
        );
    }

    #[test]
    fn then_its_strict_section_says_never_to_filter_or_discard_a_writes_output() {
        assert!(skill_section("## Strict by design").contains(
            "Never filter or discard a write's output: no `| tail`, `| grep`, `>/dev/null`, or `2>/dev/null`."
        ));
    }

    #[test]
    fn then_its_strict_section_says_to_read_a_writes_exit_code() {
        assert!(
            skill_section("## Strict by design").contains("Read its exit code before you go on.")
        );
    }

    #[test]
    fn then_its_strict_section_writes_the_session_flag_as_one_word_in_a_variable() {
        assert!(skill_section("## Strict by design").contains(
            "To keep the flag in a shell variable, write it as one word, `--session=<name>`"
        ));
    }

    #[test]
    fn then_what_connecting_shares_says_where_each_kind_applies() {
        const WHERE: &str = "(global and harness instructions apply on every connected machine, those kept to one machine only there, and global friction policies only on this machine)";

        let told = SKILL
            .lines()
            .filter(|line| line.contains("shares this machine's own instructions"))
            .map(|line| line.contains(WHERE))
            .collect::<Vec<_>>();

        // The `sync connect` bullet and the `SYNC_SHARE_UNCONFIRMED` row.
        assert_eq!(told, [true, true]);
    }

    #[test]
    fn then_its_entries_section_says_what_text_searches() {
        let section = skill_section("## Entries");
        assert!(
            section.contains(
                "`--text <text>` matches an entry whose title, body, next step, checklist items, or a log line naming it contains the text, ignoring case; it never searches a human note"
            ) && section.contains("`matched_in`")
                && section.contains("`finished_matches`"),
            "{section}"
        );
    }

    #[test]
    fn then_its_entries_section_says_a_hash_number_matches_the_number_standing_alone() {
        assert!(skill_section("## Entries").contains(
            "A `--text` of `#<n>`, such as `#212`, also matches the number standing alone, as in `PR 212` or `pull/212`, but not `2120` or `1212`"
        ));
    }
}

// What an agent needs to have the skill in each harness, and to have it again
// after its context was compacted (harness-agent-skills FR-040 to FR-043,
// AC-013).
mod given_the_managed_harnesses {
    use super::*;
    use orcnotes_core::harness::names_of;
    use orcnotes_core::skill::folders::{MANAGED, SkillFolder, Variables};

    #[test]
    fn then_its_own_section_names_each_harness_beside_the_folder_that_serves_it() {
        let section = skill_section("## The skill itself\n");
        let home = Variables {
            home: Some("~".into()),
            ..Variables::default()
        };
        let missing: Vec<&str> = MANAGED
            .into_iter()
            .filter(|id| {
                let folder = SkillFolder::serving(id).unwrap().path(&home).unwrap();
                let folder = folder.display().to_string().replace('\\', "/");
                !section.lines().any(|line| {
                    line.starts_with("| ")
                        && line.contains(&names_of(&[id]))
                        && line.contains(&format!("--harness {id}"))
                        && line.contains(&folder)
                })
            })
            .collect();
        assert_eq!(missing, Vec::<&str>::new());
    }

    #[test]
    fn then_its_own_section_says_one_copy_serves_the_three_that_share_a_folder() {
        let section = skill_section("## The skill itself\n");
        assert!(section.contains("one copy serves Codex, Antigravity, and Grok Build"));
    }

    #[test]
    fn then_its_own_section_says_codex_needs_the_skill_named() {
        let section = skill_section("## The skill itself\n");
        assert!(section.contains("`$orcnotes`") && section.contains("must name it"));
    }

    #[test]
    fn then_it_names_every_code_of_the_skill_gate() {
        let missing: Vec<&str> = orcnotes_core::ErrorCode::ALL
            .iter()
            .map(|code| code.as_str())
            .filter(|code| code.starts_with("SKILL_"))
            .filter(|code| !SKILL.contains(&format!("| `{code}` |")))
            .collect();
        assert_eq!(missing, Vec::<&str>::new());
    }

    #[test]
    fn then_its_frontmatter_names_it_orcnotes() {
        assert_eq!(frontmatter("name"), "orcnotes");
    }

    // The longest description every managed harness accepts.
    #[test]
    fn then_its_description_has_at_most_1024_characters() {
        let length = frontmatter("description").chars().count();
        assert!((1..=1024).contains(&length), "{length}");
    }

    /// A field of the frontmatter, on one line and unquoted, as every one of
    /// them reads it.
    fn frontmatter(field: &str) -> &'static str {
        let (_, rest) = SKILL.split_once("---\n").unwrap();
        let (fields, _) = rest.split_once("\n---\n").unwrap();
        fields
            .lines()
            .find_map(|line| line.strip_prefix(field)?.strip_prefix(": "))
            .unwrap_or_default()
    }
}

// Claude Code keeps this much of a skill after it compacts a conversation.
mod given_its_first_16000_bytes {
    use super::*;

    fn kept() -> String {
        String::from_utf8_lossy(&SKILL.as_bytes()[..16_000]).into_owned()
    }

    #[test]
    fn then_they_say_how_to_load_the_skill_again_in_each_harness() {
        let kept = kept();
        let missing: Vec<&str> = [
            "`/orcnotes` in Claude Code and Grok Build",
            "`$orcnotes` in Codex",
            "the file `orcnotes skills status` names",
        ]
        .into_iter()
        .filter(|way| !kept.contains(way))
        .collect();
        assert_eq!(missing, Vec::<&str>::new());
    }

    #[test]
    fn then_they_say_to_load_the_skill_before_the_session_check() {
        let kept = kept();
        let load = kept.find("Load this skill again in full");
        let check = kept.find("Run `orcnotes session check --session <name> --reload`");
        assert!(load.is_some() && load < check, "{load:?} {check:?}");
    }

    #[test]
    fn then_they_say_to_read_a_part_to_the_marker_before_skills_ack() {
        let kept = kept();
        let long = kept.contains("This skill is long, about 150 KB");
        let parts =
            kept.contains("read that file in parts, to its marker, before `orcnotes skills ack`");
        assert!(long && parts, "{long} {parts}");
    }

    #[test]
    fn then_the_size_they_give_is_within_a_tenth_of_the_real_one() {
        let kilobytes = SKILL.len() / 1000;
        assert!((135..=165).contains(&kilobytes), "{kilobytes}");
    }
}

/// The proof `--have-all` needs (agent-paper-cuts FR-051, FR-058).
mod given_what_the_skill_says_of_last_words {
    use super::*;

    // Inside double quotes a shell would run an instruction's words.
    #[test]
    fn then_its_value_is_always_in_single_quotes() {
        let bare: Vec<&str> = SKILL
            .split("--last-words")
            .skip(1)
            .filter(|rest| !rest.starts_with('`') && !rest.starts_with(" '<id>=<words>'"))
            .map(|rest| rest.lines().next().unwrap())
            .collect();
        assert_eq!(bare, Vec::<&str>::new());
    }

    #[test]
    fn then_it_says_why_and_to_leave_an_apostrophe_out() {
        let section = skill_section("## After compaction");
        assert!(
            section
                .contains("Inside double quotes a shell runs what is in backticks and expands `$`")
                && section.contains("Leave an apostrophe out"),
            "{section}"
        );
    }

    #[test]
    fn then_it_says_to_reload_when_the_words_arent_in_context() {
        let section = skill_section("## After compaction");
        assert!(
            section.contains("Give the words from your context. If you can't")
                && section.contains("run `--reload`. Never guess"),
            "{section}"
        );
    }
}

/// The JSON envelope (ADR 0004), such as `settled` (agent-paper-cuts FR-061).
mod given_what_the_skill_says_of_json_output {
    use super::*;

    #[test]
    fn then_it_names_each_field_of_a_success_envelope() {
        let section = skill_section("## JSON output and notices");
        let envelope = Env::with_session().write(&["fog", "add", "Which DB?"]);
        let unnamed: Vec<&String> = envelope
            .as_object()
            .unwrap()
            .keys()
            .filter(|field| !section.contains(&format!("\"{field}\":")))
            .collect();
        assert_eq!(unnamed, Vec::<&String>::new());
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
