//! Reading other machines' work through the CLI, and the refusals that
//! keep writes on the owning machine (sync-service FR-028, FR-029, FR-031).

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

/// The Mac: connected, with its repository's workspace `repo`, an entry its
/// session wrote, and a global instruction of its own, all sent.
fn mac(service: &SyncService) -> Env {
    let (_, token) = service.add_machine("mac");
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Ship the parser",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env.write(&["fog", "add", "Does it scale?"]);
    env.write(&["friction", "add", "slow-command", "--key", "build:slow"]);
    env.ok(&[
        "instructions",
        "add",
        "Run the linter before pushing.",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env.ok(&["sync", "now"]);
    env
}

/// The PC: connected, with only the workspace `notes`, made outside any
/// repository, and the Mac's work fetched into its copy.
fn pc(service: &SyncService) -> Env {
    let (_, token) = service.add_machine("pc");
    let env = Env::new();
    env.run_with(&env.outside(), &["init", "--workspace", "notes"], &[]);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env.ok(&["sync", "now"]);
    env
}

fn setup() -> (SyncService, Env, Env) {
    let service = SyncService::start();
    let mac = mac(&service);
    let pc = pc(&service);
    (service, mac, pc)
}

/// Runs `args` with `--json` outside any repository.
fn json_outside(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    env.run_with(&env.outside(), &all, &[]).json()
}

/// The bytes of every file in the PC's copy of the Mac but its lock.
fn copy_bytes(env: &Env) -> Vec<(String, Vec<u8>)> {
    let held = orcnotes::holders::Holdings::read(&env.data).unwrap();
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(&held.copies[0].dir)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name() != "apply.lock")
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                std::fs::read(entry.path()).unwrap_or_default(),
            )
        })
        .collect();
    files.sort();
    files
}

mod given_the_macs_workspace_held_on_the_pc {
    use super::*;

    #[test]
    fn when_an_entry_is_read_with_machine_then_it_comes_from_the_copy() {
        let (_service, _mac, pc) = setup();

        let shown = json_outside(
            &pc,
            &[
                "entry",
                "show",
                "e1",
                "--workspace",
                "repo",
                "--machine",
                "mac",
            ],
        );

        assert_eq!(shown["data"]["entry"]["title"], "Ship the parser");
    }

    #[test]
    fn when_an_entry_is_read_with_machine_then_held_on_names_the_mac() {
        let (_service, _mac, pc) = setup();

        let shown = json_outside(
            &pc,
            &[
                "entry",
                "show",
                "e1",
                "--workspace",
                "repo",
                "--machine",
                "mac",
            ],
        );

        assert_eq!(shown["held_on"]["machine"]["name"], "mac");
    }

    #[test]
    fn when_an_entry_is_read_with_machine_then_its_owner_names_session_harness_and_machine() {
        let (_service, _mac, pc) = setup();

        let shown = json_outside(
            &pc,
            &[
                "entry",
                "show",
                "e1",
                "--workspace",
                "repo",
                "--machine",
                "mac",
            ],
        );

        let owner = &shown["data"]["entry"]["owner"];
        assert_eq!(
            (
                &owner["session"],
                &owner["harness"],
                &owner["machine"]["name"]
            ),
            (&"s1".into(), &"claude-code".into(), &"mac".into())
        );
    }

    #[test]
    fn when_an_entry_is_read_with_machine_in_text_then_the_first_line_names_the_copy() {
        let (_service, _mac, pc) = setup();

        let run = pc.run_with(
            &pc.outside(),
            &[
                "entry",
                "show",
                "e1",
                "--workspace",
                "repo",
                "--machine",
                "mac",
            ],
            &[],
        );

        assert!(run.stdout.starts_with("From mac's read-only copy"));
    }

    #[test]
    fn when_an_entry_is_read_in_text_then_its_owner_line_names_the_mac() {
        let (_service, _mac, pc) = setup();

        let run = pc.run_with(
            &pc.outside(),
            &[
                "entry",
                "show",
                "e1",
                "--workspace",
                "repo",
                "--machine",
                "mac",
            ],
            &[],
        );

        assert!(run.stdout.contains("Owner: s1 (claude-code) on mac"));
    }

    #[test]
    fn when_its_sessions_are_listed_with_machine_then_each_names_the_mac() {
        let (_service, _mac, pc) = setup();

        let listed = json_outside(
            &pc,
            &["session", "list", "--workspace", "repo", "--machine", "mac"],
        );

        assert_eq!(listed["data"]["sessions"][0]["machine"]["name"], "mac");
    }

    #[test]
    fn when_its_map_is_read_with_machine_then_it_succeeds() {
        let (_service, _mac, pc) = setup();

        let mapped = json_outside(&pc, &["map", "--workspace", "repo", "--machine", "mac"]);

        assert_eq!(mapped["ok"], true);
    }

    #[test]
    fn when_it_is_read_then_the_copys_files_are_unchanged() {
        let (_service, _mac, pc) = setup();
        let before = copy_bytes(&pc);

        json_outside(
            &pc,
            &["entry", "list", "--workspace", "repo", "--machine", "mac"],
        );

        assert_eq!(copy_bytes(&pc), before);
    }

    #[test]
    fn when_it_is_named_without_machine_then_it_is_refused_as_another_machines() {
        let (_service, _mac, pc) = setup();

        let refused = json_outside(&pc, &["entry", "show", "e1", "--workspace", "repo"]);

        assert_eq!(
            (
                &refused["error"]["code"],
                &refused["error"]["details"]["machine"]
            ),
            (&"WORKSPACE_ON_OTHER_MACHINE".into(), &"mac".into())
        );
    }

    #[test]
    fn when_the_refusals_advice_is_followed_then_the_entry_is_read() {
        let (_service, _mac, pc) = setup();
        let refused = json_outside(&pc, &["entry", "show", "e1", "--workspace", "repo"]);
        let message = refused["error"]["message"].as_str().unwrap().to_owned();
        let advised = message.split('`').nth(1).unwrap();
        let words: Vec<&str> = advised.split(' ').skip(1).collect();

        let shown = pc.run_with(&pc.outside(), &words, &[]).json();

        assert_eq!(shown["data"]["entry"]["title"], "Ship the parser");
    }

    /// `--machine` after the `--` would be a second name (#407).
    #[test]
    fn when_the_refused_read_names_a_session_after_two_dashes_then_its_advice_reads_the_session() {
        let (_service, _mac, pc) = setup();
        let refused = json_outside(&pc, &["session", "show", "--workspace", "repo", "--", "s1"]);
        let message = refused["error"]["message"].as_str().unwrap().to_owned();
        let advised = support::shell_words(message.split('`').nth(1).unwrap());
        let words: Vec<&str> = advised.iter().skip(1).map(String::as_str).collect();

        let shown = pc.run_with(&pc.outside(), &words, &[]).json();

        assert_eq!(
            shown["data"]["session"]["name"], "s1",
            "{advised:?}: {shown}"
        );
    }

    #[test]
    fn when_a_write_names_it_then_it_is_refused_as_another_machines() {
        let (_service, _mac, pc) = setup();

        let refused = json_outside(
            &pc,
            &[
                "--session",
                "s1",
                "--workspace",
                "repo",
                "log",
                "add",
                "Done.",
            ],
        );

        assert_eq!(refused["error"]["code"], "WORKSPACE_ON_OTHER_MACHINE");
    }

    #[test]
    fn when_a_write_names_it_then_the_copy_is_unchanged() {
        let (_service, _mac, pc) = setup();
        let before = copy_bytes(&pc);

        json_outside(
            &pc,
            &[
                "--session",
                "s1",
                "--workspace",
                "repo",
                "log",
                "add",
                "Done.",
            ],
        );

        assert_eq!(copy_bytes(&pc), before);
    }

    #[test]
    fn when_a_write_is_given_machine_then_it_is_refused_as_invalid_input() {
        let (_service, _mac, pc) = setup();

        let refused = json_outside(
            &pc,
            &[
                "--session",
                "s1",
                "--workspace",
                "repo",
                "--machine",
                "mac",
                "log",
                "add",
                "Done.",
            ],
        );

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_an_unknown_machine_is_named_then_it_is_refused_as_machine_unknown() {
        let (_service, _mac, pc) = setup();

        let refused = json_outside(
            &pc,
            &[
                "entry",
                "list",
                "--workspace",
                "repo",
                "--machine",
                "laptop",
            ],
        );

        assert_eq!(refused["error"]["code"], "MACHINE_UNKNOWN");
    }

    #[test]
    fn when_a_reference_to_an_entry_is_built_then_it_names_the_mac() {
        let (_service, _mac, pc) = setup();

        let built = json_outside(
            &pc,
            &[
                "link",
                "entry",
                "e1",
                "--workspace",
                "repo",
                "--machine",
                "mac",
            ],
        );

        assert_eq!(built["data"]["reference"], "orcnotes://mac@repo/entry/e1");
    }

    #[test]
    fn when_the_reference_is_shown_on_the_pc_then_it_reads_the_copy() {
        let (_service, _mac, pc) = setup();

        let shown = json_outside(&pc, &["show", "orcnotes://mac@repo/entry/e1"]);

        assert_eq!(
            (
                &shown["data"]["entry"]["title"],
                &shown["held_on"]["machine"]["name"]
            ),
            (&"Ship the parser".into(), &"mac".into())
        );
    }

    #[test]
    fn when_the_reference_built_on_the_pc_is_shown_on_the_mac_then_it_reads_the_macs_own() {
        let (_service, mac, pc) = setup();
        let built = json_outside(
            &pc,
            &[
                "link",
                "entry",
                "e1",
                "--workspace",
                "repo",
                "--machine",
                "mac",
            ],
        );
        let reference = built["data"]["reference"].as_str().unwrap().to_owned();

        let shown = json_outside(&mac, &["show", &reference]);

        assert_eq!(
            (&shown["data"]["entry"]["title"], &shown["held_on"]),
            (&"Ship the parser".into(), &Value::Null)
        );
    }

    #[test]
    fn when_an_unqualified_reference_only_the_copy_holds_is_shown_then_it_reads_the_copy() {
        let (_service, _mac, pc) = setup();

        let shown = json_outside(&pc, &["show", "orcnotes://repo/entry/e1"]);

        assert_eq!(shown["held_on"]["machine"]["name"], "mac");
    }

    #[test]
    fn when_every_machines_workspaces_are_listed_then_the_macs_is_among_them() {
        let (_service, _mac, pc) = setup();

        let listed = json_outside(&pc, &["workspace", "list", "--all-machines"]);

        let names: Vec<(String, String)> = listed["data"]["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row["name"].as_str().unwrap().to_owned(),
                    row["machine"]["name"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        assert_eq!(
            names,
            [
                ("notes".to_owned(), "pc".to_owned()),
                ("repo".to_owned(), "mac".to_owned())
            ]
        );
    }

    #[test]
    fn when_every_machines_workspaces_are_listed_then_the_macs_carries_its_location() {
        let (_service, _mac, pc) = setup();

        let listed = json_outside(&pc, &["workspace", "list", "--all-machines"]);

        let macs = listed["data"]["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["machine"]["name"] == "mac")
            .unwrap();
        assert!(macs["location"]["path"].is_string(), "{macs}");
    }

    #[test]
    fn when_every_machines_instructions_are_listed_then_the_macs_global_one_is_labelled() {
        let (_service, _mac, pc) = setup();

        let listed = json_outside(&pc, &["instructions", "list", "--all-machines"]);

        let others = &listed["data"]["other_machines"][0];
        assert_eq!(
            (
                &others["machine"]["name"],
                &others["instructions"]["global"][0]["text"]
            ),
            (&"mac".into(), &"Run the linter before pushing.".into())
        );
    }

    #[test]
    fn when_the_macs_global_instruction_is_shown_by_reference_then_the_copy_is_read() {
        let (_service, _mac, pc) = setup();
        let listed = json_outside(&pc, &["instructions", "list", "--all-machines"]);
        let reference =
            listed["data"]["other_machines"][0]["instructions"]["global"][0]["reference"]
                .as_str()
                .unwrap()
                .to_owned();

        let shown = json_outside(&pc, &["show", &reference]);

        assert_eq!(
            shown["data"]["instruction"]["text"],
            "Run the linter before pushing."
        );
    }
}

#[test]
fn given_a_machine_that_isnt_connected_when_a_read_names_a_machine_then_it_is_refused_as_machine_unknown()
 {
    let env = Env::with_session();

    let refused = env.json(&["entry", "list", "--machine", "mac", "--workspace", "repo"]);

    assert_eq!(refused["error"]["code"], "MACHINE_UNKNOWN");
}

#[test]
fn given_a_read_of_this_machines_own_work_when_it_is_shown_then_held_on_is_null() {
    let env = Env::with_session();

    let listed = env.json(&["entry", "list"]);

    assert_eq!(listed["held_on"], Value::Null);
}

/// Every read that names a workspace takes `--machine` (FR-028, AC-024):
/// each reads the Mac's copy on the PC.
mod given_every_read_that_names_a_workspace {
    use super::*;

    const READS: &[&[&str]] = &[
        &["workspace", "show"],
        &["workspace", "list"],
        &["session", "list"],
        &["session", "show", "s1"],
        &["entry", "show", "e1"],
        &["entry", "list"],
        &["entry", "transitions", "e1"],
        &["entry", "history", "e1"],
        &["entry", "human-note", "e1"],
        &["entry", "diff", "e1", "1"],
        &["fog", "history", "f1"],
        &["friction", "show", "build:slow"],
        &["friction", "policy", "history"],
        &["checkpoint", "show", "--session", "s1"],
        &["retro", "--session", "s1"],
        &["workflow", "list"],
        &["workflow", "show", "work"],
        &["fog", "list"],
        &["map"],
        &["changes", "--since", "1d"],
        &["log", "--session", "s1"],
        &["friction", "list"],
        &["friction", "policy"],
        &["checkpoint", "list", "--session", "s1"],
        &["instructions", "list"],
        &["link", "entry", "e1"],
    ];

    #[test]
    fn when_each_is_run_with_machine_then_each_succeeds() {
        let (_service, _mac, pc) = setup();

        let failed: Vec<String> = READS
            .iter()
            .filter_map(|read| {
                let mut args = read.to_vec();
                args.extend(["--workspace", "repo", "--machine", "mac"]);
                let run = json_outside(&pc, &args);
                (run["ok"] != true).then(|| format!("{read:?}: {}", run["error"]))
            })
            .collect();

        assert_eq!(failed, Vec::<String>::new());
    }

    #[test]
    fn when_a_reference_is_shown_with_machine_then_it_is_refused_as_invalid_input() {
        let (_service, _mac, pc) = setup();

        let refused = json_outside(
            &pc,
            &["show", "orcnotes://repo/entry/e1", "--machine", "mac"],
        );

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn when_sync_status_is_given_machine_then_it_is_refused_as_invalid_input() {
        let (_service, _mac, pc) = setup();

        let refused = json_outside(&pc, &["sync", "status", "--machine", "mac"]);

        assert_eq!(refused["error"]["code"], "INVALID_INPUT");
    }
}

mod given_the_macs_work_read_in_text_on_the_pc {
    use super::*;

    fn text(pc: &Env, args: &[&str]) -> String {
        pc.run_with(&pc.outside(), args, &[]).stdout
    }

    #[test]
    fn when_its_sessions_are_listed_then_each_names_the_mac() {
        let (_service, _mac, pc) = setup();

        let listed = text(
            &pc,
            &["session", "list", "--workspace", "repo", "--machine", "mac"],
        );

        assert!(listed.contains("(claude-code, open, on mac)"), "{listed}");
    }

    #[test]
    fn when_its_entries_are_listed_then_each_names_its_owner() {
        let (_service, _mac, pc) = setup();

        let listed = text(
            &pc,
            &["entry", "list", "--workspace", "repo", "--machine", "mac"],
        );

        assert!(
            listed.contains("(session s1 (claude-code) on mac"),
            "{listed}"
        );
    }
}

/// The PC's own repository, whose workspace isn't the one it names on the
/// Mac (agent-paper-cuts FR-060).
mod given_the_macs_instructions_listed_inside_another_repository {
    use super::*;

    const LIST: &[&str] = &["instructions", "list", "--workspace", "repo"];

    fn setup() -> (SyncService, Env, Env) {
        let (service, mac, pc) = super::setup();
        mac.ok(&[
            "instructions",
            "add",
            "Ask before a release.",
            "--layer",
            "workspace",
            "--cadence",
            "start",
            "--session",
            "s1",
        ]);
        mac.ok(&["sync", "now"]);
        pc.ok(&["init", "--name", "other"]);
        pc.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    #[test]
    fn when_the_workspace_and_the_machine_are_named_then_it_prints_what_it_prints_outside() {
        let (_service, _mac, pc) = setup();
        let args = [LIST, &["--machine", "mac"]].concat();

        let inside = pc.ok(&args).stdout;

        assert!(inside.contains("Ask before a release."), "{inside}");
        assert_eq!(inside, pc.run_with(&pc.outside(), &args, &[]).stdout);
    }

    #[test]
    fn when_the_mac_has_no_such_workspace_then_it_is_refused_as_not_found() {
        let (_service, _mac, pc) = setup();
        let args = ["--workspace", "nowhere", "--machine", "mac"];
        let refused = pc.json(&[&["instructions", "list"][..], &args].concat());
        assert_eq!(refused["error"]["code"], "WORKSPACE_NOT_FOUND");
    }
}

#[test]
fn given_the_macs_global_instruction_when_its_link_is_built_with_machine_then_it_names_the_mac() {
    let (_service, _mac, pc) = setup();
    let listed = json_outside(&pc, &["instructions", "list", "--all-machines"]);
    let id = listed["data"]["other_machines"][0]["instructions"]["global"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let built = json_outside(
        &pc,
        &[
            "link",
            "instruction",
            &id,
            "--workspace",
            "repo",
            "--machine",
            "mac",
        ],
    );

    assert_eq!(
        built["data"]["reference"],
        format!("orcnotes://mac@/instruction/{id}")
    );
}

#[test]
fn given_every_machines_workspaces_listed_while_reading_the_mac_then_the_pcs_own_are_listed_too() {
    let (_service, _mac, pc) = setup();

    let listed = json_outside(
        &pc,
        &[
            "workspace",
            "list",
            "--all-machines",
            "--workspace",
            "repo",
            "--machine",
            "mac",
        ],
    );

    let names: Vec<&str> = listed["data"]["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["notes", "repo"]);
}

#[test]
fn given_a_workspace_only_the_mac_holds_when_init_copies_from_it_then_the_advice_doesnt_send_it_to_the_mac()
 {
    let (_service, _mac, pc) = setup();

    let refused = json_outside(&pc, &["init", "--workspace", "copied", "--from", "repo"]);

    let message = refused["error"]["message"].as_str().unwrap();
    assert!(
        refused["error"]["code"] == "WORKSPACE_ON_OTHER_MACHINE"
            && !message.contains("run this there"),
        "{refused}"
    );
}

/// Two other machines each hold a global instruction with the same number,
/// and this machine has none (AC-027). Machines number by slot from phase 5
/// (FR-035), so only a machine not yet updated still clashes: Arch's copy
/// takes the Mac's number, as an older build would have given it.
#[test]
fn given_two_machines_global_instructions_with_one_number_when_its_reference_is_shown_then_it_is_ambiguous()
 {
    let service = SyncService::start();
    let mac = mac(&service);
    let (_, token) = service.add_machine("arch");
    let arch = Env::with_session();
    arch.ok(&[
        "instructions",
        "add",
        "Run the linter before pushing.",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    arch.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    arch.ok(&["sync", "now"]);
    let pc = pc(&service);
    let id =
        json_outside(&mac, &["instructions", "list", "--layer", "global"])["data"]["instructions"]
            [0]["id"]
            .as_str()
            .unwrap()
            .to_owned();
    let held = orcnotes::holders::Holdings::read(&pc.data).unwrap();
    let arch_copy = held
        .copies
        .iter()
        .find(|copy| copy.machine.name == "arch")
        .unwrap();
    let conn = rusqlite::Connection::open(arch_copy.dir.join("orcnotes.db")).unwrap();
    orcnotes_core::sync::scope::register(&conn).unwrap();
    conn.execute(
        "UPDATE instructions SET number = ?1 WHERE workspace_id IS NULL",
        [id[1..].parse::<i64>().unwrap()],
    )
    .unwrap();
    drop(conn);

    let refused = json_outside(&pc, &["show", &format!("orcnotes:///instruction/{id}")]);

    assert_eq!(refused["error"]["code"], "REFERENCE_AMBIGUOUS");
}

#[test]
fn given_a_machine_named_with_a_space_when_its_workspace_is_named_without_machine_then_the_advice_quotes_it()
 {
    let service = SyncService::start();
    let (_, token) = service.add_machine("MacBook Pro");
    let mac = Env::with_session();
    mac.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    mac.ok(&["sync", "now"]);
    let pc = pc(&service);

    let refused = json_outside(&pc, &["entry", "list", "--workspace", "repo"]);

    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("--machine 'MacBook Pro'"),
        "{refused}"
    );
}

mod given_every_machines_workspaces_listed_in_text {
    use super::*;

    /// The line over the workspaces of the other machine, named `name`.
    fn heading(name: &str) -> String {
        let service = SyncService::start();
        let (_, token) = service.add_machine(name);
        let theirs = Env::with_session();
        let url = service.url();
        let share = "--share-workspaces";
        theirs.ok(&["sync", "connect", &url, "--token", &token, share]);
        theirs.ok(&["sync", "now"]);
        let pc = pc(&service);
        let list = ["workspace", "list", "--all-machines"];
        let listed = pc.run_with(&pc.outside(), &list, &[]).stdout;
        let heading = listed.lines().find(|line| line.starts_with("On "));
        heading.unwrap().to_owned()
    }

    #[test]
    fn then_a_machine_with_a_plain_name_has_the_flag_that_reads_it() {
        assert_eq!(
            heading("mac"),
            "On mac, read-only (read with --machine mac):"
        );
    }

    #[test]
    fn then_a_machine_whose_name_needs_quoting_has_the_flag_with_it_quoted() {
        assert_eq!(
            heading("-Ana's Mac"),
            r"On -Ana's Mac, read-only (read with --machine='-Ana'\''s Mac'):"
        );
    }
}

/// A read that doesn't take `--machine` names the machine to run it on
/// rather than advising `--machine` (review round 2, N2).
mod given_a_session_check_naming_the_macs_workspace_on_the_pc {
    use super::*;

    const CHECK: &[&str] = &["session", "check", "--workspace", "repo", "--session", "s1"];

    #[test]
    fn when_it_is_refused_then_the_advice_doesnt_name_machine() {
        let (_service, _mac, pc) = setup();

        let refused = json_outside(&pc, CHECK);

        let message = refused["error"]["message"].as_str().unwrap();
        assert!(
            refused["error"]["code"] == "WORKSPACE_ON_OTHER_MACHINE"
                && !message.contains("--machine"),
            "{refused}"
        );
    }

    #[test]
    fn when_the_advice_is_followed_on_the_mac_then_it_runs() {
        let (_service, mac, pc) = setup();
        json_outside(&pc, CHECK);

        let run = mac.json(&["session", "check", "--session", "s1"]);

        assert_eq!(run["ok"], true, "{run}");
    }
}

/// The Mac's copy on the PC is being rebuilt (review round 3 of #132, L1).
#[test]
fn given_a_copy_being_rebuilt_when_a_name_only_it_may_hold_is_read_then_it_is_refused_as_busy() {
    let (_service, _mac, pc) = setup();
    let held = orcnotes::holders::Holdings::read(&pc.data).unwrap();
    std::fs::write(held.copies[0].dir.join(orcnotes::copies::REBUILDING), b"").unwrap();

    let refused = json_outside(&pc, &["entry", "show", "e1", "--workspace", "repo"]);

    assert_eq!(refused["error"]["code"], "DATABASE_BUSY");
}

/// The same, on a PC that then disconnected, whose `sync now` would refuse
/// (review of #133, L-b).
mod given_a_copy_being_rebuilt_on_a_machine_that_disconnected {
    use super::*;

    fn refused() -> Value {
        let (_service, _mac, pc) = setup();
        let held = orcnotes::holders::Holdings::read(&pc.data).unwrap();
        std::fs::write(held.copies[0].dir.join(orcnotes::copies::REBUILDING), b"").unwrap();
        pc.ok(&["sync", "disconnect", "--reason", "Travelling."]);
        json_outside(&pc, &["entry", "show", "e1", "--workspace", "repo"])
    }

    #[test]
    fn when_a_name_only_it_may_hold_is_read_then_it_is_refused_as_not_found() {
        assert_eq!(refused()["error"]["code"], "WORKSPACE_NOT_FOUND");
    }

    #[test]
    fn when_a_name_only_it_may_hold_is_read_then_the_refusal_names_the_copy_being_rebuilt() {
        assert_eq!(
            refused()["error"]["details"]["rebuilding"][0]["name"],
            "mac"
        );
    }

    #[test]
    fn when_a_name_only_it_may_hold_is_read_then_the_refusal_doesnt_advise_sync_now() {
        let refused = refused();

        assert!(
            !refused["error"]["message"]
                .as_str()
                .unwrap()
                .contains("sync now"),
            "{refused}"
        );
    }
}

/// The Mac deleted its `repo`, and the PC's copy received the delete
/// (workspace-delete FR-008, FR-011): a read of the Mac's `repo` on the PC
/// is refused as deleted there, and says nothing on the PC needs doing.
#[cfg(unix)]
mod given_the_mac_deleted_its_workspace_held_on_the_pc {
    use super::*;
    use support::terminal::{Stdout, run_at_terminal};

    fn act() -> (SyncService, Env, Env) {
        let (service, mac, pc) = setup();
        let deleted = run_at_terminal(
            &mac,
            &mac.repo,
            &["workspace", "delete", "repo"],
            b"repo\n",
            Stdout::Terminal,
        );
        assert_eq!(deleted.code, 0, "{deleted:?}");
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    #[test]
    fn when_it_is_read_with_machine_then_it_is_refused_as_deleted() {
        let (_service, _mac, pc) = act();

        let refused = json_outside(
            &pc,
            &["entry", "list", "--machine", "mac", "--workspace", "repo"],
        );

        assert_eq!(refused["error"]["code"], "WORKSPACE_DELETED");
    }

    #[test]
    fn when_its_reference_is_shown_then_it_is_refused_as_deleted() {
        let (_service, _mac, pc) = act();

        let refused = json_outside(&pc, &["show", "orcnotes://mac@repo"]);

        assert_eq!(refused["error"]["code"], "WORKSPACE_DELETED");
    }

    #[test]
    fn when_it_is_read_with_machine_then_the_message_says_nothing_here_needs_doing() {
        let (_service, _mac, pc) = act();

        let refused = json_outside(
            &pc,
            &["entry", "list", "--machine", "mac", "--workspace", "repo"],
        );

        assert!(
            refused["error"]["message"]
                .as_str()
                .unwrap()
                .ends_with("Nothing on this machine needs doing."),
            "{refused}"
        );
    }
}
