//! On Linux the system package manager updates Orc Notes, and the app has no
//! updater, so `orcnotes update` and `orcnotes update checks` refuse with
//! `UPDATES_FROM_PACKAGE_MANAGER` and give the commands that update the
//! package, reading and writing no `settings.json` (release-arch-linux
//! FR-006, AC-006). The commands are those of the system's family, which the
//! CLI reads from its os-release file; each test names that file through
//! `ORCNOTES_TEST_OS_RELEASE`, so the tests don't depend on the machine they
//! run on (release-deb-rpm FR-007, AC-006).
//!
//! The advice installs a system package, which only the user can do with
//! root, so no test runs it (the `actionable-refusals` pattern's limit): the
//! tests pin its exact commands instead.
#![cfg(target_os = "linux")]

mod support;

use orcnotes_core::updates;
use serde_json::{Value, json};
use support::Env;

/// The commands while `orc-notes-bin` isn't on the AUR: rebuild the newest
/// release from the PKGBUILD in the repository. Pinned exactly, because an
/// agent passes them to the user as they are.
const REBUILD: [&str; 4] = [
    "cd \"$(mktemp -d)\"",
    "git clone --depth 1 https://github.com/Hexsis-LLC/orc-notes.git",
    "cd orc-notes/packaging/aur/orc-notes-bin",
    "makepkg -si",
];

/// The commands that install the newest `.deb`.
const DEB: [&str; 3] = [
    "cd \"$(mktemp -d)\"",
    "wget https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_amd64.deb",
    "sudo apt install ./orc-notes_amd64.deb",
];

/// The command that installs the newest `.rpm`.
const RPM: [&str; 1] = [
    "sudo dnf install https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes.x86_64.rpm",
];

/// The command that opens the newest release, where no package is made for
/// the system.
const RELEASE_PAGE: [&str; 1] =
    ["xdg-open https://github.com/Hexsis-LLC/orc-notes/releases/latest"];

const ARCH: &str = "NAME=\"Arch Linux\"\nID=arch\n";

mod given_arch_linux_when_update_runs {
    use super::*;

    fn act() -> (Env, Value) {
        refusal(Some(ARCH), &["update"])
    }

    #[test]
    fn then_it_is_refused_with_updates_from_package_manager() {
        let (_env, envelope) = act();
        assert_eq!(envelope["error"]["code"], "UPDATES_FROM_PACKAGE_MANAGER");
    }

    #[test]
    fn then_the_details_list_the_commands_that_rebuild_the_package() {
        let (_env, envelope) = act();
        assert_eq!(envelope["error"]["details"]["commands"], json!(REBUILD));
    }

    #[test]
    fn then_the_message_gives_each_command_in_backticks_in_order() {
        let (_env, envelope) = act();
        assert_lists_in_order(&envelope, &REBUILD);
    }

    #[test]
    fn then_no_settings_file_is_written() {
        let (env, _envelope) = act();
        assert!(!updates::settings_path(&env.data).exists());
    }
}

mod given_linux_when_update_checks_are_switched {
    use super::*;

    #[test]
    fn when_turned_on_then_it_is_refused_with_updates_from_package_manager() {
        let (_env, envelope) = refusal(Some(ARCH), &["update", "checks", "on"]);
        assert_eq!(envelope["error"]["code"], "UPDATES_FROM_PACKAGE_MANAGER");
    }

    #[test]
    fn when_turned_off_then_no_settings_file_is_written() {
        let (env, _envelope) = refusal(Some(ARCH), &["update", "checks", "off"]);
        assert!(!updates::settings_path(&env.data).exists());
    }

    #[test]
    fn when_turned_on_on_debian_then_the_details_list_the_debs_commands() {
        let (_env, envelope) = refusal(Some("ID=debian\n"), &["update", "checks", "on"]);
        assert_eq!(envelope["error"]["details"]["commands"], json!(DEB));
    }
}

mod given_omarchy_which_is_like_arch_when_update_runs {
    use super::*;

    #[test]
    fn then_the_details_list_the_commands_that_rebuild_the_package() {
        let (_env, envelope) = refusal(
            Some("NAME=\"Omarchy\"\nID=omarchy\nID_LIKE=arch\n"),
            &["update"],
        );
        assert_eq!(envelope["error"]["details"]["commands"], json!(REBUILD));
    }
}

mod given_debian_when_update_runs {
    use super::*;

    fn act() -> (Env, Value) {
        refusal(
            Some("PRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"\nID=debian\n"),
            &["update"],
        )
    }

    #[test]
    fn then_the_details_list_the_commands_that_install_the_newest_deb() {
        let (_env, envelope) = act();
        assert_eq!(envelope["error"]["details"]["commands"], json!(DEB));
    }

    #[test]
    fn then_the_message_gives_each_command_in_backticks_in_order() {
        let (_env, envelope) = act();
        assert_lists_in_order(&envelope, &DEB);
    }
}

mod given_ubuntu_when_update_runs {
    use super::*;

    #[test]
    fn then_the_details_list_the_commands_that_install_the_newest_deb() {
        let (_env, envelope) = refusal(Some("ID=ubuntu\nID_LIKE=debian\n"), &["update"]);
        assert_eq!(envelope["error"]["details"]["commands"], json!(DEB));
    }
}

mod given_linux_mint_which_is_like_ubuntu_and_debian_when_update_runs {
    use super::*;

    #[test]
    fn then_the_details_list_the_commands_that_install_the_newest_deb() {
        let (_env, envelope) = refusal(
            Some("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"),
            &["update"],
        );
        assert_eq!(envelope["error"]["details"]["commands"], json!(DEB));
    }
}

mod given_fedora_when_update_runs {
    use super::*;

    fn act() -> (Env, Value) {
        refusal(Some("NAME=\"Fedora Linux\"\nID=fedora\n"), &["update"])
    }

    #[test]
    fn then_the_details_list_the_command_that_installs_the_newest_rpm() {
        let (_env, envelope) = act();
        assert_eq!(envelope["error"]["details"]["commands"], json!(RPM));
    }

    #[test]
    fn then_the_message_gives_the_command_in_backticks() {
        let (_env, envelope) = act();
        assert_lists_in_order(&envelope, &RPM);
    }

    #[test]
    fn then_the_message_says_nothing_of_epel() {
        let (_env, envelope) = act();
        let message = envelope["error"]["message"].as_str().unwrap();
        assert!(!message.contains("EPEL"), "{message}");
    }
}

// Fedora's Atomic variants install with rpm-ostree, not dnf, so they get the
// release page (release-deb-rpm FR-007, review round 1 L4).
#[test]
fn given_fedora_booted_from_ostree_when_update_runs_then_the_details_list_the_command_that_opens_the_newest_release()
 {
    let env = Env::new();
    let os_release = env.root.path().join("os-release");
    std::fs::write(&os_release, "ID=fedora\nVARIANT_ID=silverblue\n").unwrap();
    let booted = env.root.path().join("ostree-booted");
    std::fs::write(&booted, "").unwrap();
    let envelope = env
        .run_with(
            &env.repo,
            &["--json", "update"],
            &[
                ("ORCNOTES_TEST_OS_RELEASE", os_release.to_str().unwrap()),
                ("ORCNOTES_TEST_OSTREE_BOOTED", booted.to_str().unwrap()),
            ],
        )
        .json();
    assert_eq!(
        envelope["error"]["details"]["commands"],
        json!(RELEASE_PAGE)
    );
}

mod given_almalinux_which_is_like_rhel_when_update_runs {
    use super::*;

    fn act() -> (Env, Value) {
        refusal(
            Some("ID=\"almalinux\"\nID_LIKE=\"rhel centos fedora\"\n"),
            &["update"],
        )
    }

    #[test]
    fn then_the_details_list_the_command_that_installs_the_newest_rpm() {
        let (_env, envelope) = act();
        assert_eq!(envelope["error"]["details"]["commands"], json!(RPM));
    }

    #[test]
    fn then_the_message_says_epel_and_crb_must_be_enabled_first() {
        let (_env, envelope) = act();
        let message = envelope["error"]["message"].as_str().unwrap();
        assert!(
            message.ends_with(updates::RHEL_REPOSITORIES_NOTE),
            "{message}"
        );
    }
}

mod given_a_system_with_no_package_when_update_runs {
    use super::*;

    fn act() -> (Env, Value) {
        refusal(Some("ID=gentoo\n"), &["update"])
    }

    #[test]
    fn then_the_details_list_the_command_that_opens_the_newest_release() {
        let (_env, envelope) = act();
        assert_eq!(
            envelope["error"]["details"]["commands"],
            json!(RELEASE_PAGE)
        );
    }

    #[test]
    fn then_the_message_says_to_download_the_package_for_the_system_from_that_page() {
        let (_env, envelope) = act();
        let message = envelope["error"]["message"].as_str().unwrap();
        assert!(
            message.contains(&format!(
                "download the newest Orc Notes package for this system from the release page that `{}` opens",
                RELEASE_PAGE[0]
            )),
            "{message}"
        );
    }
}

mod given_no_os_release_file_when_update_runs {
    use super::*;

    #[test]
    fn then_the_details_list_the_command_that_opens_the_newest_release() {
        let (_env, envelope) = refusal(None, &["update"]);
        assert_eq!(
            envelope["error"]["details"]["commands"],
            json!(RELEASE_PAGE)
        );
    }
}

/// Runs `orcnotes --json <args>` with the os-release file `os_release` holds,
/// or with a missing one, and returns the environment and the envelope.
fn refusal(os_release: Option<&str>, args: &[&str]) -> (Env, Value) {
    let env = Env::new();
    let file = env.root.path().join("os-release");
    if let Some(text) = os_release {
        std::fs::write(&file, text).unwrap();
    }
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let envelope = env
        .run_with(
            &env.repo,
            &all,
            &[("ORCNOTES_TEST_OS_RELEASE", file.to_str().unwrap())],
        )
        .json();
    (env, envelope)
}

/// Asserts the refusal's message gives each of `commands` in backticks, in
/// order.
fn assert_lists_in_order(envelope: &Value, commands: &[&str]) {
    let message = envelope["error"]["message"].as_str().unwrap();
    let positions: Vec<Option<usize>> = commands
        .iter()
        .map(|command| message.find(&format!("`{command}`")))
        .collect();
    let mut sorted = positions.clone();
    sorted.sort();
    assert_eq!(
        (positions.iter().all(Option::is_some), positions == sorted),
        (true, true),
        "{message}"
    );
}
