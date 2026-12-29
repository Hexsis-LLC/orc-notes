//! The same instruction on several machines (agent-paper-cuts FR-030 to
//! FR-032, AC-030): the mac and the pc on one sync service, each with the
//! session `s1`. A copy of one that applies here is refused, and the
//! refusal's advice works where it says to run it.

mod support;

use serde_json::{Value, json};
use support::linked::{go_offline, go_online, working};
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

mod given_two_workspace_instructions_an_edit_made_the_same {
    use super::*;

    fn setup() -> (Env, String, String) {
        let env = Env::with_session();
        let place = ["--layer", "workspace", "--cadence", "start"];
        let place = [&place[..], &["--session", "s1"]].concat();
        let first = add(&env, RULE, &place);
        let second = add(&env, "Say it.", &place);
        let edit = ["instructions", "edit", &second, "--text", RULE];
        env.ok(&[&edit[..], &["--session", "s1"]].concat());
        (env, first, second)
    }

    #[test]
    fn when_they_are_listed_then_each_line_names_the_other_and_the_command_with_its_session() {
        let (env, first, second) = setup();

        let listed = env.ok(&["instructions", "list"]).stdout;

        let remove =
            format!("`orcnotes instructions remove {second} --reason <text> --session <name>`");
        assert_eq!(
            lines_with(&listed, RULE),
            [
                format!(
                    "- [workspace, start] {RULE} ({first})  same as {second}; remove one with {remove}"
                ),
                format!(
                    "- [workspace, start] {RULE} ({second})  same as {first}; remove one with {remove}"
                ),
            ]
        );
    }

    #[test]
    fn when_the_advised_command_is_run_then_only_the_first_is_left() {
        let (env, first, _) = setup();
        let listed = env.ok(&["instructions", "list"]).stdout;
        let command = advised(&lines_with(&listed, RULE)[0]);

        env.ok(&words(
            &command,
            &[("<text>", "Said twice."), ("<name>", "s1")],
        ));

        let left = env.ok(&["instructions", "list"]).stdout;
        assert_eq!(
            lines_with(&left, RULE),
            [format!("- [workspace, start] {RULE} ({first})")]
        );
    }
}

mod given_a_pending_friction_key_an_instruction_covers {
    use super::*;

    const LAYERS: [&[&str]; 3] = [
        &["--layer", "global"],
        &["--layer", "harness", "--harness", "claude-code"],
        &["--layer", "workspace"],
    ];

    #[test]
    fn when_a_settlement_adds_a_copy_then_the_refusals_commands_work_in_the_order_it_gives() {
        for layer in LAYERS {
            let env = Env::with_session();
            let set = ["workspace", "set", "--friction-after", "1"];
            let said = ["--user-said", "Add rules.", "--session", "s1"];
            env.ok(&[&set[..], &said].concat());
            let policy = ["friction", "policy", "set", "all", "instruct"];
            env.ok(&[&policy[..], &["--scope", "workspace"], &said].concat());
            let place = [layer, &["--cadence", "start", "--session", "s1"]].concat();
            add(&env, RULE, &place);
            let key = [
                "friction",
                "add",
                "shell",
                "--key",
                "why",
                "--session",
                "s1",
            ];
            env.ok(&key);
            let settle = ["friction", "settle", "why", "--outcome", "instruction"];
            let copy = ["--add-instruction", RULE];
            let refused = env.json(&[&settle[..], &copy, &place].concat());
            let message = refused["error"]["message"].as_str().unwrap();

            let ran = all_advised(message)
                .iter()
                .map(|command| {
                    let filled = [("<text>", "Say why, briefly."), ("<name>", "s1")];
                    let mut words = words(command, &filled);
                    // An agent may name its session on any of them.
                    if !words.contains(&"--session") {
                        words.extend(["--session", "s1"]);
                    }
                    let answer = env.json(&words);
                    let code = answer["error"]["code"].clone();
                    (words[..2].join(" "), code)
                })
                .collect::<Vec<_>>();

            assert_eq!(
                ran,
                [
                    ("friction settle".to_owned(), Value::Null),
                    ("instructions edit".to_owned(), Value::Null),
                ],
                "{layer:?}: {message}"
            );
        }
    }
}

mod given_an_instruction_pending_in_an_open_session {
    use super::*;

    /// Its ID, with it pending in `s2`.
    fn setup() -> (Env, String) {
        let env = Env::with_session();
        let id = add(&env, RULE, &GLOBAL);
        env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        (env, id)
    }

    #[test]
    fn when_a_copy_is_refused_then_it_says_the_edit_waits_for_the_acknowledgement() {
        let (env, id) = setup();

        let refused = adding(&env, RULE, &GLOBAL);

        let message = refused["error"]["message"].as_str().unwrap();
        let ends = format!(
            "follow {id}, or, once each open session {id} is pending in has acknowledged it, change what it says with `orcnotes instructions edit {id} --text <text>`"
        );
        assert!(message.ends_with(&ends), "{message}");
    }

    #[test]
    fn when_only_the_copy_an_edit_makes_is_pending_then_both_marks_say_its_removal_waits_for_it() {
        let (env, first) = setup();
        let second = add(&env, "Say it.", &GLOBAL);
        env.ok(&["session", "start", "s3", "--harness", "claude-code"]);
        env.ack_pending("s2");
        env.ack_pending("s3");
        env.ok(&["instructions", "edit", &second, "--text", RULE]);
        env.ok(&["session", "start", "s4", "--harness", "claude-code"]);
        env.ok(&["instructions", "ack", &first, "--session", "s4"]);

        let listed = env.ok(&["instructions", "list"]).stdout;

        let wait = format!(
            "once each open session {second} is pending in has acknowledged it, remove one with `orcnotes instructions remove {second} --reason <text>`"
        );
        assert_eq!(
            lines_with(&listed, RULE),
            [
                format!("- [global, start] {RULE} ({first})  same as {second}; {wait}"),
                format!("- [global, start] {RULE} ({second})  same as {first}; {wait}"),
            ]
        );
    }
}

mod given_the_same_global_instruction_added_on_both_machines_before_they_met {
    use super::*;

    struct Pair {
        _service: SyncService,
        mac: Env,
        pc: Env,
        macs: String,
        pcs: String,
    }

    fn setup() -> Pair {
        let (service, mac, pc) = machines();
        go_offline(&mac);
        let macs = add(&mac, RULE, &GLOBAL);
        let pcs = add(&pc, RULE, &GLOBAL);
        go_online(&mac);
        sync(&[&mac, &pc]);
        Pair {
            _service: service,
            mac,
            pc,
            macs,
            pcs,
        }
    }

    #[test]
    fn when_the_mac_lists_its_instructions_then_each_line_names_the_other_and_where_to_remove_one()
    {
        let Pair { mac, macs, pcs, .. } = &setup();

        let listed = mac.ok(&["instructions", "list"]).stdout;

        let remove = format!("`orcnotes instructions remove {pcs} --reason <text>` on pc");
        assert_eq!(
            lines_with(&listed, RULE),
            [
                format!(
                    "- [global · every machine, start] {RULE} ({macs})  same as {pcs} from pc; remove one with {remove}"
                ),
                format!(
                    "- [global · every machine · from pc, start] {RULE} ({pcs})  same as {macs}; remove one with {remove}"
                ),
            ]
        );
    }

    #[test]
    fn when_the_pc_reads_its_sessions_instructions_then_each_line_names_the_other_and_what_removes_one()
     {
        let Pair { pc, macs, pcs, .. } = &setup();

        let read = pc.ok(&["instructions", "--session", "s1"]).stdout;

        let remove = format!("`orcnotes instructions remove {pcs} --reason <text>`");
        assert_eq!(
            lines_with(&read, RULE),
            [
                format!(
                    "  [global · every machine, start] {RULE} ({pcs})  same as {macs} from mac; remove one with {remove}"
                ),
                format!(
                    "  [global · every machine · from mac, start] {RULE} ({macs})  same as {pcs}; remove one with {remove}"
                ),
            ]
        );
    }

    #[test]
    fn when_either_command_answers_in_json_then_same_as_holds_the_others_id_or_null() {
        let Pair { mac, macs, pcs, .. } = &setup();
        let session = ["instructions", "--session", "s1"];

        for (command, key) in [
            (&session[..], "global"),
            (&["instructions", "list"], "instructions"),
        ] {
            let answer = mac.json(command);
            let rows = answer["data"][key].as_array().unwrap();
            for row in rows {
                let other = match row["id"].as_str().unwrap() {
                    id if id == macs => json!(pcs),
                    id if id == pcs => json!(macs),
                    _ => Value::Null,
                };
                assert_eq!(row.get("same_as"), Some(&other), "{row}");
            }
        }
    }

    #[test]
    fn when_the_advised_command_is_run_where_it_says_then_neither_machine_has_a_copy_left() {
        let Pair { mac, pc, .. } = &setup();
        pc.ack_pending("s1");
        let listed = mac.ok(&["instructions", "list"]).stdout;
        let line = lines_with(&listed, RULE).remove(0);

        let command = advised(&line);
        pc.ok(&words(&command, &[("<text>", "Said twice.")]));
        sync(&[pc, mac]);

        let left = [mac, pc].map(|env| lines_with(&env.ok(&["instructions", "list"]).stdout, RULE));
        assert!(
            left.iter()
                .all(|lines| lines.len() == 1 && !lines[0].contains("same as")),
            "{left:?}"
        );
    }

    /// The pc's copy holds the mac's as it was when the pc acknowledged it,
    /// here since removed, so the pc's is the only one left.
    #[test]
    fn when_the_mac_lists_the_copy_of_a_pc_that_acknowledged_its_removed_one_then_none_is_marked() {
        let Pair { mac, pc, macs, .. } = &setup();
        pc.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        pc.ack_pending("s2");
        sync(&[pc, mac]);
        mac.ack_pending("s1");
        mac.ok(&["instructions", "remove", macs, "--reason", "Said twice."]);
        sync(&[pc, mac]);

        let listed = mac.ok(&["instructions", "list", "--machine", "pc"]).stdout;

        let lines = lines_with(&listed, RULE);
        assert!(
            lines.len() == 2 && lines.iter().all(|line| !line.contains("same as")),
            "{lines:?}"
        );
    }

    #[test]
    fn when_the_mac_lists_the_copy_of_a_pc_that_owns_two_then_they_are_to_be_removed_on_the_pc() {
        let Pair { mac, pc, pcs, .. } = &setup();
        let second = add(pc, "Say it.", &GLOBAL);
        pc.ok(&["instructions", "edit", &second, "--text", RULE]);
        sync(&[pc, mac]);

        let listed = mac.ok(&["instructions", "list", "--machine", "pc"]).stdout;

        let remove = format!("`orcnotes instructions remove {second} --reason <text>` on pc");
        assert_eq!(
            lines_with(&listed, RULE),
            [
                format!(
                    "- [global, start] {RULE} ({pcs})  same as {second}; remove one with {remove}"
                ),
                format!(
                    "- [global, start] {RULE} ({second})  same as {pcs}; remove one with {remove}"
                ),
            ]
        );
    }

    #[test]
    fn when_the_mac_lists_the_copy_of_a_pc_with_one_to_remove_pending_then_the_mark_says_it_waits()
    {
        let Pair { mac, pc, .. } = &setup();
        let second = add(pc, "Say it.", &GLOBAL);
        pc.ok(&["instructions", "edit", &second, "--text", RULE]);
        pc.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        sync(&[pc, mac]);

        let listed = mac.ok(&["instructions", "list", "--machine", "pc"]).stdout;

        let ends = format!(
            "; once each open session {second} is pending in has acknowledged it, remove one with `orcnotes instructions remove {second} --reason <text>` on pc"
        );
        let lines = lines_with(&listed, RULE);
        assert_eq!(
            lines.iter().filter(|line| line.ends_with(&ends)).count(),
            2,
            "{lines:?}"
        );
    }

    #[test]
    fn when_the_mac_lists_the_copy_of_a_pc_with_two_kept_to_the_pc_then_they_are_marked_as_the_pc_marks_them()
     {
        let Pair { mac, pc, .. } = &setup();
        let place = [
            "--layer",
            "machine",
            "--machine",
            "pc",
            "--cadence",
            "start",
        ];
        let first = add(pc, "Keep it.", &place);
        let second = add(pc, "Keep this.", &place);
        pc.ok(&["instructions", "edit", &second, "--text", "Keep it."]);
        sync(&[pc, mac]);

        let read = [
            mac.json(&["instructions", "list", "--machine", "pc"]),
            pc.json(&["instructions", "list"]),
        ];

        let marks = read.map(|listed| {
            let rows = listed["data"]["instructions"].as_array().unwrap();
            let kept = rows.iter().filter(|row| row["text"] == "Keep it.");
            kept.map(|row| (row["id"].clone(), row["same_as"].clone()))
                .collect::<Vec<_>>()
        });
        let each = vec![(json!(first), json!(second)), (json!(second), json!(first))];
        assert_eq!(marks, [each.clone(), each]);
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

/// The lines of `text` that hold `needle`.
fn lines_with(text: &str, needle: &str) -> Vec<String> {
    let lines = text.lines().filter(|line| line.contains(needle));
    lines.map(str::to_owned).collect()
}

/// The last command in backticks in `text`, its words split as a shell does.
fn advised(text: &str) -> Vec<String> {
    all_advised(text).pop().unwrap()
}

/// Every command in backticks in `text`, in order, split as a shell does.
fn all_advised(text: &str) -> Vec<Vec<String>> {
    let commands = text.split('`').skip(1).step_by(2);
    let words = commands.map(|command| {
        let mut words = shell_words(command);
        assert_eq!(words.remove(0), "orcnotes", "{command}");
        words
    });
    words.collect()
}

/// `command` with each placeholder filled as `filled` says.
fn words<'a>(command: &'a [String], filled: &[(&str, &'a str)]) -> Vec<&'a str> {
    let fill = |word: &'a String| {
        let given = filled.iter().find(|(placeholder, _)| placeholder == word);
        given.map_or(word.as_str(), |(_, value)| value)
    };
    command.iter().map(fill).collect()
}
