//! `scripts/install-cli.sh`, which `task install` runs, refuses before it
//! builds anything when `~/.local/bin` doesn't come first for `orcnotes` on
//! PATH. These tests run only that check, against a temporary HOME, asdf data
//! folder, and PATH. The PATH holds no system folder, only links to the tools
//! the script runs, so an `orcnotes` installed on the machine, such as the
//! package's `/usr/bin/orcnotes`, never changes what a test sees.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

/// An asdf Rust older than the one `.tool-versions` pins, so its cargo isn't
/// the one a plain `asdf exec cargo` runs from this checkout.
const UNPINNED_RUST: &str = "1.99.0";

mod given_an_asdf_shim_for_an_orcnotes_under_a_rust_that_isnt_pinned {
    use super::*;

    fn setup() -> Home {
        let home = Home::new();
        home.put_asdf_orcnotes(&[UNPINNED_RUST]);
        home
    }

    mod when_the_cli_is_installed {
        use super::*;

        fn act() -> (Home, Output) {
            let home = setup();
            let output = home.install(&[home.shims(), home.local_bin()]);
            (home, output)
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().1.code, 1);
        }

        #[test]
        fn then_it_says_to_uninstall_from_that_rusts_install_folder() {
            let (home, output) = act();
            let step = home.uninstall_step(UNPINNED_RUST);
            assert!(output.stderr.contains(&step), "{}", output.stderr);
        }

        #[test]
        fn then_it_says_to_run_the_uninstall_from_this_checkout() {
            let (home, output) = act();
            let steps = format!(
                "from this checkout, run {}",
                home.uninstall_step(UNPINNED_RUST)
            );
            assert!(output.stderr.contains(&steps), "{}", output.stderr);
        }

        #[test]
        fn then_it_says_to_reshim_rust_after_the_uninstall() {
            let (home, output) = act();
            let steps = format!(
                "{}, then `asdf reshim rust`",
                home.uninstall_step(UNPINNED_RUST)
            );
            assert!(output.stderr.contains(&steps), "{}", output.stderr);
        }
    }
}

mod given_an_asdf_shim_for_orcnotes_under_two_rusts {
    use super::*;

    const RUSTS: [&str; 2] = [UNPINNED_RUST, "1.100.1"];

    fn setup() -> Home {
        let home = Home::new();
        home.put_asdf_orcnotes(&RUSTS);
        home
    }

    #[test]
    fn when_the_cli_is_installed_then_it_says_to_uninstall_from_each_install_folder() {
        let home = setup();

        let output = home.install(&[home.shims(), home.local_bin()]);

        for rust in RUSTS {
            let step = home.uninstall_step(rust);
            assert!(output.stderr.contains(&step), "{}", output.stderr);
        }
    }
}

mod given_an_asdf_shim_for_orcnotes_in_the_default_asdf_data_folder {
    use super::*;

    fn setup() -> Home {
        let home = Home::without_asdf_data_dir();
        home.put_asdf_orcnotes(&[UNPINNED_RUST]);
        home
    }

    #[test]
    fn when_the_cli_is_installed_then_it_says_to_uninstall_from_that_folders_rust() {
        let home = setup();

        let output = home.install(&[home.shims(), home.local_bin()]);

        let step = home.uninstall_step(UNPINNED_RUST);
        assert!(output.stderr.contains(&step), "{}", output.stderr);
    }
}

mod given_an_asdf_shim_for_an_orcnotes_another_plugin_installed {
    use super::*;

    const PLUGIN: &str = "nodejs";
    const VERSION: &str = "26.13.1";

    fn setup() -> Home {
        let home = Home::new();
        home.put_orcnotes(&home.plugin_install(PLUGIN, VERSION).join("bin"));
        home.put_orcnotes(&home.shims());
        home
    }

    mod when_the_cli_is_installed {
        use super::*;

        fn act() -> (Home, Output) {
            let home = setup();
            let output = home.install(&[home.shims(), home.local_bin()]);
            (home, output)
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().1.code, 1);
        }

        #[test]
        fn then_it_names_that_orcnotes() {
            let (home, output) = act();
            let orcnotes = home.plugin_install(PLUGIN, VERSION).join("bin/orcnotes");
            assert!(
                output
                    .stderr
                    .contains(&format!("remove {}", orcnotes.display())),
                "{}",
                output.stderr
            );
        }

        #[test]
        fn then_it_says_to_reshim_that_plugin() {
            let stderr = act().1.stderr;
            assert!(
                stderr.contains(&format!("`asdf reshim {PLUGIN}`")),
                "{stderr}"
            );
        }
    }
}

mod given_an_asdf_shim_for_orcnotes_with_no_asdf_install_holding_one {
    use super::*;

    fn setup() -> Home {
        let home = Home::new();
        home.put_orcnotes(&home.shims());
        home
    }

    mod when_the_cli_is_installed {
        use super::*;

        fn act() -> Output {
            let home = setup();
            home.install(&[home.shims(), home.local_bin()])
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().code, 1);
        }

        #[test]
        fn then_it_says_to_reshim_rust() {
            let stderr = act().stderr;
            assert!(stderr.contains("`asdf reshim rust`"), "{stderr}");
        }

        #[test]
        fn then_it_says_to_find_the_orcnotes_with_asdf_which_if_the_shim_stays() {
            let stderr = act().stderr;
            assert!(
                stderr.contains("`asdf which orcnotes` from this checkout"),
                "{stderr}"
            );
        }

        #[test]
        fn then_it_gives_no_cargo_uninstall_advice() {
            assert!(!act().stderr.contains("cargo uninstall"));
        }
    }
}

mod given_another_orcnotes_ahead_of_local_bin {
    use super::*;

    fn setup() -> Home {
        let home = Home::new();
        home.put_orcnotes(&home.other_bin());
        home
    }

    mod when_the_cli_is_installed {
        use super::*;

        fn act() -> (Home, Output) {
            let home = setup();
            let output = home.install(&[home.other_bin(), home.local_bin()]);
            (home, output)
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().1.code, 1);
        }

        #[test]
        fn then_it_names_that_orcnotes() {
            let (home, output) = act();
            let other = home.other_bin().join("orcnotes");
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

    fn setup() -> Home {
        Home::new()
    }

    #[test]
    fn when_the_cli_is_installed_then_it_says_local_bin_isnt_on_path() {
        let home = setup();

        let output = home.install(&[home.shims()]);

        assert!(
            output.stderr.contains("isn't on your PATH"),
            "{}",
            output.stderr
        );
    }
}

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/install-cli.sh");

/// The programs the script runs before it refuses; everything else it runs on
/// the way is a bash builtin. `git` and `cargo`, which it runs only once every
/// check has passed, are left out, so a script that wrongly gets that far
/// stops instead of building.
const TOOLS: [&str; 1] = ["grep"];

/// What one run of the script printed and how it exited.
struct Output {
    code: i32,
    stderr: String,
}

/// A temporary HOME and asdf data folder.
struct Home {
    root: TempDir,
    /// Whether the script runs with `ASDF_DATA_DIR` set, to a folder outside
    /// HOME; without it, asdf's data folder is its default, `HOME/.asdf`.
    asdf_data_dir_set: bool,
}

impl Home {
    fn new() -> Self {
        Home {
            root: TempDir::new().unwrap(),
            asdf_data_dir_set: true,
        }
    }

    fn without_asdf_data_dir() -> Self {
        Home {
            asdf_data_dir_set: false,
            ..Home::new()
        }
    }

    fn home(&self) -> PathBuf {
        self.root.path().join("home")
    }

    fn asdf_data(&self) -> PathBuf {
        if self.asdf_data_dir_set {
            self.root.path().join("asdf-data")
        } else {
            self.home().join(".asdf")
        }
    }

    fn shims(&self) -> PathBuf {
        self.asdf_data().join("shims")
    }

    /// The install folder of asdf's `plugin` at `version`.
    fn plugin_install(&self, plugin: &str, version: &str) -> PathBuf {
        self.asdf_data().join("installs").join(plugin).join(version)
    }

    /// The install folder of asdf's Rust `version`, where its cargo installs.
    fn rust_install(&self, version: &str) -> PathBuf {
        self.plugin_install("rust", version)
    }

    fn local_bin(&self) -> PathBuf {
        self.home().join(".local/bin")
    }

    fn other_bin(&self) -> PathBuf {
        self.root.path().join("other-bin")
    }

    /// The advice that removes the orcnotes under asdf's Rust `version`.
    fn uninstall_step(&self, version: &str) -> String {
        format!(
            "`asdf exec cargo uninstall --root {} orcnotes`",
            self.rust_install(version).display()
        )
    }

    /// Puts an executable `orcnotes` in `folder`.
    fn put_orcnotes(&self, folder: &Path) {
        std::fs::create_dir_all(folder).unwrap();
        let path = folder.join("orcnotes");
        std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Puts an `orcnotes` where `cargo install` under each of asdf's Rust
    /// `versions` puts it, and the shim `asdf reshim rust` then makes.
    fn put_asdf_orcnotes(&self, versions: &[&str]) {
        for version in versions {
            self.put_orcnotes(&self.rust_install(version).join("bin"));
        }
        self.put_orcnotes(&self.shims());
    }

    /// A folder of links to the system's copies of `TOOLS`, which stands in
    /// for the system folders on PATH. Safe to call more than once: a link
    /// already in the folder is kept.
    fn tools(&self) -> PathBuf {
        let folder = self.root.path().join("tools");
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

    /// Runs the script with `folders`, then the folder of `TOOLS`, as PATH.
    fn install(&self, folders: &[PathBuf]) -> Output {
        let mut path: Vec<PathBuf> = folders.to_vec();
        path.push(self.tools());
        let mut command = Command::new("/bin/bash");
        command
            .arg(SCRIPT)
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", std::env::join_paths(path).unwrap());
        if self.asdf_data_dir_set {
            command.env("ASDF_DATA_DIR", self.asdf_data());
        }
        let output = command.output().unwrap();
        Output {
            code: output.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }
}
