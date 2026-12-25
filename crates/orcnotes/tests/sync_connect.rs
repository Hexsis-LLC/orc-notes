//! `orcnotes sync connect`, `sync status`, and `sync disconnect` against the
//! phase 1 sync service started in process (sync-service FR-012, AC-012).

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

/// A machine added on a running service, and an environment that isn't
/// connected yet.
fn added(name: &str) -> (SyncService, Env, String, String) {
    let service = SyncService::start();
    let (uid, token) = service.add_machine(name);
    (service, Env::new(), uid, token)
}

fn connect(env: &Env, url: &str, token: &str) -> Value {
    env.json(&["sync", "connect", url, "--token", token])
}

fn settings(env: &Env) -> Value {
    serde_json::from_str(&std::fs::read_to_string(env.data.join("sync.json")).unwrap()).unwrap()
}

/// Every operation in the machine's outbox, as JSON, oldest first.
fn outbox(env: &Env) -> Vec<Value> {
    let mut store = orcnotes_core::Store::open(&env.data).unwrap();
    store
        .read(orcnotes_core::sync::outbox::all)
        .unwrap()
        .into_iter()
        .map(|envelope| serde_json::to_value(envelope).unwrap())
        .collect()
}

/// The commands a refusal's advice gives in backticks, in order.
fn advised(message: &str) -> Vec<String> {
    message
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

mod given_a_machine_added_on_the_service {
    use super::*;

    mod when_it_connects_with_its_connect_token {
        use super::*;

        fn act() -> (SyncService, Env, Value) {
            let (service, env, _, token) = added("mac");
            let result = connect(&env, &service.url(), &token);
            (service, env, result)
        }

        #[test]
        fn then_it_succeeds() {
            let (_service, _env, result) = act();
            assert_eq!(result["ok"], true, "{result}");
        }

        #[test]
        fn then_sync_json_names_the_service() {
            let (service, env, _) = act();
            assert_eq!(
                settings(&env)["connection"]["service"]["url"],
                service.url()
            );
        }

        #[test]
        fn then_sync_json_names_this_machine_and_its_slot() {
            let (_service, env, _) = act();
            let machine = &settings(&env)["connection"]["machine"];
            assert_eq!(
                (&machine["name"], &machine["slot"]),
                (&"mac".into(), &1.into())
            );
        }

        #[cfg(unix)]
        #[test]
        fn then_its_token_is_in_a_file_only_its_user_can_read() {
            use std::os::unix::fs::PermissionsExt;
            let (_service, env, _) = act();
            let mode = std::fs::metadata(env.data.join("sync-token"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        #[test]
        fn then_its_token_file_holds_a_machine_token() {
            let (_service, env, _) = act();
            let token = std::fs::read_to_string(env.data.join("sync-token")).unwrap();
            assert!(token.starts_with("ocs_machine_"));
        }
    }

    mod when_it_is_connected_and_its_status_is_read {
        use super::*;

        fn act() -> Value {
            let (service, env, _, token) = added("mac");
            connect(&env, &service.url(), &token);
            env.json(&["sync", "status"])
        }

        #[test]
        fn then_the_service_answered() {
            assert_eq!(act()["data"]["reach"]["state"], "answered");
        }

        #[test]
        fn then_it_lists_this_machine() {
            let status = act();
            let this = status["data"]["machines"]
                .as_array()
                .unwrap()
                .iter()
                .find(|machine| machine["this"] == true)
                .cloned()
                .unwrap();
            assert_eq!(this["name"], "mac");
        }

        #[test]
        fn then_it_says_what_is_queued() {
            assert!(act()["data"]["queued"].is_u64());
        }
    }

    #[test]
    fn when_a_second_machine_connects_then_the_first_sees_it_in_its_status() {
        let (service, env, _, token) = added("mac");
        connect(&env, &service.url(), &token);
        let (_, other_token) = service.add_machine("omarchy");
        connect(&Env::new(), &service.url(), &other_token);

        let status = env.json(&["sync", "status"]);

        assert!(
            status["data"]["machines"]
                .as_array()
                .unwrap()
                .iter()
                .any(|machine| machine["name"] == "omarchy" && machine["slot"] == 2)
        );
    }

    #[test]
    fn when_another_machine_used_the_token_first_then_it_is_refused_as_invalid() {
        let (service, env, _, token) = added("mac");
        connect(&Env::new(), &service.url(), &token);

        let refused = connect(&env, &service.url(), &token);

        assert_eq!(refused["error"]["code"], "SYNC_TOKEN_INVALID");
    }

    #[test]
    fn when_the_token_isnt_a_connect_token_then_it_is_refused_as_invalid() {
        let (service, env, _, _) = added("mac");

        let refused = connect(&env, &service.url(), "ocs_machine_0000");

        assert_eq!(refused["error"]["code"], "SYNC_TOKEN_INVALID");
    }

    mod when_its_token_was_used_up_and_it_follows_the_advice {
        use super::*;

        fn act() -> Value {
            let (service, env, uid, token) = added("mac");
            connect(&Env::new(), &service.url(), &token);
            let refused = connect(&env, &service.url(), &token);
            let advice = advised(refused["error"]["message"].as_str().unwrap());
            let command = advice
                .iter()
                .find(|command| command.starts_with("orcnotes sync connect"))
                .unwrap()
                .replace("<connect-token>", &service.new_token(&uid));
            let words: Vec<&str> = command.split(' ').skip(1).collect();
            env.json(&words)
        }

        #[test]
        fn then_the_advised_connect_succeeds() {
            assert_eq!(act()["ok"], true);
        }
    }

    #[test]
    fn when_it_connects_over_plain_http_to_another_host_then_it_is_refused_as_not_https() {
        let (_service, env, _, token) = added("mac");

        let refused = connect(&env, "http://sync.example.com", &token);

        assert_eq!(refused["error"]["code"], "SYNC_URL_NOT_HTTPS");
    }

    #[test]
    fn when_it_connects_over_plain_http_to_another_host_then_no_settings_are_written() {
        let (_service, env, _, token) = added("mac");

        connect(&env, "http://sync.example.com", &token);

        assert!(!env.data.join("sync.json").exists());
    }

    mod when_the_service_doesnt_answer {
        use super::*;

        fn act() -> (Env, Value) {
            let (mut service, env, _, token) = added("mac");
            let url = service.url();
            service.stop();
            let refused = connect(&env, &url, &token);
            (env, refused)
        }

        #[test]
        fn then_it_is_refused_as_unreachable() {
            assert_eq!(act().1["error"]["code"], "SYNC_SERVICE_UNREACHABLE");
        }

        #[test]
        fn then_no_settings_are_written() {
            let (env, _) = act();
            assert!(!env.data.join("sync.json").exists());
        }

        #[test]
        fn then_no_token_is_written() {
            let (env, _) = act();
            assert!(!env.data.join("sync-token").exists());
        }
    }
}

mod given_a_connected_machine {
    use super::*;

    fn setup() -> (SyncService, Env, String) {
        let (service, env, uid, token) = added("mac");
        connect(&env, &service.url(), &token);
        (service, env, uid)
    }

    #[test]
    fn when_it_connects_again_then_it_is_refused_as_already_connected() {
        let (service, env, uid) = setup();

        let refused = connect(&env, &service.url(), &service.new_token(&uid));

        assert_eq!(refused["error"]["code"], "SYNC_ALREADY_CONNECTED");
    }

    mod when_it_connects_again_and_follows_the_advice {
        use super::*;

        fn act() -> Value {
            let (service, env, uid) = setup();
            let token = service.new_token(&uid);
            let refused = connect(&env, &service.url(), &token);
            let advice = advised(refused["error"]["message"].as_str().unwrap());
            let disconnect = advice
                .iter()
                .find(|command| command.starts_with("orcnotes sync disconnect"))
                .unwrap()
                .replace("<text>", "reconnecting");
            let words: Vec<&str> = disconnect.split(' ').skip(1).collect();
            env.ok(&words);
            connect(&env, &service.url(), &token)
        }

        #[test]
        fn then_the_connect_after_the_advised_disconnect_succeeds() {
            assert_eq!(act()["ok"], true);
        }
    }

    mod when_the_service_stops_answering_and_its_status_is_read {
        use super::*;

        fn act() -> support::Run {
            let (mut service, env, _) = setup();
            service.stop();
            env.run(&["--json", "sync", "status"])
        }

        #[test]
        fn then_it_succeeds() {
            assert_eq!(act().code, 0);
        }

        #[test]
        fn then_it_says_the_service_is_unreachable() {
            assert_eq!(act().json()["data"]["reach"]["state"], "unreachable");
        }
    }

    mod when_it_disconnects {
        use super::*;

        fn act() -> (Env, Value) {
            let (_service, env, _) = setup();
            let result = env.json(&["sync", "disconnect", "--reason", "Moving machines."]);
            (env, result)
        }

        #[test]
        fn then_it_succeeds() {
            assert_eq!(act().1["ok"], true);
        }

        #[test]
        fn then_its_token_is_gone() {
            let (env, _) = act();
            assert!(!env.data.join("sync-token").exists());
        }

        #[test]
        fn then_its_status_says_it_isnt_connected() {
            let (env, _) = act();
            assert_eq!(env.json(&["sync", "status"])["data"]["connected"], false);
        }

        #[test]
        fn then_its_status_gives_the_reason() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["sync", "status"])["data"]["last_disconnect"]["reason"],
                "Moving machines."
            );
        }
    }

    #[test]
    fn when_it_disconnects_without_a_reason_then_it_is_a_usage_error() {
        let (_service, env, _) = setup();

        let run = env.run(&["sync", "disconnect"]);

        assert_eq!(run.code, 2);
    }
}

mod given_a_machine_that_isnt_connected {
    use super::*;

    #[test]
    fn when_its_status_is_read_then_it_says_it_isnt_connected() {
        let env = Env::new();

        assert_eq!(env.json(&["sync", "status"])["data"]["connected"], false);
    }

    #[test]
    fn when_it_disconnects_then_it_is_refused_as_no_change() {
        let env = Env::new();

        let refused = env.json(&["sync", "disconnect", "--reason", "Tidying up."]);

        assert_eq!(refused["error"]["code"], "NO_CHANGE");
    }
}

mod given_a_connected_machine_the_admin_removed {
    use super::*;

    /// A connected machine whose removal its status has seen, in a
    /// repository with a workspace.
    fn setup() -> (SyncService, Env) {
        let (service, env, uid, token) = added("mac");
        env.ok(&["init"]);
        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        service.remove(&uid);
        env.ok(&["sync", "status"]);
        (service, env)
    }

    #[test]
    fn when_its_status_is_read_then_it_says_the_machine_was_removed() {
        let (_service, env) = setup();

        assert_eq!(
            env.json(&["sync", "status"])["data"]["reach"]["state"],
            "removed"
        );
    }

    #[test]
    fn when_a_session_starts_then_it_is_refused_as_removed() {
        let (_service, env) = setup();

        let refused = env.json(&["session", "start", "s1", "--harness", "claude-code"]);

        assert_eq!(refused["error"]["code"], "SYNC_MACHINE_REMOVED");
    }

    #[test]
    fn when_a_read_runs_then_it_succeeds() {
        let (_service, env) = setup();

        assert_eq!(env.run(&["session", "list"]).code, 0);
    }

    mod when_it_follows_the_advice_to_disconnect {
        use super::*;

        fn act() -> Value {
            let (_service, env) = setup();
            let refused = env.json(&["session", "start", "s1", "--harness", "claude-code"]);
            let advice = advised(refused["error"]["message"].as_str().unwrap());
            let disconnect = advice
                .iter()
                .find(|command| command.starts_with("orcnotes sync disconnect"))
                .unwrap()
                .replace("<text>", "removed");
            let words: Vec<&str> = disconnect.split(' ').skip(1).collect();
            env.ok(&words);
            env.json(&["session", "start", "s1", "--harness", "claude-code"])
        }

        #[test]
        fn then_the_write_succeeds() {
            assert_eq!(act()["ok"], true);
        }
    }
}

mod given_a_machine_with_a_workspace_from_before_it_connects {
    use super::*;

    fn setup() -> (SyncService, Env, String, String) {
        let (service, env, uid, token) = added("mac");
        env.ok(&["init"]);
        (service, env, uid, token)
    }

    fn snapshots(env: &Env) -> Vec<Value> {
        let mut store = orcnotes_core::Store::open(&env.data).unwrap();
        store
            .read(orcnotes_core::sync::outbox::all)
            .unwrap()
            .into_iter()
            .map(|envelope| serde_json::to_value(envelope).unwrap())
            .filter(|envelope| envelope["kind"] == "workspace.snapshot")
            .collect()
    }

    #[test]
    fn when_it_connects_without_sharing_then_it_is_refused_as_unconfirmed() {
        let (service, env, _, token) = setup();

        let refused = connect(&env, &service.url(), &token);

        assert_eq!(refused["error"]["code"], "SYNC_SHARE_UNCONFIRMED");
    }

    #[test]
    fn when_it_connects_without_sharing_then_the_refusal_names_the_workspace() {
        let (service, env, _, token) = setup();

        let refused = connect(&env, &service.url(), &token);

        assert_eq!(
            refused["error"]["details"]["workspaces"],
            serde_json::json!(["repo"])
        );
    }

    #[test]
    fn when_it_connects_without_sharing_then_its_token_still_works() {
        let (service, env, _, token) = setup();
        connect(&env, &service.url(), &token);

        let connected = env.json(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);

        assert_eq!(connected["ok"], true);
    }

    mod when_it_connects_sharing_its_workspaces {
        use super::*;

        fn act() -> (SyncService, Env, Value) {
            let (service, env, _, token) = setup();
            let connected = env.json(&[
                "sync",
                "connect",
                &service.url(),
                "--token",
                &token,
                "--share-workspaces",
            ]);
            (service, env, connected)
        }

        #[test]
        fn then_it_says_which_workspaces_it_shared() {
            let (_service, _env, connected) = act();
            assert_eq!(connected["data"]["shared"], serde_json::json!(["repo"]));
        }

        #[test]
        fn then_it_records_one_snapshot_of_the_workspace() {
            let (_service, env, _) = act();
            assert_eq!(snapshots(&env).len(), 1);
        }
    }

    #[test]
    fn when_it_disconnects_and_connects_again_to_the_same_service_then_it_shares_nothing_twice() {
        let (service, env, uid, token) = setup();
        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        env.ok(&["sync", "disconnect", "--reason", "Reconnecting."]);

        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &service.new_token(&uid),
            "--share-workspaces",
        ]);

        assert_eq!(snapshots(&env).len(), 1);
    }
}

mod given_a_machine_with_a_global_instruction_from_before_it_connects {
    use super::*;

    /// Connects a machine whose global instruction was numbered before it
    /// connected, and returns the instruction's ID then and the connect.
    fn act() -> (SyncService, Env, String, Value) {
        let (service, env, _, token) = added("mac");
        env.ok(&["init"]);
        let added = env.json(&[
            "instructions",
            "add",
            "Check the board.",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        let before = added["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let connected = env.json(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        (service, env, before, connected)
    }

    #[test]
    fn when_it_connects_then_it_lists_the_instruction_as_renumbered() {
        let (_service, _env, before, connected) = act();

        let moved: Vec<&str> = connected["data"]["renumbered"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|moved| moved["from"].as_str())
            .collect();

        assert!(moved.contains(&before.as_str()), "{connected}");
    }

    #[test]
    fn when_its_old_id_is_used_after_connecting_then_it_is_refused_naming_the_new_one() {
        let (_service, env, before, connected) = act();
        let now = connected["data"]["renumbered"][0]["to"].clone();

        let refused = env.json(&["instructions", "edit", &before, "--text", "Check again."]);

        assert_eq!(
            (
                refused["error"]["code"].clone(),
                refused["error"]["details"]["now"].clone()
            ),
            (serde_json::json!("INSTRUCTION_RENUMBERED"), now)
        );
    }

    #[test]
    fn when_it_connects_then_the_instructions_number_ends_in_0() {
        let (_service, env, _, _) = act();

        let listed = env.json(&["instructions", "list", "--layer", "global"]);

        let id = listed["data"]["instructions"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(id.ends_with('0'), "{id}");
    }
}

mod given_a_machine_whose_share_fails {
    use super::*;

    /// A machine with a workspace and a global instruction, whose outbox
    /// refuses every operation, so sharing fails after the service has taken
    /// the connect token.
    fn act() -> (SyncService, Env, Value, String) {
        let (service, env, _, token) = added("mac");
        env.ok(&["init"]);
        let added = env.json(&[
            "instructions",
            "add",
            "Check the board.",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        let id = added["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        env.sql(
            "CREATE TRIGGER refuse_outbox BEFORE INSERT ON sync_outbox
             BEGIN SELECT RAISE(ABORT, 'the outbox is refusing'); END;",
        );
        let refused = env.json(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        (service, env, refused, id)
    }

    #[test]
    fn when_it_connects_then_it_is_refused() {
        let (_service, _env, refused, _) = act();
        assert_eq!(refused["ok"], false);
    }

    #[test]
    fn when_it_connects_then_the_refusal_says_the_connect_token_is_used_up() {
        let (_service, _env, refused, _) = act();
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains("that token is used up"), "{message}");
    }

    #[test]
    fn when_it_connects_then_it_stays_unconnected() {
        let (_service, env, _, _) = act();
        let status = env.json(&["sync", "status"]);
        assert_eq!(status["data"]["connected"], false);
    }

    #[test]
    fn when_it_connects_then_no_token_is_left() {
        let (_service, env, _, _) = act();
        assert!(!env.data.join("sync-token").exists());
    }

    #[test]
    fn when_it_connects_then_its_instruction_keeps_its_number() {
        let (_service, env, _, id) = act();
        let listed = env.json(&["instructions", "list", "--layer", "global"]);
        assert_eq!(listed["data"]["instructions"][0]["id"], id.as_str());
    }
}

mod given_a_machine_whose_settings_cant_be_written {
    use super::*;

    /// A machine with a workspace whose `sync-token` can't be written, as a
    /// failure after the share commits: the service, the environment, the
    /// machine's ID there, and the refusal.
    fn act() -> (SyncService, Env, String, Value) {
        let (service, env, uid, token) = added("mac");
        env.ok(&["init"]);
        std::fs::create_dir_all(env.data.join("sync-token")).unwrap();
        let refused = env.json(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        (service, env, uid, refused)
    }

    #[test]
    fn when_it_connects_then_it_is_refused_saying_it_keeps_what_it_shared() {
        let (_service, _env, _, refused) = act();
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("keeps what it shared and renumbered"),
            "{message}"
        );
    }

    #[test]
    fn when_it_connects_then_it_stays_unconnected() {
        let (_service, env, _, _) = act();
        let status = env.json(&["sync", "status"]);
        assert_eq!(status["data"]["connected"], false);
    }

    #[test]
    fn when_it_connects_again_once_it_can_then_it_shares_nothing_twice() {
        let (service, env, uid, _) = act();
        std::fs::remove_dir(env.data.join("sync-token")).unwrap();

        let connected = env.json(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &service.new_token(&uid),
            "--share-workspaces",
        ]);

        assert_eq!(connected["data"]["shared"], serde_json::json!([]));
    }
}

#[test]
fn given_an_address_with_a_password_when_it_connects_then_it_is_refused_as_not_https() {
    let (_service, env, _, token) = added("mac");

    let refused = connect(&env, "https://user:secret@sync.example.com", &token);

    assert_eq!(refused["error"]["code"], "SYNC_URL_NOT_HTTPS");
}

#[test]
fn given_a_token_left_without_a_connection_when_it_disconnects_then_the_token_is_gone() {
    let env = Env::new();
    std::fs::create_dir_all(&env.data).unwrap();
    std::fs::write(env.data.join("sync-token"), "ocs_machine_left\n").unwrap();

    env.run(&["sync", "disconnect", "--reason", "Tidy."]);

    assert!(!env.data.join("sync-token").exists());
}

/// Owner decision "Disconnecting is a pause": a disconnected machine keeps
/// recording its writes, as it, to send when it connects again.
mod given_a_machine_that_disconnected_after_sharing_a_workspace {
    use super::*;

    /// The service, the environment, the machine's ID on the service, and
    /// the operation of `machine add box`, a write made while disconnected.
    fn setup() -> (SyncService, Env, String) {
        let (service, env, uid, token) = added("mac");
        env.ok(&["init"]);
        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        env.ok(&["sync", "disconnect", "--reason", "Travelling."]);
        env.ok(&["machine", "add", "box", "--reason", "A build box."]);
        (service, env, uid)
    }

    fn paused_write(env: &Env) -> Value {
        outbox(env)
            .into_iter()
            .find(|envelope| envelope["kind"] == "machine.add")
            .unwrap()
    }

    #[test]
    fn when_it_writes_then_the_write_is_recorded_to_send() {
        let (_service, env, _) = setup();
        assert_eq!(paused_write(&env)["kind"], "machine.add");
    }

    #[test]
    fn when_it_writes_then_the_write_is_recorded_as_this_machine() {
        let (_service, env, uid) = setup();
        assert_eq!(paused_write(&env)["machine"], uid.as_str());
    }

    #[test]
    fn when_its_status_is_read_then_it_says_it_is_paused() {
        let (_service, env, _) = setup();
        let status = env.json(&["sync", "status"]);
        assert_eq!(status["data"]["last_disconnect"]["paused"], true);
    }

    #[test]
    fn when_it_connects_again_to_the_same_service_without_sharing_then_it_connects() {
        let (service, env, uid) = setup();

        let connected = env.json(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &service.new_token(&uid),
        ]);

        assert_eq!(connected["ok"], true, "{connected}");
    }

    mod when_it_connects_again_to_the_same_service_as_the_same_machine {
        use super::*;

        fn act() -> (SyncService, Env, Value) {
            let (service, env, uid) = setup();
            let connected = env.json(&[
                "sync",
                "connect",
                &service.url(),
                "--token",
                &service.new_token(&uid),
                "--share-workspaces",
            ]);
            (service, env, connected)
        }

        #[test]
        fn then_it_shares_nothing_twice() {
            let (_service, _env, connected) = act();
            assert_eq!(connected["data"]["shared"], serde_json::json!([]));
        }

        #[test]
        fn then_the_paused_write_still_waits_to_be_sent() {
            let (_service, env, _) = act();
            assert_eq!(paused_write(&env)["kind"], "machine.add");
        }
    }

    /// Issue #83's ruling: a re-added machine is a fresh first connect,
    /// with a new identity and a full snapshot.
    mod when_the_admin_removed_it_and_added_it_again {
        use super::*;

        /// The new machine's ID, what connecting returned, and the outbox
        /// after it connects.
        fn act() -> (String, Value, Vec<Value>) {
            let (service, env, uid) = setup();
            service.remove(&uid);
            let (again, token) = service.add_machine("mac");
            let connected = env.json(&[
                "sync",
                "connect",
                &service.url(),
                "--token",
                &token,
                "--share-workspaces",
            ]);
            (again, connected, outbox(&env))
        }

        #[test]
        fn then_it_shares_every_workspace_again() {
            let (_, connected, _) = act();
            assert_eq!(connected["data"]["shared"], serde_json::json!(["repo"]));
        }

        #[test]
        fn then_the_paused_write_isnt_sent() {
            let (_, _, outbox) = act();
            assert!(
                !outbox
                    .iter()
                    .any(|envelope| envelope["kind"] == "machine.add")
            );
        }

        #[test]
        fn then_the_new_machine_counts_from_1() {
            let (again, _, outbox) = act();
            let mut seqs: Vec<i64> = outbox
                .iter()
                .filter(|envelope| envelope["machine"] == again.as_str())
                .map(|envelope| envelope["machine_seq"].as_i64().unwrap())
                .collect();
            seqs.sort_unstable();
            assert_eq!(seqs, (1..=seqs.len() as i64).collect::<Vec<_>>());
        }
    }

    mod when_it_connects_to_another_service {
        use super::*;

        fn act() -> (Env, Value) {
            let (_service, env, _) = setup();
            let other = SyncService::start();
            let (_, token) = other.add_machine("mac");
            let connected = env.json(&[
                "sync",
                "connect",
                &other.url(),
                "--token",
                &token,
                "--share-workspaces",
            ]);
            (env, connected)
        }

        #[test]
        fn then_it_shares_every_workspace_there_afresh() {
            let (_env, connected) = act();
            assert_eq!(connected["data"]["shared"], serde_json::json!(["repo"]));
        }

        #[test]
        fn then_the_paused_write_isnt_sent_there() {
            let (env, _) = act();
            assert!(
                !outbox(&env)
                    .iter()
                    .any(|envelope| envelope["kind"] == "machine.add")
            );
        }
    }

    /// Issue #84: S1, then S2, then S1 again, as the same machine there.
    mod when_it_connects_to_another_service_and_then_back {
        use super::*;

        /// The machine's ID on S1, what the return connect returned, and
        /// the outbox after.
        fn act() -> (String, Value, Vec<Value>) {
            let (service, env, uid) = setup();
            let other = SyncService::start();
            let (_, token) = other.add_machine("mac");
            env.ok(&[
                "sync",
                "connect",
                &other.url(),
                "--token",
                &token,
                "--share-workspaces",
            ]);
            env.ok(&["sync", "disconnect", "--reason", "Back to the first."]);
            let back = env.json(&[
                "sync",
                "connect",
                &service.url(),
                "--token",
                &service.new_token(&uid),
                "--share-workspaces",
            ]);
            (uid, back, outbox(&env))
        }

        #[test]
        fn then_it_shares_every_workspace_there_again() {
            let (_, back, _) = act();
            assert_eq!(back["data"]["shared"], serde_json::json!(["repo"]));
        }

        #[test]
        fn then_its_operations_there_follow_on_with_no_gap() {
            let (uid, _, outbox) = act();
            let mut seqs: Vec<i64> = outbox
                .iter()
                .filter(|envelope| envelope["machine"] == uid.as_str())
                .map(|envelope| envelope["machine_seq"].as_i64().unwrap())
                .collect();
            seqs.sort_unstable();
            assert_eq!(seqs, (1..=seqs.len() as i64).collect::<Vec<_>>());
        }
    }
}

/// Issue #83's ruling, under decision 12 of "Build sync to the approved
/// plan": disconnecting a connection the admin removed means leaving, not a
/// pause.
mod given_a_machine_the_admin_removed_that_disconnects {
    use super::*;

    /// The service, the environment, and the machine's old ID, after a
    /// write made once it disconnected.
    fn setup() -> (SyncService, Env, String) {
        let (service, env, uid, token) = added("mac");
        env.ok(&["init"]);
        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        service.remove(&uid);
        env.ok(&["sync", "status"]);
        env.ok(&["sync", "disconnect", "--reason", "Removed from sync."]);
        env.ok(&["machine", "add", "box", "--reason", "A build box."]);
        (service, env, uid)
    }

    #[test]
    fn when_it_writes_then_nothing_is_recorded_to_send() {
        let (_service, env, _) = setup();
        assert!(
            !outbox(&env)
                .iter()
                .any(|envelope| envelope["kind"] == "machine.add")
        );
    }

    #[test]
    fn when_its_status_is_read_then_it_isnt_paused() {
        let (_service, env, _) = setup();
        let status = env.json(&["sync", "status"]);
        assert_eq!(status["data"]["last_disconnect"]["paused"], false);
    }

    mod when_the_admin_adds_it_again_and_it_connects {
        use super::*;

        /// The old ID, the new one, what connecting returned, and the
        /// outbox after.
        fn act() -> (String, String, Value, Vec<Value>) {
            let (service, env, old) = setup();
            let (again, token) = service.add_machine("mac");
            let connected = env.json(&[
                "sync",
                "connect",
                &service.url(),
                "--token",
                &token,
                "--share-workspaces",
            ]);
            (old, again, connected, outbox(&env))
        }

        #[test]
        fn then_it_shares_every_workspace_again() {
            let (_, _, connected, _) = act();
            assert_eq!(connected["data"]["shared"], serde_json::json!(["repo"]));
        }

        #[test]
        fn then_nothing_waits_to_be_sent_as_the_old_machine() {
            let (old, _, _, outbox) = act();
            assert!(
                !outbox
                    .iter()
                    .any(|envelope| envelope["machine"] == old.as_str())
            );
        }

        #[test]
        fn then_the_new_machine_counts_from_1() {
            let (_, again, _, outbox) = act();
            let mut seqs: Vec<i64> = outbox
                .iter()
                .filter(|envelope| envelope["machine"] == again.as_str())
                .map(|envelope| envelope["machine_seq"].as_i64().unwrap())
                .collect();
            seqs.sort_unstable();
            assert_eq!(seqs, (1..=seqs.len() as i64).collect::<Vec<_>>());
        }
    }
}

/// Clock skew (sync-service FR-018): `sync status` warns when this machine's
/// clock is more than a minute off the service's.
mod given_a_machine_connected_to_a_service_whose_clock_is_two_minutes_behind {
    use super::*;

    fn setup() -> (SyncService, Env) {
        let service = SyncService::start_behind(std::time::Duration::from_secs(120));
        let (_, token) = service.add_machine("mac");
        let env = Env::new();
        env.ok(&["sync", "connect", &service.url(), "--token", &token]);
        (service, env)
    }

    #[test]
    fn when_its_status_is_read_then_it_warns_about_the_clock() {
        let (_service, env) = setup();

        let run = env.ok(&["sync", "status"]);

        assert!(run.stdout.contains("clock is"), "{}", run.stdout);
    }

    #[test]
    fn when_its_status_is_read_as_json_then_it_gives_the_skew() {
        let (_service, env) = setup();

        let status = env.json(&["sync", "status"]);

        let skew = status["data"]["service"]["skew_seconds"]
            .as_i64()
            .unwrap_or_default();
        assert!(skew > 60, "{status}");
    }
}
