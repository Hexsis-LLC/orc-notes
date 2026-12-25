//! What stays on a machine (sync-service FR-022, AC-015): update settings,
//! the skill and its acknowledgements, the sync bookkeeping, and the
//! connection's own files never enter an operation, and the commands that
//! change only them record none. The checkout's path enters only the
//! workspace's location (workspace-locations FR-010).

mod support;

use support::Env;
use support::sync_service::SyncService;

/// A connected machine that shared its workspace and wrote a log line.
fn connected() -> (SyncService, Env) {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let env = Env::with_session();
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env.write(&["log", "add", "Shipped the parser."]);
    (service, env)
}

/// Every operation the machine recorded, as JSON text.
fn recorded(env: &Env) -> Vec<String> {
    let mut store = orcnotes_core::Store::open(&env.data).unwrap();
    store
        .read(orcnotes_core::sync::outbox::all)
        .unwrap()
        .into_iter()
        .map(|envelope| serde_json::to_string(&envelope).unwrap())
        .collect()
}

#[test]
fn given_a_connected_machine_when_it_changes_only_machine_local_settings_then_it_records_no_operation()
 {
    let (_service, env) = connected();
    let before = recorded(&env).len();

    // Linux has no update checks: its package manager updates Orc Notes.
    if !cfg!(target_os = "linux") {
        env.ok(&["update", "checks", "off"]);
        env.ok(&["update", "checks", "on"]);
    }
    env.ok(&["sync", "status"]);

    assert_eq!(recorded(&env).len(), before);
}

mod given_a_connected_machines_operations {
    use super::*;

    fn all_text() -> (Env, String) {
        let (_service, env) = connected();
        let text = recorded(&env).join("\n");
        (env, text)
    }

    #[test]
    fn then_none_but_its_location_holds_the_checkouts_path() {
        let (_service, env) = connected();
        // The path the CLI records: the repository's canonical root.
        let path = orcnotes_core::detect::canonical(&env.repo)
            .unwrap()
            .display()
            .to_string();
        let holding: Vec<String> = recorded(&env)
            .into_iter()
            .filter(|text| text.contains(&path))
            .filter(|text| !text.contains("\"kind\":\"workspace.locate\""))
            .collect();
        assert!(holding.is_empty(), "{holding:?}");
    }

    #[test]
    fn then_none_holds_the_data_folders_path() {
        let (env, text) = all_text();
        assert!(!text.contains(&env.data.display().to_string()));
    }

    #[test]
    fn then_none_holds_the_machine_token() {
        let (env, text) = all_text();
        let token = std::fs::read_to_string(env.data.join("sync-token")).unwrap();
        assert!(!text.contains(token.trim()));
    }

    #[test]
    fn then_none_names_a_machine_local_column_or_table() {
        let (_, text) = all_text();
        let named: Vec<&str> = [
            "repo_root",
            "received_at",
            "skill_acks",
            "sync_outbox",
            "sync_state",
            "refusals",
            "instruction_renumbers",
            "received_machine_shares",
        ]
        .into_iter()
        .filter(|name| text.contains(&format!("\"{name}\"")))
        .collect();
        assert_eq!(named, Vec::<&str>::new());
    }
}
