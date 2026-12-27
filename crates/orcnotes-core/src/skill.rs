//! The Orc Notes skill (desktop-app spec FR-022): embedded in the binary and
//! installed into a harness's skill folder ([`folders`]) with a marker naming
//! the version of Orc Notes that wrote it and a hash of the skill's content.
//! A file without that marker is someone else's: it is never overwritten,
//! refreshed, or removed ([`Copy::Foreign`]). The CLI and the desktop app
//! share these rules, so both install, refresh, and remove it the same way and
//! refuse the same things (`core-invariant-guards`); the CLI's write gate stays
//! in the CLI.

use crate::error::{Error, ErrorCode, Result};
use crate::semver;
use crate::whole_file;
use folders::{SkillFolder, Variables};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub mod folders;
pub mod isolation;

/// The environment variable that replaces Claude Code's folder.
pub const CONFIG_DIR_ENV: &str = "CLAUDE_CONFIG_DIR";

/// The skill, as the repository holds it at `skills/orcnotes/SKILL.md`.
pub const SKILL: &str = include_str!("../../../skills/orcnotes/SKILL.md");

/// The version of Orc Notes that writes the skill, the CLI's and the app's,
/// which the installed copy's marker records.
pub const CLI_VERSION: &str = crate::VERSION;

/// A hash of the embedded skill, which the installed copy's marker records so
/// a CLI whose skill text differs refreshes the copy even at the same version.
pub const CONTENT_HASH: &str = content_hash();

const MARKER_PREFIX: &str = "<!-- orcnotes-skill-version: ";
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

/// Where the skill is installed for Claude Code:
/// `<claude-config>/skills/orcnotes/SKILL.md`, where `<claude-config>` is
/// `CLAUDE_CONFIG_DIR` when set and non-empty, and `.claude` in the home
/// folder otherwise ([`Variables::home_folder`]).
pub fn path() -> Result<PathBuf> {
    SkillFolder::Claude.copy_path(&Variables::current())
}

/// Where the skill is installed under the Claude Code folder `config`.
pub fn path_in(config: &Path) -> PathBuf {
    folders::copy_in(&config.join("skills"))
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

/// Writes the skill at `path`, creating its folders and replacing Orc Notes'
/// own copy. It writes a temporary file beside it and renames it into place, so
/// a reader never sees a half-written copy. It refuses to write when the
/// `skills` folder, the skill's folder, or the file is a symbolic link, which
/// may point into a repository (NFR-006).
pub fn write(path: &Path) -> Result<()> {
    let _held = WRITES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    write_held(path)
}

/// Held while the skill is written or removed, so two changes in one process,
/// such as the app's commands running at once, run one after the other.
static WRITES: Mutex<()> = Mutex::new(());

fn write_held(path: &Path) -> Result<()> {
    let folder = path
        .parent()
        .expect("the skill path always has a parent folder");
    if let Some(link) = linked_part(path) {
        return Err(Error::new(
            ErrorCode::Io,
            format!(
                "{} is {LINK}, which may point into a repository, so Orc Notes won't write through it; replace it with a real folder to let `orcnotes skills install` manage the skill",
                link.display()
            ),
        ));
    }
    ensure_ours(path)?;
    std::fs::create_dir_all(folder)?;
    whole_file::replace(path, contents().as_bytes())?;
    Ok(())
}

/// What a refusal calls a link. Windows' folder junctions count as links too.
const LINK: &str = if cfg!(windows) {
    "a symbolic link or junction"
} else {
    "a symbolic link"
};

/// Refuses to change a file at `path` that Orc Notes didn't write, which has
/// no marker, with `SKILL_FOREIGN_COPY`, and one it can't read, which could
/// be someone's too.
fn ensure_ours(path: &Path) -> Result<()> {
    match Copy::read(path) {
        Copy::Foreign => Err(foreign(path)),
        Copy::Unreadable(cause) => Err(Error::new(
            ErrorCode::Io,
            format!(
                "can't read {} to see whether Orc Notes wrote it, so it is left as it is: {cause}",
                path.display()
            ),
        )),
        Copy::Missing | Copy::Current | Copy::Newer(_) | Copy::Outdated => Ok(()),
    }
}

/// The `SKILL_FOREIGN_COPY` refusal for the file at `path`. When a link leads
/// to it, as `npx skills add` makes one to a folder other harnesses read, the
/// link is what to remove, or install would be refused over it next. Of two,
/// that's the outer one, so what it leads to stays as it is.
pub fn foreign(path: &Path) -> Error {
    if let Some(link) = links(path).last() {
        return Error::new(
            ErrorCode::SkillForeignCopy,
            format!(
                "Orc Notes didn't write the skill at {}, which has no Orc Notes marker and is reached through {LINK}, so it won't change either: with the user's say, remove that link, {}, and not what it leads to, then run `orcnotes skills install`",
                path.display(),
                link.display()
            ),
        )
        .with_details(serde_json::json!({ "path": path, "link": link }));
    }
    Error::new(
        ErrorCode::SkillForeignCopy,
        format!(
            "Orc Notes didn't write the skill at {}, which has no Orc Notes marker, so it won't change that file: with the user's say, move it out of its folder or delete it, then run `orcnotes skills install`",
            path.display()
        ),
    )
    .with_details(serde_json::json!({ "path": path }))
}

/// The first part of the skill's path below the harness's folder that is a
/// link: `skills`, `skills/orcnotes`, or `SKILL.md`. Any of them may point
/// into a repository, such as a dotfiles checkout (NFR-006). The harness's
/// folder itself is the harness's to place.
fn linked_part(path: &Path) -> Option<&Path> {
    links(path).next()
}

/// Every such part, from the file outwards.
fn links(path: &Path) -> impl Iterator<Item = &Path> {
    path.ancestors().take(3).filter(|part| is_symlink(part))
}

/// Whether a path is itself a link (not followed): a symbolic link, or on
/// Windows a junction, which the standard library counts as one.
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
    /// Orc Notes' own, of an older version or with other content at this
    /// version.
    Outdated,
    /// Someone else's file: it has no Orc Notes marker, as one installed with
    /// `npx skills add` hasn't.
    Foreign,
    /// It couldn't be read, for this reason.
    Unreadable(String),
}

impl Copy {
    /// The state's name in machine-readable output.
    pub fn state(&self) -> &'static str {
        match self {
            Copy::Missing => "missing",
            Copy::Current => "current",
            Copy::Newer(_) => "newer",
            Copy::Outdated => "outdated",
            Copy::Foreign => "foreign",
            Copy::Unreadable(_) => "unreadable",
        }
    }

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
            Some(_) => Copy::Outdated,
            None => Copy::Foreign,
        }
    }
}

/// What the automatic refresh of Claude Code's global copy did.
#[derive(Debug)]
pub enum Refresh {
    /// Nothing: there's no copy, or it is current, newer, or someone else's.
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
                "Restored the Orc Notes skill at {} to {CLI_VERSION} (content {CONTENT_HASH}), which is already acknowledged, so it needs no acknowledgement.",
                path.display()
            )),
            Refresh::Refreshed(path) => Some(format!(
                "Refreshed the Orc Notes skill at {} to {CLI_VERSION} (content {CONTENT_HASH}). Reread it, then run `orcnotes skills ack` before your next write.",
                path.display()
            )),
        }
    }
}

/// Rewrites Orc Notes' copy in Claude Code's folder when it is out of date: an
/// older version, or other content at this version. It never creates a copy
/// that isn't installed and never overwrites a newer one or someone else's
/// file. Only the installed CLI, or a build run against temporary folders, gets
/// this far, so a build run from a checkout can't flip the real skill back and
/// forth with the installed CLI (issue #15).
pub fn refresh() -> Refresh {
    let Ok(path) = path() else {
        return Refresh::Nothing;
    };
    refresh_at(path)
}

/// [`refresh`] for the copy at `path`, in any of Orc Notes' skill folders.
pub fn refresh_at(path: PathBuf) -> Refresh {
    match Copy::read(&path) {
        Copy::Missing | Copy::Current | Copy::Newer(_) | Copy::Foreign => Refresh::Nothing,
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
    status_at(&path()?)
}

/// Reads the copy at `path`, if there is one.
pub fn status_at(path: &Path) -> Result<Status> {
    let path = path.to_path_buf();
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

/// Installs or updates the skill at `path`, refusing to replace a copy newer
/// than this version with `SKILL_NEWER_THAN_CLI`, because Orc Notes never
/// downgrades it (FR-006), and to replace someone else's file with
/// `SKILL_FOREIGN_COPY`.
pub fn install(path: &Path) -> Result<()> {
    let _held = WRITES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Copy::Newer(version) = Copy::read(path) {
        return Err(Error::new(
            ErrorCode::SkillNewerThanCli,
            format!(
                "the Orc Notes skill at {} is version {version}, newer than this CLI's {CLI_VERSION}, and Orc Notes never downgrades it: to get the newer CLI, {}; or remove that copy",
                path.display(),
                crate::updates::newest_release_advice(crate::updates::DELIVERY)
            ),
        ));
    }
    write_held(path)
}

/// Removes the skill at `path`, and its folder once that's empty. It refuses
/// when the `skills` folder, the skill's folder, or the file is a symbolic
/// link, which may point into a repository, with `SKILL_FOREIGN_COPY` when the
/// file is someone else's, and with `NO_CHANGE` when no copy is there.
pub fn remove(path: &Path) -> Result<()> {
    let _held = WRITES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let folder = path
        .parent()
        .expect("the skill path always has a parent folder");
    if let Some(link) = linked_part(path) {
        return Err(Error::new(
            ErrorCode::Io,
            format!(
                "{} is {LINK}, which may point into a repository, so Orc Notes won't remove through it; remove it yourself if you mean to",
                link.display()
            ),
        ));
    }
    ensure_ours(path)?;
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::new(
                ErrorCode::NoChange,
                format!(
                    "the Orc Notes skill isn't installed at {}, so there's nothing to remove",
                    path.display()
                ),
            ));
        }
        Err(error) => return Err(error.into()),
    }
    // The folder goes too once nothing else is in it.
    let _ = std::fs::remove_dir(folder);
    Ok(())
}
