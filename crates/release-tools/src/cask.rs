//! The Homebrew cask, rendered from `packaging/homebrew/orc-notes.rb.in`.
//!
//! The template holds exactly two placeholders, `{{version}}` and
//! `{{sha256}}`; everything else in the cask changes only by editing the
//! template in a reviewed pull request.

use crate::{Error, Result, version};

/// The placeholders a template must hold, each at least once.
pub const PLACEHOLDERS: [&str; 2] = ["{{version}}", "{{sha256}}"];

/// Checks that `sha256` is a SHA-256 digest as Homebrew writes it: 64
/// lowercase hexadecimal characters.
pub fn check_sha256(sha256: &str) -> Result<()> {
    let hex = sha256.len() == 64
        && sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if hex {
        Ok(())
    } else {
        Err(Error::new(format!(
            "`{sha256}` isn't a SHA-256 digest: give the 64 lowercase hexadecimal characters `shasum -a 256` prints"
        )))
    }
}

/// Renders the cask for `version` and the archive's `sha256`.
///
/// Refuses a template that lacks either placeholder or holds any other
/// `{{…}}`, so a typo in the template can't reach the tap.
pub fn render(template: &str, version: &str, sha256: &str) -> Result<String> {
    version::parse(version)?;
    check_sha256(sha256)?;
    for placeholder in PLACEHOLDERS {
        if !template.contains(placeholder) {
            return Err(Error::new(format!(
                "the cask template has no `{placeholder}`; it must hold both {}",
                PLACEHOLDERS.join(" and ")
            )));
        }
    }
    let rendered = template
        .replace("{{version}}", version)
        .replace("{{sha256}}", sha256);
    if let Some(start) = rendered.find("{{") {
        let unknown: String = rendered[start..]
            .split_inclusive("}}")
            .next()
            .unwrap_or("{{")
            .to_string();
        return Err(Error::new(format!(
            "the cask template holds `{unknown}`, which isn't a placeholder; only {} are",
            PLACEHOLDERS.join(" and ")
        )));
    }
    Ok(rendered)
}
