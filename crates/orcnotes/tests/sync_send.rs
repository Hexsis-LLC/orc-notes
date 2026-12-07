//! A connected machine's CLI sends what it queued after each write (sync-
//! service FR-017, AC-016), against the service started in process, or a
//! listener that never answers.

mod support;

use serde_json::Value;
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use support::Env;
use support::sync_service::SyncService;

/// A machine that connected, sharing its workspace: the service, the
/// environment, and the machine's ID.
fn connected() -> (SyncService, Env, String) {
    let service = SyncService::start();
    let (uid, token) = service.add_machine("mac");
    let env = Env::new();
    env.ok(&["init"]);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    (service, env, uid)
}

/// A write that needs no session.
const WRITE: [&str; 5] = ["machine", "add", "box", "--reason", "A build box."];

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

/// Points the machine's connection at `url`, as if its service moved there.
fn point_at(env: &Env, url: &str) {
    let path = env.data.join("sync.json");
    let mut settings: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    settings["connection"]["service"]["url"] = Value::String(url.to_owned());
    std::fs::write(&path, settings.to_string()).unwrap();
}

mod given_a_connected_machine {
    use super::*;

    #[test]
    fn when_it_writes_then_its_json_says_sent() {
        let (_service, env, _) = connected();

        let written = env.json(&WRITE);

        assert_eq!(written["sync"]["state"], "sent", "{written}");
    }

    #[test]
    fn when_it_writes_then_its_last_text_line_says_sent() {
        let (_service, env, _) = connected();

        let run = env.ok(&WRITE);

        assert_eq!(run.stdout.trim_end().lines().last(), Some("Sync: sent."));
    }

    #[test]
    fn when_it_writes_then_the_service_holds_its_share_and_its_write() {
        let (service, env, _) = connected();

        env.ok(&WRITE);

        // The share is its snapshot and the location that follows it
        // (workspace-locations FR-003).
        assert_eq!(service.last_seq(), 3);
    }

    #[test]
    fn when_it_writes_then_its_json_gives_the_last_seq_the_service_gave() {
        let (_service, env, _) = connected();

        let written = env.json(&WRITE);

        assert_eq!(written["sync"]["seq"], 3, "{written}");
    }

    #[test]
    fn when_it_reads_then_its_json_has_no_sync() {
        let (_service, env, _) = connected();

        let read = env.json(&["workspace", "list"]);

        assert_eq!(read["sync"], Value::Null, "{read}");
    }
}

mod given_a_connected_machine_whose_service_doesnt_answer {
    use super::*;

    /// The environment, and how many connections the listener took.
    fn setup() -> (SyncService, Env, Arc<AtomicUsize>) {
        let (service, env, _) = connected();
        let (url, taken) = never_answers();
        point_at(&env, &url);
        (service, env, taken)
    }

    #[test]
    fn when_it_writes_then_the_write_commits() {
        let (_service, env, _) = setup();

        env.ok(&WRITE);

        let mut store = orcnotes_core::Store::open(&env.data).unwrap();
        let added: i64 = store
            .read(|tx| {
                Ok(tx.query_row(
                    "SELECT COUNT(*) FROM machines WHERE name = 'box'",
                    [],
                    |row| row.get(0),
                )?)
            })
            .unwrap();
        assert_eq!(added, 1);
    }

    #[test]
    fn when_it_writes_then_its_json_says_queued() {
        let (_service, env, _) = setup();

        let written = env.json(&WRITE);

        assert_eq!(written["sync"]["state"], "queued", "{written}");
    }

    #[test]
    fn when_it_writes_then_its_last_text_line_says_queued() {
        let (_service, env, _) = setup();

        let run = env.ok(&WRITE);

        let last = run
            .stdout
            .trim_end()
            .lines()
            .last()
            .unwrap_or_default()
            .to_owned();
        assert!(last.starts_with("Sync: queued, "), "{last}");
    }

    #[test]
    fn when_it_writes_then_it_takes_at_most_1_5_seconds_longer_than_unconnected() {
        let (_service, env, _) = setup();
        let unconnected = Env::new();
        unconnected.ok(&["init"]);
        // The fastest of three writes each way, so one write a busy runner
        // slows isn't taken for the network's wait. Each connected write
        // waits on the service again: the 30 seconds a failed send skips
        // the network for are cleared before it.
        let timed = |env: &Env, n: usize| {
            let name = format!("box-{n}");
            let start = Instant::now();
            env.ok(&["machine", "add", &name, "--reason", "A build box."]);
            start.elapsed()
        };
        let baseline = (1..=3).map(|n| timed(&unconnected, n)).min().unwrap();

        let connected = (1..=3)
            .map(|n| {
                env.sql(&format!(
                    "DELETE FROM sync_state WHERE key = '{}'",
                    orcnotes_core::sync::outbox::SEND_FAILED_KEY
                ));
                timed(&env, n)
            })
            .min()
            .unwrap();
        let added = connected.saturating_sub(baseline);

        // 1.5 seconds on the network, and a little for the CLI's own work
        // on a busy machine.
        assert!(added < Duration::from_millis(2000), "{added:?}");
    }

    #[test]
    fn when_it_writes_twice_then_the_second_skips_the_network() {
        let (_service, env, taken) = setup();
        env.ok(&WRITE);

        env.ok(&["machine", "add", "rig", "--reason", "Another box."]);

        assert_eq!(taken.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn when_it_writes_twice_then_the_second_says_it_skipped_the_network() {
        let (_service, env, _) = setup();
        env.ok(&WRITE);

        let written = env.json(&["machine", "add", "rig", "--reason", "Another box."]);

        let reason = written["sync"]["reason"].as_str().unwrap_or_default();
        assert!(reason.contains("skipped the network"), "{written}");
    }

    #[test]
    fn when_it_writes_after_the_skip_then_it_tries_the_network_again() {
        let (_service, env, taken) = setup();
        env.ok(&WRITE);
        env.sql(
            "UPDATE sync_state SET value = '2026-01-01T00:00:00.000Z' WHERE key = 'send_failed_at'",
        );

        env.ok(&["machine", "add", "rig", "--reason", "Another box."]);

        assert_eq!(taken.load(Ordering::SeqCst), 2);
    }
}

mod given_a_connected_machine_the_admin_removed {
    use super::*;

    fn setup() -> (SyncService, Env) {
        let (service, env, uid) = connected();
        service.remove(&uid);
        (service, env)
    }

    #[test]
    fn when_it_writes_then_its_json_says_queued_because_it_was_removed() {
        let (_service, env) = setup();

        let written = env.json(&WRITE);

        let reason = written["sync"]["reason"].as_str().unwrap_or_default();
        assert!(reason.contains("removed"), "{written}");
    }

    #[test]
    fn when_it_writes_again_then_the_write_is_refused_as_removed() {
        let (_service, env) = setup();
        env.ok(&WRITE);

        let refused = env.json(&["machine", "add", "rig", "--reason", "Another box."]);

        assert_eq!(refused["error"]["code"], "SYNC_MACHINE_REMOVED");
    }
}

mod given_a_machine_that_isnt_connected {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env
    }

    #[test]
    fn when_it_writes_then_its_json_says_sync_is_off() {
        let env = setup();

        let written = env.json(&WRITE);

        assert_eq!(written["sync"]["state"], "off", "{written}");
    }

    #[test]
    fn when_it_writes_then_its_text_has_no_sync_line() {
        let env = setup();

        let run = env.ok(&WRITE);

        assert!(!run.stdout.contains("Sync:"), "{}", run.stdout);
    }
}
