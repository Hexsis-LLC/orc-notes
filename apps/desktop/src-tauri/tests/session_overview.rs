//! The commands behind a session's Overview tab and the app's harness
//! names (the track `session-overview-harness`, FR-017, FR-020, FR-026):
//! `session_overview` over this machine's database and over another
//! machine's read-only copy, and `harnesses`.

mod support;

use orcnotes_core::instruction::{self, Cadence, Layer};
use orcnotes_core::sync::settings::{Connection, Files, Machine, Service, Settings};
use orcnotes_core::{Store, harness};
use orcnotes_desktop::commands;
use serde_json::{Value, json};
use support::{Seeded, seeded};

/// The Mac's global ID: its copy's folder.
const MAC: &str = "0193a1b2-0000-7000-8000-0000000000aa";
/// This machine's, the PC's.
const PC: &str = "0193a1b2-0000-7000-8000-0000000000bb";

/// The seeded data folder as the PC's, connected beside the Mac, holding a
/// copy of the Mac taken from the seeded database, so the Mac has a
/// workspace `ws` with a session `s1` too.
fn with_a_copy_of_the_mac() -> Seeded {
    let seeded = seeded();
    let dir = seeded.dir.path();
    let copy = orcnotes::copies::copy_dir(dir, MAC);
    std::fs::create_dir_all(&copy).unwrap();
    let conn = rusqlite::Connection::open(dir.join("orcnotes.db")).unwrap();
    conn.execute(
        "VACUUM INTO ?1",
        [copy.join("orcnotes.db").to_string_lossy().into_owned()],
    )
    .unwrap();
    let machine = |id: &str, name: &str, slot| Machine {
        id: id.to_owned(),
        name: name.to_owned(),
        slot,
        version: None,
    };
    Files::in_dir(dir)
        .write(&Settings {
            connection: Some(Connection {
                service: Service {
                    url: "https://sync.example".to_owned(),
                    id: "service".to_owned(),
                },
                machine: machine(PC, "pc", 2),
                machines: vec![machine(MAC, "mac", 1), machine(PC, "pc", 2)],
                connected_at: "2026-12-04T10:00:00.000Z".to_owned(),
                removed_at: None,
                machines_seq: None,
                drops_replaced: None,
            }),
            last_disconnect: None,
        })
        .unwrap();
    seeded
}

/// Adds a machine instruction for `machine` to the PC's own database.
fn add_machine_instruction(seeded: &Seeded, machine: &str, text: &str) -> String {
    let mut store = Store::open(seeded.dir.path()).unwrap();
    store
        .write(|tx| {
            instruction::add_scoped(
                tx,
                Layer::Machine,
                None,
                Some(machine),
                None,
                Cadence::Start,
                text,
                None,
            )
        })
        .unwrap()
        .id
}

/// Registers the harness `id` as `name` in the data folder `dir`.
fn register(dir: &std::path::Path, id: &str, name: &str) {
    let mut store = Store::open(dir).unwrap();
    store.write(|tx| harness::add(tx, id, name)).unwrap();
}

/// Writes a registration of the harness `id` as `name`, made at `added_at`,
/// into the data folder `dir`, kept from `owner`, or the folder's own when
/// `owner` is `None`.
fn registration(dir: &std::path::Path, id: &str, name: &str, added_at: &str, owner: Option<&str>) {
    let mut store = Store::open(dir).unwrap();
    store
        .write(|tx| {
            tx.execute(
                "INSERT INTO harnesses (slug, name, added_at, owner_machine) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![id, name, added_at, owner],
            )?;
            Ok(())
        })
        .unwrap();
}

fn texts(group: &Value) -> Vec<&str> {
    group
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["text"].as_str().unwrap())
        .collect()
}

mod given_this_machines_session {
    use super::*;

    #[test]
    fn when_its_overview_is_read_then_it_names_the_session_and_its_harness() {
        let seeded = seeded();

        let overview = commands::session_overview(&seeded.state, None, "ws", "s1").unwrap();

        assert_eq!(
            (
                &overview["session"]["name"],
                &overview["session"]["harness"]
            ),
            (&json!("s1"), &json!("claude-code"))
        );
    }

    #[test]
    fn when_its_overview_is_read_then_one_entry_waits_on_the_human() {
        let seeded = seeded();

        let overview = commands::session_overview(&seeded.state, None, "ws", "s1").unwrap();

        assert_eq!(overview["waiting_count"], json!(1));
    }

    #[test]
    fn when_its_overview_is_read_then_the_global_instruction_applies() {
        let seeded = seeded();

        let overview = commands::session_overview(&seeded.state, None, "ws", "s1").unwrap();

        assert_eq!(
            texts(&overview["instructions"]["global"]),
            ["Read the plan."]
        );
    }

    #[test]
    fn when_its_overview_is_read_then_its_check_has_a_state() {
        let seeded = seeded();

        let overview = commands::session_overview(&seeded.state, None, "ws", "s1").unwrap();

        assert_eq!(overview["check"]["state"], json!("not_due"));
    }

    #[test]
    fn when_a_missing_sessions_overview_is_read_then_it_is_refused_as_not_found() {
        let seeded = seeded();

        let error = commands::session_overview(&seeded.state, None, "ws", "nobody").unwrap_err();

        assert_eq!(error.code, "SESSION_NOT_FOUND");
    }
}

mod given_another_machines_session_in_its_copy {
    use super::*;

    #[test]
    fn when_its_overview_is_read_then_it_comes_from_the_copy() {
        let seeded = with_a_copy_of_the_mac();

        let overview = commands::owned(
            &seeded.state,
            Some(MAC),
            commands::session_overview(&seeded.state, Some(MAC), "ws", "s1"),
        )
        .unwrap();

        assert_eq!(overview["held_on"]["machine"]["id"], json!(MAC));
    }

    #[test]
    fn when_its_overview_is_read_then_its_machine_is_the_mac() {
        let seeded = with_a_copy_of_the_mac();

        let overview = commands::owned(
            &seeded.state,
            Some(MAC),
            commands::session_overview(&seeded.state, Some(MAC), "ws", "s1"),
        )
        .unwrap();

        assert_eq!(overview["session"]["machine"]["name"], json!("mac"));
    }

    // The PC adds both after the copy was taken, so the copy holds neither.
    #[test]
    fn when_its_overview_is_read_then_the_machine_instructions_are_the_macs_from_this_machine() {
        let seeded = with_a_copy_of_the_mac();
        add_machine_instruction(&seeded, MAC, "On the Mac, run the script.");
        add_machine_instruction(&seeded, PC, "On the PC, run the other script.");

        let overview = commands::session_overview(&seeded.state, Some(MAC), "ws", "s1").unwrap();

        assert_eq!(
            texts(&overview["instructions"]["machine"]),
            ["On the Mac, run the script."]
        );
    }
}

mod given_registered_harnesses {
    use super::*;

    #[test]
    fn when_none_is_registered_then_the_built_in_ones_are_listed() {
        let seeded = seeded();

        let listed = commands::harnesses(&seeded.state).unwrap();

        let ids: Vec<&str> = listed["harnesses"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            [
                "claude-code",
                "codex",
                "antigravity",
                "grok-build",
                "t3-code"
            ]
        );
    }

    #[test]
    fn when_this_machine_registers_one_then_it_is_listed_with_no_machine() {
        let seeded = seeded();
        register(seeded.dir.path(), "pi", "Pi");

        let listed = commands::harnesses(&seeded.state).unwrap();

        assert_eq!(
            listed["harnesses"][5],
            json!({"id": "pi", "name": "Pi", "built_in": false, "machine": null})
        );
    }

    #[test]
    fn when_only_the_macs_copy_registers_one_then_it_is_listed_as_the_macs() {
        let seeded = with_a_copy_of_the_mac();
        register(
            &orcnotes::copies::copy_dir(seeded.dir.path(), MAC),
            "pi",
            "Pi",
        );

        let listed = commands::harnesses(&seeded.state).unwrap();

        assert_eq!(
            listed["harnesses"][5],
            json!({"id": "pi", "name": "Pi", "built_in": false, "machine": {"id": MAC, "name": "mac"}})
        );
    }

    // This machine kept Pi from a third machine after the Mac registered it.
    #[test]
    fn when_a_kept_registration_and_the_macs_copy_hold_one_id_then_the_earliest_ones_name_is_listed()
     {
        let seeded = with_a_copy_of_the_mac();
        registration(
            seeded.dir.path(),
            "pi",
            "Pi later",
            "2026-12-10T10:00:00.000Z",
            Some("0193a1b2-0000-7000-8000-0000000000cc"),
        );
        registration(
            &orcnotes::copies::copy_dir(seeded.dir.path(), MAC),
            "pi",
            "Pi first",
            "2026-12-01T10:00:00.000Z",
            None,
        );

        let listed = commands::harnesses(&seeded.state).unwrap();

        assert_eq!(listed["harnesses"][5]["name"], "Pi first");
    }

    #[test]
    fn when_both_register_the_same_id_then_this_machines_one_is_listed_once() {
        let seeded = with_a_copy_of_the_mac();
        register(seeded.dir.path(), "pi", "Pi here");
        register(
            &orcnotes::copies::copy_dir(seeded.dir.path(), MAC),
            "pi",
            "Pi there",
        );

        let listed = commands::harnesses(&seeded.state).unwrap();

        let pis: Vec<&Value> = listed["harnesses"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|h| h["id"] == "pi")
            .collect();
        assert_eq!(
            pis,
            [&json!({"id": "pi", "name": "Pi here", "built_in": false, "machine": null})]
        );
    }
}
