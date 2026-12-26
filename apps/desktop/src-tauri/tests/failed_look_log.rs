//! What the app's log says when its daily look at old backups keeps failing
//! (prune-old-work FR-018). It has a test binary of its own, since the log
//! is one for the whole process.

mod support;

use orcnotes_desktop::commands;
use std::time::{Duration, Instant};
use support::sync_service::SyncService;

/// The look can't mark its day, as on a full disk, so each round tries again.
#[test]
fn given_a_look_at_old_backups_that_keeps_failing_when_the_app_runs_rounds_then_it_logs_why_once() {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let dir = tempfile::tempdir().unwrap();
    let store = orcnotes_core::Store::open(dir.path()).unwrap();
    store
        .connection()
        .execute_batch(
            "CREATE TRIGGER full BEFORE INSERT ON sync_state WHEN NEW.key = 'backups_looked_at'
             BEGIN SELECT RAISE(FAIL, 'made-up full disk'); END",
        )
        .unwrap();
    let (state, _home) = support::state(dir.path());
    let (url, none) = (service.url(), Default::default());
    commands::sync_connect(&state, &url, &token, Vec::new(), none, Vec::new(), &[]).unwrap();
    let logs = tempfile::tempdir().unwrap();
    let log = orcnotes_desktop::applog::open(logs.path()).unwrap();
    let said = || {
        let logged = std::fs::read_to_string(&log).unwrap();
        logged.matches("made-up full disk").count()
    };

    state.sync().spawn(state.dir(), || {});
    let deadline = Instant::now() + Duration::from_secs(20);
    while said() == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    // Several keep-alives, each of which runs a round.
    std::thread::sleep(Duration::from_secs(1));

    assert_eq!(said(), 1);
}
