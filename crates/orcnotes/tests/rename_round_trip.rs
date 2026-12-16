//! A workspace's rename across machines, with the sync service in process
//! (workspace-rename FR-004, FR-013 to FR-015, AC-008, AC-009): the round
//! trip, a rename made while the service doesn't answer or the machine is
//! paused, a switch of service, and a machine added again under a new
//! identity.

mod support;

use serde_json::Value;
use std::net::TcpListener;
use support::Env;
use support::sync_service::SyncService;

const REASON: &str = "The repository was renamed";

fn connect(env: &Env, url: &str, token: &str) -> Value {
    env.json(&[
        "sync",
        "connect",
        url,
        "--token",
        token,
        "--share-workspaces",
    ])
}

/// Mac, with the session s1 in its workspace `repo`, connected and
/// sharing it, its share sent: its ID.
fn mac_on(service: &SyncService, mac: &Env) -> String {
    let (uid, token) = service.add_machine("mac");
    let connected = connect(mac, &service.url(), &token);
    assert_eq!(connected["ok"], true, "{connected}");
    mac.ok(&["sync", "now"]);
    uid
}

/// Omarchy, connected with a workspace of its own, `omarchy-work`: its ID.
fn omarchy_on(service: &SyncService) -> (Env, String) {
    let omarchy = Env::new();
    omarchy.ok(&["init", "--name", "omarchy-work"]);
    let (uid, token) = service.add_machine("omarchy");
    connect(&omarchy, &service.url(), &token);
    (omarchy, uid)
}

fn copy_names(env: &Env, machine: &str) -> Vec<String> {
    let dir = orcnotes::copies::copy_dir(&env.data, machine);
    let mut store = orcnotes_core::Store::open(&dir).unwrap();
    store
        .read(|tx| {
            let mut stmt = tx.prepare("SELECT name FROM workspaces ORDER BY id")?;
            let names = stmt
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(names)
        })
        .unwrap()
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

fn rename(env: &Env, to: &str) -> Value {
    env.write(&["workspace", "rename", to, "--reason", REASON])
}

mod given_mac_shares_its_workspace_with_omarchy {
    use super::*;

    mod when_mac_renames_it {
        use super::*;

        fn act() -> (SyncService, Env, String, Env, String) {
            let service = SyncService::start();
            let mac = Env::with_session();
            let mac_id = mac_on(&service, &mac);
            let (omarchy, omarchy_id) = omarchy_on(&service);
            rename(&mac, "renamed");
            omarchy.ok(&["sync", "now"]);
            (service, mac, mac_id, omarchy, omarchy_id)
        }

        #[test]
        fn then_the_service_shows_the_new_name() {
            let (service, ..) = act();
            assert!(
                service.workspace_names().contains(&"renamed".to_owned())
                    && !service.workspace_names().contains(&"repo".to_owned()),
                "{:?}",
                service.workspace_names()
            );
        }

        #[test]
        fn then_omarchys_copy_of_mac_shows_the_new_name() {
            let (_service, _mac, mac_id, omarchy, _) = act();
            assert_eq!(copy_names(&omarchy, &mac_id), ["renamed"]);
        }
    }
}

mod given_mac_renames_while_the_service_doesnt_answer {
    use super::*;

    fn setup() -> (SyncService, Env, String, Env, Value) {
        let service = SyncService::start();
        let mac = Env::with_session();
        let mac_id = mac_on(&service, &mac);
        let (omarchy, _) = omarchy_on(&service);
        point_at(&mac, &never_answers());
        let renamed = rename(&mac, "renamed");
        (service, mac, mac_id, omarchy, renamed)
    }

    #[test]
    fn when_it_renames_then_the_rename_is_local_and_queued() {
        let (_service, mac, _, _, renamed) = setup();
        let shown = mac.json(&["workspace", "show"]);
        assert_eq!(
            (
                renamed["sync"]["state"].as_str(),
                shown["data"]["workspace"]["name"].as_str()
            ),
            (Some("queued"), Some("renamed"))
        );
    }

    #[test]
    fn when_it_renames_then_the_service_and_omarchy_keep_the_old_name() {
        let (service, _, mac_id, omarchy, _) = setup();
        omarchy.ok(&["sync", "now"]);
        assert_eq!(
            (
                service.workspace_names().contains(&"repo".to_owned()),
                copy_names(&omarchy, &mac_id)
            ),
            (true, vec!["repo".to_owned()])
        );
    }

    #[test]
    fn when_it_next_reaches_the_service_then_omarchy_shows_the_new_name() {
        let (service, mac, mac_id, omarchy, _) = setup();
        point_at(&mac, &service.url());
        mac.ok(&["sync", "now"]);
        omarchy.ok(&["sync", "now"]);
        assert_eq!(copy_names(&omarchy, &mac_id), ["renamed"]);
    }
}

mod given_mac_renames_while_paused {
    use super::*;

    fn setup() -> (SyncService, Env, String, Value) {
        let service = SyncService::start();
        let mac = Env::with_session();
        let mac_id = mac_on(&service, &mac);
        mac.ok(&["sync", "disconnect", "--reason", "Travelling"]);
        let renamed = rename(&mac, "renamed");
        (service, mac, mac_id, renamed)
    }

    #[test]
    fn when_it_renames_then_the_rename_is_queued() {
        let (_service, _mac, _, renamed) = setup();
        assert_eq!(renamed["sync"]["state"], "queued", "{renamed}");
    }

    #[test]
    fn when_it_renames_then_the_service_keeps_the_old_name() {
        let (service, ..) = setup();
        assert!(service.workspace_names().contains(&"repo".to_owned()));
    }

    #[test]
    fn when_it_connects_again_to_the_same_service_then_the_service_shows_the_new_name() {
        let (service, mac, mac_id, _) = setup();
        let again = connect(&mac, &service.url(), &service.new_token(&mac_id));
        assert_eq!(again["ok"], true, "{again}");
        mac.ok(&["sync", "now"]);
        assert!(
            service.workspace_names().contains(&"renamed".to_owned()),
            "{:?}",
            service.workspace_names()
        );
    }
}

mod given_mac_renamed_on_one_service_and_switches_to_another {
    use super::*;

    #[test]
    fn when_it_connects_to_the_other_service_then_its_snapshot_carries_the_new_name_and_the_rename()
    {
        let first = SyncService::start();
        let mac = Env::with_session();
        mac_on(&first, &mac);
        rename(&mac, "renamed");
        // It syncs before it pauses, so the service sends back what it
        // took, which a switch waits for (round 2 of #251's review, M-A).
        mac.ok(&["sync", "now"]);
        mac.ok(&["sync", "disconnect", "--reason", "Moving services"]);
        let second = SyncService::start();
        let (_, token) = second.add_machine("mac");

        connect(&mac, &second.url(), &token);

        let mut store = orcnotes_core::Store::open(&mac.data).unwrap();
        let outbox = store.read(orcnotes::operations::outbox).unwrap();
        let snapshot = outbox
            .iter()
            .rev()
            .find_map(|envelope| match &envelope.operation {
                orcnotes_core::sync::operation::Operation::WorkspaceSnapshot(body) => {
                    Some(body.args.clone())
                }
                _ => None,
            })
            .unwrap();
        let renames = snapshot
            .tables
            .iter()
            .find(|table| table.table == "workspace_renames")
            .map(|table| table.rows.len());
        assert_eq!((snapshot.name.as_str(), renames), ("renamed", Some(1)));
    }
}

mod given_mac_was_removed_and_added_again_under_a_new_identity {
    use super::*;

    /// Mac shared `repo` as its first identity, then the admin removed it,
    /// it left, and the admin added it again, which it connected as.
    fn setup() -> (SyncService, Env, String) {
        let service = SyncService::start();
        let mac = Env::with_session();
        let first = mac_on(&service, &mac);
        service.remove(&first);
        mac.ok(&["sync", "disconnect", "--reason", "Removed"]);
        let (_, token) = service.add_machine("mac");
        let again = connect(&mac, &service.url(), &token);
        assert_eq!(again["ok"], true, "{again}");
        (service, mac, first)
    }

    #[test]
    fn when_it_renames_repo_then_it_is_refused_naming_its_earlier_identity() {
        let (_service, mac, first) = setup();
        let run = mac.run(&[
            "--json",
            "--session",
            "s1",
            "workspace",
            "rename",
            "renamed",
            "--reason",
            REASON,
        ]);
        let error = run.json()["error"].clone();
        assert_eq!(
            (
                error["code"].as_str(),
                error["details"]["earlier_identity"].as_str()
            ),
            (Some("WORKSPACE_ON_OTHER_MACHINE"), Some(first.as_str()))
        );
    }

    #[test]
    fn when_it_renames_repo_then_nothing_reaches_the_service() {
        let (service, mac, _) = setup();
        mac.run(&[
            "--session",
            "s1",
            "workspace",
            "rename",
            "renamed",
            "--reason",
            REASON,
        ]);
        assert!(!service.workspace_names().contains(&"renamed".to_owned()));
    }
}
