//! Registered harnesses across machines (ADR 0026; session-overview-harness
//! FR-002, FR-010 to FR-014, AC-002, AC-005): two data folders as the Mac and
//! the PC on one in-process sync service, each with a claude-code session
//! `s1` in its workspace `repo`.

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

/// Connects `env` to `service` as `name`, sharing its workspace.
fn connect(service: &SyncService, env: &Env, name: &str) {
    let (_, token) = service.add_machine(name);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env.ok(&["sync", "now"]);
}

/// A machine named `name` with the session `s1`, connected to `service`.
fn connected(service: &SyncService, name: &str) -> Env {
    let env = Env::with_session();
    connect(service, &env, name);
    env
}

/// Sends `from`'s work and brings it into `to`'s copy; `to`'s next command
/// keeps its registrations.
fn sync(from: &Env, to: &Env) {
    from.ok(&["sync", "now"]);
    to.ok(&["sync", "now"]);
}

/// `env`'s harness `id`, from `harness list`.
fn listed(env: &Env, id: &str) -> Value {
    let list = env.json(&["harness", "list"]);
    list["data"]["harnesses"]
        .as_array()
        .unwrap()
        .iter()
        .find(|harness| harness["id"] == id)
        .cloned()
        .unwrap_or(Value::Null)
}

/// The harness of the session `name` in the Mac's workspace `repo`, as
/// `env`'s copy of the Mac holds it.
fn copied_harness(env: &Env, name: &str) -> Value {
    let shown = env
        .run_with(
            &env.outside(),
            &[
                "--json",
                "session",
                "show",
                name,
                "--workspace",
                "repo",
                "--machine",
                "mac",
            ],
            &[],
        )
        .json();
    shown["data"]["session"]["harness"].clone()
}

/// The Mac and the PC, connected in that order, the Mac having registered
/// `pi` as Pi and synced it to the PC.
fn registered_on_the_mac() -> (SyncService, Env, Env) {
    let service = SyncService::start();
    let mac = connected(&service, "mac");
    let pc = connected(&service, "pc");
    mac.ok(&["sync", "status"]);
    mac.ok(&["harness", "add", "pi", "--name", "Pi"]);
    sync(&mac, &pc);
    (service, mac, pc)
}

mod given_the_mac_registered_a_harness_and_synced {
    use super::*;

    #[test]
    fn when_the_pc_lists_harnesses_then_it_names_the_mac_as_where_it_came_from() {
        let (_service, _mac, pc) = registered_on_the_mac();

        let pi = listed(&pc, "pi");

        assert_eq!(pi["machine"]["name"], "mac", "{pi}");
    }

    #[test]
    fn when_the_pc_lists_harnesses_then_it_shows_its_display_name() {
        let (_service, _mac, pc) = registered_on_the_mac();

        let pi = listed(&pc, "pi");

        assert_eq!(pi["name"], "Pi", "{pi}");
    }

    #[test]
    fn when_the_pc_starts_a_session_in_it_then_it_records_that_harness() {
        let (_service, _mac, pc) = registered_on_the_mac();

        let started = pc.json(&["session", "start", "s2", "--harness", "pi"]);

        assert_eq!(started["data"]["session"]["harness"], "pi", "{started}");
    }

    #[test]
    fn when_the_pc_adds_a_harness_instruction_for_it_then_it_is_added() {
        let (_service, _mac, pc) = registered_on_the_mac();

        let added = pc.json(&[
            "instructions",
            "add",
            "Read the notes.",
            "--layer",
            "harness",
            "--harness",
            "pi",
            "--cadence",
            "start",
        ]);

        assert_eq!(added["ok"], true, "{added}");
    }

    #[test]
    fn when_the_pc_registers_it_with_another_name_then_it_is_refused_as_existing() {
        let (_service, _mac, pc) = registered_on_the_mac();

        let envelope = pc.json(&["harness", "add", "pi", "--name", "Pi Agent"]);

        assert_eq!(envelope["error"]["code"], "HARNESS_EXISTS");
    }

    #[test]
    fn when_the_mac_starts_a_session_in_it_then_the_pcs_copy_replays_it() {
        let (_service, mac, pc) = registered_on_the_mac();
        mac.ok(&["session", "start", "s2", "--harness", "pi"]);

        sync(&mac, &pc);

        assert_eq!(copied_harness(&pc, "s2"), "pi");
    }

    #[test]
    fn when_the_mac_resumes_a_session_in_it_then_the_pcs_copy_records_the_move() {
        let (_service, mac, pc) = registered_on_the_mac();
        mac.ok(&["session", "resume", "s1", "--harness", "pi"]);

        sync(&mac, &pc);

        assert_eq!(copied_harness(&pc, "s1"), "pi");
    }
}

// 0.10.0 and older let a machine register Antigravity and Grok Build, which
// this version builds in. Their registrations still arrive, under whatever
// name the machine gave (harness-agent-skills FR-008, AC-011).
mod given_an_older_version_on_the_mac_registered_a_harness_built_in_now {
    use super::*;
    use orcnotes::copies::{self, Relayed};

    /// Each registration such a machine may have sent.
    const REGISTERED: [(&str, &str); 4] = [
        ("antigravity", "Antigravity"),
        ("antigravity", "Google Antigravity"),
        ("grok-build", "Grok Build"),
        ("grok-build", "Cursor"),
    ];

    /// The Mac's ID, and what it recorded: `id` registered as `name`, then
    /// the session `s2` started in it. This version refuses to register
    /// either, so the Mac registers `pi`, and its operations then name `id`.
    fn recorded(id: &str, name: &str) -> (SyncService, String, Vec<Relayed>) {
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        let mac = Env::with_session();
        let url = service.url();
        mac.ok(&[
            "sync",
            "connect",
            &url,
            "--token",
            &token,
            "--share-workspaces",
        ]);
        mac.ok(&["harness", "add", "pi", "--name", "Pi"]);
        mac.ok(&["session", "start", "s2", "--harness", "pi"]);
        let operations = support::recorded_operations(&mac)
            .into_iter()
            .map(|mut operation| {
                let mut envelope = serde_json::to_value(&operation.envelope).unwrap();
                rename(&mut envelope, id, name);
                operation.envelope = serde_json::from_value(envelope).unwrap();
                operation
            })
            .collect();
        (service, uid, operations)
    }

    /// Replaces `pi` and Pi anywhere in `value`.
    fn rename(value: &mut Value, id: &str, name: &str) {
        match value {
            Value::String(text) if text == "pi" => *text = id.to_owned(),
            Value::String(text) if text == "Pi" => *text = name.to_owned(),
            Value::Array(items) => items.iter_mut().for_each(|item| rename(item, id, name)),
            Value::Object(fields) => fields
                .values_mut()
                .for_each(|field| rename(field, id, name)),
            _ => {}
        }
    }

    #[test]
    fn when_the_pc_receives_it_then_its_copy_goes_on_to_the_session_after_it() {
        for (id, name) in REGISTERED {
            let (_service, mac, operations) = recorded(id, name);
            let pc = support::machine_with_copy(&operations);

            let copy = copies::copy_dir(&pc.data, &mac).join("orcnotes.db");
            let harness: String = rusqlite::Connection::open(copy)
                .unwrap()
                .query_row(
                    "SELECT harness FROM sessions WHERE name = 's2'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(harness, id, "registered as {name}");
        }
    }

    #[test]
    fn when_the_pc_lists_harnesses_then_it_is_listed_once_as_built_in() {
        for (id, name) in REGISTERED {
            let service = SyncService::start();
            let pc = connected(&service, "pc");
            let mac = Env::with_session();
            mac.ok(&["harness", "add", "pi", "--name", "Pi"]);
            mac.sql(&format!(
                "UPDATE harnesses SET slug = '{id}', name = '{name}';"
            ));
            connect(&service, &mac, "mac");
            pc.ok(&["sync", "now"]);

            let list = pc.json(&["harness", "list"]);

            let found: Vec<&Value> = list["data"]["harnesses"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|harness| harness["id"] == id)
                .collect();
            assert!(
                found.len() == 1 && found[0]["built_in"] == true,
                "registered as {name}: {list}"
            );
        }
    }
}

mod given_the_mac_registered_a_harness_before_it_connected {
    use super::*;

    #[test]
    fn when_the_pc_receives_its_share_then_it_accepts_the_harness() {
        let service = SyncService::start();
        let pc = connected(&service, "pc");
        let mac = Env::with_session();
        mac.ok(&["harness", "add", "pi", "--name", "Pi"]);
        connect(&service, &mac, "mac");

        pc.ok(&["sync", "now"]);

        let started = pc.json(&["session", "start", "s2", "--harness", "pi"]);
        assert_eq!(started["data"]["session"]["harness"], "pi", "{started}");
    }
}

/// A `session.resume` an older build recorded carries no harness; its
/// replay keeps the session's (FR-002, AC-002).
mod given_the_mac_recorded_a_resume_without_a_harness {
    use super::*;

    #[test]
    fn when_the_pcs_copy_replays_it_then_the_session_keeps_its_harness() {
        let service = SyncService::start();
        let mac = connected(&service, "mac");
        let pc = connected(&service, "pc");
        mac.ok(&["session", "resume", "s1", "--harness", "codex"]);
        mac.ok(&["sync", "now"]);
        // As a build writes a resume given no harness: `null` in its
        // arguments, so its replay can't move the session to codex. Every
        // build since 0.4.0 writes the field, so removing it would make an
        // operation no build reads (sync-service FR-021).
        service.execute(
            "UPDATE operations SET envelope = json_set(envelope, '$.body.harness', json('null'))
              WHERE kind = 'session.resume'",
        );

        pc.ok(&["sync", "now"]);

        assert_eq!(copied_harness(&pc, "s1"), "claude-code");
    }
}

/// Replay checks only that a harness is well formed (FR-012): the machine
/// that wrote the operation checked that it was registered there.
mod given_the_mac_started_a_session_in_a_harness_the_pc_never_received {
    use super::*;

    #[test]
    fn when_the_pcs_copy_replays_it_then_it_records_that_harness() {
        let service = SyncService::start();
        let mac = connected(&service, "mac");
        let pc = connected(&service, "pc");
        mac.ok(&["session", "start", "s2", "--harness", "codex"]);
        mac.ok(&["sync", "now"]);
        // As though the Mac kept the harness from a third machine, whose
        // registration the PC's copy of the Mac never replays.
        service.execute(
            "UPDATE operations SET envelope = json_set(envelope, '$.body.harness', 'kept-agent')
              WHERE kind = 'session.start' AND envelope LIKE '%\"s2\"%'",
        );

        pc.ok(&["sync", "now"]);

        assert_eq!(copied_harness(&pc, "s2"), "kept-agent");
    }
}

/// The PC registered `pc-agent`, and the Mac kept it and added a harness
/// instruction for it; the PC lists the Mac's instructions from its copy
/// (review round 1 of #205).
mod given_the_mac_has_an_instruction_for_a_harness_the_pc_registered {
    use super::*;

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = connected(&service, "mac");
        let pc = connected(&service, "pc");
        mac.ok(&["sync", "status"]);
        pc.ok(&["harness", "add", "pc-agent", "--name", "PC Agent"]);
        sync(&pc, &mac);
        mac.ok(&[
            "instructions",
            "add",
            "Read the PC's notes.",
            "--layer",
            "harness",
            "--harness",
            "pc-agent",
            "--cadence",
            "start",
        ]);
        sync(&mac, &pc);
        (service, mac, pc)
    }

    /// `env`'s `instructions list --harness <harness>` of the Mac's copy.
    fn list_on_the_mac(env: &Env, harness: &str) -> Value {
        env.run_with(
            &env.outside(),
            &[
                "--json",
                "instructions",
                "list",
                "--harness",
                harness,
                "--workspace",
                "repo",
                "--machine",
                "mac",
            ],
            &[],
        )
        .json()
    }

    #[test]
    fn when_the_pc_lists_them_for_that_harness_then_it_lists_the_macs_instruction() {
        let (_service, _mac, pc) = setup();

        let listed = list_on_the_mac(&pc, "pc-agent");

        assert!(
            listed["data"]["instructions"]
                .as_array()
                .is_some_and(|found| found
                    .iter()
                    .any(|instruction| instruction["text"] == "Read the PC's notes.")),
            "{listed}"
        );
    }

    #[test]
    fn when_the_pc_lists_them_for_a_harness_no_machine_knows_and_follows_the_advice_then_the_retry_lists_them()
     {
        let (_service, _mac, pc) = setup();
        let refused = list_on_the_mac(&pc, "new-agent");
        assert_eq!(refused["error"]["code"], "HARNESS_UNKNOWN", "{refused}");

        pc.ok(&["harness", "add", "new-agent", "--name", "New Agent"]);

        let retried = list_on_the_mac(&pc, "new-agent");
        assert_eq!(retried["ok"], true, "{retried}");
    }
}
