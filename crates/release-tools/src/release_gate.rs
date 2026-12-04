//! The workspace-delete track's release gate (its spec's FR-025, ADR 0023):
//! the owner said "Wait for sync phase 3", so no release may carry
//! `orcnotes workspace delete` before deleting a workspace everywhere is
//! built. The build scripts' preflight runs [`check`] on the tree, and the
//! track removes it once it is on `main`.

use std::path::Path;

use crate::Error;

/// Where the CLI's commands are, and the enum the command is a variant of.
const CLI: &str = "crates/orcnotes/src/cli.rs";
const ENUM: &str = "pub enum WorkspaceCommand {";

/// The CLI's sources, and the text any use of the command holds.
const CLI_SOURCES: &str = "crates/orcnotes/src";
const USE: &str = "WorkspaceCommand::Delete";

/// What deleting everywhere needs beside the command: a description, and
/// where to find it, a file or a folder of `.rs` files, with the text that
/// marks it.
const NEEDED: &[(&str, &str, &str)] = &[
    (
        "the `workspace.delete` operation",
        "crates/orcnotes-core/src/sync/operation.rs",
        "#[serde(rename = \"workspace.delete\")]",
    ),
    (
        "the sync service's `erase_workspace`",
        "crates/orcnotes-sync-server/src",
        "fn erase_workspace",
    ),
    (
        "the receiver's `apply_workspace_delete`",
        "crates/orcnotes-core/src/sync",
        "fn apply_workspace_delete",
    ),
];

/// Refuses a tree at `root` whose CLI has `workspace delete` while it lacks
/// any of [`NEEDED`], naming each one it lacks. A tree where it can't find
/// the CLI's `WorkspaceCommand` is refused too, since it can't tell.
pub fn check(root: &Path) -> Result<(), Error> {
    if !has_command(root)? && !holds(&root.join(CLI_SOURCES), USE) {
        return Ok(());
    }
    let missing: Vec<&str> = NEEDED
        .iter()
        .filter(|(_, place, marker)| !holds(&root.join(place), marker))
        .map(|(what, _, _)| *what)
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(Error(format!(
        "the workspace-delete track's release gate holds: {CLI} has `orcnotes workspace delete`, but the tree lacks {}, so a release would carry a local-only delete; build the release from a tree with deleting everywhere, or without the command (docs/operations/release.md)",
        missing.join(", ")
    )))
}

/// Whether a `Delete` variant is inside `pub enum WorkspaceCommand {`, read
/// from that line to its closing `}` at the same indentation, so a `Delete`
/// in another enum doesn't count. Refuses when it can't read [`CLI`] or
/// find the enum in it.
fn has_command(root: &Path) -> Result<bool, Error> {
    let unknown = |why: String| {
        Error(format!(
            "the workspace-delete track's release gate can't tell whether the tree has `orcnotes workspace delete`: {why}; update the gate to where the CLI's commands are (crates/release-tools/src/release_gate.rs)"
        ))
    };
    let text = std::fs::read_to_string(root.join(CLI))
        .map_err(|error| unknown(format!("couldn't read {CLI}: {error}")))?;
    let mut lines = text.lines();
    let Some(start) = lines.by_ref().find(|line| line.trim_start() == ENUM) else {
        return Err(unknown(format!("{CLI} has no `{ENUM}`")));
    };
    let indent = start.len() - start.trim_start().len();
    let close = format!("{}}}", " ".repeat(indent));
    Ok(lines.take_while(|line| *line != close).any(|line| {
        let variant = line.trim_start();
        let depth = line.len() - variant.len();
        depth == indent + 4
            && (variant == "Delete,"
                || variant.starts_with("Delete {")
                || variant.starts_with("Delete("))
    }))
}

/// Whether the file at `place`, or any `.rs` file under the folder at
/// `place`, holds `marker`.
fn holds(place: &Path, marker: &str) -> bool {
    if place.is_file() {
        return std::fs::read_to_string(place).is_ok_and(|text| text.contains(marker));
    }
    let Ok(entries) = std::fs::read_dir(place) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        if path.is_dir() {
            holds(&path, marker)
        } else {
            path.extension().is_some_and(|ext| ext == "rs")
                && std::fs::read_to_string(&path).is_ok_and(|text| text.contains(marker))
        }
    })
}
