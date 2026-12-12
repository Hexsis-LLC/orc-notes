//! Work tied to the machine that wrote it (workspace-locations FR-007): a
//! session names the machine it started on, and every version of an entry,
//! a human note's included, the machine that wrote it, once that machine is
//! connected. Work from before a machine connected names none, and nothing
//! rewrites it. Replay into another machine's copy keeps both, which
//! `tests/replay.rs` pins by comparing the copy with its writer.

mod support;

use orcnotes_core::sync::operation::Operation;
use serde_json::Value;
use support::sync_service::SyncService;
use support::{Env, noted};

mod given_a_connected_machine {
    use super::*;

    /// A connected machine whose session s1 started after it connected and
    /// wrote an entry with a human note. Its service, environment, and ID.
    fn setup() -> (SyncService, Env, String) {
        let service = SyncService::start();
        let env = Env::new();
        env.ok(&["init"]);
        let id = connect(&service, &env);
        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        env.ack_pending("s1");
        let added = env.write(&[
            "entry",
            "add",
            "ship",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        let entry = added["data"]["entry"]["id"].as_str().unwrap().to_owned();
        env.write(&[
            "entry",
            "human-note",
            "set",
            &entry,
            "--text",
            &noted("Ship it."),
        ]);
        (service, env, id)
    }

    #[test]
    fn then_a_session_started_on_it_names_it() {
        let (_service, env, id) = setup();
        assert_eq!(
            query(
                &env,
                "SELECT m.gid FROM sessions s JOIN machines m ON m.id = s.machine_id
                  WHERE s.name = 's1'"
            ),
            Some(id)
        );
    }

    #[test]
    fn then_the_version_that_wrote_a_human_note_names_its_session() {
        let (_service, env, _) = setup();
        assert_eq!(
            query(
                &env,
                "SELECT s.name FROM entry_versions v JOIN sessions s ON s.id = v.session_id
                  WHERE v.human_note IS NOT NULL ORDER BY v.id DESC LIMIT 1"
            ),
            Some("s1".to_owned())
        );
    }

    #[test]
    fn when_a_session_closes_and_reopens_then_it_still_names_it() {
        let (_service, env, id) = setup();
        env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        env.ack_pending("s2");
        env.ack_close("s2");
        env.ok(&["session", "close", "s2"]);

        env.ok(&["session", "reopen", "s2", "--reason", "Again."]);

        assert_eq!(
            query(
                &env,
                "SELECT m.gid FROM sessions s JOIN machines m ON m.id = s.machine_id
                  WHERE s.name = 's2'"
            ),
            Some(id)
        );
    }

    #[test]
    fn then_the_version_that_wrote_a_human_note_names_it() {
        let (_service, env, id) = setup();
        assert_eq!(
            query(
                &env,
                "SELECT written_on FROM entry_versions
                  WHERE human_note IS NOT NULL ORDER BY id DESC LIMIT 1"
            ),
            Some(id)
        );
    }
}

mod given_a_session_from_before_its_machine_connected {
    use super::*;

    /// Session s1 and an entry written before the machine connected.
    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "ship",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        connect(&service, &env);
        (service, env)
    }

    #[test]
    fn when_it_resumes_then_it_still_names_no_machine() {
        let (_service, env) = setup();

        env.ok(&["session", "resume", "s1", "--harness", "claude-code"]);

        assert_eq!(
            query(&env, "SELECT machine_id FROM sessions WHERE name = 's1'"),
            None
        );
    }

    #[test]
    fn then_its_entrys_versions_name_no_machine() {
        let (_service, env) = setup();
        assert_eq!(
            query(
                &env,
                "SELECT COUNT(*) FROM entry_versions WHERE written_on IS NOT NULL"
            ),
            Some("0".to_owned())
        );
    }

    #[test]
    fn then_its_workspaces_snapshot_carries_no_machine_for_it() {
        let (_service, env) = setup();
        assert_eq!(snapshot_session_machine(&env, "s1"), Value::Null);
    }
}

// Utilities ----------------------------------------------------------------

/// Adds a machine to `service` and connects `env` as it, sharing its
/// workspaces: the machine's ID.
fn connect(service: &SyncService, env: &Env) -> String {
    let (id, token) = service.add_machine("mac");
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    id
}

/// The first column of the first row `sql` selects, as text, or `None`
/// when it is null or there is no row.
fn query(env: &Env, sql: &str) -> Option<String> {
    let store = orcnotes_core::Store::open(&env.data).unwrap();
    store
        .connection()
        .query_row(sql, [], |row| {
            row.get::<_, Option<rusqlite::types::Value>>(0)
        })
        .ok()
        .flatten()
        .and_then(|value| match value {
            rusqlite::types::Value::Text(text) => Some(text),
            rusqlite::types::Value::Integer(number) => Some(number.to_string()),
            _ => None,
        })
}

/// The `machine_id` the workspace snapshot in `env`'s outbox carries for
/// the session `name`.
fn snapshot_session_machine(env: &Env, name: &str) -> Value {
    let mut store = orcnotes_core::Store::open(&env.data).unwrap();
    let envelopes = store.read(orcnotes_core::sync::outbox::all).unwrap();
    let snapshot = envelopes
        .iter()
        .find_map(|envelope| match &envelope.operation {
            Operation::WorkspaceSnapshot(body) => Some(body.args.clone()),
            _ => None,
        })
        .expect("a workspace snapshot");
    let sessions = snapshot
        .tables
        .iter()
        .find(|table| table.table == "sessions")
        .expect("its sessions");
    let column = |name: &str| sessions.columns.iter().position(|c| c == name).unwrap();
    let row = sessions
        .rows
        .iter()
        .find(|row| row[column("name")] == name)
        .expect("the session's row");
    row[column("machine_id")].clone()
}
