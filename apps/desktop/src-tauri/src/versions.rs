//! The versions the Settings screen shows (FR-021, FR-036): the app's, the
//! CLI's found through the login shell, or on Windows on PATH or beside the
//! app, and whether it matches, the skill's in each skill folder with its
//! content hash and acknowledgement, the copies in other folders the coding
//! agents read that aren't the app's, and the About details.

use crate::state::AppState;
use orcnotes_core::skill::folders::SkillFolder;
use orcnotes_core::skill::{self, Copy, Place, other_copies};
use orcnotes_core::{skill_ack, updates, workspace};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long finding the CLI may take before the app gives up on it.
const CLI_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppVersion {
    pub version: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CliVersion {
    pub found: bool,
    pub version: Option<String>,
    pub path: Option<String>,
    /// Whether it's the version the app bundles.
    pub matches: bool,
    /// Whether PATH finds it, so agents can run it. False for one found only
    /// beside the app on Windows, when the folder the installer adds to PATH
    /// isn't there (ADR 0032).
    pub on_path: bool,
}

impl CliVersion {
    /// No CLI found.
    pub fn not_found() -> CliVersion {
        CliVersion {
            found: false,
            version: None,
            path: None,
            matches: false,
            on_path: false,
        }
    }

    /// The CLI at `path`, which PATH finds or not, with the version it says
    /// it is.
    fn at(path: String, on_path: bool) -> CliVersion {
        let version = output_of(&path, &["--version"])
            .and_then(|text| text.split_whitespace().last().map(str::to_owned));
        CliVersion {
            found: true,
            matches: version.as_deref() == Some(orcnotes_core::VERSION),
            version,
            path: Some(path),
            on_path,
        }
    }
}

/// Orc Notes' copy in one skill folder.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillStatus {
    /// The skill folder's ID, which the skill commands take.
    pub folder: &'static str,
    /// The harnesses the copy serves, by ID.
    pub harnesses: &'static [&'static str],
    pub path: String,
    pub installed: bool,
    pub version: Option<String>,
    /// The installed copy's content hash, when its marker records one.
    pub content: Option<String>,
    /// The copy compared with the app's: `missing`, `current`, `newer`,
    /// `outdated`, `foreign`, or `unreadable`.
    pub copy: &'static str,
}

/// The skill the app bundles.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillBundle {
    pub version: &'static str,
    pub content: &'static str,
    /// Whether an agent has acknowledged this version and content, or `None`
    /// when the database can't be read.
    pub acknowledged: Option<bool>,
}

/// A copy of the skill that isn't the app's, in a folder Orc Notes only reads.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OtherCopy {
    pub path: String,
    /// The harnesses that load it, by ID.
    pub readers: &'static [&'static str],
    /// The workspace whose repository holds it, or `None` for one in the
    /// person's own folders.
    pub workspace: Option<String>,
    pub copy: &'static str,
    /// The version its marker names.
    pub version: Option<String>,
}

/// What the Settings screen's About section shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct About {
    pub license: &'static str,
    pub repository: &'static str,
    pub data_dir: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Versions {
    pub app: AppVersion,
    pub cli: CliVersion,
    pub skills: Vec<SkillStatus>,
    pub skill: SkillBundle,
    pub other_copies: Vec<OtherCopy>,
    pub about: About,
    /// Whether the CLI or an installed skill is at another version.
    pub mismatch: bool,
}

/// The status of the copy at `place`. One that can't be read counts as
/// installed, since something is there.
pub fn skill_status(place: &Place) -> SkillStatus {
    let copy = Copy::read(&place.path);
    let status = skill::status_at(&place.path).ok();
    SkillStatus {
        folder: place.folder.id(),
        harnesses: place.folder.serves(),
        path: place.path.display().to_string(),
        installed: copy != Copy::Missing,
        version: status
            .as_ref()
            .and_then(|found| found.installed_version.clone()),
        content: status.and_then(|found| found.installed_content),
        copy: copy.state(),
    }
}

/// Runs `program` with `args` and returns its trimmed standard output, or
/// `None` when it fails or takes longer than [`CLI_TIMEOUT`].
fn output_of(program: &str, args: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        // The app has no console, so Windows would open a window for a
        // console program's own.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait().ok()? {
            Some(status) if status.success() => break,
            Some(_) => return None,
            None if started.elapsed() > CLI_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    let mut text = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut text).ok()?;
    Some(text.trim().to_owned()).filter(|text| !text.is_empty())
}

/// The CLI agents run on this machine, and its version.
pub fn cli_here() -> CliVersion {
    if cfg!(windows) {
        cli_without_a_shell()
    } else {
        cli_on_login_shell()
    }
}

/// The CLI on PATH as Windows holds it now, which a terminal opened next
/// gets, or beside the app, and its version. The app's own PATH, from when it
/// started, stands in only when Windows' can't be read. No shell runs.
fn cli_without_a_shell() -> CliVersion {
    let path = crate::user_path::now()
        .map(Into::into)
        .or_else(|| std::env::var_os("PATH"))
        .unwrap_or_default();
    let app = std::env::current_exe().ok();
    match find_cli(
        std::env::split_paths(&path),
        app.as_deref().and_then(Path::parent),
        &format!(
            "{}{}",
            orcnotes_core::names::CLI,
            std::env::consts::EXE_SUFFIX
        ),
    ) {
        Some((found, on_path)) => CliVersion::at(found.display().to_string(), on_path),
        None => CliVersion::not_found(),
    }
}

/// The first file called `name` in PATH's `folders`, or else the one in
/// `beside`, the app's folder, and whether PATH finds it.
pub fn find_cli(
    folders: impl IntoIterator<Item = PathBuf>,
    beside: Option<&Path>,
    name: &str,
) -> Option<(PathBuf, bool)> {
    folders
        .into_iter()
        .filter(|folder| folder.is_absolute())
        .map(|folder| (folder.join(name), true))
        .chain(beside.map(|folder| (folder.join(name), false)))
        .find(|(file, _)| file.is_file())
}

/// The CLI on the login shell's `PATH`, which a GUI app doesn't inherit,
/// and its version.
pub fn cli_on_login_shell() -> CliVersion {
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|shell| !shell.is_empty())
        .unwrap_or_else(|| "/bin/zsh".to_owned());
    let path = output_of(&shell, &["-l", "-c", "command -v orcnotes"])
        .and_then(|found| found.lines().last().map(str::to_owned))
        .filter(|found| PathBuf::from(found).is_absolute());
    path.map_or_else(CliVersion::not_found, |found| CliVersion::at(found, true))
}

/// The copies of the skill that aren't the app's in the other folders the
/// coding agents read, the person's own and those in each workspace's main
/// worktree, as the CLI looks for them (harness-agent-skills FR-031). A linked
/// worktree's aren't listed, since a workspace records only its main one, and
/// neither is a missing copy.
pub fn copies_elsewhere(state: &AppState) -> Vec<OtherCopy> {
    let workspaces: Vec<(PathBuf, String)> = state
        .read(workspace::list)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|found| Some((PathBuf::from(found.repo_root?), found.name)))
        .collect();
    let roots: Vec<PathBuf> = workspaces.iter().map(|(root, _)| root.clone()).collect();
    other_copies(&state.host().variables(), &roots)
        .into_iter()
        .filter(|found| found.copy != Copy::Current)
        .map(|found| OtherCopy {
            // The innermost of the repositories the path is in.
            workspace: workspaces
                .iter()
                .filter(|(root, _)| found.project && found.path.starts_with(root))
                .max_by_key(|(root, _)| root.components().count())
                .map(|(_, name)| name.clone()),
            path: found.path.display().to_string(),
            readers: found.readers,
            copy: found.copy.state(),
            version: found.version,
        })
        .collect()
}

/// Whether an agent has acknowledged the app's skill, or `None` when the
/// database can't be read.
fn acknowledged(state: &AppState) -> Option<bool> {
    state
        .read(|tx| skill_ack::is_acknowledged(tx, skill::CLI_VERSION, skill::CONTENT_HASH))
        .ok()
}

/// Every version the Settings screen shows.
pub fn app_versions(state: &AppState) -> Versions {
    let host = state.host();
    let variables = host.variables();
    let skills: Vec<SkillStatus> = SkillFolder::ALL
        .into_iter()
        .filter_map(|folder| Some(Place::new(folder, folder.copy_path(&variables).ok()?)))
        .map(|place| skill_status(&place))
        .collect();
    versions_with(state, host.cli(), skills)
}

/// Every version, with the CLI and the skills already found.
pub fn versions_with(state: &AppState, cli: CliVersion, skills: Vec<SkillStatus>) -> Versions {
    let app = orcnotes_core::VERSION;
    let mismatch = cli.version.as_deref().is_some_and(|version| version != app)
        || skills
            .iter()
            // A file Orc Notes didn't write, or can't read, has no version to
            // compare.
            .filter_map(|skill| skill.version.as_deref())
            .any(|version| version != app);
    Versions {
        app: AppVersion { version: app },
        cli,
        skills,
        skill: SkillBundle {
            version: skill::CLI_VERSION,
            content: skill::CONTENT_HASH,
            acknowledged: acknowledged(state),
        },
        other_copies: copies_elsewhere(state),
        about: About {
            license: updates::LICENSE,
            repository: updates::REPOSITORY_URL,
            data_dir: state.dir().display().to_string(),
        },
        mismatch,
    }
}
