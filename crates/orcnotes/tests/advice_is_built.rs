//! No source file writes an advised command by hand: each one that holds a
//! name is built by the core's `renamed` helpers, which quote it
//! (agent-paper-cuts FR-020). It reads the source of every crate, so a new
//! command with a bare name in it fails here, wherever it's written.

mod support;

#[cfg(unix)]
use support::advice::parse_error;
use support::source::{Literal, literals, sources};

/// Text with a gap that holds no name, as `file` and a part of its text:
/// only words Orc Notes fixes fill it, or a helper builds what does.
const NO_NAME: [(&str, &str); 15] = [
    // The verb: install or remove.
    ("skills.rs", "{CLI} skills {verb}"),
    // The subcommand path the misplaced flag belongs to, and its flags.
    ("misplaced.rs", "{CLI} {path}"),
    // The version `--version` prints.
    ("setup_prompt.rs", "{CLI} {VERSION}"),
    // An outcome, in a sentence about it.
    ("checkpoint.rs", "--outcome {"),
    ("friction.rs", "--outcome {"),
    // Where cargo installed the CLI, quoted, and the CLI's own name.
    ("skill.rs", "cargo uninstall --root {}"),
    // A managed harness, named by its fixed ID.
    ("skill.rs", "{} skills install --harness {}"),
    // A flag with no value, then the flags `flag` built.
    ("human_step.rs", "--needs-human {}"),
    ("entry.rs", "--human-note-unchanged {}"),
    // A placeholder, such as `<session>`.
    ("next_step.rs", "--session {session}"),
    // A time.
    ("entry.rs", "--revisit {parked}"),
    // What a flag was given, in a sentence about it.
    ("entry.rs", "--finished-for '{ago}'"),
    (
        "workspace.rs",
        "--name '{requested}' differs from --workspace '{named}'",
    ),
    // One word of the command `advice::command` quotes.
    ("main.rs", "={now}"),
    ("main.rs", "={machine}"),
];

/// A code span that is one gap no name can reach, as `file` and the gap.
const NO_COMMAND: [(&str, &str); 4] = [
    // A friction policy.
    ("friction.rs", "{}"),
    ("friction.rs", "{mode}"),
    // The transition keyword.
    ("workflow.rs", "{ANY}"),
    // The kind of an operation.
    ("sync_now.rs", "{}"),
];

/// The files whose code spans hold paths, flags, versions, and the commands
/// that install Orc Notes, its skill, and its updates, with no name of the
/// user's in them.
const NO_NAMES_IN: [&str; 10] = [
    "commands.rs",
    "data_move.rs",
    "misplaced.rs",
    "note_shape.rs",
    "setup_prompt.rs",
    "skill.rs",
    "skills.rs",
    "state.rs",
    "update.rs",
    "updates.rs",
];

/// Names a shell or the CLI would read as something else.
#[cfg(unix)]
const NAMES: [&str; 6] = [
    "-Release 0.9",
    "it's \"$(touch ran)\" & more",
    "-`touch ran`",
    "$HOME",
    "=x; touch ran",
    "a > b | c",
];

mod given_the_source_of_every_crate {
    use super::*;

    #[test]
    fn then_no_text_holds_a_command_with_a_bare_name() {
        let bare = found(|text| commands(text).any(has_gap));
        assert!(bare.is_empty(), "{}", bare.join("\n"));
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
            .filter(|literal| !NO_NAMES_IN.contains(&literal.file_name()))
            .filter(|literal| {
                spans(&literal.text).any(|span| {
                    span.starts_with('{')
                        && span.ends_with('}')
                        && !span[1..].contains('{')
                        && !NO_COMMAND.contains(&(literal.file_name(), span))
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

/// The template of every call of `advised` and `advised_span`, with the
/// source of its values and where it is.
#[cfg(unix)]
fn templates() -> Vec<(String, Vec<String>, String)> {
    let found: Vec<_> = sources()
        .into_iter()
        .flat_map(|(path, source)| literals(&path, &source))
        .filter(|literal| {
            let helper = literal.helper.as_deref();
            matches!(helper, Some("advised" | "advised_span"))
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
        "next_step::FLAGS" | "flags" => FLAGS,
        "notes.advice_flags()" => return format!("--reason <text> {FLAGS}"),
        given if given.starts_with("next_step_flags_into(") => FLAGS,
        given if given.starts_with("flag(\"reason\"") => "--reason <text>",
        "DELETE_FLAGS" => "--user-said \"<their words>\" --reason <text>",
        "WHY" => "'<why>'",
        "given" => "--name \"Pi Agent\"",
        "copy" | "note" | "reason" => "",
        "command" => "list",
        "subject" | "entry" => "e1",
        "id" if template.contains("status {+}") || template.contains("checklist") => "e1",
        "kind_text" => "shell",
        "ids" | "ids.join(\" \")" | "left.join(\" \")" => "i1 i2",
        "AGE_DAYS" => "7",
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
        .filter(|literal| {
            let mut text = literal.text.clone();
            for (file, known) in NO_NAME {
                if literal.file_name() == file {
                    text = text.replace(known, "");
                }
            }
            bare(&text)
        })
        .map(|literal| literal.to_string())
        .collect()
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
