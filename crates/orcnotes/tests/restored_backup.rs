//! The way back for a machine whose database was restored from an earlier
//! backup, so it lacks changes it already sent (issue #287): the user removes
//! it in the sync service's web UI and adds it again.

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

mod given_a_machine_restored_from_a_backup_taken_before_it_added_an_entry {
    use super::*;

    /// The restored machine wrote again, and the service refused that.
    fn setup() -> Machines {
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        let mac = Env::new();
        mac.ok(&["init", "--name", "app"]);
        mac.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        mac.ack_pending("s1");
        connect(&mac, &service, &token);
        let (_, token) = service.add_machine("reader");
        let reader = Env::new();
        connect(&reader, &service, &token);
        let backup = mac.root.path().join("backup.db");
        mac.sql(&format!("VACUUM INTO '{}'", backup.display()));
        add_entry(&mac, "Lost");
        reader.ok(&["sync", "now"]);
        restore(&mac, &backup);
        add_entry(&mac, "Kept");
        Machines {
            service,
            uid,
            mac,
            reader,
        }
    }

    #[test]
    fn when_it_syncs_now_then_the_refusal_names_the_way_back() {
        let machines = setup();

        let refused = machines.mac.json(&["sync", "now"]);

        let message = refused["error"]["message"].as_str().unwrap_or_default();
        let connect = format!(
            "`orcnotes sync connect {} --token <connect-token>`",
            machines.service.url()
        );
        assert!(
            message.contains("remove this machine in the sync service's web UI and add it again")
                && message.contains("`orcnotes sync status`")
                && message.contains(&connect),
            "{refused}"
        );
    }

    mod when_it_is_removed_and_added_again_and_connects {
        use super::*;

        /// The refusal's steps, in order.
        fn act() -> Machines {
            let machines = setup();
            machines.service.remove(&machines.uid);
            let (_, token) = machines.service.add_machine("mac");
            machines.mac.ok(&["sync", "status"]);
            connect(&machines.mac, &machines.service, &token);
            add_entry(&machines.mac, "Next");
            machines.reader.ok(&["sync", "now"]);
            machines
        }

        #[test]
        fn then_its_next_write_reaches_the_other_machine() {
            let machines = act();
            assert!(machines.read().contains(&"Next".to_owned()));
        }

        #[test]
        fn then_the_other_machine_still_lists_the_entry_the_backup_lacks() {
            let machines = act();
            assert!(machines.read().contains(&"Lost".to_owned()));
        }
    }
}

/// The service was restored from a backup so old that this machine has since
/// deleted what it emptied after a full copy, which the backup lacks too.
#[test]
fn given_a_service_that_lacks_what_no_machine_holds_when_it_syncs_now_then_the_refusal_names_the_way_back()
 {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let mac = Env::with_session();
    connect(&mac, &service, &token);
    mac.ok(&["sync", "now"]);
    let backup = service.last_seq();
    mac.write(&["log", "add", "One no machine holds."]);
    mac.sql(
        "DELETE FROM sync_outbox WHERE machine_seq = (SELECT MAX(machine_seq) FROM sync_outbox)",
    );
    mac.write(&["log", "add", "One it still holds."]);
    service.lose_operations_after(backup);

    let refused = mac.json(&["sync", "now"]);

    assert_eq!(refused["error"]["details"]["service_code"], "SEQ_GAP");
    let message = refused["error"]["message"].as_str().unwrap_or_default();
    let way_back = [
        "remove this machine in the sync service's web UI and add it again",
        "`orcnotes sync status`",
        &format!(
            "`orcnotes sync connect {} --token <connect-token>`",
            service.url()
        ),
    ];
    assert!(
        way_back.iter().all(|step| message.contains(step)),
        "{refused}"
    );
}

/// Issue #280: the restored database holds nothing of an operation the
/// service holds in parts.
#[test]
fn given_a_machine_restored_from_a_backup_before_a_large_entry_when_it_syncs_now_then_it_syncs() {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let mac = Env::with_session();
    connect(&mac, &service, &token);
    let backup = mac.root.path().join("backup.db");
    mac.sql(&format!("VACUUM INTO '{}'", backup.display()));
    let body = mac.root.path().join("large.md");
    std::fs::write(&body, "x".repeat(300 * 1024)).unwrap();
    let add = ["entry", "add", "Large", "--workflow", "work"];
    let given = ["--status", "todo", "--body-file", body.to_str().unwrap()];
    mac.write(&[&add[..], &given].concat());
    mac.ok(&["sync", "now"]);
    restore(&mac, &backup);

    let synced = mac.json(&["sync", "now"]);

    assert_eq!(synced["ok"], true, "{synced}");
}

struct Machines {
    service: SyncService,
    uid: String,
    mac: Env,
    reader: Env,
}

impl Machines {
    /// The entries the reader lists in `app` on every machine it lists there.
    fn read(&self) -> Vec<String> {
        let listed = self.reader.json(&["workspace", "list", "--all-machines"]);
        let mut titles = Vec::new();
        for workspace in listed["data"]["workspaces"].as_array().unwrap() {
            let machine = workspace["machine"]["id"].as_str().unwrap();
            let name = workspace["name"].as_str().unwrap();
            if name == "app" {
                let read = ["entry", "list", "--machine", machine, "--workspace", name];
                let entries = self.reader.json(&read)["data"]["entries"].clone();
                let entries = entries.as_array().unwrap();
                titles.extend(
                    entries
                        .iter()
                        .map(|entry| entry["title"].as_str().unwrap().to_owned()),
                );
            }
        }
        titles
    }
}

/// Puts `backup` in the place of `env`'s database.
fn restore(env: &Env, backup: &std::path::Path) {
    for tail in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(env.data.join(format!("orcnotes.db{tail}")));
    }
    std::fs::copy(backup, env.data.join("orcnotes.db")).unwrap();
}

fn add_entry(env: &Env, title: &str) -> Value {
    env.write(&[
        "entry",
        "add",
        title,
        "--workflow",
        "work",
        "--status",
        "todo",
    ])
}

fn connect(env: &Env, service: &SyncService, token: &str) {
    let url = service.url();
    env.ok(&[
        "sync",
        "connect",
        &url,
        "--token",
        token,
        "--share-workspaces",
    ]);
}
