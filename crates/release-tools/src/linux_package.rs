//! What the `.deb` and the `.rpm` install, and where it comes from in the
//! folder `scripts/release/build-linux.sh` stages for the Linux tarball, so
//! the three Linux packages carry the same bytes (release-deb-rpm FR-002,
//! FR-003, ADR 0020).

use crate::elf::{self, Needs};
use crate::{Error, Result};
use std::path::Path;

/// Both packages' name.
pub const NAME: &str = "orc-notes";

/// Both packages' release, the `1` in Debian's `<version>-1`.
pub const RELEASE: &str = "1";

/// Who maintains both packages, as the owner chose on 2026-12-01.
pub const MAINTAINER: &str = "Hexsis Limited <no-reply@hexsis.com>";

/// The `.rpm`'s vendor.
pub const VENDOR: &str = "Hexsis Limited";

/// Both packages' home page.
pub const HOMEPAGE: &str = "https://github.com/Hexsis-LLC/orc-notes";

/// Both packages' one-line summary.
pub const SUMMARY: &str = "Local tracker where orchestrator agents keep their commitments";

/// The `.rpm`'s description, as the `.deb`'s control template gives it.
pub const DESCRIPTION: &str = "Orc Notes is a local desktop app and CLI where orchestrator agents keep track of everything they have committed to, so nothing slips. This package holds the desktop app, orc-notes, and the orcnotes CLI.";

/// The `.deb` each release attaches.
pub const DEB_FILE: &str = "orc-notes_amd64.deb";

/// The `.rpm` each release attaches.
pub const RPM_FILE: &str = "orc-notes.x86_64.rpm";

/// The two binaries, by their names in the staged folder.
pub const BINARIES: [&str; 2] = ["orc-notes", "orcnotes"];

/// Which package format a list of files is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Deb,
    Rpm,
}

/// A file a package installs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageFile {
    /// Its path in the staged folder.
    pub source: &'static str,
    /// Where the package installs it, from the root.
    pub dest: String,
    /// Its permission bits.
    pub mode: u32,
    /// Whether it is the licence.
    pub license: bool,
}

/// The icon sizes the package installs, each from `icons/<size>.png`.
const ICON_SIZES: [&str; 4] = ["32x32", "128x128", "256x256", "512x512"];

/// The files a package of `format` installs: the app and the CLI, the
/// desktop file, the icon at each size, and the licence where the format's
/// distributions keep it.
pub fn files(format: Format) -> Vec<PackageFile> {
    let file = |source, dest: &str, mode, license| PackageFile {
        source,
        dest: dest.to_owned(),
        mode,
        license,
    };
    let mut files = vec![
        file("orc-notes", "/usr/bin/orc-notes", 0o755, false),
        file("orcnotes", "/usr/bin/orcnotes", 0o755, false),
        file(
            "com.hexsis.orcnotes.desktop",
            "/usr/share/applications/com.hexsis.orcnotes.desktop",
            0o644,
            false,
        ),
    ];
    for (size, source) in ICON_SIZES.iter().zip([
        "icons/32x32.png",
        "icons/128x128.png",
        "icons/256x256.png",
        "icons/512x512.png",
    ]) {
        files.push(file(
            source,
            &format!("/usr/share/icons/hicolor/{size}/apps/com.hexsis.orcnotes.png"),
            0o644,
            false,
        ));
    }
    files.push(match format {
        Format::Deb => file("LICENSE", "/usr/share/doc/orc-notes/copyright", 0o644, true),
        Format::Rpm => file(
            "LICENSE",
            "/usr/share/licenses/orc-notes/LICENSE",
            0o644,
            true,
        ),
    });
    files
}

/// Reads each file a package installs from the staged folder `stage`,
/// refusing one that's missing.
pub fn read_staged(stage: &Path, format: Format) -> Result<Vec<(PackageFile, Vec<u8>)>> {
    files(format)
        .into_iter()
        .map(|file| {
            let path = stage.join(file.source);
            let bytes = std::fs::read(&path).map_err(|error| {
                Error::new(format!(
                    "can't read {}, which the package installs: {error}; run scripts/release/build-linux.sh, which stages it",
                    path.display()
                ))
            })?;
            Ok((file, bytes))
        })
        .collect()
}

/// What each staged binary needs, by its name.
pub fn staged_needs(stage: &Path) -> Result<Vec<(&'static str, Needs)>> {
    BINARIES
        .iter()
        .map(|name| {
            let path = stage.join(name);
            let bytes = std::fs::read(&path).map_err(|error| {
                Error::new(format!(
                    "can't read {}: {error}; run scripts/release/build-linux.sh, which stages it",
                    path.display()
                ))
            })?;
            Ok((*name, elf::read(&path.display().to_string(), &bytes)?))
        })
        .collect()
}
