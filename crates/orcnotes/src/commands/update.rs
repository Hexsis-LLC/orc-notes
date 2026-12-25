//! `orcnotes update`: hand the update to the Orc Notes app this CLI is
//! inside, or on Windows installed beside, which checks, downloads, verifies,
//! and installs it, then asks the person to restart (release-homebrew FR-011,
//! windows-updater FR-003). The CLI never reaches the
//! network: it reads what the app's last check wrote to the shared
//! `settings.json`. `orcnotes update checks on|off` turns update checks on or
//! off, as Settings' switch does. Neither needs a workspace.

use crate::cli::{Switch, UpdateArgs, UpdateCommand};
use crate::output::{CommandResult, Output};
use crate::skill;
use orcnotes_core::names::{CLI, PRODUCT, UPDATE_LINK};
use orcnotes_core::updates::Delivery;
use orcnotes_core::{Error, ErrorCode, Result, semver, store, updates};
use serde_json::json;
use std::path::{Path, PathBuf};

pub fn run(args: &UpdateArgs) -> CommandResult {
    // Where the system package manager updates Orc Notes, the app has no
    // updater to hand off to and nothing checks for updates, so both refuse
    // before reading the settings (release-arch-linux FR-006).
    if updates::DELIVERY == Delivery::PackageManager {
        return Err(from_package_manager(args.command.is_some()).into());
    }
    match &args.command {
        None => hand_off(),
        Some(UpdateCommand::Checks { state }) => checks(*state == Switch::On),
    }
}

/// `UPDATES_FROM_PACKAGE_MANAGER`, with the commands the user runs to update
/// the package, in order, in the message and in `details.commands`: those of
/// this system's family (release-deb-rpm FR-007).
fn from_package_manager(checks: bool) -> Error {
    let family = updates::linux_family();
    let commands = family.update_commands();
    let listed = updates::listed(commands);
    let message = match (family.package(), checks) {
        (Some(_), true) => format!(
            "on Linux nothing checks for updates, so there are no update checks to turn on or off: the system package manager updates {PRODUCT}. When the user wants the newest release, ask them to run {listed}, which install it, the app and `{CLI}` together"
        ),
        (Some(_), false) => format!(
            "on Linux the system package manager updates {PRODUCT}, not `{CLI} update`: ask the user to run {listed}, which install the newest release, the app and `{CLI}` together; then carry on with your work"
        ),
        (None, true) => format!(
            "on Linux nothing checks for updates, so there are no update checks to turn on or off: the system package manager updates {PRODUCT}. When the user wants the newest release, ask them to {}",
            updates::linux_newest_release_advice(family)
        ),
        (None, false) => format!(
            "on Linux the system package manager updates {PRODUCT}, not `{CLI} update`: ask the user to {}; then carry on with your work",
            updates::linux_newest_release_advice(family)
        ),
    };
    // On RHEL and its rebuilds the package's libraries come from EPEL and
    // CRB, so the message says so; the commands stay the same.
    let message = if family == updates::LinuxFamily::Rhel {
        format!("{message}; {}", updates::RHEL_REPOSITORIES_NOTE)
    } else {
        message
    };
    Error::new(ErrorCode::UpdatesFromPackageManager, message)
        .with_details(json!({ "commands": commands }))
}

fn settings_path() -> Result<PathBuf> {
    Ok(updates::settings_path(&store::data_dir()?))
}

fn checks(on: bool) -> CommandResult {
    updates::set_check_for_updates(&settings_path()?, on)?;
    let text = if on {
        format!(
            "Update checks are on. The app checks at most once a day; `{CLI} update` hands an update to it."
        )
    } else {
        "Update checks are off. Neither the app nor the CLI looks for updates until they're turned on.".to_owned()
    };
    Ok(Output::new(json!({ "check_for_updates": on }), text))
}

fn hand_off() -> CommandResult {
    let app = installed_app()?;
    let settings = updates::read(&settings_path()?)?;
    if !settings.check_for_updates {
        return Err(Error::new(
            ErrorCode::UpdatesOff,
            format!(
                "update checks are off, so the app won't look for an update; turn them on with `{CLI} update checks on`, then run `{CLI} update` again"
            ),
        )
        .into());
    }
    let current = orcnotes_core::VERSION;
    let to = settings.latest_release.clone();
    if let Some(latest) = &to
        && !semver::is_newer(latest, current)
    {
        let when = settings
            .last_checked_at
            .as_deref()
            .map(|at| format!(" when it last checked, at {at}"))
            .unwrap_or_default();
        let retry = match updates::next_check_from_now(&settings) {
            Some(at) => format!(
                "carry on with your work, and run `{CLI} update` again after {at}, when the app's next daily check is due"
            ),
            // The app checks only while it's open, so it may not have
            // checked for days.
            None => format!(
                "if you need a newer release, ask the user to open {PRODUCT}, or use Settings > Check now in it, then run `{CLI} update` again; otherwise carry on with your work"
            ),
        };
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "{PRODUCT} {current} is up to date: the newest release the app found{when} is {latest}; there's nothing to update: {retry}"
            ),
        )
        .into());
    }
    let link = UPDATE_LINK;
    open_with(&app, link)?;
    let text = match &to {
        Some(version) => format!(
            "Handed the update from {current} to {version} to {PRODUCT}. The app downloads, verifies, and installs it, then asks you to restart; the CLI updates with it."
        ),
        None => format!(
            "Handed the update to {PRODUCT}, which checks for one now. If it finds one, it downloads, verifies, and installs it, then asks you to restart; the CLI updates with it."
        ),
    };
    Ok(Output::new(
        json!({ "handed_off": true, "from": current, "to": to }),
        text,
    ))
}

/// Opens `link` with the app at `app`, starting it when it isn't running.
#[cfg(not(windows))]
fn open_with(app: &Path, link: &str) -> Result<()> {
    let opened = std::process::Command::new("open")
        .arg("-a")
        .arg(app)
        .arg(link)
        .status()
        .map_err(|error| Error::new(ErrorCode::Io, format!("couldn't run `open`: {error}")))?;
    if !opened.success() {
        return Err(Error::new(
            ErrorCode::Io,
            format!(
                "`open` couldn't open {link} with {}; open the app and use Settings > Update app",
                app.display()
            ),
        ));
    }
    Ok(())
}

/// Opens `link` with the app at `app`, which passes it to the running copy
/// when there is one. Windows' shell starts it, since a process this CLI
/// started itself would hold the caller's output pipe open until the app
/// closed (windows-updater FR-003).
#[cfg(windows)]
fn open_with(app: &Path, link: &str) -> Result<()> {
    open::with_detached(link, app.display().to_string()).map_err(|error| {
        Error::new(
            ErrorCode::Io,
            format!(
                "couldn't open {link} with {}: {error}; open the app and use Settings > Update app",
                app.display()
            ),
        )
    })
}

/// The Orc Notes app this CLI belongs to. On macOS it's inside it:
/// `<…>/Orc Notes.app` when the CLI is
/// `<…>/Orc Notes.app/Contents/MacOS/orcnotes`, through any link to it, such
/// as Homebrew's. On Windows the installer puts it beside the CLI.
fn installed_app() -> Result<PathBuf> {
    let missing = |error| Error::new(ErrorCode::Io, format!("can't find this CLI: {error}"));
    let exe = std::env::current_exe().map_err(missing)?;
    if updates::DELIVERY == Delivery::Installer {
        return skill::app_beside(&exe).ok_or_else(|| not_bundled(Delivery::Installer, &exe));
    }
    let exe = exe.canonicalize().map_err(missing)?;
    bundle_of(&exe).ok_or_else(|| not_bundled(Delivery::AppUpdater, &exe))
}

/// `NOT_BUNDLED_CLI` for the CLI at `exe`, with how the user gets one that
/// updates where `delivery` brings each release.
fn not_bundled(delivery: Delivery, exe: &Path) -> Error {
    let exe = exe.display();
    let message = match delivery {
        Delivery::Installer => format!(
            "this {CLI} at {exe} isn't the one {PRODUCT}'s installer puts beside the app, so there's no app to hand the update to; run the installed `{CLI}`, or, where {PRODUCT} isn't installed, {}",
            updates::install_advice(delivery)
        ),
        Delivery::AppUpdater | Delivery::PackageManager => format!(
            "this {CLI} at {exe} isn't inside the {PRODUCT} app, so there's no app to hand the update to; install {PRODUCT} with `{}` and run its `{CLI}`, or, for a build from a checkout, pull and run `task install`",
            updates::BREW_INSTALL
        ),
    };
    Error::new(ErrorCode::NotBundledCli, message)
}

fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    let named = |path: &Path, name: &str| path.file_name().is_some_and(|n| n == name);
    (named(macos, "MacOS") && named(contents, "Contents") && named(app, &format!("{PRODUCT}.app")))
        .then(|| app.to_path_buf())
}

// Only the user can run the installer, so its advice is pinned, not run (the
// `actionable-refusals` pattern's limit), and readable on any platform.
// `tests/update_windows.rs` runs the command on Windows.
#[cfg(test)]
mod given_a_cli_the_windows_installer_didnt_install {
    use super::*;

    #[test]
    fn when_the_update_is_refused_then_the_advice_is_how_to_install_on_windows() {
        let message = not_bundled(Delivery::Installer, Path::new("orcnotes.exe")).message;
        assert!(
            message.contains(&updates::install_advice(Delivery::Installer)),
            "{message}"
        );
    }
}
