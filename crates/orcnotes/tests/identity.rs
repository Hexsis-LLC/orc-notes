//! Identity on the CLI (sync-service FR-014, AC-014): short IDs by slot on
//! a connected machine, name-only machines and `--runs-on`, linking a
//! checkout to a synced workspace, and idle-after changes kept as setting
//! events.

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

/// The commands a refusal's advice gives in backticks, in order.
fn advised(message: &str) -> Vec<String> {
    message
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// Runs an advised command, its placeholders filled.
fn run_advice(env: &Env, command: &str, fills: &[(&str, &str)]) -> Value {
    let mut command = command.to_owned();
    for (placeholder, value) in fills {
        command = command.replace(placeholder, value);
    }
    let words: Vec<String> = shell_words(&command);
    let mut args: Vec<&str> = vec!["--json"];
    args.extend(words.iter().skip(1).map(String::as_str));
    env.run(&args).json()
}

/// Splits a command on spaces, keeping single-quoted words whole.
fn shell_words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in command.chars() {
        match c {
            '\'' => quoted = !quoted,
            ' ' if !quoted => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn query_i64(env: &Env, sql: &str) -> i64 {
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

mod given_a_machine_connected_in_slot_2 {
    use super::*;

    /// A session `s1` on the second machine added to a service.
    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        service.add_machine("mac");
        let (_, token) = service.add_machine("omarchy");
        let env = Env::new();
        env.ok(&["sync", "connect", &service.url(), "--token", &token]);
        env.ok(&["init"]);
        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        env.ack_pending("s1");
        (service, env)
    }

    #[test]
    fn when_two_entries_are_added_then_their_ids_end_in_2() {
        let (_service, env) = setup();

        let first = env.write(&[
            "entry",
            "add",
            "First",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        let second = env.write(&[
            "entry",
            "add",
            "Second",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);

        assert_eq!(
            (
                &first["data"]["entry"]["id"],
                &second["data"]["entry"]["id"]
            ),
            (&"e2".into(), &"e12".into())
        );
    }

    #[test]
    fn when_fog_is_added_then_its_id_ends_in_2() {
        let (_service, env) = setup();

        let fog = env.write(&["fog", "add", "Unclear"]);

        assert_eq!(fog["data"]["fog_item"]["id"], "f2");
    }

    #[test]
    fn when_a_next_step_runs_on_the_other_connected_machine_then_the_entry_names_it() {
        let (_service, env) = setup();
        env.write(&[
            "entry",
            "add",
            "Build",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Build on Linux.",
            "--next-by",
            "subagent",
            "--runs-on",
            "mac",
        ]);

        let shown = env.json(&["entry", "show", "e2"]);

        assert_eq!(shown["data"]["entry"]["runs_on"], "mac");
    }

    #[test]
    fn when_a_session_starts_then_it_records_this_machine() {
        let (_service, env) = setup();

        let machines = query_i64(
            &env,
            "SELECT COUNT(*) FROM sessions s JOIN machines m ON m.id = s.machine_id
              WHERE s.name = 's1' AND m.name = 'omarchy'",
        );

        assert_eq!(machines, 1);
    }
}

mod given_a_session_on_a_machine_that_isnt_connected {
    use super::*;

    #[test]
    fn when_a_next_step_runs_on_an_unknown_machine_then_it_is_refused_as_unknown() {
        let env = Env::with_session();

        let refused = env.json(&[
            "--session",
            "s1",
            "entry",
            "add",
            "Build",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Build it.",
            "--next-by",
            "subagent",
            "--runs-on",
            "buildbox",
        ]);

        assert_eq!(refused["error"]["code"], "MACHINE_UNKNOWN");
    }

    mod when_it_follows_the_advice_to_add_the_machine {
        use super::*;

        fn act() -> Value {
            let env = Env::with_session();
            let args = [
                "--session",
                "s1",
                "entry",
                "add",
                "Build",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                "Build it.",
                "--next-by",
                "subagent",
                "--runs-on",
                "buildbox",
            ];
            let refused = env.json(&args);
            let advice = advised(refused["error"]["message"].as_str().unwrap());
            let add = advice
                .iter()
                .find(|command| command.starts_with("orcnotes machine add"))
                .unwrap();
            run_advice(&env, add, &[("<text>", "'The build box.'")]);
            env.json(&args)
        }

        #[test]
        fn then_the_entry_is_added() {
            assert_eq!(act()["ok"], true);
        }

        #[test]
        fn then_it_runs_on_the_machine() {
            assert_eq!(act()["data"]["entry"]["runs_on"], "buildbox");
        }
    }

    #[test]
    fn when_a_machine_is_added_twice_then_the_second_is_refused_as_no_change() {
        let env = Env::with_session();
        env.ok(&["machine", "add", "buildbox", "--reason", "The build box."]);

        let refused = env.json(&["machine", "add", "BuildBox", "--reason", "Again."]);

        assert_eq!(refused["error"]["code"], "NO_CHANGE");
    }

    #[test]
    fn when_the_idle_after_rule_is_set_then_a_setting_event_is_kept() {
        let env = Env::with_session();

        env.write(&["workspace", "set", "--idle-after", "3d"]);

        assert_eq!(
            query_i64(
                &env,
                "SELECT new_value FROM workspace_setting_events WHERE setting = 'session_idle_after_secs'"
            ),
            3 * 86_400
        );
    }
}

/// The repository's `origin`, which two checkouts of one repository share.
#[cfg(feature = "sharing")]
const ORIGIN: &str = "git@github.com:Acme/App.git";

/// An environment whose repository has `origin` and no workspace here, and
/// a synced workspace `shared` another machine made for the same remote,
/// as replay leaves it: no checkout on this machine.
#[cfg(feature = "sharing")]
fn synced_elsewhere() -> Env {
    let env = Env::new();
    std::fs::write(
        env.repo.join(".git/config"),
        format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {ORIGIN}\n"),
    )
    .unwrap();
    env.ok(&["workspace", "list"]);
    env.sql(
        "INSERT INTO workspaces (gid, name, created_at, remote_url, received_at)
             VALUES ('0193b000-0000-7000-8000-000000000001', 'shared', 't', 'github.com/acme/app', 't')",
    );
    env
}

#[cfg(feature = "sharing")]
mod given_a_checkout_of_a_workspace_synced_from_another_machine {
    use super::*;

    #[test]
    fn when_a_session_starts_then_it_is_refused_as_not_linked() {
        let env = synced_elsewhere();

        let refused = env.json(&["session", "start", "s1", "--harness", "claude-code"]);

        assert_eq!(refused["error"]["code"], "WORKSPACE_NOT_LINKED");
    }

    mod when_it_follows_the_advice_to_link {
        use super::*;

        fn act() -> (Env, Value) {
            let env = synced_elsewhere();
            let refused = env.json(&["session", "start", "s1", "--harness", "claude-code"]);
            let advice = advised(refused["error"]["message"].as_str().unwrap());
            let link = advice
                .iter()
                .find(|command| command.starts_with("orcnotes workspace link"))
                .unwrap();
            run_advice(&env, link, &[("<why>", "Shared")]);
            let started = env.json(&["session", "start", "s1", "--harness", "claude-code"]);
            (env, started)
        }

        #[test]
        fn then_the_session_starts() {
            assert_eq!(act().1["ok"], true);
        }

        #[test]
        fn then_the_workspace_is_the_synced_one() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["workspace", "show"])["data"]["workspace"]["name"],
                "shared"
            );
        }
    }
}

#[cfg(feature = "sharing")]
mod given_a_checkout_with_its_own_workspace_and_a_synced_one_for_the_same_remote {
    use super::*;

    #[test]
    fn when_it_is_linked_to_the_synced_one_then_it_is_refused_as_existing() {
        let env = synced_elsewhere();
        env.ok(&["init", "--name", "local"]);

        let refused = env.json(&["workspace", "link", "shared", "--reason", "Shared"]);

        assert_eq!(refused["error"]["code"], "WORKSPACE_EXISTS");
    }

    #[test]
    fn when_it_is_linked_to_the_synced_one_then_it_keeps_its_own() {
        let env = synced_elsewhere();
        env.ok(&["init", "--name", "local"]);

        env.json(&["workspace", "link", "shared", "--reason", "Shared"]);

        assert_eq!(
            env.json(&["workspace", "show"])["data"]["workspace"]["name"],
            "local"
        );
    }
}
