//! A write that waits for the database no longer than it's given
//! (sync-service FR-038, #202): a command's network budget bounds the
//! writes of its send, while another process, such as the app, may hold
//! the database.

use orcnotes_core::{ErrorCode, Store};
use std::sync::mpsc;
use std::time::Duration;

/// Has another connection hold the database in `dir` in a write until
/// `release` sends, once it has started holding it.
fn held(dir: &std::path::Path) -> (mpsc::Sender<()>, std::thread::JoinHandle<()>) {
    let (release, wait) = mpsc::channel::<()>();
    let (started, holding) = mpsc::channel::<()>();
    let dir = dir.to_owned();
    let holder = std::thread::spawn(move || {
        let mut store = Store::open(&dir).unwrap();
        store
            .write(|_| {
                started.send(()).unwrap();
                let _ = wait.recv();
                Ok(())
            })
            .unwrap();
    });
    holding.recv().unwrap();
    (release, holder)
}

mod given_another_connection_holding_the_database {
    use super::*;

    #[test]
    fn when_a_write_waits_less_than_it_is_held_then_it_fails_with_database_busy() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path()).unwrap();
        let (release, holder) = held(dir.path());

        let written = store.write_within(Duration::from_millis(50), |_| Ok(()));

        release.send(()).unwrap();
        holder.join().unwrap();
        assert_eq!(written.unwrap_err().code, ErrorCode::DatabaseBusy);
    }

    #[test]
    fn when_it_is_released_within_the_wait_then_the_write_is_made() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path()).unwrap();
        let (release, holder) = held(dir.path());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            release.send(()).unwrap();
        });

        let written = store.write_within(Duration::from_secs(5), |_| Ok(7));

        holder.join().unwrap();
        assert_eq!(written.unwrap(), 7);
    }

    #[test]
    fn when_a_write_waits_no_time_then_it_fails_with_database_busy() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path()).unwrap();
        let (release, holder) = held(dir.path());

        let written = store.write_within(Duration::ZERO, |_| Ok(()));

        release.send(()).unwrap();
        holder.join().unwrap();
        assert_eq!(written.unwrap_err().code, ErrorCode::DatabaseBusy);
    }
}

mod given_a_write_that_waited_for_the_database {
    use super::*;

    #[test]
    fn when_a_later_write_finds_it_held_then_it_waits_as_any_write_does() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path()).unwrap();
        store.write_within(Duration::ZERO, |_| Ok(())).unwrap();
        let (release, holder) = held(dir.path());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            release.send(()).unwrap();
        });

        let written = store.write(|_| Ok(()));

        holder.join().unwrap();
        assert!(written.is_ok(), "{written:?}");
    }
}
