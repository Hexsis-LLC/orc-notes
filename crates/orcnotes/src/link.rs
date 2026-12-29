//! What an unlinked checkout is told of another machine's workspace for the
//! same repository (sync-service FR-039, FR-054).

use crate::group::{Groups, Part};
use crate::holders::{Copy, Holder, Holdings};
use orcnotes_core::place;
use orcnotes_core::renamed::advised_span;
use orcnotes_core::{Error, ErrorCode};
use serde_json::json;
use std::path::{Path, PathBuf};

/// The advice placeholder for a reason, which the agent fills.
const WHY: &str = "'<why>'";

/// This checkout's root, for the advice of an unlinked checkout.
pub fn checkout_root(cwd: &Path) -> Option<PathBuf> {
    orcnotes_core::detect::main_worktree_root(cwd)
        .ok()
        .flatten()
}

/// The refusal for a checkout with no workspace here whose Git remote
/// another machine's workspace is for (FR-039), or none.
pub fn not_linked(held: &Holdings, root: &Path) -> Option<Error> {
    let remote = orcnotes_core::detect::git_remote(root)?;
    let found = held.for_remote(&remote);
    let (copy, name) = found.first()?;
    if let Some(part) = part_here(held, &found) {
        return Some(
            Error::new(
                ErrorCode::WorkspaceNotLinked,
                format!(
                    "the repository at {} has no workspace here: {}, and a project has one on each machine. {}",
                    root.display(),
                    crate::linking::taking_part(&part),
                    crate::linking::WORK_THERE
                ),
            )
            .with_details(json!({
                "workspace": part.workspace.name,
                "machine": part.machine_name(),
                "repo_root": root.to_string_lossy(),
            })),
        );
    }
    Some(
        Error::new(
            ErrorCode::WorkspaceNotLinked,
            format!(
                "the repository at {} has no workspace here, but {}'s workspace '{name}' is for the same Git remote; join it with {}, or make a separate workspace for this checkout with `orcnotes init`",
                root.display(),
                copy.machine.name,
                // For this checkout, whichever workspace was named.
                place::elsewhere(|| advised_span(
                    "orcnotes workspace link {} --machine {} --reason {+}",
                    &[&name, &copy.machine.name, &WHY],
                )),
            ),
        )
        .with_details(json!({
            "workspace": name,
            "machine": copy.machine.name,
            "repo_root": root.to_string_lossy(),
        })),
    )
}

/// This machine's part of a project one of `found` is in, if it has one: a
/// second clone here can't join it too.
fn part_here(held: &Holdings, found: &[(Copy, String)]) -> Option<Part> {
    let groups = Groups::read(held).ok()?;
    found
        .iter()
        .find_map(|(copy, name)| groups.of(&Holder::Copy(copy.clone()), name)?.own().cloned())
}

/// The notice `init` gives in a checkout another machine's workspace is
/// for (FR-039), or none.
pub fn init_notice(held: &Holdings, root: &Path) -> Option<String> {
    let remote = orcnotes_core::detect::git_remote(root)?;
    let found = held.for_remote(&remote);
    let (copy, name) = found.first()?;
    if part_here(held, &found).is_some() {
        return None;
    }
    Some(format!(
        "{}'s workspace '{name}' is for this repository too; to show the two as one project on every machine, link them with {}",
        copy.machine.name,
        advised_span(
            "orcnotes workspace link {} --machine {} --reason {+}",
            &[&name, &copy.machine.name, &WHY]
        )
    ))
}
