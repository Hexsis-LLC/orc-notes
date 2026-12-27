//! What a build that isn't the installed CLI must have set to run
//! (harness-agent-skills FR-025, issue #230). The check is a pure function
//! over temporary folders that stand in for an account's home, so no test
//! needs the real one.

use orcnotes_core::skill::folders::Variables;
use orcnotes_core::skill::isolation::missing_from;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// A made-up account whose home is `users/ada`, and beside it a temporary
/// home, `tmp/home`, which holds `claude`.
struct Machine {
    _dir: TempDir,
    root: PathBuf,
}

impl Machine {
    fn new() -> Machine {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        for folder in ["users/ada/.claude", "tmp/home/claude", "tmp/other"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        Machine { _dir: dir, root }
    }

    fn at(&self, path: &str) -> Option<OsString> {
        Some(self.root.join(path).into_os_string())
    }

    /// Everything set as it must be on macOS and Linux.
    fn isolated(&self) -> Variables {
        Variables {
            home: self.at("tmp/home"),
            claude_config_dir: self.at("tmp/home/claude"),
            ..Default::default()
        }
    }

    /// Everything set as it must be on Windows.
    fn isolated_on_windows(&self) -> Variables {
        Variables {
            windows: true,
            user_profile: self.at("tmp/home"),
            ..self.isolated()
        }
    }

    /// What is missing for `variables`, with a data folder set.
    fn missing(&self, variables: &Variables) -> Option<String> {
        missing_from(
            variables,
            &self.at("tmp/home/data"),
            &[self.root.join("users/ada")],
        )
    }
}

mod given_every_variable_set_to_temporary_folders {
    use super::*;

    #[test]
    fn then_nothing_is_missing() {
        let machine = Machine::new();
        assert_eq!(machine.missing(&machine.isolated()), None);
    }

    #[test]
    fn then_nothing_is_missing_on_windows() {
        let machine = Machine::new();
        assert_eq!(machine.missing(&machine.isolated_on_windows()), None);
    }

    #[test]
    fn when_the_home_is_inside_the_accounts_then_nothing_is_missing() {
        let machine = Machine::new();
        std::fs::create_dir_all(machine.root.join("users/ada/tmp/claude")).unwrap();
        let variables = Variables {
            home: machine.at("users/ada/tmp"),
            claude_config_dir: machine.at("users/ada/tmp/claude"),
            ..Default::default()
        };
        assert_eq!(machine.missing(&variables), None);
    }

    #[test]
    fn when_codexs_and_grok_builds_folders_are_in_the_home_then_nothing_is_missing() {
        let machine = Machine::new();
        let variables = Variables {
            codex_home: machine.at("tmp/home/claude"),
            grok_home: machine.at("tmp/home/claude"),
            ..machine.isolated()
        };
        assert_eq!(machine.missing(&variables), None);
    }

    #[test]
    fn when_the_accounts_home_isnt_known_then_that_is_said() {
        let machine = Machine::new();
        let missing = missing_from(&machine.isolated(), &machine.at("tmp/home/data"), &[]);
        assert_says(missing, "home folder can't be found");
    }

    #[test]
    fn when_the_data_folder_is_unset_or_empty_then_it_is_named() {
        let machine = Machine::new();
        for data in [None, Some(OsString::new())] {
            let accounts = [machine.root.join("users/ada")];
            let missing = missing_from(&machine.isolated(), &data, &accounts);
            assert_says(missing, "ORCNOTES_DATA_DIR isn't set");
        }
    }
}

mod given_a_home_that_doesnt_isolate {
    use super::*;

    fn act(machine: &Machine, home: Option<OsString>) -> Option<String> {
        machine.missing(&Variables {
            home,
            ..machine.isolated()
        })
    }

    #[test]
    fn when_it_is_unset_or_empty_then_it_is_named() {
        for home in [None, Some(OsString::new())] {
            assert_says(act(&Machine::new(), home), "HOME isn't set");
        }
    }

    #[test]
    fn when_it_doesnt_exist_then_that_is_said() {
        let machine = Machine::new();
        let missing = act(&machine, machine.at("tmp/none"));
        assert_says(missing, "isn't an existing folder");
    }

    #[test]
    fn when_it_is_the_accounts_then_that_is_said() {
        let machine = Machine::new();
        let missing = act(&machine, machine.at("users/ada"));
        assert_says(missing, "is this account's home");
    }

    #[test]
    fn when_it_is_the_accounts_by_a_roundabout_path_then_that_is_said() {
        let machine = Machine::new();
        let missing = act(&machine, machine.at("tmp/home/../../users/ada"));
        assert_says(missing, "is this account's home");
    }

    #[test]
    fn when_it_is_a_parent_of_the_accounts_then_that_is_said() {
        let machine = Machine::new();
        let missing = act(&machine, machine.at("users"));
        assert_says(missing, "holds this account's home");
    }

    #[test]
    fn when_it_is_the_top_of_the_disk_then_that_is_said() {
        let machine = Machine::new();
        let root = machine.root.canonicalize().unwrap();
        let top = root.ancestors().last().unwrap();
        let missing = act(&machine, Some(top.into()));
        assert_says(missing, "holds this account's home");
    }

    #[test]
    fn when_it_is_a_link_to_the_accounts_then_that_is_said() {
        let machine = Machine::new();
        machine.link("tmp/link", "users/ada");
        let missing = act(&machine, machine.at("tmp/link"));
        assert_says(missing, "is this account's home");
    }

    #[test]
    fn when_it_is_a_link_to_a_parent_of_the_accounts_then_that_is_said() {
        let machine = Machine::new();
        machine.link("tmp/link", "users");
        let missing = act(&machine, machine.at("tmp/link"));
        assert_says(missing, "holds this account's home");
    }

    #[test]
    fn when_it_is_a_second_account_homes_then_that_is_said() {
        let machine = Machine::new();
        let accounts = ["users/ada", "tmp/home"].map(|home| machine.root.join(home));
        let missing = missing_from(&machine.isolated(), &machine.at("tmp/home/data"), &accounts);
        assert_says(missing, "is this account's home");
    }
}

// The harnesses find their folders in `USERPROFILE` there, and other programs
// in `HOME`, so neither may lead to the account's home.
mod given_a_home_that_doesnt_isolate_on_windows {
    use super::*;

    fn act(machine: &Machine, user_profile: Option<OsString>) -> Option<String> {
        machine.missing(&Variables {
            user_profile,
            ..machine.isolated_on_windows()
        })
    }

    #[test]
    fn when_the_user_profile_is_unset_or_empty_then_it_is_named() {
        for user_profile in [None, Some(OsString::new())] {
            assert_says(act(&Machine::new(), user_profile), "USERPROFILE isn't set");
        }
    }

    #[test]
    fn when_the_user_profile_is_the_accounts_then_it_is_named() {
        let machine = Machine::new();
        let missing = act(&machine, machine.at("users/ada"));
        assert_says(missing, "USERPROFILE is ");
    }

    #[test]
    fn when_home_is_unset_then_it_is_named() {
        let machine = Machine::new();
        let missing = machine.missing(&Variables {
            home: None,
            ..machine.isolated_on_windows()
        });
        assert_says(missing, "HOME isn't set");
    }

    #[test]
    fn when_home_is_the_accounts_then_it_is_named() {
        let machine = Machine::new();
        let missing = machine.missing(&Variables {
            home: machine.at("users/ada"),
            ..machine.isolated_on_windows()
        });
        assert_says(missing, "HOME is ");
    }

    #[test]
    fn when_claude_codes_folder_is_in_home_but_not_in_the_user_profile_then_it_is_named() {
        let machine = Machine::new();
        let missing = act(&machine, machine.at("tmp/other"));
        assert_says(missing, "CLAUDE_CONFIG_DIR is ");
    }
}

mod given_a_harness_folder_that_leads_out_of_the_home {
    use super::*;

    /// Each folder that isn't inside the home, with what the refusal says.
    const FOLDERS: [(&str, &str); 5] = [
        ("users/ada/.claude", "isn't inside the home folder"),
        (
            "tmp/home/../../users/ada/.claude",
            "isn't inside the home folder",
        ),
        ("tmp/home/link", "isn't inside the home folder"),
        ("tmp/home", "isn't inside the home folder"),
        ("tmp/home/none", "isn't an existing folder"),
    ];

    /// Checks that each of [`FOLDERS`], put into the variables by `set`, is
    /// refused naming the variable `name`.
    fn assert_refused(name: &str, set: impl Fn(&mut Variables, Option<OsString>)) {
        let machine = Machine::new();
        machine.link("tmp/home/link", "users/ada/.claude");
        for (folder, reason) in FOLDERS {
            let mut variables = machine.isolated();
            set(&mut variables, machine.at(folder));
            let missing = machine.missing(&variables);
            assert_says(missing.clone(), &format!("{name} is "));
            assert_says(missing, reason);
        }
    }

    #[test]
    fn when_it_is_claude_codes_then_it_is_named() {
        assert_refused("CLAUDE_CONFIG_DIR", |variables, folder| {
            variables.claude_config_dir = folder;
        });
    }

    #[test]
    fn when_it_is_codexs_then_it_is_named() {
        assert_refused("CODEX_HOME", |variables, folder| {
            variables.codex_home = folder;
        });
    }

    #[test]
    fn when_it_is_grok_builds_then_it_is_named() {
        assert_refused("GROK_HOME", |variables, folder| {
            variables.grok_home = folder;
        });
    }

    #[test]
    fn when_claude_codes_is_unset_or_empty_then_it_is_named() {
        let machine = Machine::new();
        for claude_config_dir in [None, Some(OsString::new())] {
            let missing = machine.missing(&Variables {
                claude_config_dir,
                ..machine.isolated()
            });
            assert_says(missing, "CLAUDE_CONFIG_DIR isn't set");
        }
    }
}

/// Checks that something is missing and that its reason holds `text`.
#[track_caller]
fn assert_says(missing: Option<String>, text: &str) {
    let missing = missing.expect("the folders were taken as isolated");
    assert!(missing.contains(text), "{missing:?} doesn't say {text:?}");
}

impl Machine {
    /// Makes `link` lead to the folder `target`: a symbolic link, or on
    /// Windows a junction, which any account may make.
    fn link(&self, link: &str, target: &str) {
        let (link, target) = (self.root.join(link), self.root.join(target));
        link_folder(&target, &link);
    }
}

#[cfg(unix)]
fn link_folder(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[cfg(windows)]
fn link_folder(target: &Path, link: &Path) {
    // `mklink` reads `/` as the start of a switch.
    let native = |path: &Path| path.display().to_string().replace('/', "\\");
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(native(link))
        .arg(native(target))
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}
