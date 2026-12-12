//! The setup prompt (desktop-app spec FR-046): one text per harness, tailored
//! by the repository, the session, and the repository rule, naming the CLI,
//! its version, and the product from one place.

use orcnotes_core::ErrorCode;
use orcnotes_core::names::{CLI, PRODUCT, VERSION};
use orcnotes_core::setup_prompt::{SetupOptions, install_cli, setup_prompt, setup_prompt_on};
use orcnotes_core::updates::{self, Delivery, LinuxFamily};

fn prompt(harness: &str) -> String {
    setup_prompt(&SetupOptions {
        harness: harness.to_owned(),
        ..Default::default()
    })
    .unwrap()
}

fn prompt_for(harness: &str, delivery: Delivery, family: LinuxFamily) -> String {
    setup_prompt_on(
        &SetupOptions {
            harness: harness.to_owned(),
            ..Default::default()
        },
        delivery,
        family,
    )
    .unwrap()
}

/// The prompt's step headings, leaving out lines inside fenced code.
fn headings(text: &str) -> Vec<&str> {
    let mut fenced = false;
    text.lines()
        .filter(|line| {
            if line.starts_with("```") {
                fenced = !fenced;
            }
            !fenced && line.starts_with("## ")
        })
        .collect()
}

mod given_claude_code_and_no_other_choice {
    use super::*;

    // A resume names the harness, so it runs as written
    // (session-overview-harness FR-004).
    #[test]
    fn then_it_resumes_an_existing_session_in_claude_code() {
        assert!(prompt("claude-code").contains(&format!(
            "`{CLI} session resume orchestrator --harness claude-code`"
        )));
    }

    #[test]
    fn then_it_starts_the_orchestrator_session_in_claude_code() {
        assert!(prompt("claude-code").contains(&format!(
            "`{CLI} session start orchestrator --harness claude-code`"
        )));
    }

    #[test]
    fn then_it_says_claude_code_loads_the_skill_by_itself() {
        assert!(prompt("claude-code").contains("Claude Code loads the installed skill by itself"));
    }

    #[test]
    fn then_it_asks_for_this_version_of_the_cli() {
        assert!(prompt("claude-code").contains(&format!("it prints `{CLI} {VERSION}`")));
    }

    #[test]
    fn then_it_gives_this_platform_s_install_step() {
        assert!(prompt("claude-code").contains(&install_cli(updates::DELIVERY)));
    }

    #[test]
    fn then_for_another_version_it_lists_every_copy_of_the_cli_on_the_path() {
        assert!(prompt("claude-code").contains(&format!("`which -a {CLI}`")));
    }

    #[test]
    fn then_for_another_version_it_asks_the_user_before_removing_a_copy() {
        assert!(prompt("claude-code").contains("ask the user before you remove any"));
    }

    #[test]
    fn then_it_uses_the_repository_the_agent_works_in() {
        assert!(prompt("claude-code").contains("Use the repository you're working in"));
    }

    #[test]
    fn then_it_has_five_steps_without_the_repository_rule() {
        assert_eq!(
            headings(&prompt("claude-code")),
            [
                "## 1. Check the CLI",
                "## 2. Install and read the skill",
                "## 3. Create the workspace",
                "## 4. Start your session",
                "## 5. Verify"
            ]
        );
    }

    #[test]
    fn then_it_opens_with_what_the_product_is() {
        assert!(prompt("claude-code").starts_with(&format!(
            "# Set up {PRODUCT} in this repository\n\n{PRODUCT} keeps track of everything"
        )));
    }
}

// desktop-layout-linux FR-025: the install step follows how the platform
// gets each release. Only the person can follow either (an app install, or
// `makepkg -si` with their password), so the texts are pinned, not run, as
// the actionable-refusals pattern says.
mod given_the_app_updater_s_delivery_on_macos {
    use super::*;

    fn macos() -> String {
        prompt_for("claude-code", Delivery::AppUpdater, LinuxFamily::Other)
    }

    #[test]
    fn then_it_installs_the_cli_with_the_homebrew_cask() {
        assert!(macos().contains("`brew install --cask hexsis-llc/tap/orc-notes`"));
    }

    #[test]
    fn then_it_points_at_the_readme_s_first_open_steps_for_the_unsigned_app() {
        assert!(macos().contains("https://github.com/Hexsis-LLC/orc-notes#open-it-the-first-time"));
    }

    #[test]
    fn then_it_gives_the_command_that_clears_the_quarantine_flag() {
        assert!(
            macos().contains("`xattr -dr com.apple.quarantine \"/Applications/Orc Notes.app\"`")
        );
    }

    #[test]
    fn then_it_names_no_linux_package() {
        assert!(!macos().contains("makepkg"));
    }
}

mod given_the_package_manager_s_delivery_on_arch_linux {
    use super::*;

    fn linux() -> String {
        prompt_for("claude-code", Delivery::PackageManager, LinuxFamily::Arch)
    }

    #[test]
    fn then_it_installs_the_orc_notes_bin_package_with_the_refusals_own_commands() {
        assert!(linux().contains(&format!(
            "On Arch Linux, {}. The package puts",
            updates::linux_install_advice(LinuxFamily::Arch)
        )));
    }

    #[test]
    fn then_while_the_package_is_off_the_aur_it_builds_it_with_makepkg() {
        assert!(linux().contains("then `makepkg -si`"));
    }

    #[test]
    fn then_it_asks_the_user_to_run_the_install_that_needs_their_password() {
        assert!(linux().contains(
            "`makepkg -si` asks for the user's password to install the package, so ask the user to run these commands in a terminal themselves"
        ));
    }

    #[test]
    fn then_it_leaves_out_homebrew() {
        assert!(!linux().contains("brew"));
    }

    #[test]
    fn then_a_checkout_build_still_comes_last() {
        assert!(linux().contains(
            "To build the CLI from a checkout of the repository instead, run `task install` there. Then run"
        ));
    }
}

// release-deb-rpm FR-007: on Debian and Fedora systems the install step gives
// the `.deb`'s and the `.rpm`'s commands. Only the person can run them (with
// their password), so they're pinned, not run.
mod given_the_package_manager_s_delivery_on_debian {
    use super::*;

    fn debian() -> String {
        prompt_for("claude-code", Delivery::PackageManager, LinuxFamily::Debian)
    }

    #[test]
    fn then_it_installs_the_orc_notes_deb_with_the_refusals_own_commands() {
        assert!(debian().contains(&format!(
            "On Debian or Ubuntu, {}. The package puts",
            updates::linux_install_advice(LinuxFamily::Debian)
        )));
    }

    #[test]
    fn then_it_asks_the_user_to_run_the_apt_install_that_needs_their_password() {
        assert!(debian().contains(
            "`sudo apt install` asks for the user's password to install the package, so ask the user to run these commands in a terminal themselves"
        ));
    }

    #[test]
    fn then_it_names_no_arch_package() {
        assert!(!debian().contains("makepkg"));
    }
}

mod given_the_package_manager_s_delivery_on_fedora {
    use super::*;

    fn fedora() -> String {
        prompt_for("claude-code", Delivery::PackageManager, LinuxFamily::Fedora)
    }

    #[test]
    fn then_it_installs_the_orc_notes_rpm_with_the_refusals_own_commands() {
        assert!(fedora().contains(&format!(
            "On Fedora, {}. The package puts",
            updates::linux_install_advice(LinuxFamily::Fedora)
        )));
    }

    #[test]
    fn then_it_asks_the_user_to_run_the_dnf_install_that_needs_their_password() {
        assert!(fedora().contains(
            "`sudo dnf install` asks for the user's password to install the package, so ask the user to run these commands in a terminal themselves"
        ));
    }
}

#[test]
fn given_a_rhel_system_when_the_prompt_is_made_then_it_says_to_enable_epel_and_crb_before_the_rpm_s_commands()
 {
    let prompt = prompt_for("claude-code", Delivery::PackageManager, LinuxFamily::Rhel);
    assert!(
        prompt.contains(&format!(
            "EPEL and CRB must be enabled first, as https://github.com/Hexsis-LLC/orc-notes/blob/main/docs/operations/install.md#fedora-and-rhel says; then {}.",
            updates::linux_install_advice(LinuxFamily::Rhel)
        )),
        "{prompt}"
    );
}

#[test]
fn given_another_linux_system_when_the_prompt_is_made_then_it_points_at_the_release_page() {
    assert!(
        prompt_for("claude-code", Delivery::PackageManager, LinuxFamily::Other).contains(
            "On this Linux system, download the newest Orc Notes package for this system from the release page"
        )
    );
}

mod given_codex {
    use super::*;

    #[test]
    fn then_it_starts_the_session_in_codex() {
        assert!(prompt("codex").contains("--harness codex`"));
    }

    #[test]
    fn then_it_tells_codex_to_read_the_installed_skill_file() {
        assert!(
            prompt("codex")
                .contains("Codex doesn't load Claude Code's skills: read the installed file")
        );
    }
}

mod given_t3_code {
    use super::*;

    #[test]
    fn then_it_starts_the_session_in_t3_code() {
        assert!(prompt("t3-code").contains("--harness t3-code`"));
    }

    #[test]
    fn then_it_tells_the_agent_to_read_the_installed_skill_file() {
        assert!(prompt("t3-code").contains("Read the installed file at the path"));
    }
}

mod given_a_repository_path_and_a_session_name {
    use super::*;

    fn tailored() -> String {
        setup_prompt(&SetupOptions {
            harness: "claude-code".to_owned(),
            repository: Some("~/dev/shop".to_owned()),
            session: Some("lead".to_owned()),
            repository_rule: false,
        })
        .unwrap()
    }

    #[test]
    fn then_it_works_in_that_repository() {
        assert!(tailored().contains("Work in the repository at `~/dev/shop`"));
    }

    #[test]
    fn then_it_starts_that_session() {
        assert!(tailored().contains(&format!("`{CLI} session start lead --harness claude-code`")));
    }
}

mod given_the_repository_rule {
    use super::*;

    fn with_rule() -> String {
        setup_prompt(&SetupOptions {
            harness: "codex".to_owned(),
            repository_rule: true,
            ..Default::default()
        })
        .unwrap()
    }

    #[test]
    fn then_step_5_adds_the_rule_and_step_6_verifies() {
        assert_eq!(
            headings(&with_rule())[4..],
            ["## 5. Add the repository rule", "## 6. Verify"]
        );
    }

    #[test]
    fn then_the_rule_tells_agents_to_use_the_skill_and_keep_it_in_sync() {
        assert!(with_rule().contains(&format!(
            "use the {PRODUCT} skill and keep {PRODUCT} in sync"
        )));
    }
}

mod given_a_harness_or_session_name_the_cli_refuses {
    use super::*;

    #[test]
    fn then_an_unknown_harness_is_refused() {
        let error = setup_prompt(&SetupOptions {
            harness: "cursor".to_owned(),
            ..Default::default()
        })
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::HarnessUnknown);
    }

    #[test]
    fn then_a_session_name_with_a_control_character_is_refused() {
        let error = setup_prompt(&SetupOptions {
            harness: "codex".to_owned(),
            session: Some("a\tb".to_owned()),
            ..Default::default()
        })
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidName);
    }
}

// A person pastes the prompt into an agent, which follows it literally; a
// name from before the rename would install or run the old CLI (rename track
// FR-010).
mod given_every_harness {
    use super::*;
    use orcnotes_core::names::legacy;

    #[test]
    fn then_no_prompt_names_the_cli_or_skill_from_before_the_rename() {
        for harness in ["claude-code", "codex", "t3-code"] {
            let text = prompt(harness);
            assert!(
                !text.contains(&format!("{} ", legacy::CLI))
                    && !text.contains(&format!("skills/{}/", legacy::SKILL))
                    && !text.contains(legacy::PRODUCT),
                "{harness}: {text}"
            );
        }
    }
}
