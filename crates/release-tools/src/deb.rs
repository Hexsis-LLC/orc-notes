//! The `.deb`: an `ar` archive of `debian-binary`, `control.tar.gz`, and
//! `data.tar.gz`, as `deb(5)` describes, written here so the Arch build
//! machine needs no `dpkg` (release-deb-rpm FR-002, ADR 0020).
//!
//! Every member and file is owned by root and timed at `mtime`, the
//! commit's time, in a fixed order, so one commit gives the same bytes. No
//! maintainer script is included: Debian's triggers refresh the desktop,
//! MIME, and icon caches.

use crate::linux_package::{Format, PackageFile, read_staged};
use crate::{Error, Result, version};
use flate2::Compression;
use flate2::GzBuilder;
use md5::{Digest, Md5};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;

/// The placeholders the control template must hold, each at least once.
pub const PLACEHOLDERS: [&str; 4] = [
    "{{version}}",
    "{{release}}",
    "{{installed_size}}",
    "{{depends}}",
];

/// The `.deb` of the files staged in `stage`, for `version` and `release`
/// (Debian's `<version>-<release>`), with the control file rendered from
/// `template` with `depends`, every entry timed at `mtime`.
pub fn build(
    stage: &Path,
    version_text: &str,
    release: u32,
    template: &str,
    depends: &str,
    mtime: u64,
) -> Result<Vec<u8>> {
    version::parse(version_text)?;
    let files = read_staged(stage, Format::Deb)?;
    let installed_size: u64 = files
        .iter()
        .map(|(_, bytes)| (bytes.len() as u64).div_ceil(1024))
        .sum();
    let control = render_control(template, version_text, release, installed_size, depends)?;
    let md5sums: String = files
        .iter()
        .map(|(file, bytes)| {
            let digest: String = Md5::digest(bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            format!("{digest}  {}\n", file.dest.trim_start_matches('/'))
        })
        .collect();

    let control_tar = gzip(&tar(
        &[
            Entry::file("./control", control.as_bytes(), 0o644),
            Entry::file("./md5sums", md5sums.as_bytes(), 0o644),
        ],
        mtime,
    )?)?;
    let data_tar = gzip(&tar(&data_entries(&files), mtime)?)?;

    let mut deb = b"!<arch>\n".to_vec();
    for (name, bytes) in [
        ("debian-binary", b"2.0\n".as_slice()),
        ("control.tar.gz", &control_tar),
        ("data.tar.gz", &data_tar),
    ] {
        ar_member(&mut deb, name, bytes, mtime);
    }
    Ok(deb)
}

/// The control file, refusing a template that lacks a placeholder or holds
/// another `{{…}}`.
pub fn render_control(
    template: &str,
    version_text: &str,
    release: u32,
    installed_size: u64,
    depends: &str,
) -> Result<String> {
    for placeholder in PLACEHOLDERS {
        if !template.contains(placeholder) {
            return Err(Error::new(format!(
                "the .deb's control template has no `{placeholder}`; it must hold {}",
                PLACEHOLDERS.join(", ")
            )));
        }
    }
    let rendered = template
        .replace("{{version}}", version_text)
        .replace("{{release}}", &release.to_string())
        .replace("{{installed_size}}", &installed_size.to_string())
        .replace("{{depends}}", depends);
    if let Some(start) = rendered.find("{{") {
        let unknown = rendered[start..]
            .split_inclusive("}}")
            .next()
            .unwrap_or("{{");
        return Err(Error::new(format!(
            "the .deb's control template holds `{unknown}`, which isn't a placeholder; only {} are",
            PLACEHOLDERS.join(", ")
        )));
    }
    Ok(rendered)
}

struct Entry<'a> {
    path: String,
    bytes: Option<&'a [u8]>,
    mode: u32,
}

impl<'a> Entry<'a> {
    fn file(path: &str, bytes: &'a [u8], mode: u32) -> Self {
        Entry {
            path: path.to_owned(),
            bytes: Some(bytes),
            mode,
        }
    }

    fn dir(path: String) -> Self {
        Entry {
            path,
            bytes: None,
            mode: 0o755,
        }
    }
}

/// The data archive's entries: every folder above a file, then each file,
/// in path order, as `./usr/...`.
fn data_entries(files: &[(PackageFile, Vec<u8>)]) -> Vec<Entry<'_>> {
    let mut dirs = BTreeSet::from(["./".to_owned()]);
    for (file, _) in files {
        let mut path = String::from(".");
        let parts: Vec<&str> = file.dest.trim_start_matches('/').split('/').collect();
        for part in &parts[..parts.len() - 1] {
            path.push('/');
            path.push_str(part);
            dirs.insert(format!("{path}/"));
        }
    }
    let mut entries: Vec<Entry> = dirs.into_iter().map(Entry::dir).collect();
    let mut sorted: Vec<&(PackageFile, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.dest.cmp(&b.0.dest));
    entries.extend(
        sorted
            .into_iter()
            .map(|(file, bytes)| Entry::file(&format!(".{}", file.dest), bytes, file.mode)),
    );
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    entries
}

fn tar(entries: &[Entry], mtime: u64) -> Result<Vec<u8>> {
    let mut builder = tar::Builder::new(Vec::new());
    for entry in entries {
        let mut header = tar::Header::new_gnu();
        header.set_mode(entry.mode);
        header.set_uid(0);
        header.set_gid(0);
        header.set_mtime(mtime);
        header
            .set_username("root")
            .and_then(|()| header.set_groupname("root"))
            .map_err(|error| Error::new(format!("can't write the .deb's archive: {error}")))?;
        let bytes = entry.bytes.unwrap_or_default();
        header.set_entry_type(if entry.bytes.is_some() {
            tar::EntryType::Regular
        } else {
            tar::EntryType::Directory
        });
        header.set_size(bytes.len() as u64);
        builder
            .append_data(&mut header, &entry.path, bytes)
            .map_err(|error| {
                Error::new(format!(
                    "can't write {} into the .deb's archive: {error}",
                    entry.path
                ))
            })?;
    }
    builder
        .into_inner()
        .map_err(|error| Error::new(format!("can't finish the .deb's archive: {error}")))
}

/// `bytes` gzipped with no file name and a zero time in the header, so the
/// same bytes always compress the same.
fn gzip(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = GzBuilder::new()
        .mtime(0)
        .write(Vec::new(), Compression::best());
    encoder
        .write_all(bytes)
        .and_then(|()| encoder.finish())
        .map_err(|error| Error::new(format!("can't compress the .deb's archive: {error}")))
}

/// Appends an `ar` member: a 60-byte header, then the bytes, padded to an
/// even length.
fn ar_member(out: &mut Vec<u8>, name: &str, bytes: &[u8], mtime: u64) {
    let header = format!(
        "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
        name,
        mtime,
        0,
        0,
        "100644",
        bytes.len()
    );
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(bytes);
    if bytes.len() % 2 == 1 {
        out.push(b'\n');
    }
}

/// A member of an `ar` archive: its name and bytes.
pub struct Member {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// The members of the `.deb` `deb`, in order, refusing one that isn't an
/// `ar` archive.
pub fn members(deb: &[u8]) -> Result<Vec<Member>> {
    let refuse = |why: &str| Error::new(format!("can't read the .deb: {why}"));
    let mut rest = deb
        .strip_prefix(b"!<arch>\n".as_slice())
        .ok_or_else(|| refuse("it isn't an ar archive"))?;
    let mut members = Vec::new();
    while !rest.is_empty() {
        let header = rest
            .get(..60)
            .ok_or_else(|| refuse("a member's header is cut short"))?;
        let text = std::str::from_utf8(header).map_err(|_| refuse("a header isn't text"))?;
        let name = text[..16].trim_end().trim_end_matches('/').to_owned();
        let size: usize = text[48..58]
            .trim()
            .parse()
            .map_err(|_| refuse("a member's size isn't a number"))?;
        let bytes = rest
            .get(60..60 + size)
            .ok_or_else(|| refuse("a member is cut short"))?
            .to_vec();
        rest = &rest[(60 + size + size % 2).min(rest.len())..];
        members.push(Member { name, bytes });
    }
    Ok(members)
}

/// A file inside one of the `.deb`'s archives.
pub struct ArchivedFile {
    /// Its path in the archive, such as `usr/bin/orcnotes`, ending in `/`
    /// for a folder.
    pub path: String,
    pub mode: u32,
    pub uid: u64,
    pub gid: u64,
    pub mtime: u64,
    /// Its bytes; empty for a folder.
    pub bytes: Vec<u8>,
    pub is_dir: bool,
}

/// The entries of the gzipped tar archive `member` of the `.deb` `deb`, such
/// as `data.tar.gz`.
pub fn archive(deb: &[u8], member: &str) -> Result<Vec<ArchivedFile>> {
    let refuse = |why: String| Error::new(format!("can't read the .deb's {member}: {why}"));
    let bytes = members(deb)?
        .into_iter()
        .find(|m| m.name == member)
        .ok_or_else(|| refuse("it isn't in the .deb".to_owned()))?
        .bytes;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(bytes.as_slice()));
    let mut files = Vec::new();
    for entry in archive.entries().map_err(|e| refuse(e.to_string()))? {
        let mut entry = entry.map_err(|e| refuse(e.to_string()))?;
        let header = entry.header().clone();
        let path = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let mut contents = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut contents).map_err(|e| refuse(e.to_string()))?;
        files.push(ArchivedFile {
            path,
            mode: header.mode().map_err(|e| refuse(e.to_string()))?,
            uid: header.uid().map_err(|e| refuse(e.to_string()))?,
            gid: header.gid().map_err(|e| refuse(e.to_string()))?,
            mtime: header.mtime().map_err(|e| refuse(e.to_string()))?,
            is_dir: header.entry_type().is_dir(),
            bytes: contents,
        });
    }
    Ok(files)
}
