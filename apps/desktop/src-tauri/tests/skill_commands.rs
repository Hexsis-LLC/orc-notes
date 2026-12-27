//! The skill commands, the only ones that write, and only the skill's file
//! (FR-022, AC-025). They run against a temporary skill path.

mod support;

use orcnotes_desktop::commands;
use orcnotes_desktop::state::AppState;
use std::path::PathBuf;

/// A state with no database, on a host whose Claude Code folder is
/// temporary.
fn state() -> (tempfile::TempDir, AppState, tempfile::TempDir) {
    let data = tempfile::tempdir().unwrap();
    let (state, home) = support::state(data.path());
    (data, state, home)
}

fn skill_path() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("skills").join("orcnotes").join("SKILL.md");
    (dir, path)
}

mod given_no_installed_skill {
    use super::*;

    #[test]
    fn when_it_is_installed_then_it_reports_the_apps_version() {
        let (_dir, path) = skill_path();
        let status = commands::skill_install_at("claude-code", &path).unwrap();
        assert_eq!(
            (&status["installed"], &status["version"]),
            (
                &serde_json::json!(true),
                &serde_json::json!(orcnotes_core::VERSION)
            )
        );
    }

    #[test]
    fn when_it_is_updated_then_it_is_refused_as_missing() {
        let (_dir, path) = skill_path();
        assert_eq!(
            commands::skill_update_at("claude-code", &path)
                .unwrap_err()
                .code,
            "SKILL_MISSING"
        );
    }

    #[test]
    fn when_it_is_removed_then_it_is_refused_as_no_change() {
        let (_dir, path) = skill_path();
        assert_eq!(
            commands::skill_remove_at("claude-code", &path)
                .unwrap_err()
                .code,
            "NO_CHANGE"
        );
    }
}

mod given_an_older_installed_skill {
    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf) {
        let (dir, path) = skill_path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "old\n<!-- orcnotes-skill-version: 0.0.1 -->\n").unwrap();
        (dir, path)
    }

    #[test]
    fn when_it_is_updated_then_it_is_at_the_apps_version() {
        let (_dir, path) = setup();
        let status = commands::skill_update_at("claude-code", &path).unwrap();
        assert_eq!(status["version"], serde_json::json!(orcnotes_core::VERSION));
    }

    #[test]
    fn when_it_is_removed_then_it_is_reported_not_installed() {
        let (_dir, path) = setup();
        let status = commands::skill_remove_at("claude-code", &path).unwrap();
        assert_eq!(
            (&status["installed"], path.exists()),
            (&serde_json::json!(false), false)
        );
    }
}

mod given_a_skill_file_orc_notes_didnt_write {
    use super::*;

    const FOREIGN: &str = "---\nname: orcnotes\n---\nSomeone else's.\n";

    fn setup() -> (tempfile::TempDir, PathBuf) {
        let (dir, path) = skill_path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, FOREIGN).unwrap();
        (dir, path)
    }

    #[test]
    fn then_its_state_is_foreign() {
        let (_dir, path) = setup();
        let status = orcnotes_desktop::versions::skill_status_at("claude-code", &path).unwrap();
        assert_eq!(status.copy, "foreign");
    }

    #[test]
    fn when_each_action_runs_then_it_is_refused_and_the_file_is_left_as_it_was() {
        for action in [
            commands::skill_install_at,
            commands::skill_update_at,
            commands::skill_remove_at,
        ] {
            let (_dir, path) = setup();
            let error = action("claude-code", &path).unwrap_err();
            assert_eq!(
                (error.code.as_str(), std::fs::read_to_string(&path).unwrap()),
                ("SKILL_FOREIGN_COPY", FOREIGN.to_owned())
            );
        }
    }
}

mod given_a_harness_without_a_skill {
    use super::*;

    #[test]
    fn when_its_skill_is_installed_then_it_is_refused_as_unknown() {
        let (_data, state, _home) = state();
        assert_eq!(
            commands::skill_install(&state, "codex").unwrap_err().code,
            "HARNESS_UNKNOWN"
        );
    }
}
