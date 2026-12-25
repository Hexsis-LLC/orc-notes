use release_tools::manifest::{MACOS_PLATFORMS, Release, Update, render};
use serde_json::{Value, json};

const URL: &str = "https://github.com/Hexsis-LLC/orc-notes/releases/download/v0.3.0/Orc.Notes_0.3.0_universal.app.tar.gz";
const INSTALLER_URL: &str =
    "https://github.com/Hexsis-LLC/orc-notes/releases/download/v0.3.0/orc-notes_x64-setup.exe";

fn release() -> Release<'static> {
    Release {
        version: "0.3.0",
        notes: "The first release.",
        pub_date: "2026-11-29T12:00:00Z",
        macos: Update {
            url: URL,
            signature: "c2lnbmF0dXJl\n",
        },
        windows: Some(Update {
            url: INSTALLER_URL,
            signature: "d2luZG93cw==\n",
        }),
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
            for platform in MACOS_PLATFORMS {
                assert_eq!(manifest["platforms"][platform]["url"], URL, "{platform}");
            }
        }

        #[test]
        fn then_windows_has_its_own_installer_and_signature() {
            assert_eq!(
                act()["platforms"]["windows-x86_64"],
                json!({ "signature": "d2luZG93cw==", "url": INSTALLER_URL })
            );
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
        fn then_it_lists_apple_silicon_intel_and_windows() {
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
                    "darwin-x86_64-app",
                    "windows-x86_64"
                ]
            );
        }
    }
}

// The Macs that run 0.7.0 and 0.8.0 read this file, so what they read never
// changes: the reference is the one 0.8.0 published (windows-updater AC-003).
mod given_what_0_8_0_published {
    use super::*;

    const PUBLISHED: &str = include_str!("fixtures/latest-0.8.0.json");
    /// The same with a Windows entry. The desktop app's tests read it too,
    /// through the updater (apps/desktop/src-tauri/tests/updater_client.rs).
    const WITH_WINDOWS: &str = include_str!("fixtures/latest-with-windows.json");
    const WINDOWS_ENTRY: &str = r#",
    "windows-x86_64": {
      "signature": "d2luZG93cyBzaWduYXR1cmU=",
      "url": "https://github.com/Hexsis-LLC/orc-notes/releases/download/v0.8.0/orc-notes_x64-setup.exe"
    }"#;

    fn act(windows: Option<Update<'_>>) -> String {
        let published: Value = serde_json::from_str(PUBLISHED).unwrap();
        let macos = &published["platforms"]["darwin-aarch64"];
        render(&Release {
            version: published["version"].as_str().unwrap(),
            notes: published["notes"].as_str().unwrap(),
            pub_date: published["pub_date"].as_str().unwrap(),
            macos: Update {
                url: macos["url"].as_str().unwrap(),
                signature: macos["signature"].as_str().unwrap(),
            },
            windows,
        })
        .unwrap()
    }

    #[test]
    fn when_it_is_rendered_without_windows_then_every_byte_is_the_same() {
        assert_eq!(act(None), PUBLISHED);
    }

    mod when_it_is_rendered_with_windows {
        use super::*;

        fn act() -> String {
            super::act(Some(Update {
                url: "https://github.com/Hexsis-LLC/orc-notes/releases/download/v0.8.0/orc-notes_x64-setup.exe",
                signature: "d2luZG93cyBzaWduYXR1cmU=\n",
            }))
        }

        #[test]
        fn then_it_is_the_pinned_file() {
            assert_eq!(act(), WITH_WINDOWS);
        }

        #[test]
        fn then_the_windows_entry_is_all_that_was_added() {
            assert_eq!(act().replace(WINDOWS_ENTRY, ""), PUBLISHED);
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
            macos: Update {
                url: "http://example.com/a.app.tar.gz",
                signature: "c2lnbmF0dXJl",
            },
            ..release()
        };
        assert!(render(&release).is_err());
    }

    #[test]
    fn when_the_signature_spans_two_lines_then_rendering_is_refused() {
        let release = Release {
            macos: Update {
                url: URL,
                signature: "abc\ndef",
            },
            ..release()
        };
        assert!(render(&release).is_err());
    }

    #[test]
    fn when_the_windows_url_isnt_an_installer_then_rendering_is_refused() {
        let release = Release {
            windows: Some(Update {
                url: URL,
                signature: "d2luZG93cw==",
            }),
            ..release()
        };
        assert!(render(&release).is_err());
    }

    #[test]
    fn when_the_windows_signature_is_empty_then_rendering_is_refused() {
        let release = Release {
            windows: Some(Update {
                url: INSTALLER_URL,
                signature: "\n",
            }),
            ..release()
        };
        assert!(render(&release).is_err());
    }
}
