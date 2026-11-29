use release_tools::cask::render;

const SHA256: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn template() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packaging/homebrew/orc-notes.rb.in"
    ))
    .unwrap()
}

mod given_the_cask_template {
    use super::*;

    mod when_it_is_rendered {
        use super::*;

        fn act() -> String {
            render(&template(), "0.3.0", SHA256).unwrap()
        }

        #[test]
        fn then_the_cask_names_the_version() {
            assert!(act().contains(r#"version "0.3.0""#));
        }

        #[test]
        fn then_the_cask_names_the_digest() {
            assert!(act().contains(&format!(r#"sha256 "{SHA256}""#)));
        }

        #[test]
        fn then_no_placeholder_is_left() {
            assert!(!act().contains("{{"));
        }
    }

    // The cask's install behaviour is the owner's decision of 2026-11-29
    // (docs/product-decisions.md): the app in /Applications, the CLI linked
    // from inside the bundle, and self-updating.
    #[test]
    fn then_it_links_the_cli_from_inside_the_app_bundle() {
        assert!(
            template().contains(r##"binary "#{appdir}/Orc Notes.app/Contents/MacOS/orcnotes""##)
        );
    }

    #[test]
    fn then_it_marks_the_app_as_updating_itself() {
        assert!(template().contains("auto_updates true"));
    }
}

mod given_a_cask_template_with_a_problem {
    use super::*;

    #[test]
    fn when_it_lacks_the_digest_placeholder_then_rendering_is_refused() {
        let error = render(r#"version "{{version}}""#, "0.3.0", SHA256)
            .unwrap_err()
            .to_string();
        assert!(error.contains("{{sha256}}"));
    }

    #[test]
    fn when_it_holds_an_unknown_placeholder_then_rendering_is_refused_naming_it() {
        let error = render("{{version}} {{sha256}} {{url}}", "0.3.0", SHA256)
            .unwrap_err()
            .to_string();
        assert!(error.contains("{{url}}"));
    }
}

mod given_a_digest_that_isnt_sha256 {
    use super::*;

    #[test]
    fn when_it_is_uppercase_then_rendering_is_refused() {
        assert!(render(&template(), "0.3.0", &SHA256.to_uppercase()).is_err());
    }

    #[test]
    fn when_it_is_short_then_rendering_is_refused() {
        assert!(render(&template(), "0.3.0", &SHA256[..63]).is_err());
    }
}
