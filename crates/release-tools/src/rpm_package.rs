//! The `.rpm`, written with the `rpm` crate so the Arch build machine needs no
//! `rpmbuild` (release-deb-rpm FR-002, ADR 0020).
//!
//! The package and every file are timed at `mtime`, the commit's time, with
//! a fixed build host, so one commit gives the same bytes. No scriptlet is
//! included: Fedora's file triggers refresh the desktop, MIME, and icon
//! caches.

use crate::linux_package::{
    DESCRIPTION, Format, HOMEPAGE, MAINTAINER, NAME, SUMMARY, VENDOR, read_staged,
};
use crate::{Error, Result, version};
use std::path::Path;

/// The licence's folder, which the `.rpm` owns so removing it leaves no
/// empty folder behind, as Fedora's packaging guidelines ask
/// (release-deb-rpm FR-003).
pub const LICENSE_DIR: &str = "/usr/share/licenses/orc-notes";

/// The build host every release's `.rpm` names, in place of the machine's
/// own name, so the package is reproducible and says nothing about the
/// machine that built it.
pub const BUILD_HOST: &str = "orc-notes-release";

/// The `.rpm` of the files staged in `stage`, for `version` and `release`,
/// requiring `requires`, timed at `mtime`.
pub fn build(
    stage: &Path,
    version_text: &str,
    release: u32,
    requires: &[String],
    mtime: u64,
) -> Result<Vec<u8>> {
    version::parse(version_text)?;
    let files = read_staged(stage, Format::Rpm)?;
    let mtime = u32::try_from(mtime)
        .map_err(|_| Error::new(format!("the time {mtime} is past what an .rpm can hold")))?;
    let config = rpm::BuildConfig::v4()
        .compression(rpm::CompressionType::Gzip)
        .source_date(mtime);
    let mut builder = rpm::PackageBuilder::new(NAME, version_text, "MIT", "x86_64", SUMMARY);
    builder
        .using_config(config)
        .release(release.to_string())
        .url(HOMEPAGE)
        .vendor(VENDOR)
        .packager(MAINTAINER)
        .description(DESCRIPTION)
        .build_host(BUILD_HOST);
    for (file, bytes) in files {
        let mut options = rpm::FileOptions::new(file.dest.clone()).permissions(file.mode as u16);
        if file.license {
            options = options.license();
        }
        builder
            .with_file_contents(bytes, options)
            .map_err(|error| Error::new(format!("can't add {} to the .rpm: {error}", file.dest)))?;
    }
    builder
        .with_dir_entry(rpm::FileOptions::dir(LICENSE_DIR))
        .map_err(|error| Error::new(format!("can't add {LICENSE_DIR} to the .rpm: {error}")))?;
    for requirement in requires {
        builder.requires(rpm::Dependency::any(requirement.as_str()));
    }
    let package = builder
        .build()
        .map_err(|error| Error::new(format!("can't build the .rpm: {error}")))?;
    let mut out = Vec::new();
    package
        .write(&mut out)
        .map_err(|error| Error::new(format!("can't write the .rpm: {error}")))?;
    Ok(out)
}

/// A file the `.rpm` installs, as read back from it.
pub struct PackagedFile {
    pub path: String,
    pub permissions: u16,
    pub user: String,
    pub group: String,
    pub license: bool,
    /// Whether it is a folder the package owns, with no bytes.
    pub is_dir: bool,
    pub bytes: Vec<u8>,
}

/// The package `rpm` parsed, refusing one that isn't an `.rpm`.
pub fn parse(rpm: &[u8]) -> Result<rpm::Package> {
    rpm::Package::parse(&mut std::io::Cursor::new(rpm))
        .map_err(|error| Error::new(format!("can't read the .rpm: {error}")))
}

/// Each file and folder the `.rpm` `rpm` installs, with its bytes.
pub fn files(rpm: &[u8]) -> Result<Vec<PackagedFile>> {
    let package = parse(rpm)?;
    let refuse = |error: rpm::Error| Error::new(format!("can't read the .rpm's files: {error}"));
    package
        .files()
        .map_err(refuse)?
        .map(|file| {
            let file = file.map_err(refuse)?;
            Ok(PackagedFile {
                path: file.metadata.path().display().to_string(),
                permissions: file.metadata.permissions(),
                user: file.metadata.user().to_owned(),
                group: file.metadata.group().to_owned(),
                license: file.metadata.flags().contains(rpm::FileFlags::LICENSE),
                is_dir: file.metadata.file_type() == rpm::FileType::Dir,
                bytes: file.into_content().unwrap_or_default(),
            })
        })
        .collect()
}
