//! Finds the workspace a command runs in: the main worktree of the Git
//! repository around the current folder, read from the filesystem with no
//! `git` binary, or, outside any repository, a workspace named with
//! `--workspace` (FR-015).

use crate::error::{Error, ErrorCode, Result};
use std::path::{Path, PathBuf};

/// Where a command's workspace comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Locator {
    /// The workspace of the repository whose main worktree is at this
    /// canonical path.
    Repository(PathBuf),
    /// The workspace with this name, chosen with `--workspace` outside any
    /// repository.
    Named(String),
    /// The workspace of the repository at `root`, which `--workspace` also
    /// named: valid only when the name is the repository's own workspace's.
    RepositoryNamed { root: PathBuf, name: String },
}

/// Works out the workspace locator for a command run in `cwd`. Inside a
/// repository the workspace is the repository's, and a `--workspace` name
/// must match it; outside any repository `--workspace` names it.
pub fn locate(cwd: &Path, workspace: Option<&str>) -> Result<Locator> {
    match (main_worktree_root(cwd)?, workspace) {
        (Some(root), Some(name)) => Ok(Locator::RepositoryNamed {
            root,
            name: name.to_owned(),
        }),
        (Some(root), None) => Ok(Locator::Repository(root)),
        (None, Some(name)) => Ok(Locator::Named(name.to_owned())),
        (None, None) => Err(Error::new(
            ErrorCode::NotInWorkspace,
            "this folder isn't inside a Git repository; pass --workspace <name> to name a workspace, \
             or run `orcnotes init --workspace <name>` to create one",
        )),
    }
}

/// The canonical root of the main worktree of the repository that contains
/// `start`, or `None` outside any repository. Every linked worktree of one
/// repository resolves to the same root. A `.git` that exists but is a
/// symlink that doesn't resolve, or is neither a folder nor a file, is
/// refused with `GIT_LAYOUT_INVALID`, never skipped for an outer folder.
pub fn main_worktree_root(start: &Path) -> Result<Option<PathBuf>> {
    // The root is made plain, not `start`: a deep folder's path can be too
    // long to be written plainly when the root's isn't.
    Ok(canonical_root(start)?.map(plain))
}

/// The canonical `path`, as [`plain`] writes it.
pub fn canonical(path: &Path) -> std::io::Result<PathBuf> {
    path.canonicalize().map(plain)
}

/// A canonical path as people and other programs write it. Windows'
/// `canonicalize` gives `\\?\C:\repo`, which is stored and shown as
/// `C:\repo`; a path only the `\\?\` form can name keeps it. Every other
/// platform's path is left as it is.
pub fn plain(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    let path = dunce::simplified(&path).to_path_buf();
    path
}

fn canonical_root(start: &Path) -> Result<Option<PathBuf>> {
    let start = start.canonicalize()?;
    for dir in start.ancestors() {
        let dot_git = dir.join(".git");
        if std::fs::symlink_metadata(&dot_git).is_err() {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&dot_git) else {
            return Err(invalid_layout(
                &dot_git,
                "it is a symbolic link whose target doesn't exist",
            ));
        };
        if meta.is_dir() {
            return Ok(Some(dir.to_path_buf()));
        }
        if meta.is_file() {
            return resolve_git_file(dir, &dot_git).map(Some);
        }
        return Err(invalid_layout(
            &dot_git,
            "it is neither a folder nor a file",
        ));
    }
    Ok(None)
}

/// Resolves a `.git` file (`gitdir: <path>`): a linked worktree points at
/// `<common>/worktrees/<name>`, whose `commondir` names the shared Git folder;
/// a separate-git-dir checkout or a submodule points at the shared Git folder
/// itself. A `.git` file that doesn't resolve to a Git folder is refused with
/// `GIT_LAYOUT_INVALID`, never taken for a folder outside any repository.
fn resolve_git_file(dir: &Path, dot_git: &Path) -> Result<PathBuf> {
    let contents = std::fs::read_to_string(dot_git)?;
    let Some(target) = contents.trim().strip_prefix("gitdir:") else {
        return Err(invalid_layout(dot_git, "it has no `gitdir:` line"));
    };
    let git_dir = dir.join(target.trim());
    if !git_dir.join("HEAD").is_file() {
        return Err(invalid_layout(
            dot_git,
            &format!(
                "its gitdir {} isn't a Git folder",
                plain(git_dir.clone()).display()
            ),
        ));
    }
    // A gitdir with a `commondir` is a linked worktree's; one without is the
    // common Git folder itself (a `--separate-git-dir` checkout, or a
    // submodule), so both forms resolve to the same key.
    let common_dir = match std::fs::read_to_string(git_dir.join("commondir")) {
        Ok(common) => {
            let common_dir = git_dir.join(common.trim());
            common_dir.canonicalize().map_err(|_| {
                invalid_layout(
                    dot_git,
                    &format!(
                        "the commondir of its gitdir, {}, isn't a folder",
                        plain(common_dir.clone()).display()
                    ),
                )
            })?
        }
        Err(_) => git_dir.canonicalize()?,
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

fn invalid_layout(dot_git: &Path, why: &str) -> Error {
    let dot_git = plain(dot_git.to_path_buf());
    Error::new(
        ErrorCode::GitLayoutInvalid,
        format!(
            "the .git at {} doesn't resolve to a Git folder: {why}; repair it (`git worktree repair` fixes a moved worktree) or remove it",
            dot_git.display()
        ),
    )
    .with_details(serde_json::json!({"path": dot_git.to_string_lossy()}))
}

/// The Git remote `origin` of the repository whose main worktree is at
/// `root`, normalized so two checkouts of one repository agree: no scheme,
/// user, or `.git`, a `/` after the host, and lower case, such as
/// `github.com/hexsis-llc/orc-notes`. `None` when the repository has no
/// `origin`, or its configuration can't be read. It reads `.git/config`
/// with no `git` binary (sync-service FR-014).
pub fn git_remote(root: &Path) -> Option<String> {
    let dot_git = root.join(".git");
    let git_dir = if dot_git.is_dir() {
        dot_git
    } else {
        let contents = std::fs::read_to_string(&dot_git).ok()?;
        let target = contents.trim().strip_prefix("gitdir:")?.trim();
        root.join(target)
    };
    let config = std::fs::read_to_string(git_dir.join("config")).ok()?;
    let mut in_origin = false;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_origin = line == "[remote \"origin\"]";
            continue;
        }
        if in_origin
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "url"
        {
            return normalize_remote(value.trim());
        }
    }
    None
}

/// A remote URL in the form [`git_remote`] gives.
pub fn normalize_remote(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    let rest = match url.split_once("://") {
        Some((_, rest)) => rest.to_owned(),
        // scp-like: git@github.com:owner/name
        None => url.replacen(':', "/", 1),
    };
    let rest = rest
        .rsplit_once('@')
        .map_or(rest.as_str(), |(_, host)| host);
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let normalized = rest.trim_matches('/').to_lowercase();
    (!normalized.is_empty()).then_some(normalized)
}
