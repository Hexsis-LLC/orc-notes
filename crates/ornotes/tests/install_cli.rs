//! `scripts/install-cli.sh`, which `task install` runs, refuses before it
//! builds anything when `~/.local/bin` doesn't come first for `ornotes` on
//! PATH. These tests run only that check, against a temporary HOME, asdf data
//! folder, and PATH.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

mod given_an_asdf_shim_for_ornotes_ahead_of_local_bin {
    use super::*;

    mod when_the_cli_is_installed {
        use super::*;

        fn act() -> Output {
            let home = Home::new();
            home.put_ornotes(&home.shims());
            home.install(&[home.shims(), home.local_bin()])
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().code, 1);
        }

        #[test]
        fn then_it_says_to_uninstall_the_asdf_install_and_reshim() {
            let stderr = act().stderr;
            assert!(
                stderr.contains("`asdf exec cargo uninstall ornotes`, then `asdf reshim rust`"),
                "{stderr}"
            );
        }
    }
}

mod given_another_ornotes_ahead_of_local_bin {
    use super::*;

    mod when_the_cli_is_installed {
        use super::*;

        fn act() -> (Home, Output) {
            let home = Home::new();
            let other = home.root.path().join("other-bin");
            home.put_ornotes(&other);
            let output = home.install(&[other, home.local_bin()]);
            (home, output)
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().1.code, 1);
        }

        #[test]
        fn then_it_names_that_ornotes() {
            let (home, output) = act();
            let other = home.root.path().join("other-bin/ornotes");
            assert!(output.stderr.contains(&other.display().to_string()));
        }

        #[test]
        fn then_it_gives_no_asdf_uninstall_advice() {
            assert!(!act().1.stderr.contains("asdf exec cargo uninstall"));
        }
    }
}

mod given_local_bin_off_path {
    use super::*;

    #[test]
    fn when_the_cli_is_installed_then_it_says_local_bin_isnt_on_path() {
        let home = Home::new();

        let output = home.install(&[home.shims()]);

        assert!(
            output.stderr.contains("isn't on your PATH"),
            "{}",
            output.stderr
        );
    }
}

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/install-cli.sh");

/// What one run of the script printed and how it exited.
struct Output {
    code: i32,
    stderr: String,
}

/// A temporary HOME whose asdf data folder is `home/.asdf`.
struct Home {
    root: TempDir,
}

impl Home {
    fn new() -> Self {
        Home {
            root: TempDir::new().unwrap(),
        }
    }

    fn home(&self) -> PathBuf {
        self.root.path().join("home")
    }

    fn shims(&self) -> PathBuf {
        self.home().join(".asdf/shims")
    }

    fn local_bin(&self) -> PathBuf {
        self.home().join(".local/bin")
    }

    /// Puts an executable `ornotes` in `folder`.
    fn put_ornotes(&self, folder: &Path) {
        std::fs::create_dir_all(folder).unwrap();
        let path = folder.join("ornotes");
        std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Runs the script with `folders`, then the system folders, as PATH.
    fn install(&self, folders: &[PathBuf]) -> Output {
        let mut path: Vec<PathBuf> = folders.to_vec();
        path.extend([PathBuf::from("/usr/bin"), PathBuf::from("/bin")]);
        let output = Command::new("/bin/bash")
            .arg(SCRIPT)
            .env_clear()
            .env("HOME", self.home())
            .env("ASDF_DATA_DIR", self.home().join(".asdf"))
            .env("PATH", std::env::join_paths(path).unwrap())
            .output()
            .unwrap();
        Output {
            code: output.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }
}
