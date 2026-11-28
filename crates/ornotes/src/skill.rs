//! The OR Notes skill for Claude Code: embedded in the binary and installed
//! into Claude Code's global skill folder with a marker naming the CLI version
//! that wrote it.

use ornotes_core::{Error, ErrorCode, Result};
use std::path::{Path, PathBuf};

/// The skill, as the repository holds it at `skills/ornotes/SKILL.md`.
pub const SKILL: &str = include_str!("../../../skills/ornotes/SKILL.md");

/// The CLI's version, which the installed copy's marker records.
pub const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

const MARKER_PREFIX: &str = "<!-- ornotes-skill-version: ";
const MARKER_SUFFIX: &str = " -->";

/// Where the skill is installed: `<claude-config>/skills/ornotes/SKILL.md`,
/// where `<claude-config>` is `CLAUDE_CONFIG_DIR` when set and non-empty, and
/// `$HOME/.claude` otherwise.
pub fn path() -> Result<PathBuf> {
    let config = match std::env::var_os("CLAUDE_CONFIG_DIR").filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => std::env::var_os("HOME")
            .filter(|home| !home.is_empty())
            .map(|home| PathBuf::from(home).join(".claude"))
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::Io,
                    "can't find Claude Code's folder: set CLAUDE_CONFIG_DIR or HOME",
                )
            })?,
    };
    Ok(config.join("skills").join("ornotes").join("SKILL.md"))
}

/// The installed copy's text: the skill followed by the version marker line.
pub fn contents() -> String {
    format!(
        "{}\n{MARKER_PREFIX}{CLI_VERSION}{MARKER_SUFFIX}\n",
        SKILL.trim_end()
    )
}

/// The version in a copy's marker, or `None` when it has no marker.
pub fn marker_version(text: &str) -> Option<&str> {
    text.lines().rev().find_map(|line| {
        line.trim()
            .strip_prefix(MARKER_PREFIX)?
            .strip_suffix(MARKER_SUFFIX)
            .map(str::trim)
    })
}

/// Writes the skill at `path`, creating its folders and replacing any copy.
/// It writes a temporary file beside it and renames it into place, so a
/// reader never sees a half-written copy. It refuses to write when the skill
/// folder or the file is a symbolic link, which may point into a repository
/// (NFR-006).
pub fn write(path: &Path) -> Result<()> {
    let folder = path
        .parent()
        .expect("the skill path always has a parent folder");
    if let Some(link) = [folder, path]
        .into_iter()
        .find(|candidate| is_symlink(candidate))
    {
        return Err(Error::new(
            ErrorCode::Io,
            format!(
                "{} is a symbolic link, which may point into a repository, so OR Notes won't write through it; replace it with a real folder to let `ornotes skills install` manage the skill",
                link.display()
            ),
        ));
    }
    std::fs::create_dir_all(folder)?;
    let temporary = folder.join(format!(".SKILL.md.{}.tmp", std::process::id()));
    if let Err(error) =
        std::fs::write(&temporary, contents()).and_then(|()| std::fs::rename(&temporary, path))
    {
        let _ = std::fs::remove_file(&temporary);
        return Err(error.into());
    }
    Ok(())
}

/// Whether a path is itself a symbolic link (not followed).
fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// Rewrites an installed copy whose marker doesn't name the CLI's version,
/// and returns the notice to show, if any. It reads the copy once and never
/// creates a copy that isn't installed; a failure becomes a notice, never an
/// error, so no command fails because of it.
pub fn refresh() -> Option<String> {
    let path = path().ok()?;
    let failed = |reason: &dyn std::fmt::Display| {
        Some(format!(
            "Couldn't refresh the OR Notes skill at {}: {reason}.",
            path.display()
        ))
    };
    let text = match std::fs::read(&path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => return failed(&error),
    };
    if marker_version(&text) == Some(CLI_VERSION) {
        return None;
    }
    match write(&path) {
        Ok(()) => Some(format!(
            "Refreshed the OR Notes skill at {} to {CLI_VERSION}.",
            path.display()
        )),
        Err(error) => failed(&error.message),
    }
}

/// What `skills status` reports about the installed copy.
pub struct Status {
    pub path: PathBuf,
    pub installed: bool,
    pub installed_version: Option<String>,
}

/// Reads the installed copy, if there is one.
pub fn status() -> Result<Status> {
    let path = path()?;
    match std::fs::read(&path) {
        Ok(bytes) => Ok(Status {
            installed_version: marker_version(&String::from_utf8_lossy(&bytes)).map(str::to_owned),
            installed: true,
            path,
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Status {
            path,
            installed: false,
            installed_version: None,
        }),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::SKILL;
    use crate::cli::Cli;
    use clap::CommandFactory;
    use ornotes_core::baseline;

    // The skill describes the baseline (spec FR-033), so a baseline change
    // must change the skill too.
    mod given_the_embedded_skill {
        use super::*;

        #[test]
        fn then_it_names_every_baseline_workflow() {
            let missing: Vec<&str> = baseline::WORKFLOWS
                .iter()
                .map(|workflow| workflow.name)
                .filter(|name| !SKILL.contains(&format!("`{name}`")))
                .collect();
            assert!(missing.is_empty(), "missing workflows: {missing:?}");
        }

        #[test]
        fn then_it_names_every_baseline_status() {
            let missing: Vec<String> = baseline::WORKFLOWS
                .iter()
                .flat_map(|workflow| workflow.statuses.iter().map(|status| status.name))
                .filter(|name| !SKILL.contains(&format!("`{name}`")))
                .map(str::to_owned)
                .collect();
            assert!(missing.is_empty(), "missing statuses: {missing:?}");
        }

        #[test]
        fn then_it_names_every_top_level_command() {
            let missing: Vec<String> = Cli::command()
                .get_subcommands()
                .map(|command| command.get_name().to_owned())
                .filter(|name| !SKILL.contains(&format!("ornotes {name}")))
                .collect();
            assert!(missing.is_empty(), "missing commands: {missing:?}");
        }
    }
}
