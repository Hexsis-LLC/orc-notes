//! Renames and the schema bump in the read-only copies of the other machines
//! (workspace-rename FR-012, FR-016, AC-008, AC-010): a copy takes another
//! machine's rename, a copy whose machine's stream begins with a schema 7
//! snapshot applies it, and a copy a schema 7 build stopped is rebuilt
//! across the bump, whether it stopped at a newer schema or because its holds
//! differed (issue #114), and is listed as stopped while still at schema 7.

mod support;

use orcnotes_core::sync::operation::Envelope;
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

fn copy_machines(env: &Env, machine: &str) -> Vec<String> {
    let dir = orcnotes::copies::copy_dir(&env.data, machine);
    let mut store = orcnotes_core::Store::open(&dir).unwrap();
    store
        .read(|tx| {
            let mut stmt = tx.prepare("SELECT name FROM machines ORDER BY id")?;
            let names = stmt
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(names)
        })
        .unwrap()
}

/// The schema 7 `workspace.snapshot` committed before schema 8
/// (`tests/fixtures/README.md`).
fn schema_7_snapshot() -> serde_json::Value {
    serde_json::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/workspace-snapshot-schema-7.json"),
        )
        .unwrap(),
    )
    .unwrap()
}

/// Stores `envelope` on the service as the machine `uid`'s operation, as
/// though it sent it: a machine of an older build whose operations wait
/// there.
fn store_on_service(service: &SyncService, uid: &str, envelope: &serde_json::Value) {
    let text = envelope.to_string();
    let quoted = |value: &str| value.replace('\'', "''");
    service.execute(&format!(
        "INSERT INTO operations (op, machine_id, machine_seq, workspace, kind, envelope, size, received_at)
         VALUES ('{}', (SELECT id FROM machines WHERE uid = '{}'), {}, {}, '{}', '{}', {}, '2026-12-01T00:00:00.000Z')",
        quoted(envelope["op"].as_str().unwrap()),
        quoted(uid),
        envelope["machine_seq"],
        envelope["workspace"]
            .as_str()
            .map_or("NULL".to_owned(), |gid| format!("'{}'", quoted(gid))),
        quoted(envelope["kind"].as_str().unwrap()),
        quoted(&text),
        text.len()
    ));
}

/// Omarchy, an older build's machine on the service, whose stream is the
/// schema 7 snapshot of its workspace `repo`, then a schema 8 `machine.add`
/// of `buildbox`; and mac, connected, with a workspace of its own. The
/// service, omarchy's ID, and mac.
fn omarchy_from_schema_7() -> (SyncService, String, Env) {
    let service = SyncService::start();
    let (omarchy, _) = service.add_machine("omarchy");
    let mut snapshot = schema_7_snapshot();
    snapshot["machine"] = serde_json::json!(omarchy);
    snapshot["machine_seq"] = serde_json::json!(1);
    snapshot["op"] = serde_json::json!("0193a1b2-0000-7000-8000-0000000000f1");
    store_on_service(&service, &omarchy, &snapshot);
    let mut machine_add = serde_json::to_value(orcnotes_core::sync::operation::Envelope {
        v: orcnotes_core::sync::operation::ENVELOPE_VERSION,
        op: "0193a1b2-0000-7000-8000-0000000000f2".to_owned(),
        machine: omarchy.clone(),
        machine_seq: 2,
        workspace: None,
        schema: orcnotes_core::schema::SCHEMA_VERSION,
        written_by: "0.6.0".to_owned(),
        written_at: "2026-12-02T00:00:00.000Z".to_owned(),
        base_seq: 1,
        operation: orcnotes_core::sync::operation::Operation::MachineAdd(
            orcnotes_core::sync::operation::Body {
                v: orcnotes_core::sync::operation::BODY_VERSION,
                session: None,
                carry_out: Vec::new(),
                scrubbed: None,
                args: orcnotes_core::sync::operation::MachineAdd {
                    name: "buildbox".to_owned(),
                    reason: "The build box.".to_owned(),
                },
                // The global ID of the machine row it makes, as a writer
                // records it.
                new: orcnotes_core::sync::operation::New {
                    gids: vec!["0193a1b2-0000-7000-8000-0000000000f3".to_owned()],
                    numbers: Vec::new(),
                },
                writer: serde_json::from_value(snapshot["body"]["writer"].clone()).unwrap(),
                expect: Default::default(),
                effects: Default::default(),
            },
        ),
    })
    .unwrap();
    machine_add["machine"] = serde_json::json!(omarchy);
    let _: Envelope = serde_json::from_value(machine_add.clone()).unwrap();
    store_on_service(&service, &omarchy, &machine_add);
    let mac = Env::new();
    mac.ok(&["init"]);
    connect(&service, &mac, "mac");
    (service, omarchy, mac)
}

/// Mac's copy of omarchy (`omarchy_from_schema_7`), made at schema 7 by an
/// older build and stopped at the service's operation 2, with the reason
/// `why` and the stopping `version`: the service, omarchy's ID, and mac.
fn copy_at_schema_7_stopped(why: &str, version: &str) -> (SyncService, String, Env) {
    let (service, omarchy, mac) = omarchy_from_schema_7();
    let dir = orcnotes::copies::copy_dir(&mac.data, &omarchy);
    std::fs::create_dir_all(&dir).unwrap();
    let conn = rusqlite::Connection::open(dir.join(orcnotes_core::store::DATABASE_FILE)).unwrap();
    orcnotes_core::sync::scope::register(&conn).unwrap();
    orcnotes_core::schema::create_at_version(&conn, 7).unwrap();
    let stopped = serde_json::json!({
        "machine": omarchy,
        "seq": 2,
        "why": why,
        "version": version,
    });
    conn.execute(
        "INSERT INTO sync_state (key, value) VALUES ('copy_stopped', ?1)",
        [stopped.to_string()],
    )
    .unwrap();
    drop(conn);
    (service, omarchy, mac)
}

/// The schema version of mac's copy of `machine`, read without opening it
/// through the store, which would migrate it.
fn copy_schema(env: &Env, machine: &str) -> i64 {
    let dir = orcnotes::copies::copy_dir(&env.data, machine);
    let conn = rusqlite::Connection::open_with_flags(
        dir.join(orcnotes_core::store::DATABASE_FILE),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap()
}

mod given_another_machine_renamed_its_workspace {
    use super::*;

    #[test]
    fn when_this_machine_syncs_now_then_its_copy_holds_the_new_name() {
        let service = SyncService::start();
        let omarchy = Env::with_session();
        let omarchy_id = connect(&service, &omarchy, "omarchy");
        omarchy.write(&["workspace", "rename", "renamed", "--reason", "Clearer"]);
        let mac = Env::new();
        mac.ok(&["init"]);
        connect(&service, &mac, "mac");

        mac.ok(&["sync", "now"]);

        assert_eq!(copy_names(&mac, &omarchy_id), ["renamed"]);
    }
}

mod given_a_machine_whose_stream_begins_with_a_schema_7_snapshot {
    use super::*;

    mod when_this_schema_8_machine_syncs_now {
        use super::*;

        fn act() -> (SyncService, String, Env, serde_json::Value) {
            let (service, omarchy, mac) = omarchy_from_schema_7();
            let synced = mac.json(&["sync", "now"]);
            (service, omarchy, mac, synced)
        }

        #[test]
        fn then_no_copy_stops() {
            let (_service, _, _, synced) = act();
            assert_eq!(synced["data"]["stopped"], serde_json::json!([]), "{synced}");
        }

        #[test]
        fn then_its_copy_holds_the_snapshots_workspace() {
            let (_service, omarchy, mac, _) = act();
            assert_eq!(copy_names(&mac, &omarchy), ["repo"]);
        }

        #[test]
        fn then_its_copy_applies_the_schema_8_operation_after_it() {
            let (_service, omarchy, mac, _) = act();
            assert!(copy_machines(&mac, &omarchy).contains(&"buildbox".to_owned()));
        }
    }
}

/// A copy written as a schema 7 build leaves it when a schema 8 operation
/// stops it: a database at schema 7, stopped at that operation by an older
/// version.
mod given_a_copy_a_schema_7_build_stopped_at_a_schema_8_operation {
    use super::*;

    fn setup() -> (SyncService, String, Env) {
        copy_at_schema_7_stopped("the operation's schema is newer than this build's", "0.4.0")
    }

    mod when_this_machine_lists_its_stopped_copies {
        use super::*;

        fn act() -> (SyncService, String, Env, Vec<orcnotes::copies::Stopped>) {
            let (service, omarchy, mac) = setup();
            let stopped = orcnotes::copies::stopped(&mac.data).unwrap();
            (service, omarchy, mac, stopped)
        }

        #[test]
        fn then_it_lists_the_copys_stop() {
            let (_service, omarchy, _, stopped) = act();
            let listed: Vec<_> = stopped
                .iter()
                .map(|stop| (stop.machine.as_str(), stop.seq))
                .collect();
            assert_eq!(listed, [(omarchy.as_str(), 2)]);
        }

        #[test]
        fn then_the_copy_stays_at_schema_7() {
            let (_service, omarchy, mac, _) = act();
            assert_eq!(copy_schema(&mac, &omarchy), 7);
        }
    }

    mod when_the_updated_machine_syncs_now {
        use super::*;

        fn act() -> (SyncService, String, Env, serde_json::Value) {
            let (service, omarchy, mac) = setup();
            let synced = mac.json(&["sync", "now"]);
            (service, omarchy, mac, synced)
        }

        #[test]
        fn then_the_copy_no_longer_stops() {
            let (_service, _, _, synced) = act();
            assert_eq!(synced["data"]["stopped"], serde_json::json!([]), "{synced}");
        }

        #[test]
        fn then_the_copy_holds_the_schema_7_snapshots_workspace() {
            let (_service, omarchy, mac, _) = act();
            assert_eq!(copy_names(&mac, &omarchy), ["repo"]);
        }

        #[test]
        fn then_the_copy_holds_what_the_schema_8_operation_added() {
            let (_service, omarchy, mac, _) = act();
            assert!(copy_machines(&mac, &omarchy).contains(&"buildbox".to_owned()));
        }
    }
}

mod given_a_copy_at_schema_7_stopped_because_its_holds_differed {
    use super::*;

    /// Stopped by this version, so only the holds-differed reason restarts
    /// it (issue #114).
    fn setup() -> (SyncService, String, Env) {
        copy_at_schema_7_stopped(
            &format!(
                "{}: [] instead of [\"x\"]",
                orcnotes::operations::HOLDS_DIFFER
            ),
            orcnotes_core::VERSION,
        )
    }

    mod when_this_machine_syncs_now {
        use super::*;

        fn act() -> (SyncService, String, Env, serde_json::Value) {
            let (service, omarchy, mac) = setup();
            let synced = mac.json(&["sync", "now"]);
            (service, omarchy, mac, synced)
        }

        #[test]
        fn then_the_copy_no_longer_stops() {
            let (_service, _, _, synced) = act();
            assert_eq!(synced["data"]["stopped"], serde_json::json!([]), "{synced}");
        }

        #[test]
        fn then_the_rebuilt_copy_holds_the_schema_7_snapshots_workspace() {
            let (_service, omarchy, mac, _) = act();
            assert_eq!(copy_names(&mac, &omarchy), ["repo"]);
        }

        #[test]
        fn then_the_rebuilt_copy_holds_what_the_schema_8_operation_added() {
            let (_service, omarchy, mac, _) = act();
            assert!(copy_machines(&mac, &omarchy).contains(&"buildbox".to_owned()));
        }
    }
}
