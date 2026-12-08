//! Live updates (ADR 0008, FR-019, NFR-004, AC-023): the watcher sees
//! another connection's commit, and the database appearing, within a second.

mod support;

use orcnotes_core::Store;
use orcnotes_core::detect::Locator;
use orcnotes_core::workspace::{self, InitSource};
use orcnotes_desktop::watcher;
use std::sync::mpsc;
use std::time::Duration;

fn init(dir: &std::path::Path, name: &str) {
    let mut store = Store::open(dir).unwrap();
    store
        .write(|tx| {
            workspace::init(
                tx,
                &Locator::Named(name.to_owned()),
                None,
                &InitSource::Empty,
            )
        })
        .unwrap();
}

mod given_the_watcher_on_a_database {
    use super::*;

    mod when_another_connection_commits {
        use super::*;

        #[test]
        fn then_the_change_is_reported_within_1_second() {
            let dir = tempfile::tempdir().unwrap();
            init(dir.path(), "one");
            let (tx, rx) = mpsc::channel();
            watcher::spawn(
                dir.path().to_path_buf(),
                move || {
                    let _ = tx.send(());
                },
                |_| {},
                || {},
            );
            std::thread::sleep(watcher::INTERVAL * 2);

            init(dir.path(), "two");

            assert!(rx.recv_timeout(Duration::from_secs(1)).is_ok());
        }
    }

    mod when_nothing_commits {
        use super::*;

        #[test]
        fn then_nothing_is_reported() {
            let dir = tempfile::tempdir().unwrap();
            init(dir.path(), "one");
            let mut watcher = watcher::Watcher::new(dir.path());
            watcher.poll();

            assert!(!watcher.poll());
        }
    }
}

mod given_the_watcher_on_a_missing_database {
    use super::*;

    mod when_the_database_appears {
        use super::*;

        #[test]
        fn then_the_change_is_reported() {
            let dir = tempfile::tempdir().unwrap();
            let mut watcher = watcher::Watcher::new(dir.path());
            watcher.poll();

            init(dir.path(), "one");

            assert!(watcher.poll());
        }
    }
}

/// A second database with workspace `name`, built beside the first so it
/// can be renamed over it, as `mv` puts a backup back in place.
fn replacement(dir: &std::path::Path, name: &str) -> tempfile::TempDir {
    let other = tempfile::tempdir_in(dir).unwrap();
    init(other.path(), name);
    other
}

mod given_the_watcher_on_a_database_that_is_replaced {
    use super::*;

    mod when_another_database_is_renamed_over_it {
        use super::*;

        #[test]
        fn then_the_change_is_reported() {
            let dir = tempfile::tempdir().unwrap();
            init(dir.path(), "one");
            let mut watcher = watcher::Watcher::new(dir.path());
            watcher.poll();
            let other = replacement(dir.path(), "two");

            std::fs::rename(
                other.path().join("orcnotes.db"),
                dir.path().join("orcnotes.db"),
            )
            .unwrap();

            assert!(watcher.poll());
        }
    }

    mod when_it_is_deleted {
        use super::*;

        #[test]
        fn then_the_change_is_reported() {
            let dir = tempfile::tempdir().unwrap();
            init(dir.path(), "one");
            let mut watcher = watcher::Watcher::new(dir.path());
            watcher.poll();

            std::fs::remove_file(dir.path().join("orcnotes.db")).unwrap();

            assert!(watcher.poll());
        }
    }
}

mod given_the_app_reading_a_database_that_is_replaced {
    use super::*;
    use orcnotes_desktop::commands;

    mod when_another_database_is_renamed_over_it {
        use super::*;

        #[test]
        fn then_the_next_read_reads_the_new_file() {
            let dir = tempfile::tempdir().unwrap();
            init(dir.path(), "one");
            let (state, _home) = support::state(dir.path());
            commands::workspaces(&state).unwrap();
            let other = replacement(dir.path(), "two");
            std::fs::rename(
                other.path().join("orcnotes.db"),
                dir.path().join("orcnotes.db"),
            )
            .unwrap();

            let names: Vec<String> = commands::workspaces(&state).unwrap()["workspaces"]
                .as_array()
                .unwrap()
                .iter()
                .map(|w| w["name"].as_str().unwrap().to_owned())
                .collect();

            assert_eq!(names, ["two"]);
        }
    }

    mod when_it_is_deleted {
        use super::*;

        #[test]
        fn then_the_next_read_says_the_database_is_missing() {
            let dir = tempfile::tempdir().unwrap();
            init(dir.path(), "one");
            let (state, _home) = support::state(dir.path());
            commands::workspaces(&state).unwrap();

            std::fs::remove_file(dir.path().join("orcnotes.db")).unwrap();

            assert_eq!(
                commands::workspaces(&state).unwrap_err().code,
                "DATABASE_MISSING"
            );
        }
    }
}

mod given_the_watcher_on_a_data_folder_with_sync_settings {
    use super::*;

    fn setup() -> (tempfile::TempDir, watcher::Watcher) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("sync.json"), "{}").unwrap();
        let mut watcher = watcher::Watcher::new(dir.path());
        watcher.poll_settings();
        (dir, watcher)
    }

    #[test]
    fn when_nothing_changes_then_nothing_is_reported() {
        let (_dir, mut watcher) = setup();

        let changed = watcher.poll_settings();

        assert_eq!(changed, None);
    }

    #[test]
    fn when_a_token_is_written_then_the_change_is_reported() {
        let (dir, mut watcher) = setup();

        std::fs::write(dir.path().join("sync-token"), "token").unwrap();

        assert!(watcher.poll_settings().is_some());
    }

    #[test]
    fn when_the_settings_are_removed_then_the_change_is_reported() {
        let (dir, mut watcher) = setup();

        std::fs::remove_file(dir.path().join("sync.json")).unwrap();

        assert!(watcher.poll_settings().is_some());
    }
}

// The sidebar's update offer and Settings follow `orcnotes update checks`
// run from the CLI, which writes the data folder's `settings.json` (PR #170
// review, Medium).
mod given_the_watcher_on_a_data_folder_with_update_settings {
    use super::*;

    fn setup() -> (tempfile::TempDir, watcher::Watcher) {
        let dir = tempfile::tempdir().unwrap();
        let path = orcnotes_core::updates::settings_path(dir.path());
        orcnotes_core::updates::set_check_for_updates(&path, true).unwrap();
        let mut watcher = watcher::Watcher::new(dir.path());
        watcher.poll_update_settings();
        (dir, watcher)
    }

    #[test]
    fn when_nothing_changes_then_nothing_is_reported() {
        let (_dir, mut watcher) = setup();

        assert!(!watcher.poll_update_settings());
    }

    #[test]
    fn when_update_checks_are_turned_off_from_outside_then_the_change_is_reported() {
        let (dir, mut watcher) = setup();
        let path = orcnotes_core::updates::settings_path(dir.path());

        orcnotes_core::updates::set_check_for_updates(&path, false).unwrap();

        assert!(watcher.poll_update_settings());
    }
}
