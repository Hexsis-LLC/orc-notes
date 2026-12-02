//! Reading what a binary needs from the system: the libraries it links and
//! the symbol versions it requires, each strong or weak (release-deb-rpm
//! FR-004, ADR 0020).

use release_tools::elf::{Needs, VersionNeed, read};

mod given_this_test_binary {
    use super::*;

    fn act() -> Needs {
        let path = std::env::current_exe().unwrap();
        read("this test", &std::fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn then_it_links_libc() {
        assert!(act().sonames.iter().any(|soname| soname == "libc.so.6"));
    }

    #[test]
    fn then_it_requires_the_x86_64_base_glibc_version() {
        assert!(
            act()
                .versions
                .iter()
                .any(|need| need.file == "libc.so.6" && need.name == "GLIBC_2.2.5" && !need.weak)
        );
    }
}

mod given_a_binary_with_a_weak_and_a_strong_version {
    use super::*;

    fn act() -> Needs {
        let bytes = elf_with(
            &["libfoo.so.1", "libc.so.6"],
            &[("libc.so.6", &[("GLIBC_2.34", false), ("GLIBC_2.39", true)])],
        );
        read("the fixture", &bytes).unwrap()
    }

    #[test]
    fn then_it_lists_the_libraries_in_order() {
        assert_eq!(act().sonames, ["libfoo.so.1", "libc.so.6"]);
    }

    #[test]
    fn then_it_reads_each_version_and_whether_it_is_weak() {
        assert_eq!(
            act().versions,
            [
                VersionNeed {
                    file: "libc.so.6".to_owned(),
                    name: "GLIBC_2.34".to_owned(),
                    weak: false
                },
                VersionNeed {
                    file: "libc.so.6".to_owned(),
                    name: "GLIBC_2.39".to_owned(),
                    weak: true
                },
            ]
        );
    }
}

#[test]
fn given_a_file_that_isnt_elf_when_it_is_read_then_it_is_refused_naming_it() {
    let error = read("notes.txt", b"just text").unwrap_err();
    assert_eq!(
        error.to_string(),
        "can't read notes.txt as a binary: it isn't an ELF file"
    );
}

#[test]
fn given_a_truncated_elf_when_it_is_read_then_it_is_refused() {
    let mut bytes = elf_with(&["libc.so.6"], &[]);
    bytes.truncate(70);
    assert!(read("cut.bin", &bytes).is_err());
}

/// A minimal 64-bit little-endian ELF with a `.dynamic` section linking
/// `sonames` and a `.gnu.version_r` section requiring, from each file, each
/// version with whether it is weak. It has just what the reader reads.
fn elf_with(sonames: &[&str], needs: &[(&str, &[(&str, bool)])]) -> Vec<u8> {
    let mut strings = vec![0u8];
    let mut add = |text: &str| {
        let at = strings.len() as u32;
        strings.extend_from_slice(text.as_bytes());
        strings.push(0);
        at
    };
    let soname_offsets: Vec<u32> = sonames.iter().map(|name| add(name)).collect();
    let need_offsets: Vec<(u32, Vec<(u32, bool)>)> = needs
        .iter()
        .map(|(file, versions)| {
            (
                add(file),
                versions
                    .iter()
                    .map(|(name, weak)| (add(name), *weak))
                    .collect(),
            )
        })
        .collect();

    let mut dynamic = Vec::new();
    for offset in &soname_offsets {
        dynamic.extend_from_slice(&1u64.to_le_bytes());
        dynamic.extend_from_slice(&u64::from(*offset).to_le_bytes());
    }
    dynamic.extend_from_slice(&[0u8; 16]);

    let mut verneed = Vec::new();
    for (index, (file, versions)) in need_offsets.iter().enumerate() {
        let last = index + 1 == need_offsets.len();
        verneed.extend_from_slice(&1u16.to_le_bytes());
        verneed.extend_from_slice(&(versions.len() as u16).to_le_bytes());
        verneed.extend_from_slice(&file.to_le_bytes());
        verneed.extend_from_slice(&16u32.to_le_bytes());
        let next = if last {
            0
        } else {
            16 + 16 * versions.len() as u32
        };
        verneed.extend_from_slice(&next.to_le_bytes());
        for (at, (name, weak)) in versions.iter().enumerate() {
            verneed.extend_from_slice(&0u32.to_le_bytes());
            verneed.extend_from_slice(&(if *weak { 2u16 } else { 0 }).to_le_bytes());
            verneed.extend_from_slice(&0u16.to_le_bytes());
            verneed.extend_from_slice(&name.to_le_bytes());
            let next = if at + 1 == versions.len() { 0u32 } else { 16 };
            verneed.extend_from_slice(&next.to_le_bytes());
        }
    }

    // Layout: header (64), strings, dynamic, verneed, then four section
    // headers: null, .dynstr, .dynamic, .gnu.version_r.
    let strings_at = 64;
    let dynamic_at = strings_at + strings.len();
    let verneed_at = dynamic_at + dynamic.len();
    let headers_at = verneed_at + verneed.len();
    let mut bytes = vec![0u8; 64];
    bytes[..4].copy_from_slice(b"\x7fELF");
    bytes[4] = 2;
    bytes[5] = 1;
    bytes[0x28..0x30].copy_from_slice(&(headers_at as u64).to_le_bytes());
    bytes[0x3a..0x3c].copy_from_slice(&64u16.to_le_bytes());
    bytes[0x3c..0x3e].copy_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&strings);
    bytes.extend_from_slice(&dynamic);
    bytes.extend_from_slice(&verneed);
    let section = |kind: u32, offset: usize, size: usize, link: u32| {
        let mut header = vec![0u8; 64];
        header[4..8].copy_from_slice(&kind.to_le_bytes());
        header[0x18..0x20].copy_from_slice(&(offset as u64).to_le_bytes());
        header[0x20..0x28].copy_from_slice(&(size as u64).to_le_bytes());
        header[0x28..0x2c].copy_from_slice(&link.to_le_bytes());
        header
    };
    bytes.extend(section(0, 0, 0, 0));
    bytes.extend(section(3, strings_at, strings.len(), 0));
    bytes.extend(section(6, dynamic_at, dynamic.len(), 1));
    if needs.is_empty() {
        bytes.extend(section(0, 0, 0, 0));
    } else {
        bytes.extend(section(0x6fff_fffe, verneed_at, verneed.len(), 1));
    }
    bytes
}
