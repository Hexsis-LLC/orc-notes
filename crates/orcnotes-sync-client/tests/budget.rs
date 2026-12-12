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
                let dir = dir.clone();
                std::thread::spawn(move || hold_the_database(&dir, Duration::from_secs(3)));
            }
            held.push(stream);
        }
    });
    address
}

/// Holds the database in `dir` in a write for `how_long`, as another
/// process writing does.
fn hold_the_database(dir: &std::path::Path, how_long: Duration) {
    let mut store = orcnotes_core::Store::open(dir).unwrap();
    store
        .write(|_| {
            std::thread::sleep(how_long);
            Ok(())
        })
        .unwrap();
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
                removed_at: None,
                machines_seq: None,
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
                 VALUES ('op-1', ?1, 1, NULL, 'machine.add', '{}', '2026-12-12T00:00:00.000Z')",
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
        let path = dir.path().to_owned();
        let holder = std::thread::spawn(move || hold_the_database(&path, Duration::from_secs(3)));
        std::thread::sleep(Duration::from_millis(100));
        let start = Instant::now();

        send::after_write(&files, &Budget::per_command());

        let took = start.elapsed();
        holder.join().unwrap();
        assert!(took < Duration::from_millis(1500), "{took:?}");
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
