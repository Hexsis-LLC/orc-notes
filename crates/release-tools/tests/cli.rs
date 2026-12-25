use assert_cmd::Command;
use release_tools::WORKSPACE_VERSION;

fn tool() -> Command {
    Command::cargo_bin("release-tools").unwrap()
}

mod given_the_workspace_version {
    use super::*;

    #[test]
    fn when_version_runs_then_it_prints_the_workspace_version() {
        let output = tool().arg("version").output().unwrap();
        assert_eq!(
            String::from_utf8(output.stdout).unwrap().trim(),
            WORKSPACE_VERSION
        );
    }

    #[test]
    fn when_the_matching_tag_is_checked_then_it_exits_zero() {
        tool()
            .args(["check-tag", &format!("v{WORKSPACE_VERSION}")])
            .assert()
            .success();
    }

    #[test]
    fn when_another_tag_is_checked_then_it_exits_one() {
        tool().args(["check-tag", "v999.0.0"]).assert().code(1);
    }
}

mod given_a_signature_made_with_another_key {
    use super::*;

    #[test]
    fn when_verify_signature_runs_then_it_exits_one() {
        let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
        tool()
            .args([
                "verify-signature",
                "--public-key-file",
                &format!("{fixtures}/other-key.pub"),
                "--signature-file",
                &format!("{fixtures}/archive.app.tar.gz.sig"),
                "--file",
                &format!("{fixtures}/archive.app.tar.gz"),
            ])
            .assert()
            .code(1);
    }
}

mod given_a_signature_file_and_release_notes {
    use super::*;

    const URL: &str = "https://github.com/Hexsis-LLC/orc-notes/releases/download/v0.3.0/Orc.Notes_0.3.0_universal.app.tar.gz";

    mod when_manifest_runs {
        use super::*;

        fn act() -> serde_json::Value {
            let dir = tempfile::tempdir().unwrap();
            let signature = dir.path().join("archive.sig");
            let windows_signature = dir.path().join("setup.exe.sig");
            let notes = dir.path().join("notes.md");
            std::fs::write(&signature, "c2lnbmF0dXJl\n").unwrap();
            std::fs::write(&windows_signature, "d2luZG93cw==\n").unwrap();
            std::fs::write(&notes, "The first release.\n\n").unwrap();
            let output = tool()
                .args([
                    "manifest",
                    "--url",
                    URL,
                    "--pub-date",
                    "2026-11-29T12:00:00Z",
                ])
                .arg("--signature-file")
                .arg(&signature)
                .args([
                    "--windows-url",
                    "https://example.com/orc-notes_x64-setup.exe",
                ])
                .arg("--windows-signature-file")
                .arg(&windows_signature)
                .arg("--notes-file")
                .arg(&notes)
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            serde_json::from_slice(&output.stdout).unwrap()
        }

        #[test]
        fn then_it_names_the_workspace_version() {
            assert_eq!(act()["version"], WORKSPACE_VERSION);
        }

        #[test]
        fn then_the_notes_lose_their_trailing_blank_lines() {
            assert_eq!(act()["notes"], "The first release.");
        }

        #[test]
        fn then_the_signature_comes_from_the_file() {
            assert_eq!(
                act()["platforms"]["darwin-x86_64"]["signature"],
                "c2lnbmF0dXJl"
            );
        }

        #[test]
        fn then_windows_gets_its_own_signature_from_its_file() {
            assert_eq!(
                act()["platforms"]["windows-x86_64"]["signature"],
                "d2luZG93cw=="
            );
        }
    }

    #[test]
    fn when_the_signature_file_is_missing_then_it_exits_one_naming_it() {
        let output = tool()
            .args([
                "manifest",
                "--url",
                URL,
                "--pub-date",
                "2026-11-29T12:00:00Z",
            ])
            .args([
                "--signature-file",
                "/nonexistent/archive.sig",
                "--notes-file",
                "/nonexistent/notes.md",
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("/nonexistent/archive.sig"));
    }
}

mod given_the_cask_template_file {
    use super::*;

    #[test]
    fn when_cask_runs_then_it_prints_the_cask_for_the_workspace_version() {
        let template = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packaging/homebrew/orc-notes.rb.in"
        );
        let output = tool()
            .args(["cask", "--template", template, "--sha256"])
            .arg("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
            .output()
            .unwrap();
        assert!(
            String::from_utf8(output.stdout)
                .unwrap()
                .contains(&format!(r#"version "{WORKSPACE_VERSION}""#))
        );
    }
}
