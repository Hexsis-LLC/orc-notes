//! The app's sync worker and its three commands, against the phase 1 sync
//! service started in process (sync-service FR-013, AC-013).

mod support;

use orcnotes_desktop::commands;
use orcnotes_desktop::state::AppState;
use orcnotes_desktop::sync::{Live, Stream, backoff};
use serde_json::Value;
use std::time::{Duration, Instant};
use support::sync_service::SyncService;
use tempfile::TempDir;

/// An app state on an empty data folder, with its Claude Code folder.
fn app() -> (TempDir, TempDir, AppState) {
    let dir = tempfile::tempdir().unwrap();
    let (state, home) = support::state(dir.path());
    (dir, home, state)
}

/// Starts the state's sync worker.
fn start_worker(state: &AppState) {
    state.sync().spawn(state.dir(), || {});
}

/// Waits up to ten seconds for the worker to know what `done` asks for.
fn wait_for(state: &AppState, done: impl Fn(&Live) -> bool) -> Live {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let live = state.sync().live();
        if done(&live) || Instant::now() > deadline {
            return live;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn is_live(live: &Live) -> bool {
    matches!(live.stream, Stream::Live { .. })
}

/// A machine added on a running service and connected through the app.
struct Connected {
    service: SyncService,
    uid: String,
    _dir: TempDir,
    _home: TempDir,
    state: AppState,
}

fn connected() -> Connected {
    let service = SyncService::start();
    let (uid, token) = service.add_machine("mac");
    let (dir, home, state) = app();
    commands::sync_connect(&state, &service.url(), &token, true).unwrap();
    Connected {
        service,
        uid,
        _dir: dir,
        _home: home,
        state,
    }
}

mod given_the_reconnect_waits {
    use super::*;

    #[test]
    fn then_they_double_from_one_second() {
        let waits: Vec<u64> = (1..=5).map(|attempt| backoff(attempt).as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 16]);
    }

    #[test]
    fn then_they_stop_at_thirty_seconds() {
        assert_eq!(backoff(6).as_secs(), 30);
    }

    #[test]
    fn then_a_long_run_of_attempts_still_waits_thirty_seconds() {
        assert_eq!(backoff(500).as_secs(), 30);
    }
}

mod given_a_machine_that_isnt_connected {
    use super::*;

    #[test]
    fn when_the_worker_starts_then_its_stream_is_off() {
        let (_dir, _home, state) = app();

        start_worker(&state);

        assert_eq!(state.sync().live().stream, Stream::Off);
    }

    #[test]
    fn when_its_status_is_read_then_it_isnt_connected() {
        let (_dir, _home, state) = app();

        let status = commands::sync_status(&state).unwrap();

        assert_eq!(status["connected"], false);
    }
}

mod given_a_connected_machine {
    use super::*;

    mod when_the_worker_starts {
        use super::*;

        fn act() -> (Connected, Live) {
            let connected = connected();
            start_worker(&connected.state);
            let live = wait_for(&connected.state, |live| {
                is_live(live) && !live.machines.is_empty()
            });
            (connected, live)
        }

        #[test]
        fn then_its_stream_goes_live() {
            let (_connected, live) = act();
            assert!(is_live(&live), "{live:?}");
        }

        #[test]
        fn then_the_service_shows_this_machine_live() {
            let (_connected, live) = act();
            let this = live.machines.iter().find(|machine| machine.this).unwrap();
            assert_eq!(this.status, "live");
        }

        #[test]
        fn then_its_status_command_says_live() {
            let (connected, _) = act();
            let status: Value = commands::sync_status(&connected.state).unwrap();
            assert_eq!(status["stream"]["state"], "live");
        }
    }

    #[test]
    fn when_another_machine_is_added_then_the_worker_sees_it() {
        let connected = connected();
        start_worker(&connected.state);
        wait_for(&connected.state, is_live);

        connected.service.add_machine("omarchy");

        let live = wait_for(&connected.state, |live| {
            live.machines
                .iter()
                .any(|machine| machine.name == "omarchy")
        });
        assert!(
            live.machines
                .iter()
                .any(|machine| machine.name == "omarchy")
        );
    }

    #[test]
    fn when_the_service_stops_then_the_worker_retries() {
        let mut connected = connected();
        start_worker(&connected.state);
        wait_for(&connected.state, is_live);

        connected.service.stop();

        let live = wait_for(&connected.state, |live| {
            matches!(live.stream, Stream::Retrying { .. })
        });
        assert!(matches!(live.stream, Stream::Retrying { .. }), "{live:?}");
    }

    mod when_the_admin_removes_it {
        use super::*;

        fn act() -> (Connected, Live) {
            let connected = connected();
            start_worker(&connected.state);
            wait_for(&connected.state, is_live);
            connected.service.remove_and_close(&connected.uid);
            let live = wait_for(&connected.state, |live| live.stream == Stream::Removed);
            (connected, live)
        }

        #[test]
        fn then_the_worker_says_it_was_removed() {
            assert_eq!(act().1.stream, Stream::Removed);
        }

        #[test]
        fn then_the_connection_is_marked_removed_so_writes_refuse() {
            let (connected, _) = act();
            let status = commands::sync_status(&connected.state).unwrap();
            assert!(status["connection"]["removed_at"].is_string());
        }
    }

    mod when_it_disconnects {
        use super::*;

        fn act() -> (Connected, Live) {
            let connected = connected();
            start_worker(&connected.state);
            wait_for(&connected.state, is_live);
            commands::sync_disconnect(&connected.state, "Moving machines.").unwrap();
            let live = wait_for(&connected.state, |live| live.stream == Stream::Off);
            (connected, live)
        }

        #[test]
        fn then_its_stream_shows_off() {
            assert_eq!(act().1.stream, Stream::Off);
        }

        #[test]
        fn then_the_service_no_longer_holds_its_stream() {
            let (connected, _) = act();
            let deadline = Instant::now() + Duration::from_secs(10);
            while connected.service.is_live(&connected.uid) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(!connected.service.is_live(&connected.uid));
        }

        #[test]
        fn then_its_status_isnt_connected() {
            let (connected, _) = act();
            let status = commands::sync_status(&connected.state).unwrap();
            assert_eq!(status["connected"], false);
        }
    }

    #[test]
    fn when_it_connects_again_then_it_is_refused_as_already_connected() {
        let connected = connected();
        let token = connected.service.new_token(&connected.uid);

        let refused =
            commands::sync_connect(&connected.state, &connected.service.url(), &token, true)
                .unwrap_err();

        assert_eq!(refused.code, "SYNC_ALREADY_CONNECTED");
    }
}
