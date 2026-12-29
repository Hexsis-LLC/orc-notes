//! The commands Orc Notes prints and returns, read the way a person or an
//! agent reads them: out of the text's code spans and the JSON's strings.

use super::Env;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

/// The commands in `text`: each code span that starts `orcnotes `, whatever
/// fences it. A span ends at the next run of as many backticks as opened it.
pub fn commands_in(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices("orcnotes ") {
        let before = &text[..at];
        let padded = before.strip_suffix(' ').filter(|rest| rest.ends_with('`'));
        let before = padded.unwrap_or(before);
        let fence = before.len() - before.trim_end_matches('`').len();
        if fence == 0 {
            continue;
        }
        let end = closing(&text[at..], fence).unwrap_or(text.len() - at);
        let command = &text[at..at + end];
        let command = padded.map_or(command, |_| command.strip_suffix(' ').unwrap_or(command));
        found.push(command.to_owned());
    }
    found
}

/// Where the first run of exactly `fence` backticks in `text` starts.
fn closing(text: &str, fence: usize) -> Option<usize> {
    let mut at = 0;
    while let Some(start) = text[at..].find('`').map(|start| at + start) {
        let run = text[start..].len() - text[start..].trim_start_matches('`').len();
        if run == fence {
            return Some(start);
        }
        at = start + run;
    }
    None
}

/// The commands in every string of `value`: the string itself when it's one,
/// or those in its text.
pub fn commands_of(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) if text.starts_with("orcnotes ") => vec![text.clone()],
        Value::String(text) => commands_in(text),
        Value::Array(items) => items.iter().flat_map(commands_of).collect(),
        Value::Object(fields) => fields.values().flat_map(commands_of).collect(),
        _ => Vec::new(),
    }
}

/// The strings of `value` that are one command wrapped in backticks. A field
/// that is a command holds it bare, since a shell runs what backticks hold and
/// then runs its output; backticks set a command off from the text around it.
pub fn wrapped_in(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) => {
            let whole = text.starts_with('`') && text.ends_with('`');
            let one = whole && commands_in(text).len() == 1;
            one.then(|| text.clone()).into_iter().collect()
        }
        Value::Array(items) => items.iter().flat_map(wrapped_in).collect(),
        Value::Object(fields) => fields.values().flat_map(wrapped_in).collect(),
        _ => Vec::new(),
    }
}

/// `command` with each placeholder outside single quotes filled by `fill`,
/// as the one who runs it fills them: a shell would read `<` as a redirect.
/// A placeholder's `...`, for several, goes with it.
pub fn filled(command: &str, fill: impl Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut quoted = false;
    let mut rest = command;
    while let Some(c) = rest.chars().next() {
        if c == '\\' && !quoted {
            let escaped = 1 + rest[1..].chars().next().map_or(0, char::len_utf8);
            out.push_str(&rest[..escaped]);
            rest = &rest[escaped..];
            continue;
        }
        if c == '\'' {
            quoted = !quoted;
        }
        if c == '<'
            && !quoted
            && let Some(end) = rest.find('>')
        {
            out.push_str(&fill(&rest[1..end]));
            rest = rest[end + 1..].trim_start_matches("...");
            continue;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The arguments a real shell gives `orcnotes` when it reads `command`, run
/// in `dir`, whose files show whether anything in it ran as code.
#[cfg(unix)]
pub fn shell_arguments(command: &str, dir: &Path) -> Vec<String> {
    let script = format!("orcnotes() {{ printf '%s\\0' \"$@\"; }}\n{command}");
    let output = std::process::Command::new("sh")
        .args(["-c", &script])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "the shell can't read {command}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let read = String::from_utf8(output.stdout).unwrap();
    let mut words: Vec<String> = read.split('\0').map(str::to_owned).collect();
    words.pop();
    words
}

/// What an agent gives for the placeholder `name`.
pub fn placeholder(name: &str) -> String {
    match name {
        "owner" => "agent",
        "n" => "1",
        "when" => "30d",
        "layer" => "global",
        "cadence" => "start",
        "harness" => "codex",
        "kind" => "shell",
        "key" => "shell:x",
        "workflow" => "work",
        "status" => "doing",
        "done-status" => "done",
        "entry" | "id" | "parent" => "e1",
        "fog" => "f1",
        "link" => "https://example.com",
        "path" => "/dev/null",
        _ => "x",
    }
    .to_owned()
}

/// What is wrong with `command`, or nothing when a shell splits it into
/// arguments the CLI takes. The name of a command alone, such as `orcnotes
/// entry move`, only mentions it, with the place it runs in or without.
#[cfg(unix)]
pub fn parse_error(command: &str, dir: &Path) -> Option<String> {
    use clap::Parser;
    if mentions(command) {
        return None;
    }
    // Where what it prints goes is the shell's, not an argument.
    let command = command.strip_suffix(" > <path>").unwrap_or(command);
    let words = shell_arguments(&filled(command, placeholder), dir);
    orcnotes::cli::Cli::try_parse_from([&["orcnotes".to_owned()][..], &words].concat())
        .err()
        .map(|error| {
            let why = error.to_string();
            format!("{command}\n    {}", why.lines().next().unwrap_or_default())
        })
}

/// Whether `command` is only a command's name, which text mentions, whatever
/// workspace and machine it names.
pub fn mentions(command: &str) -> bool {
    let command = without_place(command);
    command
        .chars()
        .all(|c| c.is_ascii_lowercase() || "- ".contains(c))
        && !command.contains(" -")
}

/// `command` without its `--workspace` and `--machine`.
pub fn without_place(command: &str) -> String {
    let mut command = command.to_owned();
    for flag in [" --workspace", " --machine"] {
        let Some(at) = command.find(flag) else {
            continue;
        };
        let value = at + flag.len();
        if !command[value..].starts_with([' ', '=']) {
            continue;
        }
        let mut quoted = false;
        let end = command[value + 1..].find(|c| {
            quoted ^= c == '\'';
            c == ' ' && !quoted
        });
        let end = end.map_or(command.len(), |end| value + 1 + end);
        command.replace_range(at..end, "");
    }
    command
}

/// Every command the runs of a walk print and return.
#[derive(Default)]
pub struct Seen {
    pub commands: BTreeSet<String>,
    /// The `--json` fields [`wrapped_in`] finds.
    pub wrapped: BTreeSet<String>,
}

impl Seen {
    /// Runs `args` as text, then with `--json`, and keeps the commands of
    /// both. Neither run needs to succeed.
    pub fn see(&mut self, env: &Env, args: &[&str]) {
        self.see_in(env, &env.repo, args);
    }

    /// [`Seen::see`] in the folder `dir`.
    pub fn see_in(&mut self, env: &Env, dir: &Path, args: &[&str]) {
        let text = env.run_with(dir, args, &[]);
        for part in [&text.stdout, &text.stderr] {
            self.commands.extend(commands_in(part));
        }
        let json = env.run_with(dir, &[&["--json"], args].concat(), &[]);
        if json.stdout.trim().starts_with('{') {
            let value = json.json();
            self.commands.extend(commands_of(&value));
            self.wrapped.extend(wrapped_in(&value));
        }
    }
}
