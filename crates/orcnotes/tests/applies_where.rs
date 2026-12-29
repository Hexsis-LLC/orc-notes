//! What Orc Notes says about where another machine's instructions and
//! friction policies apply (agent-paper-cuts FR-033, FR-034, AC-031): global
//! and harness instructions on every connected machine, one kept to a machine
//! only there, and global friction policies only on their own machine.

mod support;

use serde_json::{Value, json};
use support::Env;
use support::linked::working;
use support::sync_service::SyncService;

mod given_a_mac_with_an_instruction_for_every_machine_a_harness_and_the_pc {
    use super::*;

    /// The mac, and the mac's ID.
    fn setup() -> (SyncService, Env, Value) {
        let service = SyncService::start();
        let pc = working(&service, "pc", None);
        let mac = working(&service, "mac", None);
        for scope in [
            &["--layer", "global"][..],
            &["--layer", "harness", "--harness", "codex"],
            &["--layer", "machine", "--machine", "pc"],
        ] {
            let add = ["instructions", "add", "Say why.", "--cadence", "close"];
            mac.ok(&[&add[..], scope].concat());
        }
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        let id = mac.json(&["sync", "status"])["data"]["connection"]["machine"]["id"].clone();
        assert!(id.is_string());
        (service, pc, id)
    }

    #[test]
    fn when_the_pc_lists_every_machines_then_each_of_the_macs_has_the_mac_as_its_owner() {
        let (_service, pc, mac) = setup();

        let listed = pc.json(&["instructions", "list", "--all-machines"]);

        let found = &listed["data"]["other_machines"][0]["instructions"];
        let rows = [
            &found["global"][0],
            &found["global"][1],
            &found["harness"][0]["instructions"][0],
        ];
        let owners = rows.map(|row| (row["layer"].as_str().unwrap_or(""), row["owner"].clone()));
        let owner = json!({"id": mac, "name": "mac"});
        assert_eq!(
            owners,
            ["global", "machine", "harness"].map(|layer| (layer, owner.clone()))
        );
    }

    #[test]
    fn when_the_pc_lists_every_machines_then_the_macs_heading_says_where_each_layer_applies() {
        let (_service, pc, _) = setup();

        let listed = pc.ok(&["instructions", "list", "--all-machines"]).stdout;

        let heading = listed.lines().find(|line| line.starts_with("On mac"));
        assert_eq!(
            heading.unwrap(),
            "On mac, which alone changes them; global and harness instructions apply on every connected machine, and those kept to one machine only there:"
        );
    }
}

mod given_a_machine_with_an_instruction_that_isnt_connected {
    use super::*;

    const INSTRUCTIONS: &str = "global and harness instructions apply on every connected machine, and those kept to one machine only there";
    const POLICIES: &str = "global friction policies apply only on this machine";

    fn setup(policy: bool) -> Env {
        let env = Env::new();
        let add = ["instructions", "add", "Say why.", "--layer", "global"];
        env.ok(&[&add[..], &["--cadence", "close"]].concat());
        if policy {
            let set = ["friction", "policy", "set", "all", "fix"];
            let words = ["--scope", "global", "--user-said", "Fix it."];
            env.ok(&[&set[..], &words].concat());
        }
        env
    }

    /// What connecting says, with the flags `more`.
    fn connect(env: &Env, more: &[&str]) -> Value {
        let service = SyncService::start();
        let (_, token) = service.add_machine("mac");
        let connect = ["sync", "connect", &service.url(), "--token", &token];
        env.json(&[&connect[..], more].concat())
    }

    /// The text of a connect that goes ahead.
    fn connected(env: &Env) -> String {
        let service = SyncService::start();
        let (_, token) = service.add_machine("mac");
        let connect = ["sync", "connect", &service.url(), "--token", &token];
        env.ok(&[&connect[..], &["--share-workspaces"]].concat())
            .stdout
    }

    #[test]
    fn when_connecting_asks_first_then_it_says_where_instructions_apply() {
        let refused = connect(&setup(false), &[]);

        let message = refused["error"]["message"].as_str().unwrap();
        assert!(
            message.contains(&format!(
                "shares this machine's own instructions, once, with the user's other machines, which can't change them ({INSTRUCTIONS}): i10;"
            )),
            "{message}"
        );
    }

    #[test]
    fn when_connecting_asks_first_with_a_policy_then_it_says_where_that_applies_too() {
        let refused = connect(&setup(true), &[]);

        let message = refused["error"]["message"].as_str().unwrap();
        assert!(
            message.contains(&format!(
                "shares this machine's own instructions and global friction policies, once, with the user's other machines, which can't change them ({INSTRUCTIONS}; {POLICIES}): i10, the global friction policy all: fix;"
            )),
            "{message}"
        );
    }

    #[test]
    fn when_it_connects_then_it_says_where_instructions_apply() {
        let text = connected(&setup(false));

        assert!(
            text.contains(&format!(
                " It shares this machine's own instructions, once, with the user's other machines, which can't change them ({INSTRUCTIONS}): i10."
            )),
            "{text}"
        );
    }

    #[test]
    fn when_it_connects_with_a_policy_then_it_says_where_that_applies_too() {
        let text = connected(&setup(true));

        assert!(
            text.contains(&format!(
                " It shares this machine's own instructions and global friction policies, once, with the user's other machines, which can't change them ({INSTRUCTIONS}; {POLICIES}): i10, the global friction policy all: fix."
            )),
            "{text}"
        );
    }
}
