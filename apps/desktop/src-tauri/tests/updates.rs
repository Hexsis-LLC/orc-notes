//! Updates in the app (FR-036, FR-037, ADR 0011): built and switched off. A
//! check never asks for a release, the switch the CLI shares lives in the
//! data folder's settings file, and Settings shows the skill's state.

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

mod given_this_build {
    use super::*;

    mod when_check_now_is_pressed {
        use super::*;

        #[test]
        fn then_no_release_is_asked_for_and_it_says_why() {
            let seeded = support::seeded();
            let source = Counting {
                asked: Cell::new(0),
            };
            let result = commands::check_for_updates_with(&seeded.state, &source).unwrap();
            assert_eq!(
                (result["check"].clone(), source.asked.get()),
                (
                    json!({"outcome": "disabled", "reason": updates::DISABLED_REASON}),
                    0
                )
            );
        }

        #[test]
        fn then_the_apps_own_check_answers_disabled_too() {
            let seeded = support::seeded();
            assert_eq!(
                commands::check_for_updates(&seeded.state).unwrap()["check"]["outcome"],
                json!("disabled")
            );
        }
    }

    mod when_the_update_status_is_read {
        use super::*;

        #[test]
        fn then_updates_are_off_with_the_reason_and_checks_default_on() {
            let seeded = support::seeded();
            let status = commands::update_status(&seeded.state).unwrap();
            assert_eq!(
                (
                    status["enabled"].clone(),
                    status["reason"].clone(),
                    status["settings"]["check_for_updates"].clone()
                ),
                (json!(false), json!(updates::DISABLED_REASON), json!(true))
            );
        }
    }
}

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
