//! The versions the About screen shows (FR-021): the app's, the CLI's found
//! through the login shell, and the skill's for each harness.

use ornotes_core::skill;
use serde::Serialize;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The one harness the app manages a skill for.
pub const CLAUDE_CODE: &str = "claude-code";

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
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillStatus {
    pub harness: String,
    pub path: String,
    pub installed: bool,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Versions {
    pub app: AppVersion,
    pub cli: CliVersion,
    pub skills: Vec<SkillStatus>,
    /// Whether the CLI or an installed skill is at another version.
    pub mismatch: bool,
}

/// The skill's status for `harness`, at its usual path.
pub fn skill_status(harness: &str) -> ornotes_core::Result<SkillStatus> {
    skill_status_at(harness, &skill::path()?)
}

/// The skill's status for `harness`, at `path`.
pub fn skill_status_at(harness: &str, path: &std::path::Path) -> ornotes_core::Result<SkillStatus> {
    let status = skill::status_at(path)?;
    Ok(SkillStatus {
        harness: harness.to_owned(),
        path: status.path.display().to_string(),
        installed: status.installed,
        version: status.installed_version,
    })
}

/// Runs `program` with `args` and returns its trimmed standard output, or
/// `None` when it fails or takes longer than [`CLI_TIMEOUT`].
fn output_of(program: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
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

/// The CLI on the login shell's `PATH`, which a GUI app doesn't inherit,
/// and its version.
fn cli() -> CliVersion {
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|shell| !shell.is_empty())
        .unwrap_or_else(|| "/bin/zsh".to_owned());
    let path = output_of(&shell, &["-l", "-c", "command -v ornotes"])
        .and_then(|found| found.lines().last().map(str::to_owned))
        .filter(|found| PathBuf::from(found).is_absolute());
    let version = path.as_deref().and_then(|found| {
        output_of(found, &["--version"])
            .and_then(|text| text.split_whitespace().last().map(str::to_owned))
    });
    CliVersion {
        found: path.is_some(),
        version,
        path,
    }
}

/// Every version the About screen shows.
pub fn app_versions() -> Versions {
    let skills: Vec<SkillStatus> = skill_status(CLAUDE_CODE).into_iter().collect();
    let cli = cli();
    let app = ornotes_core::VERSION;
    let mismatch = cli.version.as_deref().is_some_and(|version| version != app)
        || skills
            .iter()
            .any(|skill| skill.installed && skill.version.as_deref() != Some(app));
    Versions {
        app: AppVersion { version: app },
        cli,
        skills,
        mismatch,
    }
}
