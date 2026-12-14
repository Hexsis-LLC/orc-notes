//! Deadlines across machines (wake-triggers-deadlines FR-032, FR-034,
//! AC-011, AC-016; ADR 0029), through the in-process sync service: the mac,
//! whose workspace `repo` is, with the session s1 and its entry e1; the pc,
//! a checkout of the same repository that links it, with the session p1;
//! and the box, connected but linking nothing, which holds the workspace in
//! its read-only copy of the mac.
//!
//! Every deadline change and deadline-warning change replays to the same
//! state on every machine. Replay checks again only that `entry.deadline`
//! changes an unfinished entry, which otherwise becomes a sync conflict;
//! the writer alone judges `REASON_REQUIRED` and that the deadline is in
//! the future, and a change whose effect is already so applies as nothing,
//! logged as `noop`.

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

const ORIGIN: &str = "git@github.com:Acme/App.git";

/// A deadline far enough ahead that no test reaches it.
const DEADLINE: &str = "2099-06-01T09:00:00.000Z";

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
    /// Each machine syncs, in the order mac, pc, box, and the mac and pc
    /// once more, so every machine has received every operation.
    fn sync_all(&self) {
        for env in [&self.mac, &self.pc, &self.bx, &self.mac, &self.pc] {
            env.ok(&["sync", "now"]);
        }
    }
}

/// The mac, with the workspace `repo`, its session s1 and the entry e1;
/// the pc, linked to it, with its session p1, which has taken e1 over; and
/// the box; all caught up.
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
    json_in(
        &machines.pc,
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

/// e1 as `env` holds it: its own workspace, or the box's copy of the mac.
fn e1(env: &Env, copy: bool) -> Value {
    let args: &[&str] = if copy {
        &[
            "--machine",
            "mac",
            "--workspace",
            "repo",
            "entry",
            "show",
            "e1",
        ]
    } else {
        &["entry", "show", "e1"]
    };
    json(env, args)["entry"].clone()
}

/// e1's deadline on the mac, the pc, and in the box's copy.
fn deadlines(machines: &Machines) -> [Value; 3] {
    [
        e1(&machines.mac, false)["deadline_at"].clone(),
        e1(&machines.pc, false)["deadline_at"].clone(),
        e1(&machines.bx, true)["deadline_at"].clone(),
    ]
}

/// The reason of e1's latest version on the mac, the pc, and in the box's
/// copy.
fn last_reasons(machines: &Machines) -> [Value; 3] {
    let last = |env: &Env, args: &[&str]| {
        json(env, args)["versions"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["reason"]
            .clone()
    };
    [
        last(&machines.mac, &["entry", "history", "e1"]),
        last(&machines.pc, &["entry", "history", "e1"]),
        last(
            &machines.bx,
            &[
                "--machine",
                "mac",
                "--workspace",
                "repo",
                "entry",
                "history",
                "e1",
            ],
        ),
    ]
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

/// The pc sets e1's deadline, in p1.
fn pc_sets(machines: &Machines, when: &str, reason: Option<&str>) {
    let mut args = vec!["entry", "deadline", "set", "e1", when];
    if let Some(reason) = reason {
        args.extend_from_slice(&["--reason", reason]);
    }
    json_in(&machines.pc, "p1", &args);
}

mod given_the_pc_sets_a_deadline_on_its_entry {
    use super::*;

    fn act() -> Machines {
        let machines = setup();
        pc_sets(&machines, DEADLINE, None);
        machines.sync_all();
        machines
    }

    #[test]
    fn then_every_machine_holds_the_deadline() {
        let machines = act();

        assert_eq!(deadlines(&machines), [DEADLINE, DEADLINE, DEADLINE]);
    }
}

mod given_the_pc_moves_its_entrys_deadline {
    use super::*;

    fn act() -> Machines {
        let machines = setup();
        pc_sets(&machines, DEADLINE, None);
        pc_sets(&machines, LATER, Some("The launch moved."));
        machines.sync_all();
        machines
    }

    #[test]
    fn then_every_machine_holds_the_moved_deadline() {
        let machines = act();

        assert_eq!(deadlines(&machines), [LATER, LATER, LATER]);
    }

    #[test]
    fn then_the_mac_keeps_the_moves_reason() {
        let machines = act();

        let history = json(&machines.mac, &["entry", "history", "e1"]);
        let versions = history["versions"].as_array().unwrap();
        assert_eq!(
            versions.last().unwrap()["reason"],
            Value::from("The launch moved.")
        );
    }
}

mod given_the_pc_clears_its_entrys_deadline {
    use super::*;

    fn act() -> Machines {
        let machines = setup();
        pc_sets(&machines, DEADLINE, None);
        json_in(
            &machines.pc,
            "p1",
            &[
                "entry",
                "deadline",
                "clear",
                "e1",
                "--reason",
                "No date any more.",
            ],
        );
        machines.sync_all();
        machines
    }

    #[test]
    fn then_no_machine_holds_a_deadline() {
        let machines = act();

        assert_eq!(
            deadlines(&machines),
            [Value::Null, Value::Null, Value::Null]
        );
    }
}

mod given_the_pc_adds_an_entry_with_a_deadline {
    use super::*;

    fn act() -> (Machines, String) {
        let machines = setup();
        let added = json_in(
            &machines.pc,
            "p1",
            &[
                "entry",
                "add",
                "Test the parser",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--deadline",
                DEADLINE,
            ],
        );
        machines.sync_all();
        let id = added["data"]["entry"]["id"].as_str().unwrap().to_owned();
        (machines, id)
    }

    #[test]
    fn then_the_mac_and_the_boxs_copy_hold_its_deadline() {
        let (machines, id) = act();

        let on = |env: &Env, args: &[&str]| json(env, args)["entry"]["deadline_at"].clone();
        assert_eq!(
            [
                on(&machines.mac, &["entry", "show", &id]),
                on(
                    &machines.bx,
                    &[
                        "--machine",
                        "mac",
                        "--workspace",
                        "repo",
                        "entry",
                        "show",
                        &id
                    ]
                ),
            ],
            [DEADLINE, DEADLINE]
        );
    }
}

mod given_the_pc_changes_the_deadline_warning {
    use super::*;

    fn act() -> Machines {
        let machines = setup();
        json_in(
            &machines.pc,
            "p1",
            &[
                "workspace",
                "set",
                "--deadline-warning",
                "1d",
                "--user-said",
                "Warn me a day before.",
            ],
        );
        machines.sync_all();
        machines
    }

    #[test]
    fn then_the_mac_and_the_boxs_copy_hold_the_new_warning() {
        let machines = act();

        let warning = |env: &Env, args: &[&str]| {
            json(env, args)["settings"]["deadline_warning_secs"]["value"].clone()
        };
        assert_eq!(
            [
                warning(&machines.mac, &["workspace", "show"]),
                warning(
                    &machines.bx,
                    &[
                        "--machine",
                        "mac",
                        "--workspace",
                        "repo",
                        "workspace",
                        "show"
                    ]
                ),
            ],
            [86_400, 86_400]
        );
    }
}

/// The mac takes e1 back, sets `DEADLINE` on it in s1, and gives it back
/// to p1, and syncs; the pc, before receiving any of it, sets the same
/// deadline; then every machine catches up.
fn the_same_deadline_on_both_machines() -> Machines {
    let machines = setup();
    let Machines { mac, .. } = &machines;
    for args in [
        &[
            "entry",
            "move",
            "e1",
            "--to-session",
            "s1",
            "--reason",
            "Taking the parser back.",
        ][..],
        &["entry", "deadline", "set", "e1", DEADLINE],
        &[
            "entry",
            "move",
            "e1",
            "--to-session",
            "p1",
            "--reason",
            "Giving the parser back.",
        ],
    ] {
        json_in(mac, "s1", args);
    }
    mac.ok(&["sync", "now"]);
    pc_sets(&machines, DEADLINE, None);
    machines.sync_all();
    machines
}

mod given_both_machines_set_the_same_deadline {
    use super::*;

    #[test]
    fn then_the_mac_logs_the_pcs_change_as_applying_as_nothing() {
        let machines = the_same_deadline_on_both_machines();

        let state: String = rusqlite::Connection::open(machines.mac.data.join("orcnotes.db"))
            .unwrap()
            .query_row(
                "SELECT state FROM sync_applied ORDER BY seq DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(state, "noop");
    }

    #[test]
    fn then_no_machine_holds_a_conflict() {
        let machines = the_same_deadline_on_both_machines();

        assert_eq!(
            [ids(&machines.mac), ids(&machines.pc), ids(&machines.bx)],
            [Vec::<String>::new(), Vec::new(), Vec::new()]
        );
    }

    #[test]
    fn then_every_machine_holds_the_deadline() {
        let machines = the_same_deadline_on_both_machines();

        assert_eq!(deadlines(&machines), [DEADLINE, DEADLINE, DEADLINE]);
    }

    #[test]
    fn then_the_pcs_change_writes_no_version_anywhere() {
        let machines = the_same_deadline_on_both_machines();

        assert_eq!(
            last_reasons(&machines),
            [
                "Giving the parser back.",
                "Giving the parser back.",
                "Giving the parser back."
            ]
        );
    }
}

/// The mac takes e1 back, sets `DEADLINE` on it in s1, and gives it back
/// to p1, and syncs; the pc, before receiving any of it, sets `LATER`
/// without a reason, since it saw no deadline; then every machine catches
/// up. In the service's order the pc's change moves the mac's deadline.
fn a_deadline_over_the_macs() -> Machines {
    let machines = setup();
    let Machines { mac, .. } = &machines;
    for args in [
        &[
            "entry",
            "move",
            "e1",
            "--to-session",
            "s1",
            "--reason",
            "Taking the parser back.",
        ][..],
        &["entry", "deadline", "set", "e1", DEADLINE],
        &[
            "entry",
            "move",
            "e1",
            "--to-session",
            "p1",
            "--reason",
            "Giving the parser back.",
        ],
    ] {
        json_in(mac, "s1", args);
    }
    mac.ok(&["sync", "now"]);
    pc_sets(&machines, LATER, None);
    machines.sync_all();
    machines
}

/// A deadline after [`DEADLINE`].
const LATER: &str = "2099-07-01T09:00:00.000Z";

mod given_the_pc_set_a_deadline_without_a_reason_over_the_macs {
    use super::*;

    #[test]
    fn then_no_machine_holds_a_conflict() {
        let machines = a_deadline_over_the_macs();

        assert_eq!(
            [ids(&machines.mac), ids(&machines.pc), ids(&machines.bx)],
            [Vec::<String>::new(), Vec::new(), Vec::new()]
        );
    }

    #[test]
    fn then_every_machine_holds_the_pcs_deadline() {
        let machines = a_deadline_over_the_macs();

        assert_eq!(deadlines(&machines), [LATER, LATER, LATER]);
    }
}

/// The mac takes e1 back, drops it, and gives it back to p1, and syncs;
/// the pc, before receiving any of it, sets a deadline on e1; then every
/// machine catches up.
fn a_deadline_on_an_entry_the_mac_finished() -> Machines {
    let machines = setup();
    let Machines { mac, .. } = &machines;
    for args in [
        &[
            "entry",
            "move",
            "e1",
            "--to-session",
            "s1",
            "--reason",
            "Taking the parser back.",
        ][..],
        &[
            "entry",
            "status",
            "e1",
            "dropped",
            "--reason",
            "Not needed.",
        ],
        &[
            "entry",
            "move",
            "e1",
            "--to-session",
            "p1",
            "--reason",
            "Giving the parser back.",
        ],
    ] {
        json_in(mac, "s1", args);
    }
    mac.ok(&["sync", "now"]);
    pc_sets(&machines, DEADLINE, None);
    machines.sync_all();
    machines
}

mod given_the_pc_set_a_deadline_on_an_entry_the_mac_finished_first {
    use super::*;

    #[test]
    fn then_the_conflict_names_the_refusal() {
        let machines = a_deadline_on_an_entry_the_mac_finished();

        let listed = conflicts(&machines.pc);
        assert_eq!(
            listed.iter().map(|c| c["code"].clone()).collect::<Vec<_>>(),
            [Value::from("INVALID_INPUT")]
        );
    }

    #[test]
    fn then_every_machine_lists_it_with_the_same_id() {
        let machines = a_deadline_on_an_entry_the_mac_finished();

        assert_eq!(
            (ids(&machines.mac), ids(&machines.bx)),
            (ids(&machines.pc), ids(&machines.pc))
        );
    }

    #[test]
    fn then_no_machine_holds_the_deadline() {
        let machines = a_deadline_on_an_entry_the_mac_finished();

        assert_eq!(
            deadlines(&machines),
            [Value::Null, Value::Null, Value::Null]
        );
    }
}
