//! How the app finds its data folder after the rename (rename track FR-004,
//! review round 1): only an installed release build moves the data from
//! before the rename, and every other build says how to move it. Every test
//! uses a temporary app-data folder.

mod support;

use orcnotes_core::names::{self, legacy};
use orcnotes_core::store::Store;
use orcnotes_desktop::commands;
use orcnotes_desktop::state::AppState;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// A temporary app-data folder whose old data folder holds a database.
fn with_old_folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("app-data");
    let seed = dir.path().join("seed");
    Store::open(&seed).unwrap();
    std::fs::create_dir_all(&base).unwrap();
    let old = base.join(legacy::IDENTIFIER);
    std::fs::rename(&seed, &old).unwrap();
    std::fs::rename(
        old.join(names::DATABASE_FILE),
        old.join(legacy::DATABASE_FILE),
    )
    .unwrap();
    (dir, base)
}

fn state(dir: &Path, base: &Path, allow_move: bool) -> AppState {
    AppState::resolving(
        base.to_path_buf(),
        allow_move,
        Vec::new(),
        support::host(&dir.join("claude")),
    )
}

mod given_a_build_that_may_not_move_the_data {
    use super::*;

    fn act() -> (tempfile::TempDir, PathBuf, Value) {
        let (dir, base) = with_old_folder();
        let app = state(dir.path(), &base, false);
        let status = commands::database_status(&app).unwrap();
        (dir, base, status)
    }

    #[test]
    fn when_it_starts_then_the_old_folder_is_left_where_it_is() {
        let (_dir, base, _) = act();
        assert!(
            base.join(legacy::IDENTIFIER)
                .join(legacy::DATABASE_FILE)
                .is_file()
        );
    }

    #[test]
    fn when_it_starts_then_it_says_the_data_hasnt_moved() {
        let (_dir, _base, status) = act();
        assert_eq!(status["state"], "blocked");
        assert_eq!(status["code"], "DATA_NOT_MOVED");
    }

    #[test]
    fn when_it_starts_then_it_says_to_run_the_cli() {
        let (_dir, _base, status) = act();
        assert!(
            status["message"].as_str().unwrap().contains("orcnotes"),
            "{status}"
        );
    }
}

mod given_an_installed_release_build {
    use super::*;

    #[test]
    fn when_it_starts_then_it_moves_the_data_and_reads_it() {
        let (dir, base) = with_old_folder();
        let app = state(dir.path(), &base, true);
        assert_eq!(commands::database_status(&app).unwrap()["state"], "ready");
        assert!(
            base.join(names::IDENTIFIER)
                .join(names::DATABASE_FILE)
                .is_file()
        );
    }
}

mod given_the_running_build {
    use orcnotes_desktop::state::may_move_data;

    // Tests run debug builds, which never move real data.
    #[test]
    fn then_a_debug_build_may_not_move_the_data() {
        assert!(!may_move_data());
    }
}
