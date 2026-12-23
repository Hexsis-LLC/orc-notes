//! A fresh connect to the same sync service under a new identity
//! (sync-service FR-041, AC-036, issue #235), through the in-process
//! service: the mac, whose workspace `repo` is, with the session s1; the
//! pc, a checkout of the same repository that links it, with the session
//! p1 and the harness `pi` registered only there; and the box, which
//! doesn't link `repo` and holds the mac's work in its copy.
//!
//! The admin removes a machine and adds it again, so it connects afresh
//! under a new identity. It sends no snapshot of a linked workspace: it
//! records its link again, naming its former identity, and every other
//! machine holds the workspace where it did, applying the new identity's
//! writes there and taking them as the former identity's wherever a session
//! or a sync conflict names that one. While a write to a linked workspace
//! waits unsent, the connect is refused with `SYNC_LINKED_UNSENT`, unless a
//! person abandons them with `--abandon-unsent` at a terminal.
// Only a build that shares workspaces between machines runs these.
#![cfg(feature = "sharing")]

mod support;

use orcnotes_core::clock;
use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;
use support::terminal::{Stdout, TerminalRun, run_at_terminal};

const ORIGIN: &str = "git@github.com:Acme/App.git";
const MOVED: &str = "The mac is off for the night; the pc carries on.";
const LINE: &str = "Written under the new identity.";
const WHY: &str = "The mac deleted the entry the line was about.";

fn set_origin(env: &Env) {
    std::fs::write(
        env.repo.join(".git/config"),
        format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {ORIGIN}\n"),
    )
    .unwrap();
}

/// The arguments of a connect to `service` with `token`, sharing.
fn connect_args(service: &SyncService, token: &str) -> Vec<String> {
    [
        "sync",
        "connect",
        &service.url(),
        "--token",
        token,
        "--share-workspaces",
    ]
    .map(str::to_owned)
    .to_vec()
}

fn connect(env: &Env, service: &SyncService, token: &str) {
    let args = connect_args(service, token);
    env.ok(&args.iter().map(String::as_str).collect::<Vec<_>>());
}

/// The three machines, caught up, with their identities on the service.
struct Machines {
    service: SyncService,
    mac: Env,
    pc: Env,
    bx: Env,
    mac_uid: String,
    pc_uid: String,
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

/// The mac, with the workspace `repo`, its session s1 and the entry e1; the
/// pc, linked to it, with its session p1 and the harness `pi`; and the box;
/// all caught up.
fn setup() -> Machines {
    let service = SyncService::start();
    let (mac_uid, token) = service.add_machine("mac");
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
    let (pc_uid, token) = service.add_machine("pc");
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
    pc.ok(&["harness", "add", "pi", "--name", "Pi"]);
    pc.ok(&["session", "start", "p1", "--harness", "codex"]);
    pc.ack_pending("p1");
    pc.ok(&["sync", "now"]);
    let (_, token) = service.add_machine("box");
    let bx = Env::new();
    connect(&bx, &service, &token);
    let machines = Machines {
        service,
        mac,
        pc,
        bx,
        mac_uid,
        pc_uid,
    };
    machines.sync_all();
    machines
}

/// The admin removes the machine `uid`, which `env` runs, and adds it
/// again under the same name: `env` learns of the removal, leaves, and
/// returns the new identity's connect token, and the identity's ID.
fn remove_and_add_again(machines: &Machines, env: &Env, uid: &str, name: &str) -> (String, String) {
    machines.service.remove(uid);
    env.ok(&["sync", "status"]);
    env.ok(&["sync", "disconnect", "--reason", "Removed from sync."]);
    let (uid, token) = machines.service.add_machine(name);
    (token, uid)
}

/// [`remove_and_add_again`], then `env` connects afresh as the new
/// identity: its ID.
fn connect_again(machines: &Machines, env: &Env, uid: &str, name: &str) -> String {
    let (token, uid) = remove_and_add_again(machines, env, uid, name);
    connect(env, &machines.service, &token);
    uid
}

/// Runs a command with `--json`, whatever its outcome, and returns its
/// envelope.
fn envelope(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    env.run(&all).json()
}

/// Runs a command with `--json`, requiring success, and returns its data.
fn data(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(run.code, 0, "{all:?} failed: {}{}", run.stdout, run.stderr);
    run.json()["data"].clone()
}

/// Runs a command in `session` with `--json`, requiring success.
fn data_in(env: &Env, session: &str, args: &[&str]) -> Value {
    let mut all = vec!["--session", session];
    all.extend_from_slice(args);
    data(env, &all)
}

/// The texts of the log lines `env` holds of `repo`: its own, or, on the
/// box, in its copy of the mac.
fn log_texts(env: &Env, copy: bool) -> Vec<String> {
    let args: &[&str] = if copy {
        &["--machine", "mac", "--workspace", "repo", "log"]
    } else {
        &["log"]
    };
    data(env, args)["log_lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["text"].as_str().unwrap().to_owned())
        .collect()
}

/// The IDs of the sync conflicts `env` lists.
fn conflict_ids(env: &Env) -> Vec<String> {
    let shown = data(env, &["sync", "show"]);
    shown["conflicts"]
        .as_array()
        .unwrap_or_else(|| panic!("{shown}"))
        .iter()
        .map(|conflict| {
            conflict["id"]
                .as_str()
                .unwrap_or_else(|| panic!("{conflict}"))
                .to_owned()
        })
        .collect()
}

/// The global ID of the workspace `repo` that `env` holds.
fn repo_gid(env: &Env) -> String {
    rusqlite::Connection::open(env.data.join("orcnotes.db"))
        .unwrap()
        .query_row(
            "SELECT gid FROM workspaces WHERE name = 'repo'",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

/// The envelopes of the operations of the kind `kind` the machine `uid`
/// sent the service for the workspace `repo`.
fn sent_of(machines: &Machines, uid: &str, kind: &str) -> Vec<Value> {
    let repo = repo_gid(&machines.mac);
    let conn = rusqlite::Connection::open(machines.service.database()).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT o.envelope FROM operations o JOIN machines m ON m.id = o.machine_id
              WHERE m.uid = ?1 AND o.kind = ?2 AND o.workspace = ?3 ORDER BY o.seq",
        )
        .unwrap();
    stmt.query_map(rusqlite::params![uid, kind, repo], |row| {
        row.get::<_, String>(0)
    })
    .unwrap()
    .map(|envelope| serde_json::from_str(&envelope.unwrap()).unwrap())
    .collect()
}

/// Marks `env` unable to reach the service, so its writes wait unsent.
fn go_offline(env: &Env) {
    env.sql(&format!(
        "INSERT INTO sync_state (key, value) VALUES ('{}', '{}')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        orcnotes_core::sync::outbox::SEND_FAILED_KEY,
        clock::now()
    ));
}

/// How many log lines of `env` in `repo` wait unsent in its outbox.
fn unsent_in_repo(env: &Env) -> i64 {
    let gid = repo_gid(env);
    rusqlite::Connection::open(env.data.join("orcnotes.db"))
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM sync_outbox
              WHERE sent_at IS NULL AND workspace = ?1 AND kind = 'log.add'",
            [gid],
            |row| row.get(0),
        )
        .unwrap()
}

/// The machines the database at `db` lists as linking `repo`, besides
/// the one that first shared it, sorted.
fn links_in(db: &std::path::Path) -> Vec<String> {
    let conn = rusqlite::Connection::open(db.join("orcnotes.db")).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT l.machine FROM workspace_links l JOIN workspaces w ON w.id = l.workspace_id
              WHERE w.name = 'repo' AND l.first = 0 ORDER BY l.machine",
        )
        .unwrap();
    stmt.query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

mod given_the_mac_connects_again_as_a_new_machine {
    use super::*;

    /// Round 1 of #245's review, L1.
    #[test]
    fn then_the_pc_lists_the_links_of_repo_the_mac_lists() {
        let (machines, _) = setup();

        assert_eq!(links_in(&machines.pc.data), links_in(&machines.mac.data));
    }

    /// Round 1 of #245's review, L1.
    #[test]
    fn then_the_boxs_copy_lists_the_links_of_repo_the_mac_lists() {
        let (machines, _) = setup();
        let copy = orcnotes::copies::copy_dir(&machines.bx.data, &machines.mac_uid);

        assert_eq!(links_in(&copy), links_in(&machines.mac.data));
    }

    /// The machines, and the mac's new identity.
    fn setup() -> (Machines, String) {
        let machines = super::setup();
        let uid = machines.mac_uid.clone();
        let new = connect_again(&machines, &machines.mac, &uid, "mac");
        machines.sync_all();
        (machines, new)
    }

    #[test]
    fn then_it_sends_no_snapshot_of_repo() {
        let (machines, new) = setup();

        assert_eq!(
            sent_of(&machines, &new, "workspace.snapshot"),
            Vec::<Value>::new()
        );
    }

    #[test]
    fn then_it_records_its_link_of_repo_again() {
        let (machines, new) = setup();

        assert_eq!(sent_of(&machines, &new, "workspace.link").len(), 1);
    }

    #[test]
    fn then_its_link_names_its_former_identity() {
        let (machines, new) = setup();

        let link = &sent_of(&machines, &new, "workspace.link")[0];

        assert_eq!(
            link["body"]["former"],
            serde_json::json!([machines.mac_uid]),
            "{link}"
        );
    }

    #[test]
    fn then_its_link_is_at_body_version_2() {
        let (machines, new) = setup();

        let link = &sent_of(&machines, &new, "workspace.link")[0];

        assert_eq!(link["body"]["v"], 2, "{link}");
    }

    mod when_it_logs_a_line_in_s1 {
        use super::*;

        fn act() -> Machines {
            let (machines, _) = setup();
            data_in(&machines.mac, "s1", &["log", "add", LINE]);
            machines.sync_all();
            machines
        }

        #[test]
        fn then_the_pc_holds_the_line() {
            let machines = act();

            assert!(log_texts(&machines.pc, false).contains(&LINE.to_owned()));
        }

        #[test]
        fn then_the_boxs_copy_of_the_mac_holds_the_line() {
            let machines = act();

            assert!(log_texts(&machines.bx, true).contains(&LINE.to_owned()));
        }
    }
}

mod given_the_pc_connects_again_as_a_new_machine {
    use super::*;

    /// The machines, and the pc's new identity.
    fn setup() -> (Machines, String) {
        let machines = super::setup();
        let uid = machines.pc_uid.clone();
        let new = connect_again(&machines, &machines.pc, &uid, "pc");
        machines.sync_all();
        (machines, new)
    }

    #[test]
    fn then_it_sends_no_snapshot_of_repo() {
        let (machines, new) = setup();

        assert_eq!(
            sent_of(&machines, &new, "workspace.snapshot"),
            Vec::<Value>::new()
        );
    }

    #[test]
    fn then_it_records_its_link_of_repo_again() {
        let (machines, new) = setup();

        assert_eq!(sent_of(&machines, &new, "workspace.link").len(), 1);
    }

    mod when_it_logs_a_line_in_p1 {
        use super::*;

        fn act() -> Machines {
            let (machines, _) = setup();
            data_in(&machines.pc, "p1", &["log", "add", LINE]);
            machines.sync_all();
            machines
        }

        #[test]
        fn then_the_mac_holds_the_line() {
            let machines = act();

            assert!(log_texts(&machines.mac, false).contains(&LINE.to_owned()));
        }

        #[test]
        fn then_the_boxs_copy_of_the_mac_holds_the_line() {
            let machines = act();

            assert!(log_texts(&machines.bx, true).contains(&LINE.to_owned()));
        }
    }
}

/// A link written before this build, at body version 1, names no former
/// identity: a plain link stays at version 1, so no reader stops at it.
mod given_the_pcs_first_link_of_repo {
    use super::*;

    #[test]
    fn then_it_is_at_body_version_1() {
        let machines = setup();
        let uid = machines.pc_uid.clone();

        let link = &sent_of(&machines, &uid, "workspace.link")[0];

        assert_eq!(link["body"]["v"], 1, "{link}");
    }
}

/// The pc logs a line in p1 that can't reach the service, then the admin
/// removes it and adds it again.
mod given_the_pc_has_an_unsent_line_in_repo_when_it_is_added_again {
    use super::*;

    /// The machines, and the new identity's connect token.
    fn setup() -> (Machines, String) {
        let machines = super::setup();
        go_offline(&machines.pc);
        data_in(&machines.pc, "p1", &["log", "add", LINE]);
        let uid = machines.pc_uid.clone();
        let (token, _) = remove_and_add_again(&machines, &machines.pc, &uid, "pc");
        (machines, token)
    }

    mod when_it_connects_again {
        use super::*;

        fn act() -> (Machines, Value) {
            let (machines, token) = setup();
            let args = connect_args(&machines.service, &token);
            let refused = envelope(
                &machines.pc,
                &args.iter().map(String::as_str).collect::<Vec<_>>(),
            );
            (machines, refused)
        }

        #[test]
        fn then_it_is_refused_as_sync_linked_unsent() {
            let (_machines, refused) = act();

            assert_eq!(refused["error"]["code"], "SYNC_LINKED_UNSENT", "{refused}");
        }

        #[test]
        fn then_the_refusal_names_repo() {
            let (_machines, refused) = act();

            assert_eq!(
                refused["error"]["details"]["workspaces"],
                serde_json::json!(["repo"]),
                "{refused}"
            );
        }

        #[test]
        fn then_the_refusal_names_the_command_that_abandons_them() {
            let (_machines, refused) = act();

            assert!(
                refused["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("--abandon-unsent"),
                "{refused}"
            );
        }

        #[test]
        fn then_the_line_still_waits_unsent() {
            let (machines, _) = act();

            assert_eq!(unsent_in_repo(&machines.pc), 1);
        }

        #[test]
        fn then_it_stays_unconnected() {
            let (machines, _) = act();

            let status = data(&machines.pc, &["sync", "status"]);

            assert_eq!(status["connected"], false, "{status}");
        }
    }

    #[test]
    fn when_it_connects_again_abandoning_them_with_json_then_it_is_refused_as_human_only() {
        let (machines, token) = setup();
        let mut args = connect_args(&machines.service, &token);
        args.push("--abandon-unsent".to_owned());

        let refused = envelope(
            &machines.pc,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
        );

        assert_eq!(refused["error"]["code"], "HUMAN_ONLY", "{refused}");
    }

    #[test]
    fn when_it_connects_again_abandoning_them_off_a_terminal_then_it_is_refused_as_human_only() {
        let (machines, token) = setup();
        let mut args = connect_args(&machines.service, &token);
        args.push("--abandon-unsent".to_owned());

        let run = run_at_terminal(
            &machines.pc,
            &machines.pc.repo,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
            b"repo\n",
            Stdout::Pipe,
        );

        assert!(
            run.stderr.starts_with("error: Only the user can drop"),
            "{run:?}"
        );
    }

    #[test]
    fn when_it_connects_again_abandoning_them_typing_another_name_then_it_is_refused_as_not_confirmed()
     {
        let (machines, token) = setup();

        let run = abandon_at_terminal(&machines, &token, "radish");

        assert_eq!(
            run.stderr.lines().next().unwrap(),
            "error: Nothing was changed: you typed 'radish', not 'repo'."
        );
    }

    mod when_it_connects_again_abandoning_them_typing_each_name {
        use super::*;

        fn act() -> (Machines, TerminalRun) {
            let (machines, token) = setup();
            let run = abandon_at_terminal(&machines, &token, "repo");
            (machines, run)
        }

        #[test]
        fn then_it_connects() {
            let (_machines, run) = act();

            assert!(run.terminal.contains("Connected this machine"), "{run:?}");
        }

        #[test]
        fn then_the_line_no_longer_waits_unsent() {
            let (machines, _) = act();

            assert_eq!(unsent_in_repo(&machines.pc), 0);
        }
    }

    /// A connect, abandoning the unsent writes to linked workspaces, run at
    /// a terminal where the person types `typed`.
    fn abandon_at_terminal(machines: &Machines, token: &str, typed: &str) -> TerminalRun {
        let mut args = connect_args(&machines.service, token);
        args.push("--abandon-unsent".to_owned());
        run_at_terminal(
            &machines.pc,
            &machines.pc.repo,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
            format!("{typed}\n").as_bytes(),
            Stdout::Terminal,
        )
    }
}

/// The mac, which first shared `repo`, logs a line in s1 that can't reach
/// the service, then the admin removes it and adds it again: `repo` is
/// linked, by the pc, so the line counts as a linked workspace's.
mod given_the_mac_has_an_unsent_line_in_repo_when_it_is_added_again {
    use super::*;

    #[test]
    fn when_it_connects_again_then_it_is_refused_as_sync_linked_unsent() {
        let machines = super::setup();
        go_offline(&machines.mac);
        data_in(&machines.mac, "s1", &["log", "add", LINE]);
        let uid = machines.mac_uid.clone();
        let (token, _) = remove_and_add_again(&machines, &machines.mac, &uid, "mac");
        let args = connect_args(&machines.service, &token);

        let refused = envelope(
            &machines.mac,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
        );

        assert_eq!(refused["error"]["code"], "SYNC_LINKED_UNSENT", "{refused}");
    }
}

/// Issue #235: s1 moves to the pc, which the admin then removes and adds
/// again; the pc connects afresh under a new identity and logs a line in
/// s1, which names the pc's former identity.
mod given_s1_moved_to_the_pc_when_the_pc_connects_again_as_a_new_machine {
    use super::*;

    /// The machines, with s1 moved to the pc, which connected again
    /// `times` times.
    fn setup(times: usize) -> Machines {
        let mut machines = super::setup();
        let moved = envelope(
            &machines.pc,
            &[
                "session",
                "resume",
                "s1",
                "--reason",
                MOVED,
                "--harness",
                "pi",
            ],
        );
        assert_eq!(moved["ok"], true, "{moved}");
        machines.pc.ack_pending("s1");
        machines.sync_all();
        for _ in 0..times {
            let uid = machines.pc_uid.clone();
            machines.pc_uid = connect_again(&machines, &machines.pc, &uid, "pc");
            machines.sync_all();
        }
        machines
    }

    mod when_it_logs_a_line_in_s1 {
        use super::*;

        fn act() -> Machines {
            let machines = setup(1);
            data_in(&machines.pc, "s1", &["log", "add", LINE]);
            machines.sync_all();
            machines
        }

        #[test]
        fn then_the_mac_holds_the_line() {
            let machines = act();

            assert!(log_texts(&machines.mac, false).contains(&LINE.to_owned()));
        }

        #[test]
        fn then_the_boxs_copy_of_the_mac_holds_the_line() {
            let machines = act();

            assert!(log_texts(&machines.bx, true).contains(&LINE.to_owned()));
        }

        #[test]
        fn then_the_mac_lists_no_conflict() {
            let machines = act();

            assert_eq!(conflict_ids(&machines.mac), Vec::<String>::new());
        }

        #[test]
        fn then_the_box_lists_no_conflict() {
            let machines = act();

            assert_eq!(conflict_ids(&machines.bx), Vec::<String>::new());
        }
    }

    /// The pc connects again twice, so its identity changes from the one s1
    /// moved to, to a second, to a third.
    mod when_it_connects_again_twice_and_logs_a_line_in_s1 {
        use super::*;

        fn act() -> Machines {
            let machines = setup(2);
            data_in(&machines.pc, "s1", &["log", "add", LINE]);
            machines.sync_all();
            machines
        }

        #[test]
        fn then_the_mac_holds_the_line() {
            let machines = act();

            assert!(log_texts(&machines.mac, false).contains(&LINE.to_owned()));
        }

        #[test]
        fn then_the_boxs_copy_of_the_mac_holds_the_line() {
            let machines = act();

            assert!(log_texts(&machines.bx, true).contains(&LINE.to_owned()));
        }
    }

    /// Round 1 of #245's review: the box links `repo` from its copy of the
    /// mac once the pc has connected again, then the pc logs a line in s1.
    mod when_the_box_links_repo_then_the_pc_logs_a_line_in_s1 {
        use super::*;

        fn act() -> Machines {
            let machines = setup(1);
            set_origin(&machines.bx);
            machines.bx.ok(&[
                "workspace",
                "link",
                "repo",
                "--machine",
                "mac",
                "--reason",
                "Review the parser from the box.",
            ]);
            machines.sync_all();
            data_in(&machines.pc, "s1", &["log", "add", LINE]);
            machines.sync_all();
            machines
        }

        #[test]
        fn then_the_box_holds_the_line() {
            let machines = act();

            assert!(log_texts(&machines.bx, false).contains(&LINE.to_owned()));
        }

        #[test]
        fn then_the_box_lists_no_conflict() {
            let machines = act();

            assert_eq!(conflict_ids(&machines.bx), Vec::<String>::new());
        }
    }
}

/// Issue #235: the mac drops and deletes e1 and syncs; the pc, before
/// receiving it, logs a line about e1 in p1, which reaches the service; the
/// admin removes the pc and adds it again, and the pc connects afresh and
/// logs a second line in p1 before it receives the delete. The pc's first
/// line conflicts under its former identity, and the second, its new
/// identity's, is held with it.
mod given_the_pcs_line_conflicts_after_it_connects_again_as_a_new_machine {
    use super::*;

    const SECOND: &str = "The second line, under the new identity.";

    fn setup() -> Machines {
        let machines = super::setup();
        let Machines { mac, pc, .. } = &machines;
        data_in(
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
        data_in(
            mac,
            "s1",
            &["entry", "delete", "e1", "--reason", "Shipped."],
        );
        mac.ok(&["sync", "now"]);
        data_in(pc, "p1", &["log", "add", LINE, "--entry", "e1"]);
        let uid = machines.pc_uid.clone();
        connect_again(&machines, pc, &uid, "pc");
        data_in(pc, "p1", &["log", "add", SECOND]);
        machines.sync_all();
        machines
    }

    mod when_every_machine_catches_up {
        use super::*;

        #[test]
        fn then_the_mac_holds_the_second_line_with_the_conflict() {
            let machines = setup();

            assert!(!log_texts(&machines.mac, false).contains(&SECOND.to_owned()));
        }

        #[test]
        fn then_the_boxs_copy_holds_the_second_line_with_the_conflict() {
            let machines = setup();

            assert!(!log_texts(&machines.bx, true).contains(&SECOND.to_owned()));
        }

        #[test]
        fn then_the_pc_holds_the_second_line_with_the_conflict() {
            let machines = setup();

            assert!(!log_texts(&machines.pc, false).contains(&SECOND.to_owned()));
        }
    }

    mod when_the_pc_drops_it {
        use super::*;

        fn act() -> (Machines, Value) {
            let machines = setup();
            let id = conflict_ids(&machines.pc)[0].clone();
            let settled = envelope(
                &machines.pc,
                &["sync", "settle", &id, "--drop", "--reason", WHY],
            );
            machines.sync_all();
            (machines, settled)
        }

        #[test]
        fn then_it_is_settled() {
            let (_machines, settled) = act();

            assert_eq!(settled["ok"], true, "{settled}");
        }

        #[test]
        fn then_the_mac_lists_no_conflict() {
            let (machines, _) = act();

            assert_eq!(conflict_ids(&machines.mac), Vec::<String>::new());
        }

        #[test]
        fn then_the_box_lists_no_conflict() {
            let (machines, _) = act();

            assert_eq!(conflict_ids(&machines.bx), Vec::<String>::new());
        }
    }
}

/// The mac is removed and connects again before it receives the pc's link,
/// so `repo` is unlinked as it sees it and it sends a snapshot of `repo`,
/// which reaches the pc, where `repo` is linked.
mod given_the_mac_connects_again_before_it_receives_the_pcs_link {
    use super::*;

    /// The machines, and the mac's new identity.
    fn setup() -> (SyncService, Env, Env, String) {
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        let mac = Env::new();
        set_origin(&mac);
        mac.ok(&["init"]);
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
        pc.ok(&["sync", "now"]);
        service.remove(&uid);
        mac.ok(&["sync", "status"]);
        mac.ok(&["sync", "disconnect", "--reason", "Removed from sync."]);
        let (new, token) = service.add_machine("mac");
        connect(&mac, &service, &token);
        mac.ok(&["sync", "now"]);
        (service, mac, pc, new)
    }

    /// The service's envelopes of the operations of the kind `kind` that
    /// the machine `uid` sent.
    fn sent(service: &SyncService, uid: &str, kind: &str) -> Vec<Value> {
        let conn = rusqlite::Connection::open(service.database()).unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT o.envelope FROM operations o JOIN machines m ON m.id = o.machine_id
                  WHERE m.uid = ?1 AND o.kind = ?2 ORDER BY o.seq",
            )
            .unwrap();
        stmt.query_map(rusqlite::params![uid, kind], |row| row.get::<_, String>(0))
            .unwrap()
            .map(|envelope| serde_json::from_str(&envelope.unwrap()).unwrap())
            .collect()
    }

    #[test]
    fn then_it_sends_a_snapshot_of_repo() {
        let (service, _mac, _pc, new) = setup();

        assert_eq!(sent(&service, &new, "workspace.snapshot").len(), 1);
    }

    #[test]
    fn when_the_pc_catches_up_then_it_logs_the_snapshot_as_applied_as_nothing() {
        let (service, _mac, pc, new) = setup();
        let op = sent(&service, &new, "workspace.snapshot")[0]["op"]
            .as_str()
            .unwrap()
            .to_owned();

        pc.ok(&["sync", "now"]);

        let state: String = rusqlite::Connection::open(pc.data.join("orcnotes.db"))
            .unwrap()
            .query_row(
                "SELECT state FROM sync_applied WHERE op = ?1",
                [&op],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(state, "noop");
    }
}

/// A connect, abandoning the unsent writes to linked workspaces, that `env`
/// runs at a terminal where the person types `typed`.
fn abandon_at(env: &Env, service: &SyncService, token: &str, typed: &str) -> TerminalRun {
    let mut args = connect_args(service, token);
    args.push("--abandon-unsent".to_owned());
    run_at_terminal(
        env,
        &env.repo,
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
        format!("{typed}\n").as_bytes(),
        Stdout::Terminal,
    )
}

/// The titles of the entries `env` holds of `repo`.
fn entry_titles(env: &Env) -> Vec<String> {
    let mut titles: Vec<String> = data(env, &["entry", "list", "--all"])["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["title"].as_str().unwrap().to_owned())
        .collect();
    titles.sort();
    titles
}

/// Round 1 of #245's review: s1 moves to the pc, which pauses; the admin
/// adds the pc again as pc2 without removing the pc, so the pc's former
/// identity is still listed, and the pc connects as pc2 and logs a line in
/// s1.
mod given_s1_moved_to_the_pc_when_it_is_added_again_without_removing_the_old_one {
    use super::*;

    fn act() -> (Machines, Value) {
        let machines = setup();
        machines.pc.ok(&[
            "session",
            "resume",
            "s1",
            "--reason",
            MOVED,
            "--harness",
            "pi",
        ]);
        machines.pc.ack_pending("s1");
        machines.sync_all();
        machines
            .pc
            .ok(&["sync", "disconnect", "--reason", "A pause for the night."]);
        let (_, token) = machines.service.add_machine("pc2");
        connect(&machines.pc, &machines.service, &token);
        let logged = envelope(&machines.pc, &["--session", "s1", "log", "add", LINE]);
        machines.sync_all();
        (machines, logged)
    }

    #[test]
    fn then_the_mac_and_the_pc_agree_on_the_line() {
        let (machines, logged) = act();

        assert_eq!(
            log_texts(&machines.mac, false).contains(&LINE.to_owned()),
            log_texts(&machines.pc, false).contains(&LINE.to_owned()),
            "{logged}"
        );
    }

    #[test]
    fn then_the_mac_lists_no_conflict() {
        let (machines, _) = act();

        assert_eq!(conflict_ids(&machines.mac), Vec::<String>::new());
    }
}

/// Round 1 of #245's review: the mac is on the service s2 as one identity
/// before it holds `repo`, moves to s1, where it shares `repo` and the pc
/// links it, then comes back to s2 as a new identity, the admin having
/// removed the first. No machine on s2 ever held `repo`.
mod given_the_mac_comes_back_to_s2_after_the_pc_linked_repo_on_s1 {
    use super::*;

    fn act() -> (SyncService, String) {
        let s2 = SyncService::start();
        let (first, token) = s2.add_machine("mac");
        let mac = Env::new();
        set_origin(&mac);
        connect(&mac, &s2, &token);
        mac.ok(&["sync", "now"]);
        mac.ok(&["sync", "disconnect", "--reason", "Moving to s1."]);
        mac.ok(&["init"]);
        let s1 = SyncService::start();
        let (_, token) = s1.add_machine("mac");
        connect(&mac, &s1, &token);
        mac.ok(&["sync", "now"]);
        let (_, token) = s1.add_machine("pc");
        let pc = Env::new();
        set_origin(&pc);
        connect(&pc, &s1, &token);
        pc.ok(&["sync", "now"]);
        pc.ok(&[
            "workspace",
            "link",
            "repo",
            "--reason",
            "Work on the parser from the pc too.",
        ]);
        pc.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        mac.ok(&["sync", "disconnect", "--reason", "Back to s2."]);
        s2.remove(&first);
        let (again, token) = s2.add_machine("mac");
        connect(&mac, &s2, &token);
        mac.ok(&["sync", "now"]);
        (s2, again)
    }

    /// The kinds of the operations the identity `uid` sent `service`.
    fn kinds(service: &SyncService, uid: &str) -> Vec<String> {
        let conn = rusqlite::Connection::open(service.database()).unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT o.kind FROM operations o JOIN machines m ON m.id = o.machine_id
                  WHERE m.uid = ?1 ORDER BY o.seq",
            )
            .unwrap();
        stmt.query_map([uid], |row| row.get::<_, String>(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn then_it_sends_a_snapshot_of_repo_to_s2() {
        let (s2, uid) = act();

        assert!(
            kinds(&s2, &uid).contains(&"workspace.snapshot".to_owned()),
            "{:?}",
            kinds(&s2, &uid)
        );
    }

    #[test]
    fn then_it_sends_no_link_of_repo_to_s2() {
        let (s2, uid) = act();

        assert!(
            !kinds(&s2, &uid).contains(&"workspace.link".to_owned()),
            "{:?}",
            kinds(&s2, &uid)
        );
    }
}

/// The pc's workflow `newest` reaches the service after a line of the mac's,
/// and the pc hears of neither before it goes offline. It deletes `newest`
/// unsent, its other repository's workflows take the freed IDs, and it
/// connects afresh abandoning the delete, which puts `newest` back under
/// another ID. The line then rewinds the pc's sent writes, whose undo logs
/// name `newest` by its old one.
mod given_the_pc_abandons_a_delete_of_a_workflow_it_sent_but_never_heard_back_about {
    use super::*;

    /// The machines, and the pc's other repository's workflows before the
    /// connect.
    fn act() -> (Machines, Vec<String>) {
        let machines = setup();
        let pc = &machines.pc;
        go_offline(pc);
        data_in(pc, "p1", &["workflow", "create", "newest"]);
        data_in(
            pc,
            "p1",
            &[
                "workflow", "status", "add", "newest", "over", "--group", "done",
            ],
        );
        data_in(&machines.mac, "s1", &["log", "add", LINE]);
        let sent = orcnotes_sync_client::send::send(
            &orcnotes_core::sync::settings::Files::in_dir(&pc.data),
            orcnotes_sync_client::INTERACTIVE,
            true,
        );
        assert_eq!(sent.waiting, 0, "{sent:?}");
        go_offline(pc);
        data_in(
            pc,
            "p1",
            &[
                "workflow",
                "delete",
                "newest",
                "--move-to",
                "work:todo",
                "--reason",
                WHY,
            ],
        );
        let other = pc.root.path().join("other");
        std::fs::create_dir_all(other.join(".git")).unwrap();
        let run = pc.run_with(&other, &["init"], &[]);
        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        let others = workflows(pc, "other");
        let (token, _) = remove_and_add_again(&machines, pc, &machines.pc_uid, "pc");
        let run = abandon_at(pc, &machines.service, &token, "repo");
        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        machines.sync_all();
        (machines, others)
    }

    /// The workflows of `workspace` on `env` and their statuses.
    fn workflows(env: &Env, workspace: &str) -> Vec<String> {
        let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT f.gid || ' ' || f.name || ' ' || IFNULL(group_concat(s.gid || s.name), '')
                   FROM workflows f LEFT JOIN statuses s ON s.workflow_id = f.id
                   JOIN workspaces w ON w.id = f.workspace_id
                  WHERE w.name = ?1 GROUP BY f.id ORDER BY 1",
            )
            .unwrap();
        stmt.query_map([workspace], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn then_its_other_workspace_is_as_it_was() {
        let (machines, others) = act();

        assert_eq!(workflows(&machines.pc, "other"), others);
    }

    #[test]
    fn then_it_holds_the_workflows_the_mac_holds() {
        let (machines, _) = act();

        assert_eq!(
            workflows(&machines.pc, "repo"),
            workflows(&machines.mac, "repo")
        );
    }
}

/// Round 1 of #245's review: the pc logs a line and adds an entry in p1
/// while it can't reach the service, then the admin removes it and adds it
/// again, and a person connects it afresh, abandoning those writes.
mod given_the_pc_abandons_its_unsent_writes_to_repo_when_it_connects_again {
    use super::*;

    const ABANDONED: &str = "An entry no other machine gets.";

    /// The machines, and the abandoned entry's ID on the pc.
    fn setup() -> (Machines, String) {
        let (machines, entry, _) = abandon();
        (machines, entry)
    }

    /// [`setup`], with the connect's run at the terminal.
    fn abandon() -> (Machines, String, TerminalRun) {
        let machines = super::setup();
        go_offline(&machines.pc);
        data_in(&machines.pc, "p1", &["log", "add", LINE]);
        let added = data_in(
            &machines.pc,
            "p1",
            &[
                "entry",
                "add",
                ABANDONED,
                "--workflow",
                "work",
                "--status",
                "todo",
            ],
        );
        let entry = added["entry"]["id"].as_str().unwrap().to_owned();
        let uid = machines.pc_uid.clone();
        let (token, _) = remove_and_add_again(&machines, &machines.pc, &uid, "pc");
        let run = abandon_at(&machines.pc, &machines.service, &token, "repo");
        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        machines.sync_all();
        (machines, entry, run)
    }

    /// The final review of #245, L2.
    #[test]
    fn then_it_names_the_backup_it_took_first() {
        let (machines, _, run) = abandon();

        let backups = abandon_backups(&machines.pc);

        assert_eq!(backups.len(), 1, "{backups:?}");
        assert!(
            run.terminal.contains(&backups[0].display().to_string()),
            "{run:?}"
        );
    }

    /// The final review of #245, L2.
    #[test]
    fn then_its_backup_holds_the_line() {
        let (machines, _, _) = abandon();

        let backup = rusqlite::Connection::open(&abandon_backups(&machines.pc)[0]).unwrap();
        let held: i64 = backup
            .query_row(
                "SELECT COUNT(*) FROM log_lines WHERE text = ?1",
                [LINE],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(held, 1);
    }

    #[test]
    fn then_the_pc_no_longer_holds_the_line() {
        let (machines, _) = setup();

        assert!(!log_texts(&machines.pc, false).contains(&LINE.to_owned()));
    }

    #[test]
    fn then_the_pc_holds_the_entries_the_mac_holds() {
        let (machines, _) = setup();

        assert_eq!(entry_titles(&machines.pc), entry_titles(&machines.mac));
    }

    mod when_it_moves_the_abandoned_entry_and_everything_syncs {
        use super::*;

        fn act() -> Machines {
            let (machines, entry) = setup();
            machines
                .pc
                .run(&["--session", "p1", "entry", "status", &entry, "doing"]);
            machines.sync_all();
            machines
        }

        #[test]
        fn then_the_mac_lists_no_conflict() {
            let machines = act();

            assert_eq!(conflict_ids(&machines.mac), Vec::<String>::new());
        }
    }
}

/// The mac drops and deletes e1 and syncs; the pc logs a line about e1 in
/// p1 and syncs, so the line conflicts there under the pc's identity.
/// Returns the machines and the conflict's ID.
fn conflict_in_p1() -> (Machines, String) {
    let machines = setup();
    data_in(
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
    data_in(
        &machines.mac,
        "s1",
        &["entry", "delete", "e1", "--reason", "Shipped."],
    );
    machines.mac.ok(&["sync", "now"]);
    data_in(&machines.pc, "p1", &["log", "add", LINE, "--entry", "e1"]);
    machines.pc.ok(&["sync", "now"]);
    let id = conflict_ids(&machines.pc)
        .first()
        .cloned()
        .expect("the pc's line conflicts");
    (machines, id)
}

/// Round 2 of #245's review, M1: the pc's line conflicts in p1; the pc
/// pauses, and the admin adds it again as pc2 without removing the pc, so
/// the conflict's identity is still listed, and the pc connects as pc2.
mod given_the_pcs_conflict_under_p1_when_it_is_added_again_without_removing_the_old_one {
    use super::*;

    const SECOND: &str = "The second line, as pc2.";

    fn setup() -> Machines {
        let (machines, _) = conflict_in_p1();
        machines
            .pc
            .ok(&["sync", "disconnect", "--reason", "A pause for the night."]);
        let (_, token) = machines.service.add_machine("pc2");
        connect(&machines.pc, &machines.service, &token);
        machines
    }

    #[test]
    fn then_its_writes_in_p1_apply() {
        let machines = setup();

        let logged = envelope(&machines.pc, &["--session", "p1", "log", "add", SECOND]);

        assert_eq!(logged["ok"], true, "{logged}");
    }

    /// Round 3 of #245's review, L1.
    #[test]
    fn then_the_settle_refusal_says_the_conflict_is_under_its_earlier_identity() {
        let machines = setup();
        let id = conflict_ids(&machines.pc)[0].clone();

        let refused = envelope(
            &machines.pc,
            &["sync", "settle", &id, "--drop", "--reason", WHY],
        );

        assert!(
            refused["error"]["message"]
                .as_str()
                .is_some_and(|message| message.contains("this machine's earlier identity")),
            "{refused}"
        );
    }

    /// Round 3 of #245's review, L1.
    #[test]
    fn then_sync_show_says_the_conflict_is_under_its_earlier_identity() {
        let machines = setup();

        let shown = data(&machines.pc, &["sync", "show"]);

        assert_eq!(shown["conflicts"][0]["earlier_identity"], true, "{shown}");
    }

    #[test]
    fn when_it_logs_a_line_in_p1_and_everything_syncs_then_the_mac_holds_it() {
        let machines = setup();
        data_in(&machines.pc, "p1", &["log", "add", SECOND]);

        machines.sync_all();

        assert!(log_texts(&machines.mac, false).contains(&SECOND.to_owned()));
    }
}

/// Round 2 of #245's review, M1, and round 1 of #251's, M3: the pc's line
/// conflicts in p1, which only the pc settles, while the service still
/// lists the mac; the pc pauses to move to another service. The owner's
/// "Settle first" (2026-12-16): connecting to another service is refused
/// while this machine holds a conflict it could settle.
mod given_the_pcs_conflict_under_p1_when_it_switches_to_another_service {
    use super::*;

    /// The pc pauses, and connects to another service with `token`.
    fn act() -> (Machines, String, SyncService, String, Value) {
        let (machines, id) = conflict_in_p1();
        machines.pc.ok(&[
            "sync",
            "disconnect",
            "--reason",
            "Moving to another service.",
        ]);
        let other = SyncService::start();
        let (_, token) = other.add_machine("pc");
        let args = connect_args(&other, &token);
        let mut all = vec!["--json"];
        all.extend(args.iter().map(String::as_str));
        let connected = machines.pc.run(&all).json();
        (machines, id, other, token, connected)
    }

    #[test]
    fn then_the_connect_is_refused_as_sync_conflict_pending() {
        let (_, _, _, _, connected) = act();

        assert_eq!(
            connected["error"]["code"], "SYNC_CONFLICT_PENDING",
            "{connected}"
        );
    }

    #[test]
    fn then_the_refusal_names_its_conflict() {
        let (_, id, _, _, connected) = act();

        assert_eq!(
            connected["error"]["details"]["conflicts"],
            serde_json::json!([id]),
            "{connected}"
        );
    }

    /// #251's review round 2, L1: `sync settle` takes no `--user-said`.
    #[test]
    fn then_the_refusal_advises_no_user_said() {
        let (_, _, _, _, connected) = act();

        assert!(
            !connected["error"]["message"]
                .as_str()
                .unwrap()
                .contains("--user-said"),
            "{connected}"
        );
    }

    /// The refused connect used nothing: once the pc settles, paused, as
    /// when the old service is gone, a person connects it with the same
    /// token, abandoning the settle it can't send.
    #[test]
    fn when_it_settles_paused_then_the_same_token_connects_it() {
        let (machines, id, other, token, _) = act();
        machines
            .pc
            .ok(&["sync", "settle", &id, "--drop", "--reason", WHY]);
        let mut args = connect_args(&other, &token);
        args.push("--abandon-unsent".to_owned());

        let run = run_at_terminal(
            &machines.pc,
            &machines.pc.repo,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
            b"repo\n",
            Stdout::Terminal,
        );

        assert_eq!(run.code, 0, "{run:?}");
    }
}

/// Round 2 of #251's review, M-B: the pc's line conflicts in p1, and the
/// pc pauses; another sync service then takes the service's address, as
/// one set up afresh there does, and the pc connects to it with a new
/// connect token.
mod given_the_pcs_conflict_under_p1_when_another_service_takes_its_address {
    use super::*;

    fn act() -> (Machines, String, Value) {
        let (machines, id) = conflict_in_p1();
        machines.pc.ok(&[
            "sync",
            "disconnect",
            "--reason",
            "Moving to another service.",
        ]);
        machines
            .service
            .execute("UPDATE service SET id = 'another-service'");
        let token = machines.service.new_token(&machines.pc_uid);
        let args = connect_args(&machines.service, &token);
        let connected = envelope(
            &machines.pc,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        (machines, id, connected)
    }

    #[test]
    fn then_the_connect_is_refused_as_sync_conflict_pending() {
        let (_, _, connected) = act();

        assert_eq!(
            connected["error"]["code"], "SYNC_CONFLICT_PENDING",
            "{connected}"
        );
    }

    #[test]
    fn then_the_refusal_says_the_token_is_used() {
        let (_, _, connected) = act();

        assert_eq!(
            connected["error"]["details"]["token_used"], true,
            "{connected}"
        );
    }

    #[test]
    fn then_the_refusal_doesnt_say_the_token_is_unused() {
        let (_, _, connected) = act();

        assert!(
            !connected["error"]["message"]
                .as_str()
                .unwrap()
                .contains("unused"),
            "{connected}"
        );
    }

    #[test]
    fn then_the_refusal_advises_a_person_to_connect_abandoning_unsent() {
        let (_, _, connected) = act();

        assert!(
            connected["error"]["message"]
                .as_str()
                .unwrap()
                .contains("--abandon-unsent"),
            "{connected}"
        );
    }

    /// As the refusal advises: the pc settles paused, and a person connects
    /// it with a new token, abandoning the settle it can't send.
    #[test]
    fn when_it_settles_paused_and_a_person_connects_abandoning_unsent_then_it_connects() {
        let (machines, id, _) = act();
        machines
            .pc
            .ok(&["sync", "settle", &id, "--drop", "--reason", WHY]);
        let token = machines.service.new_token(&machines.pc_uid);
        let mut args = connect_args(&machines.service, &token);
        args.push("--abandon-unsent".to_owned());

        let run = run_at_terminal(
            &machines.pc,
            &machines.pc.repo,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
            b"repo\n",
            Stdout::Terminal,
        );

        assert_eq!(run.code, 0, "{run:?}");
    }
}

/// Round 1 of #251's review, M3: as above, but the pc settles its conflict
/// on the service first, as the refusal advises, and then switches.
mod given_the_pc_settles_its_conflict_before_it_switches_to_another_service {
    use super::*;

    fn act() -> (Machines, String, Value) {
        let (machines, id) = conflict_in_p1();
        machines
            .pc
            .ok(&["sync", "settle", &id, "--drop", "--reason", WHY]);
        machines.pc.ok(&["sync", "now"]);
        machines.mac.ok(&["sync", "now"]);
        machines.pc.ok(&[
            "sync",
            "disconnect",
            "--reason",
            "Moving to another service.",
        ]);
        let other = SyncService::start();
        let (_, token) = other.add_machine("pc");
        let args = connect_args(&other, &token);
        let connected = envelope(
            &machines.pc,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        (machines, id, connected)
    }

    #[test]
    fn then_it_connects_to_the_other_service() {
        let (_, _, connected) = act();

        assert_eq!(connected["ok"], true, "{connected}");
    }

    #[test]
    fn then_the_mac_holds_the_conflict_settled() {
        let (machines, id, _) = act();

        let shown = data(&machines.mac, &["sync", "show", &id]);

        assert_eq!(
            shown["conflict"]["settled"]["settlement"], "drop",
            "{shown}"
        );
    }
}

/// The ID `env` connects to its sync service as.
fn uid_of(env: &Env) -> String {
    orcnotes_core::sync::settings::Files::in_dir(&env.data)
        .connection()
        .unwrap()
        .unwrap()
        .machine
        .id
}

/// Round 2 of #245's review, M2: the box links `repo` from its copy of the
/// mac while it can't reach the service, so the link waits unsent with no
/// undo log; then the admin removes it and adds it again, and a person
/// connects it afresh, abandoning the unsent writes.
mod given_the_box_links_repo_while_offline_when_it_is_added_again_and_abandons {
    use super::*;

    fn act() -> (Machines, TerminalRun) {
        let machines = setup();
        set_origin(&machines.bx);
        go_offline(&machines.bx);
        machines.bx.ok(&[
            "workspace",
            "link",
            "repo",
            "--machine",
            "mac",
            "--reason",
            "Review the parser from the box.",
        ]);
        let uid = uid_of(&machines.bx);
        let (token, _) = remove_and_add_again(&machines, &machines.bx, &uid, "box");
        let run = abandon_at(&machines.bx, &machines.service, &token, "repo");
        if run.code == 0 {
            machines.sync_all();
        }
        (machines, run)
    }

    #[test]
    fn then_it_connects() {
        let (_machines, run) = act();

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn then_the_box_lists_the_links_of_repo_the_pc_lists() {
        let (machines, _) = act();

        assert_eq!(links_in(&machines.bx.data), links_in(&machines.pc.data));
    }

    #[test]
    fn then_the_mac_holds_a_line_the_box_logs_in_repo() {
        let (machines, _) = act();
        machines
            .bx
            .ok(&["session", "start", "b1", "--harness", "codex"]);
        machines.bx.ack_pending("b1");
        data_in(&machines.bx, "b1", &["log", "add", LINE]);

        machines.sync_all();

        assert!(log_texts(&machines.mac, false).contains(&LINE.to_owned()));
    }
}

/// Round 2 of #245's review, M2: the pc logs a line in p1 while it can't
/// reach the service, and its undo log can't be read; the admin removes the
/// pc and adds it again, and a person abandons the unsent writes.
mod given_the_pcs_unsent_line_cant_be_taken_back_when_it_abandons {
    use super::*;

    fn act() -> (Machines, TerminalRun) {
        let machines = setup();
        go_offline(&machines.pc);
        data_in(&machines.pc, "p1", &["log", "add", LINE]);
        machines
            .pc
            .sql("UPDATE sync_undo SET undo = 'not an undo log'");
        let uid = machines.pc_uid.clone();
        let (token, _) = remove_and_add_again(&machines, &machines.pc, &uid, "pc");
        let run = abandon_at(&machines.pc, &machines.service, &token, "repo");
        (machines, run)
    }

    #[test]
    fn then_it_is_refused() {
        let (_machines, run) = act();

        assert_eq!(run.code, 1, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn then_the_refusal_doesnt_point_back_to_abandon_unsent() {
        let (_machines, run) = act();

        assert!(!run.stderr.contains("--abandon-unsent"), "{}", run.stderr);
    }

    #[test]
    fn then_the_refusal_says_to_report_it() {
        let (_machines, run) = act();

        assert!(
            run.stderr
                .contains("https://github.com/Hexsis-LLC/orc-notes/issues"),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn then_the_line_still_waits_unsent() {
        let (machines, _) = act();

        assert_eq!(unsent_in_repo(&machines.pc), 1);
    }

    #[test]
    fn then_the_pc_still_holds_the_line() {
        let (machines, _) = act();

        assert!(log_texts(&machines.pc, false).contains(&LINE.to_owned()));
    }
}

/// Round 2 of #245's review, L3: the mac, which first shared `repo`,
/// pauses, and the admin adds it again as mac2 without removing the mac, so
/// its earlier identity is still listed and no other machine takes mac2 as
/// the mac; the mac connects as mac2.
mod given_the_mac_is_added_again_without_removing_the_old_one {
    use super::*;

    fn setup() -> Machines {
        let machines = super::setup();
        machines
            .mac
            .ok(&["sync", "disconnect", "--reason", "A pause for the night."]);
        let (_, token) = machines.service.add_machine("mac2");
        connect(&machines.mac, &machines.service, &token);
        machines.sync_all();
        machines
    }

    #[test]
    fn then_the_pc_lists_the_links_of_repo_the_mac_lists() {
        let machines = setup();

        assert_eq!(links_in(&machines.pc.data), links_in(&machines.mac.data));
    }

    #[test]
    fn then_the_boxs_copy_lists_the_links_of_repo_the_mac_lists() {
        let machines = setup();
        let copy = orcnotes::copies::copy_dir(&machines.bx.data, &machines.mac_uid);

        assert_eq!(links_in(&copy), links_in(&machines.mac.data));
    }

    /// Round 3 of #245's review, L2: then the admin removes both of the
    /// mac's identities and adds it again, and it connects as a third.
    #[test]
    fn when_both_identities_are_removed_and_it_connects_again_then_the_pc_lists_the_links_of_repo_the_mac_lists()
     {
        let machines = setup();
        let second = uid_of(&machines.mac);
        machines.service.remove(&machines.mac_uid);
        connect_again(&machines, &machines.mac, &second, "mac");
        machines.sync_all();

        assert_eq!(links_in(&machines.pc.data), links_in(&machines.mac.data));
    }
}

/// The backups of `env`'s database a fresh connect took before taking back
/// the unsent writes it abandoned.
fn abandon_backups(env: &Env) -> Vec<std::path::PathBuf> {
    let mut backups: Vec<std::path::PathBuf> = std::fs::read_dir(&env.data)
        .unwrap()
        .map(|found| found.unwrap().path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("orcnotes.db.backup-abandon-"))
        })
        .collect();
    backups.sort();
    backups
}

/// The final review of #245, L1: the mac, which first shared `repo`, is
/// removed, and records its checkout's location before it learns it can no
/// longer send, so that location is its only write waiting unsent; then the
/// admin adds it again.
mod given_the_macs_only_unsent_write_is_its_location_when_it_is_added_again {
    use super::*;

    /// The machines, and the mac's new connect token.
    fn setup() -> (Machines, String) {
        let machines = super::setup();
        let gid = repo_gid(&machines.mac);
        machines.service.remove(&machines.mac_uid);
        machines.mac.sql(&format!(
            "DELETE FROM sync_state WHERE key = 'located:{gid}'"
        ));
        machines.mac.run(&["sync", "now"]);
        machines.mac.ok(&["sync", "status"]);
        machines
            .mac
            .ok(&["sync", "disconnect", "--reason", "Removed from sync."]);
        let (_, token) = machines.service.add_machine("mac");
        (machines, token)
    }

    #[test]
    fn then_its_only_unsent_write_to_repo_is_a_location() {
        let (machines, _) = setup();
        let conn = rusqlite::Connection::open(machines.mac.data.join("orcnotes.db")).unwrap();
        let mut stmt = conn
            .prepare("SELECT kind FROM sync_outbox WHERE sent_at IS NULL AND workspace = ?1")
            .unwrap();

        let kinds: Vec<String> = stmt
            .query_map([repo_gid(&machines.mac)], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();

        assert_eq!(kinds, ["workspace.locate"]);
    }

    #[test]
    fn when_it_connects_again_then_it_connects() {
        let (machines, token) = setup();

        let connected = envelope(
            &machines.mac,
            &connect_args(&machines.service, &token)
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        );

        assert_eq!(connected["ok"], true, "{connected}");
    }
}

/// The final review of #245, L2: the mac, which first shared `repo`, logs a
/// line in s1 that can't reach the service, then leaves it for another
/// service, and a person connects it there abandoning the unsent writes.
mod given_the_mac_switches_to_another_service_abandoning_its_unsent_line_in_repo {
    use super::*;

    /// The machines, the other service, and the connect's run at the
    /// terminal, after the mac syncs with the other service.
    fn act() -> (Machines, SyncService, TerminalRun) {
        let machines = super::setup();
        go_offline(&machines.mac);
        data_in(&machines.mac, "s1", &["log", "add", LINE]);
        machines.mac.ok(&[
            "sync",
            "disconnect",
            "--reason",
            "Moving to another service.",
        ]);
        let other = SyncService::start();
        let (_, token) = other.add_machine("mac");
        let run = abandon_at(&machines.mac, &other, &token, "repo");
        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        machines.mac.ok(&["sync", "now"]);
        (machines, other, run)
    }

    #[test]
    fn then_the_mac_still_holds_the_line() {
        let (machines, _, _) = act();

        assert!(log_texts(&machines.mac, false).contains(&LINE.to_owned()));
    }

    #[test]
    fn then_its_snapshot_of_repo_on_the_other_service_holds_the_line() {
        let (machines, other, _) = act();
        let conn = rusqlite::Connection::open(other.database()).unwrap();

        let snapshot: String = conn
            .query_row(
                "SELECT envelope FROM operations WHERE kind = 'workspace.snapshot' AND workspace = ?1",
                [repo_gid(&machines.mac)],
                |row| row.get(0),
            )
            .unwrap();

        assert!(snapshot.contains(LINE), "{snapshot}");
    }

    #[test]
    fn then_it_takes_no_backup() {
        let (machines, _, _) = act();

        assert_eq!(
            abandon_backups(&machines.mac),
            Vec::<std::path::PathBuf>::new()
        );
    }
}
