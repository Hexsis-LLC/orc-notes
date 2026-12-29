//! The place a command was told to work in, its `--workspace` and
//! `--machine`, which the commands it prints carry too, so each runs where
//! it was printed (agent-paper-cuts FR-020). [`crate::renamed`] adds it to
//! every command it builds. Only the CLI sets one. It's never stored: a
//! replay builds each command without it.

use crate::renamed::flag;
use std::cell::RefCell;

/// What a command takes of a place.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Takes {
    /// Whether it acts in or reads a workspace, which `--workspace` names.
    pub workspace: bool,
    /// Whether it reads another machine's copy with `--machine`.
    pub machine: bool,
}

/// Where the running command was told to work.
#[derive(Debug, Clone)]
pub struct Place {
    /// Its `--workspace`.
    pub workspace: Option<String>,
    /// Its `--machine`, when that names the copy it reads.
    pub machine: Option<String>,
    /// What the command with these words after `orcnotes` takes.
    pub takes: fn(&[&str]) -> Takes,
}

thread_local! {
    static PLACE: RefCell<Option<Place>> = const { RefCell::new(None) };
}

/// Sets the place of the command this thread runs.
pub fn set(place: Option<Place>) {
    PLACE.with(|current| *current.borrow_mut() = place);
}

/// The running command renamed its workspace to `name`, which what it prints
/// from now on names.
pub fn renamed_to(name: &str) {
    PLACE.with(|current| {
        if let Some(place) = current.borrow_mut().as_mut()
            && place.workspace.is_some()
        {
            place.workspace = Some(name.to_owned());
        }
    });
}

/// Runs `f`, the write that may call [`renamed_to`]. When it's refused, the
/// workspace kept its name, so the place it had comes back.
pub fn back_if_refused<T, E>(f: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    let before = PLACE.with(|current| current.borrow().clone());
    let done = f();
    if done.is_err() {
        set(before);
    }
    done
}

/// Runs `f`, whose commands carry no place: they're for another machine, or
/// about this one whatever the running command reads.
pub fn elsewhere<T>(f: impl FnOnce() -> T) -> T {
    let place = PLACE.with(RefCell::take);
    let done = f();
    set(place);
    done
}

/// The flags to add to `command`, each with a space before it: those of the
/// place that it takes and that aren't among the flags in `given`.
pub(crate) fn flags_for(command: &str, given: &str) -> String {
    let Some(words) = command.strip_prefix("orcnotes ") else {
        return String::new();
    };
    if crate::sync::scope::replaying() {
        return String::new();
    }
    PLACE.with(|current| {
        let current = current.borrow();
        let Some(place) = current.as_ref() else {
            return String::new();
        };
        let takes = (place.takes)(&words.split(' ').collect::<Vec<_>>());
        let mut flags = String::new();
        if let Some(workspace) = &place.workspace
            && takes.workspace
            && !has_flag(given, "workspace")
        {
            flags.push_str(&format!(" {}", flag("workspace", workspace)));
        }
        if let Some(machine) = &place.machine
            && takes.machine
            && !has_flag(given, "machine")
            && !has_flag(given, "all-machines")
        {
            flags.push_str(&format!(" {}", flag("machine", machine)));
        }
        flags
    })
}

/// Whether `flags` has the flag `--<name>`. No value reads as one: a value
/// that starts with `-` follows its own flag's `=`.
fn has_flag(flags: &str, name: &str) -> bool {
    shell_words(flags).iter().any(|word| {
        word.strip_prefix("--")
            .and_then(|word| word.strip_prefix(name))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('='))
    })
}

/// The words a POSIX shell splits `text` into. An unquoted backslash, as in
/// the `'\''` that quotes a `'`, takes the next character as it is.
fn shell_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => quoted = !quoted,
            '\\' if !quoted => word.extend(chars.next()),
            ' ' if !quoted => words.push(std::mem::take(&mut word)),
            c => word.push(c),
        }
    }
    words.push(word);
    words
}
