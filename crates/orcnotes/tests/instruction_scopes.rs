//! Global, harness, machine, and machine-and-harness instructions across two
//! machines (sync-service phase 5, FR-032 to FR-036, AC-029, AC-030): two
//! data folders as the Mac and the PC on one sync service, each with a
//! claude-code session `s1`, and the PC with a codex session `s2` too.

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

/// A machine named `name`, connected to `service`, sharing its workspace,
/// with the claude-code session `s1`.
fn connected(service: &SyncService, name: &str) -> Env {
    let (_, token) = service.add_machine(name);
    let env = Env::with_session();
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env.ok(&["sync", "now"]);
    env
}

/// The Mac and the PC, connected in that order; the PC also has the codex
/// session `s2`.
fn setup() -> (SyncService, Env, Env) {
    let service = SyncService::start();
    let mac = connected(&service, "mac");
    let pc = connected(&service, "pc");
    // The Mac learns of the PC when it next asks the service for its
    // machines.
    mac.ok(&["sync", "status"]);
    pc.ok(&["session", "start", "s2", "--harness", "codex"]);
    pc.ack_pending("s2");
    (service, mac, pc)
}

/// Adds an instruction on `env` with `args` after its text, and returns its
/// ID.
fn add(env: &Env, text: &str, args: &[&str]) -> String {
    let mut all = vec!["instructions", "add", text, "--cadence", "start"];
    all.extend_from_slice(args);
    let added = env.json(&all);
    assert_eq!(added["ok"], true, "{added}");
    added["data"]["instruction"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Sends `from`'s work and brings it into `to`'s copy; `to`'s next command
/// keeps its instructions.
fn sync(from: &Env, to: &Env) {
    from.ok(&["sync", "now"]);
    to.ok(&["sync", "now"]);
}

/// The texts of the instructions that apply to `session` on `env`.
fn applying(env: &Env, session: &str) -> Vec<String> {
    let view = env.json(&["instructions", "--session", session]);
    ["global", "harness", "machine", "workspace"]
        .iter()
        .flat_map(|group| view["data"][group].as_array().cloned().unwrap_or_default())
        .map(|instruction| instruction["text"].as_str().unwrap().to_owned())
        .collect()
}

/// `env`'s instruction `id`, from `instructions list`.
fn listed(env: &Env, id: &str) -> Value {
    let list = env.json(&["instructions", "list"]);
    list["data"]["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|instruction| instruction["id"] == id)
        .cloned()
        .unwrap_or(Value::Null)
}

mod given_the_mac_adds_an_instruction_of_each_scope {
    use super::*;

    const GLOBAL: &str = "Everywhere, every harness.";
    const HARNESS: &str = "Everywhere, in claude-code.";
    const MACHINE: &str = "On the PC, every harness.";
    const MACHINE_HARNESS: &str = "On the PC, in codex.";
    const MAC_ONLY: &str = "On the Mac, every harness.";

    fn setup_scopes() -> (SyncService, Env, Env) {
        let (service, mac, pc) = setup();
        add(&mac, GLOBAL, &["--layer", "global"]);
        add(
            &mac,
            HARNESS,
            &["--layer", "harness", "--harness", "claude-code"],
        );
        add(&mac, MACHINE, &["--layer", "machine", "--machine", "pc"]);
        add(
            &mac,
            MACHINE_HARNESS,
            &[
                "--layer",
                "harness",
                "--harness",
                "codex",
                "--machine",
                "pc",
            ],
        );
        add(&mac, MAC_ONLY, &["--layer", "machine", "--machine", "mac"]);
        sync(&mac, &pc);
        (service, mac, pc)
    }

    fn scoped(texts: &[String]) -> Vec<&str> {
        let mut found: Vec<&str> = [GLOBAL, HARNESS, MACHINE, MACHINE_HARNESS, MAC_ONLY]
            .into_iter()
            .filter(|text| texts.iter().any(|applying| applying == text))
            .collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn when_the_pcs_claude_code_session_reads_its_instructions_then_the_global_harness_and_pc_ones_apply()
     {
        let (_service, _mac, pc) = setup_scopes();

        let texts = applying(&pc, "s1");

        assert_eq!(scoped(&texts), {
            let mut expected = vec![GLOBAL, HARNESS, MACHINE];
            expected.sort_unstable();
            expected
        });
    }

    #[test]
    fn when_the_pcs_codex_session_reads_its_instructions_then_the_global_pc_and_pc_codex_ones_apply()
     {
        let (_service, _mac, pc) = setup_scopes();

        let texts = applying(&pc, "s2");

        assert_eq!(scoped(&texts), {
            let mut expected = vec![GLOBAL, MACHINE, MACHINE_HARNESS];
            expected.sort_unstable();
            expected
        });
    }

    #[test]
    fn when_the_macs_claude_code_session_reads_its_instructions_then_the_global_harness_and_mac_ones_apply()
     {
        let (_service, mac, _pc) = setup_scopes();

        let texts = applying(&mac, "s1");

        assert_eq!(scoped(&texts), {
            let mut expected = vec![GLOBAL, HARNESS, MAC_ONLY];
            expected.sort_unstable();
            expected
        });
    }
}

mod given_a_machine_instruction_the_mac_scoped_to_the_pc {
    use super::*;

    fn setup_shared() -> (SyncService, Env, Env, String) {
        let (service, mac, pc) = setup();
        let id = add(
            &mac,
            "Check the PC's disk.",
            &["--layer", "machine", "--machine", "pc"],
        );
        sync(&mac, &pc);
        (service, mac, pc, id)
    }

    // The orchestrator's round trip: it travels through the PC's share of
    // the Mac and shows as `machine` there.
    #[test]
    fn when_the_pc_lists_it_then_its_scope_is_the_machine_pc() {
        let (_service, _mac, pc, id) = setup_shared();

        let found = listed(&pc, &id);

        assert_eq!(
            (
                &found["layer"],
                &found["scope"]["layer"],
                &found["scope"]["machine"]["name"]
            ),
            (&"machine".into(), &"machine".into(), &"pc".into())
        );
    }

    #[test]
    fn when_the_pc_lists_it_then_its_owner_is_the_mac() {
        let (_service, _mac, pc, id) = setup_shared();

        let found = listed(&pc, &id);

        assert_eq!(found["owner"]["name"], "mac");
    }

    #[test]
    fn when_the_pc_reads_the_macs_copy_then_the_copy_holds_it_as_machine() {
        let (_service, _mac, pc, id) = setup_shared();

        let listed = pc.json(&["instructions", "list", "--all-machines"]);

        let global = listed["data"]["other_machines"][0]["instructions"]["global"]
            .as_array()
            .unwrap()
            .clone();
        let found = global
            .iter()
            .find(|view| view["id"] == id.as_str())
            .unwrap();
        assert_eq!(found["scope"]["layer"], "machine");
    }

    #[test]
    fn when_the_pc_edits_it_then_it_is_refused_as_on_another_machine() {
        let (_service, _mac, pc, id) = setup_shared();

        let refused = pc.json(&["instructions", "edit", &id, "--text", "Check it twice."]);

        assert_eq!(refused["error"]["code"], "INSTRUCTION_ON_OTHER_MACHINE");
    }

    #[test]
    fn when_the_pc_removes_it_then_it_is_refused_as_on_another_machine() {
        let (_service, _mac, pc, id) = setup_shared();

        let refused = pc.json(&["instructions", "remove", &id, "--reason", "Not needed."]);

        assert_eq!(refused["error"]["code"], "INSTRUCTION_ON_OTHER_MACHINE");
    }

    #[test]
    fn when_the_pc_edits_it_then_the_refusal_names_the_mac() {
        let (_service, _mac, pc, id) = setup_shared();

        let refused = pc.json(&["instructions", "edit", &id, "--text", "Check it twice."]);

        assert_eq!(refused["error"]["details"]["machine"]["name"], "mac");
    }

    #[test]
    fn when_the_mac_lets_it_apply_on_any_machine_then_the_pc_sees_it_as_global() {
        let (_service, mac, pc, id) = setup_shared();

        mac.ok(&["instructions", "edit", &id, "--any-machine"]);
        sync(&mac, &pc);

        assert_eq!(listed(&pc, &id)["layer"], "global");
    }
}

mod given_a_global_instruction_on_the_mac {
    use super::*;

    fn setup_global() -> (SyncService, Env, Env, String) {
        let (service, mac, pc) = setup();
        let id = add(&mac, "Lint first.", &["--layer", "global"]);
        (service, mac, pc, id)
    }

    #[test]
    fn when_the_mac_keeps_it_to_itself_then_its_layer_is_machine() {
        let (_service, mac, _pc, id) = setup_global();

        let edited = mac.json(&["instructions", "edit", &id, "--machine", "mac"]);

        assert_eq!(
            (
                &edited["data"]["instruction"]["layer"],
                &edited["data"]["instruction"]["scope"]["machine"]["name"]
            ),
            (&"machine".into(), &"mac".into())
        );
    }

    #[test]
    fn when_the_mac_keeps_it_to_itself_then_it_no_longer_applies_on_the_pc() {
        let (_service, mac, pc, id) = setup_global();
        mac.ok(&["instructions", "edit", &id, "--machine", "mac"]);

        sync(&mac, &pc);

        assert!(!applying(&pc, "s1").contains(&"Lint first.".to_owned()));
    }

    #[test]
    fn when_it_is_edited_with_both_machine_and_any_machine_then_it_is_refused_as_invalid_input() {
        let (_service, mac, _pc, id) = setup_global();

        let refused = mac.json(&[
            "instructions",
            "edit",
            &id,
            "--machine",
            "mac",
            "--any-machine",
        ]);

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_the_pc_shows_its_instructions_as_text_then_it_names_every_machine_and_the_mac() {
        let (_service, mac, pc, _id) = setup_global();
        sync(&mac, &pc);

        let text = pc.ok(&["instructions", "--session", "s1"]).stdout;

        assert!(
            text.contains("[global · every machine · from mac, start] Lint first."),
            "{text}"
        );
    }
}

mod given_the_macs_instruction_pending_in_a_new_pc_session {
    use super::*;

    /// The Mac's start instruction, kept on the PC, then pending in the
    /// PC's new session `s3`.
    fn setup_pending() -> (SyncService, Env, Env, String) {
        let (service, mac, pc) = setup();
        let id = add(&mac, "Read the plan.", &["--layer", "global"]);
        sync(&mac, &pc);
        pc.ok(&["session", "start", "s3", "--harness", "claude-code"]);
        (service, mac, pc, id)
    }

    fn pending_ids(env: &Env, session: &str) -> Vec<String> {
        let listed = env.json(&["instructions", "pending", "--session", session]);
        listed["data"]["pending_instructions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pending| pending["id"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn when_the_session_starts_then_it_is_pending_there() {
        let (_service, _mac, pc, id) = setup_pending();

        assert!(pending_ids(&pc, "s3").contains(&id));
    }

    #[test]
    fn when_the_pc_acknowledges_it_then_it_is_no_longer_pending_there() {
        let (_service, _mac, pc, id) = setup_pending();

        pc.ok(&["instructions", "ack", &id, "--session", "s3"]);

        assert!(!pending_ids(&pc, "s3").contains(&id));
    }

    #[test]
    fn when_the_mac_edits_it_then_the_pc_says_so_in_a_notice() {
        let (_service, mac, pc, id) = setup_pending();
        mac.ok(&[
            "instructions",
            "edit",
            &id,
            "--text",
            "Read the whole plan.",
        ]);
        sync(&mac, &pc);

        let next = pc.json(&["instructions", "pending", "--session", "s3"]);

        assert!(
            next["notices"]
                .to_string()
                .contains(&format!("mac changed {id}")),
            "{next}"
        );
    }

    #[test]
    fn when_the_mac_edits_it_then_it_stays_pending_on_the_pc() {
        let (_service, mac, pc, id) = setup_pending();
        mac.ok(&[
            "instructions",
            "edit",
            &id,
            "--text",
            "Read the whole plan.",
        ]);

        sync(&mac, &pc);

        assert!(pending_ids(&pc, "s3").contains(&id));
    }

    #[test]
    fn when_the_mac_removes_it_then_the_pc_says_so_in_a_notice() {
        let (_service, mac, pc, id) = setup_pending();
        mac.ok(&["instructions", "remove", &id, "--reason", "Plans moved."]);
        sync(&mac, &pc);

        let next = pc.json(&["instructions", "pending", "--session", "s3"]);

        assert!(
            next["notices"]
                .to_string()
                .contains(&format!("mac removed {id}")),
            "{next}"
        );
    }

    #[test]
    fn when_the_mac_removes_it_then_it_is_no_longer_pending_on_the_pc() {
        let (_service, mac, pc, id) = setup_pending();
        mac.ok(&["instructions", "remove", &id, "--reason", "Plans moved."]);

        sync(&mac, &pc);

        assert!(!pending_ids(&pc, "s3").contains(&id));
    }
}

#[test]
fn given_an_every_2_instruction_from_the_mac_when_the_pcs_s1_writes_twice_then_it_is_pending_in_s1_and_not_in_s2()
 {
    let (_service, mac, pc) = setup();
    let mut all = vec!["instructions", "add", "Commit often.", "--layer", "global"];
    all.extend_from_slice(&["--cadence", "every:2"]);
    let id = mac.json(&all)["data"]["instruction"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    sync(&mac, &pc);

    for title in ["One", "Two"] {
        pc.write(&["fog", "add", title]);
    }

    let pending = |session: &str| {
        pc.json(&["instructions", "pending", "--session", session])["data"]["pending_instructions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|pending| pending["id"] == id.as_str())
    };
    assert_eq!((pending("s1"), pending("s2")), (true, false));
}

mod given_flags_an_instruction_scope_refuses {
    use super::*;

    #[test]
    fn when_a_global_instruction_names_a_machine_then_it_is_refused_as_invalid_input() {
        let (_service, mac, _pc) = setup();

        let refused = mac.json(&[
            "instructions",
            "add",
            "X.",
            "--cadence",
            "start",
            "--layer",
            "global",
            "--machine",
            "pc",
        ]);

        assert_eq!(refused["error"]["code"], "INVALID_INPUT", "{refused}");
    }

    #[test]
    fn when_a_workspace_instruction_names_a_machine_then_it_is_refused_as_invalid_input() {
        let (_service, mac, _pc) = setup();

        let refused = mac.json(&[
            "instructions",
            "add",
            "X.",
            "--cadence",
            "start",
            "--layer",
            "workspace",
            "--machine",
            "pc",
        ]);

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_a_machine_instruction_names_no_machine_then_it_is_refused_as_invalid_input() {
        let (_service, mac, _pc) = setup();

        let refused = mac.json(&[
            "instructions",
            "add",
            "X.",
            "--cadence",
            "start",
            "--layer",
            "machine",
        ]);

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_it_names_a_machine_the_service_never_listed_then_it_is_refused_as_machine_unknown() {
        let (_service, mac, _pc) = setup();

        let refused = mac.json(&[
            "instructions",
            "add",
            "X.",
            "--cadence",
            "start",
            "--layer",
            "machine",
            "--machine",
            "laptop",
        ]);

        assert_eq!(refused["error"]["code"], "MACHINE_UNKNOWN");
    }

    #[test]
    fn when_a_machine_that_isnt_connected_names_a_machine_then_it_is_refused_as_not_connected() {
        let env = Env::with_session();

        let refused = env.json(&[
            "instructions",
            "add",
            "X.",
            "--cadence",
            "start",
            "--layer",
            "machine",
            "--machine",
            "pc",
        ]);

        assert_eq!(refused["error"]["code"], "SYNC_NOT_CONNECTED");
    }
}

mod given_the_macs_instruction_numbered_as_one_of_the_pcs {
    use super::*;

    /// The PC's own global instruction, then the Mac's, which the Mac
    /// numbers as an older Orc Notes would: as the PC's. Simulated by
    /// changing its number in the PC's copy of the Mac before the PC keeps
    /// it.
    fn setup_clash() -> (SyncService, Env, Env, String) {
        let (service, mac, pc) = setup();
        let own = add(&pc, "The PC's own.", &["--layer", "global"]);
        add(
            &mac,
            "The Mac's, numbered as the PC's.",
            &["--layer", "global"],
        );
        sync(&mac, &pc);
        let copies = pc.data.join("sync").join("machines");
        let copy = std::fs::read_dir(&copies)
            .unwrap()
            .flatten()
            .next()
            .unwrap()
            .path();
        let conn = rusqlite::Connection::open(copy.join("orcnotes.db")).unwrap();
        conn.execute(
            "UPDATE instructions SET number = ?1 WHERE text = 'The Mac''s, numbered as the PC''s.'",
            [own.trim_start_matches('i').parse::<i64>().unwrap()],
        )
        .unwrap();
        (service, mac, pc, own)
    }

    #[test]
    fn when_the_pc_reads_its_instructions_then_the_macs_isnt_applied() {
        let (_service, _mac, pc, _own) = setup_clash();

        let texts = applying(&pc, "s1");

        assert!(
            !texts.contains(&"The Mac's, numbered as the PC's.".to_owned()),
            "{texts:?}"
        );
    }

    #[test]
    fn when_the_pc_reads_its_sync_status_then_it_says_to_update_the_mac() {
        let (_service, _mac, pc, own) = setup_clash();
        pc.ok(&["instructions", "list"]);

        let status = pc.json(&["sync", "status"]);

        assert_eq!(
            (
                &status["data"]["held_instructions"][0]["name"],
                &status["data"]["held_instructions"][0]["instructions"][0]
            ),
            (&"mac".into(), &Value::String(own))
        );
    }
}

mod given_a_machine_with_a_global_instruction_that_connects {
    use super::*;

    fn setup_upgrade() -> (SyncService, Env, String) {
        let service = SyncService::start();
        let (_, token) = service.add_machine("mac");
        let env = Env::with_session();
        let id = add(&env, "Lint first.", &["--layer", "global"]);
        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        (service, env, id)
    }

    #[test]
    fn when_its_first_command_runs_then_a_notice_says_its_instructions_now_apply_everywhere() {
        let (_service, env, _) = setup_upgrade();

        let first = env.json(&["instructions", "list"]);

        let notices = first["notices"].to_string();
        assert!(
            notices.contains("now apply on every machine")
                && notices.contains("instructions edit <id> --machine mac"),
            "{notices}"
        );
    }

    #[test]
    fn when_its_first_command_runs_then_the_notice_names_the_instruction_by_its_id_now() {
        let (_service, env, _) = setup_upgrade();

        let first = env.json(&["instructions", "list"]);

        let now = first["data"]["instructions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|found| found["text"] == "Lint first.")
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            first["notices"]
                .to_string()
                .contains(&format!("{now} [global"))
        );
    }

    #[test]
    fn when_its_next_command_runs_then_no_notice_says_so_again() {
        let (_service, env, _) = setup_upgrade();
        env.ok(&["instructions", "list"]);

        let next = env.json(&["instructions", "list"]);

        assert!(
            !next["notices"]
                .to_string()
                .contains("now apply on every machine")
        );
    }
}

// A global instruction added with no session names no workspace and no
// session, which a copy once stopped on.
#[test]
fn given_the_mac_adds_a_global_instruction_with_no_session_when_the_pc_syncs_then_its_copy_of_the_mac_doesnt_stop()
 {
    let (_service, mac, pc) = setup();
    add(&mac, "Lint first.", &["--layer", "global"]);

    sync(&mac, &pc);

    assert_eq!(
        pc.json(&["sync", "status"])["data"]["stopped"],
        serde_json::json!([])
    );
}

/// Review round 1 of #142, H1: the Mac (slot 1) and the PC (slot 2) each
/// had a global start instruction before connecting. The Mac's ends as
/// i10; the PC's moves to i20, leaving a pointer at i10, the number the
/// Mac's holds on the PC. The PC's new session s3 has both pending.
mod given_the_macs_i10_kept_where_the_pc_once_had_its_own_i10 {
    use super::*;

    fn pre_connected(service: &SyncService, name: &str, text: &str) -> Env {
        let (_, token) = service.add_machine(name);
        let env = Env::with_session();
        add(&env, text, &["--layer", "global"]);
        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        env.ok(&["instructions", "list"]);
        env.ok(&["sync", "now"]);
        env
    }

    fn setup_numbers() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = pre_connected(&service, "mac", "The Mac's own.");
        let pc = pre_connected(&service, "pc", "The PC's own.");
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        pc.ok(&["session", "start", "s3", "--harness", "claude-code"]);
        (service, mac, pc)
    }

    /// Acknowledges what's pending in `session` but `kept`.
    fn ack_pending_except(env: &Env, session: &str, kept: &[&str]) {
        let listed = env.json(&["instructions", "pending", "--session", session]);
        for pending in listed["data"]["pending_instructions"].as_array().unwrap() {
            let id = pending["id"].as_str().unwrap();
            if !kept.contains(&id) {
                env.ok(&["instructions", "ack", id, "--session", session]);
            }
        }
    }

    fn id_of(env: &Env, text: &str) -> String {
        env.json(&["instructions", "list"])["data"]["instructions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|found| found["text"] == text)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn then_the_macs_is_i10_and_the_pcs_is_i20_on_the_pc() {
        let (_service, _mac, pc) = setup_numbers();

        assert_eq!(
            (id_of(&pc, "The Mac's own."), id_of(&pc, "The PC's own.")),
            ("i10".to_owned(), "i20".to_owned())
        );
    }

    #[test]
    fn when_s3_acknowledges_i10_then_the_macs_is_no_longer_pending() {
        let (_service, _mac, pc) = setup_numbers();

        let acked = pc.json(&["instructions", "ack", "i10", "--session", "s3"]);

        assert_eq!(
            acked["data"]["acknowledgement"]["instruction"]["text"], "The Mac's own.",
            "{acked}"
        );
    }

    #[test]
    fn when_s3_writes_for_i10_and_i20_then_the_write_succeeds() {
        let (_service, _mac, pc) = setup_numbers();
        ack_pending_except(&pc, "s3", &["i10", "i20"]);

        let written = pc.json(&[
            "fog",
            "add",
            "Is it done?",
            "--session",
            "s3",
            "--for",
            "i10",
            "--for",
            "i20",
        ]);

        assert_eq!(written["ok"], true, "{written}");
    }

    #[test]
    fn when_the_reference_to_i10_names_no_machine_then_it_is_refused_as_ambiguous() {
        let (_service, _mac, pc) = setup_numbers();

        let shown = pc.json(&["show", "orcnotes:///instruction/i10"]);

        assert_eq!(shown["error"]["code"], "REFERENCE_AMBIGUOUS", "{shown}");
    }

    #[test]
    fn when_the_reference_to_i10_names_no_machine_then_the_refusal_names_both() {
        let (_service, _mac, pc) = setup_numbers();

        let shown = pc.json(&["show", "orcnotes:///instruction/i10"]);

        assert_eq!(
            shown["error"]["details"]["references"],
            serde_json::json!([
                "orcnotes://mac@/instruction/i10",
                "orcnotes://pc@/instruction/i20"
            ])
        );
    }

    #[test]
    fn when_the_reference_to_i10_names_the_pc_then_it_answers_with_i20() {
        let (_service, _mac, pc) = setup_numbers();

        let shown = pc.json(&["show", "orcnotes://pc@/instruction/i10"]);

        assert_eq!(
            (&shown["error"]["code"], &shown["error"]["details"]["now"]),
            (&"INSTRUCTION_RENUMBERED".into(), &"i20".into())
        );
    }

    #[test]
    fn when_the_pc_links_i10_then_the_link_names_the_mac() {
        let (_service, _mac, pc) = setup_numbers();

        let linked = pc.json(&["link", "instruction", "i10"]);

        assert_eq!(
            linked["data"]["reference"], "orcnotes://mac@/instruction/i10",
            "{linked}"
        );
    }
}

/// Review round 1 of #142, H2: a session on the PC comes due under the
/// Mac's every:1 instruction, acknowledges it, and carries it out; each
/// machine's copy of the others replays all of that.
mod given_a_pc_session_that_acted_under_the_macs_instruction {
    use super::*;

    fn act_under_the_macs(mac: &Env, pc: &Env) {
        let mut all = vec!["instructions", "add", "Commit often.", "--layer", "global"];
        all.extend_from_slice(&["--cadence", "every:1"]);
        let id = mac.json(&all)["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        sync(mac, pc);
        // It comes due at each write: acknowledged once, carried out once.
        pc.write(&["fog", "add", "One"]);
        pc.ok(&["instructions", "ack", &id, "--session", "s1"]);
        pc.write(&["fog", "add", "Two"]);
        pc.write(&["fog", "add", "Three", "--for", &id]);
        pc.ok(&["sync", "now"]);
    }

    fn stopped(env: &Env) -> Value {
        env.json(&["sync", "status"])["data"]["stopped"].clone()
    }

    #[test]
    fn when_the_mac_fetches_the_pcs_work_then_its_copy_of_the_pc_doesnt_stop() {
        let (_service, mac, pc) = setup();
        act_under_the_macs(&mac, &pc);

        mac.ok(&["sync", "now"]);

        assert_eq!(
            (stopped(&mac), stopped(&pc)),
            (serde_json::json!([]), serde_json::json!([]))
        );
    }

    #[test]
    fn when_the_mac_fetches_the_pcs_work_then_its_copy_holds_the_pcs_fog() {
        let (_service, mac, pc) = setup();
        act_under_the_macs(&mac, &pc);

        mac.ok(&["sync", "now"]);

        let fog = mac.json(&["fog", "list", "--machine", "pc", "--workspace", "repo"]);
        assert_eq!(
            fog["data"]["fog"].as_array().map(Vec::len),
            Some(3),
            "{fog}"
        );
    }

    #[test]
    fn when_the_mac_lists_the_pcs_instructions_then_its_own_isnt_among_them() {
        let (_service, mac, pc) = setup();
        act_under_the_macs(&mac, &pc);
        mac.ok(&["sync", "now"]);

        let listed = mac.json(&["instructions", "list", "--all-machines"]);

        assert!(
            !listed["data"]["other_machines"]
                .to_string()
                .contains("Commit often."),
            "{listed}"
        );
    }

    /// Omarchy, a third machine, with copies of the Mac and of the PC, whose
    /// copy holds the Mac's instruction too, as the PC acted under it
    /// (review round 2 of PR #142, M2).
    fn on_omarchy() -> (SyncService, Env, Env, Env, String) {
        let (service, mac, pc) = setup();
        let omarchy = connected(&service, "omarchy");
        act_under_the_macs(&mac, &pc);
        omarchy.ok(&["sync", "now"]);
        let id = mac.json(&["instructions", "list"])["data"]["instructions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|found| found["text"] == "Commit often.")
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        (service, mac, pc, omarchy, id)
    }

    #[test]
    fn when_omarchy_opens_the_instruction_with_no_machine_then_it_opens_the_macs() {
        let (_service, _mac, _pc, omarchy, id) = on_omarchy();

        let shown = omarchy.json(&["show", &format!("orcnotes:///instruction/{id}")]);

        assert_eq!(
            shown["data"]["instruction"]["text"], "Commit often.",
            "{shown}"
        );
    }

    #[test]
    fn when_omarchy_opens_it_naming_the_pc_then_it_isnt_found_as_the_pcs() {
        let (_service, _mac, _pc, omarchy, id) = on_omarchy();

        let shown = omarchy.json(&["show", &format!("orcnotes://pc@/instruction/{id}")]);

        assert_eq!(shown["error"]["code"], "INSTRUCTION_NOT_FOUND", "{shown}");
    }

    #[test]
    fn when_a_third_machine_fetches_the_pcs_work_then_its_copy_of_the_pc_doesnt_stop() {
        let (service, mac, pc) = setup();
        let omarchy = connected(&service, "omarchy");
        act_under_the_macs(&mac, &pc);

        omarchy.ok(&["sync", "now"]);

        assert_eq!(stopped(&omarchy), serde_json::json!([]));
    }
}

// Review round 1 of #142, L1: the notice is said once, even after another
// machine connects and this one keeps its instructions.
#[test]
fn given_a_machine_that_said_its_instructions_apply_everywhere_when_another_connects_and_they_sync_then_it_isnt_said_again()
 {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let mac = Env::with_session();
    add(&mac, "Lint first.", &["--layer", "global"]);
    mac.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    mac.ok(&["instructions", "list"]);
    let pc = connected(&service, "pc");
    add(&pc, "The PC's own.", &["--layer", "global"]);
    pc.ok(&["sync", "now"]);
    mac.ok(&["sync", "status"]);
    mac.ok(&["sync", "now"]);

    let next = mac.json(&["instructions", "list"]);

    assert!(
        next["ok"] == true
            && !next["notices"]
                .to_string()
                .contains("now apply on every machine"),
        "{next}"
    );
}

// Review round 1 of #142, L3: the refusal's advice runs as written there.
mod given_the_pc_changing_the_macs_instruction {
    use super::*;

    #[test]
    fn when_it_edits_the_text_then_the_advice_carries_the_new_text() {
        let (_service, mac, pc) = setup();
        let id = add(&mac, "Lint first.", &["--layer", "global"]);
        sync(&mac, &pc);

        let refused = pc.json(&["instructions", "edit", &id, "--text", "Lint, then push."]);

        let advice = format!("orcnotes instructions edit {id} --text 'Lint, then push.'");
        assert!(
            refused["error"]["message"]
                .as_str()
                .unwrap()
                .contains(&advice),
            "{refused}"
        );
    }

    #[test]
    fn when_it_removes_it_then_the_advice_carries_the_reason() {
        let (_service, mac, pc) = setup();
        let id = add(&mac, "Lint first.", &["--layer", "global"]);
        sync(&mac, &pc);

        let refused = pc.json(&["instructions", "remove", &id, "--reason", "Not needed."]);

        let advice = format!("orcnotes instructions remove {id} --reason 'Not needed.'");
        assert!(
            refused["error"]["message"]
                .as_str()
                .unwrap()
                .contains(&advice),
            "{refused}"
        );
    }

    #[test]
    fn when_the_advice_is_run_on_the_mac_then_it_changes_the_instruction() {
        let (_service, mac, pc) = setup();
        let id = add(&mac, "Lint first.", &["--layer", "global"]);
        sync(&mac, &pc);
        pc.json(&["instructions", "edit", &id, "--text", "Lint, then push."]);

        let run = mac.json(&["instructions", "edit", &id, "--text", "Lint, then push."]);

        assert_eq!(
            run["data"]["instruction"]["text"], "Lint, then push.",
            "{run}"
        );
    }
}

/// Review round 1 of #142, L4: the Mac's start instruction, kept on the PC
/// and pending in the PC's new session s3, then the Mac removed from the
/// sync service.
mod given_the_mac_removed_after_the_pc_kept_its_instruction {
    use super::*;

    fn setup_removed() -> (SyncService, Env, Env, String, String) {
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        let mac = Env::with_session();
        mac.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        let pc = connected(&service, "pc");
        let id = add(&mac, "Read the plan.", &["--layer", "global"]);
        sync(&mac, &pc);
        pc.ok(&["session", "start", "s3", "--harness", "claude-code"]);
        service.remove(&uid);
        pc.ok(&["sync", "status"]);
        (service, mac, pc, id, uid)
    }

    fn pending(env: &Env, session: &str) -> Vec<String> {
        env.json(&["instructions", "pending", "--session", session])["data"]["pending_instructions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|found| found["id"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn when_s3_lists_whats_pending_then_the_macs_isnt() {
        let (_service, _mac, pc, id, _) = setup_removed();

        assert!(!pending(&pc, "s3").contains(&id));
    }

    #[test]
    fn when_s3_reads_its_instructions_then_the_macs_is_listed_as_not_applied() {
        let (_service, _mac, pc, _, _) = setup_removed();

        let text = pc.ok(&["instructions", "--session", "s3"]).stdout;

        assert!(
            line_of(&text, "Read the plan.").contains("removed; not applied"),
            "{text}"
        );
    }

    #[test]
    fn when_the_pc_reads_its_sync_status_then_it_names_the_mac() {
        let (_service, _mac, pc, id, _) = setup_removed();

        let status = pc.json(&["sync", "status"]);

        assert_eq!(
            status["data"]["unlisted_instructions"],
            serde_json::json!([{
                "machine": status["data"]["unlisted_instructions"][0]["machine"],
                "name": "mac",
                "instructions": [id],
            }])
        );
    }

    #[test]
    fn when_the_mac_is_added_again_and_shares_then_its_instruction_applies_again() {
        let (service, mac, pc, _, _) = setup_removed();
        mac.ok(&["sync", "disconnect", "--reason", "Removed."]);
        let (_, token) = service.add_machine("mac");
        mac.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "status"]);
        pc.ok(&["sync", "now"]);

        assert!(applying(&pc, "s3").contains(&"Read the plan.".to_owned()));
    }
}

/// Review round 1 of #142, L5: the Mac's instruction, kept on the PC and
/// pending in s3, whose next update clashes with the PC's own number, as
/// a Mac on an older Orc Notes would send. Simulated in the PC's copy of
/// the Mac, with its cursor moved on so the PC keeps it again.
mod given_an_update_to_a_kept_instruction_held_back {
    use super::*;

    fn setup_held() -> (SyncService, Env, Env, String) {
        let (service, mac, pc) = setup();
        let own = add(&pc, "The PC's own.", &["--layer", "global"]);
        let id = add(&mac, "Read the plan.", &["--layer", "global"]);
        sync(&mac, &pc);
        pc.ok(&["session", "start", "s3", "--harness", "claude-code"]);
        let copies = pc.data.join("sync").join("machines");
        let copy = std::fs::read_dir(&copies)
            .unwrap()
            .flatten()
            .next()
            .unwrap()
            .path();
        let conn = rusqlite::Connection::open(copy.join("orcnotes.db")).unwrap();
        conn.execute(
            "UPDATE instructions SET number = ?1 WHERE text = 'Read the plan.'",
            [own.trim_start_matches('i').parse::<i64>().unwrap()],
        )
        .unwrap();
        conn.execute(
            "UPDATE sync_state SET value = CAST(value AS INTEGER) + 1000 WHERE key = 'copy_cursor'",
            [],
        )
        .unwrap();
        (service, mac, pc, id)
    }

    #[test]
    fn when_s3_lists_whats_pending_then_the_kept_one_isnt() {
        let (_service, _mac, pc, id) = setup_held();

        let listed = pc.json(&["instructions", "pending", "--session", "s3"]);

        assert!(
            !listed["data"]["pending_instructions"]
                .to_string()
                .contains(&format!("\"{id}\"")),
            "{listed}"
        );
    }

    #[test]
    fn when_s3_reads_its_instructions_then_it_is_listed_as_held_back() {
        let (_service, _mac, pc, _) = setup_held();

        let text = pc.ok(&["instructions", "--session", "s3"]).stdout;

        assert!(
            text.contains("from mac, held back; not applied, start] Read the plan."),
            "{text}"
        );
    }

    #[test]
    fn when_the_pc_reads_its_sync_status_then_it_lists_it_as_held() {
        let (_service, _mac, pc, _) = setup_held();
        pc.ok(&["instructions", "list"]);

        let status = pc.json(&["sync", "status"]);

        assert_eq!(
            status["data"]["held_instructions"][0]["name"], "mac",
            "{status}"
        );
    }
}

/// Review round 2 of PR #142, M1: Omarchy joins after the Mac, and shares
/// a global instruction; the Mac runs only `sync now`, never `sync status`.
mod given_a_machine_that_joined_since_the_mac_last_read_its_status {
    use super::*;

    fn setup_joined() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = connected(&service, "mac");
        let omarchy = connected(&service, "omarchy");
        add(&omarchy, "Omarchy's own.", &["--layer", "global"]);
        omarchy.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        (service, mac, omarchy)
    }

    #[test]
    fn when_the_mac_runs_its_next_command_then_no_notice_calls_omarchy_removed() {
        let (_service, mac, _omarchy) = setup_joined();

        let next = mac.json(&["instructions", "list"]);

        assert!(
            !next["notices"].to_string().contains("no longer lists"),
            "{next}"
        );
    }

    #[test]
    fn when_the_macs_session_reads_its_instructions_then_omarchys_applies() {
        let (_service, mac, _omarchy) = setup_joined();

        assert!(applying(&mac, "s1").contains(&"Omarchy's own.".to_owned()));
    }

    /// The same, had the Mac's list of machines not caught up: Omarchy's
    /// copy is there, but the list the Mac holds was read before any of
    /// Omarchy's operations (review round 3 of PR #142, N1).
    fn forget_omarchy_listed(mac: &Env) {
        let path = mac.data.join("sync.json");
        let mut settings: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        settings["connection"]["machines"]
            .as_array_mut()
            .unwrap()
            .retain(|machine| machine["name"] != "omarchy");
        settings["connection"]["machines_seq"] = 0.into();
        std::fs::write(&path, settings.to_string()).unwrap();
        mac.sql("DELETE FROM sync_state WHERE key LIKE 'unlisted_owner:%'");
    }

    #[test]
    fn when_the_macs_list_predates_omarchy_then_no_notice_calls_it_removed() {
        let (_service, mac, _omarchy) = setup_joined();
        forget_omarchy_listed(&mac);

        let next = mac.json(&["instructions", "list"]);

        assert!(
            !next["notices"].to_string().contains("no longer lists"),
            "{next}"
        );
    }

    #[test]
    fn when_the_macs_list_predates_omarchy_then_its_instruction_applies() {
        let (_service, mac, _omarchy) = setup_joined();
        forget_omarchy_listed(&mac);

        assert!(applying(&mac, "s1").contains(&"Omarchy's own.".to_owned()));
    }

    #[test]
    fn when_the_mac_reads_its_sync_settings_then_they_list_omarchy() {
        let (_service, mac, _omarchy) = setup_joined();

        let settings = std::fs::read_to_string(mac.data.join("sync.json")).unwrap();

        assert!(settings.contains("\"omarchy\""), "{settings}");
    }
}

// Review round 2 of PR #142, L1: a retro on the PC links the Mac's
// instruction, with no hold naming it, and the Mac's copy of the PC still
// replays it.
#[test]
fn given_a_pc_retro_linking_the_macs_instruction_when_the_mac_fetches_it_then_its_copy_of_the_pc_doesnt_stop()
 {
    let (_service, mac, pc) = setup();
    // A start instruction applies to s1, which had started, without coming
    // due there.
    let id = add(&mac, "Lint first.", &["--layer", "global"]);
    sync(&mac, &pc);
    pc.write(&[
        "retro",
        "record",
        "--summary",
        "Linting slipped.",
        "--instruction",
        &id,
    ]);
    pc.ok(&["sync", "now"]);

    mac.ok(&["sync", "now"]);

    assert_eq!(
        mac.json(&["sync", "status"])["data"]["stopped"],
        serde_json::json!([])
    );
}

/// Review round 3 of PR #142, N1: the Mac adds a global instruction, syncs,
/// and is removed; only then does Omarchy connect, so Omarchy never sees
/// the service list the Mac, yet holds its copy from the relayed work.
mod given_a_machine_removed_before_omarchy_connected {
    use super::*;

    fn setup_removed() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        let mac = Env::with_session();
        mac.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        add(&mac, "The Mac's own.", &["--layer", "global"]);
        mac.ok(&["sync", "now"]);
        service.remove(&uid);
        let omarchy = connected(&service, "omarchy");
        (service, mac, omarchy)
    }

    #[test]
    fn when_omarchy_reads_its_instructions_then_the_macs_is_removed_and_not_applied() {
        let (_service, _mac, omarchy) = setup_removed();

        let text = omarchy.ok(&["instructions", "--session", "s1"]).stdout;

        assert!(
            line_of(&text, "The Mac's own.").contains("removed; not applied"),
            "{text}"
        );
    }

    // Review of PR #142, L1: the removed machine is kept under its global
    // ID, so its name stays free and is only shown.
    #[test]
    fn when_omarchy_keeps_the_macs_instruction_then_no_machine_here_is_named_mac() {
        let (_service, _mac, omarchy) = setup_removed();
        omarchy.ok(&["instructions", "list"]);

        let conn = rusqlite::Connection::open(omarchy.data.join("orcnotes.db")).unwrap();
        let named: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM machines WHERE name = 'mac' COLLATE NOCASE",
                [],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(named, 0);
    }

    #[test]
    fn when_omarchy_names_a_machine_mac_then_it_isnt_refused() {
        let (_service, _mac, omarchy) = setup_removed();
        omarchy.ok(&["instructions", "list"]);

        let added = omarchy.json(&[
            "machine",
            "add",
            "mac",
            "--reason",
            "A laptop that never syncs.",
        ]);

        assert_eq!(added["ok"], true, "{added}");
    }

    #[test]
    fn when_omarchy_reads_its_instructions_then_the_macs_still_shows_its_name() {
        let (_service, _mac, omarchy) = setup_removed();

        let text = omarchy.ok(&["instructions", "--session", "s1"]).stdout;

        assert!(
            line_of(&text, "The Mac's own.").contains("from mac,"),
            "{text}"
        );
    }

    #[test]
    fn when_omarchy_reads_its_sync_status_then_it_names_the_mac() {
        let (_service, _mac, omarchy) = setup_removed();
        omarchy.ok(&["instructions", "list"]);

        let status = omarchy.json(&["sync", "status"]);

        assert_eq!(
            status["data"]["unlisted_instructions"][0]["name"], "mac",
            "{status}"
        );
    }

    /// Omarchy's settings as 0.5.0 wrote them, with no `machines_seq`.
    fn as_from_0_5_0(env: &Env) {
        let path = env.data.join("sync.json");
        let mut settings: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        settings["connection"]
            .as_object_mut()
            .unwrap()
            .remove("machines_seq");
        std::fs::write(&path, settings.to_string()).unwrap();
        env.sql("DELETE FROM sync_state WHERE key LIKE 'unlisted_owner:%'");
    }

    #[test]
    fn when_omarchys_list_is_from_0_5_0_then_nothing_is_judged_removed() {
        let (_service, _mac, omarchy) = setup_removed();
        omarchy.ok(&["instructions", "list"]);
        as_from_0_5_0(&omarchy);

        assert!(applying(&omarchy, "s1").contains(&"The Mac's own.".to_owned()));
    }

    #[test]
    fn when_omarchys_list_is_from_0_5_0_then_the_next_hello_judges_it() {
        let (_service, _mac, omarchy) = setup_removed();
        omarchy.ok(&["instructions", "list"]);
        as_from_0_5_0(&omarchy);

        omarchy.ok(&["sync", "now"]);

        assert!(!applying(&omarchy, "s1").contains(&"The Mac's own.".to_owned()));
    }

    #[test]
    fn when_the_mac_is_added_back_under_a_new_id_then_its_instruction_applies_on_omarchy() {
        let (service, mac, _omarchy) = setup_removed();
        mac.ok(&["sync", "disconnect", "--reason", "Removed."]);
        let (_, token) = service.add_machine("mac");
        mac.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        mac.ok(&["sync", "now"]);
        let later = connected(&service, "later");
        later.ok(&["instructions", "list"]);
        // The old identity's copy is kept again, after the new one's
        // (review of PR #142, L2): never taking over what the listed one
        // owns.
        let settings: Value =
            serde_json::from_str(&std::fs::read_to_string(later.data.join("sync.json")).unwrap())
                .unwrap();
        let listed: Vec<String> = settings["connection"]["machines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|machine| machine["id"].as_str().unwrap().to_owned())
            .collect();
        let old = std::fs::read_dir(later.data.join("sync").join("machines"))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .find(|id| !listed.contains(id))
            .unwrap();
        later.sql(&format!(
            "DELETE FROM sync_state WHERE key = 'instructions_from:{old}'"
        ));

        assert!(applying(&later, "s1").contains(&"The Mac's own.".to_owned()));
    }
}

/// Issue #173: the Mac had its every:1 instruction before it connected,
/// and since connecting has run only `sync connect` and `sync now`, so no
/// command of it ever recorded which machine it is. The PC, which had a
/// global instruction of its own before it connected, keeps the Mac's,
/// comes due under it, acknowledges it, and syncs; then the Mac syncs.
mod given_a_mac_that_only_synced_since_connecting_and_a_pc_that_acted_under_its_instruction {
    use super::*;

    /// A machine named `name` that had the global instruction `text`
    /// before it connected to `service`, sharing everything, then ran only
    /// `sync now`: the machine and its ID.
    fn connected_after(service: &SyncService, name: &str, text: &str) -> (Env, String) {
        let (id, token) = service.add_machine(name);
        let env = Env::with_session();
        env.ok(&[
            "instructions",
            "add",
            text,
            "--layer",
            "global",
            "--cadence",
            "every:1",
        ]);
        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        env.ok(&["sync", "now"]);
        (env, id)
    }

    /// The service, the Mac and its ID, and the PC and its ID.
    fn setup() -> (SyncService, Env, String, Env, String) {
        let service = SyncService::start();
        let (mac, mac_id) = connected_after(&service, "mac", "Commit often.");
        let (pc, pc_id) = connected_after(&service, "pc", "Close stale sessions.");
        mac.ok(&["sync", "now"]);
        pc.write(&["fog", "add", "One"]);
        pc.ack_pending("s1");
        pc.write(&["fog", "add", "Two"]);
        pc.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        (service, mac, mac_id, pc, pc_id)
    }

    /// The global IDs of the instructions in `dir`'s database that `sql`
    /// selects.
    fn gids(dir: &std::path::Path, sql: &str) -> Vec<String> {
        let store = orcnotes_core::Store::open(dir).unwrap();
        let mut stmt = store.connection().prepare(sql).unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// The Mac's own instructions that its copy of the PC holds with no
    /// owner, as if they were the PC's.
    fn ownerless_in_copy(mac: &Env, pc_id: &str) -> Vec<String> {
        let own = gids(
            &mac.data,
            "SELECT gid FROM instructions
              WHERE workspace_id IS NULL AND owner_machine IS NULL AND gid IS NOT NULL",
        );
        gids(
            &orcnotes::copies::copy_dir(&mac.data, pc_id),
            "SELECT gid FROM instructions WHERE workspace_id IS NULL AND owner_machine IS NULL",
        )
        .into_iter()
        .filter(|gid| own.contains(gid))
        .collect()
    }

    #[test]
    fn when_the_mac_syncs_then_its_copy_of_the_pc_holds_none_of_its_instructions_without_their_owner()
     {
        let (_service, mac, _, _pc, pc_id) = setup();

        let ownerless = ownerless_in_copy(&mac, &pc_id);

        assert_eq!(ownerless, Vec::<String>::new());
    }

    #[test]
    fn when_the_pc_shares_itself_again_then_the_macs_copy_of_the_pc_doesnt_stop() {
        let (_service, mac, _, pc, _) = setup();
        // The PC's own instruction back off its slot, as 0.5.0 numbered it,
        // so its next command moves it and shares the PC again.
        pc.sql(
            "DELETE FROM sync_state WHERE key = 'instruction_slot';
             UPDATE instructions SET number = 7
              WHERE workspace_id IS NULL AND owner_machine IS NULL;",
        );
        pc.ok(&["instructions", "list", "--layer", "global"]);
        pc.ok(&["sync", "now"]);

        let synced = mac.json(&["sync", "now"]);

        assert_eq!(synced["data"]["stopped"], serde_json::json!([]), "{synced}");
    }

    #[test]
    fn when_a_copy_already_holds_one_without_its_owner_then_syncing_gives_it_its_owner() {
        let (_service, mac, mac_id, _pc, pc_id) = setup();
        // As an earlier version left the copy.
        let copy = orcnotes::copies::copy_dir(&mac.data, &pc_id);
        orcnotes_core::Store::open(&copy)
            .unwrap()
            .connection()
            .execute(
                "UPDATE instructions SET owner_machine = NULL WHERE text = 'Commit often.'",
                [],
            )
            .unwrap();

        mac.ok(&["sync", "now"]);

        let owners = gids(
            &copy,
            "SELECT IFNULL(owner_machine, 'none') FROM instructions WHERE text = 'Commit often.'",
        );
        assert_eq!(owners, [mac_id]);
    }
}

/// The line of `text` that holds `needle`, or nothing.
fn line_of<'a>(text: &'a str, needle: &str) -> &'a str {
    text.lines()
        .find(|line| line.contains(needle))
        .unwrap_or_default()
}
