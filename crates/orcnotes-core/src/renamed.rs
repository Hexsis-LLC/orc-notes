//! Inputs from before the rename to Orc Notes, refused with advice that
//! works (rename track FR-006, FR-007): environment variables named
//! `ORNOTES_*` and references with the `ornotes://` scheme.

use crate::error::{Error, ErrorCode, Result};
use crate::names::{self, legacy};
use crate::place;
use std::ffi::OsString;
use std::fmt::Display;

/// An old environment variable that's set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamedVariable {
    /// Its old name, such as `ORNOTES_DATA_DIR`.
    pub name: String,
    /// Its value.
    pub value: String,
    /// Its Orc Notes name, or `None` when Orc Notes has no such variable.
    pub replacement: Option<String>,
}

/// The old variables Orc Notes still has under a new name.
const REPLACED: [&str; 2] = ["DATA_DIR", "WRITE_FIXTURES"];

/// The old variables among `vars`, in name order.
pub fn renamed_variables(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<RenamedVariable> {
    let mut found: Vec<RenamedVariable> = vars
        .into_iter()
        .filter_map(|(name, value)| {
            let name = name.into_string().ok()?;
            let rest = name.strip_prefix(legacy::ENV_PREFIX)?.to_owned();
            let replacement = REPLACED
                .contains(&rest.as_str())
                .then(|| format!("{}{rest}", env_prefix()));
            Some(RenamedVariable {
                name,
                value: value.to_string_lossy().into_owned(),
                replacement,
            })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// The prefix of every Orc Notes environment variable, `ORCNOTES_`.
fn env_prefix() -> &'static str {
    names::DATA_DIR_ENV
        .strip_suffix("DATA_DIR")
        .unwrap_or(names::DATA_DIR_ENV)
}

/// Refuses with `ENV_VAR_RENAMED` while any old variable is set in this
/// process's environment, before anything reads a folder, so a variable
/// meant to point Orc Notes at other folders never falls through to the real
/// ones.
pub fn ensure_no_renamed_variables() -> Result<()> {
    match refusal(&renamed_variables(std::env::vars_os())) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// The `ENV_VAR_RENAMED` refusal for `found`, or `None` when it's empty.
pub fn refusal(found: &[RenamedVariable]) -> Option<Error> {
    if found.is_empty() {
        return None;
    }
    let mut steps: Vec<String> = Vec::new();
    for variable in found {
        if let Some(replacement) = &variable.replacement {
            steps.push(format!(
                "`export {replacement}={}`",
                shell_quote(&variable.value)
            ));
        }
        steps.push(format!("`unset {}`", variable.name));
    }
    let names: Vec<&str> = found
        .iter()
        .map(|variable| variable.name.as_str())
        .collect();
    Some(
        Error::new(
        ErrorCode::EnvVarRenamed,
        format!(
            "{} from before the rename to {}: {}; {} reads only names that start {}, so run {}, then retry",
            if found.len() == 1 {
                "this environment variable is set"
            } else {
                "these environment variables are set"
            },
            names::PRODUCT,
            names.join(", "),
            names::PRODUCT,
            env_prefix(),
            steps.join(", "),
        ),
    )
    .with_details(serde_json::json!({
        "variables": found
            .iter()
            .map(|variable| serde_json::json!({
                "name": variable.name,
                "replacement": variable.replacement,
            }))
            .collect::<Vec<_>>(),
    })))
}

/// `text` with the old reference scheme replaced by the new one, when it
/// has the old scheme.
pub fn rewritten_reference(text: &str) -> Option<String> {
    let rest = text.strip_prefix(&format!("{}://", legacy::SCHEME))?;
    Some(format!("{}://{rest}", names::SCHEME))
}

/// Quotes `text` for a POSIX shell.
pub fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// `word` as one shell word: as it is when it holds only letters and digits
/// of any script and `.`, `_`, `/`, `-`, `:`, `=`, or `@`, as most names,
/// references, and flags with a value do, or quoted with [`shell_quote`]. A
/// word that starts with `=` or `@` is quoted, since zsh and PowerShell read
/// those there. The quotes are for a POSIX shell, and for PowerShell unless
/// the word holds a `'` or a smart single quote, which ends the text there;
/// `cmd.exe` keeps them in the word, so a word that needs none gets none.
pub fn shell_word(word: &str) -> String {
    let plain = !word.is_empty()
        && !word.starts_with(['=', '@'])
        && word
            .chars()
            .all(|c| c.is_alphanumeric() || "._/-:=@".contains(c));
    if plain {
        word.to_owned()
    } else {
        shell_quote(word)
    }
}

/// A flag with its value as advice gives it: `--<name> <value>`, or
/// `--<name>=<value>` when the value starts with `-`, which would otherwise
/// read as a flag. The value is one shell word (review round 2 of #223,
/// L1).
pub fn flag(name: &str, value: &str) -> String {
    if value.starts_with('-') {
        format!("--{name}={}", shell_word(value))
    } else {
        format!("--{name} {}", shell_word(value))
    }
}

/// A positional argument of an advised command.
#[derive(Debug, Clone, Copy)]
pub enum Arg<'a> {
    /// A name, given as one shell word.
    Name(&'a str),
    /// Free text, such as a log line, always quoted.
    Text(&'a str),
    /// A placeholder such as `<status>`, given as it is.
    Placeholder(&'a str),
}

/// An advised command: `head`, its positional arguments, and `flags`, each
/// flag with a space before it. When a name starts with `-`, which would
/// read as a flag, the flags come first and the positional arguments after
/// `--` (review round 2 of #223, L1).
pub fn command(head: &str, args: &[Arg<'_>], flags: &str) -> String {
    let dashed = args
        .iter()
        .any(|arg| matches!(arg, Arg::Name(text) | Arg::Text(text) if text.starts_with('-')));
    command_with(head, args, flags, dashed)
}

/// [`command`], with the positional arguments after `--` when `dashed`,
/// as for a placeholder an agent may fill with a name starting with `-`
/// (review round 3 of #223, L1).
pub fn command_with(head: &str, args: &[Arg<'_>], flags: &str, dashed: bool) -> String {
    let words: Vec<String> = args
        .iter()
        .map(|arg| match arg {
            Arg::Name(name) => shell_word(name),
            Arg::Text(text) => shell_quote(text),
            Arg::Placeholder(text) => (*text).to_owned(),
        })
        .collect();
    let words = words.join(" ");
    let place = place::flags_for(&format!("{head} {words}"), flags);
    if dashed {
        format!("{head}{flags}{place} -- {words}")
    } else {
        format!("{head} {words}{flags}{place}")
    }
}

/// An advised command, from a template that reads as the command does, such
/// as `orcnotes entry status {} <status> --session {}`, and `values` for its
/// gaps in order (agent-paper-cuts FR-020). Every command Orc Notes prints or
/// returns with a name in it is built here or with [`command`], so it runs as
/// printed whatever the name holds:
///
/// - `{}` is a value given as one shell word, with the text around it, as in
///   `{}:{}`. A flag's value that starts with `-` follows `=`, and when a
///   positional one does, the positional arguments go last, after `--`.
/// - `{+}` is text given as it is, such as [`crate::next_step::FLAGS`] or a
///   placeholder. An empty one leaves no space behind.
///
/// A command whose values need no quoting is the template with its gaps
/// filled. Like every command built here, it carries the place the running
/// command was given ([`crate::place`]).
pub fn advised(template: &str, values: &[&dyn Display]) -> String {
    build(template, values, None)
}

/// [`advised`], for a template with a `placeholder` that the reader fills
/// from `names`, which the same message lists. When any of them starts with
/// `-`, the placeholder stands where such a name does: after `--`, or after
/// `=` as a flag's value.
pub fn advised_for_listed<'a>(
    template: &str,
    values: &[&dyn Display],
    placeholder: &str,
    names: impl IntoIterator<Item = &'a str>,
) -> String {
    let dashed = any_dashed(names);
    build(template, values, dashed.then_some(placeholder))
}

/// `--<name> <placeholder>`, for a flag the reader fills from `names`, as
/// [`advised_for_listed`] gives one.
pub fn flag_for_listed<'a>(
    name: &str,
    placeholder: &str,
    names: impl IntoIterator<Item = &'a str>,
) -> String {
    let joint = if any_dashed(names) { '=' } else { ' ' };
    format!("--{name}{joint}{placeholder}")
}

fn any_dashed<'a>(names: impl IntoIterator<Item = &'a str>) -> bool {
    names.into_iter().any(|name| name.starts_with('-'))
}

/// [`advised`], with `dashed_placeholder` one that may stand for a name
/// starting with `-`.
fn build(template: &str, values: &[&dyn Display], dashed_placeholder: Option<&str>) -> String {
    let mut values = values.iter().map(ToString::to_string);
    let mut next = || values.next().expect("a value for each gap of the template");
    let (mut head, mut positional, mut flags) = (Vec::new(), Vec::new(), Vec::new());
    let (mut in_flags, mut dashed) = (false, false);
    // Where the shell puts what it prints, which stays last.
    let mut redirect = Vec::new();
    let mut words = template.split(' ').peekable();
    while let Some(word) = words.next() {
        if word == ">" {
            redirect.push(word.to_owned());
            redirect.extend(words.by_ref().map(str::to_owned));
        } else if let Some(name) = word.strip_prefix("--") {
            in_flags = true;
            let mut value = |wanted: &dyn Fn(&str) -> bool| words.next_if(|value| wanted(value));
            flags.push(if let Some(value) = value(&|value| value.contains("{}")) {
                flag(name, &fill(value, &mut next))
            } else if let Some(value) = value(&|value| Some(value) == dashed_placeholder) {
                format!("--{name}={value}")
            } else {
                word.to_owned()
            });
        } else if word == "{+}" {
            let given = next().trim().to_owned();
            if given.is_empty() {
                continue;
            }
            in_flags |= !positional.is_empty();
            if in_flags { &mut flags } else { &mut head }.push(given);
        } else if in_flags {
            debug_assert!(
                !word.contains('{'),
                "a bare gap among the flags: {template}"
            );
            flags.push(word.to_owned());
        } else if word.contains("{}") {
            let given = fill(word, &mut next);
            dashed |= given.starts_with('-');
            positional.push(shell_word(&given));
        } else if positional.is_empty() && !word.starts_with('<') {
            head.push(word.to_owned());
        } else {
            dashed |= Some(word) == dashed_placeholder;
            positional.push(word.to_owned());
        }
    }
    debug_assert!(values.next().is_none(), "a value with no gap: {template}");
    // The place goes before a `--`, since after it a flag is a name.
    let command = [&head[..], &positional, &flags].concat().join(" ");
    let given = [&head[..], &flags].concat().join(" ");
    let place = place::flags_for(&command, &given).trim_start().to_owned();
    if !place.is_empty() {
        flags.push(place);
    }
    if dashed {
        flags.push("--".to_owned());
        [head, flags, positional, redirect].concat().join(" ")
    } else {
        [head, positional, flags, redirect].concat().join(" ")
    }
}

/// `word` with each `{}` in it filled by the next value.
fn fill(word: &str, next: &mut impl FnMut() -> String) -> String {
    let mut parts = word.split("{}");
    let mut filled = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        filled.push_str(&next());
        filled.push_str(part);
    }
    filled
}

/// [`advised`] as a Markdown code span, as a message gives a command.
pub fn advised_span(template: &str, values: &[&dyn Display]) -> String {
    code_span(&advised(template, values))
}

/// `text` as a Markdown code span: fenced by one more backtick than its
/// longest run of backticks, so a backtick inside it doesn't end the span
/// early, with a space inside each fence when it starts or ends with one
/// (review round 1 of #223, L2, and round 2, L2).
pub fn code_span(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    if text.starts_with('`') || text.ends_with('`') {
        format!("{fence} {text} {fence}")
    } else {
        format!("{fence}{text}{fence}")
    }
}

/// Whether this process can create and remove files in `dir`, so advice
/// to remove one there needs no `sudo`.
#[cfg(unix)]
pub fn can_write(dir: &std::path::Path) -> bool {
    use nix::unistd::{AccessFlags, access};
    access(dir, AccessFlags::W_OK | AccessFlags::X_OK).is_ok()
}

#[cfg(not(unix))]
pub fn can_write(_dir: &std::path::Path) -> bool {
    true
}

/// Whether the program at `path` was built by OR Notes: every OR Notes
/// build embeds the old skill's marker, so a program that lacks it is
/// someone else's, whatever its name.
pub fn built_before_rename(path: &std::path::Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let marker = legacy::SKILL_MARKER_PREFIX.as_bytes();
    bytes.windows(marker.len()).any(|window| window == marker)
}
