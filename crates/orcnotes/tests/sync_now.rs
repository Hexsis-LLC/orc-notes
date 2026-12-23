//! `orcnotes sync now` (sync-service FR-024, AC-021): it sends everything
//! queued and fetches and applies the other machines' operations at once,
//! skipping the 30 seconds a failed send waits, and says how many of each,
//! or why it couldn't.

mod support;

use serde_json::Value;
use std::net::TcpListener;
use support::Env;
use support::sync_service::SyncService;

/// A machine added and connected, sharing its workspace: its ID.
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

/// A loopback address that takes connections and never answers.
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

/// Points the machine's connection at `url`.
fn point_at(env: &Env, url: &str) {
    let path = env.data.join("sync.json");
    let mut settings: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    settings["connection"]["service"]["url"] = Value::String(url.to_owned());
    std::fs::write(&path, settings.to_string()).unwrap();
}

/// The commands a refusal's advice gives in backticks.
fn advised(message: &str) -> Vec<String> {
    message
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// Mac wrote a log line its send couldn't deliver, so it waits, within 30
/// seconds of the failed send; omarchy sent a workspace and a log line.
mod given_a_machine_with_a_queued_write_and_another_machines_work_on_the_service {
    use super::*;

    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let omarchy = Env::with_session();
        connect(&service, &omarchy, "omarchy");
        omarchy.write(&["log", "add", "From omarchy."]);
        let mac = Env::new();
        mac.ok(&["init"]);
        connect(&service, &mac, "mac");
        // Sends the connect's share, so only the next write waits.
        mac.ok(&["machine", "add", "first", "--reason", "The first box."]);
        point_at(&mac, &never_answers());
        mac.ok(&["machine", "add", "box", "--reason", "A build box."]);
        point_at(&mac, &service.url());
        (service, mac)
    }

    #[test]
    fn when_it_syncs_now_then_it_sends_the_queued_write_despite_the_failed_send() {
        let (_service, mac) = setup();

        let synced = mac.json(&["sync", "now"]);

        assert_eq!(synced["data"]["sent"], 1, "{synced}");
    }

    #[test]
    fn when_it_syncs_now_then_it_receives_the_other_machines_operations() {
        let (_service, mac) = setup();

        let synced = mac.json(&["sync", "now"]);

        // Omarchy's share, its snapshot and the location that follows it
        // (workspace-locations FR-003), and its log line; mac's own echoes
        // don't count.
        assert_eq!(synced["data"]["received"], 3, "{synced}");
    }

    #[test]
    fn when_it_syncs_now_then_its_text_says_how_many_it_sent_and_received() {
        let (_service, mac) = setup();

        let run = mac.ok(&["sync", "now"]);

        assert!(
            run.stdout.starts_with("Sent 1 and received "),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_it_syncs_now_then_its_copy_of_the_other_machine_holds_its_log_line() {
        let (_service, mac) = setup();

        mac.ok(&["sync", "now"]);

        let copies = orcnotes::copies::copies_dir(&mac.data);
        let held: Vec<String> = std::fs::read_dir(&copies)
            .unwrap()
            .flatten()
            .flat_map(|copy| {
                let mut store = orcnotes_core::Store::open(&copy.path()).unwrap();
                store
                    .read(|tx| {
                        let mut stmt = tx.prepare("SELECT text FROM log_lines")?;
                        let texts = stmt
                            .query_map([], |row| row.get(0))?
                            .collect::<rusqlite::Result<Vec<String>>>()?;
                        Ok(texts)
                    })
                    .unwrap()
            })
            .collect();
        assert!(held.contains(&"From omarchy.".to_owned()), "{held:?}");
    }

    #[test]
    fn when_it_writes_after_syncing_now_then_the_write_sends_at_once() {
        let (_service, mac) = setup();
        mac.ok(&["sync", "now"]);

        let written = mac.json(&["machine", "add", "rig", "--reason", "Another box."]);

        assert_eq!(written["sync"]["state"], "sent", "{written}");
    }
}

mod given_a_machine_that_isnt_connected {
    use super::*;

    #[test]
    fn when_it_syncs_now_then_it_is_refused_as_not_connected() {
        let env = Env::new();
        env.ok(&["init"]);

        let refused = env.json(&["sync", "now"]);

        assert_eq!(refused["error"]["code"], "SYNC_NOT_CONNECTED");
    }

    #[test]
    fn when_it_follows_the_advice_then_sync_now_works() {
        let service = SyncService::start();
        let env = Env::new();
        env.ok(&["init"]);
        let refused = env.json(&["sync", "now"]);
        let advice = advised(refused["error"]["message"].as_str().unwrap());
        assert!(advice[0].starts_with("orcnotes sync connect"), "{advice:?}");
        connect(&service, &env, "mac");

        let synced = env.json(&["sync", "now"]);

        assert_eq!(synced["ok"], true, "{synced}");
    }
}

mod given_a_connected_machine_whose_service_doesnt_answer {
    use super::*;

    fn setup() -> (SyncService, Env, Value) {
        let service = SyncService::start();
        let env = Env::new();
        env.ok(&["init"]);
        connect(&service, &env, "mac");
        point_at(&env, &never_answers());
        env.ok(&["machine", "add", "box", "--reason", "A build box."]);
        let refused = env.json(&["sync", "now"]);
        (service, env, refused)
    }

    #[test]
    fn when_it_syncs_now_then_it_is_refused_as_unreachable() {
        let (_service, _env, refused) = setup();
        assert_eq!(refused["error"]["code"], "SYNC_SERVICE_UNREACHABLE");
    }

    #[test]
    fn when_it_syncs_now_then_its_write_stays_queued() {
        let (_service, env, _) = setup();
        let status = env.json(&["sync", "status"]);
        // Its share, the snapshot and its location, and its write.
        assert_eq!(status["data"]["queued"], 3, "{status}");
    }

    #[test]
    fn when_it_follows_the_advice_once_the_service_answers_then_it_sends() {
        let (service, env, refused) = setup();
        let advice = advised(refused["error"]["message"].as_str().unwrap());
        point_at(&env, &service.url());

        let words: Vec<&str> = advice.last().unwrap().split(' ').skip(1).collect();
        let synced = env.json(&words);

        assert_eq!(synced["data"]["sent"], 3, "{synced}");
    }
}

mod given_a_connected_machine_the_admin_removed {
    use super::*;

    #[test]
    fn when_it_syncs_now_then_it_is_refused_as_removed() {
        let service = SyncService::start();
        let env = Env::new();
        env.ok(&["init"]);
        let uid = connect(&service, &env, "mac");
        service.remove(&uid);

        let refused = env.json(&["sync", "now"]);

        assert_eq!(refused["error"]["code"], "SYNC_MACHINE_REMOVED");
    }
}

/// Review A M3: a removed machine with nothing to send is refused when it
/// fetches, with the advice the send would give.
#[test]
fn given_a_removed_machine_with_nothing_queued_when_it_syncs_now_then_it_is_refused_as_removed_with_advice()
 {
    let service = SyncService::start();
    let env = Env::new();
    let uid = connect(&service, &env, "mac");
    service.remove(&uid);

    let refused = env.json(&["sync", "now"]);

    let message = refused["error"]["message"].as_str().unwrap_or_default();
    assert_eq!(
        (
            refused["error"]["code"].as_str(),
            message.contains("`orcnotes sync disconnect")
        ),
        (Some("SYNC_MACHINE_REMOVED"), true),
        "{refused}"
    );
}

/// The log lines the copy of `machine` on `env` holds.
fn copied_log_texts(env: &Env, machine: &str) -> Vec<String> {
    let dir = orcnotes::copies::copy_dir(&env.data, machine);
    let mut store = orcnotes_core::Store::open(&dir).unwrap();
    store
        .read(|tx| {
            let mut stmt = tx.prepare("SELECT text FROM log_lines ORDER BY id")?;
            let texts = stmt
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(texts)
        })
        .unwrap()
}

/// Marks the copy of `machine` on `env` stopped at its first operation by
/// Orc Notes `version`.
fn stop_copy(env: &Env, machine: &str, version: &str) {
    let dir = orcnotes::copies::copy_dir(&env.data, machine);
    let stopped = serde_json::json!({
        "machine": machine,
        "seq": 1,
        "why": "the operation's kind is one this version doesn't know",
        "version": version,
    });
    let conn = rusqlite::Connection::open(dir.join(orcnotes_core::store::DATABASE_FILE)).unwrap();
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES ('copy_stopped', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [stopped.to_string()],
    )
    .unwrap();
}

/// Omarchy wrote a log line; mac caught up, so it holds a copy of omarchy.
/// The service, omarchy, omarchy's ID, and mac.
fn mac_caught_up_with_omarchy() -> (SyncService, Env, String, Env) {
    let service = SyncService::start();
    let omarchy = Env::with_session();
    let omarchy_id = connect(&service, &omarchy, "omarchy");
    omarchy.write(&["log", "add", "From omarchy."]);
    let mac = Env::new();
    mac.ok(&["init"]);
    connect(&service, &mac, "mac");
    mac.ok(&["sync", "now"]);
    (service, omarchy, omarchy_id, mac)
}

/// Review round 2 of PR #101: a copy another version stopped is rebuilt
/// with its own cursor, once.
mod given_a_copy_an_older_version_stopped {
    use super::*;

    fn setup() -> (SyncService, Env, String, Env) {
        let (service, omarchy, omarchy_id, mac) = mac_caught_up_with_omarchy();
        stop_copy(&mac, &omarchy_id, "0.3.0");
        (service, omarchy, omarchy_id, mac)
    }

    #[test]
    fn when_the_machine_syncs_now_then_the_copy_no_longer_stops() {
        let (_service, _omarchy, _, mac) = setup();
        let synced = mac.json(&["sync", "now"]);
        assert_eq!(synced["data"]["stopped"], serde_json::json!([]), "{synced}");
    }

    #[test]
    fn when_the_machine_syncs_now_then_the_copy_holds_the_other_machines_line_once() {
        let (_service, _omarchy, omarchy_id, mac) = setup();
        mac.ok(&["sync", "now"]);
        assert_eq!(copied_log_texts(&mac, &omarchy_id), ["From omarchy."]);
    }

    #[test]
    fn when_the_machine_syncs_now_twice_then_the_second_receives_nothing_and_rebuilds_nothing() {
        let (_service, _omarchy, _, mac) = setup();
        mac.ok(&["sync", "now"]);
        let again = mac.json(&["sync", "now"]);
        assert_eq!(
            (&again["data"]["received"], &again["data"]["rebuilt"]),
            (&Value::from(0), &Value::from(false)),
            "{again}"
        );
    }

    /// The app's worker catches up throughout, while the other machine
    /// writes and this one syncs now.
    #[test]
    fn when_the_machine_syncs_now_with_the_worker_running_then_the_copy_holds_each_line_once() {
        let (_service, omarchy, omarchy_id, mac) = setup();
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let files = orcnotes_core::sync::settings::Files::in_dir(&mac.data);
                while !done.load(std::sync::atomic::Ordering::SeqCst) {
                    let _ = orcnotes::copies::catch_up(&files, orcnotes_sync_client::INTERACTIVE);
                }
            });
            omarchy.write(&["log", "add", "More from omarchy."]);
            mac.ok(&["sync", "now"]);
            done.store(true, std::sync::atomic::Ordering::SeqCst);
        });

        mac.ok(&["sync", "now"]);

        assert_eq!(
            copied_log_texts(&mac, &omarchy_id),
            ["From omarchy.", "More from omarchy."]
        );
    }
}

/// Review round 2 of PR #101: a copy this version stopped stays stopped,
/// and Sync now downloads nothing again for it.
mod given_a_copy_this_version_stopped {
    use super::*;

    fn setup() -> (SyncService, Env, String, Env) {
        let (service, omarchy, omarchy_id, mac) = mac_caught_up_with_omarchy();
        stop_copy(&mac, &omarchy_id, orcnotes_core::VERSION);
        (service, omarchy, omarchy_id, mac)
    }

    /// Issue #114: the text says it plainly; the reason itself stays in
    /// the JSON for agents.
    #[test]
    fn when_the_machine_syncs_now_then_its_text_names_the_machine_in_plain_words() {
        let (_service, _omarchy, _, mac) = setup();
        let text = mac.ok(&["sync", "now"]).stdout;
        assert!(
            text.contains(
                "The copy of omarchy stopped at the service's operation 1: this version of Orc Notes can't read it."
            ) && !text.contains("doesn't know"),
            "{text}"
        );
    }

    #[test]
    fn when_its_status_is_read_then_the_json_keeps_the_full_reason() {
        let (_service, _omarchy, _, mac) = setup();
        let status = mac.json(&["sync", "status"]);
        assert_eq!(
            status["data"]["stopped"][0]["why"],
            "the operation's kind is one this version doesn't know",
            "{status}"
        );
    }

    #[test]
    fn when_its_status_is_read_then_its_text_names_the_machine_in_plain_words() {
        let (_service, _omarchy, _, mac) = setup();
        let text = mac.ok(&["sync", "status"]).stdout;
        assert!(
            text.contains(
                "The copy of omarchy stopped at the service's operation 1: this version of Orc Notes can't read it."
            ) && !text.contains("doesn't know"),
            "{text}"
        );
    }

    #[test]
    fn when_the_machine_syncs_now_twice_then_the_second_receives_nothing_and_rebuilds_nothing() {
        let (_service, _omarchy, _, mac) = setup();
        mac.ok(&["sync", "now"]);
        let again = mac.json(&["sync", "now"]);
        assert_eq!(
            (&again["data"]["received"], &again["data"]["rebuilt"]),
            (&Value::from(0), &Value::from(false)),
            "{again}"
        );
    }

    #[test]
    fn when_the_machine_syncs_now_then_the_copy_stays_stopped() {
        let (_service, _omarchy, omarchy_id, mac) = setup();
        let synced = mac.json(&["sync", "now"]);
        assert_eq!(
            synced["data"]["stopped"][0]["machine"],
            omarchy_id.as_str(),
            "{synced}"
        );
    }
}

/// Review round 2 of PR #101: 510 operations, then one of omarchy's this
/// version can't read, newest, so the machine stops at it past the first
/// page of 500 (sync-service FR-021).
mod given_an_unreadable_newest_operation_after_more_than_500 {
    use super::*;

    fn setup() -> (SyncService, String, Env) {
        let service = SyncService::start();
        let omarchy = Env::with_session();
        let omarchy_id = connect(&service, &omarchy, "omarchy");
        omarchy.write(&["log", "add", "From omarchy."]);
        let mac = Env::new();
        mac.ok(&["init"]);
        let mac_id = connect(&service, &mac, "mac");
        // Sends mac's share first, so the operations below come after it.
        mac.ok(&["sync", "now"]);
        service.execute(&format!(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 510)
             INSERT INTO operations
               (op, machine_id, machine_seq, workspace, kind, envelope, size, received_at)
             SELECT printf('0193a1b2-0000-7000-8000-%012d', i), m.id, 100000 + i, NULL, t.kind,
                    json_set(t.envelope, '$.op', printf('0193a1b2-0000-7000-8000-%012d', i),
                             '$.machine', m.uid, '$.machine_seq', 100000 + i),
                    100, t.received_at
               FROM n,
                    (SELECT id, uid FROM machines WHERE uid = '{mac_id}') m,
                    (SELECT kind, envelope, received_at FROM operations ORDER BY seq LIMIT 1) t;
             INSERT INTO operations
               (op, machine_id, machine_seq, workspace, kind, envelope, size, received_at)
             SELECT '0193a1b2-0000-7000-8000-00000000ffff', m.id, 100000, NULL,
                    'entry.teleport',
                    json_set(t.envelope, '$.op', '0193a1b2-0000-7000-8000-00000000ffff',
                             '$.machine', m.uid, '$.machine_seq', 100000,
                             '$.kind', 'entry.teleport'),
                    100, t.received_at
               FROM (SELECT id, uid FROM machines WHERE uid = '{omarchy_id}') m,
                    (SELECT kind, envelope, received_at FROM operations ORDER BY seq LIMIT 1) t;"
        ));
        // Mac counted the 510 it "sent", so it isn't one restored from an
        // earlier backup.
        mac.sql("UPDATE sync_state SET value = '100510' WHERE key LIKE 'machine_seq:%'");
        (service, omarchy_id, mac)
    }

    #[test]
    fn when_the_machine_syncs_now_then_it_stops_at_it() {
        let (service, _, mac) = setup();

        let synced = mac.json(&["sync", "now"]);

        assert_eq!(
            synced["error"]["details"]["seq"],
            service.last_seq(),
            "{synced}"
        );
    }

    #[test]
    fn when_the_machine_syncs_now_then_its_cursor_stays_just_before_it() {
        let (service, _, mac) = setup();

        mac.run(&["sync", "now"]);

        assert_eq!(
            orcnotes::copies::cursor(&mac.data).unwrap(),
            service.last_seq() - 1
        );
    }

    #[test]
    fn when_the_machine_syncs_now_twice_then_the_second_stops_at_it_again() {
        let (service, _, mac) = setup();
        mac.run(&["sync", "now"]);

        let again = mac.json(&["sync", "now"]);

        assert_eq!(
            again["error"]["details"]["seq"],
            service.last_seq(),
            "{again}"
        );
    }
}

/// Review round 3 of PR #101: omarchy's readable operations, then one of
/// rig's this version can't read, on one page; mac can't apply omarchy's,
/// because its copy's folder is a file.
mod given_operations_a_copy_cant_apply_before_an_unreadable_one {
    use super::*;

    fn setup() -> (SyncService, String, Env) {
        let service = SyncService::start();
        let omarchy = Env::with_session();
        let omarchy_id = connect(&service, &omarchy, "omarchy");
        omarchy.write(&["log", "add", "From omarchy."]);
        let (rig_id, _) = service.add_machine("rig");
        service.execute(&format!(
            "INSERT INTO operations
               (op, machine_id, machine_seq, workspace, kind, envelope, size, received_at)
             SELECT '0193a1b2-0000-7000-8000-00000000ffff', m.id, 1, NULL, 'entry.teleport',
                    json_set(t.envelope, '$.op', '0193a1b2-0000-7000-8000-00000000ffff',
                             '$.machine', m.uid, '$.machine_seq', 1, '$.kind', 'entry.teleport'),
                    100, t.received_at
               FROM (SELECT id, uid FROM machines WHERE uid = '{rig_id}') m,
                    (SELECT envelope, received_at FROM operations ORDER BY seq LIMIT 1) t;"
        ));
        let mac = Env::new();
        mac.ok(&["init"]);
        connect(&service, &mac, "mac");
        let copy = orcnotes::copies::copy_dir(&mac.data, &omarchy_id);
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::write(&copy, "not a folder").unwrap();
        (service, omarchy_id, mac)
    }

    #[test]
    fn when_the_machine_syncs_now_then_its_cursor_stays_before_them() {
        let (_service, _, mac) = setup();

        mac.run(&["sync", "now"]);

        assert_eq!(orcnotes::copies::cursor(&mac.data).unwrap(), 0);
    }
}

/// Issue #114: a copy 0.5.0 stopped because replay re-judged the holds an
/// operation recorded, as that version wrote its stop, even when this build
/// is still numbered 0.5.0.
mod given_a_copy_0_5_0_stopped_over_its_recorded_holds {
    use super::*;

    fn setup() -> (SyncService, Env, String, Env) {
        let (service, omarchy, omarchy_id, mac) = mac_caught_up_with_omarchy();
        let dir = orcnotes::copies::copy_dir(&mac.data, &omarchy_id);
        let stopped = serde_json::json!({
            "machine": omarchy_id,
            "seq": 2,
            "version": "0.5.0",
            "why": "replaying an operation raised other holds than it recorded: {\"pending\":[],\"checkpoints\":[],\"friction_pending\":[]} instead of {\"pending\":[],\"checkpoints\":[{\"gid\":\"01a23b68-ac5a-71cf-9dcd-fc06da933f76\",\"number\":62,\"opened_by\":\"cadence\",\"items\":[]}],\"friction_pending\":[]}",
        });
        let conn =
            rusqlite::Connection::open(dir.join(orcnotes_core::store::DATABASE_FILE)).unwrap();
        conn.execute(
            "INSERT INTO sync_state (key, value) VALUES ('copy_stopped', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [stopped.to_string()],
        )
        .unwrap();
        omarchy.write(&["log", "add", "More from omarchy."]);
        (service, omarchy, omarchy_id, mac)
    }

    #[test]
    fn when_the_machine_syncs_now_then_the_copy_no_longer_stops() {
        let (_service, _omarchy, _, mac) = setup();
        let synced = mac.json(&["sync", "now"]);
        assert_eq!(synced["data"]["stopped"], serde_json::json!([]), "{synced}");
    }

    #[test]
    fn when_the_machine_syncs_now_then_the_copy_holds_the_other_machines_work() {
        let (_service, _omarchy, omarchy_id, mac) = setup();
        mac.ok(&["sync", "now"]);
        assert_eq!(
            copied_log_texts(&mac, &omarchy_id),
            ["From omarchy.", "More from omarchy."]
        );
    }
}

/// Review of PR #175: a copy whose lock file can't be opened, here because
/// a folder stands in its place, is left alone when sync now gives this
/// machine's instructions their owner, and never stops the sync.
#[test]
fn given_a_copy_whose_lock_file_cant_be_opened_when_the_machine_syncs_now_then_it_syncs() {
    let service = SyncService::start();
    let mac = Env::with_session();
    mac.write(&[
        "instructions",
        "add",
        "Read the plan.",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    connect(&service, &mac, "mac");
    let dir = orcnotes::copies::copy_dir(&mac.data, "0193a1b2-0000-7000-8000-0000000000ee");
    std::fs::create_dir_all(&dir).unwrap();
    orcnotes_core::Store::open(&dir).unwrap();
    std::fs::create_dir_all(dir.join("apply.lock")).unwrap();

    let synced = mac.json(&["sync", "now"]);

    assert_eq!(synced["ok"], true, "{synced}");
}

/// Issue #169: the Mac connected before instructions took slot numbers, as
/// on 0.5.0, its session acknowledged its global instruction, and then 0.5.1
/// moved the instruction to its slot and shared the Mac again. Omarchy's
/// copy of the Mac stopped at that share, as the version before the fix
/// stopped it, with its foreign keys failing.
mod given_a_copy_an_older_version_stopped_at_a_machines_second_share {
    use super::*;

    /// The service, the Mac's ID, and omarchy.
    fn setup() -> (SyncService, String, Env) {
        let service = SyncService::start();
        let mac = Env::with_session();
        mac.write(&[
            "instructions",
            "add",
            "Read the plan.",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        let mac_id = connect(&service, &mac, "mac");
        mac.sql("INSERT INTO sync_state (key, value) VALUES ('instruction_slot', '1')");
        mac.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        mac.ack_pending("s2");
        mac.sql(
            "DELETE FROM sync_state WHERE key = 'instruction_slot';
             UPDATE instructions SET number = 7 WHERE workspace_id IS NULL;",
        );
        mac.ok(&["instructions", "list", "--layer", "global"]);
        mac.ok(&["sync", "now"]);
        let share = service.last_seq();
        mac.write(&["log", "add", "After the share."]);
        mac.ok(&["sync", "now"]);
        let omarchy = Env::new();
        omarchy.ok(&["init"]);
        connect(&service, &omarchy, "omarchy");
        omarchy.ok(&["sync", "now"]);
        // The copy as the old version left it: applied up to the share,
        // stopped at it, and holding nothing after it, so only a rebuild
        // brings the work after the share.
        let dir = orcnotes::copies::copy_dir(&omarchy.data, &mac_id);
        let stopped = serde_json::json!({
            "machine": mac_id,
            "seq": share,
            "version": "0.5.0",
            "cause": "other",
            "why": "database error: FOREIGN KEY constraint failed",
        });
        let copy = orcnotes_core::Store::open(&dir).unwrap();
        copy.connection()
            .execute("DELETE FROM log_lines WHERE text = 'After the share.'", [])
            .unwrap();
        copy.connection()
            .execute(
                "UPDATE sync_state SET value = ?1 WHERE key = 'copy_cursor'",
                [share - 1],
            )
            .unwrap();
        copy.connection()
            .execute(
                "INSERT INTO sync_state (key, value) VALUES ('copy_stopped', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [stopped.to_string()],
            )
            .unwrap();
        (service, mac_id, omarchy)
    }

    #[test]
    fn when_the_machine_syncs_now_then_the_copy_no_longer_stops() {
        let (_service, _, omarchy) = setup();
        let synced = omarchy.json(&["sync", "now"]);
        assert_eq!(synced["data"]["stopped"], serde_json::json!([]), "{synced}");
    }

    #[test]
    fn when_the_machine_syncs_now_then_the_copy_holds_the_work_after_the_share() {
        let (_service, mac_id, omarchy) = setup();
        omarchy.ok(&["sync", "now"]);
        assert!(
            copied_log_texts(&omarchy, &mac_id).contains(&"After the share.".to_owned()),
            "{:?}",
            copied_log_texts(&omarchy, &mac_id)
        );
    }
}

/// Review of PR #129: a copy that won't open, as one at a newer schema or
/// mid-rebuild, never fails `sync status`.
#[test]
fn given_a_copy_that_wont_open_when_the_status_is_read_then_it_still_answers() {
    let (_service, _omarchy, _, mac) = mac_caught_up_with_omarchy();
    let broken = orcnotes::copies::copy_dir(&mac.data, "0193a1b2-0000-7000-8000-0000000000dd");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(
        broken.join(orcnotes_core::store::DATABASE_FILE),
        "not a database",
    )
    .unwrap();

    let status = mac.json(&["sync", "status"]);

    assert_eq!(status["ok"], true, "{status}");
}

/// A rebuild a process left part-way, as when the app quits or a Sync now
/// is stopped mid-rebuild: the copy's database is gone and its marker stays
/// (review round 3 of #132, M1).
fn interrupt_rebuild(env: &Env, machine: &str) -> std::path::PathBuf {
    let dir = orcnotes::copies::copy_dir(&env.data, machine);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(
            dir.join(format!("{}{suffix}", orcnotes_core::store::DATABASE_FILE)),
        );
    }
    std::fs::write(dir.join(orcnotes::copies::REBUILDING), b"").unwrap();
    dir
}

mod given_a_rebuild_a_process_left_part_way {
    use super::*;

    fn setup() -> (SyncService, Env, String, Env, std::path::PathBuf) {
        let (service, omarchy, omarchy_id, mac) = mac_caught_up_with_omarchy();
        let dir = interrupt_rebuild(&mac, &omarchy_id);
        (service, omarchy, omarchy_id, mac, dir)
    }

    #[test]
    fn when_the_status_is_read_then_it_names_the_copy_being_rebuilt() {
        let (_service, _omarchy, omarchy_id, mac, _) = setup();

        let status = mac.json(&["sync", "status"]);

        assert_eq!(
            status["data"]["rebuilding"][0]["machine"],
            omarchy_id.as_str()
        );
    }

    #[test]
    fn when_the_machine_syncs_now_then_the_copy_is_rebuilt_whole() {
        let (_service, _omarchy, omarchy_id, mac, _) = setup();

        mac.ok(&["sync", "now"]);

        assert_eq!(copied_log_texts(&mac, &omarchy_id), ["From omarchy."]);
    }

    #[test]
    fn when_the_machine_syncs_now_then_the_marker_goes() {
        let (_service, _omarchy, _, mac, dir) = setup();

        mac.ok(&["sync", "now"]);

        assert!(!dir.join(orcnotes::copies::REBUILDING).exists());
    }

    #[test]
    fn when_a_read_names_its_machine_then_it_is_refused_as_busy() {
        let (_service, _omarchy, _, mac, _) = setup();

        let held = orcnotes::holders::Holdings::read(&mac.data).unwrap();
        let refused = held.locate("repo", Some("omarchy")).unwrap_err();

        assert_eq!(refused.code, orcnotes_core::ErrorCode::DatabaseBusy);
    }

    #[test]
    fn when_its_lock_is_held_then_restarting_leaves_it_alone() {
        let (_service, _omarchy, _, mac, dir) = setup();
        let held = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("apply.lock"))
            .unwrap();
        held.lock().unwrap();

        let restarted = orcnotes::copies::restart_stopped(
            &orcnotes_core::sync::settings::Files::in_dir(&mac.data),
            orcnotes_sync_client::INTERACTIVE,
        )
        .unwrap();

        assert_eq!(
            (
                restarted,
                dir.join(orcnotes::copies::REBUILDING).exists(),
                dir.join(orcnotes_core::store::DATABASE_FILE).exists()
            ),
            (Vec::<String>::new(), true, false)
        );
    }
}

/// An interrupted rebuild whose marker kept no stop, whose resumed rebuild
/// fails too, here on a token the service refuses (review of #132, L-a).
mod given_an_empty_marker_whose_resumed_rebuild_fails {
    use super::*;

    fn setup() -> (SyncService, Env, String, Env) {
        let (service, omarchy, omarchy_id, mac) = mac_caught_up_with_omarchy();
        interrupt_rebuild(&mac, &omarchy_id);
        let token = mac.data.join(orcnotes_core::sync::settings::TOKEN_FILE);
        let kept = std::fs::read(&token).unwrap();
        std::fs::write(&token, "not-the-token").unwrap();
        let failed = orcnotes::copies::restart_stopped(
            &orcnotes_core::sync::settings::Files::in_dir(&mac.data),
            orcnotes_sync_client::INTERACTIVE,
        );
        assert!(failed.is_err(), "{failed:?}");
        std::fs::write(&token, kept).unwrap();
        (service, omarchy, omarchy_id, mac)
    }

    #[test]
    fn when_the_machine_syncs_now_then_the_copy_is_rebuilt_whole() {
        let (_service, _omarchy, omarchy_id, mac) = setup();

        mac.ok(&["sync", "now"]);

        assert_eq!(copied_log_texts(&mac, &omarchy_id), ["From omarchy."]);
    }
}

/// A rebuild left part-way on a machine that then disconnected, whose
/// `sync now` refuses, so nothing advises it (review of #132, L-b).
mod given_a_rebuild_left_part_way_on_a_machine_that_disconnected {
    use super::*;

    fn setup() -> (SyncService, Env, String, Env) {
        let (service, omarchy, omarchy_id, mac) = mac_caught_up_with_omarchy();
        interrupt_rebuild(&mac, &omarchy_id);
        mac.ok(&["sync", "disconnect", "--reason", "Travelling."]);
        (service, omarchy, omarchy_id, mac)
    }

    #[test]
    fn when_the_status_is_read_then_it_names_the_copy_being_rebuilt() {
        let (_service, _omarchy, omarchy_id, mac) = setup();

        let status = mac.json(&["sync", "status"]);

        assert_eq!(
            status["data"]["rebuilding"][0]["machine"],
            omarchy_id.as_str()
        );
    }

    #[test]
    fn when_the_status_is_read_then_it_says_connecting_again_resumes_it() {
        let (_service, _omarchy, _, mac) = setup();

        let text = mac.ok(&["sync", "status"]).stdout;

        assert!(
            text.contains("resumes once this machine is connected to the sync service again")
                && !text.contains("sync now"),
            "{text}"
        );
    }

    #[test]
    fn when_a_read_names_its_machine_then_the_refusal_doesnt_advise_sync_now() {
        let (_service, _omarchy, _, mac) = setup();

        let held = orcnotes::holders::Holdings::read(&mac.data).unwrap();
        let refused = held.locate("repo", Some("omarchy")).unwrap_err();

        assert!(!refused.message.contains("sync now"), "{}", refused.message);
    }
}
