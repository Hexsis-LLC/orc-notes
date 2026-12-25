//! What a machine does with what an earlier build left in its database: rows
//! a development build linked a workspace with, and a copy an older version
//! stopped; and that every version of an entry is final at once, as no build
//! rewinds one.
mod support;

use orcnotes::copies;
use support::Env;
use support::sync_service::SyncService;

mod given_a_connected_machine_with_a_workspace {
    use super::*;

    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let mac = writer(&service, "mac");
        (service, mac)
    }

    #[test]
    fn when_an_entrys_history_is_read_then_each_version_is_final_at_once() {
        let (_service, mac) = setup();
        let added = mac.write(&[
            "entry",
            "add",
            "Ship it",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        let id = added["data"]["entry"]["id"].as_str().unwrap();
        let history = mac.json(&["entry", "history", id]);
        assert_eq!(history["data"]["versions"][0]["final"], true, "{history}");
    }
}

/// A database a development build linked a workspace in. No release did, so
/// its rows are left where they are, and the machine writes as any other.
mod given_a_workspace_a_development_build_linked {
    use super::*;

    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let mac = writer(&service, "mac");
        open(&mac)
            .execute_batch(
                "INSERT INTO workspace_links (workspace_id, machine, first, linked_at)
                     SELECT id, '0193a1b2-0000-7000-8000-00000000000b', 1, 't' FROM workspaces;
                 INSERT INTO sync_conflicts
                     (number, seq, op, workspace_id, session_id, code, message, raised_at)
                     SELECT 1, 1, 'o', workspace_id, id, 'ENTRY_DELETED', 'm', 't' FROM sessions;",
            )
            .unwrap();
        (service, mac)
    }

    #[test]
    fn when_its_session_writes_then_the_write_is_sent() {
        let (_service, mac) = setup();
        let written = mac.write(&["log", "add", "Still at work."]);
        assert_eq!(written["sync"]["state"], "sent", "{written}");
    }

    #[test]
    fn when_the_machine_syncs_then_the_rows_stay() {
        let (_service, mac) = setup();
        mac.ok(&["sync", "now"]);
        let rows: i64 = open(&mac)
            .query_row(
                "SELECT (SELECT COUNT(*) FROM workspace_links)
                      + (SELECT COUNT(*) FROM sync_conflicts)",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(rows, 2);
    }
}

/// A copy 0.6.0 stopped at an operation it couldn't read, in a machine since
/// updated to this build.
mod given_a_copy_an_older_version_stopped {
    use super::*;

    /// The reader's `sync now`, after the update.
    fn act() -> (SyncService, Env, serde_json::Value) {
        let service = SyncService::start();
        let mac = writer(&service, "mac");
        mac.ok(&["sync", "now"]);
        let reader = Env::new();
        connect(&reader, &service, "box");
        reader.ok(&["sync", "now"]);
        let uid = mac.json(&["sync", "status"])["data"]["connection"]["machine"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let stopped = serde_json::json!({
            "machine": uid,
            "seq": service.last_seq() + 1,
            "why": "the operation's kind is one this version doesn't know",
            "version": "0.5.0",
        });
        rusqlite::Connection::open(copies::copy_dir(&reader.data, &uid).join("orcnotes.db"))
            .unwrap()
            .execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                [copies::STOPPED, &stopped.to_string()],
            )
            .unwrap();
        // What the older version passed by, stopped as the copy was.
        mac.write(&["log", "add", "Written while it was stopped."]);
        rusqlite::Connection::open(reader.data.join("orcnotes.db"))
            .unwrap()
            .execute(
                "UPDATE sync_state SET value = ?1 WHERE key = 'cursor'",
                [service.last_seq().to_string()],
            )
            .unwrap();

        let synced = reader.json(&["sync", "now"]);

        (service, reader, synced)
    }

    #[test]
    fn when_the_machine_syncs_then_the_copy_is_no_longer_stopped() {
        let (_service, _reader, synced) = act();
        assert_eq!(synced["data"]["stopped"], serde_json::json!([]), "{synced}");
    }

    #[test]
    fn when_the_machine_syncs_then_the_copy_holds_what_was_written_while_it_was_stopped() {
        let (_service, reader, _synced) = act();
        let log = reader
            .run_with(
                &reader.outside(),
                &["log", "--machine", "mac", "--workspace", "repo"],
                &[],
            )
            .stdout;
        assert!(log.contains("Written while it was stopped."), "{log}");
    }
}

fn set_origin(env: &Env) {
    std::fs::write(
        env.repo.join(".git/config"),
        "[remote \"origin\"]\n\turl = git@github.com:Acme/App.git\n",
    )
    .unwrap();
}

/// A machine whose workspace `repo` holds the session s1, connected.
fn writer(service: &SyncService, name: &str) -> Env {
    let env = Env::new();
    set_origin(&env);
    env.ok(&["init"]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env.ack_pending("s1");
    connect(&env, service, name);
    env
}

fn connect(env: &Env, service: &SyncService, name: &str) {
    let (_, token) = service.add_machine(name);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
}

fn open(env: &Env) -> rusqlite::Connection {
    rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap()
}
