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
