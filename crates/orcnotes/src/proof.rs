//! What an agent gives `--last-words` appears nowhere: a usage error and the
//! advice that repeats a command leave it out (agent-paper-cuts FR-055,
//! FR-056). Every text that names the flag shows its value in single quotes
//! (FR-058).

use clap::Error;
use clap::error::{ContextKind, ContextValue, ErrorKind};
use orcnotes_core::context_check::LAST_WORDS_FORM;

/// The name of the value in the CLI's definition, for [`quoted`] to find in
/// what clap prints: it puts `<` and `>` around it, and can't put quotes.
pub const VALUE_NAME: &str = "ID=WORDS";

const FLAG: &str = "--last-words";

/// `text` that clap printed, with the flag's value as an agent has to write
/// it.
pub fn quoted(text: &str) -> String {
    text.replace(&format!("<{VALUE_NAME}>"), LAST_WORDS_FORM)
}

/// What a usage error says in place of `error` when that would repeat an
/// argument that came after the flag in `words`, the command's: a value in no
/// quotes, or one an apostrophe ended, leaves its words as arguments. An
/// argument is repeated only when a word before the flag starts with it and
/// none after it does.
pub fn unread(error: &Error, words: &[String]) -> Option<String> {
    let at = words.iter().position(|word| is_flag(word))?;
    let kinds = [
        ContextKind::InvalidArg,
        ContextKind::InvalidSubcommand,
        ContextKind::InvalidValue,
    ];
    let named = kinds.into_iter().find_map(|kind| match error.get(kind) {
        Some(ContextValue::String(named)) if !named.is_empty() => Some(named),
        _ => None,
    })?;
    // These name an argument of the CLI's own, not one of the command's.
    let own = matches!(
        error.kind(),
        ErrorKind::ArgumentConflict | ErrorKind::MissingRequiredArgument
    );
    let among = |words: &[String]| words.iter().any(|word| word.starts_with(named));
    let only_before = among(&words[..at]) && !among(&words[at + 1..]);
    if own || only_before || is_flag(named) || named.starts_with(&format!("{FLAG} ")) {
        return None;
    }
    Some(format!(
        "error: an argument after {FLAG} isn't one this command takes; it isn't repeated here, since it may be one of an instruction's words. Give each value in single quotes, {FLAG} {LAST_WORDS_FORM}, and leave an apostrophe out: inside double quotes a shell runs what is in backticks and expands `$`, and an apostrophe ends single ones.\n"
    ))
}

/// `words`, a command's, without what was given to the flag, for advice that
/// repeats the command: its ID stays, and `<words>` stands for the rest.
pub fn left_out(words: Vec<String>) -> Vec<String> {
    let mut left = Vec::new();
    let mut words = words.into_iter();
    while let Some(word) = words.next() {
        let value = match word.strip_prefix(&format!("{FLAG}=")) {
            Some(value) => Some(value.to_owned()),
            None if word == FLAG => words.next(),
            None => {
                left.push(word);
                continue;
            }
        };
        left.push(FLAG.to_owned());
        left.extend(value.map(|value| blank(&value)));
    }
    left
}

fn blank(value: &str) -> String {
    let id = value
        .split_once('=')
        .map(|(id, _)| id)
        .filter(|id| orcnotes_core::instruction::parse_id(id).is_ok())
        .unwrap_or("<id>");
    format!("{id}=<words>")
}

fn is_flag(word: &str) -> bool {
    word.split('=').next() == Some(FLAG)
}
