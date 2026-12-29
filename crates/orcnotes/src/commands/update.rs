//! `orcnotes update`: hand the update to the Orc Notes app this CLI is
//! inside, or on Windows installed beside, which checks, downloads, verifies,
//! and installs it, then asks the person to restart (release-homebrew FR-011,
//! windows-updater FR-003). The CLI never reaches the network: it reads what
//! the app's last check wrote to the shared `settings.json`, and once a check
//! that found nothing newer is a few minutes old, it has the app look again
//! (issue #370). `orcnotes update checks on|off` turns update checks on or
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
        return Err(from_package_manager(args.command.is_some())
            .as_unchanged()
            .into());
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
    // Read first, since a file that can't be read is left as it is.
    let path = settings_path().map_err(Error::as_unchanged)?;
    updates::read(&path).map_err(Error::as_unchanged)?;
    updates::set_check_for_updates(&path, on)?;
    let text = if on {
        format!(
            "Update checks are on. The app checks by itself at most once a day, and at once when `{CLI} update` hands over to it."
        )
    } else {
        "Update checks are off. Neither the app nor the CLI looks for updates until they're turned on.".to_owned()
    };
    Ok(Output::new(json!({ "check_for_updates": on }), text))
}

fn hand_off() -> CommandResult {
    let (app, to) = to_hand_off().map_err(Error::as_unchanged)?;
    let current = orcnotes_core::VERSION;
    open_with(&app, UPDATE_LINK)?;
    Ok(Output::new(
        json!({ "handed_off": true, "from": current, "to": to }),
        handed_off(updates::DELIVERY, current, to.as_deref()),
    ))
}

/// The app to hand the update to, and the newer release it has found, if any,
/// or why there's nothing to hand over.
fn to_hand_off() -> Result<(PathBuf, Option<String>)> {
    let app = installed_app()?;
    let settings = updates::read(&settings_path()?)?;
    if !settings.check_for_updates {
        return Err(Error::new(
            ErrorCode::UpdatesOff,
            format!(
                "update checks are off, so the app won't look for an update; turn them on with `{CLI} update checks on`, then run `{CLI} update` again"
            ),
        ));
    }
    let current = orcnotes_core::VERSION;
    // The newer release the app has found. A check that found none says
    // nothing about now once it's a few minutes old, so the app looks again.
    let to = settings
        .latest_release
        .clone()
        .filter(|latest| semver::is_newer(latest, current));
    if to.is_none()
        && let Some(latest) = &settings.latest_release
        && let Some(at) = &settings.last_checked_at
        && let Some(until) = updates::recent_until(&settings)
    {
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "{PRODUCT} {current} is up to date: the app looked for the newest release at {at} and found {latest}, so there's nothing to update; carry on with your work. If you expect a release that came out since, run `{CLI} update` again after {until}, and the app looks again"
            ),
        ));
    }
    Ok((app, to))
}

/// What happens after the hand-off: on macOS the app installs the update and
/// then asks to restart, and on Windows the restart installs it. With no
/// version to go to, the app has yet to look, so the text says how to see
/// what it found.
fn handed_off(delivery: Delivery, current: &str, to: Option<&str>) -> String {
    let steps = if delivery == Delivery::Installer {
        "downloads and verifies it, then asks the user to press Restart Orc Notes, which installs it; until then this CLI stays the old version"
    } else {
        "downloads, verifies, and installs it, then asks the user to restart; the CLI updates with it"
    };
    match to {
        Some(version) => {
            format!("Handed the update from {current} to {version} to {PRODUCT}. The app {steps}.")
        }
        None => format!(
            "Handed over to {PRODUCT}, which looks for the newest release now. If it's newer than {current}, the app {steps}. To see how it went, run `{CLI} --version`, which gives the new version once it's installed, or run `{CLI} update` again in a minute, which says so when {current} is the newest. If that run hands over with no version again, the app couldn't finish looking, for one because it's offline: don't run it again; carry on with your work, and ask the user to look at Settings › Updates. Only the user restarts the app."
        ),
    }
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
///
/// The app starts in this process's working directory, and Windows won't
/// delete or rename a folder a program runs in, so it starts from its own
/// folder, not the caller's, which may be an agent's worktree. This process
/// then goes back, since what follows may read a path relative to where it
/// was called, such as the refusal log's.
#[cfg(windows)]
fn open_with(app: &Path, link: &str) -> Result<()> {
    let opened = std::env::current_dir().and_then(|called_from| {
        std::env::set_current_dir(app.parent().unwrap_or(app))?;
        let opened = open::with_detached(link, app.display().to_string());
        std::env::set_current_dir(called_from)?;
        opened
    });
    opened.map_err(|error| {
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

#[cfg(test)]
mod given_an_update_handed_to_the_app {
    use super::*;

    #[test]
    fn when_on_windows_then_the_text_says_the_restart_installs_it() {
        for to in [Some("0.9.0"), None] {
            let text = handed_off(Delivery::Installer, "0.8.1", to);
            assert!(
                text.contains("press Restart Orc Notes, which installs it"),
                "{text}"
            );
        }
    }

    #[test]
    fn when_on_macos_then_the_text_says_the_app_installs_it_then_asks_to_restart() {
        for to in [Some("0.9.0"), None] {
            let text = handed_off(Delivery::AppUpdater, "0.8.1", to);
            assert!(
                text.contains("installs it, then asks the user to restart"),
                "{text}"
            );
        }
    }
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
