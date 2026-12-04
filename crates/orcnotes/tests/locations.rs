//! Where each workspace lives (workspace-locations FR-001, FR-002): a
//! named workspace keeps the folder it was made in.

mod support;

use orcnotes_core::workspace::{self, Location, LocationKind};
use serde_json::Value;
use std::path::{Path, PathBuf};
use support::Env;

mod given_a_folder_outside_any_repository {
    use super::*;

    mod when_a_workspace_is_made_there_with_workspace {
        use super::*;

        fn act() -> Env {
            let env = Env::new();
            run_ok(&env, &env.outside(), &["init", "--workspace", "q"]);
            env
        }

        #[test]
        fn then_its_location_is_that_folder() {
            let env = act();
            assert_eq!(
                location_in(&env.data, "q"),
                Some(folder(&env.outside().canonicalize().unwrap()))
            );
        }
    }
}

#[test]
fn given_a_repository_when_its_workspace_is_made_then_its_location_is_the_repository() {
    let env = Env::new();
    env.ok(&["init"]);
    let root = env.repo.canonicalize().unwrap();
    assert_eq!(
        location_in(&env.data, "repo"),
        Some(Location {
            path: root.to_string_lossy().into_owned(),
            kind: LocationKind::Repository,
        })
    );
}

/// A named workspace from before 0.5.1, which recorded no folder.
mod given_a_named_workspace_with_no_folder {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
        run_ok(&env, &env.outside(), &["init", "--workspace", "q"]);
        env.sql("DELETE FROM sync_state WHERE key LIKE 'folder:%'");
        env
    }

    #[test]
    fn when_a_session_starts_in_it_from_a_folder_then_that_folder_is_its_location() {
        let env = setup();
        let here = another_folder(&env, "work");

        start_in(&env, &here, "s1");

        assert_eq!(location_in(&env.data, "q"), Some(folder(&here)));
    }

    #[test]
    fn when_a_session_resumes_in_it_from_a_folder_then_that_folder_is_its_location() {
        let env = setup();
        let here = another_folder(&env, "work");
        start_in(&env, &here, "s1");
        env.sql("DELETE FROM sync_state WHERE key LIKE 'folder:%'");

        run_ok(
            &env,
            &here,
            &["--workspace", "q", "session", "resume", "s1"],
        );

        assert_eq!(location_in(&env.data, "q"), Some(folder(&here)));
    }

    #[test]
    fn when_a_later_session_starts_from_another_folder_then_the_first_folder_stays() {
        let env = setup();
        let first = another_folder(&env, "first");
        let second = another_folder(&env, "second");
        start_in(&env, &first, "s1");

        start_in(&env, &second, "s2");

        assert_eq!(location_in(&env.data, "q"), Some(folder(&first)));
    }
}

// Utilities ----------------------------------------------------------------

/// Runs the CLI in `dir`, requiring success.
fn run_ok(env: &Env, dir: &Path, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run_with(dir, &all, &[]);
    assert_eq!(
        run.code, 0,
        "orcnotes {all:?} failed: {}{}",
        run.stdout, run.stderr
    );
    run.json()
}

/// Starts the session `name` in the workspace `q` from `dir`.
fn start_in(env: &Env, dir: &Path, name: &str) {
    run_ok(
        env,
        dir,
        &[
            "--workspace",
            "q",
            "session",
            "start",
            name,
            "--harness",
            "claude-code",
        ],
    );
}

/// A new folder outside any repository, other than [`Env::outside`], by
/// its canonical path.
fn another_folder(env: &Env, name: &str) -> PathBuf {
    let dir = env.root.path().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn folder(path: &Path) -> Location {
    Location {
        path: path.to_string_lossy().into_owned(),
        kind: LocationKind::Folder,
    }
}

/// The location of the workspace `name` in the database in `dir`.
fn location_in(dir: &Path, name: &str) -> Option<Location> {
    let mut store = orcnotes_core::Store::open(dir).unwrap();
    store
        .read(|tx| {
            let found = workspace::find_by_name(tx, name)?;
            workspace::location(tx, &found)
        })
        .unwrap()
}
