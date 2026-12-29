//! Whether a command line the parser refused names a command that only
//! reads, so no notice calls it a refused write (agent-paper-cuts FR-012).
//!
//! [`Command::kind`](crate::cli::Command::kind) says what a command does,
//! but only of a parsed one. So this parses a line of its own for the same
//! subcommand, made from the command tree, and asks that.

use crate::cli::{Cli, CommandPath, Kind};
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{Arg, Command, CommandFactory, FromArgMatches};

/// Values to try for an argument that lists none of its own, until one
/// parses. `tests/only_reads.rs` fails for an argument that none suits.
const VALUES: [&str; 7] = [
    "1", "global", "start", "todo", "none", "surface", "surfaced",
];

/// Whether `words`, a command line after the program's name, certainly name
/// a command that only reads, whatever flags it was meant to have.
pub fn only_reads(words: &[String]) -> bool {
    let path = CommandPath::of(words);
    path.certain && path_only_reads(&path.names) == Some(true)
}

/// Whether the command at the subcommand path `names` only reads, whichever
/// of its flags it's given. `None` when no line made for it parses, as for a
/// group that needs a subcommand.
pub fn path_only_reads(names: &[String]) -> Option<bool> {
    let tree = built_tree();
    let (args, grouped) = arguments(&tree, names)?;
    let kind = |given: &[&Arg]| Some(line(names, &args, given)?.1.command.kind());
    if kind(&grouped)? != Kind::Read {
        return Some(false);
    }
    // A flag can make a read a write, as `session check --reload` does.
    for arg in &args {
        if kind(&[grouped.as_slice(), &[*arg]].concat())? != Kind::Read {
            return Some(false);
        }
    }
    Some(true)
}

/// The shortest line that names the command at the subcommand path `names`,
/// without the program's name, and what it parses to. `None` when none made
/// for it parses.
pub fn shortest_line(names: &[String]) -> Option<(Vec<String>, Cli)> {
    let tree = built_tree();
    let (args, grouped) = arguments(&tree, names)?;
    line(names, &args, &grouped)
}

fn built_tree() -> Command {
    let mut tree = Cli::command();
    tree.build();
    tree
}

/// The arguments the command at `names` takes, and those of them it needs
/// one of. A group names its missing argument by all it could be, so its
/// first is given at once; [`line`] finds the other required ones.
fn arguments<'a>(tree: &'a Command, names: &[String]) -> Option<(Vec<&'a Arg>, Vec<&'a Arg>)> {
    let mut command = tree;
    for name in names {
        command = command.find_subcommand(name)?;
    }
    let args: Vec<&Arg> = command
        .get_arguments()
        .filter(|arg| !arg.is_global_set() && arg.get_id() != "help")
        .collect();
    let grouped = command
        .get_groups()
        .filter(|group| group.is_required_set())
        .filter_map(|group| group.get_args().next())
        .filter_map(|id| args.iter().copied().find(|arg| arg.get_id() == id))
        .collect();
    Some((args, grouped))
}

/// The line of the command at `names`, which takes `args`, given `given` and
/// whatever else it then requires, each with the first of its values that
/// parses, and what it parses to.
fn line(names: &[String], args: &[&Arg], given: &[&Arg]) -> Option<(Vec<String>, Cli)> {
    // An argument needed only when another isn't given shows as `[ENTRY]`,
    // and as `<ENTRY>` in the error that misses it.
    let bare = |name: &str| name.replace(['<', '>', '[', ']'], "");
    let named = |name: &str| {
        args.iter()
            .copied()
            .find(|arg| bare(&arg.to_string()) == bare(name))
    };
    // An argument with no flag is known by its place, so it needs those
    // before it.
    let last = given.iter().filter_map(|arg| arg.get_index()).max();
    let mut given: Vec<(&Arg, usize)> = args
        .iter()
        .filter(|arg| {
            given.iter().any(|other| other.get_id() == arg.get_id())
                || arg.get_index().is_some_and(|index| Some(index) < last)
        })
        .map(|arg| (*arg, 0))
        .collect();
    loop {
        let mut line = vec!["orcnotes".to_owned()];
        line.extend(names.iter().cloned());
        for (arg, value) in &given {
            if let Some(long) = arg.get_long() {
                line.push(format!("--{long}"));
            }
            if arg.get_action().takes_values() {
                line.push(values(arg).into_iter().nth(*value)?);
            }
        }
        let parsed = Cli::command()
            .try_get_matches_from(&line)
            .and_then(|matches| Cli::from_arg_matches(&matches));
        let error = match parsed {
            Ok(cli) => return Some((line.split_off(1), cli)),
            Err(error) => error,
        };
        match (error.kind(), error.get(ContextKind::InvalidArg)?) {
            (ErrorKind::MissingRequiredArgument, ContextValue::Strings(missing)) => {
                let before = given.len();
                for arg in missing.iter().filter_map(|name| named(name)) {
                    if given
                        .iter()
                        .all(|(other, _)| other.get_id() != arg.get_id())
                    {
                        given.push((arg, 0));
                    }
                }
                if given.len() == before {
                    return None;
                }
            }
            (
                ErrorKind::InvalidValue | ErrorKind::ValueValidation,
                ContextValue::String(refused),
            ) => {
                let (_, value) = given
                    .iter_mut()
                    .find(|(arg, _)| arg.to_string() == *refused)?;
                *value += 1;
            }
            _ => return None,
        }
    }
}

/// The values to try for `arg`: those it lists, then [`VALUES`].
fn values(arg: &Arg) -> Vec<String> {
    let listed = arg.get_possible_values();
    listed
        .iter()
        .map(|value| value.get_name().to_owned())
        .chain(VALUES.map(str::to_owned))
        .collect()
}
