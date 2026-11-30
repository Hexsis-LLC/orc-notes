use release_tools::manifest::{PLATFORMS, Release, render};
use serde_json::Value;

const URL: &str = "https://github.com/Hexsis-LLC/orc-notes/releases/download/v0.3.0/Orc.Notes_0.3.0_universal.app.tar.gz";

fn release() -> Release<'static> {
    Release {
        version: "0.3.0",
        notes: "The first release.",
        pub_date: "2026-11-29T12:00:00Z",
        url: URL,
        signature: "c2lnbmF0dXJl\n",
    }
}

mod given_a_release {
    use super::*;

    mod when_its_manifest_is_rendered {
        use super::*;

        fn act() -> Value {
            serde_json::from_str(&render(&release()).unwrap()).unwrap()
        }

        #[test]
        fn then_it_names_the_version() {
            assert_eq!(act()["version"], "0.3.0");
        }

        #[test]
        fn then_every_macos_platform_points_at_the_universal_archive() {
            let manifest = act();
            for platform in PLATFORMS {
                assert_eq!(manifest["platforms"][platform]["url"], URL, "{platform}");
            }
        }

        #[test]
        fn then_the_signature_is_the_sig_files_line_without_its_newline() {
            assert_eq!(
                act()["platforms"]["darwin-aarch64"]["signature"],
                "c2lnbmF0dXJl"
            );
        }

        // The updater looks up both Apple silicon and Intel keys; a universal
        // build must serve both, so this list is pinned. It holds no Linux
        // key: on Linux the system package manager delivers updates, so no
        // Linux copy may ever find one here (release-arch-linux FR-014).
        #[test]
        fn then_it_lists_apple_silicon_and_intel() {
            let manifest = act();
            let mut keys: Vec<&str> = manifest["platforms"]
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            keys.sort_unstable();
            assert_eq!(
                keys,
                vec![
                    "darwin-aarch64",
                    "darwin-aarch64-app",
                    "darwin-x86_64",
                    "darwin-x86_64-app"
                ]
            );
        }
    }
}

mod given_a_release_with_a_bad_field {
    use super::*;

    #[test]
    fn when_the_date_isnt_utc_then_rendering_is_refused() {
        let release = Release {
            pub_date: "2026-11-29T12:00:00+01:00",
            ..release()
        };
        assert!(render(&release).is_err());
    }

    #[test]
    fn when_the_url_isnt_https_then_rendering_is_refused() {
        let release = Release {
            url: "http://example.com/a.app.tar.gz",
            ..release()
        };
        assert!(render(&release).is_err());
    }

    #[test]
    fn when_the_signature_spans_two_lines_then_rendering_is_refused() {
        let release = Release {
            signature: "abc\ndef",
            ..release()
        };
        assert!(render(&release).is_err());
    }
}
