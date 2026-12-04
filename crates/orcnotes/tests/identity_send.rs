//! A send records this machine's identity before it reaches the service
//! (workspace-rename FR-004): a connection made before the `identity:` keys
//! existed records its identity on its first `sync now`, with no write.

mod support;

use support::Env;
use support::sync_service::SyncService;

fn identities(env: &Env) -> Vec<(String, String)> {
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    let mut stmt = conn
        .prepare("SELECT key, value FROM sync_state WHERE key LIKE 'identity:%' ORDER BY key")
        .unwrap();
    stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

#[test]
fn given_a_connection_with_no_identity_record_when_it_only_syncs_now_then_its_identity_is_recorded()
{
    let service = SyncService::start();
    let (uid, token) = service.add_machine("mac");
    let env = Env::new();
    env.ok(&["init"]);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env.sql("DELETE FROM sync_state WHERE key LIKE 'identity:%';");
    let settings: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(env.data.join("sync.json")).unwrap())
            .unwrap();
    let service_id = settings["connection"]["service"]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    env.ok(&["sync", "now"]);

    assert_eq!(identities(&env), [(format!("identity:{uid}"), service_id)]);
}
