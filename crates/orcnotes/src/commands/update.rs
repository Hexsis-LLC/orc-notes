//! `orcnotes update`: hand the update to the Orc Notes app this CLI is
//! inside, which checks, downloads, verifies, and installs it, then asks the
//! person to restart (release-homebrew FR-011). The CLI never reaches the
//! network: it reads what the app's last check wrote to the shared
//! `settings.json`. `orcnotes update checks on|off` turns update checks on or
//! off, as Settings' switch does. Neither needs a workspace.

use crate::cli::{Switch, UpdateArgs, UpdateCommand};
use crate::output::{CommandResult, Output};
use orcnotes_core::names::{CLI, PRODUCT, UPDATE_LINK};
use orcnotes_core::{Error, ErrorCode, Result, semver, store, updates};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn run(args: &UpdateArgs) -> CommandResult {
    // Where the system package manager updates Orc Notes, the app has no
    // updater to hand off to and nothing checks for updates, so both refuse
    // before reading the settings (release-arch-linux FR-006).
    if updates::DELIVERY == updates::Delivery::PackageManager {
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
    let app = bundle()?;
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
    let opened = Command::new("open")
        .arg("-a")
        .arg(&app)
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
        )
        .into());
    }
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

/// The Orc Notes app this CLI is inside: `<…>/Orc Notes.app` when the CLI
/// is `<…>/Orc Notes.app/Contents/MacOS/orcnotes`, through any link to it,
/// such as Homebrew's.
fn bundle() -> Result<PathBuf> {
    let exe = std::env::current_exe()
        .and_then(|exe| exe.canonicalize())
        .map_err(|error| Error::new(ErrorCode::Io, format!("can't find this CLI: {error}")))?;
    bundle_of(&exe).ok_or_else(|| {
        Error::new(
            ErrorCode::NotBundledCli,
            format!(
                "this {CLI} at {} isn't inside the {PRODUCT} app, so there's no app to hand the update to; install {PRODUCT} with `{}` and run its `{CLI}`, or, for a build from a checkout, pull and run `task install`",
                exe.display(),
                updates::BREW_INSTALL
            ),
        )
    })
}

fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    let named = |path: &Path, name: &str| path.file_name().is_some_and(|n| n == name);
    (named(macos, "MacOS") && named(contents, "Contents") && named(app, &format!("{PRODUCT}.app")))
        .then(|| app.to_path_buf())
}
