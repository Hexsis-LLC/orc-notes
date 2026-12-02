//! The `.deb`'s and the `.rpm`'s dependencies, proved from what the binaries
//! need, and the glibc floor (release-deb-rpm FR-004, FR-005, AC-005).

use release_tools::dependencies::{
    Binary, check_glibc_floor, deb_depends, newest_glibc, rpm_requires,
};
use release_tools::elf::{Needs, VersionNeed};

/// The libraries the 0.3.1 app links, as `readelf -d` listed them.
const APP_SONAMES: [&str; 15] = [
    "libgdk-3.so.0",
    "libgdk_pixbuf-2.0.so.0",
    "libcairo.so.2",
    "libgobject-2.0.so.0",
    "libglib-2.0.so.0",
    "libdbus-1.so.3",
    "libwebkit2gtk-4.1.so.0",
    "libgtk-3.so.0",
    "libsoup-3.0.so.0",
    "libgio-2.0.so.0",
    "libjavascriptcoregtk-4.1.so.0",
    "libgcc_s.so.1",
    "libm.so.6",
    "libc.so.6",
    "ld-linux-x86-64.so.2",
];

fn shlibs() -> String {
    std::fs::read_to_string(format!(
        "{}/../../packaging/deb/shlibs",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn need(file: &str, name: &str, weak: bool) -> VersionNeed {
    VersionNeed {
        file: file.to_owned(),
        name: name.to_owned(),
        weak,
    }
}

/// The app: every library it links, strong glibc needs up to 2.34, and a
/// weak 2.39, as 0.3.1's binary has.
fn app() -> Needs {
    Needs {
        sonames: APP_SONAMES.iter().map(|s| (*s).to_owned()).collect(),
        versions: vec![
            need("libc.so.6", "GLIBC_2.2.5", false),
            need("libc.so.6", "GLIBC_2.34", false),
            need("libc.so.6", "GLIBC_2.39", true),
            need("libgcc_s.so.1", "GCC_3.0", false),
        ],
    }
}

/// The CLI: libc, libm, libgcc_s, and the loader.
fn cli() -> Needs {
    Needs {
        sonames: [
            "libgcc_s.so.1",
            "libm.so.6",
            "libc.so.6",
            "ld-linux-x86-64.so.2",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect(),
        versions: vec![need("libm.so.6", "GLIBC_2.29", false)],
    }
}

mod given_the_release_binaries {
    use super::*;

    #[test]
    fn then_the_newest_strong_glibc_is_2_34_leaving_out_the_weak_2_39() {
        let (app, cli) = (app(), cli());
        let binaries = [
            Binary {
                name: "orc-notes",
                needs: &app,
            },
            Binary {
                name: "orcnotes",
                needs: &cli,
            },
        ];
        assert_eq!(newest_glibc(&binaries), Some((2, 34)));
    }

    #[test]
    fn then_they_pass_the_glibc_floor() {
        let (app, cli) = (app(), cli());
        let binaries = [
            Binary {
                name: "orc-notes",
                needs: &app,
            },
            Binary {
                name: "orcnotes",
                needs: &cli,
            },
        ];
        assert!(check_glibc_floor(&binaries).is_ok());
    }

    #[test]
    fn when_the_deb_s_depends_are_made_then_they_map_each_library_with_libc6_at_2_34() {
        let (app, cli) = (app(), cli());
        let binaries = [
            Binary {
                name: "orc-notes",
                needs: &app,
            },
            Binary {
                name: "orcnotes",
                needs: &cli,
            },
        ];
        assert_eq!(
            deb_depends(&binaries, &shlibs()).unwrap(),
            "libc6 (>= 2.34), libgcc-s1, libcairo2, libdbus-1-3, libgtk-3-0t64 | libgtk-3-0, libgdk-pixbuf-2.0-0, libglib2.0-0t64 | libglib2.0-0, libjavascriptcoregtk-4.1-0, libsoup-3.0-0, libwebkit2gtk-4.1-0"
        );
    }

    #[test]
    fn when_the_rpm_s_requires_are_made_then_they_name_each_soname_each_strong_version_and_the_extras()
     {
        let (app, cli) = (app(), cli());
        let binaries = [
            Binary {
                name: "orc-notes",
                needs: &app,
            },
            Binary {
                name: "orcnotes",
                needs: &cli,
            },
        ];
        let requires = rpm_requires(&binaries);
        let expected: Vec<String> = {
            let mut libs: Vec<String> = APP_SONAMES
                .iter()
                .map(|soname| format!("{soname}()(64bit)"))
                .chain([
                    "libc.so.6(GLIBC_2.2.5)(64bit)".to_owned(),
                    "libc.so.6(GLIBC_2.34)(64bit)".to_owned(),
                    "libgcc_s.so.1(GCC_3.0)(64bit)".to_owned(),
                    "libm.so.6(GLIBC_2.29)(64bit)".to_owned(),
                ])
                .collect();
            libs.sort();
            libs.extend(["xdg-utils".to_owned(), "hicolor-icon-theme".to_owned()]);
            libs
        };
        assert_eq!(requires, expected);
    }
}

#[test]
fn given_a_binary_that_requires_glibc_2_36_when_the_floor_is_checked_then_it_is_refused_naming_it_and_the_floor()
 {
    let needs = Needs {
        sonames: vec!["libc.so.6".to_owned()],
        versions: vec![need("libc.so.6", "GLIBC_2.36", false)],
    };
    let error = check_glibc_floor(&[Binary {
        name: "orc-notes",
        needs: &needs,
    }])
    .unwrap_err()
    .to_string();
    assert!(
        error.starts_with(
            "orc-notes requires GLIBC_2.36 from libc.so.6, newer than glibc 2.35, the oldest the packages support (Ubuntu 22.04's)"
        ),
        "{error}"
    );
}

#[test]
fn given_a_binary_that_links_a_library_the_table_doesn_t_map_when_the_deb_s_depends_are_made_then_it_is_refused_naming_it()
 {
    let mut app = app();
    app.sonames.push("libnew.so.7".to_owned());
    let error = deb_depends(
        &[Binary {
            name: "orc-notes",
            needs: &app,
        }],
        &shlibs(),
    )
    .unwrap_err()
    .to_string();
    assert_eq!(
        error,
        "the binaries link libnew.so.7, which packaging/deb/shlibs doesn't map to a Debian package; add a line for each in a reviewed pull request"
    );
}

#[test]
fn given_a_table_entry_no_binary_links_when_the_deb_s_depends_are_made_then_it_is_refused_naming_it()
 {
    let app = app();
    let table = format!("{}libold.so.1\tlibold1\n", shlibs());
    let error = deb_depends(
        &[Binary {
            name: "orc-notes",
            needs: &app,
        }],
        &table,
    )
    .unwrap_err()
    .to_string();
    assert_eq!(
        error,
        "packaging/deb/shlibs maps libold.so.1, which no binary links; remove those lines in a reviewed pull request"
    );
}

#[test]
fn given_a_binary_that_requires_glibc_abi_dt_relr_when_the_floor_is_checked_then_it_counts_as_2_36_and_is_refused()
 {
    let needs = Needs {
        sonames: vec!["libc.so.6".to_owned()],
        versions: vec![need("libc.so.6", "GLIBC_ABI_DT_RELR", false)],
    };
    let error = check_glibc_floor(&[Binary {
        name: "orc-notes",
        needs: &needs,
    }])
    .unwrap_err()
    .to_string();
    assert!(
        error.starts_with(
            "orc-notes requires GLIBC_ABI_DT_RELR from libc.so.6, newer than glibc 2.35"
        ),
        "{error}"
    );
}

#[test]
fn given_a_binary_that_requires_glibc_abi_dt_relr_weakly_when_the_floor_is_checked_then_it_passes()
{
    let needs = Needs {
        sonames: vec!["libc.so.6".to_owned()],
        versions: vec![need("libc.so.6", "GLIBC_ABI_DT_RELR", true)],
    };
    assert!(
        check_glibc_floor(&[Binary {
            name: "orc-notes",
            needs: &needs,
        }])
        .is_ok()
    );
}

#[test]
fn given_a_binary_that_requires_glibc_private_when_the_floor_is_checked_then_it_is_refused_naming_the_table_to_extend()
 {
    let needs = Needs {
        sonames: vec!["libc.so.6".to_owned()],
        versions: vec![need("libc.so.6", "GLIBC_PRIVATE", false)],
    };
    let error = check_glibc_floor(&[Binary {
        name: "orc-notes",
        needs: &needs,
    }])
    .unwrap_err()
    .to_string();
    assert!(
        error.starts_with("orc-notes requires GLIBC_PRIVATE from libc.so.6, a glibc version name the build can't place")
            && error.contains("ABI_MARKERS in crates/release-tools/src/dependencies.rs"),
        "{error}"
    );
}
