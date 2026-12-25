//! What the app's log says of another machine's work it can't save. It has a
//! test binary of its own, since the log is one for the whole process.

mod support;

use orcnotes_desktop::commands;
use orcnotes_desktop::sync::Stream;
use std::time::{Duration, Instant};
use support::sync_service::SyncService;

/// A copy that can't be written, as on a full disk: here a file stands where
/// its folder goes. The worker tries at once, then after 1 and 2 seconds.
#[test]
fn given_another_machines_work_that_keeps_failing_to_save_when_the_app_retries_then_it_logs_why_once()
 {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let dir = tempfile::tempdir().unwrap();
    orcnotes_core::Store::open(dir.path()).unwrap();
    let (state, _home) = support::state(dir.path());
    commands::sync_connect(
        &state,
        &service.url(),
        &token,
        Vec::new(),
        Default::default(),
        Vec::new(),
        &[],
    )
    .unwrap();
    let (omarchy, _) = service.add_machine("omarchy");
    service.send_snapshot_as(&omarchy, "theirs");
    let copy = orcnotes::copies::copy_dir(state.dir(), &omarchy);
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::write(&copy, "").unwrap();
    let logs = tempfile::tempdir().unwrap();
    let log = orcnotes_desktop::applog::open(logs.path()).unwrap();

    state.sync().spawn(state.dir(), || {});
    let third = |stream: &Stream| {
        matches!(
            stream,
            Stream::Retrying {
                retry_in_seconds: 4,
                ..
            }
        )
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    while !third(&state.sync().live().stream) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }

    let logged = std::fs::read_to_string(log).unwrap();
    let said = logged
        .lines()
        .filter(|line| line.contains("couldn't save another machine's work"))
        .count();
    assert!(
        said == 1 && third(&state.sync().live().stream),
        "{logged}{:?}",
        state.sync().live()
    );
}
