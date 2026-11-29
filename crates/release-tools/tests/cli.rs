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
