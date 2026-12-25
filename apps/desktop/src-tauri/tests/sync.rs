//! The app's sync worker and its three commands, against the phase 1 sync
//! service started in process (sync-service FR-013, AC-013).

mod support;

use orcnotes_core::sync::settings::Files;
use orcnotes_desktop::commands;
use orcnotes_desktop::state::AppState;
use orcnotes_desktop::sync::{Live, Stream, backoff};
use serde_json::Value;
use std::time::{Duration, Instant};
use support::sync_service::SyncService;
use tempfile::TempDir;

/// An app state on a data folder whose database the CLI has created, as
/// `orcnotes skills ack` does, with its Claude Code folder. The app never
/// creates it, and its worker waits for it (issue #214).
fn app() -> (TempDir, TempDir, AppState) {
    let dir = tempfile::tempdir().unwrap();
    orcnotes_core::Store::open(dir.path()).unwrap();
    let (state, home) = support::state(dir.path());
    (dir, home, state)
}

/// Starts the state's sync worker.
fn start_worker(state: &AppState) {
    state.sync().spawn(state.dir(), || {});
}

/// Starts the state's sync worker and the data-folder watcher that tells it
/// when the settings files change, as the app does.
fn start_following(state: &AppState) {
    start_worker(state);
    let sync = state.sync().clone();
    let dir = state.dir().to_path_buf();
    orcnotes_desktop::watcher::spawn(
        state.dir().to_path_buf(),
        || {},
        move |held| {
            sync.settings_files_changed(&dir, held);
        },
        || {},
    );
}

/// The settings files of the state's data folder, as the CLI writes them.
fn cli_files(state: &AppState) -> Files {
    Files::in_dir(state.dir())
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

/// The workspaces in the copy of `machine`, read read-only as the app
/// reads it; none yet while the copy is missing, being rebuilt, or won't
/// open, so a poll never races the worker's rebuild.
fn copy_names(state: &AppState, machine: &str) -> Vec<String> {
    let dir = orcnotes::copies::copy_dir(state.dir(), machine);
    if dir.join(orcnotes::copies::REBUILDING).exists() {
        return Vec::new();
    }
    let Ok(orcnotes_core::read_only::Opened::Ready(mut store)) =
        orcnotes_core::read_only::open(&dir)
    else {
        return Vec::new();
    };
    store
        .read(|tx| {
            let mut stmt = tx.prepare("SELECT name FROM workspaces")?;
            let names = stmt
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(names)
        })
        .unwrap_or_default()
}

/// Waits up to ten seconds for `done`.
fn eventually(done: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    done()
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
                is_live(live)
                    && live
                        .machines
                        .iter()
                        .any(|machine| machine.this && machine.status == "live")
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

    /// sync-service FR-050, review round 1 of PR #264, L1: the list the
    /// stream hears keeps each machine's reported version in `sync.json`,
    /// for `workspace link`.
    #[test]
    fn when_the_worker_starts_then_sync_json_keeps_this_machines_reported_version() {
        let connected = connected();
        let files = cli_files(&connected.state);
        let mut settings = files.read().unwrap();
        for machine in &mut settings.connection.as_mut().unwrap().machines {
            machine.version = None;
        }
        files.write(&settings).unwrap();
        let kept = || {
            files
                .connection()
                .unwrap()
                .unwrap()
                .machines
                .into_iter()
                .find(|machine| machine.id == connected.uid)
                .and_then(|machine| machine.version)
        };

        start_worker(&connected.state);

        let deadline = Instant::now() + Duration::from_secs(10);
        while kept().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(kept().is_some());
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
            commands::sync_disconnect(&connected.state, "Moving machines.", &[]).unwrap();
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

        let refused = commands::sync_connect(
            &connected.state,
            &connected.service.url(),
            &token,
            Vec::new(),
            Default::default(),
            Vec::new(),
            &[],
        )
        .unwrap_err();

        assert_eq!(refused.code, "SYNC_ALREADY_CONNECTED");
    }
}

/// Issue #173: connecting records which machine this is, so nothing waits
/// for a later command to know this machine's own instructions as its own.
#[test]
fn given_a_machine_with_a_database_when_it_connects_then_other_machines_names_this_machine() {
    let service = SyncService::start();
    let (uid, token) = service.add_machine("mac");
    let (_dir, _home, state) = app();
    orcnotes_core::Store::open(state.dir()).unwrap();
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

    let others = commands::other_machines(&state).unwrap();

    assert_eq!(
        others["this_machine"],
        serde_json::json!({ "id": uid, "name": "mac" }),
        "{others}"
    );
}

mod given_the_app_following_a_machine_that_isnt_connected {
    use super::*;

    #[test]
    fn when_the_cli_connects_it_then_the_apps_stream_goes_live() {
        let service = SyncService::start();
        let (_uid, token) = service.add_machine("mac");
        let (_dir, _home, state) = app();
        start_following(&state);
        std::thread::sleep(orcnotes_desktop::watcher::INTERVAL * 2);

        orcnotes_sync_client::connection::connect(
            &cli_files(&state),
            &service.url(),
            &token,
            orcnotes_sync_client::connection::Share::Everything,
            orcnotes_sync_client::connection::UnsentDeletes::Refuse,
            orcnotes_sync_client::connection::UnsentWrites::Refuse,
        )
        .unwrap();

        let live = wait_for(&state, is_live);
        assert!(is_live(&live), "{live:?}");
    }
}

mod given_the_app_following_a_connected_machine {
    use super::*;

    fn setup() -> Connected {
        let connected = connected();
        start_following(&connected.state);
        wait_for(&connected.state, is_live);
        connected
    }

    #[test]
    fn when_the_cli_disconnects_it_then_the_apps_stream_shows_off() {
        let connected = setup();

        orcnotes_sync_client::connection::disconnect(
            &cli_files(&connected.state),
            "From the CLI.",
            orcnotes_sync_client::connection::UnsentDeletes::Refuse,
        )
        .unwrap();

        let live = wait_for(&connected.state, |live| live.stream == Stream::Off);
        assert_eq!(live.stream, Stream::Off);
    }

    #[test]
    fn when_the_cli_disconnects_it_then_the_service_no_longer_holds_its_stream() {
        let connected = setup();

        orcnotes_sync_client::connection::disconnect(
            &cli_files(&connected.state),
            "From the CLI.",
            orcnotes_sync_client::connection::UnsentDeletes::Refuse,
        )
        .unwrap();

        let deadline = Instant::now() + Duration::from_secs(10);
        while connected.service.is_live(&connected.uid) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!connected.service.is_live(&connected.uid));
    }

    #[test]
    fn when_the_admin_removes_it_and_the_cli_connects_it_again_then_the_apps_stream_goes_live() {
        let connected = setup();
        connected.service.remove_and_close(&connected.uid);
        wait_for(&connected.state, |live| live.stream == Stream::Removed);
        let files = cli_files(&connected.state);
        orcnotes_sync_client::connection::disconnect(
            &files,
            "Removed on the service.",
            orcnotes_sync_client::connection::UnsentDeletes::Refuse,
        )
        .unwrap();
        let (_uid, token) = connected.service.add_machine("mac-again");

        orcnotes_sync_client::connection::connect(
            &files,
            &connected.service.url(),
            &token,
            orcnotes_sync_client::connection::Share::Everything,
            orcnotes_sync_client::connection::UnsentDeletes::Refuse,
            orcnotes_sync_client::connection::UnsentWrites::Refuse,
        )
        .unwrap();

        let live = wait_for(&connected.state, is_live);
        assert!(is_live(&live), "{live:?}");
    }
}

/// A stand-in for the service, which hands each request's first line and
/// its connection to `answer`.
fn answering(mut answer: impl FnMut(&str, std::net::TcpStream) + Send + 'static) -> String {
    use std::io::{BufRead, BufReader};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for connection in listener.incoming() {
            let Ok(connection) = connection else {
                continue;
            };
            let mut request = BufReader::new(connection.try_clone().unwrap());
            let mut asked = String::new();
            let _ = request.read_line(&mut asked);
            let mut line = String::new();
            while request.read_line(&mut line).is_ok_and(|read| read > 0) && line != "\r\n" {
                line.clear();
            }
            answer(&asked, connection);
        }
    });
    url
}

/// Answers a catch-up's request with `ops`, by a service that holds
/// `last_seq`.
fn answer_ops(mut connection: std::net::TcpStream, ops: &[Value], last_seq: i64) {
    use std::io::Write;
    let body = serde_json::json!({
        "ops": ops,
        "service": {
            "id": "stand-in",
            "last_seq": last_seq,
            "time": orcnotes_core::clock::system_now(),
            "version": orcnotes_core::VERSION,
        },
    })
    .to_string();
    let _ = write!(
        connection,
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
}

/// A stand-in that has no operations for a catch-up, and answers a stream
/// with its headers, then holds the connection open and sends nothing, or
/// closes it at once.
fn stand_in(close_at_once: bool) -> String {
    use std::io::Write;
    let mut held = Vec::new();
    answering(move |asked, mut connection| {
        if !asked.contains("/v1/stream") {
            return answer_ops(connection, &[], 0);
        }
        let _ = connection.write_all(
            b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncache-control: no-cache\r\n\r\n",
        );
        let _ = connection.flush();
        if !close_at_once {
            held.push(connection);
        }
    })
}

/// A connected machine whose settings point at a stand-in for the stream.
fn pointed_at_stand_in(close_at_once: bool) -> Connected {
    let connected = connected();
    point_at(&connected, stand_in(close_at_once));
    connected
}

fn point_at(connected: &Connected, url: String) {
    let files = cli_files(&connected.state);
    let mut settings = files.read().unwrap();
    settings.connection.as_mut().unwrap().service.url = url;
    files.write(&settings).unwrap();
}

/// What the stream showed, in order, from the worker's start until `done`.
fn streams_until(state: &AppState, done: impl Fn(&[Stream]) -> bool) -> Vec<Stream> {
    let shown = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (sync, showing) = (state.sync().clone(), shown.clone());
    state.sync().spawn(state.dir(), move || {
        let stream = sync.live().stream;
        let mut shown = showing.lock().unwrap();
        if shown.last() != Some(&stream) {
            shown.push(stream);
        }
    });
    eventually(|| done(&shown.lock().unwrap()));
    shown.lock().unwrap().clone()
}

/// The service gives a full page, drops the next request, and so on: a
/// catch-up never ends, and each try saves one page more. A page starts with
/// omarchy's work, and the rest is this machine's own, which it skips, so
/// the page saves quickly.
mod given_a_service_that_drops_the_connection_after_each_full_page {
    use super::*;

    fn setup() -> Connected {
        let connected = connected();
        let (omarchy, _) = connected.service.add_machine("omarchy");
        connected.service.send_snapshot_as(&omarchy, "theirs");
        let envelope: String = rusqlite::Connection::open(connected.service.database())
            .unwrap()
            .query_row(
                "SELECT envelope FROM operations WHERE kind = 'workspace.snapshot'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let theirs: Value = serde_json::from_str(&envelope).unwrap();
        let mut own = theirs.clone();
        own["machine"] = connected.uid.clone().into();
        let mut gave = false;
        let url = answering(move |asked, connection| {
            let number = |name: &str| -> Option<i64> {
                let (_, rest) = asked.split_once(name)?;
                rest.split(['&', ' ']).next()?.parse().ok()
            };
            let (Some(after), Some(limit)) = (number("after="), number("limit=")) else {
                return;
            };
            // One operation is the check of the cursor, not a page.
            if limit > 1 {
                gave = !gave;
                if !gave {
                    return;
                }
            }
            let ops: Vec<Value> = (after + 1..=after + limit)
                .map(|seq| {
                    serde_json::json!({
                        "seq": seq,
                        "received_at": orcnotes_core::clock::system_now(),
                        "envelope": if seq == after + 1 { &theirs } else { &own },
                    })
                })
                .collect();
            answer_ops(connection, &ops, 1_000_000);
        });
        point_at(&connected, url);
        connected
    }

    fn waits(streams: &[Stream]) -> Vec<u64> {
        let wait = |stream: &Stream| match stream {
            Stream::Retrying {
                retry_in_seconds, ..
            } => Some(*retry_in_seconds),
            _ => None,
        };
        streams.iter().filter_map(wait).collect()
    }

    #[test]
    fn when_the_worker_catches_up_then_it_waits_one_second_each_time() {
        let connected = setup();
        let streams = streams_until(&connected.state, |shown| waits(shown).len() == 3);
        assert_eq!(waits(&streams), [1, 1, 1], "{streams:?}");
    }

    #[test]
    fn when_a_page_is_saved_then_the_stream_shows_it_catching_up() {
        let connected = setup();
        let streams = streams_until(&connected.state, |shown| !waits(shown).is_empty());
        assert!(streams.contains(&Stream::CatchingUp), "{streams:?}");
    }
}

#[test]
fn given_a_machine_thats_up_to_date_when_its_worker_starts_then_the_stream_never_shows_it_catching_up()
 {
    let connected = connected();
    let live = |stream: &Stream| matches!(stream, Stream::Live { .. });
    let streams = streams_until(&connected.state, |shown| shown.iter().any(live));
    assert!(
        streams.iter().any(live) && !streams.contains(&Stream::CatchingUp),
        "{streams:?}"
    );
}

mod given_a_stream_that_opens_then_sends_nothing {
    use super::*;
    use orcnotes_sync_client::stream;

    #[test]
    fn when_it_stays_silent_past_the_limit_then_reading_it_fails_as_silent() {
        let url = orcnotes_sync_client::ServiceUrl::parse(&stand_in(false)).unwrap();
        let mut events = stream::open(
            &url,
            "token",
            orcnotes_sync_client::INTERACTIVE,
            Duration::from_millis(200),
        )
        .unwrap();

        let ended = events.next_item();

        assert_eq!(
            ended,
            Err(orcnotes_sync_client::Failure::Unreachable(
                "the stream went silent".to_owned()
            ))
        );
    }

    #[test]
    fn when_the_worker_holds_it_then_it_retries_saying_the_stream_went_silent() {
        let connected = pointed_at_stand_in(false);
        connected
            .state
            .sync()
            .spawn_with(connected.state.dir(), Duration::from_millis(200), || {});

        let live = wait_for(&connected.state, |live| {
            matches!(live.stream, Stream::Retrying { .. })
        });

        assert!(
            matches!(&live.stream, Stream::Retrying { why, .. } if why.contains("went silent")),
            "{live:?}"
        );
    }
}

#[test]
fn given_the_silence_limit_then_it_is_40_seconds() {
    assert_eq!(
        orcnotes_sync_client::stream::SILENCE,
        Duration::from_secs(40)
    );
}

mod given_a_stream_that_opens_then_closes_before_its_hello {
    use super::*;

    #[test]
    fn when_it_closes_twice_then_the_worker_waits_longer_the_second_time() {
        let connected = pointed_at_stand_in(true);
        connected
            .state
            .sync()
            .spawn_with(connected.state.dir(), Duration::from_millis(200), || {});

        let live = wait_for(&connected.state, |live| {
            matches!(
                live.stream,
                Stream::Retrying {
                    retry_in_seconds: 2,
                    ..
                }
            )
        });

        assert!(
            matches!(
                live.stream,
                Stream::Retrying {
                    retry_in_seconds: 2,
                    ..
                }
            ),
            "{live:?}"
        );
    }
}

/// Adds the workspace `orc-notes` to the state's database, as the CLI does.
fn with_workspace(state: &AppState) {
    let mut store = orcnotes_core::Store::open(state.dir()).unwrap();
    store
        .write(|tx| {
            orcnotes_core::workspace::init(
                tx,
                &orcnotes_core::detect::Locator::Named("orc-notes".to_owned()),
                None,
                &orcnotes_core::workspace::InitSource::Empty,
            )
        })
        .unwrap();
}

/// prune-old-work FR-005 to FR-007: the app sends full copies by itself, as
/// `sync now` does. A build that shares workspaces sends none of a linked
/// one yet.
#[cfg(not(feature = "sharing"))]
mod given_a_connected_app_with_2000_changes_to_a_workspace {
    use super::*;
    use orcnotes_core::sync::operation::{BODY_VERSION, Body, LogAdd, Operation, Writer};
    use orcnotes_core::sync::{outbox, scope, settings};

    /// The app's machine, beside the machine `box`, which last reported
    /// `version`.
    fn setup(version: &str) -> Connected {
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        service.add_machine("box");
        service.execute(&format!("UPDATE machines SET version = '{version}'"));
        let (dir, home, state) = app();
        with_workspace(&state);
        let shared = vec!["orc-notes".to_owned()];
        let (url, none) = (service.url(), Default::default());
        commands::sync_connect(&state, &url, &token, shared, none, Vec::new(), &[]).unwrap();
        make_changes(&state, 2_000);
        Connected {
            service,
            uid,
            _dir: dir,
            _home: home,
            state,
        }
    }

    /// Queues `count` log lines in the workspace, as the CLI's writes do.
    fn make_changes(state: &AppState, count: usize) {
        let mut store = orcnotes_core::Store::open(state.dir()).unwrap();
        store.set_writer(settings::writer(&cli_files(state)).unwrap());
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

    #[test]
    fn when_the_worker_has_caught_up_then_the_service_drops_what_the_copy_replaces() {
        let connected = setup("0.10.0");
        start_worker(&connected.state);
        let dropped = eventually(|| all_sent(&connected) && held(&connected) == 0);

        assert!(dropped, "{} log lines left", held(&connected));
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

mod given_a_machine_with_a_workspace_that_isnt_connected {
    use super::*;

    fn setup() -> (SyncService, String, TempDir, TempDir, AppState) {
        let service = SyncService::start();
        let (_uid, token) = service.add_machine("mac");
        let (dir, home, state) = app();
        with_workspace(&state);
        (service, token, dir, home, state)
    }

    #[test]
    fn when_its_status_is_read_then_it_lists_the_workspace_connecting_shares() {
        let (_service, _token, _dir, _home, state) = setup();

        let status = commands::sync_status(&state).unwrap();

        assert_eq!(status["to_share"], serde_json::json!(["orc-notes"]));
    }

    #[test]
    fn when_it_connects_listing_nothing_then_it_is_refused_as_unconfirmed() {
        let (service, token, _dir, _home, state) = setup();

        let refused = commands::sync_connect(
            &state,
            &service.url(),
            &token,
            Vec::new(),
            Default::default(),
            Vec::new(),
            &[],
        )
        .unwrap_err();

        assert_eq!(refused.code, "SYNC_SHARE_UNCONFIRMED");
    }

    #[test]
    fn when_it_connects_listing_what_it_was_shown_then_it_connects() {
        let (service, token, _dir, _home, state) = setup();

        let status = commands::sync_connect(
            &state,
            &service.url(),
            &token,
            vec!["orc-notes".to_owned()],
            Default::default(),
            Vec::new(),
            &[],
        )
        .unwrap();

        assert_eq!(status["connected"], true);
    }
}

/// Issue #83's ruling: a machine the admin removed and added again connects
/// afresh and shares every workspace again, which needs no new consent for
/// what the same service already had.
#[test]
fn given_a_paused_machine_the_admin_removed_and_added_again_when_it_connects_listing_what_it_was_shown_then_it_connects()
 {
    let service = SyncService::start();
    let (uid, token) = service.add_machine("mac");
    let (_dir, _home, state) = app();
    with_workspace(&state);
    commands::sync_connect(
        &state,
        &service.url(),
        &token,
        vec!["orc-notes".to_owned()],
        Default::default(),
        Vec::new(),
        &[],
    )
    .unwrap();
    commands::sync_disconnect(&state, "Travelling.", &[]).unwrap();
    service.remove(&uid);
    let (_again, token) = service.add_machine("mac");
    let shown = commands::sync_status(&state).unwrap();
    let listed: Vec<String> = serde_json::from_value(shown["to_share"].clone()).unwrap();

    let status = commands::sync_connect(
        &state,
        &service.url(),
        &token,
        listed,
        Default::default(),
        Vec::new(),
        &[],
    )
    .unwrap();

    assert_eq!(status["connected"], true);
}

#[test]
fn given_a_database_it_cant_read_when_its_status_is_read_then_it_says_so() {
    let (_dir, _home, state) = app();
    with_workspace(&state);
    let raw =
        rusqlite::Connection::open(state.dir().join(orcnotes_core::store::DATABASE_FILE)).unwrap();
    raw.execute_batch("PRAGMA foreign_keys = OFF; DROP TABLE instructions;")
        .unwrap();
    drop(raw);

    let status = commands::sync_status(&state);

    assert!(status.is_err());
}

/// The operation IDs of the snapshots of the workspace `gid` the machine
/// `uid` sent `service`, in the service's order.
#[cfg(feature = "sharing")]
fn snapshots_sent(service: &SyncService, uid: &str, gid: &str) -> Vec<String> {
    let conn = rusqlite::Connection::open(service.database()).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT o.op FROM operations o JOIN machines m ON m.id = o.machine_id
              WHERE m.uid = ?1 AND o.kind = 'workspace.snapshot' AND o.workspace = ?2
              ORDER BY o.seq",
        )
        .unwrap();
    stmt.query_map([uid, gid], |row| row.get::<_, String>(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// The owner's decision of 2026-12-17 on #268: back on a service it was on
/// before, a machine shares its workspaces once it has caught up there. The
/// app's live worker does that as `sync now` does: a machine connected
/// through the app with a workspace, whose share of it is kept due, as a
/// fresh connect back to a service it was on keeps it.
#[cfg(feature = "sharing")]
mod given_a_live_machine_whose_share_waits_for_its_catch_up {
    use super::*;

    /// The connected machine and the workspace's global ID.
    fn setup() -> (Connected, String) {
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        let (dir, home, state) = app();
        with_workspace(&state);
        commands::sync_connect(
            &state,
            &service.url(),
            &token,
            vec!["orc-notes".to_owned()],
            Default::default(),
            Vec::new(),
            &[],
        )
        .unwrap();
        let gid = orcnotes_core::Store::open(state.dir())
            .unwrap()
            .write(|tx| {
                let gid: String = tx.query_row(
                    "SELECT gid FROM workspaces WHERE name = 'orc-notes'",
                    [],
                    |row| row.get(0),
                )?;
                orcnotes_core::sync::switch::record_due(
                    tx,
                    &orcnotes_core::sync::switch::Due {
                        workspace: gid.clone(),
                        linked: false,
                        prior: vec![gid.clone()],
                    },
                )?;
                Ok(gid)
            })
            .unwrap();
        let connected = Connected {
            service,
            uid,
            _dir: dir,
            _home: home,
            state,
        };
        (connected, gid)
    }

    #[test]
    fn when_the_worker_catches_up_then_the_service_numbers_the_due_share() {
        let (connected, gid) = setup();

        start_worker(&connected.state);

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut sent = snapshots_sent(&connected.service, &connected.uid, &gid);
        while sent.len() < 2 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
            sent = snapshots_sent(&connected.service, &connected.uid, &gid);
        }
        assert_eq!(sent.len(), 2, "{sent:?}");
    }

    /// Issue #285: linked, left, written to, and joined again, the workspace
    /// goes out as the share of what this machine wrote since it left.
    #[test]
    fn when_it_wrote_after_it_left_sync_then_the_service_numbers_that_share() {
        use orcnotes_core::sync::{left, links, switch};
        let (connected, gid) = setup();
        orcnotes_core::Store::open(connected.state.dir())
            .unwrap()
            .write(|tx| {
                switch::forget_due(tx, &gid)?;
                let id =
                    tx.query_row("SELECT id FROM workspaces WHERE gid = ?1", [&gid], |row| {
                        row.get(0)
                    })?;
                let at = orcnotes_core::clock::now();
                links::add(tx, id, &connected.uid, true, None, &at, None)?;
                left::keep(tx)?;
                tx.execute(
                    "UPDATE workspaces SET session_idle_after_secs = 420 WHERE id = ?1",
                    [id],
                )?;
                switch::record_due(
                    tx,
                    &switch::Due {
                        workspace: gid.clone(),
                        linked: false,
                        prior: Vec::new(),
                    },
                )
            })
            .unwrap();

        start_worker(&connected.state);

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut sent = snapshots_sent(&connected.service, &connected.uid, &gid);
        while sent.len() < 2 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
            sent = snapshots_sent(&connected.service, &connected.uid, &gid);
        }
        assert_eq!(sent.len(), 2, "{sent:?}");
    }

    /// Round 4 of #268's review, N7: a share that keeps failing, as while
    /// the database refuses it, is logged once, not on every keep-alive.
    #[test]
    fn when_its_share_keeps_failing_then_the_worker_logs_why_once() {
        let (connected, _gid) = setup();
        rusqlite::Connection::open(
            connected
                .state
                .dir()
                .join(orcnotes_core::store::DATABASE_FILE),
        )
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER no_share BEFORE INSERT ON sync_outbox
             BEGIN SELECT RAISE(ABORT, 'held for the test'); END;",
        )
        .unwrap();
        let logs = tempfile::tempdir().unwrap();
        let log = orcnotes_desktop::applog::open(logs.path()).unwrap();

        start_worker(&connected.state);
        std::thread::sleep(Duration::from_millis(1500));

        let lines = std::fs::read_to_string(log)
            .unwrap()
            .lines()
            .filter(|line| line.contains("held for the test"))
            .count();
        assert_eq!(lines, 1);
    }
}

mod given_a_live_worker_whose_machine_the_cli_disconnects {
    use super::*;

    /// A live worker, the machine disconnected with the CLI, and the
    /// watcher's report of the change.
    fn act() -> (Connected, bool) {
        let connected = connected();
        start_worker(&connected.state);
        wait_for(&connected.state, is_live);
        orcnotes_sync_client::connection::disconnect(
            &cli_files(&connected.state),
            "From the CLI.",
            orcnotes_sync_client::connection::UnsentDeletes::Refuse,
        )
        .unwrap();
        let dir = connected.state.dir().to_path_buf();
        let changed = connected
            .state
            .sync()
            .settings_files_changed(&dir, orcnotes_desktop::sync::settings_held(&dir));
        (connected, changed)
    }

    #[test]
    fn when_the_watcher_reports_it_then_the_stream_shows_off_at_once() {
        let (connected, _) = act();
        assert_eq!(connected.state.sync().live().stream, Stream::Off);
    }

    #[test]
    fn when_the_watcher_reports_it_then_it_says_what_it_shows_changed() {
        let (_, changed) = act();
        assert!(changed);
    }
}

/// Phase 3 (sync-service FR-017, FR-018): the worker sends what this machine
/// queued, and applies the other machines' operations into a read-only copy
/// of each, reporting its cursor.
mod given_a_connected_app_and_another_machine_that_sent_a_workspace {
    use super::*;

    /// The connected app, live, after the machine `omarchy` sent a snapshot
    /// of its workspace `theirs`: also omarchy's ID.
    fn setup() -> (Connected, String) {
        let connected = connected();
        let (omarchy, _) = connected.service.add_machine("omarchy");
        connected.service.send_snapshot_as(&omarchy, "theirs");
        start_worker(&connected.state);
        wait_for(&connected.state, is_live);
        (connected, omarchy)
    }

    #[test]
    fn when_the_worker_holds_the_stream_then_its_copy_of_the_other_machine_holds_its_workspace() {
        let (connected, omarchy) = setup();

        let arrived = eventually(|| copy_names(&connected.state, &omarchy) == ["theirs"]);

        assert!(arrived, "{:?}", copy_names(&connected.state, &omarchy));
    }

    #[test]
    fn when_the_worker_holds_the_stream_then_the_service_learns_its_cursor() {
        let (connected, _) = setup();
        let last = connected.service.last_seq();

        let reported = eventually(|| connected.service.cursor_of(&connected.uid) == last);

        assert!(reported, "{}", connected.service.cursor_of(&connected.uid));
    }

    #[test]
    fn when_another_operation_comes_while_live_then_the_copy_holds_it_too() {
        let (connected, omarchy) = setup();
        eventually(|| copy_names(&connected.state, &omarchy) == ["theirs"]);

        connected
            .service
            .send_snapshot_as_next(&omarchy, "later", 2);

        let arrived = eventually(|| copy_names(&connected.state, &omarchy).len() == 2);
        assert!(arrived, "{:?}", copy_names(&connected.state, &omarchy));
    }

    /// FR-018: the app shows the other machines' work, labelled with
    /// their machine, read-only (T3.7).
    #[test]
    fn when_other_machines_are_read_then_the_other_machine_is_named() {
        let (connected, omarchy) = setup();
        eventually(|| copy_names(&connected.state, &omarchy) == ["theirs"]);

        let others = commands::other_machines(&connected.state).unwrap();

        assert_eq!(others["machines"][0]["name"], "omarchy", "{others}");
    }

    #[test]
    fn when_the_workspaces_are_read_then_its_workspace_is_listed_read_only() {
        let (connected, omarchy) = setup();
        eventually(|| copy_names(&connected.state, &omarchy) == ["theirs"]);

        let cards = commands::workspaces(&connected.state).unwrap();

        assert!(
            cards["workspaces"]
                .as_array()
                .unwrap()
                .iter()
                .any(|card| card["name"] == "theirs" && card["read_only"] == true),
            "{cards}"
        );
    }

    #[test]
    fn when_its_copy_holds_a_global_friction_policy_then_other_machines_lists_it() {
        let (connected, omarchy) = setup();
        eventually(|| copy_names(&connected.state, &omarchy) == ["theirs"]);
        let dir = orcnotes::copies::copy_dir(connected.state.dir(), &omarchy);
        orcnotes_core::Store::open(&dir)
            .unwrap()
            .write(|tx| {
                tx.execute(
                    "INSERT INTO friction_policies (scope, kind, mode, user_said, set_at)
                     VALUES ('global', NULL, 'fix', 'Fix friction as it comes.', 't')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();

        let others = commands::other_machines(&connected.state).unwrap();

        assert_eq!(
            (
                &others["machines"][0]["friction_policies"][0]["kind"],
                &others["machines"][0]["friction_policies"][0]["mode"]
            ),
            (&serde_json::json!("all"), &serde_json::json!("fix")),
            "{others}"
        );
    }

    /// Review of the phase 5 screenshots: the Other machines page says an
    /// instruction is kept to this machine, so it learns which one that is.
    #[test]
    fn when_this_machine_has_recorded_itself_then_other_machines_names_it() {
        let (connected, omarchy) = setup();
        eventually(|| copy_names(&connected.state, &omarchy) == ["theirs"]);
        orcnotes_core::Store::open(connected.state.dir())
            .unwrap()
            .write(|tx| orcnotes_core::instruction::record_this_machine(tx, "mac-gid", "mac"))
            .unwrap();

        let others = commands::other_machines(&connected.state).unwrap();

        assert_eq!(
            others["this_machine"],
            serde_json::json!({ "id": "mac-gid", "name": "mac" }),
            "{others}"
        );
    }

    /// Review round 3 of PR #101: the worker reads a relayed operation as a
    /// catch-up does, so at one this build can't read the machine stops,
    /// rather than skipping it or applying it in part (sync-service FR-021).
    #[test]
    fn when_an_operation_of_a_kind_it_doesnt_know_comes_while_live_then_the_machine_stops_at_it() {
        let (connected, omarchy) = setup();
        eventually(|| copy_names(&connected.state, &omarchy) == ["theirs"]);

        connected
            .service
            .inject_as(&omarchy, "later", 2, |envelope| {
                envelope["kind"] = "entry.teleport".into();
            });

        let stopped = eventually(|| {
            orcnotes::copies::update_required(connected.state.dir())
                .unwrap()
                .is_some_and(|stop| stop.machine == omarchy)
        });
        assert!(stopped);
    }

    #[test]
    fn when_an_operation_with_a_field_it_doesnt_know_comes_while_live_then_the_machine_stops_at_it()
    {
        let (connected, omarchy) = setup();
        eventually(|| copy_names(&connected.state, &omarchy) == ["theirs"]);

        connected
            .service
            .inject_as(&omarchy, "later", 2, |envelope| {
                envelope["body"]["surprise"] = 1.into();
            });

        let stopped = eventually(|| {
            orcnotes::copies::update_required(connected.state.dir())
                .unwrap()
                .is_some_and(|stop| stop.machine == omarchy)
        });
        assert!(stopped);
    }

    /// Review round 1 of PR #240, M1: Settings › Sync shows the stop.
    #[test]
    fn when_an_operation_of_a_kind_it_doesnt_know_comes_while_live_then_sync_status_names_it() {
        let (connected, omarchy) = setup();
        eventually(|| copy_names(&connected.state, &omarchy) == ["theirs"]);
        connected
            .service
            .inject_as(&omarchy, "later", 2, |envelope| {
                envelope["kind"] = "entry.teleport".into();
            });
        eventually(|| {
            orcnotes::copies::update_required(connected.state.dir())
                .unwrap()
                .is_some()
        });

        let status = commands::sync_status(&connected.state).unwrap();

        assert_eq!(
            status["update_required"]["kind"], "entry.teleport",
            "{status}"
        );
    }

    /// Review round 2 of PR #240, M: a stop at or below this machine's
    /// cursor is stale, as one an older app recorded at an operation a newer
    /// CLI had applied, and Settings › Sync shows none.
    #[test]
    fn when_a_stale_stop_is_recorded_then_sync_status_names_none() {
        let (connected, omarchy) = setup();
        eventually(|| copy_names(&connected.state, &omarchy) == ["theirs"]);
        let dir = connected.state.dir();
        let stale = serde_json::json!({
            "seq": orcnotes::copies::cursor(dir).unwrap(),
            "op": "0193a1b2-0000-7000-8000-000000000001",
            "machine": omarchy,
            "kind": "entry.teleport",
            "why": "an older build stopped here",
            "version": "0.5.0",
        });
        orcnotes_core::Store::open(dir)
            .unwrap()
            .connection()
            .execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                [orcnotes::copies::UPDATE_REQUIRED, &stale.to_string()],
            )
            .unwrap();

        let status = commands::sync_status(&connected.state).unwrap();

        assert_eq!(status["update_required"], Value::Null, "{status}");
    }

    /// Issue #173: an earlier version wrote this machine's own instruction
    /// into its copy of another machine with no owner, as that machine's
    /// own; the worker gives it its owner when its stream opens.
    #[test]
    fn when_its_copy_holds_its_own_instruction_without_its_owner_then_the_worker_gives_it_one() {
        let connected = connected();
        let (omarchy, _) = connected.service.add_machine("omarchy");
        let own = "INSERT INTO instructions (gid, number, layer, cadence, text, created_at, updated_at)
                   VALUES ('01a25564-0000-7000-8000-000000000173', 10, 'global', 'start',
                           'Commit often.', '2026-12-08T00:00:00.000Z', '2026-12-08T00:00:00.000Z')";
        let dir = orcnotes::copies::copy_dir(connected.state.dir(), &omarchy);
        std::fs::create_dir_all(&dir).unwrap();
        for data in [connected.state.dir(), dir.as_path()] {
            orcnotes_core::Store::open(data)
                .unwrap()
                .write_unscoped(|tx| {
                    tx.execute(own, [])?;
                    Ok(())
                })
                .unwrap();
        }
        let owner = || {
            orcnotes_core::Store::open(&dir)
                .unwrap()
                .connection()
                .query_row(
                    "SELECT owner_machine FROM instructions WHERE text = 'Commit often.'",
                    [],
                    |row| row.get::<_, Option<String>>(0),
                )
                .unwrap()
        };

        start_worker(&connected.state);

        let owned = eventually(|| owner().as_deref() == Some(connected.uid.as_str()));
        assert!(owned, "{:?}", owner());
    }

    /// Issue #114: a copy 0.5.0 stopped over an operation's recorded holds
    /// starts again when the worker's stream opens, with no Sync now.
    #[test]
    fn when_its_copy_was_stopped_over_recorded_holds_then_the_worker_rebuilds_it() {
        let connected = connected();
        let (omarchy, _) = connected.service.add_machine("omarchy");
        connected.service.send_snapshot_as(&omarchy, "theirs");
        let dir = orcnotes::copies::copy_dir(connected.state.dir(), &omarchy);
        std::fs::create_dir_all(&dir).unwrap();
        let stopped = serde_json::json!({
            "machine": omarchy,
            "seq": 1,
            "version": "0.5.0",
            "why": "replaying an operation raised other holds than it recorded: {} instead of {}",
        });
        orcnotes_core::Store::open(&dir)
            .unwrap()
            .write_unscoped(|tx| {
                tx.execute(
                    "INSERT INTO sync_state (key, value) VALUES ('copy_stopped', ?1)",
                    [stopped.to_string()],
                )?;
                Ok(())
            })
            .unwrap();

        start_worker(&connected.state);

        let rebuilt = eventually(|| copy_names(&connected.state, &omarchy) == ["theirs"]);
        assert!(rebuilt, "{:?}", copy_names(&connected.state, &omarchy));
    }

    #[test]
    fn when_the_worker_is_live_then_it_holds_the_live_lock() {
        let (connected, _) = setup();

        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(connected.state.dir().join("sync-live.lock"))
            .unwrap();

        assert!(lock.try_lock().is_err());
    }

    #[test]
    fn when_the_worker_is_live_then_its_own_database_holds_only_its_workspaces() {
        let (connected, omarchy) = setup();
        eventually(|| copy_names(&connected.state, &omarchy) == ["theirs"]);

        let mut store = orcnotes_core::Store::open(connected.state.dir()).unwrap();
        let names: Vec<String> = store
            .read(|tx| {
                let mut stmt = tx.prepare("SELECT name FROM workspaces")?;
                let names = stmt
                    .query_map([], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                Ok(names)
            })
            .unwrap();
        assert!(!names.contains(&"theirs".to_owned()), "{names:?}");
    }
}

/// What waits on the service when the app starts comes in pages before its
/// stream opens (sync-service FR-018).
mod given_a_connected_app_and_twenty_operations_another_machine_sent {
    use super::*;

    const SENT: i64 = 20;

    /// The app live once its worker has caught up, and omarchy's ID.
    fn act() -> (Connected, String) {
        let connected = connected();
        let (omarchy, _) = connected.service.add_machine("omarchy");
        for seq in 1..=SENT {
            connected
                .service
                .send_snapshot_as_next(&omarchy, &format!("theirs-{seq}"), seq);
        }
        start_worker(&connected.state);
        wait_for(&connected.state, is_live);
        (connected, omarchy)
    }

    #[test]
    fn when_its_stream_is_live_then_the_copy_holds_every_one() {
        let (connected, omarchy) = act();
        assert_eq!(
            copy_names(&connected.state, &omarchy).len(),
            usize::try_from(SENT).unwrap()
        );
    }

    #[test]
    fn when_its_stream_is_live_then_the_service_heard_its_cursor_once() {
        let (connected, _) = act();
        let last = connected.service.last_seq();
        eventually(|| connected.service.cursor_of(&connected.uid) == last);
        assert_eq!(connected.service.reports_by(&connected.uid), 1);
    }
}

/// A copy that can't be written, as on a full disk: here a file stands where
/// its folder goes.
mod given_a_connected_app_that_cant_save_another_machines_work {
    use super::*;

    fn block(state: &AppState, machine: &str) -> std::path::PathBuf {
        let dir = orcnotes::copies::copy_dir(state.dir(), machine);
        std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
        std::fs::write(&dir, "").unwrap();
        dir
    }

    /// The worker started with omarchy's work waiting and its copy blocked.
    fn setup() -> (Connected, String, std::path::PathBuf) {
        let connected = connected();
        let (omarchy, _) = connected.service.add_machine("omarchy");
        connected.service.send_snapshot_as(&omarchy, "theirs");
        let blocked = block(&connected.state, &omarchy);
        start_worker(&connected.state);
        (connected, omarchy, blocked)
    }

    fn waits(live: &Live) -> Option<u64> {
        match live.stream {
            Stream::Unsaved {
                retry_in_seconds, ..
            } => Some(retry_in_seconds),
            _ => None,
        }
    }

    #[test]
    fn when_it_keeps_failing_then_the_worker_waits_longer_each_time() {
        let (connected, _, _) = setup();

        let seen: Vec<bool> = [1, 2, 4]
            .iter()
            .map(|wait| {
                waits(&wait_for(&connected.state, |live| {
                    waits(live) == Some(*wait)
                }))
            })
            .map(|wait| wait.is_some())
            .collect();

        assert_eq!(
            (seen, waits(&connected.state.sync().live())),
            (vec![true; 3], Some(4))
        );
    }

    #[test]
    fn when_it_can_be_saved_again_then_the_copy_holds_it() {
        let (connected, omarchy, blocked) = setup();
        wait_for(&connected.state, |live| waits(live).is_some());

        std::fs::remove_file(blocked).unwrap();

        let arrived = eventually(|| copy_names(&connected.state, &omarchy) == ["theirs"]);
        assert!(arrived, "{:?}", connected.state.sync().live());
    }

    /// The stream brings one operation at a time, and the next never moves
    /// the cursor past one that wasn't saved.
    #[test]
    fn when_one_that_came_while_live_can_be_saved_again_then_the_copy_holds_it_and_the_next() {
        let connected = connected();
        let (omarchy, _) = connected.service.add_machine("omarchy");
        start_worker(&connected.state);
        wait_for(&connected.state, is_live);
        let blocked = block(&connected.state, &omarchy);
        connected.service.send_snapshot_as(&omarchy, "theirs");
        connected
            .service
            .send_snapshot_as_next(&omarchy, "later", 2);
        wait_for(&connected.state, |live| waits(live).is_some());

        std::fs::remove_file(blocked).unwrap();

        let arrived = eventually(|| copy_names(&connected.state, &omarchy).len() == 2);
        assert!(arrived, "{:?}", copy_names(&connected.state, &omarchy));
    }
}

/// The worker sends what the app's machine queued when its stream goes
/// live (sync-service FR-017).
#[test]
fn given_a_machine_that_connected_sharing_a_workspace_when_its_worker_goes_live_then_the_service_holds_the_share()
 {
    let service = SyncService::start();
    let (_uid, token) = service.add_machine("mac");
    let (_dir, _home, state) = app();
    with_workspace(&state);
    commands::sync_connect(
        &state,
        &service.url(),
        &token,
        vec!["orc-notes".to_owned()],
        Default::default(),
        Vec::new(),
        &[],
    )
    .unwrap();

    start_worker(&state);
    wait_for(&state, is_live);

    let deadline = Instant::now() + Duration::from_secs(10);
    while service.last_seq() == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(service.last_seq(), 1);
}

#[test]
fn given_a_service_clock_two_minutes_behind_this_machines_then_the_skew_is_over_the_warning() {
    let behind = orcnotes_core::clock::seconds_ago(120);

    let skew = orcnotes_sync_client::skew_seconds(&behind).unwrap();

    assert!(skew > orcnotes_sync_client::SKEW_WARNING_SECONDS, "{skew}");
}

#[test]
fn given_a_machine_that_isnt_connected_when_other_machines_are_read_then_there_are_none() {
    let (_dir, _home, state) = app();
    with_workspace(&state);

    let others = commands::other_machines(&state).unwrap();

    assert_eq!(others["machines"], serde_json::json!([]));
}

/// Sync now (sync-service FR-024, AC-021): Settings › Sync sends what's
/// queued and fetches the other machines' operations at once.
mod given_a_connected_app_whose_worker_isnt_running_and_another_machines_workspace {
    use super::*;

    #[test]
    fn when_it_syncs_now_then_it_says_it_received_the_operation() {
        let connected = connected();
        let (omarchy, _) = connected.service.add_machine("omarchy");
        connected.service.send_snapshot_as(&omarchy, "theirs");

        let synced = commands::sync_now(&connected.state).unwrap();

        assert_eq!(synced["received"], 1, "{synced}");
    }

    #[test]
    fn when_it_syncs_now_then_its_copy_of_the_other_machine_holds_the_workspace() {
        let connected = connected();
        let (omarchy, _) = connected.service.add_machine("omarchy");
        connected.service.send_snapshot_as(&omarchy, "theirs");

        commands::sync_now(&connected.state).unwrap();

        let cards = commands::workspaces(&connected.state).unwrap();
        assert!(
            cards["workspaces"]
                .as_array()
                .unwrap()
                .iter()
                .any(|card| card["name"] == "theirs" && card["read_only"] == true),
            "{cards}"
        );
    }
}

#[test]
fn given_a_machine_that_isnt_connected_when_it_syncs_now_then_it_is_refused_as_not_connected() {
    let (_dir, _home, state) = app();
    with_workspace(&state);

    let refused = commands::sync_now(&state).unwrap_err();

    assert_eq!(refused.code, "SYNC_NOT_CONNECTED");
}

/// Review of PR #142, M1: the app goes live, so its hello's seq comes
/// first; Omarchy then sends three operations the stream applies, and the
/// admin removes Omarchy. The stream's list of machines alone, with no
/// hello after, judges Omarchy removed.
mod given_the_app_live_when_another_machine_sends_work_and_is_removed {
    use super::*;

    fn act() -> (Connected, String, Vec<String>) {
        let connected = connected();
        start_worker(&connected.state);
        wait_for(&connected.state, is_live);
        let (omarchy, _) = connected.service.add_machine("omarchy");
        for (machine_seq, name) in [(1, "notes"), (2, "drafts"), (3, "ideas")] {
            connected
                .service
                .send_snapshot_as_next(&omarchy, name, machine_seq);
        }
        let last = connected.service.last_seq();
        let dir = connected.state.dir().to_path_buf();
        let applied = || {
            let copy = orcnotes::copies::copy_dir(&dir, &omarchy);
            let Ok(orcnotes_core::read_only::Opened::Ready(mut store)) =
                orcnotes_core::read_only::open(&copy)
            else {
                return false;
            };
            let cursor = store
                .read(|tx| {
                    Ok(tx
                        .query_row(
                            "SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = 'copy_cursor'",
                            [],
                            |row| row.get::<_, i64>(0),
                        )
                        .unwrap_or(0))
                })
                .unwrap_or(0);
            cursor >= last
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        while !applied() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        // As the web UI removes it, which wakes every stream.
        connected.service.remove_and_close(&omarchy);
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut removed = Vec::new();
        while Instant::now() < deadline {
            removed = orcnotes::kept::removed_owners(&dir, std::slice::from_ref(&omarchy)).unwrap();
            if !removed.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        (connected, omarchy, removed)
    }

    #[test]
    fn then_omarchy_is_judged_removed() {
        let (_connected, omarchy, removed) = act();

        assert_eq!(removed, vec![omarchy]);
    }
}

/// Review of PR #142, M1: a list of machines in `machines_at` is saved with
/// the seq the service read it at, even ahead of anything the stream has
/// relayed: here, Omarchy's operation is stored without waking the stream,
/// then a machine joins, which lists the machines again.
mod given_the_app_live_when_the_services_seq_runs_ahead_of_the_stream {
    use super::*;

    #[test]
    fn then_sync_json_keeps_the_services_last_seq() {
        let connected = connected();
        start_worker(&connected.state);
        wait_for(&connected.state, is_live);
        let (omarchy, _) = connected.service.add_machine("omarchy");
        wait_for(&connected.state, |live| {
            live.machines
                .iter()
                .any(|machine| machine.name == "omarchy")
        });
        connected
            .service
            .store_snapshot_quietly(&omarchy, "notes", 1);
        let last = connected.service.last_seq();

        connected.service.add_machine("later");
        let saved = || {
            cli_files(&connected.state)
                .connection()
                .ok()
                .flatten()
                .and_then(|connection| connection.machines_seq)
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        while saved() != Some(last) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }

        assert_eq!(saved(), Some(last));
    }
}

/// A fresh install, where Settings › Sync connects before any CLI command
/// has created the database (issue #214): the app never creates it, and its
/// worker waits for the one the CLI creates (ADR 0007).
mod given_a_machine_with_no_database_that_connects_from_the_app {
    use super::*;

    struct Fresh {
        _service: SyncService,
        _dir: TempDir,
        _home: TempDir,
        state: AppState,
    }

    fn setup() -> Fresh {
        let service = SyncService::start();
        let (_uid, token) = service.add_machine("mac");
        let dir = tempfile::tempdir().unwrap();
        let (state, home) = support::state(dir.path());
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
        Fresh {
            _service: service,
            _dir: dir,
            _home: home,
            state,
        }
    }

    /// A little longer than the worker waits between looks for the database.
    pub(super) const LOOK_AGAIN: Duration = Duration::from_millis(2500);

    fn database(state: &AppState) -> bool {
        state
            .dir()
            .join(orcnotes_core::store::DATABASE_FILE)
            .exists()
    }

    #[test]
    fn when_it_has_connected_then_no_database_is_created() {
        let fresh = setup();
        assert!(!database(&fresh.state));
    }

    #[test]
    fn when_the_worker_starts_and_runs_a_while_then_no_database_is_created() {
        let fresh = setup();
        start_worker(&fresh.state);
        let _ = wait_for(&fresh.state, |live| {
            live.stream == Stream::WaitingForDatabase
        });
        // A little past the worker's 2 s look for the database, so it has
        // looked again at least once.
        std::thread::sleep(LOOK_AGAIN);
        assert!(!database(&fresh.state));
    }

    #[test]
    fn when_the_worker_starts_then_its_stream_waits_for_the_database() {
        let fresh = setup();
        start_worker(&fresh.state);
        let live = wait_for(&fresh.state, |live| {
            live.stream == Stream::WaitingForDatabase
        });
        assert_eq!(live.stream, Stream::WaitingForDatabase);
    }

    #[test]
    fn when_its_status_is_read_then_the_stream_says_it_waits_for_the_database() {
        let fresh = setup();
        start_worker(&fresh.state);
        let _ = wait_for(&fresh.state, |live| {
            live.stream == Stream::WaitingForDatabase
        });
        let status = commands::sync_status(&fresh.state).unwrap();
        assert_eq!(status["stream"]["state"], "waiting_for_database");
    }

    /// The worker and the data-folder watcher that wakes it when the
    /// database changes or appears, as the app wires them.
    fn start_following_the_database(state: &AppState) {
        start_worker(state);
        let sync = state.sync().clone();
        orcnotes_desktop::watcher::spawn(
            state.dir().to_path_buf(),
            move || sync.database_changed(),
            |_| {},
            || {},
        );
    }

    #[test]
    fn when_the_cli_creates_the_database_then_the_stream_goes_live() {
        let fresh = setup();
        start_following_the_database(&fresh.state);
        let _ = wait_for(&fresh.state, |live| {
            live.stream == Stream::WaitingForDatabase
        });
        orcnotes_core::Store::open(fresh.state.dir()).unwrap();
        let live = wait_for(&fresh.state, is_live);
        assert!(is_live(&live), "{live:?}");
    }

    #[test]
    fn when_sync_now_runs_then_no_database_is_created() {
        let fresh = setup();
        let _ = commands::sync_now(&fresh.state);
        assert!(!database(&fresh.state));
    }

    #[test]
    fn when_sync_now_runs_then_it_is_refused_as_database_missing() {
        let fresh = setup();
        let refused = commands::sync_now(&fresh.state).unwrap_err();
        assert_eq!(refused.code, "DATABASE_MISSING");
    }
}

/// The CLI creates the database file, then migrates it in one transaction:
/// in between, the file holds no schema yet, which the app reads as older.
/// The app never migrates it (ADR 0007), so the worker and Sync now wait.
mod given_a_connected_machine_whose_database_the_cli_has_only_begun {
    use super::given_a_machine_with_no_database_that_connects_from_the_app::LOOK_AGAIN;
    use super::*;

    pub(super) struct Begun {
        _service: SyncService,
        _dir: TempDir,
        _home: TempDir,
        pub(super) state: AppState,
    }

    /// A machine connected from the app, whose data folder then gets the
    /// database `make` leaves there.
    pub(super) fn connected_then(make: impl FnOnce(&std::path::Path)) -> Begun {
        let service = SyncService::start();
        let (_uid, token) = service.add_machine("mac");
        let dir = tempfile::tempdir().unwrap();
        let (state, home) = support::state(dir.path());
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
        make(&dir.path().join(orcnotes_core::store::DATABASE_FILE));
        Begun {
            _service: service,
            _dir: dir,
            _home: home,
            state,
        }
    }

    fn setup() -> Begun {
        // As the CLI's Store::open leaves it before its migrations commit:
        // a WAL database at user_version 0.
        connected_then(|path| {
            let conn = rusqlite::Connection::open(path).unwrap();
            conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        })
    }

    pub(super) fn schema_version(state: &AppState) -> i64 {
        orcnotes_core::read_only::status(state.dir())
            .unwrap()
            .schema_version
            .unwrap_or_default()
    }

    #[test]
    fn when_the_worker_starts_then_its_stream_waits_for_the_database() {
        let begun = setup();
        start_worker(&begun.state);
        let live = wait_for(&begun.state, |live| {
            live.stream == Stream::WaitingForDatabase
        });
        assert_eq!(live.stream, Stream::WaitingForDatabase);
    }

    #[test]
    fn when_the_worker_starts_and_runs_a_while_then_it_never_migrates_the_database() {
        let begun = setup();
        start_worker(&begun.state);
        let _ = wait_for(&begun.state, |live| {
            live.stream == Stream::WaitingForDatabase
        });
        std::thread::sleep(LOOK_AGAIN);
        assert_eq!(schema_version(&begun.state), 0);
    }

    #[test]
    fn when_the_cli_finishes_migrating_it_then_the_stream_goes_live() {
        let begun = setup();
        start_worker(&begun.state);
        let _ = wait_for(&begun.state, |live| {
            live.stream == Stream::WaitingForDatabase
        });
        orcnotes_core::Store::open(begun.state.dir()).unwrap();
        let live = wait_for(&begun.state, is_live);
        assert!(is_live(&live), "{live:?}");
    }

    #[test]
    fn when_sync_now_runs_then_it_never_migrates_the_database() {
        let begun = setup();
        let _ = commands::sync_now(&begun.state);
        assert_eq!(schema_version(&begun.state), 0);
    }

    #[test]
    fn when_sync_now_runs_then_it_is_refused_as_database_too_old() {
        let begun = setup();
        let refused = commands::sync_now(&begun.state).unwrap_err();
        assert_eq!(refused.code, "DATABASE_TOO_OLD");
    }
}

/// A database at a schema older than the app's own that the app still reads,
/// as an update of the app leaves it until the next CLI command migrates it.
/// The app reads it through a copy in memory, but never migrates the file
/// (ADR 0007), so the worker and Sync now wait for the CLI.
mod given_a_connected_machine_whose_database_is_at_an_older_readable_schema {
    use super::given_a_connected_machine_whose_database_the_cli_has_only_begun::{
        Begun, connected_then, schema_version,
    };
    use super::given_a_machine_with_no_database_that_connects_from_the_app::LOOK_AGAIN;
    use super::*;

    const OLDER: i64 = orcnotes_core::schema::SCHEMA_VERSION - 1;

    fn setup() -> Begun {
        assert!(orcnotes_core::read_only::readable(OLDER));
        connected_then(|path| {
            let conn = rusqlite::Connection::open(path).unwrap();
            orcnotes_core::schema::create_at_version(&conn, OLDER).unwrap();
        })
    }

    #[test]
    fn when_the_worker_starts_then_its_stream_waits_for_the_cli() {
        let older = setup();
        start_worker(&older.state);
        let live = wait_for(&older.state, |live| {
            live.stream == Stream::WaitingForDatabase
        });
        assert_eq!(live.stream, Stream::WaitingForDatabase);
    }

    #[test]
    fn when_the_worker_starts_and_runs_a_while_then_it_never_migrates_the_database() {
        let older = setup();
        start_worker(&older.state);
        let _ = wait_for(&older.state, |live| {
            live.stream == Stream::WaitingForDatabase
        });
        std::thread::sleep(LOOK_AGAIN);
        assert_eq!(schema_version(&older.state), OLDER);
    }

    #[test]
    fn when_the_cli_migrates_it_then_the_stream_goes_live() {
        let older = setup();
        start_worker(&older.state);
        let _ = wait_for(&older.state, |live| {
            live.stream == Stream::WaitingForDatabase
        });
        orcnotes_core::Store::open(older.state.dir()).unwrap();
        let live = wait_for(&older.state, is_live);
        assert!(is_live(&live), "{live:?}");
    }

    #[test]
    fn when_sync_now_runs_then_it_never_migrates_the_database() {
        let older = setup();
        let _ = commands::sync_now(&older.state);
        assert_eq!(schema_version(&older.state), OLDER);
    }

    #[test]
    fn when_sync_now_runs_then_it_is_refused_as_database_too_old() {
        let older = setup();
        let refused = commands::sync_now(&older.state).unwrap_err();
        assert_eq!(refused.code, "DATABASE_TOO_OLD");
    }
}

/// A database file the app can't even read the state of, as when SQLite
/// can't open it: the worker can't tell whether it's at the app's own
/// schema, so it waits as for one the CLI has yet to create or update, and
/// never opens it read-write.
mod given_a_connected_machine_whose_database_state_cant_be_read {
    use super::given_a_connected_machine_whose_database_the_cli_has_only_begun::{
        Begun, connected_then,
    };
    use super::given_a_machine_with_no_database_that_connects_from_the_app::LOOK_AGAIN;
    use super::*;

    fn setup() -> Begun {
        let begun = connected_then(|path| {
            std::fs::write(
                path,
                b"not an Orc Notes database, nor SQLite at all ".repeat(8),
            )
            .unwrap();
        });
        assert!(orcnotes_core::read_only::status(begun.state.dir()).is_err());
        begun
    }

    #[test]
    fn when_the_worker_starts_then_its_stream_waits_for_the_database() {
        let unreadable = setup();
        start_worker(&unreadable.state);
        let live = wait_for(&unreadable.state, |live| {
            live.stream == Stream::WaitingForDatabase
        });
        assert_eq!(live.stream, Stream::WaitingForDatabase);
    }

    #[test]
    fn when_the_worker_looks_again_then_it_logs_why_only_once() {
        let unreadable = setup();
        let logs = tempfile::tempdir().unwrap();
        let log = orcnotes_desktop::applog::open(logs.path()).unwrap();
        start_worker(&unreadable.state);
        let _ = wait_for(&unreadable.state, |live| {
            live.stream == Stream::WaitingForDatabase
        });
        std::thread::sleep(LOOK_AGAIN);
        let database = unreadable
            .state
            .dir()
            .join(orcnotes_core::store::DATABASE_FILE)
            .display()
            .to_string();
        let lines = std::fs::read_to_string(log)
            .unwrap()
            .lines()
            .filter(|line| line.contains(&database))
            .count();
        assert_eq!(lines, 1);
    }
}

/// A database at a schema newer than the app's: Sync now gives the app's own
/// advice, to update Orc Notes, not the CLI's.
mod given_a_connected_machine_whose_database_is_newer_than_the_app {
    use super::given_a_connected_machine_whose_database_the_cli_has_only_begun::{
        Begun, connected_then,
    };
    use super::*;

    fn setup() -> Begun {
        connected_then(|path| {
            let conn = rusqlite::Connection::open(path).unwrap();
            orcnotes_core::schema::create_at_version(&conn, orcnotes_core::schema::SCHEMA_VERSION)
                .unwrap();
            conn.pragma_update(
                None,
                "user_version",
                orcnotes_core::schema::SCHEMA_VERSION + 1,
            )
            .unwrap();
        })
    }

    #[test]
    fn when_sync_now_runs_then_it_says_to_update_orc_notes() {
        let newer = setup();
        let refused = commands::sync_now(&newer.state).unwrap_err();
        assert!(
            refused.message.contains("update Orc Notes"),
            "{}",
            refused.message
        );
    }
}
