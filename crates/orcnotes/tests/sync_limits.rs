//! Sending within the service's limits, and recovering when the service
//! refuses or loses what it had (review B of PR #101): an operation over
//! 256 KiB, such as the snapshot 0.4.0 queued on connecting, goes in parts;
//! a send stays under 2 MiB; a refusal that waiting can't fix is told apart
//! from an unreachable service; and a service restored from a backup is
//! caught up again.

mod support;

use serde_json::Value;
use std::net::TcpListener;
use support::Env;
use support::sync_service::SyncService;

fn connect(service: &SyncService, env: &Env, name: &str) -> String {
    let (uid, token) = service.add_machine(name);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    uid
}

fn never_answers() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming().flatten() {
            held.push(stream);
        }
    });
    address
}

fn point_at(env: &Env, url: &str) {
    let path = env.data.join("sync.json");
    let mut settings: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    settings["connection"]["service"]["url"] = Value::String(url.to_owned());
    std::fs::write(&path, settings.to_string()).unwrap();
}

fn machine_id(env: &Env) -> String {
    let settings: Value =
        serde_json::from_str(&std::fs::read_to_string(env.data.join("sync.json")).unwrap())
            .unwrap();
    settings["connection"]["machine"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The lengths of the log lines the copy of `machine` on `env` holds.
fn copied_log_lengths(env: &Env, machine: &str) -> Vec<i64> {
    let dir = orcnotes::copies::copy_dir(&env.data, machine);
    let mut store = orcnotes_core::Store::open(&dir).unwrap();
    store
        .read(|tx| {
            let mut stmt = tx.prepare("SELECT length(text) FROM log_lines ORDER BY id")?;
            let lengths = stmt
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(lengths)
        })
        .unwrap()
}

/// The sizes in bytes of the log lines the copy of `machine` on `env` holds.
fn copied_log_bytes(env: &Env, machine: &str) -> Vec<i64> {
    let dir = orcnotes::copies::copy_dir(&env.data, machine);
    let mut store = orcnotes_core::Store::open(&dir).unwrap();
    store
        .read(|tx| {
            let mut stmt =
                tx.prepare("SELECT length(CAST(text AS BLOB)) FROM log_lines ORDER BY id")?;
            let sizes = stmt
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(sizes)
        })
        .unwrap()
}

/// A machine whose workspace holds a log line of `pieces` times "—界😀",
/// 10 bytes and 3 characters each, when it connects: the service, the
/// machine, and the result of its next write. The service measures bytes
/// (review round 2 of PR #101).
fn with_non_ascii_snapshot_of(pieces: usize) -> (SyncService, Env, Value) {
    let service = SyncService::start();
    let env = Env::with_session();
    env.write(&["log", "add", "A big line."]);
    env.sql(&format!(
        "UPDATE log_lines SET text = replace(hex(zeroblob({pieces})), '00', '—界😀')"
    ));
    connect(&service, &env, "mac");
    let written = env.json(&["machine", "add", "box", "--reason", "A build box."]);
    (service, env, written)
}

/// 400 KiB in bytes, about 137,000 characters.
const NON_ASCII_400_KIB: usize = 400 * 1024 / 10;
/// About 3 MiB in bytes, about 944,000 characters.
const NON_ASCII_3_MIB: usize = 3 * 1024 * 1024 / 10 + 1;

mod given_a_queued_non_ascii_snapshot_of_400_kib_in_bytes {
    use super::*;

    #[test]
    fn when_the_machine_syncs_now_after_its_write_then_nothing_waits() {
        let (_service, env, _) = with_non_ascii_snapshot_of(NON_ASCII_400_KIB);
        let synced = env.json(&["sync", "now"]);
        assert_eq!(synced["data"]["waiting"], 0, "{synced}");
    }

    #[test]
    fn when_another_machine_catches_up_then_its_copy_holds_the_whole_line() {
        let (service, env, _) = with_non_ascii_snapshot_of(NON_ASCII_400_KIB);
        env.ok(&["sync", "now"]);
        let other = caught_up(&service);
        let sizes = copied_log_bytes(&other, &machine_id(&env));
        assert!(
            sizes.contains(&(NON_ASCII_400_KIB as i64 * 10)),
            "{sizes:?}"
        );
    }
}

mod given_a_queued_non_ascii_snapshot_of_3_mib_in_bytes {
    use super::*;

    #[test]
    fn when_the_machine_syncs_now_after_its_write_then_nothing_waits() {
        let (_service, env, _) = with_non_ascii_snapshot_of(NON_ASCII_3_MIB);
        let synced = env.json(&["sync", "now"]);
        assert_eq!(synced["data"]["waiting"], 0, "{synced}");
    }

    #[test]
    fn when_another_machine_catches_up_then_its_copy_holds_the_whole_line() {
        let (service, env, _) = with_non_ascii_snapshot_of(NON_ASCII_3_MIB);
        env.ok(&["sync", "now"]);
        let other = caught_up(&service);
        let sizes = copied_log_bytes(&other, &machine_id(&env));
        assert!(sizes.contains(&(NON_ASCII_3_MIB as i64 * 10)), "{sizes:?}");
    }
}

/// A machine whose workspace holds a log line of `bytes` characters when it
/// connects, as the owner's did, so its queued snapshot is that big: the
/// service, the machine, and the result of its next write.
fn with_snapshot_of(bytes: usize) -> (SyncService, Env, Value) {
    let service = SyncService::start();
    let env = Env::with_session();
    env.write(&["log", "add", "A big line."]);
    env.sql(&format!(
        "UPDATE log_lines SET text = substr(hex(zeroblob({})), 1, {bytes})",
        bytes / 2 + 1
    ));
    connect(&service, &env, "mac");
    let written = env.json(&["machine", "add", "box", "--reason", "A build box."]);
    (service, env, written)
}

/// A second machine that caught up from `service`.
fn caught_up(service: &SyncService) -> Env {
    let other = Env::new();
    other.ok(&["init"]);
    connect(service, &other, "box");
    other.ok(&["sync", "now"]);
    other
}

mod given_a_queued_snapshot_over_256_kib {
    use super::*;

    /// A write sends at most about 256 KiB, so it stays quick (review round
    /// 2 of PR #101): the snapshot's parts that don't fit wait.
    #[test]
    fn when_the_machine_writes_then_some_of_it_waits() {
        let (_service, _env, written) = with_snapshot_of(400 * 1024);
        assert_eq!(written["sync"]["state"], "queued", "{written}");
    }

    #[test]
    fn when_the_machine_syncs_now_after_its_write_then_nothing_waits() {
        let (_service, env, _) = with_snapshot_of(400 * 1024);
        let synced = env.json(&["sync", "now"]);
        assert_eq!(synced["data"]["waiting"], 0, "{synced}");
    }

    #[test]
    fn when_another_machine_catches_up_then_its_copy_holds_the_whole_line() {
        let (service, env, _) = with_snapshot_of(400 * 1024);
        env.ok(&["sync", "now"]);
        let other = caught_up(&service);
        assert!(
            copied_log_lengths(&other, &machine_id(&env)).contains(&(400 * 1024)),
            "{:?}",
            copied_log_lengths(&other, &machine_id(&env))
        );
    }
}

mod given_a_queued_snapshot_over_2_mib {
    use super::*;

    /// One write sends at most about 256 KiB; Sync now sends the rest.
    #[test]
    fn when_the_machine_syncs_now_after_its_write_then_nothing_waits() {
        let (_service, env, _) = with_snapshot_of(3 * 1024 * 1024);
        let synced = env.json(&["sync", "now"]);
        assert_eq!(synced["data"]["waiting"], 0, "{synced}");
    }

    #[test]
    fn when_another_machine_catches_up_then_its_copy_holds_the_whole_line() {
        let (service, env, _) = with_snapshot_of(3 * 1024 * 1024);
        env.ok(&["sync", "now"]);
        let other = caught_up(&service);
        assert!(
            copied_log_lengths(&other, &machine_id(&env)).contains(&(3 * 1024 * 1024)),
            "{:?}",
            copied_log_lengths(&other, &machine_id(&env))
        );
    }
}

/// H2: twelve queued entries with bodies of 200 KiB each, 2.4 MiB together.
#[test]
fn given_queued_operations_over_2_mib_together_when_the_machine_syncs_now_then_all_are_sent() {
    let service = SyncService::start();
    let env = Env::with_session();
    connect(&service, &env, "mac");
    env.write(&["log", "add", "First."]);
    point_at(&env, &never_answers());
    // In a file: Linux takes no single argument over 128 KiB.
    let body = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(body.path(), "x".repeat(200 * 1024)).unwrap();
    let body = body.path().to_str().unwrap().to_owned();
    for n in 0..12 {
        env.write(&[
            "entry",
            "add",
            &format!("Entry {n}"),
            "--workflow",
            "work",
            "--status",
            "todo",
            "--body-file",
            &body,
        ]);
    }
    point_at(&env, &service.url());

    let synced = env.json(&["sync", "now"]);

    assert_eq!(
        (&synced["data"]["sent"], &synced["data"]["waiting"]),
        (&Value::from(12), &Value::from(0)),
        "{synced}"
    );
}

/// A refusal waiting can't fix: an operation at a schema the service
/// doesn't read.
mod given_a_queued_operation_the_service_refuses {
    use super::*;

    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let env = Env::new();
        env.ok(&["init"]);
        connect(&service, &env, "mac");
        env.ok(&["machine", "add", "first", "--reason", "The first box."]);
        point_at(&env, &never_answers());
        env.ok(&["machine", "add", "box", "--reason", "A build box."]);
        env.sql(
            "UPDATE sync_outbox SET envelope = json_set(envelope, '$.schema', 999)
              WHERE sent_at IS NULL",
        );
        env.sql("DELETE FROM sync_state WHERE key = 'send_failed_at'");
        point_at(&env, &service.url());
        (service, env)
    }

    #[test]
    fn when_it_writes_then_the_reason_says_the_service_refused() {
        let (_service, env) = setup();
        let written = env.json(&["machine", "add", "rig", "--reason", "Another box."]);
        let reason = written["sync"]["reason"].as_str().unwrap_or_default();
        assert!(reason.contains("refused"), "{written}");
    }

    #[test]
    fn when_it_writes_then_it_doesnt_skip_the_network_after() {
        let (_service, env) = setup();
        env.ok(&["machine", "add", "rig", "--reason", "Another box."]);
        let again = env.json(&["machine", "add", "kit", "--reason", "A third box."]);
        let reason = again["sync"]["reason"].as_str().unwrap_or_default();
        assert!(!reason.contains("skipped the network"), "{again}");
    }

    #[test]
    fn when_it_syncs_now_then_it_is_refused_naming_the_operation() {
        let (_service, env) = setup();
        let refused = env.json(&["sync", "now"]);
        assert_eq!(
            refused["error"]["code"], "SYNC_OPERATION_REFUSED",
            "{refused}"
        );
    }
}

/// Review round 3 of PR #101: a refusal neither side's upgrade fixes, the
/// service holding another operation at this machine's `machine_seq`, says
/// where to report it.
#[test]
fn given_a_queued_operation_the_service_holds_another_at_its_machine_seq_when_the_machine_syncs_now_then_the_refusal_names_where_to_report_it()
 {
    let service = SyncService::start();
    let env = Env::new();
    env.ok(&["init"]);
    connect(&service, &env, "mac");
    env.ok(&["machine", "add", "first", "--reason", "The first box."]);
    env.sql(
        "UPDATE sync_outbox
            SET sent_at = NULL, seq = NULL,
                envelope = json_set(envelope, '$.op', '0193a1b2-0000-7000-8000-00000000abcd')
          WHERE id = (SELECT MAX(id) FROM sync_outbox)",
    );

    let refused = env.json(&["sync", "now"]);

    let message = refused["error"]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("https://github.com/Hexsis-LLC/orc-notes/issues"),
        "{refused}"
    );
}

/// Review B L4: more than 100 queued goes in two sends.
#[test]
fn given_101_operations_queued_when_the_machine_writes_then_one_send_leaves_the_rest_waiting() {
    let service = SyncService::start();
    let env = Env::new();
    env.ok(&["init"]);
    connect(&service, &env, "mac");
    env.ok(&["machine", "add", "first", "--reason", "The first box."]);
    point_at(&env, &never_answers());
    for n in 0..101 {
        env.ok(&["machine", "add", &format!("m{n}"), "--reason", "A box."]);
    }
    point_at(&env, &service.url());
    env.sql("DELETE FROM sync_state WHERE key = 'send_failed_at'");

    let written = env.json(&["machine", "add", "last", "--reason", "The last box."]);
    let next = env.json(&["machine", "add", "after", "--reason", "One more."]);

    assert_eq!(
        (&written["sync"]["waiting"], &next["sync"]["state"]),
        (&Value::from(2), &Value::from("sent")),
        "{written} {next}"
    );
}

/// Review B L4: the service stored a send but the machine crashed before it
/// marked it sent, so it sends it again.
#[test]
fn given_operations_the_service_holds_but_the_machine_didnt_mark_sent_when_it_writes_then_they_are_sent_once()
 {
    let service = SyncService::start();
    let env = Env::new();
    env.ok(&["init"]);
    connect(&service, &env, "mac");
    env.ok(&["machine", "add", "first", "--reason", "The first box."]);
    let held = service.last_seq();
    env.sql("UPDATE sync_outbox SET sent_at = NULL, seq = NULL");

    let written = env.json(&["machine", "add", "box", "--reason", "A build box."]);

    assert_eq!(
        (&written["sync"]["state"], service.last_seq()),
        (&Value::from("sent"), held + 1),
        "{written}"
    );
}

/// Review B M2: the service was restored from a backup older than what the
/// machines sent.
mod given_a_service_restored_from_an_earlier_backup {
    use super::*;

    /// Mac sent its share, its snapshot and the location that follows it
    /// (workspace-locations FR-003), and two writes; the service lost all
    /// but the share. The service, and mac.
    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let env = Env::new();
        env.ok(&["init"]);
        connect(&service, &env, "mac");
        env.ok(&["machine", "add", "first", "--reason", "The first box."]);
        env.ok(&["machine", "add", "second", "--reason", "The second box."]);
        service.lose_operations_after(2);
        (service, env)
    }

    #[test]
    fn when_the_machine_writes_then_it_sends_what_the_service_lost_and_the_write() {
        let (service, env) = setup();

        let written = env.json(&["machine", "add", "third", "--reason", "The third box."]);

        assert_eq!(
            (&written["sync"]["state"], service.last_seq()),
            (&Value::from("sent"), 5),
            "{written}"
        );
    }

    #[test]
    fn when_another_machine_that_had_caught_up_catches_up_again_then_its_copy_holds_the_resent_work()
     {
        let (service, mac) = setup();
        // Omarchy caught up before the restore would have, and its cursor
        // is past what the service now holds.
        let omarchy = Env::new();
        omarchy.ok(&["init"]);
        connect(&service, &omarchy, "omarchy");
        omarchy.sql(
            "INSERT INTO sync_state (key, value) VALUES ('cursor', '9')
                     ON CONFLICT(key) DO UPDATE SET value = '9'",
        );
        mac.ok(&["machine", "add", "third", "--reason", "The third box."]);

        omarchy.ok(&["sync", "now"]);

        let dir = orcnotes::copies::copy_dir(&omarchy.data, &machine_id(&mac));
        let mut store = orcnotes_core::Store::open(&dir).unwrap();
        let names: Vec<String> = store
            .read(|tx| {
                let mut stmt = tx.prepare("SELECT name FROM machines ORDER BY name")?;
                let names = stmt
                    .query_map([], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                Ok(names)
            })
            .unwrap();
        assert!(names.contains(&"third".to_owned()), "{names:?}");
    }

    /// The reviewer's case: nothing queued, so no send meets a `SEQ_GAP`.
    #[test]
    fn when_the_machine_syncs_now_with_nothing_queued_then_the_service_holds_all_it_sent() {
        let (service, env) = setup();

        env.ok(&["sync", "now"]);

        assert_eq!(service.last_seq(), 4);
    }

    /// Review round 3 of PR #101: what it sent again counts once.
    #[test]
    fn when_the_machine_syncs_now_with_nothing_queued_then_it_says_it_sent_2() {
        let (_service, env) = setup();

        let synced = env.json(&["sync", "now"]);

        assert_eq!(synced["data"]["sent"], 2, "{synced}");
    }

    #[test]
    fn when_the_machine_syncs_now_with_nothing_queued_then_it_says_how_many_it_sent_again() {
        let (_service, env) = setup();

        let synced = env.json(&["sync", "now"]);

        assert_eq!(synced["data"]["resent"], 2, "{synced}");
    }
}
