//! Inputs from before the rename to Orc Notes, refused with advice that
//! works (rename track FR-006, FR-007): environment variables named
//! `ORNOTES_*` and references with the `ornotes://` scheme.

use crate::error::{Error, ErrorCode, Result};
use crate::names::{self, legacy};
use std::ffi::OsString;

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

/// `word` as one shell word: as it is when it holds only letters, digits,
/// and `.`, `_`, `/`, or `-`, as most names do, or quoted with
/// [`shell_quote`].
pub fn shell_word(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'));
    if plain {
        word.to_owned()
    } else {
        shell_quote(word)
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
