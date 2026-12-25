//! The versions `sync.json` keeps for the machines the sync service lists
//! (sync-service FR-050, review round 1 of PR #264, L1).

use orcnotes_core::sync::settings::{Connection, Files, Machine, Service, Settings};

fn machine(id: &str, name: &str, slot: u8, version: Option<&str>) -> Machine {
    Machine {
        id: id.to_owned(),
        name: name.to_owned(),
        slot,
        version: version.map(str::to_owned),
    }
}

/// A `sync.json` listing the mac on 0.7.0, with each machine's `version` key
/// removed, as 0.6.0 wrote it.
fn written_without_versions(dir: &std::path::Path) -> Files {
    let files = Files::in_dir(dir);
    files
        .write(&Settings {
            connection: Some(Connection {
                service: Service {
                    url: "https://sync.example".to_owned(),
                    id: "service-a".to_owned(),
                },
                machine: machine("pc", "pc", 2, None),
                machines: vec![machine("mac", "mac", 1, Some("0.7.0"))],
                connected_at: "2026-12-16T10:00:00.000Z".to_owned(),
                arrived_at: None,
                removed_at: None,
                machines_seq: Some(4),
                drops_replaced: None,
            }),
            last_disconnect: None,
        })
        .unwrap();
    let path = dir.join(orcnotes_core::sync::settings::SETTINGS_FILE);
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    for listed in json["connection"]["machines"].as_array_mut().unwrap() {
        listed.as_object_mut().unwrap().remove("version");
    }
    std::fs::write(&path, json.to_string()).unwrap();
    files
}

mod given_a_sync_json_without_versions {
    use super::*;

    #[test]
    fn when_it_is_read_then_its_machines_have_no_version() {
        let dir = tempfile::tempdir().unwrap();
        let files = written_without_versions(dir.path());

        let connection = files.connection().unwrap().unwrap();

        assert_eq!(connection.machines, [machine("mac", "mac", 1, None)]);
    }
}
