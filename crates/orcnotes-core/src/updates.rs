//! Updates (desktop-app spec FR-037, ADR 0011): the settings file the CLI and
//! the app share, where releases come from, comparing versions, the
//! once-a-day check, and acknowledging each newer release once.
//!
//! [`ENABLED`] is the one release switch, on since the release track
//! (release-homebrew FR-010): while it's false, [`check`] returns
//! [`Check::Disabled`] without asking any [`ReleaseSource`]. While it's on,
//! a check asks only while the person's update-check switch is on, and the
//! automatic one at most once a day. Only the app asks; the CLI reads what
//! the app's last check found.

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::semver;
use crate::whole_file;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// The release switch: on. While it's false, no check runs and nothing
/// reaches the network.
pub const ENABLED: bool = true;

/// Why updates are off when the person has turned update checks off.
pub const CHECKS_OFF_REASON: &str = "Update checks are off. Turn on Check for updates automatically, or run `orcnotes update checks on`.";

/// Why updates are off in a build with the release switch off.
pub const DISABLED_REASON: &str = "Updates aren't available yet: Orc Notes isn't published, so there's no release to check for or download.";

/// How a platform gets each release (release-arch-linux FR-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// The app's updater installs it, with the CLI inside the app: macOS.
    AppUpdater,
    /// The system package manager installs it, the app and the CLI
    /// together: Linux, where the app has no updater and checks for nothing.
    PackageManager,
    /// The app's updater downloads the newest installer, which updates the
    /// app and the CLI together: Windows, where the user runs the same
    /// installer themselves the first time (windows-updater FR-001).
    Installer,
}

impl Delivery {
    /// Why the app checks for no update and installs none where releases
    /// come this way; `None` where its updater does both.
    pub const fn no_updater_reason(self) -> Option<&'static str> {
        match self {
            Delivery::AppUpdater | Delivery::Installer => None,
            Delivery::PackageManager => Some(PACKAGE_MANAGER_REASON),
        }
    }
}

/// How this build gets each release.
pub const DELIVERY: Delivery = if cfg!(windows) {
    Delivery::Installer
} else if cfg!(target_os = "linux") {
    Delivery::PackageManager
} else {
    Delivery::AppUpdater
};

/// Whether the package `orc-notes-bin` is on the AUR. The release that first
/// publishes it there turns this on, so the update advice becomes
/// `yay -Syu orc-notes-bin`.
pub const ON_AUR: bool = false;

/// The commands that update the Linux package once it's on the AUR.
const AUR_UPDATE: &[&str] = &["yay -Syu orc-notes-bin"];

/// The commands that rebuild and install the newest release from the
/// PKGBUILD in the repository, while the package isn't on the AUR. Run from
/// a new temporary folder, so they work again for the next release.
const PKGBUILD_UPDATE: &[&str] = &[
    "cd \"$(mktemp -d)\"",
    "git clone --depth 1 https://github.com/Hexsis-LLC/orc-notes.git",
    "cd orc-notes/packaging/aur/orc-notes-bin",
    "makepkg -si",
];

/// The commands that update the Arch package, run in order by the user.
pub const fn package_update_commands(on_aur: bool) -> &'static [&'static str] {
    if on_aur { AUR_UPDATE } else { PKGBUILD_UPDATE }
}

/// A file of the newest published release, at a URL that always gives the
/// newest release's, since the `.deb`'s and `.rpm`'s names carry no version
/// (ADR 0020).
macro_rules! latest_download {
    ($name:literal) => {
        concat!(
            "https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/",
            $name
        )
    };
}

/// The newest release's page, where any system's package is.
pub const LATEST_RELEASE_URL: &str = "https://github.com/Hexsis-LLC/orc-notes/releases/latest";

/// The `.deb` each release attaches.
pub const DEB_FILE: &str = "orc-notes_amd64.deb";

/// The `.rpm` each release attaches.
pub const RPM_FILE: &str = "orc-notes.x86_64.rpm";

/// The newest release's `.deb`.
pub const DEB_URL: &str = latest_download!("orc-notes_amd64.deb");

/// The newest release's `.rpm`.
pub const RPM_URL: &str = latest_download!("orc-notes.x86_64.rpm");

/// The newest release's Windows installer.
pub const INSTALLER_URL: &str = latest_download!("orc-notes_x64-setup.exe");

/// The folder the Windows installer puts the app and the CLI in, and adds to
/// the user's Path, written as the user can enter it there themselves.
pub const WINDOWS_FOLDER: &str = "%LOCALAPPDATA%\\Orc Notes";

/// The commands that install the newest `.deb`: download it into a new
/// temporary folder, which no other user can write to, then install it with
/// apt, which installs its dependencies and upgrades an older copy.
const DEB_UPDATE: &[&str] = &[
    "cd \"$(mktemp -d)\"",
    concat!("wget ", latest_download!("orc-notes_amd64.deb")),
    "sudo apt install ./orc-notes_amd64.deb",
];

/// The command that installs the newest `.rpm`: dnf downloads it, installs
/// its dependencies, and upgrades an older copy.
const RPM_UPDATE: &[&str] = &[concat!(
    "sudo dnf install ",
    latest_download!("orc-notes.x86_64.rpm")
)];

/// The command that opens the newest release's page, where Orc Notes
/// publishes no package for this system's family.
const OTHER_UPDATE: &[&str] = &["xdg-open https://github.com/Hexsis-LLC/orc-notes/releases/latest"];

/// The Homebrew command that installs Orc Notes on macOS: the app, with the
/// CLI inside it.
pub const BREW_INSTALL: &str = "brew install --cask hexsis-llc/tap/orc-notes";

/// The Arch package, which installs the app and the CLI together.
pub const PACKAGE: &str = "orc-notes-bin";

/// The `.deb` and `.rpm` packages' name.
pub const DEB_RPM_PACKAGE: &str = "orc-notes";

/// Which family of Linux system Orc Notes runs on, so its advice gives the
/// package and the commands that work there (release-deb-rpm FR-007). The
/// same binaries are in every Linux package, so it comes from the system's
/// os-release file at run time ([`linux_family`]), not from the build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinuxFamily {
    /// Arch Linux and the systems built on it, such as Omarchy: the
    /// `orc-notes-bin` package.
    Arch,
    /// Debian, Ubuntu, and the systems built on them: the `.deb`.
    Debian,
    /// Fedora: the `.rpm`.
    Fedora,
    /// RHEL and the systems built on it, such as AlmaLinux and Rocky Linux:
    /// the `.rpm`, once EPEL and CRB are enabled, which carry WebKitGTK 4.1.
    Rhel,
    /// Any other system, or one whose os-release file can't be read: no
    /// package of Orc Notes is made for it.
    Other,
}

impl LinuxFamily {
    /// The commands that install this family's newest package, run in
    /// order by the user.
    pub const fn update_commands(self) -> &'static [&'static str] {
        match self {
            LinuxFamily::Arch => package_update_commands(ON_AUR),
            LinuxFamily::Debian => DEB_UPDATE,
            LinuxFamily::Fedora | LinuxFamily::Rhel => RPM_UPDATE,
            LinuxFamily::Other => OTHER_UPDATE,
        }
    }

    /// The package that installs Orc Notes on this family, if one exists.
    pub const fn package(self) -> Option<&'static str> {
        match self {
            LinuxFamily::Arch => Some(PACKAGE),
            LinuxFamily::Debian | LinuxFamily::Fedora | LinuxFamily::Rhel => Some(DEB_RPM_PACKAGE),
            LinuxFamily::Other => None,
        }
    }
}

/// The family an os-release file's `text` names: its `ID`, or else the
/// first word of its `ID_LIKE` that names a known family, matched as
/// os-release(5) says, with optional quotes.
pub fn linux_family_from(text: &str) -> LinuxFamily {
    let field = |name: &str| {
        text.lines().find_map(|line| {
            let (key, value) = line.trim().split_once('=')?;
            (key.trim() == name).then(|| {
                value
                    .trim()
                    .trim_matches(|c| c == '"' || c == '\'')
                    .to_ascii_lowercase()
            })
        })
    };
    let family_of = |id: &str| match id {
        "arch" => Some(LinuxFamily::Arch),
        "debian" | "ubuntu" => Some(LinuxFamily::Debian),
        "fedora" => Some(LinuxFamily::Fedora),
        "rhel" => Some(LinuxFamily::Rhel),
        _ => None,
    };
    let id = field("ID").unwrap_or_default();
    let like = field("ID_LIKE").unwrap_or_default();
    std::iter::once(id.as_str())
        .chain(like.split_whitespace())
        .find_map(family_of)
        .unwrap_or(LinuxFamily::Other)
}

/// The os-release files, in the order os-release(5) gives.
pub const OS_RELEASE_FILES: [&str; 2] = ["/etc/os-release", "/usr/lib/os-release"];

/// The family of the os-release file read from `files`, in order: the
/// first that exists. [`LinuxFamily::Other`] when none can be read.
pub fn linux_family_in(files: &[&Path]) -> LinuxFamily {
    files
        .iter()
        .find_map(|file| std::fs::read_to_string(file).ok())
        .map(|text| linux_family_from(&text))
        .unwrap_or(LinuxFamily::Other)
}

/// The file that exists on a system booted from an OSTree image, such as
/// Fedora's Atomic variants (Silverblue, Kinoite, Bazzite), which install
/// packages with rpm-ostree rather than dnf.
pub const OSTREE_BOOTED: &str = "/run/ostree-booted";

/// The family of the os-release file read from `files`, as
/// [`linux_family_in`], except that a system booted from an OSTree image,
/// where the file `ostree_booted` exists, is [`LinuxFamily::Other`]: its
/// package manager can't install the downloaded package the usual way
/// (release-deb-rpm FR-007).
pub fn linux_family_on(files: &[&Path], ostree_booted: &Path) -> LinuxFamily {
    if ostree_booted.exists() {
        return LinuxFamily::Other;
    }
    linux_family_in(files)
}

/// The family of the system this runs on, read once per process. A debug
/// build, as the tests run, reads the file `ORCNOTES_TEST_OS_RELEASE` names
/// in place of the system's os-release file, and checks the OSTree marker
/// [`ostree_marker`] picks, so a test can pin each family; a release build
/// ignores both variables.
pub fn linux_family() -> LinuxFamily {
    static FAMILY: std::sync::OnceLock<LinuxFamily> = std::sync::OnceLock::new();
    *FAMILY.get_or_init(|| {
        let test_file = |_name: &str| -> Option<std::ffi::OsString> {
            #[cfg(debug_assertions)]
            return std::env::var_os(_name).filter(|file| !file.is_empty());
            #[cfg(not(debug_assertions))]
            None
        };
        let os_release = test_file("ORCNOTES_TEST_OS_RELEASE");
        let ostree = test_file("ORCNOTES_TEST_OSTREE_BOOTED");
        let files: Vec<&Path> = match &os_release {
            Some(file) => vec![Path::new(file)],
            None => OS_RELEASE_FILES.map(Path::new).to_vec(),
        };
        match ostree_marker(os_release.as_deref(), ostree.as_deref()) {
            Some(marker) => linux_family_on(&files, &marker),
            None => linux_family_in(&files),
        }
    })
}

/// The OSTree marker file [`linux_family`] checks, given the debug-only test
/// files `test_os_release` (`ORCNOTES_TEST_OS_RELEASE`) and `test_ostree`
/// (`ORCNOTES_TEST_OSTREE_BOOTED`): the latter when it's set; none when only
/// the former is, so a test that pins the os-release file gets the same
/// family on a machine booted from OSTree, such as a Fedora Silverblue
/// developer's; otherwise the system's [`OSTREE_BOOTED`].
pub fn ostree_marker(
    test_os_release: Option<&std::ffi::OsStr>,
    test_ostree: Option<&std::ffi::OsStr>,
) -> Option<std::path::PathBuf> {
    match (test_os_release, test_ostree) {
        (_, Some(file)) => Some(file.into()),
        (Some(_), None) => None,
        (None, None) => Some(OSTREE_BOOTED.into()),
    }
}

/// The sentence `UPDATES_FROM_PACKAGE_MANAGER` adds on RHEL and the systems
/// built on it, whose WebKitGTK 4.1 comes from EPEL and CRB
/// (release-deb-rpm FR-007).
pub const RHEL_REPOSITORIES_NOTE: &str = "on RHEL and the systems built on it, EPEL and CRB must be enabled first, as https://github.com/Hexsis-LLC/orc-notes/blob/main/docs/operations/install.md#fedora-and-rhel says";

/// The commands that update Orc Notes on this Linux system, run in order by
/// the user.
pub fn update_commands() -> &'static [&'static str] {
    linux_family().update_commands()
}

/// `commands` in backticks, in order: "`a`", or "`a`, `b`, then `c`".
pub fn listed(commands: &[&str]) -> String {
    match commands {
        [] => String::new(),
        [only] => format!("`{only}`"),
        [rest @ .., last] => format!(
            "{}, then `{last}`",
            rest.iter()
                .map(|command| format!("`{command}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// How a user installs Orc Notes where `delivery` brings each release, for
/// a message's advice: the Homebrew cask, or the Linux package's commands
/// for this system's family, or the Windows installer. Never `task install`, which builds the CLI from
/// a checkout, for contributors.
pub fn install_advice(delivery: Delivery) -> String {
    match delivery {
        Delivery::AppUpdater => {
            format!("install {} with `{BREW_INSTALL}`", crate::names::PRODUCT)
        }
        Delivery::PackageManager => linux_install_advice(linux_family()),
        Delivery::Installer => format!(
            "ask the user to download {}'s installer, {INSTALLER_URL}, and run it, which puts `{}` on their Path, then to {START_AGAIN}",
            crate::names::PRODUCT,
            crate::names::CLI
        ),
    }
}

/// How a user has their agent see a Path that changed on Windows. A program
/// keeps the Path it started with and hands it on, so a new terminal in an
/// editor that was open before the change still has the old one.
pub const START_AGAIN: &str = "close the program the terminal runs in, such as the editor, open it again, and start the agent again from a new terminal";

/// How a user puts `folder` on Path on Windows themselves, through Windows'
/// own dialog, where the installer couldn't or they took it out. Only the
/// user can follow it.
pub fn add_to_path_advice(folder: &str) -> String {
    format!(
        "open \"Edit environment variables for your account\" from the Start menu, select Path in the upper list, click Edit, click New, enter `{folder}`, and click OK in both windows; then {START_AGAIN}"
    )
}

/// How a user installs Orc Notes on a Linux system of `family`.
pub fn linux_install_advice(family: LinuxFamily) -> String {
    let commands = listed(family.update_commands());
    match family.package() {
        Some(package) => format!("install the `{package}` package with {commands}"),
        None => other_system_advice(&commands),
    }
}

/// How a user gets the newest Orc Notes, the app and the CLI together, where
/// `delivery` brings each release, for a message's advice: `orcnotes update`,
/// or the Homebrew cask or the Windows installer where Orc Notes isn't
/// installed, or the Linux package's commands for this system's family, which
/// install its newest release.
pub fn newest_release_advice(delivery: Delivery) -> String {
    match delivery {
        Delivery::AppUpdater => format!(
            "update {} with `{} update`, or, where it isn't installed, install it with `{BREW_INSTALL}`",
            crate::names::PRODUCT,
            crate::names::CLI
        ),
        Delivery::PackageManager => linux_newest_release_advice(linux_family()),
        Delivery::Installer => format!(
            "update {} with `{} update`, or, where it isn't installed, {}",
            crate::names::PRODUCT,
            crate::names::CLI,
            install_advice(delivery)
        ),
    }
}

/// How a user gets the newest Orc Notes on a Linux system of `family`.
pub fn linux_newest_release_advice(family: LinuxFamily) -> String {
    let commands = listed(family.update_commands());
    match family.package() {
        Some(package) => format!("install the newest `{package}` package with {commands}"),
        None => other_system_advice(&commands),
    }
}

/// The advice where Orc Notes makes no package for the system's family.
fn other_system_advice(commands: &str) -> String {
    format!(
        "download the newest {} package for this system from the release page that {commands} opens; Orc Notes makes packages for Arch Linux, Debian and Ubuntu, and Fedora and RHEL, not Fedora's Atomic variants",
        crate::names::PRODUCT
    )
}

/// Why a build whose system package manager delivers updates checks for none.
pub const PACKAGE_MANAGER_REASON: &str =
    "Orc Notes updates with your system's package manager, so the app checks for nothing.";

/// The GitHub repository whose releases carry each bundle: the app, the CLI,
/// and the skill at one version.
pub const RELEASE_REPOSITORY: &str = crate::names::REPOSITORY;

/// The repository's page.
pub const REPOSITORY_URL: &str = "https://github.com/Hexsis-LLC/orc-notes";

/// The licence Orc Notes is released under.
pub const LICENSE: &str = "MIT";

/// The release manifest the app's updater reads: always the newest published
/// release's `latest.json` (ADR 0013).
pub const UPDATER_ENDPOINT: &str =
    "https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/latest.json";

/// The public key that verifies each release's signature, as Tauri writes it
/// (base64 of minisign's `.pub` file): the committed
/// `packaging/updater/update-key.pub`, which the release's own signature
/// check reads too.
pub const UPDATER_PUBLIC_KEY: &str = include_str!("../../../packaging/updater/update-key.pub");

/// The settings file's name in the data folder.
pub const SETTINGS_FILE: &str = "settings.json";

/// How often an automatic check may run: at most once a day.
pub const CHECK_EVERY: time::Duration = time::Duration::DAY;

/// How long `orcnotes update` believes a check that found nothing newer. After
/// that a release may have come out, so it has the app look again (issue #370).
pub const RECENT_CHECK: time::Duration = time::Duration::minutes(5);

/// The settings the CLI and the app share, in `<data folder>/settings.json`.
/// A missing file or field takes its default, so an older file still reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// The one update-check switch: on by default, and off stops every
    /// check, automatic or not.
    #[serde(default = "on")]
    pub check_for_updates: bool,
    /// When the last check finished, as stored text.
    #[serde(default)]
    pub last_checked_at: Option<String>,
    /// When the last check that couldn't reach the release source ran, so
    /// the next automatic one waits a day after it too.
    #[serde(default)]
    pub last_attempted_at: Option<String>,
    /// The newest release the last check found.
    #[serde(default)]
    pub latest_release: Option<String>,
    /// Each newer release acknowledged, once per version.
    #[serde(default)]
    pub acknowledged_releases: Vec<String>,
}

fn on() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            check_for_updates: true,
            last_checked_at: None,
            last_attempted_at: None,
            latest_release: None,
            acknowledged_releases: Vec::new(),
        }
    }
}

/// The settings file in the data folder `dir`.
pub fn settings_path(dir: &Path) -> PathBuf {
    dir.join(SETTINGS_FILE)
}

/// Reads the settings at `path`: the defaults when there's no file, and an
/// error naming the file when it isn't valid, so nothing overwrites it
/// unread.
pub fn read(path: &Path) -> Result<Settings> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| {
            Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "the settings file at {} isn't valid ({error}); fix it or remove it to start from the defaults",
                    path.display()
                ),
            )
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(error) => Err(error.into()),
    }
}

/// Held while the settings are read, changed, and written, so two changes
/// in one process, such as the app's commands running at once, don't lose
/// one another.
static CHANGES: Mutex<()> = Mutex::new(());

/// Writes the settings to `path` whole: to a temporary file of its own beside
/// it, then renamed over it, so a reader never sees half a file.
pub fn write(path: &Path, settings: &Settings) -> Result<()> {
    let _held = CHANGES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    write_held(path, settings)
}

fn write_held(path: &Path, settings: &Settings) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut text = serde_json::to_string_pretty(settings)
        .map_err(|error| Error::new(ErrorCode::Io, error.to_string()))?;
    text.push('\n');
    whole_file::replace(path, text.as_bytes())?;
    Ok(())
}

/// Reads the settings, changes them with `change`, and writes them when it
/// says they changed, all while holding [`CHANGES`].
fn change(path: &Path, change: impl FnOnce(&mut Settings) -> bool) -> Result<Settings> {
    let _held = CHANGES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut settings = read(path)?;
    if change(&mut settings) {
        write_held(path, &settings)?;
    }
    Ok(settings)
}

/// Turns the update-check switch on or off and returns the settings.
pub fn set_check_for_updates(path: &Path, on: bool) -> Result<Settings> {
    change(path, |settings| {
        settings.check_for_updates = on;
        true
    })
}

/// A release found by a check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Release {
    pub version: String,
}

/// Where releases come from. Asking one is the only thing in Orc Notes that
/// may reach the network, and only [`check`] asks, only while [`ENABLED`].
pub trait ReleaseSource {
    /// The newest release.
    fn latest(&self) -> Result<Release>;
}

/// What comparing this version with the newest release found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Availability {
    /// No check has found a release yet.
    Unknown,
    /// This version is the newest, or newer.
    UpToDate,
    /// A newer release is out.
    Newer { version: String },
}

/// Compares `current` with the newest release found, if any.
pub fn availability(current: &str, latest: Option<&str>) -> Availability {
    match latest {
        None => Availability::Unknown,
        Some(version) if semver::is_newer(version, current) => Availability::Newer {
            version: version.to_owned(),
        },
        Some(_) => Availability::UpToDate,
    }
}

/// Whether an automatic check is due at `now`: the switch is on and no
/// check has run, or failed, in the last day. A time that can't be read
/// counts as never.
pub fn is_due(settings: &Settings, now: OffsetDateTime) -> bool {
    if !settings.check_for_updates {
        return false;
    }
    let parsed = |at: &Option<String>| {
        at.as_deref()
            .and_then(|at| OffsetDateTime::parse(at, &Rfc3339).ok())
    };
    match parsed(&settings.last_checked_at).max(parsed(&settings.last_attempted_at)) {
        Some(last) => now - last >= CHECK_EVERY,
        None => true,
    }
}

/// Until when the last check still counts as recent at `now`,
/// [`RECENT_CHECK`] after it finished, so `orcnotes update` can believe that
/// nothing newer is out rather than have the app look again. `None` when no
/// check has finished, when it finished longer ago, or when its time is ahead
/// of `now`, as after the clock is set back.
pub fn recent_until_at(settings: &Settings, now: OffsetDateTime) -> Option<String> {
    let last = OffsetDateTime::parse(settings.last_checked_at.as_deref()?, &Rfc3339).ok()?;
    (last <= now && now - last < RECENT_CHECK).then(|| clock::format(last + RECENT_CHECK))
}

/// [`recent_until_at`] the current time.
pub fn recent_until(settings: &Settings) -> Option<String> {
    recent_until_at(settings, OffsetDateTime::now_utc())
}

/// Whether `version`, a release newer than `current`, still needs its one
/// acknowledgement.
pub fn needs_acknowledgement(settings: &Settings, current: &str, version: &str) -> bool {
    semver::is_newer(version, current)
        && !settings.acknowledged_releases.iter().any(|v| v == version)
}

/// Records the one acknowledgement of `version`, and returns the settings.
pub fn acknowledge(path: &Path, version: &str) -> Result<Settings> {
    change(path, |settings| {
        let new = !settings.acknowledged_releases.iter().any(|v| v == version);
        if new {
            settings.acknowledged_releases.push(version.to_owned());
        }
        new
    })
}

/// What a check did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Check {
    /// Updates are switched off for this build; nothing was asked.
    Disabled { reason: &'static str },
    /// The person turned update checks off.
    Off,
    /// An automatic check ran less than a day ago.
    NotDue,
    /// The source was asked and answered.
    Checked { availability: Availability },
}

/// Checks for a newer release than `current`: by hand when `by_hand`, or
/// automatically, at most once a day. While [`ENABLED`] is false, or where
/// the app has no updater ([`DELIVERY`]), it returns
/// [`Check::Disabled`] and never asks `source`.
pub fn check(
    path: &Path,
    source: &dyn ReleaseSource,
    current: &str,
    by_hand: bool,
    now: OffsetDateTime,
) -> Result<Check> {
    check_delivered(DELIVERY, path, source, current, by_hand, now)
}

/// [`check`] for a platform whose updates come by `delivery`, so tests can
/// run the check as each platform does.
pub fn check_delivered(
    delivery: Delivery,
    path: &Path,
    source: &dyn ReleaseSource,
    current: &str,
    by_hand: bool,
    now: OffsetDateTime,
) -> Result<Check> {
    if let Some(reason) = delivery.no_updater_reason() {
        return Ok(Check::Disabled { reason });
    }
    check_when(ENABLED, path, source, current, by_hand, now)
}

/// [`check`] at the current time.
pub fn check_now(
    path: &Path,
    source: &dyn ReleaseSource,
    current: &str,
    by_hand: bool,
) -> Result<Check> {
    check(path, source, current, by_hand, OffsetDateTime::now_utc())
}

/// [`check`] with the release switch given, so tests can run the check as the
/// release track will turn it on.
pub fn check_when(
    enabled: bool,
    path: &Path,
    source: &dyn ReleaseSource,
    current: &str,
    by_hand: bool,
    now: OffsetDateTime,
) -> Result<Check> {
    if !enabled {
        return Ok(Check::Disabled {
            reason: DISABLED_REASON,
        });
    }
    let settings = read(path)?;
    if !settings.check_for_updates {
        return Ok(Check::Off);
    }
    if !by_hand && !is_due(&settings, now) {
        return Ok(Check::NotDue);
    }
    let release = match source.latest() {
        Ok(release) => release,
        Err(error) => {
            change(path, |settings| {
                settings.last_attempted_at = Some(clock::format(now));
                true
            })?;
            return Err(error);
        }
    };
    record_check(path, &release.version, now)?;
    Ok(Check::Checked {
        availability: availability(current, Some(&release.version)),
    })
}

/// Records a check that finished at `now` and found `latest` as the newest
/// release, as every check does, the install's own included, so the CLI
/// reads what the app last found.
pub fn record_check(path: &Path, latest: &str, now: OffsetDateTime) -> Result<Settings> {
    change(path, |settings| {
        settings.last_checked_at = Some(clock::format(now));
        settings.latest_release = Some(latest.to_owned());
        true
    })
}

/// What the settings screen shows about updates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    /// Whether this build can update itself at all: [`ENABLED`], and the
    /// app's updater delivers updates here.
    pub enabled: bool,
    /// How this platform gets each release ([`DELIVERY`]).
    pub delivery: Delivery,
    /// The commands that update the package, where the system package
    /// manager delivers updates; empty otherwise.
    pub package_update_commands: &'static [&'static str],
    /// Why nothing will be checked or installed, when nothing will: the
    /// build can't update, or the person turned update checks off.
    pub reason: Option<&'static str>,
    pub settings: Settings,
    pub settings_path: String,
    /// This version compared with the newest release found.
    pub availability: Availability,
    pub repository: &'static str,
}

/// The update status for this version, `current`, from the settings at
/// `path`.
pub fn status(path: &Path, current: &str) -> Result<Status> {
    status_delivered(DELIVERY, path, current)
}

/// [`status`] for a platform whose updates come by `delivery`, on this
/// system's Linux family.
pub fn status_delivered(delivery: Delivery, path: &Path, current: &str) -> Result<Status> {
    status_on(delivery, linux_family(), path, current)
}

/// [`status`] for a platform whose updates come by `delivery`, on a Linux
/// system of `family`, whose commands it lists where the package manager
/// delivers updates.
pub fn status_on(
    delivery: Delivery,
    family: LinuxFamily,
    path: &Path,
    current: &str,
) -> Result<Status> {
    let settings = read(path)?;
    let no_updater = delivery.no_updater_reason();
    Ok(Status {
        enabled: ENABLED && no_updater.is_none(),
        delivery,
        package_update_commands: match delivery {
            Delivery::PackageManager => family.update_commands(),
            Delivery::AppUpdater | Delivery::Installer => &[],
        },
        reason: if no_updater.is_some() {
            no_updater
        } else if !ENABLED {
            Some(DISABLED_REASON)
        } else if !settings.check_for_updates {
            Some(CHECKS_OFF_REASON)
        } else {
            None
        },
        availability: availability(current, settings.latest_release.as_deref()),
        settings_path: path.display().to_string(),
        settings,
        repository: RELEASE_REPOSITORY,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use time::macros::datetime;

    /// A release source that counts how often it's asked.
    struct Counting {
        asked: Cell<usize>,
        version: &'static str,
    }

    impl Counting {
        fn new(version: &'static str) -> Counting {
            Counting {
                asked: Cell::new(0),
                version,
            }
        }
    }

    impl ReleaseSource for Counting {
        fn latest(&self) -> Result<Release> {
            self.asked.set(self.asked.get() + 1);
            Ok(Release {
                version: self.version.to_owned(),
            })
        }
    }

    const NOW: OffsetDateTime = datetime!(2026-11-29 12:00 UTC);

    fn folder() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    mod given_this_build {
        use super::*;

        #[test]
        fn then_updates_are_switched_on_where_the_app_updates_itself() {
            let dir = folder();
            let shown = status_delivered(Delivery::AppUpdater, &settings_path(dir.path()), "0.3.0")
                .unwrap();
            assert_eq!((shown.enabled, shown.reason), (true, None));
        }

        #[test]
        fn then_the_public_key_is_the_committed_one() {
            let committed = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../packaging/updater/update-key.pub"
            ))
            .unwrap();
            assert_eq!(UPDATER_PUBLIC_KEY, committed);
        }

        #[test]
        fn then_the_endpoint_is_the_latest_releases_manifest() {
            assert_eq!(
                UPDATER_ENDPOINT,
                "https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/latest.json"
            );
        }

        #[test]
        fn when_update_checks_are_turned_off_then_the_status_says_why() {
            let dir = folder();
            let path = settings_path(dir.path());
            set_check_for_updates(&path, false).unwrap();
            assert_eq!(
                status_delivered(Delivery::AppUpdater, &path, "0.3.0")
                    .unwrap()
                    .reason,
                Some(CHECKS_OFF_REASON)
            );
        }
    }

    mod given_a_check_that_finished {
        use super::*;

        fn checked_at(at: OffsetDateTime) -> Settings {
            Settings {
                last_checked_at: Some(clock::format(at)),
                ..Settings::default()
            }
        }

        #[test]
        fn when_it_was_a_minute_ago_then_it_is_recent_until_five_minutes_after_it() {
            assert_eq!(
                recent_until_at(&checked_at(NOW - time::Duration::minutes(1)), NOW),
                Some(clock::format(NOW + time::Duration::minutes(4)))
            );
        }

        #[test]
        fn when_it_was_five_minutes_ago_then_it_is_no_longer_recent() {
            assert_eq!(recent_until_at(&checked_at(NOW - RECENT_CHECK), NOW), None);
        }

        // The clock was set back since, so nothing says how old the check is.
        #[test]
        fn when_its_time_is_still_to_come_then_it_isnt_recent() {
            assert_eq!(
                recent_until_at(&checked_at(NOW + time::Duration::hours(1)), NOW),
                None
            );
        }
    }

    mod given_the_release_switch_off {
        use super::*;

        #[test]
        fn when_a_check_is_asked_for_by_hand_then_no_source_is_asked() {
            let dir = folder();
            let source = Counting::new("9.9.9");
            let outcome = check_when(
                false,
                &settings_path(dir.path()),
                &source,
                "0.2.0",
                true,
                NOW,
            )
            .unwrap();
            assert_eq!(
                (outcome, source.asked.get()),
                (
                    Check::Disabled {
                        reason: DISABLED_REASON
                    },
                    0
                )
            );
        }
    }

    mod given_no_settings_file {
        use super::*;

        #[test]
        fn when_it_is_read_then_update_checks_are_on_and_nothing_is_known() {
            let dir = folder();
            assert_eq!(
                read(&settings_path(dir.path())).unwrap(),
                Settings::default()
            );
        }

        #[test]
        fn when_update_checks_are_turned_off_then_the_file_says_so() {
            let dir = folder();
            let path = settings_path(dir.path());
            set_check_for_updates(&path, false).unwrap();
            assert!(!read(&path).unwrap().check_for_updates);
        }
    }

    mod given_many_switch_changes_at_once {
        use super::*;

        /// Turns the switch on and off from 8 threads, 10 times each.
        fn act() -> tempfile::TempDir {
            let dir = folder();
            let path = settings_path(dir.path());
            std::thread::scope(|scope| {
                for thread in 0..8 {
                    let path = &path;
                    scope.spawn(move || {
                        for round in 0..10 {
                            set_check_for_updates(path, (thread + round) % 2 == 0).unwrap();
                        }
                    });
                }
            });
            dir
        }

        #[test]
        fn then_the_file_is_still_valid_settings() {
            let dir = act();
            assert!(read(&settings_path(dir.path())).is_ok());
        }

        #[test]
        fn then_no_temporary_file_is_left_beside_it() {
            let dir = act();
            let names: Vec<String> = std::fs::read_dir(dir.path())
                .unwrap()
                .map(|item| item.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            assert_eq!(names, vec![SETTINGS_FILE.to_owned()]);
        }
    }

    mod given_a_settings_file_from_an_older_version {
        use super::*;

        #[test]
        fn when_it_is_read_then_missing_fields_take_their_defaults() {
            let dir = folder();
            let path = settings_path(dir.path());
            std::fs::write(&path, r#"{ "check_for_updates": false }"#).unwrap();
            assert_eq!(
                read(&path).unwrap(),
                Settings {
                    check_for_updates: false,
                    ..Settings::default()
                }
            );
        }
    }

    mod given_a_settings_file_that_is_not_json {
        use super::*;

        #[test]
        fn when_it_is_read_then_it_is_refused_naming_the_file() {
            let dir = folder();
            let path = settings_path(dir.path());
            std::fs::write(&path, "check = yes").unwrap();
            let error = read(&path).unwrap_err();
            assert_eq!(
                (error.code, error.message.contains("settings.json")),
                (ErrorCode::InvalidInput, true)
            );
        }
    }

    mod given_the_release_switch_on {
        use super::*;

        #[test]
        fn when_checked_by_hand_then_the_source_is_asked_once_and_the_newer_release_recorded() {
            let dir = folder();
            let path = settings_path(dir.path());
            let source = Counting::new("0.3.0");
            let outcome = check_when(true, &path, &source, "0.2.0", true, NOW).unwrap();
            let settings = read(&path).unwrap();
            assert_eq!(
                (
                    outcome,
                    source.asked.get(),
                    settings.latest_release.as_deref(),
                    settings.last_checked_at.as_deref()
                ),
                (
                    Check::Checked {
                        availability: Availability::Newer {
                            version: "0.3.0".to_owned()
                        }
                    },
                    1,
                    Some("0.3.0"),
                    Some("2026-11-29T12:00:00.000Z")
                )
            );
        }

        #[test]
        fn when_update_checks_are_off_then_no_source_is_asked() {
            let dir = folder();
            let path = settings_path(dir.path());
            set_check_for_updates(&path, false).unwrap();
            let source = Counting::new("0.3.0");
            let outcome = check_when(true, &path, &source, "0.2.0", true, NOW).unwrap();
            assert_eq!((outcome, source.asked.get()), (Check::Off, 0));
        }

        #[test]
        fn when_an_automatic_check_ran_an_hour_ago_then_it_is_not_due() {
            let dir = folder();
            let path = settings_path(dir.path());
            let settings = Settings {
                last_checked_at: Some("2026-11-29T11:00:00.000Z".to_owned()),
                ..Settings::default()
            };
            write(&path, &settings).unwrap();
            let source = Counting::new("0.3.0");
            let outcome = check_when(true, &path, &source, "0.2.0", false, NOW).unwrap();
            assert_eq!((outcome, source.asked.get()), (Check::NotDue, 0));
        }
    }

    /// A release source that can't be reached, counting how often it's asked.
    struct Unreachable {
        asked: Cell<usize>,
    }

    impl ReleaseSource for Unreachable {
        fn latest(&self) -> Result<Release> {
            self.asked.set(self.asked.get() + 1);
            Err(Error::new(ErrorCode::Io, "offline"))
        }
    }

    mod given_the_install_found_a_release {
        use super::*;

        fn act() -> Settings {
            let dir = folder();
            let path = settings_path(dir.path());
            record_check(&path, "0.3.1", NOW).unwrap();
            read(&path).unwrap()
        }

        #[test]
        fn then_the_newest_release_is_recorded() {
            assert_eq!(act().latest_release.as_deref(), Some("0.3.1"));
        }

        #[test]
        fn then_the_check_time_is_recorded() {
            assert_eq!(act().last_checked_at, Some(clock::format(NOW)));
        }
    }

    mod given_an_automatic_check_that_failed_an_hour_ago {
        use super::*;

        fn act() -> usize {
            let dir = folder();
            let path = settings_path(dir.path());
            let source = Unreachable {
                asked: Cell::new(0),
            };
            let _ = check_when(true, &path, &source, "0.3.0", false, NOW);
            let _ = check_when(
                true,
                &path,
                &source,
                "0.3.0",
                false,
                NOW + time::Duration::HOUR,
            );
            source.asked.get()
        }

        // A failed attempt waits a day too, so an offline Mac isn't asked
        // every hour.
        #[test]
        fn when_the_next_automatic_check_comes_then_no_source_is_asked() {
            assert_eq!(act(), 1);
        }
    }

    mod given_the_last_check_a_day_ago {
        use super::*;

        #[test]
        fn when_asked_whether_a_check_is_due_then_it_is() {
            let settings = Settings {
                last_checked_at: Some("2026-11-28T12:00:00.000Z".to_owned()),
                ..Settings::default()
            };
            assert!(is_due(&settings, NOW));
        }
    }

    mod given_versions {
        use super::*;

        #[test]
        fn when_the_newest_release_is_older_then_this_version_is_up_to_date() {
            assert_eq!(availability("0.3.0", Some("0.2.9")), Availability::UpToDate);
        }

        #[test]
        fn when_no_release_is_known_then_availability_is_unknown() {
            assert_eq!(availability("0.2.0", None), Availability::Unknown);
        }
    }

    mod given_release_0_3_0_found {
        use super::*;

        #[test]
        fn when_it_is_acknowledged_then_it_needs_no_acknowledgement_again() {
            let dir = folder();
            let path = settings_path(dir.path());
            let before = needs_acknowledgement(&read(&path).unwrap(), "0.2.0", "0.3.0");
            let after =
                needs_acknowledgement(&acknowledge(&path, "0.3.0").unwrap(), "0.2.0", "0.3.0");
            assert_eq!((before, after), (true, false));
        }

        #[test]
        fn when_0_4_0_comes_out_then_it_needs_its_own_acknowledgement() {
            let dir = folder();
            let path = settings_path(dir.path());
            let settings = acknowledge(&path, "0.3.0").unwrap();
            assert!(needs_acknowledgement(&settings, "0.2.0", "0.4.0"));
        }
    }
}

// The install advice messages give users: how users install Orc Notes on
// each platform, never `task install`, which is for contributors.
#[cfg(test)]
mod install_advice {
    use super::*;

    // Only the user can run an installer and change Path in Windows' dialog,
    // so the advice is pinned, not run (windows-release FR-005, FR-006).
    mod given_the_windows_installer {
        use super::*;

        /// What each platform's own advice names, and Windows' never does.
        const OTHERS: [&str; 5] = ["brew", "makepkg", "sudo", "task install", "package"];

        mod when_install_advice_is_read {
            use super::*;

            fn act() -> String {
                install_advice(Delivery::Installer)
            }

            #[test]
            fn then_it_gives_the_newest_installer() {
                assert!(
                    act().contains(
                        "https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_x64-setup.exe"
                    ),
                    "{}",
                    act()
                );
            }

            #[test]
            fn then_it_says_to_reopen_the_editor_and_start_the_agent_from_a_new_terminal() {
                assert!(
                    act().contains(
                        "close the program the terminal runs in, such as the editor, open it again, and start the agent again from a new terminal"
                    ),
                    "{}",
                    act()
                );
            }

            #[test]
            fn then_it_names_no_other_platforms_advice() {
                let named: Vec<&str> = OTHERS.into_iter().filter(|it| act().contains(it)).collect();
                assert!(named.is_empty(), "{named:?} in {}", act());
            }
        }

        mod when_newest_release_advice_is_read {
            use super::*;

            fn act() -> String {
                newest_release_advice(Delivery::Installer)
            }

            #[test]
            fn then_it_names_orcnotes_update() {
                assert!(act().contains("`orcnotes update`"), "{}", act());
            }

            #[test]
            fn then_it_gives_the_installer_where_orc_notes_isnt_installed() {
                assert!(
                    act().contains(&install_advice(Delivery::Installer)),
                    "{}",
                    act()
                );
            }

            #[test]
            fn then_it_names_no_other_platforms_advice() {
                let named: Vec<&str> = OTHERS.into_iter().filter(|it| act().contains(it)).collect();
                assert!(named.is_empty(), "{named:?} in {}", act());
            }
        }
    }

    mod given_the_apps_updater {
        use super::*;

        #[test]
        fn when_install_advice_is_read_then_it_names_the_homebrew_cask() {
            assert!(install_advice(Delivery::AppUpdater).contains(&format!("`{BREW_INSTALL}`")));
        }

        mod when_newest_release_advice_is_read {
            use super::*;

            fn act() -> String {
                newest_release_advice(Delivery::AppUpdater)
            }

            #[test]
            fn then_it_names_orcnotes_update() {
                assert!(act().contains("`orcnotes update`"), "{}", act());
            }

            #[test]
            fn then_it_names_the_homebrew_cask() {
                assert!(act().contains(&format!("`{BREW_INSTALL}`")), "{}", act());
            }

            #[test]
            fn then_it_does_not_advise_task_install() {
                assert!(!act().contains("task install"), "{}", act());
            }
        }
    }

    mod given_the_system_package_manager_on_arch {
        use super::*;

        mod when_install_advice_is_read {
            use super::*;

            fn act() -> String {
                linux_install_advice(LinuxFamily::Arch)
            }

            #[test]
            fn then_it_names_the_package() {
                assert!(act().contains(&format!("`{PACKAGE}`")), "{}", act());
            }

            #[test]
            fn then_it_lists_the_package_commands() {
                assert!(
                    act().contains(&listed(LinuxFamily::Arch.update_commands())),
                    "{}",
                    act()
                );
            }
        }

        mod when_newest_release_advice_is_read {
            use super::*;

            fn act() -> String {
                linux_newest_release_advice(LinuxFamily::Arch)
            }

            #[test]
            fn then_it_lists_the_package_commands() {
                assert!(
                    act().contains(&listed(LinuxFamily::Arch.update_commands())),
                    "{}",
                    act()
                );
            }

            #[test]
            fn then_it_does_not_advise_task_install() {
                assert!(!act().contains("task install"), "{}", act());
            }
        }
    }

    #[test]
    fn given_three_commands_when_they_are_listed_then_the_last_follows_then() {
        assert_eq!(listed(&["a", "b", "c"]), "`a`, `b`, then `c`");
    }
}

// Which family of Linux system the advice is for, from its os-release file
// (release-deb-rpm FR-007, AC-006). The commands install a system package,
// which only the user can do, so they're pinned here, not run.
#[cfg(test)]
mod linux_family {
    use super::*;

    mod given_an_os_release_file {
        use super::*;

        #[test]
        fn when_its_id_is_arch_then_the_family_is_arch() {
            assert_eq!(linux_family_from("ID=arch\n"), LinuxFamily::Arch);
        }

        #[test]
        fn when_it_is_like_arch_as_omarchy_is_then_the_family_is_arch() {
            assert_eq!(
                linux_family_from("NAME=\"Omarchy\"\nID=omarchy\nID_LIKE=arch\n"),
                LinuxFamily::Arch
            );
        }

        #[test]
        fn when_its_id_is_debian_then_the_family_is_debian() {
            assert_eq!(linux_family_from("ID=debian\n"), LinuxFamily::Debian);
        }

        #[test]
        fn when_its_id_is_ubuntu_then_the_family_is_debian() {
            assert_eq!(
                linux_family_from("ID=ubuntu\nID_LIKE=debian\n"),
                LinuxFamily::Debian
            );
        }

        #[test]
        fn when_it_is_like_ubuntu_and_debian_as_mint_is_then_the_family_is_debian() {
            assert_eq!(
                linux_family_from("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"),
                LinuxFamily::Debian
            );
        }

        #[test]
        fn when_its_id_is_fedora_then_the_family_is_fedora() {
            assert_eq!(linux_family_from("ID=fedora\n"), LinuxFamily::Fedora);
        }

        #[test]
        fn when_it_is_like_rhel_as_almalinux_is_then_the_family_is_rhel() {
            assert_eq!(
                linux_family_from("ID=\"almalinux\"\nID_LIKE=\"rhel centos fedora\"\n"),
                LinuxFamily::Rhel
            );
        }

        #[test]
        fn when_its_id_is_rhel_then_the_family_is_rhel() {
            assert_eq!(
                linux_family_from("ID=\"rhel\"\nID_LIKE=\"fedora\"\n"),
                LinuxFamily::Rhel
            );
        }

        #[test]
        fn when_its_values_are_single_quoted_then_they_are_read() {
            assert_eq!(linux_family_from("ID='debian'\n"), LinuxFamily::Debian);
        }

        #[test]
        fn when_it_names_no_known_family_then_the_family_is_other() {
            assert_eq!(
                linux_family_from("ID=opensuse-tumbleweed\nID_LIKE=\"opensuse suse\"\n"),
                LinuxFamily::Other
            );
        }

        #[test]
        fn when_a_key_only_ends_in_id_then_it_is_not_read_as_the_id() {
            assert_eq!(
                linux_family_from("VERSION_ID=debian\nID=gentoo\n"),
                LinuxFamily::Other
            );
        }
    }

    mod given_the_os_release_files {
        use super::*;

        #[test]
        fn when_the_first_is_missing_then_the_next_is_read() {
            let dir = tempfile::tempdir().unwrap();
            let fallback = dir.path().join("os-release");
            std::fs::write(&fallback, "ID=fedora\n").unwrap();
            assert_eq!(
                linux_family_in(&[&dir.path().join("missing"), &fallback]),
                LinuxFamily::Fedora
            );
        }

        #[test]
        fn when_the_system_is_booted_from_ostree_as_fedora_atomic_is_then_the_family_is_other() {
            let dir = tempfile::tempdir().unwrap();
            let os_release = dir.path().join("os-release");
            std::fs::write(&os_release, "ID=fedora\nVARIANT_ID=silverblue\n").unwrap();
            let booted = dir.path().join("ostree-booted");
            std::fs::write(&booted, "").unwrap();
            assert_eq!(linux_family_on(&[&os_release], &booted), LinuxFamily::Other);
        }

        #[test]
        fn when_the_system_isn_t_booted_from_ostree_then_the_family_is_the_os_release_file_s() {
            let dir = tempfile::tempdir().unwrap();
            let os_release = dir.path().join("os-release");
            std::fs::write(&os_release, "ID=fedora\n").unwrap();
            assert_eq!(
                linux_family_on(&[&os_release], &dir.path().join("ostree-booted")),
                LinuxFamily::Fedora
            );
        }

        #[test]
        fn when_a_test_pins_only_the_os_release_file_then_no_ostree_marker_is_checked() {
            assert_eq!(
                ostree_marker(Some(std::ffi::OsStr::new("/tmp/os-release")), None),
                None
            );
        }

        #[test]
        fn when_a_test_names_an_ostree_marker_then_that_file_is_checked() {
            assert_eq!(
                ostree_marker(
                    Some(std::ffi::OsStr::new("/tmp/os-release")),
                    Some(std::ffi::OsStr::new("/tmp/ostree-booted"))
                ),
                Some(std::path::PathBuf::from("/tmp/ostree-booted"))
            );
        }

        #[test]
        fn when_no_test_file_is_set_then_the_system_s_ostree_marker_is_checked() {
            assert_eq!(
                ostree_marker(None, None),
                Some(std::path::PathBuf::from(OSTREE_BOOTED))
            );
        }

        #[test]
        fn when_none_can_be_read_then_the_family_is_other() {
            let dir = tempfile::tempdir().unwrap();
            assert_eq!(
                linux_family_in(&[&dir.path().join("missing")]),
                LinuxFamily::Other
            );
        }
    }

    #[test]
    fn given_the_debian_family_when_its_commands_are_read_then_they_download_and_install_the_newest_deb()
     {
        assert_eq!(
            LinuxFamily::Debian.update_commands(),
            [
                "cd \"$(mktemp -d)\"",
                "wget https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_amd64.deb",
                "sudo apt install ./orc-notes_amd64.deb",
            ]
        );
    }

    #[test]
    fn given_the_fedora_family_when_its_commands_are_read_then_dnf_installs_the_newest_rpm() {
        assert_eq!(
            LinuxFamily::Fedora.update_commands(),
            [
                "sudo dnf install https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes.x86_64.rpm"
            ]
        );
    }

    #[test]
    fn given_the_rhel_family_when_its_commands_are_read_then_they_are_fedora_s() {
        assert_eq!(
            LinuxFamily::Rhel.update_commands(),
            LinuxFamily::Fedora.update_commands()
        );
    }

    #[test]
    fn given_another_family_when_its_commands_are_read_then_they_open_the_newest_release() {
        assert_eq!(
            LinuxFamily::Other.update_commands(),
            ["xdg-open https://github.com/Hexsis-LLC/orc-notes/releases/latest"]
        );
    }

    #[test]
    fn given_the_arch_family_when_its_commands_are_read_then_they_are_the_arch_packages() {
        assert_eq!(
            LinuxFamily::Arch.update_commands(),
            package_update_commands(ON_AUR)
        );
    }

    #[test]
    fn given_the_debian_family_when_install_advice_is_read_then_it_names_the_orc_notes_package_and_its_commands()
     {
        assert_eq!(
            linux_install_advice(LinuxFamily::Debian),
            format!(
                "install the `orc-notes` package with {}",
                listed(LinuxFamily::Debian.update_commands())
            )
        );
    }

    #[test]
    fn given_the_fedora_family_when_newest_release_advice_is_read_then_it_names_the_newest_orc_notes_package()
     {
        assert_eq!(
            linux_newest_release_advice(LinuxFamily::Fedora),
            format!(
                "install the newest `orc-notes` package with {}",
                listed(LinuxFamily::Fedora.update_commands())
            )
        );
    }

    #[test]
    fn given_another_family_when_install_advice_is_read_then_it_opens_the_release_page_and_names_the_systems_with_packages()
     {
        assert_eq!(
            linux_install_advice(LinuxFamily::Other),
            "download the newest Orc Notes package for this system from the release page that `xdg-open https://github.com/Hexsis-LLC/orc-notes/releases/latest` opens; Orc Notes makes packages for Arch Linux, Debian and Ubuntu, and Fedora and RHEL, not Fedora's Atomic variants"
        );
    }

    #[test]
    fn given_the_release_file_names_then_the_download_urls_end_in_them() {
        assert_eq!(
            (DEB_URL.ends_with(DEB_FILE), RPM_URL.ends_with(RPM_FILE)),
            (true, true)
        );
    }
}

// How each platform gets updates, and the commands that update the Linux
// package (release-arch-linux FR-006).
#[cfg(test)]
mod delivery {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn given_linux_then_the_system_package_manager_delivers_updates() {
        assert_eq!(DELIVERY, Delivery::PackageManager);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn given_macos_then_the_apps_updater_delivers_updates() {
        assert_eq!(DELIVERY, Delivery::AppUpdater);
    }

    #[cfg(windows)]
    #[test]
    fn given_windows_then_the_installer_delivers_updates() {
        assert_eq!(DELIVERY, Delivery::Installer);
    }

    #[test]
    fn given_the_package_on_the_aur_when_its_update_commands_are_read_then_they_upgrade_it_with_yay()
     {
        assert_eq!(package_update_commands(true), ["yay -Syu orc-notes-bin"]);
    }

    mod given_the_package_not_yet_on_the_aur {
        use super::*;

        fn act() -> &'static [&'static str] {
            package_update_commands(false)
        }

        #[test]
        fn when_its_update_commands_are_read_then_they_clone_the_repository() {
            assert!(act().iter().any(|command| command.contains(REPOSITORY_URL)));
        }

        #[test]
        fn when_its_update_commands_are_read_then_the_last_builds_and_installs_the_pkgbuild() {
            assert_eq!(act().last(), Some(&"makepkg -si"));
        }
    }
}

// Where the app's updater runs the newest installer, it checks and updates as
// macOS's does (windows-updater FR-001).
#[cfg(test)]
mod installer {
    use super::*;
    use std::cell::Cell;

    /// A release source that counts how often it's asked.
    struct Counting(Cell<usize>);

    impl ReleaseSource for Counting {
        fn latest(&self) -> Result<Release> {
            self.0.set(self.0.get() + 1);
            Ok(Release {
                version: "99.0.0".to_owned(),
            })
        }
    }

    mod given_installer_delivery_when_a_check_is_asked_for_by_hand {
        use super::*;

        fn act() -> (Check, usize) {
            let dir = tempfile::tempdir().unwrap();
            let source = Counting(Cell::new(0));
            let outcome = check_delivered(
                Delivery::Installer,
                &settings_path(dir.path()),
                &source,
                "0.3.0",
                true,
                OffsetDateTime::now_utc(),
            )
            .unwrap();
            (outcome, source.0.get())
        }

        #[test]
        fn then_the_source_is_asked_once() {
            assert_eq!(act().1, 1);
        }

        #[test]
        fn then_it_finds_the_newer_release() {
            assert_eq!(
                act().0,
                Check::Checked {
                    availability: availability("0.3.0", Some("99.0.0"))
                }
            );
        }
    }

    mod given_installer_delivery_when_the_status_is_read {
        use super::*;

        fn act() -> Status {
            let dir = tempfile::tempdir().unwrap();
            status_delivered(Delivery::Installer, &settings_path(dir.path()), "0.3.0").unwrap()
        }

        #[test]
        fn then_the_app_can_update_itself() {
            let status = act();
            assert_eq!((status.enabled, status.reason), (true, None));
        }

        #[test]
        fn then_it_lists_no_package_commands() {
            assert!(act().package_update_commands.is_empty());
        }
    }
}

// Where the system package manager delivers updates, nothing is checked and
// the status says why, with the commands (release-arch-linux FR-006).
#[cfg(test)]
mod package_manager {
    use super::*;
    use std::cell::Cell;

    /// A release source that counts how often it's asked.
    struct Counting(Cell<usize>);

    impl ReleaseSource for Counting {
        fn latest(&self) -> Result<Release> {
            self.0.set(self.0.get() + 1);
            Ok(Release {
                version: "99.0.0".to_owned(),
            })
        }
    }

    mod given_package_manager_delivery_when_a_check_is_asked_for_by_hand {
        use super::*;

        fn act() -> (Check, usize) {
            let dir = tempfile::tempdir().unwrap();
            let source = Counting(Cell::new(0));
            let outcome = check_delivered(
                Delivery::PackageManager,
                &settings_path(dir.path()),
                &source,
                "0.3.0",
                true,
                OffsetDateTime::now_utc(),
            )
            .unwrap();
            (outcome, source.0.get())
        }

        #[test]
        fn then_no_source_is_asked() {
            assert_eq!(act().1, 0);
        }

        #[test]
        fn then_it_is_disabled_with_the_package_manager_s_reason() {
            assert_eq!(
                act().0,
                Check::Disabled {
                    reason: PACKAGE_MANAGER_REASON
                }
            );
        }
    }

    mod given_package_manager_delivery_when_the_status_is_read {
        use super::*;

        fn act() -> Status {
            let dir = tempfile::tempdir().unwrap();
            status_delivered(
                Delivery::PackageManager,
                &settings_path(dir.path()),
                "0.3.0",
            )
            .unwrap()
        }

        #[test]
        fn then_the_app_cannot_update_itself_and_says_why() {
            let status = act();
            assert_eq!(
                (status.enabled, status.reason),
                (false, Some(PACKAGE_MANAGER_REASON))
            );
        }

        #[test]
        fn then_it_lists_the_commands_that_update_the_package() {
            assert_eq!(act().package_update_commands, update_commands());
        }
    }

    #[test]
    fn given_a_fedora_system_when_the_status_is_read_then_it_lists_the_rpms_command() {
        let dir = tempfile::tempdir().unwrap();
        let status = status_on(
            Delivery::PackageManager,
            LinuxFamily::Fedora,
            &settings_path(dir.path()),
            "0.3.0",
        )
        .unwrap();
        assert_eq!(
            status.package_update_commands,
            LinuxFamily::Fedora.update_commands()
        );
    }

    #[test]
    fn given_a_debian_system_when_the_status_is_read_then_it_lists_the_deb_s_commands() {
        let dir = tempfile::tempdir().unwrap();
        let status = status_on(
            Delivery::PackageManager,
            LinuxFamily::Debian,
            &settings_path(dir.path()),
            "0.3.0",
        )
        .unwrap();
        assert_eq!(
            status.package_update_commands,
            LinuxFamily::Debian.update_commands()
        );
    }

    #[test]
    fn given_app_updater_delivery_when_the_status_is_read_then_it_lists_no_package_commands() {
        let dir = tempfile::tempdir().unwrap();
        let status =
            status_delivered(Delivery::AppUpdater, &settings_path(dir.path()), "0.3.0").unwrap();
        assert!(status.package_update_commands.is_empty());
    }
}
