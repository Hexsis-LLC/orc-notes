//! Whether a build that isn't the installed CLI is kept away from the
//! person's own folders (ADR 0033): each folder it could read or write a skill
//! in must be inside a home folder that isn't the account's and doesn't hold
//! it, and its data folder must be set.

use super::folders::{Variables, set};
use crate::detect;
use crate::store::DATA_DIR_ENV;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// A debug build counts the folder this variable names as an account's home
/// too, so a test can prove the refusal without the real one. A release build
/// ignores it.
pub const TEST_ACCOUNT_HOME_ENV: &str = "ORCNOTES_TEST_ACCOUNT_HOME";

/// The commands that make temporary folders and set every variable that a
/// build other than the installed CLI needs, in one line, for `sh`.
pub const SETUP_SH: &str = r#"export HOME="$(mktemp -d)" && export CLAUDE_CONFIG_DIR="$HOME/claude" ORCNOTES_DATA_DIR="$HOME/data" && mkdir "$CLAUDE_CONFIG_DIR" && unset CODEX_HOME GROK_HOME"#;

/// [`SETUP_SH`] for PowerShell, on Windows.
pub const SETUP_POWERSHELL: &str = r#"$env:USERPROFILE = (New-Item -ItemType Directory (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid()))).FullName; $env:HOME = $env:USERPROFILE; $env:CLAUDE_CONFIG_DIR = (New-Item -ItemType Directory "$env:HOME\claude").FullName; $env:ORCNOTES_DATA_DIR = "$env:HOME\data"; $env:CODEX_HOME = $null; $env:GROK_HOME = $null"#;

/// Why this process isn't isolated, or `None` when it is.
pub fn missing() -> Option<String> {
    missing_from(
        &Variables::current(),
        &std::env::var_os(DATA_DIR_ENV),
        &account_homes(),
    )
}

/// What keeps `variables` and the data folder `data_dir` from being isolated
/// from the homes in `accounts`, or `None` when nothing does. Paths are
/// compared in their canonical form, so a link to a home counts as it. With no
/// account's home to compare with, nothing is isolated.
pub fn missing_from(
    variables: &Variables,
    data_dir: &Option<OsString>,
    accounts: &[PathBuf],
) -> Option<String> {
    check(variables, data_dir, accounts).err()
}

fn check(
    variables: &Variables,
    data_dir: &Option<OsString>,
    accounts: &[PathBuf],
) -> Result<(), String> {
    if set(data_dir).is_none() {
        return Err(unset(DATA_DIR_ENV));
    }
    if accounts.is_empty() {
        return Err(
            "this account's home folder can't be found, so nothing shows that HOME isn't it"
                .to_owned(),
        );
    }
    let mut home = away_from("HOME", &variables.home, accounts)?;
    if variables.windows {
        home = away_from(variables.home_name(), &variables.user_profile, accounts)?;
    }
    inside(super::CONFIG_DIR_ENV, &variables.claude_config_dir, &home)?;
    for (name, value) in [
        ("CODEX_HOME", &variables.codex_home),
        ("GROK_HOME", &variables.grok_home),
    ] {
        if set(value).is_some() {
            inside(name, value, &home)?;
        }
    }
    Ok(())
}

/// The home folder the variable `name` names, which must neither be nor hold
/// any of the homes in `accounts`.
fn away_from(
    name: &str,
    value: &Option<OsString>,
    accounts: &[PathBuf],
) -> Result<PathBuf, String> {
    let home = existing(name, value)?;
    let account = accounts
        .iter()
        .map(|account| detect::canonical(account).unwrap_or_else(|_| account.clone()))
        .find(|account| account.starts_with(&home));
    match account {
        Some(account) => Err(format!(
            "{name} is {}, which {} this account's home, {}",
            home.display(),
            if home == account { "is" } else { "holds" },
            account.display()
        )),
        None => Ok(home),
    }
}

/// Checks that the variable `name` names a folder inside `home`.
fn inside(name: &str, value: &Option<OsString>, home: &Path) -> Result<(), String> {
    let folder = existing(name, value)?;
    if folder != home && folder.starts_with(home) {
        return Ok(());
    }
    Err(format!(
        "{name} is {}, which isn't inside the home folder, {}",
        folder.display(),
        home.display()
    ))
}

/// The canonical form of the folder the variable `name` names, which must
/// exist.
fn existing(name: &str, value: &Option<OsString>) -> Result<PathBuf, String> {
    let folder = set(value).ok_or_else(|| unset(name))?;
    detect::canonical(&folder)
        .ok()
        .filter(|found| found.is_dir())
        .ok_or_else(|| {
            format!(
                "{name} is {}, which isn't an existing folder",
                folder.display()
            )
        })
}

fn unset(name: &str) -> String {
    format!("{name} isn't set")
}

/// The folders that count as this account's home: the one the system records,
/// never one a variable names, or none when it records none.
fn account_homes() -> Vec<PathBuf> {
    let recorded = recorded_home().filter(|home| !home.as_os_str().is_empty());
    let for_a_test = std::env::var_os(TEST_ACCOUNT_HOME_ENV)
        .filter(|_| cfg!(debug_assertions) && recorded.is_some());
    recorded.into_iter().chain(set(&for_a_test)).collect()
}

/// The account's home in the password database.
#[cfg(unix)]
fn recorded_home() -> Option<PathBuf> {
    use nix::unistd::{Uid, User};
    let user = User::from_uid(Uid::current()).ok().flatten()?;
    Some(user.dir)
}

/// The account's profile folder as Windows itself records it, which is what
/// `dirs` asks for there, and not `USERPROFILE`.
#[cfg(windows)]
fn recorded_home() -> Option<PathBuf> {
    dirs::home_dir()
}
