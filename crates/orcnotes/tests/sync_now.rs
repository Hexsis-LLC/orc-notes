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

        // Omarchy's share and its log line; mac's own echoes don't count.
        assert_eq!(synced["data"]["received"], 2, "{synced}");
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
        assert_eq!(status["data"]["queued"], 2, "{status}");
    }

    #[test]
    fn when_it_follows_the_advice_once_the_service_answers_then_it_sends() {
        let (service, env, refused) = setup();
        let advice = advised(refused["error"]["message"].as_str().unwrap());
        point_at(&env, &service.url());

        let words: Vec<&str> = advice.last().unwrap().split(' ').skip(1).collect();
        let synced = env.json(&words);

        assert_eq!(synced["data"]["sent"], 2, "{synced}");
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
