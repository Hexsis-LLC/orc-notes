//! Which commands take the place the running command was given, for the
//! commands it prints (agent-paper-cuts FR-020). `tests/advice_place.rs`
//! checks the lists against the parser and against what each command does
//! outside a repository.

use crate::cli::Cli;
use orcnotes_core::place::{self, Place, Takes};

/// Has every command printed from now on carry `cli`'s `--workspace` and
/// `--machine`, where it takes them.
pub fn set(cli: &Cli) {
    // Elsewhere `--machine` is the machine a change is for, or refused.
    let reads = cli.command.takes_machine();
    place::set(Some(Place {
        workspace: cli.workspace.clone(),
        machine: cli.machine.clone().filter(|_| reads),
        takes,
    }));
}

/// What the command with these words after `orcnotes` takes. One that makes a
/// workspace, or names what it's about in full, takes neither.
pub fn takes(words: &[&str]) -> Takes {
    let (workspace, machine) = match words {
        [
            "init" | "show" | "skills" | "update" | "sync" | "machine",
            ..,
        ]
        | ["harness", "add", ..]
        | ["workspace", "delete", ..] => (false, false),
        ["workspace" | "harness", "list", ..] => (false, true),
        ["entry", "human-note", rest @ ..] if rest.contains(&"--template") => (false, false),
        ["workspace", "show", ..]
        | ["session", "list" | "show", ..]
        | ["instructions", "list", ..]
        | ["workflow", "list" | "show", ..]
        | ["fog", "list" | "history", ..]
        | ["friction", "list" | "show", ..]
        | ["checkpoint", "show" | "list", ..]
        | [
            "entry",
            "show" | "list" | "transitions" | "history" | "diff",
            ..,
        ]
        | ["map" | "changes" | "waiting" | "link", ..] => (true, true),
        ["log", "add", ..]
        | ["retro", "record", ..]
        | ["entry", "human-note", "set", ..]
        | ["friction", "policy", "set" | "clear", ..] => (true, false),
        ["log" | "retro", ..] | ["entry", "human-note", ..] | ["friction", "policy", ..] => {
            (true, true)
        }
        [
            "workspace" | "session" | "instructions" | "workflow" | "entry" | "fog" | "friction"
            | "checkpoint",
            ..,
        ] => (true, false),
        _ => (false, false),
    };
    Takes { workspace, machine }
}
