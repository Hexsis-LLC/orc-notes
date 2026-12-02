//! Reading what a binary needs from the system: the libraries it links and
//! the symbol versions it requires, each strong or weak (release-deb-rpm
//! FR-004, ADR 0020).

mod elf_fixture;

use elf_fixture::elf_with;
use release_tools::elf::{Needs, VersionNeed, read};

// The test binary is ELF only on Linux; on macOS it's Mach-O.
#[cfg(target_os = "linux")]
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
