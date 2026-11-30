//! The AUR package's PKGBUILD and `.SRCINFO`, rendered from their templates
//! (release-arch-linux FR-011, FR-012, ADR 0014).

use release_tools::aur::{render_pkgbuild, render_srcinfo};

const SHA256: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn template(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/../../packaging/aur/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

mod given_the_pkgbuild_template {
    use super::*;

    mod when_it_is_rendered {
        use super::*;

        fn act() -> String {
            render_pkgbuild(&template("PKGBUILD.in"), "0.4.0", SHA256).unwrap()
        }

        #[test]
        fn then_it_names_the_version() {
            assert!(act().contains("\npkgver=0.4.0\n"));
        }

        #[test]
        fn then_it_names_the_tarball_s_digest() {
            assert!(act().contains(&format!("sha256sums_x86_64=('{SHA256}')")));
        }

        #[test]
        fn then_no_placeholder_is_left() {
            assert!(!act().contains("{{"));
        }
    }

    // The package the owner chose, for x86_64 only, installing the binaries
    // as built (FR-012).
    #[test]
    fn then_it_is_orc_notes_bin_for_x86_64_installed_unstripped() {
        let pkgbuild = template("PKGBUILD.in");
        assert!(
            pkgbuild.contains("\npkgname=orc-notes-bin\n")
                && pkgbuild.contains("arch=('x86_64')")
                && pkgbuild.contains("options=('!strip' '!debug')"),
            "{pkgbuild}"
        );
    }

    // Pinned: what the package installs is the release's contract with the
    // owner's machine (FR-012). An addition needs review.
    #[test]
    fn then_it_installs_exactly_the_app_the_cli_the_desktop_file_the_icons_and_the_licence() {
        let installed: Vec<String> = template("PKGBUILD.in")
            .lines()
            .filter(|line| line.trim_start().starts_with("install -D"))
            .map(|line| line.trim().to_owned())
            .collect();
        assert_eq!(
            installed,
            [
                r#"install -Dm755 orc-notes "${pkgdir}/usr/bin/orc-notes""#,
                r#"install -Dm755 orcnotes "${pkgdir}/usr/bin/orcnotes""#,
                r#"install -Dm644 com.hexsis.orcnotes.desktop "${pkgdir}/usr/share/applications/com.hexsis.orcnotes.desktop""#,
                r#"install -Dm644 "icons/${size}.png" "${pkgdir}/usr/share/icons/hicolor/${size}/apps/com.hexsis.orcnotes.png""#,
                r#"install -Dm644 LICENSE "${pkgdir}/usr/share/licenses/${pkgname}/LICENSE""#,
            ]
        );
    }

    // The tray speaks StatusNotifierItem itself, so no tray library is a
    // dependency (FR-012, revision 3).
    #[test]
    fn then_it_depends_on_webkitgtk_and_gtk_and_on_no_tray_library() {
        let pkgbuild = template("PKGBUILD.in");
        assert_eq!(
            (
                pkgbuild.contains("'webkit2gtk-4.1'"),
                pkgbuild.contains("'gtk3'"),
                pkgbuild.contains("appindicator")
            ),
            (true, true, false)
        );
    }

    #[test]
    fn then_it_sets_no_maintainer_until_the_owner_has_an_aur_account() {
        assert!(!template("PKGBUILD.in").contains("Maintainer"));
    }
}

#[test]
fn given_the_srcinfo_template_when_it_is_rendered_then_no_placeholder_is_left() {
    let rendered = render_srcinfo(&template("SRCINFO.in"), "0.4.0", SHA256).unwrap();
    assert!(!rendered.contains("{{"));
}

mod given_a_template_with_a_problem {
    use super::*;

    #[test]
    fn when_it_lacks_the_digest_placeholder_then_rendering_is_refused() {
        let error = render_pkgbuild("pkgver={{version}}", "0.4.0", SHA256).unwrap_err();
        assert!(error.to_string().contains("no `{{sha256}}`"), "{error}");
    }

    #[test]
    fn when_it_holds_another_placeholder_then_rendering_is_refused() {
        let error =
            render_srcinfo("{{version}} {{sha256}} {{pkgrel}}", "0.4.0", SHA256).unwrap_err();
        assert!(error.to_string().contains("`{{pkgrel}}`"), "{error}");
    }

    #[test]
    fn when_the_digest_isn_t_sha256_then_rendering_is_refused() {
        let error = render_pkgbuild(&template("PKGBUILD.in"), "0.4.0", "not-a-digest").unwrap_err();
        assert!(
            error.to_string().contains("isn't a SHA-256 digest"),
            "{error}"
        );
    }
}

// The .SRCINFO the AUR reads must be what makepkg makes of the PKGBUILD, so
// the rendered pair never drifts (FR-012, AC-012). makepkg exists only on Arch
// Linux; on another system this test says so and checks nothing.
#[cfg(target_os = "linux")]
#[test]
fn given_both_templates_rendered_when_makepkg_prints_the_pkgbuild_s_srcinfo_then_it_is_the_rendered_srcinfo()
 {
    if !std::path::Path::new("/usr/bin/makepkg").exists() {
        eprintln!("makepkg isn't installed, so the .SRCINFO isn't compared with it");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let pkgbuild = render_pkgbuild(&template("PKGBUILD.in"), "0.4.0", SHA256).unwrap();
    std::fs::write(dir.path().join("PKGBUILD"), pkgbuild).unwrap();
    let printed = std::process::Command::new("/usr/bin/makepkg")
        .arg("--printsrcinfo")
        .current_dir(dir.path())
        .env_clear()
        .env("HOME", dir.path())
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(printed.stdout).unwrap(),
        render_srcinfo(&template("SRCINFO.in"), "0.4.0", SHA256).unwrap()
    );
}

// Arch's package guidelines ask for a pkgdesc of 80 characters or fewer
// (review #61).
#[test]
fn given_the_pkgbuild_template_then_its_pkgdesc_is_80_characters_or_fewer() {
    let pkgdesc = template("PKGBUILD.in")
        .lines()
        .find_map(|line| line.strip_prefix("pkgdesc='")?.strip_suffix('\''))
        .map(str::to_owned)
        .unwrap();
    assert!(pkgdesc.chars().count() <= 80, "{pkgdesc}");
}
