//! Where each harness Orc Notes manages a skill for loads skills (ADR 0033):
//! the one table of those folders, so a harness's move is a change here and
//! in its test. Orc Notes writes only into its two [`SkillFolder`]s; the
//! others it only reads.

use crate::error::{Error, ErrorCode, Result};
use crate::names;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The harnesses Orc Notes installs its skill for, by ID.
pub const MANAGED: [&str; 4] = [CLAUDE_CODE, CODEX, ANTIGRAVITY, GROK_BUILD];

const CLAUDE_CODE: &str = "claude-code";
const CODEX: &str = "codex";
const ANTIGRAVITY: &str = "antigravity";
const GROK_BUILD: &str = "grok-build";

/// The variables that say where the harnesses' folders are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Variables {
    /// Whether this is Windows, where programs find the home folder in
    /// `USERPROFILE`.
    pub windows: bool,
    pub home: Option<OsString>,
    pub user_profile: Option<OsString>,
    pub claude_config_dir: Option<OsString>,
    pub codex_home: Option<OsString>,
    pub grok_home: Option<OsString>,
}

impl Variables {
    /// This process's.
    pub fn current() -> Variables {
        Variables {
            windows: cfg!(windows),
            home: std::env::var_os("HOME"),
            user_profile: std::env::var_os("USERPROFILE"),
            claude_config_dir: std::env::var_os(super::CONFIG_DIR_ENV),
            codex_home: std::env::var_os("CODEX_HOME"),
            grok_home: std::env::var_os("GROK_HOME"),
        }
    }

    /// The home folder the harnesses use: `HOME`, or on Windows
    /// `USERPROFILE`, and `HOME` there only when that is missing, since no
    /// harness reads `HOME` on Windows (issue #351).
    pub fn home_folder(&self) -> Option<PathBuf> {
        if self.windows {
            set(&self.user_profile).or_else(|| set(&self.home))
        } else {
            set(&self.home)
        }
    }

    /// The name of the variable that [`Variables::home_folder`] reads first.
    pub fn home_name(&self) -> &'static str {
        if self.windows { "USERPROFILE" } else { "HOME" }
    }
}

/// A variable's folder; an empty value counts as unset.
pub(super) fn set(value: &Option<OsString>) -> Option<PathBuf> {
    value
        .as_ref()
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// A user-level folder Orc Notes writes its copy into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillFolder {
    /// Claude Code's own.
    Claude,
    /// `~/.agents/skills`, which several harnesses read.
    Shared,
}

impl SkillFolder {
    pub const ALL: [SkillFolder; 2] = [SkillFolder::Claude, SkillFolder::Shared];

    /// Its ID, by which the app's commands name it (harness-agent-skills
    /// FR-032).
    pub fn id(self) -> &'static str {
        match self {
            SkillFolder::Claude => CLAUDE_CODE,
            SkillFolder::Shared => "shared",
        }
    }

    /// The folder with the ID `id`.
    pub fn with_id(id: &str) -> Option<SkillFolder> {
        SkillFolder::ALL
            .into_iter()
            .find(|folder| folder.id() == id)
    }

    /// The managed harnesses whose copy is the one in this folder.
    pub fn serves(self) -> &'static [&'static str] {
        match self {
            SkillFolder::Claude => &[CLAUDE_CODE],
            SkillFolder::Shared => &[CODEX, ANTIGRAVITY, GROK_BUILD],
        }
    }

    /// The folder that serves `harness`, or `None` when Orc Notes manages no
    /// skill for it.
    pub fn serving(harness: &str) -> Option<SkillFolder> {
        SkillFolder::ALL
            .into_iter()
            .find(|folder| folder.serves().contains(&harness))
    }

    /// The folder itself, which holds each skill in a folder of its own.
    pub fn path(self, variables: &Variables) -> Result<PathBuf> {
        let home = |name: &str| variables.home_folder().map(|home| home.join(name));
        let (parent, advice) = match self {
            SkillFolder::Claude => (
                set(&variables.claude_config_dir).or_else(|| home(".claude")),
                format!(
                    "can't find Claude Code's folder: set {} or {}",
                    super::CONFIG_DIR_ENV,
                    variables.home_name()
                ),
            ),
            SkillFolder::Shared => (
                home(".agents"),
                format!(
                    "can't find the home folder that holds .agents/skills: set {}",
                    variables.home_name()
                ),
            ),
        };
        parent
            .map(|parent| parent.join("skills"))
            .ok_or_else(|| Error::new(ErrorCode::Io, advice))
    }

    /// Where Orc Notes' copy is in this folder.
    pub fn copy_path(self, variables: &Variables) -> Result<PathBuf> {
        self.path(variables).map(|folder| copy_in(&folder))
    }
}

/// Where the skill's file is in the skills folder `folder`.
pub fn copy_in(folder: &Path) -> PathBuf {
    folder.join(names::SKILL).join("SKILL.md")
}

/// A folder managed harnesses load skills from that Orc Notes only reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherFolder {
    pub path: PathBuf,
    /// The managed harnesses that read it.
    pub readers: &'static [&'static str],
}

/// The user-level folders managed harnesses read besides Orc Notes' own. One
/// whose path is a [`SkillFolder`]'s is left out, since it is that folder.
pub fn other_folders(variables: &Variables) -> Vec<OtherFolder> {
    let home = variables.home_folder();
    let under = |path: &str| home.as_ref().map(|home| joined(home, path));
    let own: Vec<PathBuf> = SkillFolder::ALL
        .into_iter()
        .filter_map(|folder| folder.path(variables).ok())
        .collect();
    let entries: [(Option<PathBuf>, &'static [&'static str]); 7] = [
        (
            set(&variables.codex_home).or_else(|| under(".codex")),
            &[CODEX, GROK_BUILD],
        ),
        (under(".gemini/config"), &[ANTIGRAVITY]),
        (under(".gemini/antigravity-cli"), &[ANTIGRAVITY]),
        (under(".gemini"), &[ANTIGRAVITY]),
        (under(".gemini/antigravity"), &[ANTIGRAVITY]),
        (
            set(&variables.grok_home).or_else(|| under(".grok")),
            &[GROK_BUILD],
        ),
        (under(".cursor"), &[GROK_BUILD]),
    ];
    entries
        .into_iter()
        .filter_map(|(parent, readers)| {
            let path = parent?.join("skills");
            (!own.contains(&path)).then_some(OtherFolder { path, readers })
        })
        .collect()
}

/// `folder` and the parts of `path`, which `/` separates, each joined on its
/// own, so Windows' paths hold only its own separator.
pub fn joined(folder: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(folder.to_path_buf(), |found, part| found.join(part))
}

/// The folders managed harnesses read skills from in a repository, from its
/// root, each with its readers. Orc Notes never writes into one.
pub const PROJECT_FOLDERS: [(&str, &[&str]); 6] = [
    (".claude/skills", &[CLAUDE_CODE, GROK_BUILD]),
    (".agents/skills", &[CODEX, ANTIGRAVITY, GROK_BUILD]),
    (".agent/skills", &[ANTIGRAVITY]),
    (".codex/skills", &[CODEX, GROK_BUILD]),
    (".grok/skills", &[GROK_BUILD]),
    (".cursor/skills", &[GROK_BUILD]),
];
