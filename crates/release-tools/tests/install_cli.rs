//! scripts/install-cli.sh refuses while the CLI from before the rename is in
//! ~/.local/bin, with a removal command that works as given (review B6). The
//! script runs with a temporary HOME; it refuses before it installs anything.

use std::process::Command;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/install-cli.sh");

#[test]
fn given_a_home_with_a_space_when_the_old_cli_is_left_then_the_advice_quotes_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("a home");
    let bin = home.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("ornotes"), "#!/bin/sh\n").unwrap();
    let output = Command::new("bash")
        .arg(SCRIPT)
        .env("HOME", &home)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!(
            "`cargo uninstall --root '{}' ornotes`",
            home.join(".local").display()
        )),
        "{stderr}"
    );
}
