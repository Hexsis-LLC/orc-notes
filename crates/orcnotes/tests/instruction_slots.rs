//! Global, harness, and machine instructions numbered by machine slot
//! (sync-service phase 5, FR-035; the owner's "Number by machine slot").

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

/// A machine named `name` with one global instruction from before it
/// connected, connected to `service` and sharing everything.
fn connected(service: &SyncService, name: &str) -> Env {
    let (_, token) = service.add_machine(name);
    let env = Env::with_session();
    env.ok(&[
        "instructions",
        "add",
        "Run the linter before pushing.",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env
}

fn global_ids(env: &Env) -> Vec<String> {
    let listed = env.json(&["instructions", "list", "--layer", "global"]);
    listed["data"]["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|instruction| instruction["id"].as_str().unwrap().to_owned())
        .collect()
}

/// The Mac connects in slot 1, then the PC in slot 2; each had a global
/// instruction numbered the same way before connecting.
fn setup() -> (SyncService, Env, Env) {
    let service = SyncService::start();
    let mac = connected(&service, "mac");
    let pc = connected(&service, "pc");
    (service, mac, pc)
}

mod given_two_machines_with_global_instructions {
    use super::*;

    #[test]
    fn when_each_runs_a_command_then_their_numbers_differ() {
        let (_service, mac, pc) = setup();

        let (on_mac, on_pc) = (global_ids(&mac), global_ids(&pc));

        assert!(
            on_mac.iter().all(|id| !on_pc.contains(id)),
            "{on_mac:?} {on_pc:?}"
        );
    }

    #[test]
    fn when_the_pc_runs_a_command_then_its_number_ends_in_its_slot_and_0() {
        let (_service, _mac, pc) = setup();

        let ids = global_ids(&pc);

        assert!(ids.iter().all(|id| id.ends_with("20")), "{ids:?}");
    }

    #[test]
    fn when_the_mac_runs_a_command_then_its_number_ends_in_its_slot_and_0() {
        let (_service, mac, _pc) = setup();

        let ids = global_ids(&mac);

        assert!(ids.iter().all(|id| id.ends_with("10")), "{ids:?}");
    }

    #[test]
    fn when_the_pc_adds_a_global_instruction_then_it_ends_in_its_slot_and_0() {
        let (_service, _mac, pc) = setup();
        global_ids(&pc);

        let added = pc.json(&[
            "instructions",
            "add",
            "Close stale sessions.",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);

        assert!(
            added["data"]["instruction"]["id"]
                .as_str()
                .unwrap()
                .ends_with("20"),
            "{added}"
        );
    }
}

mod given_the_pc_moved_its_instruction_to_its_slot {
    use super::*;

    /// The PC's instruction's number before the move, read while it still
    /// holds it, and the PC after its first command.
    fn setup_moved() -> (SyncService, Env, String, Value) {
        let service = SyncService::start();
        let _mac = connected(&service, "mac");
        let (_, token) = service.add_machine("pc");
        let pc = Env::with_session();
        pc.ok(&[
            "instructions",
            "add",
            "Run the linter before pushing.",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        pc.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        let before = {
            let mut store = orcnotes_core::Store::open(&pc.data).unwrap();
            store
                .read(|tx| {
                    Ok(tx.query_row(
                        "SELECT 'i' || number FROM instructions WHERE workspace_id IS NULL",
                        [],
                        |row| row.get::<_, String>(0),
                    )?)
                })
                .unwrap()
        };
        let first = pc.json(&["instructions", "list", "--layer", "global"]);
        (service, pc, before, first)
    }

    #[test]
    fn when_its_first_command_runs_then_a_notice_names_the_move() {
        let (_service, _pc, before, first) = setup_moved();

        let notices = first["notices"].to_string();

        assert!(notices.contains(&format!("{before} is now")), "{notices}");
    }

    #[test]
    fn when_its_next_command_runs_then_no_notice_names_a_move() {
        let (_service, pc, _, _) = setup_moved();

        let next = pc.json(&["instructions", "list", "--layer", "global"]);

        assert!(!next["notices"].to_string().contains("is now"), "{next}");
    }

    #[test]
    fn when_the_old_number_is_used_then_it_is_refused_with_the_new_one() {
        let (_service, pc, before, _) = setup_moved();
        let now = global_ids(&pc)[0].clone();

        let refused = pc.json(&["instructions", "edit", &before, "--text", "Lint first."]);

        assert_eq!(
            (
                &refused["error"]["code"],
                &refused["error"]["details"]["now"]
            ),
            (&"INSTRUCTION_RENUMBERED".into(), &Value::String(now))
        );
    }

    #[test]
    fn when_it_moved_then_the_database_was_backed_up_first() {
        let (_service, pc, _, _) = setup_moved();

        let backups = std::fs::read_dir(&pc.data)
            .unwrap()
            .flatten()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .contains("backup-slot-numbers")
            })
            .count();

        assert_eq!(backups, 1);
    }

    #[test]
    fn when_it_moved_then_a_fresh_machine_share_waits_to_be_sent() {
        let (_service, pc, _, _) = setup_moved();

        let mut store = orcnotes_core::Store::open(&pc.data).unwrap();
        let kinds: Vec<String> = store
            .read(orcnotes_core::sync::outbox::all)
            .unwrap()
            .into_iter()
            .map(|envelope| envelope.operation.kind().to_owned())
            .collect();

        assert_eq!(
            kinds
                .iter()
                .filter(|kind| *kind == "machine.snapshot")
                .count(),
            2,
            "{kinds:?}"
        );
    }
}

#[test]
fn given_a_connected_machine_when_it_adds_an_instruction_then_its_operation_is_at_body_version_2() {
    let (_service, mac, _pc) = setup();

    mac.ok(&[
        "instructions",
        "add",
        "Close stale sessions.",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);

    let mut store = orcnotes_core::Store::open(&mac.data).unwrap();
    let last = store
        .read(orcnotes_core::sync::outbox::all)
        .unwrap()
        .into_iter()
        .rfind(|envelope| envelope.operation.kind() == "instructions.add")
        .unwrap();
    let body = serde_json::to_value(&last).unwrap();
    assert_eq!(body["body"]["v"], 2);
}

#[test]
fn given_a_machine_that_isnt_connected_when_it_adds_global_instructions_then_they_number_as_before()
{
    let env = Env::with_session();

    env.ok(&[
        "instructions",
        "add",
        "Run the linter before pushing.",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);

    let ids = global_ids(&env);
    assert!(ids.iter().all(|id| !id.ends_with("10")), "{ids:?}");
}
