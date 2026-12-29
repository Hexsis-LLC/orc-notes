//! The same instruction on several machines (agent-paper-cuts FR-030 to
//! FR-032, AC-030): the mac and the pc on one sync service, each with the
//! session `s1`. A copy of one that applies here is refused, and the
//! refusal's advice works where it says to run it.

mod support;

use serde_json::Value;
use support::linked::working;
use support::sync_service::SyncService;
use support::{Env, shell_words};

const RULE: &str = "Say why.";

mod given_the_macs_global_instruction_kept_on_the_pc {
    use super::*;

    struct Scenario {
        _service: SyncService,
        mac: Env,
        pc: Env,
        id: String,
    }

    fn setup() -> Scenario {
        let (service, mac, pc) = machines();
        let id = add(&mac, RULE, &GLOBAL);
        sync(&[&mac, &pc]);
        Scenario {
            _service: service,
            mac,
            pc,
            id,
        }
    }

    #[test]
    fn when_the_pc_adds_it_then_it_is_refused_as_existing() {
        let refused = adding(&setup().pc, RULE, &GLOBAL);

        assert_eq!(refused["error"]["code"], "INSTRUCTION_EXISTS", "{refused}");
    }

    #[test]
    fn when_the_pc_adds_it_then_the_text_names_the_macs_and_says_nothing_changed() {
        let Scenario { pc, id, .. } = &setup();

        let refused = pc.run(&[&["instructions", "add", RULE], &GLOBAL[..]].concat());

        assert_eq!(
            refused.stderr,
            format!(
                "error: {id} from mac is this instruction already, with the same layer, harness, machine, workspace, cadence, and text, and it applies here, so don't add it again: follow {id}, or change what it says with `orcnotes instructions edit {id} --text <text>` on mac\n\
                 REFUSED INSTRUCTION_EXISTS: nothing was changed.\n"
            )
        );
    }

    #[test]
    fn when_the_pc_adds_it_with_another_cadence_then_it_is_added() {
        let added = adding(
            &setup().pc,
            RULE,
            &["--layer", "global", "--cadence", "close"],
        );

        assert_eq!(added["ok"], true, "{added}");
    }

    #[test]
    fn when_the_refusals_command_is_run_on_the_mac_then_it_changes_the_instruction() {
        let Scenario { mac, pc, .. } = &setup();
        mac.ack_pending("s1");
        let refused = adding(pc, RULE, &GLOBAL);
        let command = advised(refused["error"]["message"].as_str().unwrap());

        let changed = mac.json(&words(&command, &[("<text>", "Say why, briefly.")]));

        assert_eq!(
            changed["data"]["instruction"]["text"], "Say why, briefly.",
            "{changed}"
        );
    }
}

mod given_a_workspace_instruction {
    use super::*;

    const WORKSPACE: [&str; 6] = [
        "--layer",
        "workspace",
        "--cadence",
        "start",
        "--session",
        "s1",
    ];

    #[test]
    fn when_it_is_added_again_then_the_refusals_command_changes_it() {
        let env = Env::with_session();
        add(&env, RULE, &WORKSPACE);
        let refused = adding(&env, RULE, &WORKSPACE);
        let command = advised(refused["error"]["message"].as_str().unwrap());
        let filled = [("<text>", "Say why, briefly."), ("<name>", "s1")];

        let changed = env.json(&words(&command, &filled));

        assert_eq!(
            changed["data"]["instruction"]["text"], "Say why, briefly.",
            "{changed}"
        );
    }
}

const GLOBAL: [&str; 4] = ["--layer", "global", "--cadence", "start"];

/// The mac and the pc, connected in that order, each knowing the other.
fn machines() -> (SyncService, Env, Env) {
    let service = SyncService::start();
    let mac = working(&service, "mac", None);
    let pc = working(&service, "pc", None);
    mac.ok(&["sync", "status"]);
    (service, mac, pc)
}

/// Sends each machine's work, in order, and then brings each the others'.
fn sync(machines: &[&Env]) {
    for _ in 0..2 {
        for env in machines {
            env.ok(&["sync", "now"]);
        }
    }
}

/// What `instructions add` of `text` gives on `env`.
fn adding(env: &Env, text: &str, args: &[&str]) -> Value {
    env.json(&[&["instructions", "add", text], args].concat())
}

/// Adds the instruction, and gives its ID.
fn add(env: &Env, text: &str, args: &[&str]) -> String {
    let added = adding(env, text, args);
    assert_eq!(added["ok"], true, "{added}");
    let id = added["data"]["instruction"]["id"].as_str().unwrap();
    id.to_owned()
}

/// The last command in backticks in `text`, its words split as a shell does.
fn advised(text: &str) -> Vec<String> {
    let command = text.split('`').rev().nth(1).unwrap();
    let mut words = shell_words(command);
    assert_eq!(words.remove(0), "orcnotes", "{command}");
    words
}

/// `command` with each placeholder filled as `filled` says.
fn words<'a>(command: &'a [String], filled: &[(&str, &'a str)]) -> Vec<&'a str> {
    let fill = |word: &'a String| {
        let given = filled.iter().find(|(placeholder, _)| placeholder == word);
        given.map_or(word.as_str(), |(_, value)| value)
    };
    command.iter().map(fill).collect()
}
