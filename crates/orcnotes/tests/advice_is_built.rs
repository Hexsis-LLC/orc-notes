//! No source file writes an advised command by hand: each one that holds a
//! name is built by the core's `renamed` helpers, which quote it
//! (agent-paper-cuts FR-020). It reads the source of the core, the CLI, the
//! sync client, and the desktop app, so a new command with a bare name in it
//! fails here. It leaves out the sync server and the release tools, which
//! advise no `orcnotes` command with a name in it.
//!
//! It reads one string at a time, so it can't see a command without
//! backticks in the middle of a sentence, one whose own name is a gap other
//! than `{CLI}`, one joined from several strings, or a flag that was left
//! out, which leaves only prose with a name in it. `tests/advised_commands.rs`
//! runs what the refusals and reads it meets advise.

mod support;

#[cfg(unix)]
use support::advice::parse_error;
use support::source::{Literal, literals, sources};

/// Text with a gap that holds no name, as the end of its file's path and the
/// text around the gap: only words Orc Notes fixes fill it, or a helper builds
/// what does. Give enough of the text that no other string in the file, now
/// or later, has it by chance.
const NO_NAME: [(&str, &str); 26] = [
    // The verb: install or remove.
    ("orcnotes/src/commands/skills.rs", "{CLI} skills {verb}"),
    // The subcommand path the misplaced flag belongs to, and its flags.
    ("orcnotes/src/misplaced.rs", "{CLI} {path}"),
    // The version `--version` prints.
    ("orcnotes-core/src/setup_prompt.rs", "{CLI} {VERSION}"),
    // An outcome, in a sentence about it.
    (
        "orcnotes-core/src/checkpoint.rs",
        "--outcome {outcome} needs --note",
    ),
    (
        "orcnotes-core/src/checkpoint.rs",
        "not --outcome {}; settle with",
    ),
    (
        "orcnotes-core/src/checkpoint.rs",
        "settles, not --outcome {outcome}",
    ),
    (
        "orcnotes-core/src/checkpoint.rs",
        "which takes --outcome {}, not --outcome {outcome}",
    ),
    (
        "orcnotes/src/commands/friction.rs",
        "goes only with --outcome {owner}, not --outcome {kind}; leave it out",
    ),
    // Where cargo installed the CLI, quoted, and the CLI's own name.
    ("orcnotes/src/skill.rs", "cargo uninstall --root {}"),
    // A managed harness, named by its fixed ID.
    (
        "orcnotes-core/src/skill.rs",
        "{} skills install --harness {}",
    ),
    // A flag with no value, then the flags `flag` built.
    ("orcnotes-core/src/human_step.rs", "--needs-human {}"),
    ("orcnotes-core/src/entry.rs", "--human-note-unchanged {}"),
    // A time.
    ("orcnotes-core/src/entry.rs", "give `--revisit {parked}`"),
    // What a flag was given, in a sentence about it.
    ("orcnotes-core/src/entry.rs", "--finished-for '{ago}'"),
    (
        "orcnotes-core/src/workspace.rs",
        "--name '{requested}' differs from --workspace '{named}'",
    ),
    // What a built command is compared with.
    ("orcnotes-core/src/checkpoint.rs", "orcnotes entry next "),
    // The usage of `workspace set`, for its help.
    (
        "orcnotes/src/cli.rs",
        "orcnotes workspace set [--idle-after",
    ),
    // One word of the command `advice::command` quotes.
    ("orcnotes/src/main.rs", "--workspace={now}"),
    ("orcnotes/src/main.rs", "--from={now}"),
    ("orcnotes/src/main.rs", "--machine={machine}"),
    // A flag `flag_for_listed` builds, which takes a placeholder.
    ("orcnotes-core/src/renamed.rs", "--{name}"),
    // A friction policy.
    ("orcnotes-core/src/friction.rs", "its policy is `{}`, from"),
    ("orcnotes-core/src/friction.rs", "policy `{}` from"),
    ("orcnotes-core/src/friction.rs", "is already `{mode}`"),
    // The placeholder `'<id>=<words>'`, in the quotes the agent types: only
    // the agent has an instruction's last words (agent-paper-cuts FR-058).
    (
        "orcnotes-core/src/context_check.rs",
        "--last-words {LAST_WORDS_FORM}",
    ),
    // The transition keyword.
    ("orcnotes-core/src/workflow.rs", "`{ANY}` is the transition"),
];

/// The files whose code spans hold paths, flags, versions, and the commands
/// that install Orc Notes, its skill, and its updates, with no name of the
/// user's in them, each as the end of its path.
const NO_NAMES_IN: [&str; 11] = [
    "desktop/src-tauri/src/commands.rs",
    "desktop/src-tauri/src/state.rs",
    "orcnotes-core/src/data_move.rs",
    "orcnotes-core/src/note_shape.rs",
    "orcnotes-core/src/setup_prompt.rs",
    "orcnotes-core/src/skill.rs",
    "orcnotes-core/src/updates.rs",
    "orcnotes/src/commands/skills.rs",
    "orcnotes/src/commands/update.rs",
    "orcnotes/src/misplaced.rs",
    "orcnotes/src/skill.rs",
];

/// The files whose commands no running command prints, each as the end of its
/// path: the app's, which is given no place, and the setup prompt, which says
/// to add `--workspace` itself.
const NO_PLACE_IN: [&str; 2] = [
    "desktop/src-tauri/src/joined.rs",
    "orcnotes-core/src/setup_prompt.rs",
];

/// Names a shell or the CLI would read as something else.
#[cfg(unix)]
const NAMES: [&str; 6] = [
    "-Release 0.9",
    "it's \"$(: > ran)\" & more",
    "-`: > ran`",
    "$HOME",
    "=x; : > ran",
    "a > b | c",
];

mod given_the_source_of_what_advises_commands {
    use super::*;

    #[test]
    fn then_no_text_holds_a_command_with_a_bare_name() {
        let bare = found(|text| commands(text).any(has_gap));
        assert!(bare.is_empty(), "{}", bare.join("\n"));
    }

    // The helpers add the workspace the running command was given, which a
    // command written out lacks.
    #[test]
    fn then_no_text_holds_a_command_that_uses_a_workspace() {
        let written: Vec<String> = all()
            .filter(|literal| !NO_PLACE_IN.iter().any(|file| literal.file.ends_with(file)))
            .filter(|literal| {
                commands(&without_known(literal)).any(|command| {
                    let words: Vec<&str> = command.split(' ').skip(1).collect();
                    orcnotes::place::takes(&words).workspace
                })
            })
            .map(|literal| literal.to_string())
            .collect();
        assert!(written.is_empty(), "{}", written.join("\n"));
    }

    #[test]
    fn then_no_text_gives_a_flag_a_bare_value() {
        let bare = found(|text| {
            text.match_indices("--").any(|(at, _)| {
                let rest = &text[at + 2..];
                let name = rest
                    .find(|c: char| !c.is_ascii_lowercase() && c != '-')
                    .unwrap_or(rest.len());
                name > 0
                    && ["={", " {", " '{"]
                        .iter()
                        .any(|gap| rest[name..].starts_with(gap))
            })
        });
        assert!(bare.is_empty(), "{}", bare.join("\n"));
    }

    #[test]
    fn then_no_backticks_are_put_by_hand_around_a_whole_command() {
        let bare: Vec<String> = all()
            .filter(|literal| !NO_NAMES_IN.iter().any(|file| literal.file.ends_with(file)))
            .filter(|literal| {
                spans(&without_known(literal)).any(|span| {
                    span.starts_with('{') && span.ends_with('}') && !span[1..].contains('{')
                })
            })
            .map(|literal| literal.to_string())
            .collect();
        assert!(bare.is_empty(), "{}", bare.join("\n"));
    }
}

#[cfg(unix)]
mod given_every_template_the_helpers_read {
    use super::*;

    #[test]
    fn when_its_gaps_hold_names_a_shell_reads_then_its_command_parses_with_them() {
        let dir = tempfile::tempdir().unwrap();
        let mut wrong = Vec::new();
        for (template, values, place) in templates() {
            for name in NAMES {
                let filled: Vec<String> = values
                    .iter()
                    .map(|value| given(&template, value, name))
                    .collect();
                let filled: Vec<&dyn std::fmt::Display> = filled
                    .iter()
                    .map(|value| value as &dyn std::fmt::Display)
                    .collect();
                let command = orcnotes_core::renamed::advised(&template, &filled);
                if let Some(why) = parse_error(&command, dir.path()) {
                    wrong.push(format!("{place}: {why}"));
                    break;
                }
            }
        }
        let ran = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!((wrong.join("\n").as_str(), ran), ("", 0));
    }
}

/// The template of every call of `advised` and its two variants, with the
/// source of its values and where it is.
#[cfg(unix)]
fn templates() -> Vec<(String, Vec<String>, String)> {
    let found: Vec<_> = sources()
        .into_iter()
        .flat_map(|(path, source)| literals(&path, &source))
        .filter(|literal| {
            let helper = literal.helper.as_deref();
            matches!(
                helper,
                Some("advised" | "advised_for_listed" | "advised_span")
            )
        })
        .map(|literal| {
            let template = literal.text.replace("\\\"", "\"");
            (template, literal.values(), literal.to_string())
        })
        .collect();
    assert!(found.len() > 100, "only {} templates", found.len());
    found
}

/// What the source `value` gives a gap of `template`, with `name` where it's
/// a name: flags, IDs, and words from a closed set as they can be.
#[cfg(unix)]
fn given(template: &str, value: &str, name: &str) -> String {
    use orcnotes_core::{next_step::FLAGS, renamed::flag};
    let on_an_instruction = template.starts_with("orcnotes instructions {+}");
    match value.trim_start_matches('&') {
        "verb" if on_an_instruction => "remove",
        "flags" if on_an_instruction => "--reason <text>",
        "verb" => "entry next",
        "session" if template.ends_with("{+}") => return flag("session", name),
        "next_step::FLAGS" | "FLAGS" | "flags" => FLAGS,
        "notes.advice_flags()" => return format!("--reason <text> {FLAGS}"),
        given if given.starts_with("next_step_flags_into(") => FLAGS,
        given if given.starts_with("flag(\"reason\"") => "--reason <text>",
        given if given.ends_with("DELETE_FLAGS") => "--user-said \"<their words>\" --reason <text>",
        "WHY" => "'<why>'",
        "given" => "--name \"Pi Agent\"",
        "copy" | "note" | "reason" => "",
        "carried" => "--for i1",
        "command" => "list",
        "subject" | "entry" => "e1",
        "id" if template.contains("status {+}") || template.contains("checklist") => "e1",
        "kind_text" => "shell",
        "ids" | "ids.join(\" \")" | "left.join(\" \")" => "i1 i2",
        "AGE_DAYS" => "7",
        "friction_flags" => "--friction-kind shell --friction-key x",
        "outcome" if template.contains("friction settle") => "dismissed --reason <text>",
        "outcome" => "none",
        _ => name,
    }
    .to_owned()
}

/// Every string in the source that no `renamed` helper reads as a template.
fn all() -> impl Iterator<Item = Literal> {
    sources()
        .into_iter()
        .flat_map(|(path, source)| literals(&path, &source))
        .filter(|literal| literal.helper.is_none())
}

/// The strings `bare` finds something in, without those of [`NO_NAME`].
fn found(bare: impl Fn(&str) -> bool) -> Vec<String> {
    all()
        .filter(|literal| bare(&without_known(literal)))
        .map(|literal| literal.to_string())
        .collect()
}

/// The text of `literal` without the parts [`NO_NAME`] knows in its file.
fn without_known(literal: &Literal) -> String {
    let here = NO_NAME
        .iter()
        .filter(|(file, _)| literal.file.ends_with(file));
    here.fold(literal.text.clone(), |text, (_, known)| {
        text.replace(known, "")
    })
}

/// The commands in `text`: each code span that is one, or all of a text
/// that is one.
fn commands(text: &str) -> impl Iterator<Item = &str> {
    std::iter::once(text)
        .filter(|text| !text.contains('`'))
        .chain(spans(text))
        .filter(|command| command.starts_with("orcnotes ") || command.starts_with("{CLI} "))
}

/// What is between each pair of backticks of `text`.
fn spans(text: &str) -> impl Iterator<Item = &str> {
    text.split('`').skip(1).step_by(2)
}

/// Whether something fills a gap of `command` other than the CLI's name.
fn has_gap(command: &str) -> bool {
    command.replace("{CLI}", "").contains('{')
}
