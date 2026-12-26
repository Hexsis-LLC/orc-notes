//! The app sends full copies by itself, as `sync now` does, and has the
//! service drop the old changes they replace (prune-old-work FR-005 to
//! FR-007). A test binary of its own, since the app's log is one for the
//! whole process.

mod support;

use orcnotes_core::sync::operation::{BODY_VERSION, Body, LogAdd, Operation, Writer};
use orcnotes_core::sync::settings::{self, Files};
use orcnotes_core::sync::{outbox, scope};
use orcnotes_desktop::commands;
use orcnotes_desktop::state::AppState;
use std::time::{Duration, Instant};
use support::sync_service::SyncService;
use tempfile::TempDir;

/// The app's machine on a running service.
struct Connected {
    service: SyncService,
    _dir: TempDir,
    _home: TempDir,
    state: AppState,
}

mod given_a_connected_app_with_2000_changes_to_a_workspace {
    use super::*;

    #[test]
    fn when_the_worker_has_caught_up_then_the_service_drops_what_the_copy_replaces() {
        let connected = setup("0.10.0");
        start_worker(&connected.state);
        let dropped = eventually(|| all_sent(&connected) && held(&connected) == 0);

        assert!(dropped, "{} log lines left", held(&connected));
    }

    /// Settings › Sync leaves the service's own words out, so the log has them.
    #[test]
    fn when_the_service_refuses_then_the_worker_logs_why_once() {
        let connected = setup("0.10.0");
        // It no longer holds the copy as it was sent.
        connected.service.execute(
            "CREATE TRIGGER tampered AFTER INSERT ON operations WHEN NEW.kind = 'workspace.snapshot'
             BEGIN UPDATE operations SET workspace = 'x' WHERE seq = NEW.seq; END",
        );
        let logs = tempfile::tempdir().unwrap();
        let log = orcnotes_desktop::applog::open(logs.path()).unwrap();

        start_worker(&connected.state);
        let refusals = || {
            let said = std::fs::read_to_string(&log).unwrap();
            said.matches("REPLACED_MISMATCH").count()
        };
        eventually(|| refusals() > 0);
        // Several keep-alives, each of which could ask again.
        std::thread::sleep(Duration::from_secs(1));

        assert_eq!(refusals(), 1);
    }

    #[test]
    fn when_the_other_machine_is_on_0_8_0_then_the_service_keeps_every_one() {
        let connected = setup("0.8.0");
        start_worker(&connected.state);
        eventually(|| held(&connected) == 2_000);
        // Several keep-alives, each of which runs a round when one is due.
        std::thread::sleep(Duration::from_secs(1));

        assert_eq!(held(&connected), 2_000);
    }

    #[test]
    fn when_the_other_machine_is_on_0_8_0_then_sync_status_names_it() {
        let connected = setup("0.8.0");
        start_worker(&connected.state);
        let read = || commands::sync_status(&connected.state).unwrap()["old_changes"].take();
        eventually(|| !read().is_null());

        assert_eq!(
            read()["machines"],
            serde_json::json!([{"name": "box", "version": "0.8.0"}])
        );
    }
}

mod given_a_connected_app_with_a_session_deleted_14_days_ago {
    use super::*;

    #[test]
    fn when_the_worker_has_caught_up_then_the_session_is_gone_and_its_space_cleared() {
        let connected = setup("0.10.0");
        let mut store = orcnotes_core::Store::open(connected.state.dir()).unwrap();
        store
            .write(|tx| {
                let work = orcnotes_core::workspace::list(tx)?.remove(0);
                orcnotes_core::session::start(tx, &work, "old lane", "claude-code")?;
                Ok(tx.execute(
                    "UPDATE sessions SET deleted_at = ?1",
                    [orcnotes_core::clock::seconds_ago(14 * 24 * 60 * 60)],
                )?)
            })
            .unwrap();

        start_worker(&connected.state);

        let left = "SELECT (SELECT COUNT(*) FROM sessions WHERE name = 'old lane')
                         + (SELECT COUNT(*) FROM sync_state WHERE key = 'space_owed')";
        let left = || {
            let read = |tx: &rusqlite::Connection| Ok(tx.query_row(left, [], |row| row.get(0))?);
            connected.state.read(read).unwrap_or(1_i64)
        };
        assert!(eventually(|| left() == 0), "{} left", left());
    }
}

mod given_a_connected_app_that_last_looked_at_its_backups_two_days_ago {
    use super::*;

    #[test]
    fn when_the_worker_has_caught_up_then_a_backup_past_30_days_is_gone() {
        let connected = setup("0.8.0");
        let ago = |days: i64| orcnotes_core::clock::seconds_ago(days * 24 * 60 * 60);
        let mut store = orcnotes_core::Store::open(connected.state.dir()).unwrap();
        let made: String = ago(31).chars().filter(char::is_ascii_digit).collect();
        let backup = store.back_up("renumber").unwrap();
        let old = backup.with_file_name(format!("orcnotes.db.backup-renumber-{made}"));
        std::fs::rename(&backup, &old).unwrap();
        let file = std::fs::OpenOptions::new().write(true).open(&old).unwrap();
        file.set_modified(std::time::SystemTime::now() - Duration::from_secs(31 * 24 * 60 * 60))
            .unwrap();
        store
            .write(|tx| {
                Ok(tx.execute(
                    "INSERT OR REPLACE INTO sync_state (key, value)
                     VALUES ('backups_looked_at', ?1), ('database_made_at', ?2)",
                    [ago(2), ago(40)],
                )?)
            })
            .unwrap();

        start_worker(&connected.state);

        assert!(eventually(|| !old.exists()));
    }
}

/// The app's machine, beside the machine `box`, which last reported
/// `version`.
fn setup(version: &str) -> Connected {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    service.add_machine("box");
    service.execute(&format!("UPDATE machines SET version = '{version}'"));
    let dir = tempfile::tempdir().unwrap();
    let mut store = orcnotes_core::Store::open(dir.path()).unwrap();
    store
        .write(|tx| {
            let name = orcnotes_core::detect::Locator::Named("orc-notes".to_owned());
            let empty = orcnotes_core::workspace::InitSource::Empty;
            orcnotes_core::workspace::init(tx, &name, None, &empty)
        })
        .unwrap();
    let (state, home) = support::state(dir.path());
    let shared = vec!["orc-notes".to_owned()];
    let (url, none) = (service.url(), Default::default());
    commands::sync_connect(&state, &url, &token, shared, none, Vec::new(), &[]).unwrap();
    make_changes(&state, 2_000);
    Connected {
        service,
        _dir: dir,
        _home: home,
        state,
    }
}

/// Queues `count` log lines in the workspace, as the CLI's writes do.
fn make_changes(state: &AppState, count: usize) {
    let mut store = orcnotes_core::Store::open(state.dir()).unwrap();
    store.set_writer(settings::writer(&Files::in_dir(state.dir())).unwrap());
    store
        .write(|tx| {
            let sql = "SELECT gid FROM workspaces WHERE name = 'orc-notes'";
            let gid: String = tx.query_row(sql, [], |row| row.get(0))?;
            for change in 0..count {
                let line = LogAdd {
                    text: format!("Made-up change {change}."),
                    entries: Vec::new(),
                    follow_ups: Default::default(),
                    next: None,
                    no_promise: false,
                };
                let body = Body {
                    scrubbed: None,
                    v: BODY_VERSION,
                    session: None,
                    carry_out: Vec::new(),
                    args: line,
                    new: Default::default(),
                    writer: Writer {
                        name: "mac".to_owned(),
                        slot: 1,
                        known: Vec::new(),
                    },
                    expect: Default::default(),
                    effects: Default::default(),
                };
                let (gid, op) = (Some(gid.clone()), scope::new_gid());
                outbox::record_with_op(tx, gid, Operation::LogAdd(body), op)?;
            }
            Ok(())
        })
        .unwrap();
}

/// How many log lines the service holds.
fn held(connected: &Connected) -> i64 {
    rusqlite::Connection::open(connected.service.database())
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM operations WHERE kind = 'log.add'",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

/// Whether everything this machine recorded has been sent.
fn all_sent(connected: &Connected) -> bool {
    connected
        .state
        .read(outbox::queued)
        .is_ok_and(|queued| queued == 0)
}

fn start_worker(state: &AppState) {
    state.sync().spawn(state.dir(), || {});
}

/// Waits up to a minute for `done`: a round took 7 seconds on a busy runner.
fn eventually(done: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done() {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}
