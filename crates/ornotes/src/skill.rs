//! The OR Notes skill for Claude Code: embedded in the binary and installed
//! into Claude Code's global skill folder with a marker naming the CLI version
//! that wrote it and a hash of the skill's content.

use ornotes_core::store::DATA_DIR_ENV;
use ornotes_core::{Error, ErrorCode, Result, detect, semver};
use std::path::{Path, PathBuf};

/// The environment variable that replaces Claude Code's folder.
pub const CONFIG_DIR_ENV: &str = "CLAUDE_CONFIG_DIR";

/// The skill, as the repository holds it at `skills/ornotes/SKILL.md`.
pub const SKILL: &str = include_str!("../../../skills/ornotes/SKILL.md");

/// The CLI's version, which the installed copy's marker records.
pub const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

/// A hash of the embedded skill, which the installed copy's marker records so
/// a CLI whose skill text differs refreshes the copy even at the same version.
pub const CONTENT_HASH: &str = content_hash();

const MARKER_PREFIX: &str = "<!-- ornotes-skill-version: ";
const MARKER_SUFFIX: &str = " -->";
const CONTENT_LABEL: &str = " content: ";

/// The 64-bit FNV-1a hash of [`SKILL`] as 16 lowercase hex digits. It is
/// stable across builds and Rust versions, unlike the standard hasher, and
/// only has to tell two skill texts apart.
const fn content_hash() -> &'static str {
    const HASH: [u8; 16] = {
        let bytes = SKILL.as_bytes();
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut i = 0;
        while i < bytes.len() {
            hash ^= bytes[i] as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            i += 1;
        }
        let digits = b"0123456789abcdef";
        let mut hex = [0u8; 16];
        let mut j = 0;
        while j < 16 {
            hex[j] = digits[((hash >> (60 - 4 * j)) & 0xf) as usize];
            j += 1;
        }
        hex
    };
    match std::str::from_utf8(&HASH) {
        Ok(text) => text,
        Err(_) => panic!("hex digits are always UTF-8"),
    }
}

/// Where the skill is installed: `<claude-config>/skills/ornotes/SKILL.md`,
/// where `<claude-config>` is `CLAUDE_CONFIG_DIR` when set and non-empty, and
/// `$HOME/.claude` otherwise.
pub fn path() -> Result<PathBuf> {
    let config = match std::env::var_os(CONFIG_DIR_ENV).filter(|dir| !dir.is_empty()) {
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

/// The installed copy's text: the skill followed by the marker line, which
/// names the CLI version and the skill's content hash.
pub fn contents() -> String {
    format!(
        "{}\n{MARKER_PREFIX}{CLI_VERSION}{CONTENT_LABEL}{CONTENT_HASH}{MARKER_SUFFIX}\n",
        SKILL.trim_end()
    )
}

/// What a copy's marker records.
#[derive(Debug, PartialEq, Eq)]
pub struct Marker<'a> {
    pub version: &'a str,
    /// The content hash, or `None` in a marker written before the CLI
    /// recorded one.
    pub content: Option<&'a str>,
}

impl Marker<'_> {
    /// Whether the copy is the one this CLI would write: the same version and
    /// the same skill content.
    pub fn is_current(&self) -> bool {
        self.version == CLI_VERSION && self.content == Some(CONTENT_HASH)
    }
}

/// A copy's marker, or `None` when it has no marker.
pub fn marker(text: &str) -> Option<Marker<'_>> {
    text.lines().rev().find_map(|line| {
        let inner = line
            .trim()
            .strip_prefix(MARKER_PREFIX)?
            .strip_suffix(MARKER_SUFFIX)?;
        Some(match inner.split_once(CONTENT_LABEL) {
            Some((version, content)) => Marker {
                version: version.trim(),
                content: Some(content.trim()),
            },
            None => Marker {
                version: inner.trim(),
                content: None,
            },
        })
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

/// What one copy of the skill is, compared with this CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Copy {
    /// No file is there.
    Missing,
    /// Its marker names this CLI's version and content hash.
    Current,
    /// Its marker names a newer version than this CLI's, which the CLI never
    /// overwrites.
    Newer(String),
    /// Anything else: an older version, other content at this version, or no
    /// marker.
    Outdated,
    /// It couldn't be read, for this reason.
    Unreadable(String),
}

impl Copy {
    /// Reads the copy at `path`.
    pub fn read(path: &Path) -> Copy {
        let text = match std::fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Copy::Missing,
            Err(error) => return Copy::Unreadable(error.to_string()),
        };
        match marker(&text) {
            Some(found) if found.is_current() => Copy::Current,
            Some(found) if semver::is_newer(found.version, CLI_VERSION) => {
                Copy::Newer(found.version.to_owned())
            }
            _ => Copy::Outdated,
        }
    }
}

/// What the automatic refresh of Claude Code's global copy did.
#[derive(Debug)]
pub enum Refresh {
    /// Nothing: there's no copy, or it is current or newer.
    Nothing,
    /// It rewrote the out-of-date copy at this path.
    Refreshed(PathBuf),
    /// It couldn't read or rewrite the copy at `path`, for `cause`.
    Failed { path: PathBuf, cause: String },
}

impl Refresh {
    /// The notice a command prints about the refresh, if any. A failed
    /// refresh prints none: it refuses every write instead
    /// (`SKILL_REFRESH_FAILED`). When this CLI's version and content hash
    /// are already `acknowledged`, the refresh only restored a copy the agent
    /// has read, so the notice says it needs no acknowledgement.
    pub fn notice(&self, acknowledged: bool) -> Option<String> {
        match self {
            Refresh::Nothing | Refresh::Failed { .. } => None,
            Refresh::Refreshed(path) if acknowledged => Some(format!(
                "Restored the OR Notes skill at {} to {CLI_VERSION} (content {CONTENT_HASH}), which is already acknowledged, so it needs no acknowledgement.",
                path.display()
            )),
            Refresh::Refreshed(path) => Some(format!(
                "Refreshed the OR Notes skill at {} to {CLI_VERSION} (content {CONTENT_HASH}). Reread it, then run `ornotes skills ack` before your next write.",
                path.display()
            )),
        }
    }
}

/// Rewrites Claude Code's global copy when it is out of date: an older
/// version, other content at this version, or no marker. It never creates a
/// copy that isn't installed and never overwrites a newer one. Only the
/// installed CLI, or a build run against temporary folders, gets this far
/// ([`ensure_installed_cli`]), so a build run from a checkout can't flip the
/// real skill back and forth with the installed CLI (issue #15).
pub fn refresh() -> Refresh {
    let Ok(path) = path() else {
        return Refresh::Nothing;
    };
    match Copy::read(&path) {
        Copy::Missing | Copy::Current | Copy::Newer(_) => Refresh::Nothing,
        Copy::Unreadable(cause) => Refresh::Failed { path, cause },
        Copy::Outdated => match write(&path) {
            Ok(()) => Refresh::Refreshed(path),
            Err(error) => Refresh::Failed {
                path,
                cause: error.message,
            },
        },
    }
}

/// Refuses a write while the skill isn't in order (FR-006), after
/// [`refresh`] ran: `SKILL_MISSING` when there's no global copy and no current
/// per-project copy, `SKILL_REFRESH_FAILED` when the refresh failed,
/// `SKILL_NEWER_THAN_CLI` when a copy is newer than the CLI, and
/// `SKILL_PROJECT_COPY_OUTDATED` when a per-project copy isn't current.
/// Returns the current copy an agent reads: the global one, or else a
/// per-project one. It reads only files, never the network.
pub fn check(refresh: &Refresh, cwd: &Path) -> Result<PathBuf> {
    let global_path = path()?;
    let global = Copy::read(&global_path);
    let projects: Vec<(PathBuf, Copy)> = project_paths(cwd)
        .into_iter()
        .map(|path| {
            let copy = Copy::read(&path);
            (path, copy)
        })
        .filter(|(_, copy)| *copy != Copy::Missing)
        .collect();
    let current_project = projects
        .iter()
        .find(|(_, copy)| *copy == Copy::Current)
        .map(|(path, _)| path.clone());
    if global == Copy::Missing && current_project.is_none() {
        return Err(Error::new(
            ErrorCode::SkillMissing,
            format!(
                "the OR Notes skill isn't installed at {} and no current per-project copy exists: run `ornotes skills install`, read the skill, then run `ornotes skills ack`",
                global_path.display()
            ),
        ));
    }
    if let Refresh::Failed { path, cause } = refresh {
        return Err(Error::new(
            ErrorCode::SkillRefreshFailed,
            format!(
                "couldn't refresh the OR Notes skill at {} to {CLI_VERSION}: {cause}; fix that, then retry",
                path.display()
            ),
        ));
    }
    let newer = std::iter::once((&global_path, &global))
        .chain(projects.iter().map(|(path, copy)| (path, copy)))
        .find_map(|(path, copy)| match copy {
            Copy::Newer(version) => Some((path, version)),
            _ => None,
        });
    if let Some((path, version)) = newer {
        return Err(Error::new(
            ErrorCode::SkillNewerThanCli,
            format!(
                "the OR Notes skill at {} is version {version}, newer than this CLI's {CLI_VERSION}, and OR Notes never downgrades it: install the newer CLI with `task install`, or remove that copy",
                path.display()
            ),
        ));
    }
    let outdated: Vec<String> = projects
        .iter()
        .filter(|(_, copy)| *copy != Copy::Current)
        .map(|(path, _)| path.display().to_string())
        .collect();
    if !outdated.is_empty() {
        return Err(Error::new(
            ErrorCode::SkillProjectCopyOutdated,
            format!(
                "the per-project copy of the OR Notes skill at {} isn't this CLI's {CLI_VERSION} (content {CONTENT_HASH}): replace it with a copy of {}, or remove it, then retry",
                outdated.join(" and "),
                global_path.display()
            ),
        )
        .with_details(serde_json::json!({ "paths": outdated })));
    }
    Ok(if global == Copy::Current {
        global_path
    } else {
        current_project.unwrap_or(global_path)
    })
}

/// Where per-project copies may be: `<root>/.claude/skills/ornotes/SKILL.md`
/// in the root of the worktree around `cwd` and in the main worktree's root.
fn project_paths(cwd: &Path) -> Vec<PathBuf> {
    let worktree = cwd.canonicalize().ok().and_then(|start| {
        start
            .ancestors()
            .find(|dir| dir.join(".git").exists())
            .map(Path::to_path_buf)
    });
    let main = detect::main_worktree_root(cwd).ok().flatten();
    let mut roots: Vec<PathBuf> = Vec::new();
    for root in worktree.into_iter().chain(main) {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
        .into_iter()
        .map(|root| {
            root.join(".claude")
                .join("skills")
                .join("ornotes")
                .join("SKILL.md")
        })
        .collect()
}

/// Refuses to run a build that isn't the installed CLI with
/// `NOT_INSTALLED_CLI`, unless both `ORNOTES_DATA_DIR` and
/// `CLAUDE_CONFIG_DIR` are set and non-empty, so such a build only ever
/// touches the folders they name (FR-005).
pub fn ensure_installed_cli() -> Result<()> {
    let on_path = ornotes_on_path();
    if is_running(on_path.as_deref()) || is_isolated() {
        return Ok(());
    }
    let running = std::env::current_exe()
        .map(|exe| exe.display().to_string())
        .unwrap_or_else(|_| "this ornotes".to_owned());
    let found = match &on_path {
        Some(found) => format!("the `ornotes` on PATH is {}", found.display()),
        None => "no `ornotes` is on PATH".to_owned(),
    };
    Err(Error::new(
        ErrorCode::NotInstalledCli,
        format!(
            "{running} isn't the installed CLI ({found}): run the installed `ornotes`, install this build with `task install`, or set both {DATA_DIR_ENV} and {CONFIG_DIR_ENV} to temporary folders to run it against them"
        ),
    ))
}

/// Whether both folders a build other than the installed CLI needs are set:
/// `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR`, each non-empty.
fn is_isolated() -> bool {
    [DATA_DIR_ENV, CONFIG_DIR_ENV]
        .into_iter()
        .all(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// Whether the running binary is the installed CLI, `on_path`, compared by
/// canonical path so a symbolic link to it counts. A shim on PATH, such as
/// asdf's, is a script and not the binary, so the installed binary run by its
/// own path doesn't count; run through the shim, asdf puts it first on PATH.
fn is_running(on_path: Option<&Path>) -> bool {
    let running = std::env::current_exe().and_then(std::fs::canonicalize);
    match (running, on_path.map(std::fs::canonicalize)) {
        (Ok(running), Some(Ok(installed))) => running == installed,
        _ => false,
    }
}

/// The first executable `ornotes` on PATH, as PATH names it, if any.
fn ornotes_on_path() -> Option<PathBuf> {
    let name = format!("ornotes{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|folder| folder.join(&name))
        .find(|candidate| is_executable(candidate))
}

/// Whether a path is a file a shell would run, following symbolic links.
fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

/// What `skills status` reports about the installed copy.
pub struct Status {
    pub path: PathBuf,
    pub installed: bool,
    pub installed_version: Option<String>,
    pub installed_content: Option<String>,
    /// What the installed copy is, compared with this CLI.
    pub copy: Copy,
}

/// Reads the installed copy, if there is one.
pub fn status() -> Result<Status> {
    let path = path()?;
    let copy = Copy::read(&path);
    match std::fs::read(&path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            let found = marker(&text);
            Ok(Status {
                installed_version: found.as_ref().map(|m| m.version.to_owned()),
                installed_content: found.as_ref().and_then(|m| m.content.map(str::to_owned)),
                installed: true,
                path,
                copy,
            })
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Status {
            path,
            installed: false,
            installed_version: None,
            installed_content: None,
            copy,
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

        #[test]
        fn then_its_start_steps_run_init_before_session_list() {
            let steps = section(SKILL, "## Start of every agent conversation");
            let init = steps
                .find("ornotes init")
                .expect("the steps name `ornotes init`");
            let list = steps
                .find("ornotes session list")
                .expect("the steps name `ornotes session list`");
            assert!(
                init < list,
                "`ornotes init` comes after `ornotes session list`"
            );
        }

        #[test]
        fn then_its_install_steps_name_task_install_into_local_bin() {
            let steps = section(SKILL, "## The skill itself");
            assert!(steps.contains("`task install`") && steps.contains("`~/.local/bin`"));
        }
    }

    mod given_a_marker_with_a_content_hash {
        use super::super::{Marker, marker};

        #[test]
        fn when_it_is_read_then_it_gives_the_version_and_the_hash() {
            let text = "body\n<!-- ornotes-skill-version: 1.2.3 content: abc123 -->\n";

            assert_eq!(
                marker(text),
                Some(Marker {
                    version: "1.2.3",
                    content: Some("abc123"),
                })
            );
        }
    }

    mod given_a_marker_without_a_content_hash {
        use super::super::{CLI_VERSION, marker};

        fn text() -> String {
            format!("body\n<!-- ornotes-skill-version: {CLI_VERSION} -->\n")
        }

        #[test]
        fn when_it_is_read_then_it_gives_no_hash() {
            assert_eq!(marker(&text()).and_then(|found| found.content), None);
        }

        #[test]
        fn when_it_is_checked_then_it_is_not_current_even_at_the_cli_version() {
            assert!(!marker(&text()).unwrap().is_current());
        }
    }

    /// The text of a `## ` section of the skill, up to the next one.
    fn section<'a>(skill: &'a str, heading: &str) -> &'a str {
        let start = skill.find(heading).expect("the skill has the section");
        let rest = &skill[start + heading.len()..];
        &rest[..rest.find("\n## ").unwrap_or(rest.len())]
    }
}
