//! The Orc Notes skill (desktop-app spec FR-022): embedded in the binary and
//! installed into a harness's skill folder ([`folders`]) with a marker naming
//! the version of Orc Notes that wrote it and a hash of the skill's content.
//! A file without that marker is someone else's: it is never overwritten,
//! refreshed, or removed ([`Copy::Foreign`]). The CLI and the desktop app
//! share these rules, so both install, refresh, and remove it the same way and
//! refuse the same things (`core-invariant-guards`); the CLI's write gate stays
//! in the CLI.

use crate::error::{Error, ErrorCode, Result};
use crate::names;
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

/// One of Orc Notes' own copies of the skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub folder: SkillFolder,
    /// The copy's file.
    pub path: PathBuf,
    /// The managed harness a refusal's advice installs the skill for: the one
    /// the caller asked for, or the first the folder serves.
    harness: &'static str,
}

impl Place {
    /// The copy in `folder`, at `path`.
    pub fn new(folder: SkillFolder, path: PathBuf) -> Place {
        Place {
            folder,
            path,
            harness: folder.serves()[0],
        }
    }

    /// The copy in `folder`, where this process's variables put it.
    pub fn here(folder: SkillFolder) -> Result<Place> {
        let path = folder.copy_path(&Variables::current())?;
        Ok(Place::new(folder, path))
    }

    /// The same copy, whose advice names `harness` when the folder serves it.
    pub fn for_harness(mut self, harness: &str) -> Place {
        if let Some(served) = self.folder.serves().iter().find(|id| **id == harness) {
            self.harness = served;
        }
        self
    }

    /// The command that installs this copy.
    pub fn install_command(&self) -> String {
        format!("{} skills install --harness {}", names::CLI, self.harness)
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

/// Held while the skill is written or removed, so two changes in one process,
/// such as the app's commands running at once, run one after the other.
static WRITES: Mutex<()> = Mutex::new(());

/// Refuses to write the copy at `place` when a link may lead the write into a
/// repository (NFR-006), or when the file there isn't Orc Notes'. The advice
/// names the outermost link, so removing it is enough.
fn ensure_writable(place: &Place) -> Result<()> {
    if let Some(link) = outer_link(&place.path) {
        return Err(Error::new(
            ErrorCode::Io,
            format!(
                "{} is {LINK}, which may point into a repository, so Orc Notes won't write through it: with the user's say, remove that link, and not what it leads to, then run `{}`",
                link.display(),
                place.install_command()
            ),
        ));
    }
    ensure_ours(place)
}

/// Writes the skill at `path`, creating its folders and replacing Orc Notes'
/// own copy. It writes a temporary file beside it and renames it into place, so
/// a reader never sees a half-written copy.
fn write(path: &Path) -> Result<()> {
    let folder = path
        .parent()
        .expect("the skill path always has a parent folder");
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

/// Refuses to change a file at `place` that Orc Notes didn't write, which has
/// no marker, with `SKILL_FOREIGN_COPY`, and one it can't read, which could
/// be someone's too.
fn ensure_ours(place: &Place) -> Result<()> {
    let path = &place.path;
    match Copy::read(path) {
        Copy::Foreign => Err(foreign(
            &[place],
            &format!(", then run `{}`", place.install_command()),
        )),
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

/// The `SKILL_FOREIGN_COPY` refusal for the files at `places`, all of them, so
/// one round of its advice clears them. `then` ends that advice: what to do
/// once they're gone, such as `, then run ...`, or nothing. When a link leads
/// to a file, as `npx skills add` makes one to a folder other harnesses read,
/// the link is what to remove, or install would be refused over it next. Of
/// two, that's the outer one, so what it leads to stays as it is.
pub fn foreign(places: &[&Place], then: &str) -> Error {
    let files: Vec<(&Path, Option<&Path>)> = places
        .iter()
        .map(|place| (place.path.as_path(), outer_link(&place.path)))
        .collect();
    let named: Vec<String> = files
        .iter()
        .map(|(path, link)| {
            let through = match link {
                Some(_) => format!(" and is reached through {LINK}"),
                None => String::new(),
            };
            format!(
                "at {}, which has no Orc Notes marker{through}",
                path.display()
            )
        })
        .collect();
    // The files come first, since a link can lead to one of them.
    let (linked, plain): (Vec<_>, Vec<_>) = files.iter().partition(|(_, link)| link.is_some());
    let moved = plain.iter().map(|(path, _)| {
        format!(
            "move the file at {} out of its folder or delete it",
            path.display()
        )
    });
    let unlinked = linked.iter().filter_map(|(_, link)| {
        link.map(|link| {
            format!(
                "remove that link, {}, and not what it leads to",
                link.display()
            )
        })
    });
    let clear: Vec<String> = moved.chain(unlinked).collect();
    let mut details = files.iter().map(|(path, link)| match link {
        Some(link) => serde_json::json!({ "path": path, "link": link }),
        None => serde_json::json!({ "path": path }),
    });
    let mut first = details.next().unwrap_or_default();
    let others: Vec<serde_json::Value> = details.collect();
    if !others.is_empty() {
        first["others"] = others.into();
    }
    Error::new(
        ErrorCode::SkillForeignCopy,
        format!(
            "Orc Notes didn't write the skill {}, so it won't change {}: with the user's say, {}{then}",
            named.join(", or the one "),
            if files.len() == 1 { "it" } else { "either" },
            clear.join(", and "),
        ),
    )
    .with_details(first)
}

/// The outermost link that leads to the skill's file at `path`, if any: the
/// one to remove rather than what it leads to.
pub fn outer_link(path: &Path) -> Option<&Path> {
    links(path).last()
}

/// The parts of the skill's path below the harness's folder that are links,
/// from the file outwards: `SKILL.md`, `skills/orcnotes`, or `skills`. Any of
/// them may point into a repository, such as a dotfiles checkout (NFR-006). The
/// harness's folder itself is the harness's to place.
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
        Copy::read_with_version(path).0
    }

    /// [`Copy::read`], with the version the copy's marker names.
    pub fn read_with_version(path: &Path) -> (Copy, Option<String>) {
        let text = match std::fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return (Copy::Missing, None);
            }
            Err(error) => return (Copy::Unreadable(error.to_string()), None),
        };
        let Some(found) = marker(&text) else {
            return (Copy::Foreign, None);
        };
        let version = found.version.to_owned();
        let copy = if found.is_current() {
            Copy::Current
        } else if semver::is_newer(&version, CLI_VERSION) {
            Copy::Newer(version.clone())
        } else {
            Copy::Outdated
        };
        (copy, Some(version))
    }
}

/// A copy in a folder that Orc Notes only reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherCopy {
    pub path: PathBuf,
    /// The managed harnesses that load it.
    pub readers: &'static [&'static str],
    /// Whether it is in a repository rather than the home folder.
    pub project: bool,
    pub copy: Copy,
    /// The version its marker names.
    pub version: Option<String>,
}

/// Every copy of the skill in the other folders managed harnesses read: the
/// user-level ones, then the per-project ones in the repository roots `roots`
/// (harness-agent-skills FR-003, FR-004). A folder that is also a skill folder,
/// as in a repository that is the home folder, is left out here.
pub fn other_copies(variables: &Variables, roots: &[PathBuf]) -> Vec<OtherCopy> {
    let others = folders::other_folders(variables);
    let own = SkillFolder::ALL
        .into_iter()
        .filter_map(|folder| folder.path(variables).ok());
    let known: Vec<PathBuf> = own
        .chain(others.iter().map(|folder| folder.path.clone()))
        .map(|folder| resolved(&folder))
        .collect();
    let in_projects = roots
        .iter()
        .flat_map(|root| {
            folders::PROJECT_FOLDERS
                .iter()
                .map(|(folder, readers)| (folders::joined(root, folder), *readers, true))
        })
        .filter(|(folder, ..)| !known.contains(&resolved(folder)));
    others
        .iter()
        .map(|folder| (folder.path.clone(), folder.readers, false))
        .chain(in_projects)
        .filter_map(|(folder, readers, project)| {
            let path = folders::copy_in(&folder);
            let (copy, version) = Copy::read_with_version(&path);
            (copy != Copy::Missing).then_some(OtherCopy {
                path,
                readers,
                project,
                copy,
                version,
            })
        })
        .collect()
}

/// The folder a path leads to once its links are followed, or the path as it
/// is when nothing is there.
fn resolved(folder: &Path) -> PathBuf {
    std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_owned())
}

/// What the automatic refresh of one copy did.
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

/// The notices for `refreshes`, one per copy rewritten ([`Refresh::notice`]).
/// Both copies hold the same text, so a later one says that reading and
/// acknowledging it once is enough (harness-agent-skills FR-020).
pub fn notices(refreshes: &[Refresh], acknowledged: bool) -> Vec<String> {
    let mut notices: Vec<String> = Vec::new();
    for refresh in refreshes {
        match refresh {
            Refresh::Refreshed(path) if !acknowledged && !notices.is_empty() => {
                notices.push(format!(
                    "Refreshed the Orc Notes skill at {} to {CLI_VERSION} (content {CONTENT_HASH}). It's the same text, so one reading and one `orcnotes skills ack` cover both.",
                    path.display()
                ));
            }
            _ => notices.extend(refresh.notice(acknowledged)),
        }
    }
    notices
}

/// Rewrites Orc Notes' copy in each skill folder when it is out of date: an
/// older version, or other content at this version. It never creates a copy
/// that isn't installed and never overwrites a newer one or someone else's
/// file. Only the installed CLI, or a build run against temporary folders, gets
/// this far, so a build run from a checkout can't flip the real skill back and
/// forth with the installed CLI (issue #15).
pub fn refresh() -> Vec<Refresh> {
    SkillFolder::ALL
        .into_iter()
        .filter_map(|folder| Place::here(folder).ok())
        .map(|place| refresh_at(&place))
        .collect()
}

/// [`refresh`] for one copy.
pub fn refresh_at(place: &Place) -> Refresh {
    let path = place.path.clone();
    match Copy::read(&path) {
        Copy::Missing | Copy::Current | Copy::Newer(_) | Copy::Foreign => Refresh::Nothing,
        Copy::Unreadable(cause) => Refresh::Failed { path, cause },
        Copy::Outdated => match install(place) {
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

/// Installs or updates the skill at `place`, refusing to replace a copy newer
/// than this version with `SKILL_NEWER_THAN_CLI`, because Orc Notes never
/// downgrades it (FR-006), and to replace someone else's file with
/// `SKILL_FOREIGN_COPY`.
pub fn install(place: &Place) -> Result<()> {
    let _held = held();
    ensure_installable(place)?;
    write(&place.path)
}

/// Installs the skill in every one of `places` whose copy isn't current, and
/// says of each whether it was written. It writes none when one refuses, as
/// [`install`] would, and refuses with `NO_CHANGE` when all are current
/// (harness-agent-skills FR-011).
pub fn install_all(places: &[Place]) -> Result<Vec<bool>> {
    let _held = held();
    for place in places {
        ensure_installable(place).map_err(Error::as_unchanged)?;
    }
    let stale: Vec<bool> = places
        .iter()
        .map(|place| Copy::read(&place.path) != Copy::Current)
        .collect();
    if !stale.contains(&true) {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "the Orc Notes skill at {} is already {CLI_VERSION} (content {CONTENT_HASH}), so there's nothing to install",
                paths_of(places)
            ),
        )
        .as_unchanged());
    }
    let mut written = Vec::new();
    for (place, stale) in places.iter().zip(&stale) {
        if *stale {
            write(&place.path)
                .map_err(|error| partly("install", "installed", &place.path, &written, error))?;
            written.push(place.path.as_path());
        }
    }
    Ok(stale)
}

/// Why the copy at `path` couldn't be installed or removed, as `verb` says,
/// and the copies this command had already `done`, which stay as they are, so
/// that a retry has only the rest to do.
fn partly(verb: &str, done: &str, path: &Path, already: &[&Path], error: Error) -> Error {
    let already: String = already
        .iter()
        .map(|path| format!(", and the copy was already {done} at {}", path.display()))
        .collect();
    Error::new(
        error.code,
        format!(
            "couldn't {verb} the Orc Notes skill at {}: {}{already}; fix that, then retry",
            path.display(),
            error.message
        ),
    )
}

fn held() -> std::sync::MutexGuard<'static, ()> {
    WRITES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn ensure_installable(place: &Place) -> Result<()> {
    if let Copy::Newer(version) = Copy::read(&place.path) {
        return Err(newer(&place.path, &version));
    }
    ensure_writable(place)
}

/// The `SKILL_NEWER_THAN_CLI` refusal for the copy at `path`.
pub fn newer(path: &Path, version: &str) -> Error {
    Error::new(
        ErrorCode::SkillNewerThanCli,
        format!(
            "the Orc Notes skill at {} is version {version}, newer than this CLI's {CLI_VERSION}, and Orc Notes never downgrades it: to get the newer CLI, {}; or remove that copy",
            path.display(),
            crate::updates::newest_release_advice(crate::updates::DELIVERY)
        ),
    )
}

fn paths_of(places: &[Place]) -> String {
    let paths: Vec<String> = places
        .iter()
        .map(|place| place.path.display().to_string())
        .collect();
    paths.join(" and ")
}

/// Removes the skill at `place`, and its folder once that's empty. It refuses
/// when the `skills` folder, the skill's folder, or the file is a symbolic
/// link, which may point into a repository, with `SKILL_FOREIGN_COPY` when the
/// file is someone else's, and with `NO_CHANGE` when no copy is there.
pub fn remove(place: &Place) -> Result<()> {
    remove_all(std::slice::from_ref(place)).map(|_| ())
}

/// [`remove`] for every one of `places`, saying of each whether it held a
/// copy. It removes none when one refuses, and refuses with `NO_CHANGE` when
/// none holds one.
pub fn remove_all(places: &[Place]) -> Result<Vec<bool>> {
    let _held = held();
    for place in places {
        ensure_removable(place).map_err(Error::as_unchanged)?;
    }
    let mut gone = Vec::new();
    let removed = places
        .iter()
        .map(|place| match std::fs::remove_file(&place.path) {
            Ok(()) => {
                // The folder goes too once nothing else is in it.
                if let Some(folder) = place.path.parent() {
                    let _ = std::fs::remove_dir(folder);
                }
                gone.push(place.path.as_path());
                Ok(true)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(partly(
                "remove",
                "removed",
                &place.path,
                &gone,
                error.into(),
            )),
        })
        .collect::<Result<Vec<bool>>>()?;
    if removed.contains(&true) {
        return Ok(removed);
    }
    Err(Error::new(
        ErrorCode::NoChange,
        format!(
            "the Orc Notes skill isn't installed at {}, so there's nothing to remove",
            paths_of(places)
        ),
    )
    .as_unchanged())
}

/// Refuses to remove the copy at `place` through a symbolic link, and
/// someone else's file.
fn ensure_removable(place: &Place) -> Result<()> {
    if let Some(link) = links(&place.path).next() {
        return Err(Error::new(
            ErrorCode::Io,
            format!(
                "{} is {LINK}, which may point into a repository, so Orc Notes won't remove through it; remove it yourself if you mean to",
                link.display()
            ),
        ));
    }
    ensure_ours(place)
}
