//! A minimal 64-bit little-endian ELF binary, built in a test, so the tests
//! that read binaries run on every platform, not only where the test binary
//! itself is ELF (release-deb-rpm NFR-007).

#![allow(dead_code)]

/// A minimal 64-bit little-endian ELF with a `.dynamic` section linking
/// `sonames` and a `.gnu.version_r` section requiring, from each file, each
/// version with whether it is weak. It has just what the reader reads.
pub fn elf_with(sonames: &[&str], needs: &[(&str, &[(&str, bool)])]) -> Vec<u8> {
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
