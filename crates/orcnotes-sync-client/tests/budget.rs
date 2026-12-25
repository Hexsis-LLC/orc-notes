//! One network budget per command (sync-service FR-038, #202): every
//! network step a command takes, the catch-up before it and the send after
//! it, counts against 1.5 seconds timed from its first network step, with
//! reading the outbox and recording a failure inside it.

use orcnotes_core::sync::settings::{Connection, Files, Machine, Service, Settings};
use orcnotes_sync_client::Budget;
use orcnotes_sync_client::send::{self, State};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// A listener on loopback that takes every connection and never answers,
/// as a service that hangs does: its address, and how many connections it
/// took.
fn never_answers() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let taken = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&taken);
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming().flatten() {
            count.fetch_add(1, Ordering::SeqCst);
            held.push(stream);
        }
    });
    (address, taken)
}

/// A listener on loopback that answers its first request with `status`
/// after `after`, as a proxy does, and takes every later connection
/// without answering.
fn answers_once_then_hangs(status: &str, after: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let status = status.to_owned();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        let mut first = true;
        for mut stream in listener.incoming().flatten() {
            if first {
                first = false;
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request);
                std::thread::sleep(after);
                let _ = stream.write_all(
                    format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
                        .as_bytes(),
                );
            }
            held.push(stream);
        }
    });
    address
}

/// A listener on loopback that never answers and, once it takes a
/// connection, has another process hold the database in `dir` for 3
/// seconds, as the app does while it writes: its address.
fn never_answers_while_the_database_is_held(dir: std::path::PathBuf) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming().flatten() {
            if held.is_empty() {
                hold_the_database(&dir, Duration::from_secs(3));
            }
            held.push(stream);
        }
    });
    address
}

/// Holds the database in `dir` in a write for `how_long`, as another
/// process writing does, on a thread of its own: returns once the write
/// holds it, the thread to join.
fn hold_the_database(dir: &std::path::Path, how_long: Duration) -> std::thread::JoinHandle<()> {
    let dir = dir.to_owned();
    let (holding, held) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        let mut store = orcnotes_core::Store::open(&dir).unwrap();
        store
            .write(|_| {
                holding.send(()).unwrap();
                std::thread::sleep(how_long);
                Ok(())
            })
            .unwrap();
    });
    held.recv().unwrap();
    holder
}

/// A request as the service reads it: its first line and its body.
fn read_request(stream: &mut std::net::TcpStream) -> (String, String) {
    let mut seen = Vec::new();
    let mut byte = [0u8; 1];
    while !seen.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).unwrap_or(0) == 0 {
            break;
        }
        seen.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&seen).into_owned();
    let length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    let _ = stream.read_exact(&mut body);
    (
        head.lines().next().unwrap_or_default().to_owned(),
        String::from_utf8_lossy(&body).into_owned(),
    )
}

/// The service's answer to a send whose `body` holds operations named
/// `op-<n>`: each gets the seq `<n>`, the same on every repeat, as the
/// service gives a repeat the seq it first gave.
fn accepted(body: &str) -> String {
    let sent: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let ops: Vec<serde_json::Value> = sent["ops"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|op| op["op"].as_str().map(str::to_owned))
        .map(|op| {
            let seq: i64 = op.trim_start_matches("op-").parse().unwrap_or(0);
            serde_json::json!({ "op": op, "seq": seq })
        })
        .collect();
    serde_json::json!({ "ops": ops }).to_string()
}

fn respond(stream: &mut std::net::TcpStream, status: &str, body: &str) {
    let _ = stream.write_all(
        format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    );
}

/// A listener on loopback that, at its first request, has another process
/// hold the database in `dir` for `how_long` and, once it does, answers
/// with `first`: a status and a body; it accepts every later send, as the
/// service does. Its address.
fn answers_while_the_database_is_held(
    dir: std::path::PathBuf,
    how_long: Duration,
    first: fn(&str) -> (String, String),
) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for (answered, mut stream) in listener.incoming().flatten().enumerate() {
            let (_, body) = read_request(&mut stream);
            if answered == 0 {
                hold_the_database(&dir, how_long);
                let (status, answer) = first(&body);
                respond(&mut stream, &status, &answer);
            } else {
                respond(&mut stream, "200 OK", &accepted(&body));
            }
        }
    });
    address
}

/// The seq this machine's outbox records for each operation, in order,
/// and how many wait to be sent.
fn outbox(dir: &std::path::Path) -> (Vec<(String, Option<i64>)>, i64) {
    let store = orcnotes_core::Store::open(dir).unwrap();
    let conn = store.connection();
    let mut stmt = conn
        .prepare("SELECT op, seq FROM sync_outbox ORDER BY machine_seq")
        .unwrap();
    let seqs = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let waiting = conn
        .query_row(
            "SELECT COUNT(*) FROM sync_outbox WHERE sent_at IS NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    (seqs, waiting)
}

/// Waits for the database in `dir` to be free again.
fn until_free(dir: &std::path::Path) {
    let mut store = orcnotes_core::Store::open(dir).unwrap();
    store.write(|_| Ok(())).unwrap();
}

/// A data folder connected to `url`, with one operation queued to send.
fn connected_to(url: &str) -> (tempfile::TempDir, Files) {
    let dir = tempfile::tempdir().unwrap();
    let files = connected_in(dir.path(), url);
    (dir, files)
}

/// The data folder `dir` connected to `url`, with one operation queued to
/// send.
fn connected_in(dir: &std::path::Path, url: &str) -> Files {
    let files = Files::in_dir(dir);
    let machine = Machine {
        id: "0190a0b0-0000-7000-8000-000000000001".to_owned(),
        name: "mac".to_owned(),
        slot: 1,
        version: None,
    };
    files
        .write(&Settings {
            connection: Some(Connection {
                service: Service {
                    url: url.to_owned(),
                    id: "service".to_owned(),
                },
                machine: machine.clone(),
                machines: vec![machine.clone()],
                connected_at: "2026-12-12T00:00:00.000Z".to_owned(),
                arrived_at: None,
                removed_at: None,
                machines_seq: None,
                drops_replaced: None,
            }),
            last_disconnect: None,
        })
        .unwrap();
    files
        .write_token("a-machine-token-made-for-this-test")
        .unwrap();
    let mut store = orcnotes_core::Store::open(dir).unwrap();
    store
        .write(|tx| {
            tx.execute(
                "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
                 VALUES ('op-1', ?1, 1, NULL, 'machine.add', '{\"op\":\"op-1\"}', '2026-12-12T00:00:00.000Z')",
                [&machine.id],
            )?;
            Ok(())
        })
        .unwrap();
    files
}

mod given_a_service_that_never_answers {
    use super::*;

    #[test]
    fn when_a_write_sends_then_it_returns_within_1_5_seconds_of_its_first_network_step() {
        let (url, _) = never_answers();
        let (_dir, files) = connected_to(&url);
        let budget = Budget::per_command();
        let start = Instant::now();

        send::after_write(&files, &budget);

        let took = start.elapsed();
        assert!(took < Duration::from_millis(1500), "{took:?}");
    }

    #[test]
    fn when_a_write_sends_then_its_operation_stays_queued() {
        let (url, _) = never_answers();
        let (_dir, files) = connected_to(&url);

        let report = send::after_write(&files, &Budget::per_command());

        assert_eq!(report.state, State::Queued, "{report:?}");
    }

    #[test]
    fn when_a_step_before_spent_part_of_the_budget_then_the_send_ends_within_what_is_left() {
        let (url, _) = never_answers();
        let (_dir, files) = connected_to(&url);
        let budget = Budget::per_command();
        let start = Instant::now();
        budget.start();
        // A catch-up before the command that took a second.
        std::thread::sleep(Duration::from_millis(1000));

        send::after_write(&files, &budget);

        let took = start.elapsed();
        assert!(took < Duration::from_millis(1500), "{took:?}");
    }
}

mod given_another_process_holding_the_database {
    use super::*;

    #[test]
    fn when_it_is_held_while_the_request_waits_then_the_write_returns_within_1_5_seconds() {
        let dir = tempfile::tempdir().unwrap();
        let url = never_answers_while_the_database_is_held(dir.path().to_owned());
        let files = connected_in(dir.path(), &url);
        let start = Instant::now();

        send::after_write(&files, &Budget::per_command());

        let took = start.elapsed();
        assert!(took < Duration::from_millis(1500), "{took:?}");
    }

    #[test]
    fn when_it_is_held_before_the_write_sends_then_the_write_returns_within_1_5_seconds() {
        let (url, _) = never_answers();
        let (dir, files) = connected_to(&url);
        let holder = hold_the_database(dir.path(), Duration::from_secs(3));
        let start = Instant::now();

        send::after_write(&files, &Budget::per_command());

        let took = start.elapsed();
        holder.join().unwrap();
        assert!(took < Duration::from_millis(1500), "{took:?}");
    }

    #[test]
    fn when_it_is_held_before_the_write_sends_then_its_reason_says_the_next_write_sends_them() {
        let (url, _) = never_answers();
        let (dir, files) = connected_to(&url);
        let holder = hold_the_database(dir.path(), Duration::from_secs(3));

        let report = send::after_write(&files, &Budget::per_command());

        holder.join().unwrap();
        let reason = report.reason.unwrap_or_default();
        assert!(
            reason.ends_with("the next write sends them, or run `orcnotes sync now`"),
            "{reason}"
        );
    }

    #[test]
    fn when_it_is_held_while_the_request_waits_then_the_operation_stays_queued() {
        let dir = tempfile::tempdir().unwrap();
        let url = never_answers_while_the_database_is_held(dir.path().to_owned());
        let files = connected_in(dir.path(), &url);

        let report = send::after_write(&files, &Budget::per_command());

        assert_eq!(report.state, State::Queued, "{report:?}");
    }
}

mod given_a_service_that_accepts_the_send_while_the_database_is_held {
    use super::*;

    fn accepts(body: &str) -> (String, String) {
        ("200 OK".to_owned(), accepted(body))
    }

    fn sent() -> (tempfile::TempDir, Files, Duration, send::Report) {
        let dir = tempfile::tempdir().unwrap();
        let url = answers_while_the_database_is_held(
            dir.path().to_owned(),
            Duration::from_secs(3),
            accepts,
        );
        let files = connected_in(dir.path(), &url);
        let start = Instant::now();
        let report = send::after_write(&files, &Budget::per_command());
        (dir, files, start.elapsed(), report)
    }

    #[test]
    fn when_a_write_sends_then_it_returns_within_1_5_seconds() {
        let (_dir, _files, took, _report) = sent();

        assert!(took < Duration::from_millis(1500), "{took:?}");
    }

    #[test]
    fn when_a_write_sends_then_its_operation_stays_queued() {
        let (_dir, _files, _took, report) = sent();

        assert_eq!(
            (report.state, report.waiting),
            (State::Queued, 1),
            "{report:?}"
        );
    }

    #[test]
    fn when_the_next_send_finds_the_database_free_then_the_operation_has_the_seq_the_service_gave_it()
     {
        let (dir, files, _took, _report) = sent();
        until_free(dir.path());

        send::send(&files, orcnotes_sync_client::INTERACTIVE, true);

        assert_eq!(outbox(dir.path()), (vec![("op-1".to_owned(), Some(1))], 0));
    }
}

mod given_a_service_that_accepts_the_send_while_the_database_is_held_past_what_a_write_waits {
    use super::*;

    fn accepts(body: &str) -> (String, String) {
        ("200 OK".to_owned(), accepted(body))
    }

    /// `sync now`, and the app's worker, send within fixed time limits, not
    /// a command's network budget (review round 3 of PR #208, L2).
    mod when_sync_now_sends {
        use super::*;

        #[test]
        fn then_its_reason_says_the_database_was_held_past_what_a_write_waits() {
            let dir = tempfile::tempdir().unwrap();
            let held = orcnotes_core::store::BUSY_TIMEOUT + Duration::from_secs(1);
            let url = answers_while_the_database_is_held(dir.path().to_owned(), held, accepts);
            let files = connected_in(dir.path(), &url);

            let report = send::send(&files, orcnotes_sync_client::INTERACTIVE, true);

            assert_eq!(
                report.reason.as_deref(),
                Some(
                    "another process held this machine's database past the 5 seconds a write waits for it; the next write sends them, or run `orcnotes sync now`"
                ),
                "{report:?}"
            );
        }
    }
}

mod given_a_service_that_asks_for_a_resend_while_the_database_is_held {
    use super::*;

    fn gap(_body: &str) -> (String, String) {
        (
            "409 Conflict".to_owned(),
            serde_json::json!({
                "error": {
                    "code": "SEQ_GAP",
                    "message": "The service expects machine_seq 1.",
                    "details": { "expected": 1 }
                }
            })
            .to_string(),
        )
    }

    /// The pc's first operation sent and its second queued, sending to a
    /// service that lost the first.
    fn sent() -> (tempfile::TempDir, Files, Duration, send::Report) {
        let dir = tempfile::tempdir().unwrap();
        let url =
            answers_while_the_database_is_held(dir.path().to_owned(), Duration::from_secs(3), gap);
        let files = connected_in(dir.path(), &url);
        let mut store = orcnotes_core::Store::open(dir.path()).unwrap();
        store
            .write(|tx| {
                tx.execute_batch(
                    "UPDATE sync_outbox SET sent_at = '2026-12-12T00:00:01.000Z', seq = 1 WHERE op = 'op-1';
                     INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
                     SELECT 'op-2', machine, 2, NULL, kind, '{\"op\":\"op-2\"}', recorded_at
                       FROM sync_outbox WHERE op = 'op-1';",
                )?;
                Ok(())
            })
            .unwrap();
        drop(store);
        let start = Instant::now();
        let report = send::after_write(&files, &Budget::per_command());
        (dir, files, start.elapsed(), report)
    }

    #[test]
    fn when_a_write_sends_then_it_returns_within_1_5_seconds() {
        let (_dir, _files, took, _report) = sent();

        assert!(took < Duration::from_millis(1500), "{took:?}");
    }

    #[test]
    fn when_the_next_send_finds_the_database_free_then_each_operation_has_the_seq_the_service_gave_it()
     {
        let (dir, files, _took, _report) = sent();
        until_free(dir.path());

        send::send(&files, orcnotes_sync_client::INTERACTIVE, true);

        assert_eq!(
            outbox(dir.path()),
            (
                vec![("op-1".to_owned(), Some(1)), ("op-2".to_owned(), Some(2))],
                0
            )
        );
    }
}

mod given_a_proxy_that_answers_502_slowly_then_hangs {
    use super::*;

    #[test]
    fn when_a_write_sends_then_its_retry_gets_only_what_is_left_of_the_budget() {
        let url = answers_once_then_hangs("502 Bad Gateway", Duration::from_millis(1200));
        let (_dir, files) = connected_to(&url);
        let start = Instant::now();

        send::after_write(&files, &Budget::per_command());

        let took = start.elapsed();
        assert!(took < Duration::from_millis(1500), "{took:?}");
    }
}

mod given_a_budget_already_spent {
    use super::*;

    fn spent() -> Budget {
        let budget = Budget::new(Duration::from_millis(50));
        budget.start();
        std::thread::sleep(Duration::from_millis(60));
        budget
    }

    #[test]
    fn when_a_write_sends_then_it_does_not_connect() {
        let (url, taken) = never_answers();
        let (_dir, files) = connected_to(&url);

        send::after_write(&files, &spent());

        assert_eq!(taken.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn when_a_write_sends_then_it_says_the_commands_network_time_ran_out() {
        let (url, _) = never_answers();
        let (_dir, files) = connected_to(&url);

        let report = send::after_write(&files, &spent());

        let reason = report.reason.unwrap_or_default();
        assert!(reason.contains("ran out"), "{reason}");
    }
}

mod given_a_budget {
    use super::*;

    #[test]
    fn when_it_has_not_started_then_a_request_gets_at_most_the_budget_less_its_reserve() {
        let budget = Budget::per_command();

        let timeouts = budget.timeouts().unwrap();

        assert!(
            timeouts.whole <= Budget::PER_COMMAND - Budget::RESERVE,
            "{timeouts:?}"
        );
    }

    #[test]
    fn when_a_request_is_timed_then_connecting_gets_at_most_a_second() {
        let budget = Budget::per_command();

        let timeouts = budget.timeouts().unwrap();

        assert!(timeouts.connect <= Duration::from_secs(1), "{timeouts:?}");
    }

    #[test]
    fn when_part_is_spent_then_a_request_gets_only_what_is_left() {
        let budget = Budget::per_command();
        budget.start();
        std::thread::sleep(Duration::from_millis(500));

        let timeouts = budget.timeouts().unwrap();

        assert!(
            timeouts.whole <= Budget::PER_COMMAND - Budget::RESERVE - Duration::from_millis(500),
            "{timeouts:?}"
        );
    }
}
