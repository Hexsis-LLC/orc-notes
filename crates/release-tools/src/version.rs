//! The release version: a tag names exactly the version the workspace builds.

use crate::{Error, Result};

/// Checks that `version` is a plain `MAJOR.MINOR.PATCH` version, each part a
/// number without leading zeros. Releases carry no pre-release or build
/// suffix, so the updater and Homebrew compare them the same way.
pub fn parse(version: &str) -> Result<(u64, u64, u64)> {
    let invalid = || {
        Error::new(format!(
            "`{version}` isn't a release version: write MAJOR.MINOR.PATCH, such as 0.3.0"
        ))
    };
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() != 3 {
        return Err(invalid());
    }
    let mut numbers = [0u64; 3];
    for (slot, part) in numbers.iter_mut().zip(&parts) {
        let digits_only = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        let leading_zero = part.len() > 1 && part.starts_with('0');
        if !digits_only || leading_zero {
            return Err(invalid());
        }
        *slot = part.parse().map_err(|_| invalid())?;
    }
    Ok((numbers[0], numbers[1], numbers[2]))
}

/// Checks that the release tag is `v` followed by `version`, the workspace
/// version, so a release can't ship a bundle that reports another version.
pub fn check_tag(tag: &str, version: &str) -> Result<()> {
    parse(version)?;
    let Some(tagged) = tag.strip_prefix('v') else {
        return Err(Error::new(format!(
            "the tag `{tag}` doesn't start with `v`; release tags are `v{version}`"
        )));
    };
    if tagged != version {
        return Err(Error::new(format!(
            "the tag `{tag}` doesn't match the workspace version {version}: set `version` in the root Cargo.toml to {tagged} and tag that commit, or tag this commit `v{version}`"
        )));
    }
    Ok(())
}
