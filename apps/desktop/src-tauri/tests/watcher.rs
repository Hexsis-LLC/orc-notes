//! Live updates (ADR 0008, FR-019, NFR-004, AC-023): the watcher sees
//! another connection's commit, and the database appearing, within a second.

use ornotes_core::Store;
use ornotes_core::detect::Locator;
use ornotes_core::workspace::{self, InitSource};
use ornotes_desktop::watcher;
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
            watcher::spawn(dir.path().to_path_buf(), move || {
                let _ = tx.send(());
            });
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
