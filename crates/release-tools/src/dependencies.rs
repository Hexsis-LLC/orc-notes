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

/// glibc's version names that aren't numbered, each with the release that
/// first shipped it: `GLIBC_ABI_DT_RELR` came in 2.36; the x86 TLS and PLT
/// markers were added after 2.42 (glibc bugs 33129, 33212, and 33221), so
/// 2.43 is the first release that has them everywhere, though some
/// distributions backported or reverted them.
pub const ABI_MARKERS: [(&str, (u32, u32)); 4] = [
    ("GLIBC_ABI_DT_RELR", (2, 36)),
    ("GLIBC_ABI_DT_X86_64_PLT", (2, 43)),
    ("GLIBC_ABI_GNU2_TLS", (2, 43)),
    ("GLIBC_ABI_GNU_TLS", (2, 43)),
];

/// Where [`ABI_MARKERS`] is, for a refusal's advice.
const MARKERS_FILE: &str = "crates/release-tools/src/dependencies.rs";

/// What a version name says about glibc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Glibc {
    /// Not a glibc version name.
    Other,
    /// The glibc release that introduced it.
    Version((u32, u32)),
    /// A glibc name the build can't place, such as `GLIBC_PRIVATE`.
    Unplaced,
}

/// What the version name `name` says about glibc: `GLIBC_x.y`, or one of
/// [`ABI_MARKERS`], or a `GLIBC_` name the build can't place.
fn glibc(name: &str) -> Glibc {
    let Some(rest) = name.strip_prefix("GLIBC_") else {
        return Glibc::Other;
    };
    if let Some((_, version)) = ABI_MARKERS.iter().find(|(marker, _)| *marker == name) {
        return Glibc::Version(*version);
    }
    let numbered = rest.split_once('.').and_then(|(major, minor)| {
        let minor = minor.split('.').next()?;
        Some((major.parse().ok()?, minor.parse().ok()?))
    });
    numbered.map_or(Glibc::Unplaced, Glibc::Version)
}

/// The glibc release each strong glibc requirement needs.
fn strong_glibc<'a>(
    binaries: &'a [Binary<'a>],
) -> impl Iterator<Item = (&'a Binary<'a>, &'a crate::elf::VersionNeed, Glibc)> {
    binaries.iter().flat_map(|binary| {
        binary
            .needs
            .versions
            .iter()
            .filter(|need| !need.weak)
            .map(move |need| (binary, need, glibc(&need.name)))
    })
}

/// The newest glibc version the binaries require, counting only strong
/// requirements it can place, or none.
pub fn newest_glibc(binaries: &[Binary]) -> Option<(u32, u32)> {
    strong_glibc(binaries)
        .filter_map(|(_, _, glibc)| match glibc {
            Glibc::Version(version) => Some(version),
            _ => None,
        })
        .max()
}

/// Refuses binaries that strongly require a glibc name the build can't
/// place, naming each and the table to extend, then any that require a
/// glibc newer than [`GLIBC_FLOOR`], naming each.
pub fn check_glibc_floor(binaries: &[Binary]) -> Result<()> {
    let unplaced: Vec<String> = strong_glibc(binaries)
        .filter(|(_, _, glibc)| *glibc == Glibc::Unplaced)
        .map(|(binary, need, _)| {
            format!("{} requires {} from {}", binary.name, need.name, need.file)
        })
        .collect();
    if !unplaced.is_empty() {
        return Err(Error::new(format!(
            "{}, a glibc version name the build can't place against the floor; add it, with the glibc release that first shipped it, to ABI_MARKERS in {MARKERS_FILE} in a reviewed pull request",
            unplaced.join("; ")
        )));
    }
    let too_new: Vec<String> = strong_glibc(binaries)
        .filter(|(_, _, glibc)| matches!(glibc, Glibc::Version(v) if *v > GLIBC_FLOOR))
        .map(|(binary, need, _)| {
            format!("{} requires {} from {}", binary.name, need.name, need.file)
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
