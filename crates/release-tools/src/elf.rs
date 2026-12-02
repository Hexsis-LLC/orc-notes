//! What a 64-bit little-endian ELF binary needs from the system: the shared
//! libraries it links (`DT_NEEDED`) and the symbol versions it requires from
//! them (`.gnu.version_r`), each with whether the requirement is weak
//! (release-deb-rpm FR-004, ADR 0020).
//!
//! Only what the release's x86-64 binaries use is read. Anything else, or a
//! file that isn't such a binary, is refused, naming what's wrong.

use crate::{Error, Result};

/// One symbol version a binary requires from a library, such as
/// `GLIBC_2.34` from `libc.so.6`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionNeed {
    /// The library's soname.
    pub file: String,
    /// The version's name.
    pub name: String,
    /// Whether every reference to the version is weak, so a library without
    /// it still loads the binary (`VER_FLG_WEAK`).
    pub weak: bool,
}

/// What a binary needs from the system.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Needs {
    /// The sonames it links, in the order the binary lists them.
    pub sonames: Vec<String>,
    /// The symbol versions it requires, in the order the binary lists them.
    pub versions: Vec<VersionNeed>,
}

const SHT_DYNAMIC: u32 = 6;
const SHT_GNU_VERNEED: u32 = 0x6fff_fffe;
const DT_NULL: u64 = 0;
const DT_NEEDED: u64 = 1;
const VER_FLG_WEAK: u16 = 0x2;

/// Reads what the ELF binary `bytes`, named `what` in a refusal, needs.
pub fn read(what: &str, bytes: &[u8]) -> Result<Needs> {
    let elf = Elf { what, bytes };
    if bytes.get(..4) != Some(b"\x7fELF".as_slice()) {
        return Err(elf.refuse("it isn't an ELF file"));
    }
    if bytes.get(4) != Some(&2) || bytes.get(5) != Some(&1) {
        return Err(elf.refuse("it isn't a 64-bit little-endian ELF file"));
    }
    let shoff = elf.u64(0x28)? as usize;
    let shentsize = elf.u16(0x3a)? as usize;
    let shnum = elf.u16(0x3c)? as usize;
    let sections: Vec<Section> = (0..shnum)
        .map(|index| elf.section(shoff + index * shentsize))
        .collect::<Result<_>>()?;
    let strings = |section: &Section| -> Result<&Section> {
        sections
            .get(section.link as usize)
            .ok_or_else(|| elf.refuse("a section links to a string table that doesn't exist"))
    };

    let mut needs = Needs::default();
    for section in sections.iter().filter(|s| s.kind == SHT_DYNAMIC) {
        let names = strings(section)?;
        let mut at = section.offset;
        while at + 16 <= section.offset + section.size {
            let tag = elf.u64(at)?;
            let value = elf.u64(at + 8)?;
            if tag == DT_NULL {
                break;
            }
            if tag == DT_NEEDED {
                needs.sonames.push(elf.string(names, value as usize)?);
            }
            at += 16;
        }
    }
    for section in sections.iter().filter(|s| s.kind == SHT_GNU_VERNEED) {
        let names = strings(section)?;
        let mut need = section.offset;
        loop {
            let count = elf.u16(need + 2)?;
            let file = elf.string(names, elf.u32(need + 4)? as usize)?;
            let mut aux = need + elf.u32(need + 8)? as usize;
            for _ in 0..count {
                let flags = elf.u16(aux + 4)?;
                needs.versions.push(VersionNeed {
                    file: file.clone(),
                    name: elf.string(names, elf.u32(aux + 8)? as usize)?,
                    weak: flags & VER_FLG_WEAK != 0,
                });
                let next = elf.u32(aux + 12)? as usize;
                if next == 0 {
                    break;
                }
                aux += next;
            }
            let next = elf.u32(need + 12)? as usize;
            if next == 0 {
                break;
            }
            need += next;
        }
    }
    Ok(needs)
}

struct Elf<'a> {
    what: &'a str,
    bytes: &'a [u8],
}

struct Section {
    kind: u32,
    offset: usize,
    size: usize,
    link: u32,
}

impl Elf<'_> {
    fn refuse(&self, why: &str) -> Error {
        Error::new(format!("can't read {} as a binary: {why}", self.what))
    }

    fn slice(&self, at: usize, len: usize) -> Result<&[u8]> {
        self.bytes
            .get(at..at.saturating_add(len))
            .ok_or_else(|| self.refuse("it ends before a header it points to"))
    }

    fn u16(&self, at: usize) -> Result<u16> {
        Ok(u16::from_le_bytes(self.slice(at, 2)?.try_into().unwrap()))
    }

    fn u32(&self, at: usize) -> Result<u32> {
        Ok(u32::from_le_bytes(self.slice(at, 4)?.try_into().unwrap()))
    }

    fn u64(&self, at: usize) -> Result<u64> {
        Ok(u64::from_le_bytes(self.slice(at, 8)?.try_into().unwrap()))
    }

    fn section(&self, at: usize) -> Result<Section> {
        Ok(Section {
            kind: self.u32(at + 4)?,
            offset: self.u64(at + 0x18)? as usize,
            size: self.u64(at + 0x20)? as usize,
            link: self.u32(at + 0x28)?,
        })
    }

    fn string(&self, table: &Section, at: usize) -> Result<String> {
        let start = table.offset + at;
        let rest = self
            .bytes
            .get(start..table.offset + table.size)
            .ok_or_else(|| self.refuse("a name points outside its string table"))?;
        let end = rest
            .iter()
            .position(|&byte| byte == 0)
            .ok_or_else(|| self.refuse("a name in its string table isn't terminated"))?;
        String::from_utf8(rest[..end].to_vec())
            .map_err(|_| self.refuse("a name in its string table isn't UTF-8"))
    }
}
