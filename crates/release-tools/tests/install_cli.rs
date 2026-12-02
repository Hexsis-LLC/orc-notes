//! scripts/install-cli.sh refuses while the CLI from before the rename is in
//! ~/.local/bin, with a removal command that works where it is, by the CLI's
//! own rules (review B6, round 2): `cargo uninstall` only for one cargo's
//! records list that isn't a symbolic link, `rm` otherwise, and nothing for a
//! program OR Notes didn't build. The script runs with a temporary HOME; it
//! refuses before it installs anything. Its PATH holds no system folder, only
//! links to the tools it runs, so an `orcnotes` installed on the machine, such
//! as the package's `/usr/bin/orcnotes`, never changes why it refuses.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/install-cli.sh");

/// The programs the script runs before it refuses; everything else it runs on
/// the way is a bash builtin. `git` and `cargo`, which it runs only once every
/// check has passed, are left out, so a script that wrongly gets that far
/// stops instead of building.
const TOOLS: [&str; 1] = ["grep"];

/// A program carrying the marker every OR Notes build embeds.
const OLD_CLI: &str = "#!/bin/sh\n# <!-- ornotes-skill-version: 0.2.0 content: abc -->\n";

struct Home {
    dir: tempfile::TempDir,
    home: PathBuf,
}

impl Home {
    /// A home whose path holds a space, with ~/.local/bin.
    fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("a home");
        std::fs::create_dir_all(home.join(".local/bin")).unwrap();
        Home { dir, home }
    }

    fn old_cli(&self) -> PathBuf {
        self.home.join(".local/bin/ornotes")
    }

    /// Cargo's record that it installed the old CLI into ~/.local.
    fn listed_by_cargo(&self) {
        std::fs::write(
            self.home.join(".local/.crates2.json"),
            r#"{"installs":{"ornotes 0.2.0 (path+file:///dev/or_notes/crates/ornotes)":{"bins":["ornotes"]}}}"#,
        )
        .unwrap();
    }

    /// A folder of links to the system's copies of `TOOLS`, which stands in
    /// for the system folders on PATH. Safe to call more than once: a link
    /// already in the folder is kept.
    fn tools(&self) -> PathBuf {
        let folder = self.dir.path().join("tools");
        std::fs::create_dir_all(&folder).unwrap();
        for tool in TOOLS {
            let link = folder.join(tool);
            if link.symlink_metadata().is_ok() {
                continue;
            }
            let system = ["/usr/bin", "/bin"]
                .iter()
                .map(|dir| Path::new(dir).join(tool))
                .find(|path| path.exists())
                .unwrap_or_else(|| panic!("no {tool} in /usr/bin or /bin"));
            std::os::unix::fs::symlink(system, link).unwrap();
        }
        folder
    }

    /// Runs the script; its refusal goes to stderr.
    fn install(&self) -> String {
        let path = std::env::join_paths([self.home.join(".local/bin"), self.tools()]).unwrap();
        let output = Command::new("/bin/bash")
            .arg(SCRIPT)
            .env("HOME", &self.home)
            .env("PATH", path)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stderr).into_owned()
    }
}

fn quoted(path: &Path) -> String {
    format!("'{}'", path.display())
}

#[test]
fn given_the_old_cli_cargo_installed_when_installing_then_the_advice_uninstalls_it_with_cargo() {
    let home = Home::new();
    std::fs::write(home.old_cli(), OLD_CLI).unwrap();
    home.listed_by_cargo();
    let stderr = home.install();
    assert!(
        stderr.contains(&format!(
            "`cargo uninstall --root {} ornotes`",
            quoted(&home.home.join(".local"))
        )),
        "{stderr}"
    );
}

#[test]
fn given_the_old_cli_copied_in_by_hand_when_installing_then_the_advice_removes_it_with_rm() {
    let home = Home::new();
    std::fs::write(home.old_cli(), OLD_CLI).unwrap();
    let stderr = home.install();
    assert!(
        stderr.contains(&format!("`rm {}`", quoted(&home.old_cli()))),
        "{stderr}"
    );
}

#[test]
fn given_the_old_cli_as_a_symbolic_link_when_installing_then_the_advice_removes_the_link() {
    let home = Home::new();
    let build = home.home.join("checkout/target/release/ornotes");
    std::fs::create_dir_all(build.parent().unwrap()).unwrap();
    std::fs::write(&build, OLD_CLI).unwrap();
    std::os::unix::fs::symlink(&build, home.old_cli()).unwrap();
    home.listed_by_cargo();
    let stderr = home.install();
    assert!(
        stderr.contains(&format!("`rm {}`", quoted(&home.old_cli()))),
        "{stderr}"
    );
}

#[test]
fn given_someone_elses_program_named_ornotes_when_installing_then_it_isnt_named() {
    let home = Home::new();
    std::fs::write(home.old_cli(), "#!/bin/sh\necho another tool\n").unwrap();
    // Without ~/.local/bin on PATH the script refuses for that instead, before
    // it installs anything.
    let output = Command::new("/bin/bash")
        .arg(SCRIPT)
        .env("HOME", &home.home)
        .env("PATH", home.tools())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("ornotes"), "{stderr}");
}
