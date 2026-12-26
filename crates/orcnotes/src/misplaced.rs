//! A flag given to a command that doesn't take it (#336): its usage error
//! names the commands of the same group that do. It gives each one's shape,
//! never a command to run: the flag doesn't say which of them was meant, and
//! agents follow advice literally. Everything comes from the CLI's own
//! definition, so a new command or flag needs nothing here.

use crate::cli::{self, Cli};
use clap::builder::ValueRange;
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{Arg, Command, CommandFactory, Error};
use orcnotes_core::names::CLI;

/// The most commands shown by their shape; more are only named.
const MOST_SHAPES: usize = 6;

/// `error`, or, when `words` gave a flag to a command that doesn't take it,
/// the same error naming the commands that do. A flag that only another
/// group takes keeps clap's answer without its tip to pass the flag as a
/// value after `--`, and one that no command takes keeps all of it.
pub fn explain(mut error: Error, words: &[String]) -> Error {
    let long = match error.get(ContextKind::InvalidArg) {
        Some(ContextValue::String(arg)) if error.kind() == ErrorKind::UnknownArgument => {
            arg.strip_prefix("--").map(str::to_owned)
        }
        _ => None,
    };
    let Some(long) = long else {
        return error;
    };
    let mut tree = Cli::command();
    tree.build();
    let (path, early) = given_to(words, &format!("--{long}"));
    if let Some(message) = answer(&tree, &path, early, &long) {
        let command = path
            .split_whitespace()
            .try_fold(&mut tree, |command, name| command.find_subcommand_mut(name));
        if let Some(command) = command {
            return command.error(ErrorKind::UnknownArgument, message);
        }
    }
    if !takers(&tree, "", &long).is_empty()
        && let Some(ContextValue::StyledStrs(mut tips)) = error.remove(ContextKind::Suggested)
    {
        tips.retain(|tip| !tip.to_string().starts_with("to pass '"));
        if !tips.is_empty() {
            error.insert(ContextKind::Suggested, ContextValue::StyledStrs(tips));
        }
    }
    error
}

/// The path of the command `flag` was given to, and whether the flag came
/// before that command's name. A command's name right after the flag may be
/// its value, so the flag was then given to the group before it.
fn given_to(words: &[String], flag: &str) -> (String, bool) {
    let path = cli::command_path_of(words);
    let Some(at) = words
        .iter()
        .position(|word| word.split('=').next() == Some(flag))
    else {
        return (path, false);
    };
    let before = cli::command_path_of(&words[..at]);
    let value = words.get(at + 1).filter(|_| words[at] == flag);
    let read = [&words[..at], value.map_or(&[], std::slice::from_ref)].concat();
    if cli::command_path_of(&read) != before {
        return (before, false);
    }
    let early = path != before && !words[..at].contains(&"--".to_owned());
    (path, early)
}

/// The message naming the commands that take `--<long>` in the closest group
/// around the command at `path` that has any. None when none has, or when
/// that command takes the flag and it didn't come `early`, before the
/// command's name, as after `--`.
fn answer(tree: &Command, path: &str, early: bool, long: &str) -> Option<String> {
    let found = format!("unexpected argument '--{long}' found");
    let names: Vec<&str> = path.split_whitespace().collect();
    let around = |depth: usize| -> Option<Vec<(String, String)>> {
        let group = names[..depth]
            .iter()
            .try_fold(tree, |group, name| group.find_subcommand(name))?;
        Some(takers(group, &names[..depth].join(" "), long))
    };
    let commands = (1..=names.len())
        .rev()
        .filter_map(around)
        .find(|commands| !commands.is_empty())?;
    if let Some((_, shape)) = commands.iter().find(|(name, _)| name == path) {
        return early.then(|| {
            format!("{found}; it goes after the name of the command that takes it: `{shape}`")
        });
    }
    let list = if commands.len() > MOST_SHAPES {
        let named: Vec<String> = commands
            .iter()
            .map(|(name, _)| format!("`{name}`"))
            .collect();
        format!(" {}", named.join(", "))
    } else {
        let shapes = commands.iter().map(|(_, shape)| format!("\n  `{shape}`"));
        shapes.collect()
    };
    Some(format!(
        "{found}; `{CLI} {path}` doesn't take it. It's a flag of the following, whose --help lists what else they need:{list}"
    ))
}

/// Each of `command`, at `path`, and the commands under it that takes
/// `--<long>`, as defined: its name, such as `entry edit`, and its shape,
/// such as `orcnotes entry edit <ENTRY> --title <TITLE>`. A shape with no
/// placeholder would be a finished command, such as `orcnotes session check
/// --have-all`, so the name stands for it.
fn takers(command: &Command, path: &str, long: &str) -> Vec<(String, String)> {
    let own = command
        .get_arguments()
        .find(|arg| !arg.is_global_set() && arg.get_long() == Some(long));
    let mut found: Vec<(String, String)> = Vec::new();
    if let Some(flag) = own {
        let required = command
            .get_positionals()
            .filter(|arg| arg.is_required_set());
        let arguments: Vec<String> = required.chain([flag]).map(Arg::to_string).collect();
        let needs_value = |range: ValueRange| range.min_values() > 0;
        let shape = if arguments.len() > 1 || flag.get_num_args().is_some_and(needs_value) {
            format!("{CLI} {path} {}", arguments.join(" "))
        } else {
            path.to_owned()
        };
        found.push((path.to_owned(), shape));
    }
    for sub in command.get_subcommands() {
        let path = format!("{path} {}", sub.get_name());
        found.extend(takers(sub, path.trim_start(), long));
    }
    found
}
