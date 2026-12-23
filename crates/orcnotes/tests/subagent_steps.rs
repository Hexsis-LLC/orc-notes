//! A next step a subagent takes names the machine it runs on once more than
//! one machine is connected (sync-service FR-021), through the in-process
//! sync service.

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

mod given_more_than_one_connected_machine {
    use super::*;

    const STEP: &str = "Review the parser in a subagent";

    /// The pc, with the session s1, connected after the mac and the box.
    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        for name in ["mac", "box"] {
            connect(&Env::new(), &service, name);
        }
        let pc = Env::with_session();
        connect(&pc, &service, "pc");
        (service, pc)
    }

    #[test]
    fn when_an_entry_gets_a_subagents_next_step_on_no_machine_then_it_is_refused_as_invalid_input()
    {
        let (_service, pc) = setup();

        let error = refused(
            &pc,
            &[
                "--session",
                "s1",
                "entry",
                "add",
                "Review the parser",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                STEP,
                "--next-by",
                "subagent",
            ],
        );

        assert_eq!(error["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_the_refusal_lists_the_connected_machines_then_it_names_each() {
        let (_service, pc) = setup();

        let error = refused(
            &pc,
            &[
                "--session",
                "s1",
                "entry",
                "add",
                "Review the parser",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                STEP,
                "--next-by",
                "subagent",
            ],
        );

        assert_eq!(
            error["details"]["machines"],
            serde_json::json!(["box", "mac", "pc"])
        );
    }

    #[test]
    fn when_an_entrys_next_step_moves_to_a_subagent_on_no_machine_then_it_is_refused_as_invalid_input()
     {
        let (_service, pc) = setup();
        let added = data(
            &pc,
            &[
                "--session",
                "s1",
                "entry",
                "add",
                "Review the parser",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                "Read it",
                "--next-by",
                "agent",
            ],
        );
        let id = added["entry"]["id"].as_str().unwrap().to_owned();

        let error = refused(
            &pc,
            &[
                "--session",
                "s1",
                "entry",
                "next",
                &id,
                "--next-step",
                STEP,
                "--next-by",
                "subagent",
            ],
        );

        assert_eq!(error["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_an_entry_gets_a_subagents_next_step_on_a_named_machine_then_it_is_added() {
        let (_service, pc) = setup();

        let added = envelope(
            &pc,
            &[
                "--session",
                "s1",
                "entry",
                "add",
                "Review the parser",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                STEP,
                "--next-by",
                "subagent",
                "--runs-on",
                "pc",
            ],
        );

        assert_eq!(added["ok"], true, "{added}");
    }
}

mod given_one_connected_machine {
    use super::*;

    #[test]
    fn when_an_entry_gets_a_subagents_next_step_on_no_machine_then_it_is_added() {
        let service = SyncService::start();
        let mac = Env::with_session();
        connect(&mac, &service, "mac");

        let added = envelope(
            &mac,
            &[
                "--session",
                "s1",
                "entry",
                "add",
                "Review the parser",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                "Review the parser in a subagent",
                "--next-by",
                "subagent",
            ],
        );

        assert_eq!(added["ok"], true, "{added}");
    }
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
    env.ok(&["sync", "now"]);
}

/// The JSON of a command, whatever its outcome.
fn envelope(env: &Env, args: &[&str]) -> Value {
    env.json(args)
}

/// The data of a command that must succeed.
fn data(env: &Env, args: &[&str]) -> Value {
    let envelope = env.json(args);
    assert_eq!(envelope["ok"], true, "{args:?} gave {envelope}");
    envelope["data"].clone()
}

/// The error of a command that must be refused.
fn refused(env: &Env, args: &[&str]) -> Value {
    let envelope = env.json(args);
    assert_eq!(envelope["ok"], false, "{args:?} gave {envelope}");
    envelope["error"].clone()
}
