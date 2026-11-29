//! The updater manifest, `latest.json`, that the app's updater reads from the
//! latest GitHub Release (Tauri's static JSON format).
//!
//! The release builds one universal app, so every macOS platform key the
//! updater may look up points at the same archive and signature.

use crate::{Error, Result, version};
use serde_json::{Map, Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// The platform keys the manifest lists, all for the one universal archive.
/// The updater looks up `<os>-<arch>-<bundle>` first and falls back to
/// `<os>-<arch>`, so both forms are listed for Apple silicon and Intel.
pub const PLATFORMS: [&str; 4] = [
    "darwin-aarch64",
    "darwin-x86_64",
    "darwin-aarch64-app",
    "darwin-x86_64-app",
];

/// What one release's manifest says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release<'a> {
    /// The release version, `MAJOR.MINOR.PATCH`.
    pub version: &'a str,
    /// The release notes the app shows.
    pub notes: &'a str,
    /// When the release was published, RFC 3339 in UTC.
    pub pub_date: &'a str,
    /// The `https://` URL of the universal `.app.tar.gz` archive.
    pub url: &'a str,
    /// The contents of the archive's `.sig` file.
    pub signature: &'a str,
}

/// Renders the manifest as pretty-printed JSON with a trailing newline.
pub fn render(release: &Release<'_>) -> Result<String> {
    version::parse(release.version)?;
    let date = OffsetDateTime::parse(release.pub_date, &Rfc3339).map_err(|error| {
        Error::new(format!(
            "`{}` isn't an RFC 3339 time ({error}); write it as 2026-11-29T12:00:00Z",
            release.pub_date
        ))
    })?;
    if !date.offset().is_utc() {
        return Err(Error::new(format!(
            "`{}` isn't in UTC; write it with a `Z` offset",
            release.pub_date
        )));
    }
    if !release.url.starts_with("https://") || !release.url.ends_with(".app.tar.gz") {
        return Err(Error::new(format!(
            "`{}` isn't an https URL of an `.app.tar.gz` archive",
            release.url
        )));
    }
    let signature = release.signature.trim();
    if signature.is_empty() || signature.contains(char::is_whitespace) {
        return Err(Error::new(
            "the signature must be the `.sig` file's single line of base64",
        ));
    }
    let mut platforms = Map::new();
    for platform in PLATFORMS {
        platforms.insert(
            platform.to_string(),
            json!({ "signature": signature, "url": release.url }),
        );
    }
    let manifest = json!({
        "version": release.version,
        "notes": release.notes,
        "pub_date": release.pub_date,
        "platforms": Value::Object(platforms),
    });
    let mut text =
        serde_json::to_string_pretty(&manifest).map_err(|error| Error::new(error.to_string()))?;
    text.push('\n');
    Ok(text)
}
