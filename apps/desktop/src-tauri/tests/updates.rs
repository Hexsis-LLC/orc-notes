//! Updates in the app (FR-036, FR-037, ADR 0011; release-homebrew FR-010):
//! switched on. A check asks for a release only while update checks are on,
//! the automatic one at most once a day; the switch the CLI shares lives in
//! the data folder's settings file; and Settings shows the skill's state.

mod support;

use orcnotes_core::Store;
use orcnotes_core::detect::Locator;
use orcnotes_core::updates::{self, Release, ReleaseSource};
use orcnotes_core::workspace::{self, InitSource};
use orcnotes_desktop::commands;
use orcnotes_desktop::state::AppState;
use serde_json::json;
use std::cell::Cell;

/// A release source that counts how often it's asked: asking is the only
/// way Orc Notes could reach the network.
struct Counting {
    asked: Cell<usize>,
}

impl ReleaseSource for Counting {
    fn latest(&self) -> orcnotes_core::Result<Release> {
        self.asked.set(self.asked.get() + 1);
        Ok(Release {
            version: "9.9.9".to_owned(),
        })
    }
}

// The app's own updater checks only on macOS; on Linux the system package
// manager updates the app (release-arch-linux FR-006).
#[cfg(target_os = "macos")]
mod given_this_build {
    use super::*;

    mod when_check_now_is_pressed {
        use super::*;

        fn act() -> (serde_json::Value, usize) {
            let seeded = support::seeded();
            let source = Counting {
                asked: Cell::new(0),
            };
            let result = commands::check_for_updates_with(&seeded.state, &source).unwrap();
            (result, source.asked.get())
        }

        #[test]
        fn then_the_release_is_asked_for_once() {
            assert_eq!(act().1, 1);
        }

        #[test]
        fn then_the_newer_release_is_reported() {
            assert_eq!(
                act().0["status"]["availability"],
                json!({"state": "newer", "version": "9.9.9"})
            );
        }
    }

    mod when_the_update_status_is_read {
        use super::*;

        #[test]
        fn then_updates_are_on_with_no_reason_and_checks_default_on() {
            let seeded = support::seeded();
            let status = commands::update_status(&seeded.state).unwrap();
            assert_eq!(
                (
                    status["enabled"].clone(),
                    status["reason"].clone(),
                    status["settings"]["check_for_updates"].clone()
                ),
                (json!(true), json!(null), json!(true))
            );
        }
    }

    mod when_the_automatic_check_runs_twice_in_a_day {
        use super::*;

        #[test]
        fn then_the_release_is_asked_for_once() {
            let seeded = support::seeded();
            let source = Counting {
                asked: Cell::new(0),
            };
            let now = time::OffsetDateTime::now_utc();
            commands::automatic_check_with(&seeded.state, &source, now).unwrap();
            commands::automatic_check_with(&seeded.state, &source, now + time::Duration::hours(1))
                .unwrap();
            assert_eq!(source.asked.get(), 1);
        }
    }
}

// The app's own updater checks only on macOS; on Linux the system package
// manager updates the app (release-arch-linux FR-006).
#[cfg(target_os = "macos")]
mod given_update_checks_off {
    use super::*;

    fn setup() -> support::Seeded {
        let seeded = support::seeded();
        commands::set_update_check(&seeded.state, false).unwrap();
        seeded
    }

    #[test]
    fn when_check_now_is_pressed_then_no_release_is_asked_for() {
        let seeded = setup();
        let source = Counting {
            asked: Cell::new(0),
        };
        commands::check_for_updates_with(&seeded.state, &source).unwrap();
        assert_eq!(source.asked.get(), 0);
    }

    #[test]
    fn when_the_automatic_check_runs_then_no_release_is_asked_for() {
        let seeded = setup();
        let source = Counting {
            asked: Cell::new(0),
        };
        commands::automatic_check_with(&seeded.state, &source, time::OffsetDateTime::now_utc())
            .unwrap();
        assert_eq!(source.asked.get(), 0);
    }

    #[test]
    fn when_the_automatic_check_runs_then_it_answers_that_checks_are_off() {
        let seeded = setup();
        let source = Counting {
            asked: Cell::new(0),
        };
        let answer =
            commands::automatic_check_with(&seeded.state, &source, time::OffsetDateTime::now_utc())
                .unwrap();
        assert_eq!(answer, json!({ "outcome": "off" }));
    }

    #[test]
    fn when_the_update_status_is_read_then_it_says_checks_are_off() {
        let seeded = setup();
        assert_eq!(
            commands::update_status(&seeded.state).unwrap()["reason"],
            json!(updates::CHECKS_OFF_REASON)
        );
    }
}

// The update-check switch exists only where the app checks for updates, on
// macOS; Linux refuses it (release-arch-linux FR-006).
#[cfg(target_os = "macos")]
mod given_update_checks_on {
    use super::*;

    mod when_they_are_turned_off_in_settings {
        use super::*;

        #[test]
        fn then_the_settings_file_the_cli_reads_says_off() {
            let seeded = support::seeded();
            commands::set_update_check(&seeded.state, false).unwrap();
            let shared = updates::read(&updates::settings_path(seeded.dir.path())).unwrap();
            assert!(!shared.check_for_updates);
        }

        #[test]
        fn then_the_database_is_untouched() {
            let seeded = support::seeded();
            let database = seeded.dir.path().join("orcnotes.db");
            let before = std::fs::read(&database).unwrap();
            commands::set_update_check(&seeded.state, false).unwrap();
            assert_eq!(std::fs::read(&database).unwrap(), before);
        }
    }
}

// One check asks at a time, so Check now pressed while the automatic check
// asks waits for that one; and every window hears each check start and end,
// so the sidebar and Settings follow it.
#[cfg(target_os = "macos")]
mod given_a_check_already_asking {
    use super::*;

    mod when_check_now_is_pressed {
        use super::*;

        fn act() -> (serde_json::Value, usize) {
            let seeded = support::seeded();
            let source = Counting {
                asked: Cell::new(0),
            };
            let _asking = seeded.state.checks().begin().unwrap();
            let result = commands::check_for_updates_with(&seeded.state, &source).unwrap();
            (result, source.asked.get())
        }

        #[test]
        fn then_no_second_check_asks() {
            assert_eq!(act().1, 0);
        }

        #[test]
        fn then_it_answers_that_a_check_is_running() {
            assert_eq!(act().0["check"], json!({ "outcome": "checking" }));
        }
    }

    #[test]
    fn when_the_update_status_is_read_then_it_says_a_check_is_running() {
        let seeded = support::seeded();
        let _asking = seeded.state.checks().begin().unwrap();
        assert_eq!(
            commands::update_status(&seeded.state).unwrap()["checking"],
            json!(true)
        );
    }

    #[test]
    fn when_the_automatic_check_comes_due_then_it_leaves_the_asking_to_the_running_one() {
        let seeded = support::seeded();
        let source = Counting {
            asked: Cell::new(0),
        };
        let _asking = seeded.state.checks().begin().unwrap();
        commands::automatic_check_with(&seeded.state, &source, time::OffsetDateTime::now_utc())
            .unwrap();
        assert_eq!(source.asked.get(), 0);
    }
}

#[cfg(target_os = "macos")]
mod given_windows_listening_for_checks {
    use super::*;
    use orcnotes_desktop::updater::CheckEvent;
    use std::cell::RefCell;

    /// A release source that fails, as an unreachable GitHub does.
    struct Offline;

    impl ReleaseSource for Offline {
        fn latest(&self) -> orcnotes_core::Result<Release> {
            Err(orcnotes_core::Error::new(
                orcnotes_core::ErrorCode::Io,
                "offline",
            ))
        }
    }

    /// A release source that notes whether the status said a check was
    /// running while it was asked.
    struct Peeking<'a> {
        state: &'a AppState,
        saw: Cell<Option<serde_json::Value>>,
    }

    impl ReleaseSource for Peeking<'_> {
        fn latest(&self) -> orcnotes_core::Result<Release> {
            let status = commands::update_status(self.state).unwrap();
            self.saw.set(Some(status["checking"].clone()));
            Ok(Release {
                version: "9.9.9".to_owned(),
            })
        }
    }

    #[test]
    fn when_check_now_is_pressed_then_they_hear_it_start_then_end() {
        let seeded = support::seeded();
        let source = Counting {
            asked: Cell::new(0),
        };
        let heard = RefCell::new(Vec::new());
        commands::check_for_updates_telling(&seeded.state, &source, &|event| {
            heard.borrow_mut().push(event)
        })
        .unwrap();
        assert_eq!(
            heard.into_inner(),
            vec![CheckEvent::Started, CheckEvent::Finished { error: None }]
        );
    }

    #[test]
    fn when_check_now_fails_then_its_end_carries_the_reason() {
        let seeded = support::seeded();
        let heard = RefCell::new(Vec::new());
        let _ = commands::check_for_updates_telling(&seeded.state, &Offline, &|event| {
            heard.borrow_mut().push(event)
        });
        assert_eq!(
            heard.into_inner().last(),
            Some(&CheckEvent::Finished {
                error: Some("offline".to_owned())
            })
        );
    }

    /// A release source that panics, as a bug in the updater would.
    struct Panicking;

    impl ReleaseSource for Panicking {
        fn latest(&self) -> orcnotes_core::Result<Release> {
            panic!("the updater broke");
        }
    }

    // A check that never returns still says it ended, so no window keeps
    // showing it running (PR #170 review, Low).
    #[test]
    fn when_check_now_panics_then_they_hear_it_end_with_a_reason() {
        let seeded = support::seeded();
        let heard = RefCell::new(Vec::new());
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            commands::check_for_updates_telling(&seeded.state, &Panicking, &|event| {
                heard.borrow_mut().push(event)
            })
        }));
        assert!(matches!(
            heard.into_inner().last(),
            Some(CheckEvent::Finished { error: Some(_) })
        ));
    }

    #[test]
    fn when_check_now_asks_then_the_status_says_a_check_is_running() {
        let seeded = support::seeded();
        let source = Peeking {
            state: &seeded.state,
            saw: Cell::new(None),
        };
        commands::check_for_updates_with(&seeded.state, &source).unwrap();
        assert_eq!(source.saw.take(), Some(json!(true)));
    }

    #[test]
    fn when_check_now_ends_then_the_status_no_longer_says_a_check_is_running() {
        let seeded = support::seeded();
        let _ = commands::check_for_updates_with(&seeded.state, &Offline);
        assert_eq!(
            commands::update_status(&seeded.state).unwrap()["checking"],
            json!(false)
        );
    }

    #[test]
    fn when_the_automatic_check_comes_due_then_they_hear_it_start_then_end() {
        let seeded = support::seeded();
        let source = Counting {
            asked: Cell::new(0),
        };
        let heard = RefCell::new(Vec::new());
        commands::automatic_check_telling(
            &seeded.state,
            &source,
            time::OffsetDateTime::now_utc(),
            &|event| heard.borrow_mut().push(event),
        )
        .unwrap();
        assert_eq!(
            heard.into_inner(),
            vec![CheckEvent::Started, CheckEvent::Finished { error: None }]
        );
    }

    #[test]
    fn when_the_automatic_check_isnt_due_then_they_hear_nothing() {
        let seeded = support::seeded();
        let source = Counting {
            asked: Cell::new(0),
        };
        let now = time::OffsetDateTime::now_utc();
        commands::automatic_check_with(&seeded.state, &source, now).unwrap();
        let heard = RefCell::new(Vec::new());
        commands::automatic_check_telling(
            &seeded.state,
            &source,
            now + time::Duration::hours(1),
            &|event| heard.borrow_mut().push(event),
        )
        .unwrap();
        assert!(heard.into_inner().is_empty());
    }
}

mod given_a_workspace_whose_repository_holds_an_old_skill_copy {
    use super::*;

    /// A data folder with workspace `repo`, whose repository holds a copy of
    /// the skill written by version 0.0.1, and Claude Code's folder.
    fn with_old_copy() -> (
        tempfile::TempDir,
        tempfile::TempDir,
        AppState,
        tempfile::TempDir,
    ) {
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let root = repo.path().canonicalize().unwrap();
        let mut store = Store::open(data.path()).unwrap();
        store
            .write(|tx| {
                workspace::init(
                    tx,
                    &Locator::Repository(root.clone()),
                    None,
                    &InitSource::Baseline,
                )
            })
            .unwrap();
        drop(store);
        let skill = root.join(".claude/skills/orcnotes/SKILL.md");
        std::fs::create_dir_all(skill.parent().unwrap()).unwrap();
        std::fs::write(
            &skill,
            "# Orc Notes\n<!-- orcnotes-skill-version: 0.0.1 content: 0000000000000000 -->\n",
        )
        .unwrap();
        let (state, home) = support::state(data.path());
        (data, repo, state, home)
    }

    mod when_settings_reads_the_versions {
        use super::*;

        #[test]
        fn then_the_copy_is_listed_as_outdated() {
            let (_data, repo, state, _home) = with_old_copy();
            let versions = commands::app_versions(&state).unwrap();
            let copies = versions["project_copies"].as_array().unwrap();
            assert_eq!(
                (
                    copies.len(),
                    copies[0]["copy"].clone(),
                    copies[0]["path"]
                        .as_str()
                        .unwrap()
                        .starts_with(&repo.path().canonicalize().unwrap().display().to_string())
                ),
                (1, json!("outdated"), true)
            );
        }

        #[test]
        fn then_the_bundled_skills_hash_and_acknowledgement_show() {
            let (_data, _repo, state, _home) = with_old_copy();
            let skill = commands::app_versions(&state).unwrap()["skill"].clone();
            assert_eq!(
                (skill["content"].clone(), skill["acknowledged"].clone()),
                (json!(orcnotes_core::skill::CONTENT_HASH), json!(false))
            );
        }

        #[test]
        fn then_the_about_details_name_the_licence_and_the_data_folder() {
            let (data, _repo, state, _home) = with_old_copy();
            let about = commands::app_versions(&state).unwrap()["about"].clone();
            assert_eq!(
                (about["license"].clone(), about["data_dir"].clone()),
                (json!("MIT"), json!(data.path().display().to_string()))
            );
        }
    }
}

// The install's state lives in the app, so a Settings opened again, or a
// second hand-off, sees an install that's already under way or done
// (release-homebrew FR-010, review M5).
mod given_an_install_under_way {
    use super::*;

    fn setup() -> support::Seeded {
        let seeded = support::seeded();
        seeded.state.install().begin().unwrap();
        seeded.state.install().progress(40, Some(100));
        seeded
    }

    #[test]
    fn when_another_install_is_asked_for_then_it_is_refused_as_in_progress() {
        let seeded = setup();
        assert_eq!(
            seeded.state.install().begin().unwrap_err().code,
            "UPDATE_IN_PROGRESS"
        );
    }

    #[test]
    fn when_the_update_status_is_read_then_it_shows_the_download_so_far() {
        let seeded = setup();
        assert_eq!(
            commands::update_status(&seeded.state).unwrap()["install"],
            json!({"state": "installing", "downloaded": 40, "total": 100})
        );
    }
}

mod given_an_install_that_finished {
    use super::*;

    fn setup() -> support::Seeded {
        let seeded = support::seeded();
        seeded.state.install().begin().unwrap();
        seeded.state.install().finish(Some("0.3.1".to_owned()));
        seeded
    }

    #[test]
    fn when_the_update_status_is_read_then_it_waits_for_a_restart() {
        let seeded = setup();
        assert_eq!(
            commands::update_status(&seeded.state).unwrap()["install"],
            json!({"state": "installed", "version": "0.3.1"})
        );
    }

    #[test]
    fn when_another_install_is_asked_for_then_it_is_refused_until_a_restart() {
        let seeded = setup();
        assert_eq!(
            seeded.state.install().begin().unwrap_err().code,
            "UPDATE_INSTALLED"
        );
    }
}

#[test]
fn given_an_install_that_failed_when_another_is_asked_for_then_it_begins() {
    let seeded = support::seeded();
    seeded.state.install().begin().unwrap();
    seeded.state.install().fail();
    assert!(seeded.state.install().begin().is_ok());
}

#[test]
fn given_no_install_when_the_update_status_is_read_then_it_shows_none() {
    let seeded = support::seeded();
    assert_eq!(
        commands::update_status(&seeded.state).unwrap()["install"],
        json!({"state": "idle"})
    );
}

// On Linux the system package manager updates the app: nothing is checked,
// so no release source is ever asked, and the status gives the commands
// that update the package (release-arch-linux FR-006, AC-006).
#[cfg(target_os = "linux")]
mod given_linux {
    use super::*;

    mod when_check_now_is_pressed {
        use super::*;

        fn act() -> (
            Result<serde_json::Value, orcnotes_desktop::error::CommandError>,
            usize,
        ) {
            let seeded = support::seeded();
            let source = Counting {
                asked: Cell::new(0),
            };
            let result = commands::check_for_updates_with(&seeded.state, &source);
            (result, source.asked.get())
        }

        #[test]
        fn then_it_is_refused_with_updates_from_package_manager() {
            assert_eq!(act().0.unwrap_err().code, "UPDATES_FROM_PACKAGE_MANAGER");
        }

        #[test]
        fn then_no_release_is_asked_for() {
            assert_eq!(act().1, 0);
        }
    }

    #[test]
    fn when_the_automatic_check_runs_then_no_release_is_asked_for() {
        let seeded = support::seeded();
        let source = Counting {
            asked: Cell::new(0),
        };
        commands::automatic_check_with(&seeded.state, &source, time::OffsetDateTime::now_utc())
            .unwrap();
        assert_eq!(source.asked.get(), 0);
    }

    // There are no update checks to switch on Linux, as `orcnotes update
    // checks` refuses there too.
    mod when_the_update_check_switch_is_set {
        use super::*;

        fn act() -> (support::Seeded, orcnotes_desktop::error::CommandError) {
            let seeded = support::seeded();
            let error = commands::set_update_check(&seeded.state, false).unwrap_err();
            (seeded, error)
        }

        #[test]
        fn then_it_is_refused_with_updates_from_package_manager() {
            assert_eq!(act().1.code, "UPDATES_FROM_PACKAGE_MANAGER");
        }

        #[test]
        fn then_no_settings_file_is_written() {
            let (seeded, _error) = act();
            assert!(!updates::settings_path(seeded.state.dir()).exists());
        }
    }

    mod when_the_update_status_is_read {
        use super::*;

        fn act() -> serde_json::Value {
            let seeded = support::seeded();
            commands::update_status(&seeded.state).unwrap()
        }

        #[test]
        fn then_the_app_cannot_update_itself_and_says_the_package_manager_does() {
            let status = act();
            assert_eq!(
                (status["enabled"].clone(), status["delivery"].clone()),
                (json!(false), json!("package_manager"))
            );
        }

        #[test]
        fn then_it_gives_the_commands_that_update_the_package() {
            assert_eq!(
                act()["package_update_commands"],
                json!(updates::update_commands())
            );
        }
    }
}

// On Windows the person runs the newest installer to update: nothing is
// checked, so no release source is ever asked (windows-release FR-004).
#[cfg(windows)]
mod given_windows {
    use super::*;

    mod when_check_now_is_asked_for {
        use super::*;

        fn act() -> (String, usize) {
            let seeded = support::seeded();
            let source = Counting {
                asked: Cell::new(0),
            };
            let error = commands::check_for_updates_with(&seeded.state, &source).unwrap_err();
            (error.code, source.asked.get())
        }

        #[test]
        fn then_it_is_refused_with_updates_from_installer() {
            assert_eq!(act().0, "UPDATES_FROM_INSTALLER");
        }

        #[test]
        fn then_no_release_is_asked_for() {
            assert_eq!(act().1, 0);
        }
    }

    #[test]
    fn when_the_automatic_check_runs_then_no_release_is_asked_for() {
        let seeded = support::seeded();
        let source = Counting {
            asked: Cell::new(0),
        };
        commands::automatic_check_with(&seeded.state, &source, time::OffsetDateTime::now_utc())
            .unwrap();
        assert_eq!(source.asked.get(), 0);
    }

    #[test]
    fn when_the_update_check_switch_is_set_then_no_settings_file_is_written() {
        let seeded = support::seeded();
        let _ = commands::set_update_check(&seeded.state, false);
        assert!(!updates::settings_path(seeded.state.dir()).exists());
    }
}

// Every update action the app refuses goes through this one guard, readable
// on any platform. Only the person can run an installer, so its link is
// pinned, not run (windows-release FR-004, FR-005).
mod given_an_update_action {
    use super::*;
    use orcnotes_core::updates::Delivery;
    use orcnotes_desktop::updater::refuse_without_updater;

    mod when_the_windows_installer_delivers_updates {
        use super::*;

        fn act() -> orcnotes_desktop::error::CommandError {
            refuse_without_updater(Delivery::Installer).unwrap_err()
        }

        #[test]
        fn then_it_is_refused_with_updates_from_installer() {
            assert_eq!(act().code, "UPDATES_FROM_INSTALLER");
        }

        #[test]
        fn then_the_details_give_the_newest_installer() {
            assert_eq!(
                act().details,
                Some(json!({
                    "download": "https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_x64-setup.exe"
                }))
            );
        }
    }

    #[test]
    fn when_the_package_manager_delivers_updates_then_it_is_refused_with_its_code() {
        assert_eq!(
            refuse_without_updater(Delivery::PackageManager)
                .unwrap_err()
                .code,
            "UPDATES_FROM_PACKAGE_MANAGER"
        );
    }

    #[test]
    fn when_the_apps_updater_delivers_updates_then_it_goes_ahead() {
        assert!(refuse_without_updater(Delivery::AppUpdater).is_ok());
    }
}

// On a Debian or Fedora system the app's update refusals give the `.deb`'s or
// the `.rpm`'s commands, which Settings shows (release-deb-rpm FR-007,
// AC-007). Only the person can run them, so they're pinned, not run.
mod given_a_debian_or_fedora_system {
    use super::*;
    use orcnotes_core::updates::LinuxFamily;
    use orcnotes_desktop::updater;

    #[test]
    fn when_an_update_is_refused_on_debian_then_its_details_list_the_debs_commands() {
        let error = updater::from_package_manager_on(LinuxFamily::Debian);
        assert_eq!(
            error.details,
            Some(json!({ "commands": LinuxFamily::Debian.update_commands() }))
        );
    }

    #[test]
    fn when_an_update_is_refused_on_fedora_then_its_details_list_the_rpms_command() {
        let error = updater::from_package_manager_on(LinuxFamily::Fedora);
        assert_eq!(
            error.details,
            Some(json!({ "commands": LinuxFamily::Fedora.update_commands() }))
        );
    }
}
