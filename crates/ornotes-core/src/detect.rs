//! Finds the workspace a command runs in: the main worktree of the Git
//! repository around the current folder, read from the filesystem with no
//! `git` binary, or a workspace named with `--workspace`.

use crate::error::{Error, ErrorCode, Result};
use std::path::{Path, PathBuf};

/// Where a command's workspace comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Locator {
    /// The workspace of the repository whose main worktree is at this
    /// canonical path.
    Repository(PathBuf),
    /// The workspace with this name, chosen with `--workspace`.
    Named(String),
}

/// Works out the workspace locator for a command run in `cwd`, preferring the
/// `--workspace` override when given.
pub fn locate(cwd: &Path, workspace: Option<&str>) -> Result<Locator> {
    if let Some(name) = workspace {
        return Ok(Locator::Named(name.to_owned()));
    }
    match main_worktree_root(cwd)? {
        Some(root) => Ok(Locator::Repository(root)),
        None => Err(Error::new(
            ErrorCode::NotInWorkspace,
            "this folder isn't inside a Git repository; pass --workspace <name> to name a workspace, \
             or run `ornotes init --workspace <name>` to create one",
        )),
    }
}

/// The canonical root of the main worktree of the repository that contains
/// `start`, or `None` outside any repository. Every linked worktree of one
/// repository resolves to the same root.
pub fn main_worktree_root(start: &Path) -> Result<Option<PathBuf>> {
    let start = start.canonicalize()?;
    for dir in start.ancestors() {
        let dot_git = dir.join(".git");
        let Ok(meta) = std::fs::metadata(&dot_git) else {
            continue;
        };
        if meta.is_dir() {
            return Ok(Some(dir.to_path_buf()));
        }
        if meta.is_file() {
            return resolve_git_file(dir, &dot_git).map(Some);
        }
    }
    Ok(None)
}

/// Resolves a `.git` file (`gitdir: <path>`): a linked worktree points at
/// `<common>/worktrees/<name>`, whose `commondir` names the shared Git folder;
/// a separate-git-dir checkout or a submodule points at the shared Git folder
/// itself.
fn resolve_git_file(dir: &Path, dot_git: &Path) -> Result<PathBuf> {
    let contents = std::fs::read_to_string(dot_git)?;
    let Some(target) = contents.trim().strip_prefix("gitdir:") else {
        return Ok(dir.to_path_buf());
    };
    let git_dir = dir.join(target.trim());
    // A gitdir with a `commondir` is a linked worktree's; one without is the
    // common Git folder itself (a `--separate-git-dir` checkout, or a
    // submodule), so both forms resolve to the same key.
    let common_dir = match std::fs::read_to_string(git_dir.join("commondir")) {
        Ok(common) => git_dir.join(common.trim()).canonicalize()?,
        Err(_) => match git_dir.canonicalize() {
            Ok(common) => common,
            Err(_) => return Ok(dir.to_path_buf()),
        },
    };
    if common_dir.file_name().is_some_and(|name| name == ".git")
        && let Some(root) = common_dir.parent()
    {
        return Ok(root.to_path_buf());
    }
    // A bare repository, a separate Git folder, or a submodule's folder has
    // no `.git`-named parent; the shared Git folder identifies the repository.
    Ok(common_dir)
}
