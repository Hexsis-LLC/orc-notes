//! The `.deb`'s and the `.rpm`'s dependencies, proved from what the release's
//! binaries need (release-deb-rpm FR-004, FR-005, ADR 0020).
//!
//! The `.rpm` requires each linked library by its soname and each symbol
//! version the binaries require, as rpm's own dependency generator does. The
//! `.deb` depends on the packages `packaging/deb/shlibs` maps each linked
//! soname to, refusing a soname it doesn't map and an entry no binary links.
//! Both refuse binaries that require a glibc newer than the oldest supported
//! system's. Weak version requirements are left out: an older library still
//! loads a binary whose every reference to a version is weak.

use crate::elf::Needs;
use crate::{Error, Result};

/// The oldest glibc the packages support: Ubuntu 22.04's.
pub const GLIBC_FLOOR: (u32, u32) = (2, 35);

/// What both packages need at run time without linking it: `xdg-utils`
/// opens links and folders, and `hicolor-icon-theme` holds the icon folders.
pub const REVIEWED_EXTRAS: [&str; 2] = ["xdg-utils", "hicolor-icon-theme"];

/// The soname table, for a refusal's advice.
pub const SHLIBS_FILE: &str = "packaging/deb/shlibs";

/// A binary, by its name in the package, and what it needs.
pub struct Binary<'a> {
    pub name: &'a str,
    pub needs: &'a Needs,
}

/// The `(major, minor)` of a `GLIBC_x.y` version name, if it is one.
fn glibc_version(name: &str) -> Option<(u32, u32)> {
    let (major, minor) = name.strip_prefix("GLIBC_")?.split_once('.')?;
    let minor = minor.split('.').next()?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// The newest glibc version the binaries require, counting only strong
/// requirements, or none.
pub fn newest_glibc(binaries: &[Binary]) -> Option<(u32, u32)> {
    binaries
        .iter()
        .flat_map(|binary| &binary.needs.versions)
        .filter(|need| !need.weak)
        .filter_map(|need| glibc_version(&need.name))
        .max()
}

/// Refuses binaries that require a glibc symbol version newer than
/// [`GLIBC_FLOOR`], naming each.
pub fn check_glibc_floor(binaries: &[Binary]) -> Result<()> {
    let too_new: Vec<String> = binaries
        .iter()
        .flat_map(|binary| {
            binary
                .needs
                .versions
                .iter()
                .filter(|need| !need.weak)
                .filter(|need| glibc_version(&need.name).is_some_and(|v| v > GLIBC_FLOOR))
                .map(move |need| {
                    format!("{} requires {} from {}", binary.name, need.name, need.file)
                })
        })
        .collect();
    if too_new.is_empty() {
        return Ok(());
    }
    Err(Error::new(format!(
        "{}, newer than glibc {}.{}, the oldest the packages support (Ubuntu 22.04's), so they wouldn't run there; build the release on a system whose glibc is {}.{} or older, or raise the floor in docs/adr/0020-deb-and-rpm-packages.md in a reviewed pull request",
        too_new.join("; "),
        GLIBC_FLOOR.0,
        GLIBC_FLOOR.1,
        GLIBC_FLOOR.0,
        GLIBC_FLOOR.1,
    )))
}

/// Every soname the binaries link, sorted, each once.
fn sonames(binaries: &[Binary]) -> Vec<String> {
    let mut sonames: Vec<String> = binaries
        .iter()
        .flat_map(|binary| binary.needs.sonames.iter().cloned())
        .collect();
    sonames.sort();
    sonames.dedup();
    sonames
}

/// The `.rpm`'s requirements: each linked soname, each strong symbol
/// version, then the reviewed extras, as `rpm` capabilities, sorted and
/// each once.
pub fn rpm_requires(binaries: &[Binary]) -> Vec<String> {
    let mut requires: Vec<String> = sonames(binaries)
        .into_iter()
        .map(|soname| format!("{soname}()(64bit)"))
        .collect();
    requires.extend(
        binaries
            .iter()
            .flat_map(|binary| &binary.needs.versions)
            .filter(|need| !need.weak)
            .map(|need| format!("{}({})(64bit)", need.file, need.name)),
    );
    requires.sort();
    requires.dedup();
    requires.extend(REVIEWED_EXTRAS.iter().map(|extra| (*extra).to_owned()));
    requires
}

/// The `.deb`'s `Depends` before the reviewed extras, which its control
/// template adds: the package each linked soname maps to in the table
/// `shlibs`, in the table's order and each once, with `libc6` given the
/// newest glibc version the binaries require.
pub fn deb_depends(binaries: &[Binary], shlibs: &str) -> Result<String> {
    let table: Vec<(&str, &str)> = shlibs
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            line.split_once('\t')
                .map(|(soname, dependency)| (soname.trim(), dependency.trim()))
                .ok_or_else(|| {
                    Error::new(format!(
                        "{SHLIBS_FILE} has the line \"{line}\", which isn't a soname, a tab, and a dependency"
                    ))
                })
        })
        .collect::<Result<_>>()?;
    let linked = sonames(binaries);
    let unmapped: Vec<&str> = linked
        .iter()
        .map(String::as_str)
        .filter(|soname| !table.iter().any(|(mapped, _)| mapped == soname))
        .collect();
    if !unmapped.is_empty() {
        return Err(Error::new(format!(
            "the binaries link {}, which {SHLIBS_FILE} doesn't map to a Debian package; add a line for each in a reviewed pull request",
            unmapped.join(", ")
        )));
    }
    let stale: Vec<&str> = table
        .iter()
        .map(|(soname, _)| *soname)
        .filter(|soname| !linked.iter().any(|linked| linked == soname))
        .collect();
    if !stale.is_empty() {
        return Err(Error::new(format!(
            "{SHLIBS_FILE} maps {}, which no binary links; remove those lines in a reviewed pull request",
            stale.join(", ")
        )));
    }
    let glibc = newest_glibc(binaries);
    let mut depends: Vec<String> = Vec::new();
    for (_, dependency) in &table {
        let dependency = match (*dependency, glibc) {
            ("libc6", Some((major, minor))) => format!("libc6 (>= {major}.{minor})"),
            (other, _) => other.to_owned(),
        };
        if !depends.contains(&dependency) {
            depends.push(dependency);
        }
    }
    Ok(depends.join(", "))
}
