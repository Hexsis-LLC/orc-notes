//! The harness hooks that bring an agent's session back after compaction
//! (retro-findings FR-090, FR-096, FR-100, ADR 0022): Claude Code's
//! `SessionStart` and `PreCompact` hooks in `<claude-config>/settings.json`,
//! and Codex's `SessionStart` hook in `<codex-home>/hooks.json`, each running
//! `orcnotes session context`.
//!
//! Orc Notes edits these files as text, so every byte outside its own hooks
//! stays as it was (NFR-007): it inserts its hooks as fixed strings at fixed
//! places, finds them again by those strings, and takes out exactly what it
//! put in. The result is checked as JSON before it's written.

use crate::block::Harness;
use crate::error::{Error, ErrorCode, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The command every Orc Notes hook runs starts with this, which is how its
/// hooks are found.
const COMMAND_PREFIX: &str = "orcnotes session context --harness";

/// One hook Orc Notes keeps: its event and the matcher group, as the exact
/// text it writes.
struct Hook {
    event: &'static str,
    group: String,
}

fn group(matcher: Option<&str>, command: &str) -> String {
    let hook = format!(r#"{{"type": "command", "command": "{command}"}}"#);
    match matcher {
        Some(matcher) => format!(r#"{{"matcher": "{matcher}", "hooks": [{hook}]}}"#),
        None => format!(r#"{{"hooks": [{hook}]}}"#),
    }
}

/// The hooks Orc Notes keeps for `harness`: `SessionStart` for both, and
/// `PreCompact` for Claude Code, whose output shapes the summary (FR-090,
/// FR-100).
fn hooks(harness: Harness) -> Vec<Hook> {
    let name = harness.as_str();
    let mut hooks = vec![Hook {
        event: "SessionStart",
        group: group(
            Some("startup|resume|compact"),
            &format!("{COMMAND_PREFIX} {name}"),
        ),
    }];
    if harness == Harness::ClaudeCode {
        hooks.push(Hook {
            event: "PreCompact",
            group: group(None, &format!("{COMMAND_PREFIX} {name} --pre-compact")),
        });
    }
    hooks
}

/// One harness's hook file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct File {
    pub harness: Harness,
    pub path: PathBuf,
}

/// Each harness's hook file on this machine: Claude Code's `settings.json`
/// and Codex's `hooks.json`.
pub fn files() -> Result<Vec<File>> {
    Ok(crate::block::files()?
        .into_iter()
        .map(|file| {
            let folder = file
                .path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default();
            let path = match file.harness {
                Harness::ClaudeCode => folder.join("settings.json"),
                Harness::Codex => folder.join("hooks.json"),
            };
            File {
                harness: file.harness,
                path,
            }
        })
        .collect())
}

/// Where a file's Orc Notes hooks stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Every hook is there as this CLI writes it.
    Current,
    /// Some Orc Notes hook is there, but not all as this CLI writes them.
    Outdated,
    /// No Orc Notes hook is there, or no file.
    Missing,
}

/// The state of `harness`'s hooks in `text`.
fn state_of(text: &str, harness: Harness) -> State {
    let hooks = hooks(harness);
    if hooks.iter().all(|hook| text.contains(&hook.group)) {
        State::Current
    } else if text.contains(COMMAND_PREFIX) {
        State::Outdated
    } else {
        State::Missing
    }
}

/// Where `file`'s hooks stand; settings that aren't valid JSON are refused
/// with `HARNESS_SETTINGS_INVALID`.
pub fn state(file: &File) -> Result<State> {
    Ok(match read(&file.path)? {
        Some(text) => {
            parse(&file.path, &text)?;
            state_of(&text, file.harness)
        }
        None => State::Missing,
    })
}

fn read(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::new(
            ErrorCode::Io,
            format!("can't read {}: {error}", path.display()),
        )),
    }
}

/// Parses settings, refusing what isn't a JSON object with
/// `HARNESS_SETTINGS_INVALID` (FR-090).
fn parse(path: &Path, text: &str) -> Result<serde_json::Value> {
    let invalid = |why: String| {
        Error::new(
            ErrorCode::HarnessSettingsInvalid,
            format!(
                "{} isn't valid settings ({why}), so Orc Notes won't change it: fix the file, then run `orcnotes skills install`",
                path.display()
            ),
        )
        .with_details(serde_json::json!({ "path": path, "error": why }))
    };
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|error| invalid(error.to_string()))?;
    if !value.is_object() {
        return Err(invalid("it isn't a JSON object".to_owned()));
    }
    if let Some(hooks) = value.get("hooks")
        && !hooks.is_object()
    {
        return Err(invalid("its `hooks` isn't an object".to_owned()));
    }
    Ok(value)
}

static WRITES: Mutex<()> = Mutex::new(());

/// What a write did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrote {
    Nothing,
    Written,
}

/// The file Orc Notes creates when there is none: only its hooks.
fn created(harness: Harness) -> String {
    format!("{{\n  {}\n}}\n", hooks_member(harness))
}

/// `"hooks": {...}` holding every Orc Notes hook, as inserted where the
/// settings have no `hooks`. Its events go on lines of their own, unlike an
/// event inserted into an existing `hooks`, so removal never mistakes one
/// for the other and takes out a `hooks` the person wrote.
fn hooks_member(harness: Harness) -> String {
    let events: Vec<String> = hooks(harness)
        .iter()
        .map(|hook| format!(r#"    "{}": [{}]"#, hook.event, hook.group))
        .collect();
    format!("\"hooks\": {{\n{}\n  }}", events.join(",\n"))
}

/// Merges `file`'s hooks in beside every other key and hook, rewriting only
/// Orc Notes' own (FR-090, FR-096): writes only when they aren't current.
pub fn install(file: &File) -> Result<Wrote> {
    let _held = WRITES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    refuse_link(&file.path)?;
    let Some(text) = read(&file.path)? else {
        write_text(&file.path, &created(file.harness))?;
        return Ok(Wrote::Written);
    };
    parse(&file.path, &text)?;
    if state_of(&text, file.harness) == State::Current {
        return Ok(Wrote::Nothing);
    }
    let mut text = without(&text, file.harness);
    for hook in hooks(file.harness) {
        text = with(&file.path, &text, &hook, file.harness)?;
    }
    parse(&file.path, &text)?;
    write_text(&file.path, &text)?;
    Ok(Wrote::Written)
}

/// Takes out exactly the hooks Orc Notes put in, and `hooks` or an event key
/// only when its hooks were all they held; deletes a file it created that
/// holds nothing else (FR-090). Returns whether there was any.
pub fn remove(file: &File) -> Result<bool> {
    let _held = WRITES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    refuse_link(&file.path)?;
    let Some(text) = read(&file.path)? else {
        return Ok(false);
    };
    if !text.contains(COMMAND_PREFIX) {
        return Ok(false);
    }
    parse(&file.path, &text)?;
    if text == created(file.harness) {
        std::fs::remove_file(&file.path).map_err(|error| io_error(&file.path, error))?;
        return Ok(true);
    }
    let rest = without(&text, file.harness);
    parse(&file.path, &rest)?;
    write_text(&file.path, &rest)?;
    Ok(true)
}

/// `text` with Orc Notes' current hooks taken out, undoing each way
/// [`with`] inserts them, newest first.
fn without(text: &str, harness: Harness) -> String {
    let mut text = text.to_owned();
    let member = hooks_member(harness);
    for inserted in [format!("\n  {member},"), member.clone()] {
        text = text.replacen(&inserted, "", 1);
    }
    for hook in hooks(harness).iter().rev() {
        let event = format!(r#""{}": [{}]"#, hook.event, hook.group);
        for inserted in [
            format!("\n    {event},"),
            event.clone(),
            format!("{}, ", hook.group),
            hook.group.clone(),
        ] {
            if text.contains(&inserted) {
                text = text.replacen(&inserted, "", 1);
                break;
            }
        }
    }
    text
}

/// `text` with `hook` inserted: as the first member of a top-level `hooks`
/// that doesn't exist, as the first event of `hooks` when it lacks the
/// event, or as the first group of the event's array.
fn with(path: &Path, text: &str, hook: &Hook, harness: Harness) -> Result<String> {
    if text.contains(&hook.group) {
        return Ok(text.to_owned());
    }
    let malformed = || {
        Error::new(
            ErrorCode::HarnessSettingsInvalid,
            format!(
                "{} isn't settings Orc Notes can add its hooks to; fix the file, then run `orcnotes skills install`",
                path.display()
            ),
        )
    };
    let root = first_char(text, 0).filter(|&at| text[at..].starts_with('{'));
    let root = root.ok_or_else(malformed)?;
    let Some((hooks_start, _)) = member(text, root, "hooks") else {
        let insert = if is_empty(text, root) {
            hooks_member(harness)
        } else {
            format!("\n  {},", hooks_member(harness))
        };
        return Ok(splice(text, root + 1, &insert));
    };
    if !text[hooks_start..].starts_with('{') {
        return Err(malformed());
    }
    let event = format!(r#""{}": [{}]"#, hook.event, hook.group);
    let Some((array, _)) = member(text, hooks_start, hook.event) else {
        let insert = if is_empty(text, hooks_start) {
            event
        } else {
            format!("\n    {event},")
        };
        return Ok(splice(text, hooks_start + 1, &insert));
    };
    if !text[array..].starts_with('[') {
        return Err(malformed());
    }
    let insert = if is_empty(text, array) {
        hook.group.clone()
    } else {
        format!("{}, ", hook.group)
    };
    Ok(splice(text, array + 1, &insert))
}

fn splice(text: &str, at: usize, insert: &str) -> String {
    format!("{}{insert}{}", &text[..at], &text[at..])
}

/// The byte offset of the first character at or after `from` that isn't
/// white space.
fn first_char(text: &str, from: usize) -> Option<usize> {
    text[from..]
        .char_indices()
        .find(|(_, c)| !c.is_whitespace())
        .map(|(at, _)| from + at)
}

/// Whether the object or array opening at `open` is empty.
fn is_empty(text: &str, open: usize) -> bool {
    first_char(text, open + 1).is_some_and(|at| matches!(&text[at..at + 1], "}" | "]"))
}

/// The span of the value at `at`: from its first byte to just after its
/// last.
fn value_end(text: &str, at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    match bytes.get(at)? {
        b'"' => string_end(text, at),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut i = at;
            while i < bytes.len() {
                match bytes[i] {
                    b'"' => {
                        i = string_end(text, i)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(i + 1);
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            None
        }
        _ => {
            let rest = &text[at..];
            let len = rest
                .find(|c: char| c == ',' || c == '}' || c == ']' || c.is_whitespace())
                .unwrap_or(rest.len());
            Some(at + len)
        }
    }
}

/// Just after the string starting at `at`.
fn string_end(text: &str, at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = at + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

/// The span of the value of the member `key` of the object opening at
/// `open`, if it has one.
fn member(text: &str, open: usize, key: &str) -> Option<(usize, usize)> {
    let mut at = first_char(text, open + 1)?;
    loop {
        if text[at..].starts_with('}') {
            return None;
        }
        let key_end = string_end(text, at)?;
        let found: String = serde_json::from_str(&text[at..key_end]).ok()?;
        let colon = first_char(text, key_end)?;
        let value = first_char(text, colon + 1)?;
        let end = value_end(text, value)?;
        if found == key {
            return Some((value, end));
        }
        let next = first_char(text, end)?;
        if text[next..].starts_with(',') {
            at = first_char(text, next + 1)?;
        } else {
            return None;
        }
    }
}

fn write_text(path: &Path, text: &str) -> Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| io_error(path, error))?;
    }
    crate::block::replace_keeping_permissions(path, text.as_bytes())
        .map_err(|error| io_error(path, error))
}

fn io_error(path: &Path, error: std::io::Error) -> Error {
    Error::new(
        ErrorCode::Io,
        format!("can't write {}: {error}", path.display()),
    )
}

fn refuse_link(path: &Path) -> Result<()> {
    if crate::block::is_link(path) {
        return Err(Error::new(
            ErrorCode::Io,
            format!(
                "{} is a symbolic link, which may point into a repository, so Orc Notes won't write its hooks through it; replace it with a real file to let `orcnotes skills install` keep the hooks",
                path.display()
            ),
        )
        .with_details(serde_json::json!({ "path": path })));
    }
    Ok(())
}
