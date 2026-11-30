//! The AUR package `orc-notes-bin`: its PKGBUILD and `.SRCINFO`, rendered from
//! `packaging/aur/PKGBUILD.in` and `packaging/aur/SRCINFO.in`
//! (release-arch-linux FR-012, ADR 0014).
//!
//! Each template holds exactly two placeholders, `{{version}}` and
//! `{{sha256}}`; everything else changes only by editing the templates in a
//! reviewed pull request. A test checks the rendered `.SRCINFO` is what
//! `makepkg --printsrcinfo` makes of the rendered PKGBUILD, so the two never
//! drift.

use crate::{Error, Result, cask, version};

/// The placeholders a template must hold, each at least once.
pub const PLACEHOLDERS: [&str; 2] = ["{{version}}", "{{sha256}}"];

/// Renders the PKGBUILD for `version` and the tarball's `sha256`.
pub fn render_pkgbuild(template: &str, version: &str, sha256: &str) -> Result<String> {
    render("PKGBUILD", template, version, sha256)
}

/// Renders the `.SRCINFO` for `version` and the tarball's `sha256`.
pub fn render_srcinfo(template: &str, version: &str, sha256: &str) -> Result<String> {
    render(".SRCINFO", template, version, sha256)
}

/// Refuses a template that lacks either placeholder or holds any other
/// `{{…}}`, so a typo in a template can't reach the AUR.
fn render(what: &str, template: &str, version: &str, sha256: &str) -> Result<String> {
    version::parse(version)?;
    cask::check_sha256(sha256)?;
    for placeholder in PLACEHOLDERS {
        if !template.contains(placeholder) {
            return Err(Error::new(format!(
                "the {what} template has no `{placeholder}`; it must hold both {}",
                PLACEHOLDERS.join(" and ")
            )));
        }
    }
    let rendered = template
        .replace("{{version}}", version)
        .replace("{{sha256}}", sha256);
    if let Some(start) = rendered.find("{{") {
        let unknown = rendered[start..]
            .split_inclusive("}}")
            .next()
            .unwrap_or("{{");
        return Err(Error::new(format!(
            "the {what} template holds `{unknown}`, which isn't a placeholder; only {} are",
            PLACEHOLDERS.join(" and ")
        )));
    }
    Ok(rendered)
}
