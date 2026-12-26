//! The CLI catches up before a command when no app holds `sync-live.lock`,
//! within the command's network budget (sync-service FR-021, FR-038,
//! AC-018; T6.10), through the in-process sync service: the mac, with the
//! workspace `repo` and its session s1, and the box, which holds the mac's
//! copy. No app is live on the box.

mod support;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use support::Env;
use support::sync_service::SyncService;

const LINE: &str = "The mac's line since the box synced.";

fn connect(env: &Env, service: &SyncService, name: &str) {
    let (_, token) = service.add_machine(name);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env.ok(&["sync", "now"]);
}

/// The mac, with the workspace `repo` and its session s1, and the box,
/// caught up, with no app live on it.
fn setup() -> (SyncService, Env, Env) {
    let service = SyncService::start();
    let mac = Env::with_session();
    connect(&mac, &service, "mac");
    let bx = Env::new();
    connect(&bx, &service, "box");
    bx.close_app();
    (service, mac, bx)
}

/// The box's read of the mac's log, with `--json`.
fn read_copy(bx: &Env) -> serde_json::Value {
    bx.json(&["--machine", "mac", "--workspace", "repo", "log"])
}

/// The texts of the mac's log lines, as the box's copy holds them.
fn copy_texts(bx: &Env) -> Vec<String> {
    let read = read_copy(bx);
    read["data"]["log_lines"]
        .as_array()
        .unwrap_or_else(|| panic!("{read}"))
        .iter()
        .filter_map(|line| line["text"].as_str().map(str::to_owned))
        .collect()
}

/// This machine's cursor: the last `seq` it has seen.
fn cursor(env: &Env) -> i64 {
    orcnotes::copies::cursor(&env.data).unwrap()
}

/// Points the machine's connection at `url`, as if its service moved there.
fn point_at(env: &Env, url: &str) {
    let path = env.data.join("sync.json");
    let mut settings: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    settings["connection"]["service"]["url"] = serde_json::Value::String(url.to_owned());
    std::fs::write(&path, settings.to_string()).unwrap();
}

/// A listener in front of `service` that passes on the first `limit`
/// requests it takes, over however many connections, and never answers a later
/// one. Returns its URL, and how many requests it took.
fn answers_at_most(service: &SyncService, limit: usize) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let upstream = service.url().trim_start_matches("http://").to_owned();
    let taken = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&taken);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut server = TcpStream::connect(&upstream).unwrap();
            pipe(server.try_clone().unwrap(), stream.try_clone().unwrap());
            let count = Arc::clone(&count);
            std::thread::spawn(move || {
                let mut buffer = [0; 16 * 1024];
                let mut held = false;
                while let Ok(n) = stream.read(&mut buffer) {
                    // The client sends each request's head in one write.
                    if buffer[..n].windows(11).any(|text| text == b" HTTP/1.1\r\n") {
                        held = count.fetch_add(1, Ordering::SeqCst) >= limit;
                    }
                    if n == 0 || !held && server.write_all(&buffer[..n]).is_err() {
                        break;
                    }
                }
                let _ = server.shutdown(std::net::Shutdown::Write);
            });
        }
    });
    (url, taken)
}

/// A listener in front of `service` on a line too slow for a large answer:
/// it carries the first `bytes` of each and never the rest. Returns its URL.
fn carries_at_most(service: &SyncService, bytes: u64) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let upstream = service.url().trim_start_matches("http://").to_owned();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for mut stream in listener.incoming().flatten() {
            let server = TcpStream::connect(&upstream).unwrap();
            pipe(stream.try_clone().unwrap(), server.try_clone().unwrap());
            held.push(std::thread::spawn(move || {
                let _ = std::io::copy(&mut server.take(bytes), &mut stream);
                stream
            }));
        }
    });
    url
}

/// A listener in front of `service` on a line that is slow to respond: each
/// new connection takes `delay` before it carries anything. Returns its URL.
fn connects_after(service: &SyncService, delay: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let upstream = service.url().trim_start_matches("http://").to_owned();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let upstream = upstream.clone();
            std::thread::spawn(move || {
                std::thread::sleep(delay);
                let server = TcpStream::connect(upstream).unwrap();
                pipe(stream.try_clone().unwrap(), server.try_clone().unwrap());
                pipe(server, stream);
            });
        }
    });
    url
}

/// A listener in front of `service` that passes each request on `delay` after
/// it came, over however many connections. Returns its URL, and what it was
/// asked: each request's first line.
fn answers_after(service: &SyncService, delay: Duration) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let asking = Arc::clone(&asked);
    let upstream = service.url().trim_start_matches("http://").to_owned();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut server = TcpStream::connect(&upstream).unwrap();
            pipe(server.try_clone().unwrap(), stream.try_clone().unwrap());
            let asked = Arc::clone(&asking);
            std::thread::spawn(move || {
                let mut buffer = [0; 16 * 1024];
                while let Ok(n) = stream.read(&mut buffer) {
                    // The client sends each request's head in one write.
                    let text = String::from_utf8_lossy(&buffer[..n]);
                    if let Some((line, _)) = text.split_once(" HTTP/1.1\r\n") {
                        asked.lock().unwrap().push(line.to_owned());
                        std::thread::sleep(delay);
                    }
                    if n == 0 || server.write_all(&buffer[..n]).is_err() {
                        break;
                    }
                }
                let _ = server.shutdown(std::net::Shutdown::Write);
            });
        }
    });
    (url, asked)
}

/// Copies what `from` reads into `to`, on a thread of its own.
fn pipe(mut from: TcpStream, mut to: TcpStream) {
    std::thread::spawn(move || {
        let mut buffer = [0; 16 * 1024];
        while let Ok(n) = from.read(&mut buffer) {
            if n == 0 || to.write_all(&buffer[..n]).is_err() {
                break;
            }
        }
        let _ = to.shutdown(std::net::Shutdown::Write);
    });
}

/// Adds `n` operations of the box's own at the service, after everything
/// it has seen: one more than the largest page holds.
/// Each copies the service's smallest operation, so a page is served well
/// within the command's 1.5 seconds even in a debug build; copies of
/// the first, a whole workspace's share, made a page take most of them.
fn add_own_operations(service: &SyncService, bx: &Env, n: usize) {
    let uid = orcnotes_core::sync::settings::Files::in_dir(&bx.data)
        .connection()
        .unwrap()
        .unwrap()
        .machine
        .id;
    service.execute(&format!(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {n})
         INSERT INTO operations
           (op, machine_id, machine_seq, workspace, kind, envelope, size, received_at)
         SELECT printf('0193a1b2-0000-7000-8000-%012d', i), m.id, 100000 + i, NULL, t.kind,
                json_set(t.envelope, '$.op', printf('0193a1b2-0000-7000-8000-%012d', i),
                         '$.machine', m.uid, '$.machine_seq', 100000 + i),
                100, t.received_at
           FROM n,
                (SELECT id, uid FROM machines WHERE uid = '{uid}') m,
                (SELECT kind, envelope, received_at FROM operations
                  ORDER BY length(envelope), seq LIMIT 1) t;"
    ));
}

mod given_the_mac_logged_a_line_since_the_box_synced {
    use super::*;

    #[test]
    fn when_the_box_reads_the_macs_copy_then_it_holds_the_line() {
        let (_service, mac, bx) = setup();
        mac.write(&["log", "add", LINE]);

        let texts = copy_texts(&bx);

        assert!(texts.contains(&LINE.to_owned()), "{texts:?}");
    }
}

/// The mac's line, at the service, of a kind no build here knows.
mod given_the_macs_line_is_of_a_kind_no_build_here_knows {
    use super::*;

    fn setup_unreadable() -> (SyncService, Env, Env) {
        let (service, mac, bx) = setup();
        mac.write(&["log", "add", LINE]);
        service.execute(
            "UPDATE operations
                SET kind = 'entry.teleport',
                    envelope = json_set(envelope, '$.kind', 'entry.teleport')
              WHERE seq = (SELECT MAX(seq) FROM operations);",
        );
        (service, mac, bx)
    }

    #[test]
    fn when_the_box_reads_then_a_notice_names_sync_update_required() {
        let (_service, _mac, bx) = setup_unreadable();

        let read = read_copy(&bx);

        assert!(
            read["notices"]
                .as_array()
                .is_some_and(|notices| notices.iter().any(|notice| notice
                    .as_str()
                    .is_some_and(|notice| notice.contains("SYNC_UPDATE_REQUIRED")))),
            "{read}"
        );
    }
}

/// 100 of the box's own operations at the service: four pages, of 4, 16, 64,
/// and the last 16, well within the command's 1.5 seconds.
mod given_a_few_small_pages_at_the_service {
    use super::*;

    #[test]
    fn when_the_box_reads_then_it_catches_up_to_the_last_operation() {
        let (service, _mac, bx) = setup();
        add_own_operations(&service, &bx, 100);

        bx.ok(&["--machine", "mac", "--workspace", "repo", "log"]);

        assert_eq!(cursor(&bx), service.last_seq());
    }
}

/// 501 of the box's own operations at the service, several pages, and a service
/// that answers the first page's requests and nothing after.
mod given_a_service_that_stops_answering_after_the_first_page {
    use super::*;

    fn setup_pages() -> (SyncService, Env, i64) {
        let (service, _mac, bx) = setup();
        let before = cursor(&bx);
        add_own_operations(&service, &bx, 501);
        // Checking the cursor, then the first page.
        let (url, _) = answers_at_most(&service, 2);
        point_at(&bx, &url);
        (service, bx, before)
    }

    #[test]
    fn when_the_box_reads_then_it_keeps_the_first_page() {
        let (_service, bx, before) = setup_pages();

        bx.ok(&["--machine", "mac", "--workspace", "repo", "log"]);

        assert_eq!(cursor(&bx), before + 4);
    }

    /// Its first page is the one after what the first read kept. How many more
    /// it fetches in its 1.5 seconds depends on the machine's speed.
    #[test]
    fn when_the_box_reads_again_then_it_goes_on_from_there() {
        let (service, bx, _before) = setup_pages();
        bx.ok(&["--machine", "mac", "--workspace", "repo", "log"]);
        let kept = cursor(&bx);
        let (url, asked) = answers_after(&service, Duration::ZERO);
        point_at(&bx, &url);

        bx.ok(&["--machine", "mac", "--workspace", "repo", "log"]);

        let asked = asked.lock().unwrap();
        // Checking the cursor asks for one operation, and a page for more.
        let first_page = asked.iter().find(|line| !line.ends_with("&limit=1"));
        let after_kept = format!("GET /v1/ops?after={kept}&");
        assert!(
            first_page.is_some_and(|line| line.starts_with(&after_kept)),
            "kept {kept}, then asked {asked:?}"
        );
    }
}

/// 501 of the box's own operations at the service, on a line that never
/// carries a whole page of them, as one with the parts of full copies
/// (prune-old-work NFR-004).
mod given_a_line_too_slow_for_a_whole_page {
    use super::*;

    #[test]
    fn when_the_box_reads_then_it_keeps_what_the_line_carried() {
        let (service, _mac, bx) = setup();
        let before = cursor(&bx);
        add_own_operations(&service, &bx, 501);
        point_at(&bx, &carries_at_most(&service, 40_000));

        bx.ok(&["--machine", "mac", "--workspace", "repo", "log"]);

        assert!(cursor(&bx) > before);
    }
}

/// 300 of the box's own operations at the service, on a line whose
/// connections each take as long as one over TLS at a 90 ms round trip.
mod given_a_line_slow_to_connect {
    use super::*;

    #[test]
    fn when_the_box_reads_then_it_fetches_more_than_a_few_small_pages() {
        let (service, _mac, bx) = setup();
        let before = cursor(&bx);
        add_own_operations(&service, &bx, 300);
        point_at(&bx, &connects_after(&service, Duration::from_millis(270)));

        bx.ok(&["--machine", "mac", "--workspace", "repo", "log"]);

        let fetched = cursor(&bx) - before;
        assert!(fetched > 80, "{fetched}");
    }
}

/// 300 of the box's own operations at the service, on a line where every
/// answer takes long to begin, and then arrives at once.
mod given_a_line_slow_to_answer {
    use super::*;

    /// The box starts at cursor 0, so its first request is its first page, of
    /// 4, and its third comes well within its 1.5 seconds. If the wait for an
    /// answer kept the pages from growing, they'd stay at 16.
    #[test]
    fn when_the_box_reads_then_its_pages_grow_past_16() {
        let (service, _mac, bx) = setup();
        add_own_operations(&service, &bx, 300);
        bx.sql("DELETE FROM sync_state WHERE key IN ('cursor', 'cursor_op')");
        let (url, asked) = answers_after(&service, Duration::from_millis(270));
        point_at(&bx, &url);

        bx.ok(&["--machine", "mac", "--workspace", "repo", "log"]);

        let asked = asked.lock().unwrap();
        assert!(
            asked.iter().any(|line| line.ends_with("limit=64")),
            "{asked:?}"
        );
    }
}

/// A service that takes the box's connections and never answers.
mod given_a_service_that_never_answers {
    use super::*;

    fn setup_silent() -> (SyncService, Env, Arc<AtomicUsize>) {
        let (service, _mac, bx) = setup();
        let (url, taken) = answers_at_most(&service, 0);
        point_at(&bx, &url);
        (service, bx, taken)
    }

    #[test]
    fn when_the_box_reads_twice_then_the_second_skips_the_network() {
        let (_service, bx, taken) = setup_silent();
        bx.ok(&["--machine", "mac", "--workspace", "repo", "log"]);

        bx.ok(&["--machine", "mac", "--workspace", "repo", "log"]);

        assert_eq!(taken.load(Ordering::SeqCst), 1);
    }

    /// Review round 1 of PR #240, L6: what the timing test below relies on,
    /// in a test of its own.
    #[test]
    fn when_the_box_reads_three_times_with_the_skip_cleared_then_each_read_waits_on_the_service() {
        let (_service, bx, taken) = setup_silent();

        for _ in 0..3 {
            bx.sql(&format!(
                "DELETE FROM sync_state WHERE key = '{}'",
                orcnotes_core::sync::outbox::SEND_FAILED_KEY
            ));
            bx.ok(&["--machine", "mac", "--workspace", "repo", "log"]);
        }

        assert_eq!(taken.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn when_the_box_reads_then_it_takes_at_most_1_5_seconds_longer_than_unconnected() {
        let (_service, bx, _taken) = setup_silent();
        let unconnected = Env::new();
        unconnected.ok(&["init"]);
        // The fastest of three reads each way, so one read a busy runner
        // slows isn't taken for the network's wait. Each connected read
        // waits on the service again: the 30 seconds a failure skips the
        // network for are cleared before it.
        let timed = |env: &Env, args: &[&str]| {
            let start = Instant::now();
            env.ok(args);
            start.elapsed()
        };
        let baseline = (0..3).map(|_| timed(&unconnected, &["log"])).min().unwrap();
        let connected = (0..3)
            .map(|_| {
                bx.sql(&format!(
                    "DELETE FROM sync_state WHERE key = '{}'",
                    orcnotes_core::sync::outbox::SEND_FAILED_KEY
                ));
                timed(&bx, &["--machine", "mac", "--workspace", "repo", "log"])
            })
            .min()
            .unwrap();

        let added = connected.saturating_sub(baseline);

        // 1.5 seconds on the network, and a little for the CLI's own work
        // on a busy machine.
        assert!(added < Duration::from_millis(2000), "{added:?}");
    }
}

/// Review round 1 of PR #240, L1: a box whose cursor is 0, as one reset
/// after its service was restored, so its catch-up's first request is the
/// first page, and a service that takes its connections and never answers.
mod given_a_box_at_cursor_0_and_a_service_that_never_answers {
    use super::*;

    fn setup_silent() -> (SyncService, Env, Arc<AtomicUsize>) {
        let (service, _mac, bx) = setup();
        bx.sql("DELETE FROM sync_state WHERE key IN ('cursor', 'cursor_op')");
        let (url, taken) = answers_at_most(&service, 0);
        point_at(&bx, &url);
        (service, bx, taken)
    }

    #[test]
    fn when_the_box_reads_twice_then_the_second_skips_the_network() {
        let (_service, bx, taken) = setup_silent();
        bx.ok(&["--machine", "mac", "--workspace", "repo", "log"]);

        bx.ok(&["--machine", "mac", "--workspace", "repo", "log"]);

        assert_eq!(taken.load(Ordering::SeqCst), 1);
    }
}
