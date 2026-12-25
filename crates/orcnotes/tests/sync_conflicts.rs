//! Sync conflicts in a linked workspace (sync-service FR-020, AC-017;
//! ADR 0028), through the in-process sync service: the mac, whose
//! workspace `repo` is, with the session s1 and its entry e1; the pc, a
//! checkout of the same repository that links it, with the session p1; and
//! the box, connected but linking nothing, which holds the workspace in its
//! read-only copy of the mac.
//!
//! An operation that no longer fits where the service ordered it becomes a
//! sync conflict, `sc<N>` after its place in the service's order, on every
//! machine and in the box's copy, which records it rather than stop. It
//! holds its session, with the session's later operations, until the
//! session's agent settles it with `sync settle --redo` or `--drop`.
// Only a build that shares workspaces between machines runs these.
#![cfg(feature = "sharing")]

mod support;

use serde_json::{Value, json};
use support::Env;
use support::sync_service::SyncService;

const ORIGIN: &str = "git@github.com:Acme/App.git";
const WHY: &str = "The mac deleted the entry the lines were about.";

fn set_origin(env: &Env) {
    std::fs::write(
        env.repo.join(".git/config"),
        format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {ORIGIN}\n"),
    )
    .unwrap();
}

fn connect(env: &Env, service: &SyncService, token: &str) {
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        token,
        "--share-workspaces",
    ]);
}

/// The three machines, caught up.
struct Machines {
    _service: SyncService,
    mac: Env,
    pc: Env,
    bx: Env,
}

impl Machines {
    /// Each machine syncs, the given ones first, then the rest in the
    /// order mac, pc, box, and the mac and pc once more, so every machine
    /// has received every operation.
    fn sync_all(&self) {
        for env in [&self.mac, &self.pc, &self.bx, &self.mac, &self.pc] {
            env.ok(&["sync", "now"]);
        }
    }
}

/// The mac, with the workspace `repo`, its session s1 and the entry e1;
/// the pc, linked to it, with its session p1; and the box; all caught up.
fn setup() -> Machines {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let mac = Env::new();
    set_origin(&mac);
    mac.ok(&["init"]);
    mac.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    mac.ack_pending("s1");
    mac.write(&[
        "entry",
        "add",
        "Ship the parser",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    connect(&mac, &service, &token);
    mac.ok(&["sync", "now"]);
    let (_, token) = service.add_machine("pc");
    let pc = Env::new();
    set_origin(&pc);
    connect(&pc, &service, &token);
    pc.ok(&["sync", "now"]);
    pc.ok(&[
        "workspace",
        "link",
        "repo",
        "--reason",
        "Work on the parser from the pc too.",
    ]);
    pc.ok(&["session", "start", "p1", "--harness", "codex"]);
    pc.ack_pending("p1");
    pc.ok(&["sync", "now"]);
    let (_, token) = service.add_machine("box");
    let bx = Env::new();
    connect(&bx, &service, &token);
    let machines = Machines {
        _service: service,
        mac,
        pc,
        bx,
    };
    machines.sync_all();
    machines
}

/// Runs a command in `session` with `--json`, requiring success.
fn json_in(env: &Env, session: &str, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--session", session];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(run.code, 0, "{all:?} failed: {}{}", run.stdout, run.stderr);
    run.json()
}

/// Runs a command with `--json`, requiring success, and returns its data.
fn json(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(run.code, 0, "{all:?} failed: {}{}", run.stdout, run.stderr);
    run.json()["data"].clone()
}

/// Runs a command with `--json` that must be refused, and returns its
/// error.
fn refused(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_ne!(run.code, 0, "{all:?} succeeded: {}", run.stdout);
    run.json()["error"].clone()
}

/// The sync conflicts `env` lists.
fn conflicts(env: &Env) -> Vec<Value> {
    json(env, &["sync", "show"])["conflicts"]
        .as_array()
        .unwrap()
        .clone()
}

/// The IDs of the sync conflicts `env` lists.
fn ids(env: &Env) -> Vec<String> {
    conflicts(env)
        .iter()
        .map(|conflict| conflict["id"].as_str().unwrap().to_owned())
        .collect()
}

/// The one sync conflict the pc lists.
fn the_conflict(machines: &Machines) -> Value {
    let listed = conflicts(&machines.pc);
    assert_eq!(listed.len(), 1, "{listed:?}");
    listed[0].clone()
}

/// The texts of the log lines `env` holds of the workspace, its own or,
/// on the box, in its copy of the mac.
fn log_texts(env: &Env, copy: bool) -> Vec<String> {
    let args: &[&str] = if copy {
        &["--machine", "mac", "--workspace", "repo", "log"]
    } else {
        &["log"]
    };
    json(env, args)["log_lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["text"].as_str().unwrap().to_owned())
        .collect()
}

/// Whether the box's copy of the mac stopped.
fn box_copy_stopped(bx: &Env) -> bool {
    let copy = bx.data.join("sync").join("machines");
    std::fs::read_dir(&copy).unwrap().any(|dir| {
        let db = dir.unwrap().path().join("orcnotes.db");
        db.exists()
            && rusqlite::Connection::open(&db)
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM sync_state WHERE key = 'copy_stopped'",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap()
                > 0
    })
}

/// The mac drops and deletes e1 and syncs; the pc, before receiving it,
/// logs a line about e1 in p1 and a second line after it, and syncs; then
/// every machine catches up.
fn lines_about_a_deleted_entry() -> Machines {
    let machines = setup();
    let Machines { mac, pc, .. } = &machines;
    json_in(
        mac,
        "s1",
        &[
            "entry",
            "status",
            "e1",
            "dropped",
            "--reason",
            "Shipped elsewhere.",
        ],
    );
    json_in(
        mac,
        "s1",
        &["entry", "delete", "e1", "--reason", "Shipped."],
    );
    mac.ok(&["sync", "now"]);
    json_in(
        pc,
        "p1",
        &["log", "add", "Parsed the first file.", "--entry", "e1"],
    );
    json_in(pc, "p1", &["log", "add", "Parsed the second file."]);
    machines.sync_all();
    machines
}

mod given_the_pc_logged_about_an_entry_the_mac_deleted {
    use super::*;

    mod when_every_machine_catches_up {
        use super::*;

        #[test]
        fn then_the_pc_lists_one_conflict() {
            let machines = lines_about_a_deleted_entry();

            assert_eq!(ids(&machines.pc).len(), 1);
        }

        #[test]
        fn then_its_id_is_sc_and_a_number() {
            let machines = lines_about_a_deleted_entry();

            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();

            assert!(
                id.strip_prefix("sc")
                    .is_some_and(|n| n.parse::<u64>().is_ok()),
                "{id}"
            );
        }

        #[test]
        fn then_it_names_the_refusal() {
            let machines = lines_about_a_deleted_entry();

            assert_eq!(the_conflict(&machines)["code"], "ENTRY_DELETED");
        }

        #[test]
        fn then_it_names_the_session_it_holds() {
            let machines = lines_about_a_deleted_entry();

            assert_eq!(the_conflict(&machines)["session"], "p1");
        }

        #[test]
        fn then_it_holds_both_lines() {
            let machines = lines_about_a_deleted_entry();

            let held = the_conflict(&machines)["held"].as_array().unwrap().len();

            assert_eq!(held, 2);
        }

        #[test]
        fn then_it_gives_the_exact_settle_commands() {
            let machines = lines_about_a_deleted_entry();
            let conflict = the_conflict(&machines);
            let id = conflict["id"].as_str().unwrap();

            assert_eq!(
                conflict["commands"],
                serde_json::json!([
                    format!("orcnotes sync settle {id} --redo --reason <why>"),
                    format!("orcnotes sync settle {id} --drop --reason <why>"),
                ])
            );
        }

        #[test]
        fn then_the_mac_lists_the_same_conflict() {
            let machines = lines_about_a_deleted_entry();

            assert_eq!(ids(&machines.mac), ids(&machines.pc));
        }

        #[test]
        fn then_the_boxs_copy_lists_the_same_conflict() {
            let machines = lines_about_a_deleted_entry();

            assert_eq!(ids(&machines.bx), ids(&machines.pc));
        }

        #[test]
        fn then_the_box_names_the_copy_it_lists_it_from() {
            let machines = lines_about_a_deleted_entry();

            assert_eq!(conflicts(&machines.bx)[0]["copy"], "mac");
        }

        #[test]
        fn then_the_box_gives_no_settle_commands() {
            let machines = lines_about_a_deleted_entry();

            assert_eq!(
                conflicts(&machines.bx)[0]["commands"],
                serde_json::json!([])
            );
        }

        #[test]
        fn then_the_boxs_copy_doesnt_stop() {
            let machines = lines_about_a_deleted_entry();

            assert!(!box_copy_stopped(&machines.bx));
        }

        #[test]
        fn then_the_pc_holds_neither_line() {
            let machines = lines_about_a_deleted_entry();

            assert_eq!(log_texts(&machines.pc, false), Vec::<String>::new());
        }

        #[test]
        fn then_the_mac_holds_neither_line() {
            let machines = lines_about_a_deleted_entry();

            assert_eq!(log_texts(&machines.mac, false), Vec::<String>::new());
        }

        #[test]
        fn then_sync_show_with_the_id_shows_it() {
            let machines = lines_about_a_deleted_entry();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();

            let shown = json(&machines.pc, &["sync", "show", &id]);

            assert_eq!(shown["conflict"]["id"], id.as_str());
        }
    }

    mod when_the_pc_writes_in_the_held_session {
        use super::*;

        fn act() -> (Machines, Value) {
            let machines = lines_about_a_deleted_entry();
            let error = refused(
                &machines.pc,
                &["--session", "p1", "log", "add", "Parsed the third file."],
            );
            (machines, error)
        }

        #[test]
        fn then_it_is_refused_as_held_by_a_conflict() {
            let (_machines, error) = act();

            assert_eq!(error["code"], "SYNC_CONFLICT_PENDING");
        }

        #[test]
        fn then_the_refusal_names_the_settle_command() {
            let (machines, error) = act();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();

            assert!(
                error["message"].as_str().unwrap().contains(&format!(
                    "`orcnotes sync settle {id} --redo --reason <why>`"
                )),
                "{error}"
            );
        }
    }

    /// Review of PR #212, H2: every session write in the held session is
    /// refused, not only those that go through the acting session's
    /// write.
    mod when_the_pc_changes_instructions_or_friction_policy_in_the_held_session {
        use super::*;

        /// The conflict on the pc, with a workspace instruction the mac
        /// added since, by its ID on the pc.
        fn held_with_an_instruction() -> (Machines, String) {
            let machines = lines_about_a_deleted_entry();
            json_in(
                &machines.mac,
                "s1",
                &[
                    "instructions",
                    "add",
                    "Read the plan.",
                    "--layer",
                    "workspace",
                    "--cadence",
                    "start",
                ],
            );
            machines.sync_all();
            let id = json(&machines.pc, &["instructions", "list"])["instructions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|instruction| instruction["text"] == "Read the plan.")
                .map(|instruction| instruction["id"].as_str().unwrap().to_owned())
                .expect("the pc holds the mac's instruction");
            (machines, id)
        }

        fn refused_in_p1(machines: &Machines, args: &[&str]) -> Value {
            let mut all = vec!["--session", "p1"];
            all.extend_from_slice(args);
            refused(&machines.pc, &all)
        }

        #[test]
        fn then_instructions_add_is_refused_as_held() {
            let machines = lines_about_a_deleted_entry();

            let error = refused_in_p1(
                &machines,
                &[
                    "instructions",
                    "add",
                    "Probe instruction.",
                    "--layer",
                    "workspace",
                    "--cadence",
                    "start",
                ],
            );

            assert_eq!(error["code"], "SYNC_CONFLICT_PENDING");
        }

        #[test]
        fn then_instructions_edit_is_refused_as_held() {
            let (machines, id) = held_with_an_instruction();

            let error = refused_in_p1(
                &machines,
                &[
                    "instructions",
                    "edit",
                    &id,
                    "--text",
                    "Read the whole plan.",
                ],
            );

            assert_eq!(error["code"], "SYNC_CONFLICT_PENDING");
        }

        #[test]
        fn then_instructions_remove_is_refused_as_held() {
            let (machines, id) = held_with_an_instruction();

            let error = refused_in_p1(
                &machines,
                &["instructions", "remove", &id, "--reason", "Not needed."],
            );

            assert_eq!(error["code"], "SYNC_CONFLICT_PENDING");
        }

        #[test]
        fn then_friction_policy_set_is_refused_as_held() {
            let machines = lines_about_a_deleted_entry();

            let error = refused_in_p1(
                &machines,
                &[
                    "friction",
                    "policy",
                    "set",
                    "shell",
                    "fix",
                    "--scope",
                    "workspace",
                    "--user-said",
                    "Fix shell friction here.",
                ],
            );

            assert_eq!(error["code"], "SYNC_CONFLICT_PENDING");
        }

        #[test]
        fn then_friction_policy_clear_is_refused_as_held() {
            let machines = lines_about_a_deleted_entry();

            let error = refused_in_p1(
                &machines,
                &[
                    "friction",
                    "policy",
                    "clear",
                    "shell",
                    "--scope",
                    "workspace",
                    "--user-said",
                    "Go back to the default.",
                ],
            );

            assert_eq!(error["code"], "SYNC_CONFLICT_PENDING");
        }
    }

    /// Review of PR #212, L: a rewind of the session's start unlinks the
    /// conflict from the session's row, which its start applied again
    /// makes anew.
    mod when_the_conflict_no_longer_names_its_sessions_row_and_the_pc_drops_it {
        use super::*;

        #[test]
        fn then_the_settle_acts_in_the_session_it_holds() {
            let machines = lines_about_a_deleted_entry();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();
            machines
                .pc
                .sql("UPDATE sync_conflicts SET session_id = NULL");

            let run = machines
                .pc
                .ok(&["--json", "sync", "settle", &id, "--drop", "--reason", WHY]);

            assert_eq!(run.json()["session"], "p1");
        }
    }

    mod when_the_pc_runs_the_sync_commands_while_held {
        use super::*;

        #[test]
        fn then_sync_now_runs() {
            let machines = lines_about_a_deleted_entry();

            assert_eq!(machines.pc.run(&["sync", "now"]).code, 0);
        }

        #[test]
        fn then_sync_status_runs() {
            let machines = lines_about_a_deleted_entry();

            assert_eq!(machines.pc.run(&["sync", "status"]).code, 0);
        }
    }

    mod when_the_pc_drops_it {
        use super::*;

        fn act() -> Machines {
            let machines = lines_about_a_deleted_entry();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();
            json(
                &machines.pc,
                &["sync", "settle", &id, "--drop", "--reason", WHY],
            );
            machines.sync_all();
            machines
        }

        #[test]
        fn then_the_pc_lists_no_conflict() {
            let machines = act();

            assert_eq!(ids(&machines.pc), Vec::<String>::new());
        }

        #[test]
        fn then_the_mac_lists_no_conflict() {
            let machines = act();

            assert_eq!(ids(&machines.mac), Vec::<String>::new());
        }

        #[test]
        fn then_the_box_lists_no_conflict() {
            let machines = act();

            assert_eq!(ids(&machines.bx), Vec::<String>::new());
        }

        #[test]
        fn then_the_session_writes_again() {
            let machines = act();

            let written =
                machines
                    .pc
                    .run(&["--session", "p1", "log", "add", "Parsed the third file."]);

            assert_eq!(written.code, 0, "{}", written.stdout);
        }

        #[test]
        fn then_the_mac_holds_neither_line() {
            let machines = act();

            assert_eq!(log_texts(&machines.mac, false), Vec::<String>::new());
        }

        #[test]
        fn then_the_pc_holds_neither_line() {
            let machines = act();

            assert_eq!(log_texts(&machines.pc, false), Vec::<String>::new());
        }
    }

    mod when_the_mac_restores_e1_and_the_pc_redoes_it {
        use super::*;

        fn act() -> Machines {
            let machines = lines_about_a_deleted_entry();
            json_in(
                &machines.mac,
                "s1",
                &[
                    "entry",
                    "restore",
                    "e1",
                    "--reason",
                    "The pc still logs it.",
                ],
            );
            machines.sync_all();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();
            json(
                &machines.pc,
                &["sync", "settle", &id, "--redo", "--reason", WHY],
            );
            machines.sync_all();
            machines
        }

        fn both() -> Vec<String> {
            vec![
                "Parsed the first file.".to_owned(),
                "Parsed the second file.".to_owned(),
            ]
        }

        #[test]
        fn then_the_pc_holds_both_lines() {
            let machines = act();

            let mut texts = log_texts(&machines.pc, false);
            texts.sort();

            assert_eq!(texts, both());
        }

        #[test]
        fn then_the_mac_holds_both_lines() {
            let machines = act();

            let mut texts = log_texts(&machines.mac, false);
            texts.sort();

            assert_eq!(texts, both());
        }

        #[test]
        fn then_the_boxs_copy_holds_both_lines() {
            let machines = act();

            let mut texts = log_texts(&machines.bx, true);
            texts.sort();

            assert_eq!(texts, both());
        }

        #[test]
        fn then_no_machine_lists_a_conflict() {
            let machines = act();

            let listed: Vec<Vec<String>> = [&machines.mac, &machines.pc, &machines.bx]
                .into_iter()
                .map(ids)
                .collect();

            assert_eq!(listed, vec![Vec::<String>::new(); 3]);
        }
    }

    mod when_the_pc_redoes_it_while_e1_is_still_deleted {
        use super::*;

        fn act() -> (Machines, Value) {
            let machines = lines_about_a_deleted_entry();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();
            let error = refused(
                &machines.pc,
                &["sync", "settle", &id, "--redo", "--reason", WHY],
            );
            (machines, error)
        }

        #[test]
        fn then_it_is_refused_with_the_operations_refusal() {
            let (_machines, error) = act();

            assert_eq!(error["code"], "ENTRY_DELETED");
        }

        #[test]
        fn then_the_conflict_stays() {
            let (machines, _error) = act();

            assert_eq!(ids(&machines.pc).len(), 1);
        }
    }

    mod when_the_pc_settles_it_again {
        use super::*;

        #[test]
        fn then_it_is_refused_as_no_change() {
            let machines = lines_about_a_deleted_entry();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();
            json(
                &machines.pc,
                &["sync", "settle", &id, "--drop", "--reason", WHY],
            );

            let error = refused(
                &machines.pc,
                &["sync", "settle", &id, "--drop", "--reason", WHY],
            );

            assert_eq!(error["code"], "NO_CHANGE");
        }
    }

    mod when_the_mac_settles_the_pcs_conflict {
        use super::*;

        #[test]
        fn then_it_is_refused_naming_the_pc() {
            let machines = lines_about_a_deleted_entry();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();

            let error = refused(
                &machines.mac,
                &["sync", "settle", &id, "--drop", "--reason", WHY],
            );

            assert!(
                error["message"].as_str().unwrap().contains("on pc"),
                "{error}"
            );
        }
    }

    mod when_the_pc_settles_naming_a_session {
        use super::*;

        #[test]
        fn then_it_is_refused() {
            let machines = lines_about_a_deleted_entry();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();

            let error = refused(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "sync",
                    "settle",
                    &id,
                    "--drop",
                    "--reason",
                    WHY,
                ],
            );

            assert_eq!(error["code"], "INVALID_INPUT");
        }
    }
}

/// The mac drops and deletes e1, writes more than one transaction of the
/// pc's catch-up applies, restores e1, and syncs; the pc, before receiving
/// any of it, logs a line about e1 in p1 and a second line, and syncs; then
/// every machine catches up. The pc's lines conflict when it applies them
/// again partway, after the delete, but the service orders them after the
/// restore, where they fit (review of PR #212, H1).
fn lines_about_an_entry_the_mac_deleted_and_restored() -> Machines {
    let machines = setup();
    let Machines { mac, pc, .. } = &machines;
    mac.relax_context_check();
    json_in(
        mac,
        "s1",
        &[
            "entry",
            "status",
            "e1",
            "dropped",
            "--reason",
            "Shipped elsewhere.",
        ],
    );
    json_in(
        mac,
        "s1",
        &["entry", "delete", "e1", "--reason", "Shipped."],
    );
    for number in 0..55 {
        json_in(mac, "s1", &["log", "add", &format!("Note {number}.")]);
    }
    json_in(
        mac,
        "s1",
        &["entry", "restore", "e1", "--reason", "Back in scope."],
    );
    mac.ok(&["sync", "now"]);
    json_in(
        pc,
        "p1",
        &["log", "add", "Parsed the first file.", "--entry", "e1"],
    );
    json_in(pc, "p1", &["log", "add", "Parsed the second file."]);
    machines.sync_all();
    machines
}

mod given_the_pcs_lines_conflict_partway_but_fit_where_the_service_ordered_them {
    use super::*;

    mod when_every_machine_catches_up {
        use super::*;

        #[test]
        fn then_no_machine_lists_a_conflict() {
            let machines = lines_about_an_entry_the_mac_deleted_and_restored();

            let listed: Vec<Vec<String>> = [&machines.mac, &machines.pc, &machines.bx]
                .into_iter()
                .map(ids)
                .collect();

            assert_eq!(listed, vec![Vec::<String>::new(); 3]);
        }

        #[test]
        fn then_the_pc_holds_both_lines() {
            let machines = lines_about_an_entry_the_mac_deleted_and_restored();

            let texts = log_texts(&machines.pc, false);

            assert!(
                texts.contains(&"Parsed the first file.".to_owned())
                    && texts.contains(&"Parsed the second file.".to_owned()),
                "{texts:?}"
            );
        }
    }
}

/// The mac drops and deletes e1 and syncs; the pc, before receiving it,
/// adds an entry blocked by e1 with a body over the 256 KiB past which an
/// operation goes in parts, and syncs; then every machine catches up.
fn a_line_sent_in_parts_about_a_deleted_entry() -> Machines {
    let machines = setup();
    let Machines { mac, pc, .. } = &machines;
    json_in(
        mac,
        "s1",
        &[
            "entry",
            "status",
            "e1",
            "dropped",
            "--reason",
            "Shipped elsewhere.",
        ],
    );
    json_in(
        mac,
        "s1",
        &["entry", "delete", "e1", "--reason", "Shipped."],
    );
    mac.ok(&["sync", "now"]);
    let path = pc.root.path().join("big.md");
    std::fs::write(&path, "x".repeat(300 * 1024)).unwrap();
    json_in(
        pc,
        "p1",
        &[
            "entry",
            "add",
            "Big from the pc",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--blocked-by",
            "e1",
            "--body-file",
            path.to_str().unwrap(),
        ],
    );
    machines.sync_all();
    machines
}

/// Review of PR #212, M2.
mod given_the_pcs_conflicting_operation_was_sent_in_parts {
    use super::*;

    mod when_every_machine_catches_up {
        use super::*;

        /// Review round 2 of PR #212, L.
        #[test]
        fn then_the_pc_lists_one_conflict() {
            let machines = a_line_sent_in_parts_about_a_deleted_entry();

            assert_eq!(ids(&machines.pc).len(), 1);
        }

        #[test]
        fn then_every_machine_lists_it_with_the_same_id() {
            let machines = a_line_sent_in_parts_about_a_deleted_entry();

            assert_eq!(
                (ids(&machines.mac), ids(&machines.bx)),
                (ids(&machines.pc), ids(&machines.pc))
            );
        }
    }
}

mod given_no_conflict {
    use super::*;

    mod when_an_unknown_conflict_is_settled {
        use super::*;

        #[test]
        fn then_it_is_refused_as_not_found() {
            let machines = setup();

            let error = refused(
                &machines.pc,
                &["sync", "settle", "sc999", "--drop", "--reason", WHY],
            );

            assert_eq!(error["code"], "SYNC_CONFLICT_NOT_FOUND");
        }
    }

    mod when_an_unknown_conflict_is_shown {
        use super::*;

        #[test]
        fn then_it_is_refused_as_not_found() {
            let machines = setup();

            let error = refused(&machines.pc, &["sync", "show", "sc999"]);

            assert_eq!(error["code"], "SYNC_CONFLICT_NOT_FOUND");
        }
    }
}

/// The pc takes e1 over into p1, and every machine catches up; the mac
/// takes it back into s1 and syncs; the pc, before receiving that, edits
/// e1 in p1, and every machine catches up.
fn an_edit_of_a_taken_back_entry() -> Machines {
    let machines = setup();
    let Machines { mac, pc, .. } = &machines;
    json_in(
        pc,
        "p1",
        &[
            "entry",
            "move",
            "e1",
            "--to-session",
            "p1",
            "--reason",
            "Taking the parser over.",
        ],
    );
    machines.sync_all();
    json_in(
        mac,
        "s1",
        &[
            "entry",
            "move",
            "e1",
            "--to-session",
            "s1",
            "--reason",
            "Taking the parser back.",
        ],
    );
    mac.ok(&["sync", "now"]);
    json_in(
        pc,
        "p1",
        &["entry", "edit", "e1", "--title", "Parse every file"],
    );
    machines.sync_all();
    machines
}

mod given_the_pc_edited_an_entry_the_mac_took_back {
    use super::*;

    mod when_every_machine_catches_up {
        use super::*;

        #[test]
        fn then_the_conflict_names_the_refusal() {
            let machines = an_edit_of_a_taken_back_entry();

            assert_eq!(the_conflict(&machines)["code"], "NOT_IN_ACTING_SESSION");
        }

        #[test]
        fn then_every_machine_lists_it_with_the_same_id() {
            let machines = an_edit_of_a_taken_back_entry();

            assert_eq!(
                (ids(&machines.mac), ids(&machines.bx)),
                (ids(&machines.pc), ids(&machines.pc))
            );
        }
    }

    mod when_the_pc_drops_it {
        use super::*;

        fn act() -> Machines {
            let machines = an_edit_of_a_taken_back_entry();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();
            json(
                &machines.pc,
                &["sync", "settle", &id, "--drop", "--reason", WHY],
            );
            machines.sync_all();
            machines
        }

        #[test]
        fn then_no_machine_lists_a_conflict() {
            let machines = act();

            let listed: Vec<Vec<String>> = [&machines.mac, &machines.pc, &machines.bx]
                .into_iter()
                .map(ids)
                .collect();

            assert_eq!(listed, vec![Vec::<String>::new(); 3]);
        }

        #[test]
        fn then_e1_keeps_the_macs_title() {
            let machines = act();

            let shown = json(&machines.pc, &["entry", "show", "e1"]);

            assert_eq!(shown["entry"]["title"], "Ship the parser");
        }
    }

    mod when_the_mac_hands_e1_back_and_the_pc_redoes_it {
        use super::*;

        fn act() -> Machines {
            let machines = an_edit_of_a_taken_back_entry();
            json_in(
                &machines.mac,
                "s1",
                &[
                    "entry",
                    "move",
                    "e1",
                    "--to-session",
                    "p1",
                    "--reason",
                    "The pc keeps the parser.",
                ],
            );
            machines.sync_all();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();
            json(
                &machines.pc,
                &["sync", "settle", &id, "--redo", "--reason", WHY],
            );
            machines.sync_all();
            machines
        }

        #[test]
        fn then_every_machine_holds_the_pcs_title() {
            let machines = act();

            let titles: Vec<Value> = [&machines.mac, &machines.pc]
                .into_iter()
                .map(|env| json(env, &["entry", "show", "e1"])["entry"]["title"].clone())
                .collect();

            assert_eq!(titles, vec![Value::from("Parse every file"); 2]);
        }

        #[test]
        fn then_no_machine_lists_a_conflict() {
            let machines = act();

            let listed: Vec<Vec<String>> = [&machines.mac, &machines.pc, &machines.bx]
                .into_iter()
                .map(ids)
                .collect();

            assert_eq!(listed, vec![Vec::<String>::new(); 3]);
        }
    }
}

/// The pc adds an entry in p1, and every machine catches up; the mac
/// drops and deletes e1 and syncs; the pc, before receiving that, makes
/// e1 block its entry, and every machine catches up.
fn a_link_to_a_deleted_entry() -> Machines {
    let machines = setup();
    let Machines { mac, pc, .. } = &machines;
    let added = json_in(
        pc,
        "p1",
        &[
            "entry",
            "add",
            "Test the parser",
            "--workflow",
            "work",
            "--status",
            "todo",
        ],
    );
    let entry = added["data"]["entry"]["id"].as_str().unwrap().to_owned();
    machines.sync_all();
    json_in(
        mac,
        "s1",
        &[
            "entry",
            "status",
            "e1",
            "dropped",
            "--reason",
            "Shipped elsewhere.",
        ],
    );
    json_in(
        mac,
        "s1",
        &["entry", "delete", "e1", "--reason", "Shipped."],
    );
    mac.ok(&["sync", "now"]);
    json_in(pc, "p1", &["entry", "link", &entry, "--blocked-by", "e1"]);
    machines.sync_all();
    machines
}

mod given_the_pc_linked_to_an_entry_the_mac_deleted {
    use super::*;

    mod when_every_machine_catches_up {
        use super::*;

        #[test]
        fn then_the_conflict_names_the_refusal() {
            let machines = a_link_to_a_deleted_entry();

            assert_eq!(the_conflict(&machines)["code"], "ENTRY_DELETED");
        }

        #[test]
        fn then_every_machine_lists_it_with_the_same_id() {
            let machines = a_link_to_a_deleted_entry();

            assert_eq!(
                (ids(&machines.mac), ids(&machines.bx)),
                (ids(&machines.pc), ids(&machines.pc))
            );
        }
    }

    mod when_the_pc_drops_it {
        use super::*;

        #[test]
        fn then_no_machine_lists_a_conflict() {
            let machines = a_link_to_a_deleted_entry();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();
            json(
                &machines.pc,
                &["sync", "settle", &id, "--drop", "--reason", WHY],
            );
            machines.sync_all();

            let listed: Vec<Vec<String>> = [&machines.mac, &machines.pc, &machines.bx]
                .into_iter()
                .map(ids)
                .collect();

            assert_eq!(listed, vec![Vec::<String>::new(); 3]);
        }
    }
}

/// The mac starts the session `both` and syncs; the pc, before receiving
/// it, starts a session `both` of its own and logs a line in it; then every
/// machine catches up. The pc's first checkpoint isn't settled behind the
/// CLI's back, so everything its session did is an operation it can rewind.
fn two_sessions_of_one_name() -> Machines {
    let mut machines = setup();
    // Each machine's first checkpoint of `both` goes through the CLI, so
    // neither database holds rows no operation made.
    machines.pc.settle_first_checkpoints = false;
    machines.mac.settle_first_checkpoints = false;
    let Machines { mac, pc, .. } = &machines;
    mac.ok(&["session", "start", "both", "--harness", "claude-code"]);
    mac.ok(&["sync", "now"]);
    pc.ok(&["session", "start", "both", "--harness", "codex"]);
    pc.ack_pending("both");
    json_in(pc, "both", &["log", "add", "Started on the pc."]);
    machines.sync_all();
    machines
}

mod given_the_pc_started_a_session_the_mac_had_started_by_that_name {
    use super::*;

    mod when_every_machine_catches_up {
        use super::*;

        #[test]
        fn then_the_conflict_names_the_refusal() {
            let machines = two_sessions_of_one_name();

            assert_eq!(the_conflict(&machines)["code"], "SESSION_EXISTS");
        }

        #[test]
        fn then_it_holds_the_line_logged_in_it() {
            let machines = two_sessions_of_one_name();

            let conflict = the_conflict(&machines);
            let kinds: Vec<&Value> = conflict["held"]
                .as_array()
                .unwrap()
                .iter()
                .map(|held| &held["kind"])
                .collect();

            assert!(kinds.contains(&&Value::from("log.add")), "{kinds:?}");
        }

        #[test]
        fn then_every_machine_lists_it_with_the_same_id() {
            let machines = two_sessions_of_one_name();

            assert_eq!(
                (ids(&machines.mac), ids(&machines.bx)),
                (ids(&machines.pc), ids(&machines.pc))
            );
        }
    }

    /// Review of PR #212, M1: the pc's own `both`, rewound, is gone, and
    /// the name now finds the mac's session.
    mod when_the_pc_writes_naming_the_held_session {
        use super::*;

        #[test]
        fn then_it_is_refused_as_held_by_the_conflict() {
            let machines = two_sessions_of_one_name();

            let error = refused(
                &machines.pc,
                &["--session", "both", "log", "add", "Second line on the pc."],
            );

            assert_eq!(error["code"], "SYNC_CONFLICT_PENDING");
        }

        #[test]
        fn then_no_machine_gains_a_conflict() {
            let machines = two_sessions_of_one_name();
            let before = ids(&machines.pc);
            let _ = machines.pc.run(&[
                "--json",
                "--session",
                "both",
                "log",
                "add",
                "Second line on the pc.",
            ]);
            machines.sync_all();

            assert_eq!(
                (ids(&machines.mac), ids(&machines.pc), ids(&machines.bx)),
                (before.clone(), before.clone(), before)
            );
        }
    }

    /// Review round 2 of PR #212, M: a `session` command naming `both`,
    /// which finds the mac's session, while the pc's own start of it is
    /// held.
    mod when_the_pc_runs_a_session_command_naming_the_held_session {
        use super::*;

        fn code(machines: &Machines, args: &[&str]) -> Value {
            refused(&machines.pc, args)["code"].clone()
        }

        #[test]
        fn then_a_resume_is_refused_as_held_by_the_conflict() {
            let machines = two_sessions_of_one_name();

            assert_eq!(
                code(&machines, &["session", "resume", "both"]),
                "SYNC_CONFLICT_PENDING"
            );
        }

        #[test]
        fn then_a_resume_with_a_harness_is_refused_as_held_by_the_conflict() {
            let machines = two_sessions_of_one_name();

            assert_eq!(
                code(
                    &machines,
                    &["session", "resume", "both", "--harness", "t3-code"]
                ),
                "SYNC_CONFLICT_PENDING"
            );
        }

        #[test]
        fn then_a_resume_with_a_harness_leaves_the_macs_session_in_its_harness() {
            let machines = two_sessions_of_one_name();
            let _ = machines
                .pc
                .run(&["session", "resume", "both", "--harness", "t3-code"]);
            machines.sync_all();

            let shown = json(&machines.mac, &["session", "show", "both"]);

            assert_eq!(shown["session"]["harness"], "claude-code", "{shown}");
        }

        #[test]
        fn then_a_close_is_refused_as_held_by_the_conflict() {
            let machines = two_sessions_of_one_name();

            assert_eq!(
                code(&machines, &["session", "close", "both"]),
                "SYNC_CONFLICT_PENDING"
            );
        }

        #[test]
        fn then_a_delete_is_refused_as_held_by_the_conflict() {
            let machines = two_sessions_of_one_name();

            assert_eq!(
                code(
                    &machines,
                    &[
                        "session",
                        "delete",
                        "both",
                        "--user-said",
                        "Yes, delete it.",
                        "--reason",
                        WHY
                    ]
                ),
                "SYNC_CONFLICT_PENDING"
            );
        }

        #[test]
        fn then_a_reopen_is_refused_as_held_by_the_conflict() {
            let machines = two_sessions_of_one_name();

            assert_eq!(
                code(&machines, &["session", "reopen", "both", "--reason", WHY]),
                "SYNC_CONFLICT_PENDING"
            );
        }

        #[test]
        fn then_a_keep_is_refused_as_held_by_the_conflict() {
            let machines = two_sessions_of_one_name();

            assert_eq!(
                code(&machines, &["session", "keep", "both", "--reason", WHY]),
                "SYNC_CONFLICT_PENDING"
            );
        }

        #[test]
        fn then_a_restore_is_refused_as_held_by_the_conflict() {
            let machines = two_sessions_of_one_name();

            assert_eq!(
                code(&machines, &["session", "restore", "both", "--reason", WHY]),
                "SYNC_CONFLICT_PENDING"
            );
        }

        #[test]
        fn then_moving_a_fog_item_to_it_is_refused_as_held_by_the_conflict() {
            let machines = two_sessions_of_one_name();
            let added = json_in(&machines.pc, "p1", &["fog", "add", "Which parser?"]);
            let id = added["data"]["fog_item"]["id"].as_str().unwrap().to_owned();

            assert_eq!(
                code(
                    &machines,
                    &[
                        "--session",
                        "p1",
                        "fog",
                        "move",
                        &id,
                        "--to-session",
                        "both",
                        "--reason",
                        WHY
                    ]
                ),
                "SYNC_CONFLICT_PENDING"
            );
        }

        #[test]
        fn then_moving_an_entry_to_it_is_refused_as_held_by_the_conflict() {
            let machines = two_sessions_of_one_name();
            json_in(
                &machines.pc,
                "p1",
                &[
                    "entry",
                    "add",
                    "Move me",
                    "--workflow",
                    "work",
                    "--status",
                    "todo",
                ],
            );
            let moved = json(&machines.pc, &["entry", "list"]);
            let id = moved["entries"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["title"] == "Move me")
                .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_owned();

            assert_eq!(
                code(
                    &machines,
                    &[
                        "--session",
                        "p1",
                        "entry",
                        "move",
                        &id,
                        "--to-session",
                        "both",
                        "--reason",
                        WHY
                    ]
                ),
                "SYNC_CONFLICT_PENDING"
            );
        }
    }

    mod when_the_pc_drops_it {
        use super::*;

        fn act() -> Machines {
            let machines = two_sessions_of_one_name();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();
            json(
                &machines.pc,
                &["sync", "settle", &id, "--drop", "--reason", WHY],
            );
            machines.sync_all();
            machines
        }

        #[test]
        fn then_no_machine_lists_a_conflict() {
            let machines = act();

            let listed: Vec<Vec<String>> = [&machines.mac, &machines.pc, &machines.bx]
                .into_iter()
                .map(ids)
                .collect();

            assert_eq!(listed, vec![Vec::<String>::new(); 3]);
        }

        #[test]
        fn then_the_pc_holds_no_line_from_the_dropped_session() {
            let machines = act();

            assert_eq!(log_texts(&machines.pc, false), Vec::<String>::new());
        }
    }

    /// The pc's conflict's ID.
    fn id_of(machines: &Machines) -> String {
        the_conflict(machines)["id"].as_str().unwrap().to_owned()
    }

    /// A start whose name another machine's session holds never applies,
    /// that session deleted or not, so every hint leads to dropping it and
    /// starting under another name (review round 3 of PR #212, L).
    mod when_the_pc_follows_the_conflicts_hints {
        use super::*;

        #[test]
        fn then_a_write_in_the_held_session_is_refused_offering_no_redo() {
            let machines = two_sessions_of_one_name();

            let message = refused(
                &machines.pc,
                &["--session", "both", "log", "add", "Once more."],
            )["message"]
                .as_str()
                .unwrap()
                .to_owned();

            assert!(!message.contains("--redo"), "{message}");
        }

        #[test]
        fn then_a_write_in_the_held_session_is_refused_saying_to_start_under_another_name() {
            let machines = two_sessions_of_one_name();

            let message = refused(
                &machines.pc,
                &["--session", "both", "log", "add", "Once more."],
            )["message"]
                .as_str()
                .unwrap()
                .to_owned();

            assert!(
                message.contains("start the session under another name"),
                "{message}"
            );
        }

        #[test]
        fn then_sync_show_offers_only_the_drop() {
            let machines = two_sessions_of_one_name();
            let id = id_of(&machines);

            assert_eq!(
                the_conflict(&machines)["commands"],
                serde_json::json!([format!("orcnotes sync settle {id} --drop --reason <why>")])
            );
        }

        #[test]
        fn then_sync_show_names_no_session_command() {
            let machines = two_sessions_of_one_name();

            let message = the_conflict(&machines)["message"]
                .as_str()
                .unwrap()
                .to_owned();

            assert!(!message.contains("orcnotes session"), "{message}");
        }

        #[test]
        fn then_starting_the_session_again_is_refused_as_held_by_the_conflict() {
            let machines = two_sessions_of_one_name();

            assert_eq!(
                refused(
                    &machines.pc,
                    &["session", "start", "both", "--harness", "codex"]
                )["code"],
                "SYNC_CONFLICT_PENDING"
            );
        }

        /// #251's review round 2, L1: the refusal of a switch to another
        /// service offers what `sync show` does.
        #[test]
        fn then_a_switch_to_another_service_is_refused_offering_no_redo() {
            let machines = two_sessions_of_one_name();
            machines
                .pc
                .ok(&["sync", "disconnect", "--reason", "Moving."]);
            let other = SyncService::start();
            let (_, token) = other.add_machine("pc");

            let message = refused(
                &machines.pc,
                &[
                    "sync",
                    "connect",
                    &other.url(),
                    "--token",
                    &token,
                    "--share-workspaces",
                ],
            )["message"]
                .as_str()
                .unwrap()
                .to_owned();

            assert!(!message.contains("--redo"), "{message}");
        }

        #[test]
        fn then_a_redo_is_refused_as_invalid_input() {
            let machines = two_sessions_of_one_name();
            let id = id_of(&machines);

            assert_eq!(
                refused(
                    &machines.pc,
                    &["sync", "settle", &id, "--redo", "--reason", WHY]
                )["code"],
                "INVALID_INPUT"
            );
        }

        #[test]
        fn then_dropping_it_and_starting_under_another_name_starts_that_session() {
            let machines = two_sessions_of_one_name();
            let id = id_of(&machines);
            json(
                &machines.pc,
                &["sync", "settle", &id, "--drop", "--reason", WHY],
            );

            let started = json(
                &machines.pc,
                &["session", "start", "both-pc", "--harness", "codex"],
            );

            assert_eq!(started["session"]["name"], "both-pc");
        }
    }

    mod when_the_mac_deletes_its_session_and_the_pc_redoes_it {
        use super::*;

        #[test]
        fn then_the_refusal_names_no_session_command() {
            let machines = two_sessions_of_one_name();
            machines.mac.ack_pending("both");
            // The first close stores its close instructions as pending.
            machines.mac.run(&["session", "close", "both"]);
            machines.mac.ack_pending("both");
            machines.mac.ok(&["session", "close", "both"]);
            machines.mac.ok(&[
                "session",
                "delete",
                "both",
                "--user-said",
                "Yes, delete it.",
                "--reason",
                WHY,
            ]);
            machines.sync_all();
            let id = id_of(&machines);

            let message = refused(
                &machines.pc,
                &["sync", "settle", &id, "--redo", "--reason", WHY],
            )["message"]
                .as_str()
                .unwrap()
                .to_owned();

            assert!(!message.contains("orcnotes session"), "{message}");
        }
    }
}

/// The pc adds "Test the parser" and every machine catches up; the mac
/// makes e1 blocked by it and syncs; the pc, before receiving that, parks
/// its entry until e1 finishes, which adds the link the other way; then
/// every machine catches up. Replayed after the mac's link, the park would
/// close a loop (wake-triggers-deadlines FR-034).
fn a_park_closing_a_loop() -> Machines {
    let machines = setup();
    let Machines { mac, pc, .. } = &machines;
    let added = json_in(
        pc,
        "p1",
        &[
            "entry",
            "add",
            "Test the parser",
            "--workflow",
            "work",
            "--status",
            "todo",
        ],
    );
    let entry = added["data"]["entry"]["id"].as_str().unwrap().to_owned();
    machines.sync_all();
    let theirs = json(mac, &["entry", "list"])["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|listed| listed["title"] == "Test the parser")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    json_in(mac, "s1", &["entry", "link", "e1", "--blocked-by", &theirs]);
    mac.ok(&["sync", "now"]);
    json_in(
        pc,
        "p1",
        &[
            "entry",
            "next",
            &entry,
            "--next-step",
            "Test it once the parser ships.",
            "--next-by",
            "agent",
            "--wake-on",
            "e1",
            "--reason",
            "Waits on the parser.",
        ],
    );
    machines.sync_all();
    machines
}

mod given_the_pc_parked_its_entry_on_one_the_mac_made_wait_on_it {
    use super::*;

    mod when_every_machine_catches_up {
        use super::*;

        #[test]
        fn then_the_conflict_names_the_loop() {
            let machines = a_park_closing_a_loop();

            assert_eq!(the_conflict(&machines)["code"], "LINK_LOOP");
        }

        #[test]
        fn then_every_machine_and_the_boxs_copy_list_it_with_the_same_id() {
            let machines = a_park_closing_a_loop();

            assert_eq!(
                (ids(&machines.mac), ids(&machines.bx)),
                (ids(&machines.pc), ids(&machines.pc))
            );
        }

        #[test]
        fn then_no_machine_holds_the_park() {
            let machines = a_park_closing_a_loop();

            assert_eq!(parks(&machines), vec![0, 0]);
        }
    }

    mod when_the_mac_drops_its_link_and_the_pc_redoes_the_park {
        use super::*;

        fn act() -> Machines {
            let machines = a_park_closing_a_loop();
            let theirs = json(&machines.mac, &["entry", "show", "e1"])["entry"]["blocked_by"][0]
                .as_str()
                .unwrap()
                .to_owned();
            json_in(
                &machines.mac,
                "s1",
                &[
                    "entry",
                    "unlink",
                    "e1",
                    "--blocked-by",
                    &theirs,
                    "--reason",
                    "The pc's entry waits on e1 instead.",
                ],
            );
            machines.sync_all();
            let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();
            json(
                &machines.pc,
                &["sync", "settle", &id, "--redo", "--reason", WHY],
            );
            machines.sync_all();
            machines
        }

        #[test]
        fn then_both_machines_hold_the_park_on_e1() {
            let machines = act();

            assert_eq!(parks(&machines), vec![1, 1]);
        }
    }

    /// How many entries the mac and the pc each hold parked on a trigger.
    fn parks(machines: &Machines) -> Vec<i64> {
        [&machines.mac, &machines.pc]
            .into_iter()
            .map(|env| {
                rusqlite::Connection::open(env.data.join("orcnotes.db"))
                    .unwrap()
                    .query_row(
                        "SELECT COUNT(*) FROM entries WHERE wake_on_id IS NOT NULL",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap()
            })
            .collect()
    }
}

/// The `wake_on_version` and whether the entry titled "Test the parser" is
/// parked, on the mac, the pc, and the box's copy of the mac.
fn parks_everywhere(machines: &Machines) -> Vec<(Option<i64>, Value)> {
    let column = |db: &std::path::Path| -> Option<i64> {
        rusqlite::Connection::open(db)
            .unwrap()
            .query_row(
                "SELECT wake_on_version FROM entries WHERE title = 'Test the parser'",
                [],
                |row| row.get(0),
            )
            .unwrap()
    };
    let parked = |env: &Env, copy: bool| -> Value {
        let mut args = vec!["entry", "list"];
        if copy {
            args.extend(["--machine", "mac", "--workspace", "repo"]);
        }
        json(env, &args)["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|listed| listed["title"] == "Test the parser")
            .unwrap()["parked"]
            .clone()
    };
    let copy = std::fs::read_dir(machines.bx.data.join("sync").join("machines"))
        .unwrap()
        .map(|dir| dir.unwrap().path().join("orcnotes.db"))
        .find(|db| db.exists())
        .unwrap();
    vec![
        (
            column(&machines.mac.data.join("orcnotes.db")),
            parked(&machines.mac, false),
        ),
        (
            column(&machines.pc.data.join("orcnotes.db")),
            parked(&machines.pc, false),
        ),
        (column(&copy), parked(&machines.bx, true)),
    ]
}

/// The pc adds "Test the parser" and every machine catches up; the mac
/// writes e1 again; the pc, before receiving that, parks its entry until e1
/// finishes.
fn a_park_behind_the_macs_write_to_its_trigger() -> Machines {
    let machines = setup();
    let Machines { mac, pc, .. } = &machines;
    json_in(
        pc,
        "p1",
        &[
            "entry",
            "add",
            "Test the parser",
            "--workflow",
            "work",
            "--status",
            "todo",
        ],
    );
    machines.sync_all();
    json_in(
        mac,
        "s1",
        &[
            "entry",
            "edit",
            "e1",
            "--append",
            "Parse the second format too.",
        ],
    );
    mac.ok(&["sync", "now"]);
    let theirs = json(pc, &["entry", "list"])["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|listed| listed["title"] == "Test the parser")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    json_in(
        pc,
        "p1",
        &[
            "entry",
            "next",
            &theirs,
            "--next-step",
            "Test it once the parser ships.",
            "--next-by",
            "agent",
            "--wake-on",
            "e1",
            "--reason",
            "Waits on the parser.",
        ],
    );
    machines
}

fn drop_e1(machines: &Machines) {
    json_in(
        &machines.mac,
        "s1",
        &[
            "entry",
            "status",
            "e1",
            "dropped",
            "--reason",
            "Shipped elsewhere.",
        ],
    );
}

// Every machine holds the same `wake_on_version` and the same park, the
// trigger's finish ordered before the park or after it (review round 1 of
// #228, L2).
mod given_the_pc_parked_its_entry_behind_the_macs_write_to_e1 {
    use super::*;

    #[test]
    fn when_every_machine_catches_up_then_each_holds_the_same_park() {
        let machines = a_park_behind_the_macs_write_to_its_trigger();
        machines.sync_all();

        let parks = parks_everywhere(&machines);

        assert_eq!(
            (parks[0].clone(), parks[1].clone(), parks[2].1.clone()),
            (parks[2].clone(), parks[2].clone(), json!(true)),
            "{parks:?}"
        );
    }

    #[test]
    fn when_the_mac_drops_e1_after_the_park_arrives_then_each_holds_the_same_ended_park() {
        let machines = a_park_behind_the_macs_write_to_its_trigger();
        machines.sync_all();
        drop_e1(&machines);
        machines.sync_all();

        let parks = parks_everywhere(&machines);

        assert_eq!(
            (parks[0].clone(), parks[1].clone(), parks[2].1.clone()),
            (parks[2].clone(), parks[2].clone(), json!(false)),
            "{parks:?}"
        );
    }

    #[test]
    fn when_the_mac_dropped_e1_before_the_park_arrived_then_each_holds_the_same_ended_park() {
        let machines = a_park_behind_the_macs_write_to_its_trigger();
        drop_e1(&machines);
        machines.mac.ok(&["sync", "now"]);
        machines.sync_all();

        let parks = parks_everywhere(&machines);

        assert_eq!(
            (parks[0].clone(), parks[1].clone(), parks[2].1.clone()),
            (parks[2].clone(), parks[2].clone(), json!(false)),
            "{parks:?}"
        );
    }

    #[test]
    fn when_the_mac_reopens_e1_after_dropping_it_then_no_machine_parks_the_entry_again() {
        let machines = a_park_behind_the_macs_write_to_its_trigger();
        machines.sync_all();
        drop_e1(&machines);
        machines.sync_all();
        json_in(
            &machines.mac,
            "s1",
            &[
                "entry",
                "reopen",
                "e1",
                "--reason",
                "Not shipped after all.",
                "--next-step",
                "Ship it.",
                "--next-by",
                "agent",
            ],
        );
        machines.sync_all();

        let parked: Vec<Value> = parks_everywhere(&machines)
            .into_iter()
            .map(|(_, parked)| parked)
            .collect();

        assert_eq!(parked, vec![json!(false); 3]);
    }
}

/// The pc adds "Test the parser", the mac writes e1 again, and every
/// machine catches up, so the pc's latest version of e1 is one an operation
/// wrote; the mac drops e1, reopens it, and syncs; the pc, before receiving
/// that, parks its entry until e1 finishes; then every machine catches up.
/// The park is replayed after the drop, against the version its writer saw
/// (review round 2 of #228, L4).
fn a_park_behind_the_macs_finish_and_reopen_of_its_trigger() -> Machines {
    let machines = setup();
    let Machines { mac, pc, .. } = &machines;
    json_in(
        pc,
        "p1",
        &[
            "entry",
            "add",
            "Test the parser",
            "--workflow",
            "work",
            "--status",
            "todo",
        ],
    );
    json_in(
        mac,
        "s1",
        &[
            "entry",
            "edit",
            "e1",
            "--append",
            "Parse the second format too.",
        ],
    );
    machines.sync_all();
    drop_e1(&machines);
    json_in(
        mac,
        "s1",
        &[
            "entry",
            "reopen",
            "e1",
            "--reason",
            "Not shipped after all.",
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
        ],
    );
    mac.ok(&["sync", "now"]);
    let theirs = json(pc, &["entry", "list"])["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|listed| listed["title"] == "Test the parser")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    json_in(
        pc,
        "p1",
        &[
            "entry",
            "next",
            &theirs,
            "--next-step",
            "Test it once the parser ships.",
            "--next-by",
            "agent",
            "--wake-on",
            "e1",
            "--reason",
            "Waits on the parser.",
        ],
    );
    machines.sync_all();
    machines
}

mod given_the_pc_parked_its_entry_behind_the_macs_finish_and_reopen_of_e1 {
    use super::*;

    #[test]
    fn when_every_machine_catches_up_then_each_holds_the_same_ended_park() {
        let machines = a_park_behind_the_macs_finish_and_reopen_of_its_trigger();

        let parks = parks_everywhere(&machines);

        assert_eq!(
            (parks[0].clone(), parks[1].clone(), parks[2].1.clone()),
            (parks[2].clone(), parks[2].clone(), json!(false)),
            "{parks:?}"
        );
    }
}

/// The mac adds an entry, returned as e2, parks e1 on it first when
/// `parked_first`, with another step and reason, and every machine catches
/// up; the pc merges `todo` into
/// `doing`, which moves e1 into `doing`, and syncs; the mac, before
/// receiving that, moves e1 into `doing` with a next step and `park`, where
/// `<e2>` stands for e2; then
/// every machine catches up. Replayed after the merge, the mac's move
/// moves nothing (review round 2 of #228, M2; round 3, L7).
fn a_park_on_a_move_the_pcs_merge_made(parked_first: bool, park: &[&str]) -> (Machines, String) {
    {
        let machines = setup();
        let Machines { mac, pc, .. } = &machines;
        let added = json_in(
            mac,
            "s1",
            &[
                "entry",
                "add",
                "Review the parser",
                "--workflow",
                "work",
                "--status",
                "todo",
            ],
        );
        let e2 = added["data"]["entry"]["id"].as_str().unwrap().to_owned();
        let park: Vec<&str> = park
            .iter()
            .map(|arg| if *arg == "<e2>" { e2.as_str() } else { arg })
            .collect();
        if parked_first {
            json_in(
                mac,
                "s1",
                &[
                    "entry",
                    "next",
                    "e1",
                    "--next-step",
                    "Build it.",
                    "--next-by",
                    "agent",
                    "--wake-on",
                    &e2,
                    "--reason",
                    "Waits on the first review.",
                ],
            );
        }
        machines.sync_all();
        json_in(
            pc,
            "p1",
            &[
                "workflow",
                "status",
                "merge",
                "work",
                "todo",
                "--into",
                "doing",
                "--reason",
                "One status for open work.",
            ],
        );
        pc.ok(&["sync", "now"]);
        let mut args = vec![
            "entry",
            "status",
            "e1",
            "doing",
            "--next-step",
            "Ship once reviewed.",
            "--next-by",
            "agent",
        ];
        args.extend_from_slice(&park);
        args.extend(["--reason", "Waits on the review."]);
        json_in(mac, "s1", &args);
        machines.sync_all();
        (machines, e2)
    }
}

/// e1 as the mac, the pc, and the box's copy of the mac show it.
fn e1_everywhere(machines: &Machines) -> Vec<Value> {
    let copy = ["--machine", "mac", "--workspace", "repo"];
    vec![
        json(&machines.mac, &["entry", "show", "e1"])["entry"].clone(),
        json(&machines.pc, &["entry", "show", "e1"])["entry"].clone(),
        json(
            &machines.bx,
            &[&copy[..], &["entry", "show", "e1"]].concat(),
        )["entry"]
            .clone(),
    ]
}

mod given_the_mac_parked_e1_on_a_move_the_pcs_merge_made {
    use super::*;

    mod when_it_parked_e1_on_e2 {
        use super::*;

        fn act() -> (Machines, String) {
            a_park_on_a_move_the_pcs_merge_made(false, &["--wake-on", "<e2>"])
        }

        #[test]
        fn then_no_machine_lists_a_conflict() {
            let (machines, _) = act();

            assert_eq!(
                (ids(&machines.mac), ids(&machines.pc), ids(&machines.bx)),
                (vec![], vec![], vec![])
            );
        }

        #[test]
        fn then_every_machine_and_the_boxs_copy_hold_the_park_and_the_next_step() {
            let (machines, e2) = act();

            let shown: Vec<(Value, Value)> = e1_everywhere(&machines)
                .into_iter()
                .map(|entry| {
                    (
                        entry["wake_on"]["entry"].clone(),
                        entry["next_step"].clone(),
                    )
                })
                .collect();

            assert_eq!(shown, vec![(json!(e2), json!("Ship once reviewed.")); 3]);
        }
    }

    mod when_it_parked_e1_until_a_revisit {
        use super::*;

        fn act() -> Machines {
            a_park_on_a_move_the_pcs_merge_made(false, &["--revisit", "3d"]).0
        }

        #[test]
        fn then_no_machine_lists_a_conflict() {
            let machines = act();

            assert_eq!(
                (ids(&machines.mac), ids(&machines.pc), ids(&machines.bx)),
                (vec![], vec![], vec![])
            );
        }

        #[test]
        fn then_every_machine_and_the_boxs_copy_hold_the_revisit_and_the_next_step() {
            let machines = act();

            let shown: Vec<(bool, Value)> = e1_everywhere(&machines)
                .into_iter()
                .map(|entry| (entry["revisit_at"].is_string(), entry["next_step"].clone()))
                .collect();

            assert_eq!(shown, vec![(true, json!("Ship once reviewed.")); 3]);
        }
    }

    mod when_e1_was_parked_on_e2_and_it_parked_e1_on_e2_again_with_a_new_step_and_reason {
        use super::*;

        fn act() -> Machines {
            a_park_on_a_move_the_pcs_merge_made(true, &["--wake-on", "<e2>"]).0
        }

        #[test]
        fn then_no_machine_lists_a_conflict() {
            let machines = act();

            assert_eq!(
                (ids(&machines.mac), ids(&machines.pc), ids(&machines.bx)),
                (vec![], vec![], vec![])
            );
        }

        #[test]
        fn then_every_machine_and_the_boxs_copy_hold_the_new_step_and_reason() {
            let machines = act();

            let shown: Vec<(Value, Value)> = e1_everywhere(&machines)
                .into_iter()
                .map(|entry| (entry["next_step"].clone(), entry["park_reason"].clone()))
                .collect();

            assert_eq!(
                shown,
                vec![(json!("Ship once reviewed."), json!("Waits on the review.")); 3]
            );
        }
    }
}

/// The line the pc logs whose replay doesn't do what its operation
/// recorded (#227).
const DIVERGING: &str = "Parsed the first file.";

/// A row a replay makes that its operation didn't record, in
/// [`Divergence::More`].
const EXTRA: &str = "An extra line.";

/// How a database's replay of the pc's line comes to differ from what its
/// operation recorded: making one row fewer, with the log lines' global ID
/// trigger gone, or one row more, with a trigger that logs a second line.
#[derive(Clone, Copy)]
enum Divergence {
    Fewer,
    More,
}

impl Divergence {
    fn break_in(self, db: &std::path::Path) {
        let conn = rusqlite::Connection::open(db).unwrap();
        match self {
            Divergence::Fewer => conn.execute_batch("DROP TRIGGER log_lines_gid").unwrap(),
            Divergence::More => conn
                .execute_batch(&format!(
                    "CREATE TRIGGER log_lines_twice AFTER INSERT ON log_lines
                      WHEN NEW.text = '{DIVERGING}'
                     BEGIN
                       INSERT INTO log_lines (session_id, text, written_at)
                       VALUES (NEW.session_id, '{EXTRA}', NEW.written_at);
                     END;"
                ))
                .unwrap(),
        }
    }

    fn put_right_in(self, db: &std::path::Path, gid_trigger: &str) {
        let conn = rusqlite::Connection::open(db).unwrap();
        match self {
            Divergence::Fewer => conn.execute_batch(gid_trigger).unwrap(),
            Divergence::More => conn.execute_batch("DROP TRIGGER log_lines_twice").unwrap(),
        }
    }
}

/// Every database a replay of the pc's line runs in: the mac's, the pc's,
/// and the box's copies.
fn databases(machines: &Machines) -> Vec<std::path::PathBuf> {
    let mut all = vec![
        machines.mac.data.join("orcnotes.db"),
        machines.pc.data.join("orcnotes.db"),
    ];
    for dir in std::fs::read_dir(machines.bx.data.join("sync").join("machines")).unwrap() {
        let db = dir.unwrap().path().join("orcnotes.db");
        if db.exists() {
            all.push(db);
        }
    }
    all
}

fn count_in(db: &std::path::Path, sql: &str) -> i64 {
    rusqlite::Connection::open(db)
        .unwrap()
        .query_row(sql, [], |row| row.get(0))
        .unwrap()
}

/// The log lines `db` holds that the pc's line made, the extra one
/// included, with a global ID or without.
fn diverging_rows(db: &std::path::Path) -> i64 {
    count_in(
        db,
        &format!("SELECT COUNT(*) FROM log_lines WHERE text IN ('{DIVERGING}', '{EXTRA}')"),
    )
}

/// The mac adds an entry and syncs; the pc, before receiving it, logs
/// [`DIVERGING`] in p1, which it sends; then every database breaks the
/// way `divergence` says, and every machine catches up. The pc rewinds its
/// line, applies the mac's entry, and applies its line again; the mac
/// applies the pc's line, and the box applies it in its copy of the mac:
/// each replay differs from what the line's operation recorded. Returns
/// the machines and the global ID trigger as the schema made it.
fn a_line_whose_replay_diverges(divergence: Divergence) -> (Machines, String) {
    let machines = setup();
    json_in(
        &machines.mac,
        "s1",
        &[
            "entry",
            "add",
            "Write the docs",
            "--workflow",
            "work",
            "--status",
            "todo",
        ],
    );
    machines.mac.ok(&["sync", "now"]);
    json_in(&machines.pc, "p1", &["log", "add", DIVERGING]);
    let gid_trigger: String = rusqlite::Connection::open(machines.pc.data.join("orcnotes.db"))
        .unwrap()
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'trigger' AND name = 'log_lines_gid'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    for db in databases(&machines) {
        divergence.break_in(&db);
    }
    machines.sync_all();
    (machines, gid_trigger)
}

/// [`a_line_whose_replay_diverges`], then every database put right, and
/// the pc settles its conflict with `--redo`, and every machine catches
/// up.
fn a_diverged_line_redone(divergence: Divergence) -> Machines {
    let (machines, gid_trigger) = a_line_whose_replay_diverges(divergence);
    for db in databases(&machines) {
        divergence.put_right_in(&db, &gid_trigger);
    }
    let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();
    json(
        &machines.pc,
        &["sync", "settle", &id, "--redo", "--reason", WHY],
    );
    machines.sync_all();
    machines
}

/// The tests of a replay that diverges the way `$divergence` says, on every
/// machine and in the box's copy (#227).
macro_rules! when_the_replay_diverges {
    ($divergence:expr) => {
        mod when_every_machine_catches_up {
            use super::*;

            #[test]
            fn then_no_database_holds_a_row_of_the_line() {
                let (machines, _) = a_line_whose_replay_diverges($divergence);

                let rows: Vec<i64> = databases(&machines)
                    .iter()
                    .map(|db| diverging_rows(db))
                    .collect();

                assert_eq!(rows, vec![0; rows.len()]);
            }

            #[test]
            fn then_the_pc_lists_one_conflict() {
                let (machines, _) = a_line_whose_replay_diverges($divergence);

                assert_eq!(ids(&machines.pc).len(), 1);
            }

            #[test]
            fn then_the_conflict_holds_one_operation() {
                let (machines, _) = a_line_whose_replay_diverges($divergence);

                let held = the_conflict(&machines)["held"].as_array().unwrap().len();

                assert_eq!(held, 1);
            }

            #[test]
            fn then_the_mac_lists_the_same_conflict() {
                let (machines, _) = a_line_whose_replay_diverges($divergence);

                assert_eq!(ids(&machines.mac), ids(&machines.pc));
            }

            #[test]
            fn then_the_boxs_copy_lists_the_same_conflict() {
                let (machines, _) = a_line_whose_replay_diverges($divergence);

                assert_eq!(ids(&machines.bx), ids(&machines.pc));
            }

            #[test]
            fn then_the_boxs_copy_doesnt_stop() {
                let (machines, _) = a_line_whose_replay_diverges($divergence);

                assert!(!box_copy_stopped(&machines.bx));
            }

            #[test]
            fn then_no_database_keeps_an_undo_log() {
                let (machines, _) = a_line_whose_replay_diverges($divergence);

                let logs: Vec<i64> = databases(&machines)
                    .iter()
                    .map(|db| count_in(db, "SELECT COUNT(*) FROM sync_undo"))
                    .collect();

                assert_eq!(logs, vec![0; logs.len()]);
            }
        }

        mod when_the_pc_redoes_it_before_its_database_is_put_right {
            use super::*;

            fn act() -> (Machines, Value) {
                let (machines, _) = a_line_whose_replay_diverges($divergence);
                let id = the_conflict(&machines)["id"].as_str().unwrap().to_owned();
                let error = refused(
                    &machines.pc,
                    &["sync", "settle", &id, "--redo", "--reason", WHY],
                );
                (machines, error)
            }

            #[test]
            fn then_it_is_refused_saying_the_conflict_stays() {
                let (_machines, error) = act();

                assert!(
                    error["message"].as_str().unwrap().contains("stays"),
                    "{error}"
                );
            }

            #[test]
            fn then_the_conflict_stays() {
                let (machines, _error) = act();

                assert_eq!(ids(&machines.pc).len(), 1);
            }

            #[test]
            fn then_the_pc_holds_no_row_of_the_line() {
                let (machines, _error) = act();

                assert_eq!(diverging_rows(&machines.pc.data.join("orcnotes.db")), 0);
            }

            #[test]
            fn then_the_pc_keeps_no_undo_log() {
                let (machines, _error) = act();

                assert_eq!(
                    count_in(
                        &machines.pc.data.join("orcnotes.db"),
                        "SELECT COUNT(*) FROM sync_undo"
                    ),
                    0
                );
            }
        }

        mod when_every_database_is_put_right_and_the_pc_redoes_it {
            use super::*;

            #[test]
            fn then_every_database_holds_the_line_once() {
                let machines = a_diverged_line_redone($divergence);

                let lines: Vec<i64> = databases(&machines)
                    .iter()
                    .map(|db| {
                        count_in(
                            db,
                            &format!("SELECT COUNT(*) FROM log_lines WHERE text = '{DIVERGING}'"),
                        )
                    })
                    .collect();

                assert_eq!(lines, vec![1; lines.len()]);
            }

            #[test]
            fn then_no_database_holds_another_row_of_it() {
                let machines = a_diverged_line_redone($divergence);

                let rows: Vec<i64> = databases(&machines)
                    .iter()
                    .map(|db| {
                        count_in(
                            db,
                            &format!("SELECT COUNT(*) FROM log_lines WHERE text = '{EXTRA}'"),
                        )
                    })
                    .collect();

                assert_eq!(rows, vec![0; rows.len()]);
            }

            #[test]
            fn then_no_machine_lists_a_conflict() {
                let machines = a_diverged_line_redone($divergence);

                let listed: Vec<Vec<String>> = [&machines.mac, &machines.pc, &machines.bx]
                    .into_iter()
                    .map(ids)
                    .collect();

                assert_eq!(listed, vec![Vec::<String>::new(); 3]);
            }
        }
    };
}

/// A replay that makes one row fewer than its operation recorded changes
/// nothing, where the pc applies its own line again after a rewind and
/// where the mac and the box's copy apply the pc's (#227).
mod given_the_pcs_line_replays_one_row_fewer_than_it_recorded {
    use super::*;

    when_the_replay_diverges!(Divergence::Fewer);
}

/// A replay that makes one row more than its operation recorded changes
/// nothing either (#227).
mod given_the_pcs_line_replays_one_row_more_than_it_recorded {
    use super::*;

    when_the_replay_diverges!(Divergence::More);
}
