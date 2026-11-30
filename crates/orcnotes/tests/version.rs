use assert_cmd::Command;

mod given_the_built_cli {
    use super::*;

    #[test]
    fn when_asked_for_its_version_then_it_prints_the_package_version() {
        let output = Command::cargo_bin("orcnotes")
            .unwrap()
            .arg("--version")
            .output()
            .unwrap();

        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains(env!("CARGO_PKG_VERSION")));
    }
}
