//! A fresh connect to another sync service with a linked workspace
//! (sync-service FR-041, AC-036, T6.12), through in-process services s1
//! and s2: the mac, whose workspace `repo` is, with the session s1 and the
//! entry e1; the pc, a checkout of the same repository that links it, with
//! the session p1; and the box, which holds the mac's work in its copy, or,
//! where a test says so, links `repo` too, with the session b1.
//!
//! On s2 only the owning machine shares a linked workspace as a snapshot.
//! A machine that links it waits for that snapshot, refusing writes to it
//! with `WORKSPACE_NOT_LINKED`, then takes it, keeping its checkout, and
//! records its link there. When s1 no longer listed the owning machine,
//! the first linking machine in s1's order shares it instead. The first
//! snapshot s2 numbers decides the owning machine there; a later one
//! applies as nothing, logged, on every machine, and the machine whose
//! share lost takes the first one, after backing its database up.
// Only a build that shares workspaces between machines runs these.
#![cfg(feature = "sharing")]

mod support;

use orcnotes_core::clock;
use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;
use support::terminal::{Stdout, run_at_terminal};

const ORIGIN: &str = "git@github.com:Acme/App.git";
const LINE: &str = "Written on s2.";
const BETWEEN: &str = "Written between the two snapshots.";

fn set_origin(env: &Env) {
    std::fs::write(
        env.repo.join(".git/config"),
        format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {ORIGIN}\n"),
    )
    .unwrap();
}

/// Connects `env` to `service` with `token`, sharing.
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

/// The texts of the log lines `env` holds of `repo`.
fn log_texts(env: &Env) -> Vec<String> {
    data(env, &["log"])["log_lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["text"].as_str().unwrap().to_owned())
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

/// The envelopes of the operations of the kind `kind` of the workspace
/// `gid` that the machine `uid` sent `service`.
fn sent(service: &SyncService, uid: &str, kind: &str, gid: &str) -> Vec<Value> {
    let conn = rusqlite::Connection::open(service.database()).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT o.envelope FROM operations o JOIN machines m ON m.id = o.machine_id
              WHERE m.uid = ?1 AND o.kind = ?2 AND o.workspace = ?3 ORDER BY o.seq",
        )
        .unwrap();
    stmt.query_map(rusqlite::params![uid, kind, gid], |row| {
        row.get::<_, String>(0)
    })
    .unwrap()
    .map(|envelope| serde_json::from_str(&envelope.unwrap()).unwrap())
    .collect()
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

/// Marks `env` unable to reach its service, so commands skip catching up
/// and its writes wait unsent, for 30 seconds.
fn go_offline(env: &Env) {
    env.sql(&format!(
        "INSERT INTO sync_state (key, value) VALUES ('{}', '{}')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        orcnotes_core::sync::outbox::SEND_FAILED_KEY,
        clock::now()
    ));
}

/// Lets `env` reach its service again.
fn go_online(env: &Env) {
    env.sql(&format!(
        "DELETE FROM sync_state WHERE key = '{}'",
        orcnotes_core::sync::outbox::SEND_FAILED_KEY
    ));
}

/// The backups of `env`'s database a replacing snapshot took.
fn replace_backups(env: &Env) -> Vec<std::path::PathBuf> {
    let mut backups: Vec<std::path::PathBuf> = std::fs::read_dir(&env.data)
        .unwrap()
        .map(|found| found.unwrap().path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("orcnotes.db.backup-replace-"))
        })
        .collect();
    backups.sort();
    backups
}

/// The state `env` logged the operation `op` with.
fn applied_state(env: &Env, op: &str) -> Option<String> {
    use rusqlite::OptionalExtension;
    rusqlite::Connection::open(env.data.join("orcnotes.db"))
        .unwrap()
        .query_row(
            "SELECT state FROM sync_applied WHERE op = ?1",
            [op],
            |row| row.get(0),
        )
        .optional()
        .unwrap()
}

/// The workspaces named `repo` that `env` lists across every machine.
fn repos_listed(env: &Env) -> usize {
    let all = ["--json", "workspace", "list", "--all-machines"];
    let listed = env.run_with(&env.outside(), &all, &[]).json();
    listed["data"]["workspaces"]
        .as_array()
        .unwrap_or_else(|| panic!("{listed}"))
        .iter()
        .filter(|row| row["name"] == "repo")
        .count()
}

/// The machines on s1, caught up: the mac with `repo`, s1 and e1; the pc,
/// linked to it, with p1; and the box, linked to it with b1 when `box_links`.
struct OnS1 {
    s1: SyncService,
    mac: Env,
    pc: Env,
    bx: Env,
    mac_uid: String,
}

impl OnS1 {
    fn sync_all(&self) {
        for env in [&self.mac, &self.pc, &self.bx, &self.mac, &self.pc, &self.bx] {
            env.ok(&["sync", "now"]);
        }
    }
}

fn on_s1(box_links: bool) -> OnS1 {
    let s1 = SyncService::start();
    let (mac_uid, token) = s1.add_machine("mac");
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
    connect(&mac, &s1, &token);
    mac.ok(&["sync", "now"]);
    let link = |env: &Env, name: &str, session: &str| {
        let (_, token) = s1.add_machine(name);
        set_origin(env);
        connect(env, &s1, &token);
        env.ok(&["sync", "now"]);
        env.ok(&[
            "workspace",
            "link",
            "repo",
            "--reason",
            "Work on the parser from here too.",
        ]);
        env.ok(&["session", "start", session, "--harness", "codex"]);
        env.ack_pending(session);
        env.ok(&["sync", "now"]);
    };
    // A linking machine's sessions start as an agent's do, with no first
    // checkpoint opened outside an operation, which no other machine would
    // receive and a replacement would count as lacked.
    let mut pc = Env::new();
    pc.settle_first_checkpoints = false;
    link(&pc, "pc", "p1");
    let mut bx = Env::new();
    bx.settle_first_checkpoints = false;
    if box_links {
        link(&bx, "box", "b1");
    } else {
        let (_, token) = s1.add_machine("box");
        connect(&bx, &s1, &token);
    }
    let machines = OnS1 {
        s1,
        mac,
        pc,
        bx,
        mac_uid,
    };
    machines.sync_all();
    machines
}

/// Moves `env` from s1 to `s2` as `name`: it leaves s1 and connects to s2
/// afresh. Its ID there.
fn move_to(env: &Env, s2: &SyncService, name: &str) -> String {
    env.ok(&["sync", "disconnect", "--reason", "Moving to s2."]);
    let (uid, token) = s2.add_machine(name);
    connect(env, s2, &token);
    uid
}

/// The mac's turn to move, while the owning machine is listed on s1: the
/// pc moves to s2 first and waits for the mac's snapshot of `repo`.
mod given_the_pc_moves_to_s2_before_the_mac {
    use super::*;

    fn setup() -> (OnS1, SyncService, String) {
        let machines = on_s1(false);
        let s2 = SyncService::start();
        let pc = move_to(&machines.pc, &s2, "pc");
        machines.pc.ok(&["sync", "now"]);
        (machines, s2, pc)
    }

    #[test]
    fn then_it_sends_no_snapshot_of_repo() {
        let (machines, s2, pc) = setup();

        assert_eq!(
            sent(&s2, &pc, "workspace.snapshot", &repo_gid(&machines.mac)),
            Vec::<Value>::new()
        );
    }

    #[test]
    fn when_it_logs_a_line_in_p1_then_it_is_refused_as_workspace_not_linked() {
        let (machines, _s2, _) = setup();

        let refused = envelope(&machines.pc, &["--session", "p1", "log", "add", LINE]);

        assert_eq!(
            refused["error"]["code"], "WORKSPACE_NOT_LINKED",
            "{refused}"
        );
    }

    #[test]
    fn when_it_logs_a_line_in_p1_then_the_refusal_names_the_mac() {
        let (machines, _s2, _) = setup();

        let refused = envelope(&machines.pc, &["--session", "p1", "log", "add", LINE]);

        assert_eq!(refused["error"]["details"]["machine"], "mac", "{refused}");
    }

    #[test]
    fn when_it_logs_a_line_in_p1_then_the_refusal_advises_sync_now_once_the_mac_connects() {
        let (machines, _s2, _) = setup();

        let refused = envelope(&machines.pc, &["--session", "p1", "log", "add", LINE]);

        assert!(
            refused["error"]["message"]
                .as_str()
                .unwrap()
                .contains("`orcnotes sync now` once mac has connected"),
            "{refused}"
        );
    }

    /// #251's review round 1, L2: s2 removes the pc while it waits, and
    /// it leaves sync, so no snapshot of repo ever reaches it.
    #[test]
    fn when_it_leaves_sync_and_logs_a_line_in_p1_then_the_line_is_logged() {
        let (machines, s2, pc) = setup();
        s2.remove(&pc);
        machines.pc.ok(&["sync", "status"]);
        machines
            .pc
            .ok(&["sync", "disconnect", "--reason", "Removed from s2."]);

        data(&machines.pc, &["--session", "p1", "log", "add", LINE]);

        assert_eq!(log_texts(&machines.pc), vec![LINE.to_owned()]);
    }

    #[test]
    fn when_it_reads_repo_then_it_still_holds_it() {
        let (machines, _s2, _) = setup();

        assert_eq!(log_texts(&machines.pc), Vec::<String>::new());
    }

    /// #251's review round 1, L4: the pc's `sync now` replaces repo with
    /// the mac's snapshot and sends its own link of it after the catch-up.
    #[test]
    fn when_the_mac_shares_repo_and_the_pc_syncs_then_it_counts_its_link_as_sent() {
        let (machines, s2, _) = setup();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);

        let synced = envelope(&machines.pc, &["sync", "now"]);

        assert_eq!(synced["data"]["sent"], 1, "{synced}");
    }

    /// The mac moves to s2 too and shares `repo`, and the pc syncs.
    mod when_the_mac_moves_to_s2_and_the_pc_syncs {
        use super::*;

        fn act() -> (OnS1, SyncService, String) {
            let (machines, s2, pc) = setup();
            move_to(&machines.mac, &s2, "mac");
            machines.mac.ok(&["sync", "now"]);
            machines.pc.ok(&["sync", "now"]);
            (machines, s2, pc)
        }

        #[test]
        fn then_the_pc_writes_to_repo_from_its_checkout() {
            let (machines, _s2, _) = act();

            let logged = envelope(&machines.pc, &["--session", "p1", "log", "add", LINE]);

            assert_eq!(logged["ok"], true, "{logged}");
        }

        #[test]
        fn then_the_pc_records_its_link_of_repo_on_s2() {
            let (machines, s2, pc) = act();

            assert_eq!(
                sent(&s2, &pc, "workspace.link", &repo_gid(&machines.mac)).len(),
                1
            );
        }

        #[test]
        fn then_the_pc_backed_its_database_up_first() {
            let (machines, _s2, _) = act();

            assert_eq!(replace_backups(&machines.pc).len(), 1);
        }

        /// #251's review round 1, L5: `sync status` lists the replacements
        /// since the last switch of service.
        #[test]
        fn when_the_pc_moves_on_to_s3_then_sync_status_lists_no_replacement() {
            let (machines, _s2, _) = act();
            let s3 = SyncService::start();
            move_to(&machines.pc, &s3, "pc");
            machines.pc.ok(&["sync", "now"]);

            let status = data(&machines.pc, &["sync", "status"]);

            assert_eq!(status["replaced"], serde_json::json!([]), "{status}");
        }

        #[test]
        fn then_sync_status_logs_the_replacement_with_its_backup() {
            let (machines, _s2, _) = act();

            let status = data(&machines.pc, &["sync", "status"]);

            assert_eq!(
                status["replaced"][0]["backup"],
                replace_backups(&machines.pc)[0].display().to_string(),
                "{status}"
            );
        }

        #[test]
        fn then_sync_status_logs_that_nothing_held_here_was_missing() {
            let (machines, _s2, _) = act();

            let status = data(&machines.pc, &["sync", "status"]);

            assert_eq!(
                [
                    &status["replaced"][0]["rows"],
                    &status["replaced"][0]["operations"],
                    &status["replaced"][0]["settled_items"],
                ],
                [&Value::from(0), &Value::from(0), &Value::from(0)],
                "{status}"
            );
        }

        #[test]
        fn when_the_pc_logs_a_line_and_every_machine_syncs_then_the_mac_holds_it() {
            let (machines, _s2, _) = act();
            data(&machines.pc, &["--session", "p1", "log", "add", LINE]);
            machines.pc.ok(&["sync", "now"]);

            machines.mac.ok(&["sync", "now"]);

            assert!(log_texts(&machines.mac).contains(&LINE.to_owned()));
        }

        /// #251's review round 1, H2: the mac's share marks it as a
        /// workspace linked on another service, which an older build can't
        /// apply as the service's order decides.
        #[test]
        fn then_the_macs_snapshot_of_repo_is_marked_linked_at_body_version_2() {
            let (machines, s2, _) = act();

            let snapshots = sent(
                &s2,
                &uid_of(&machines.mac),
                "workspace.snapshot",
                &repo_gid(&machines.mac),
            );

            assert_eq!(
                snapshots
                    .iter()
                    .map(|envelope| (
                        envelope["body"]["v"].clone(),
                        envelope["body"]["linked"].clone()
                    ))
                    .collect::<Vec<_>>(),
                vec![(Value::from(2), Value::from(true))],
                "{snapshots:?}"
            );
        }

        /// #251's review round 1, H1: the mac's session came with its
        /// snapshot, and runs on the mac.
        #[test]
        fn when_the_pc_logs_a_line_in_the_macs_s1_then_it_is_refused_as_session_on_other_machine() {
            let (machines, _s2, _) = act();

            let refused = envelope(&machines.pc, &["--session", "s1", "log", "add", LINE]);

            assert_eq!(
                refused["error"]["code"], "SESSION_ON_OTHER_MACHINE",
                "{refused}"
            );
        }

        #[test]
        fn when_the_box_moves_to_s2_and_syncs_then_it_holds_repo_once() {
            let (machines, s2, _) = act();
            move_to(&machines.bx, &s2, "box");

            machines.bx.ok(&["sync", "now"]);

            assert_eq!(repos_listed(&machines.bx), 1);
        }
    }
}

/// #245's final review (e651): the pc moves to s2 while the mac stays on
/// s1, and tries to log a line in `repo` there; then it comes back to s1 as
/// a new identity.
mod given_the_pc_moves_to_s2_and_back_to_s1_as_a_new_identity {
    use super::*;

    fn act() -> (OnS1, Value) {
        let machines = on_s1(false);
        let pc_uid = uid_of(&machines.pc);
        let s2 = SyncService::start();
        move_to(&machines.pc, &s2, "pc");
        machines.pc.ok(&["sync", "now"]);
        let refused = envelope(&machines.pc, &["--session", "p1", "log", "add", LINE]);
        machines
            .pc
            .ok(&["sync", "disconnect", "--reason", "Back to s1."]);
        machines.s1.remove(&pc_uid);
        let (_, token) = machines.s1.add_machine("pc");
        connect(&machines.pc, &machines.s1, &token);
        machines.sync_all();
        (machines, refused)
    }

    #[test]
    fn then_its_line_on_s2_was_refused_as_workspace_not_linked() {
        let (_, refused) = act();

        assert_eq!(
            refused["error"]["code"], "WORKSPACE_NOT_LINKED",
            "{refused}"
        );
    }

    /// Back on s1, the pc and the mac each log a line, and every machine
    /// syncs.
    fn after_the_return() -> OnS1 {
        let (machines, _) = act();
        data(&machines.pc, &["--session", "p1", "log", "add", FROM_PC]);
        data(&machines.mac, &["--session", "s1", "log", "add", FROM_MAC]);
        machines.sync_all();
        machines
    }

    const FROM_PC: &str = "The pc, back on s1.";
    const FROM_MAC: &str = "The mac, on s1 throughout.";

    #[test]
    fn then_the_mac_and_the_pc_each_hold_both_lines() {
        let machines = after_the_return();

        assert_eq!(
            log_texts(&machines.mac),
            vec![FROM_PC.to_owned(), FROM_MAC.to_owned()]
        );
        assert_eq!(log_texts(&machines.pc), log_texts(&machines.mac));
    }

    #[test]
    fn then_the_pc_sent_s1_no_snapshot_of_repo_on_its_return() {
        let machines = after_the_return();

        assert_eq!(
            sent(
                &machines.s1,
                &uid_of(&machines.pc),
                "workspace.snapshot",
                &repo_gid(&machines.mac)
            ),
            Vec::<Value>::new()
        );
    }
}

/// s1's admin removes the mac, which the pc and the box read, and both,
/// linking `repo`, move to s2: the pc's link came first on s1.
mod given_s1_no_longer_lists_the_mac_when_the_pc_and_the_box_move_to_s2 {
    use super::*;

    /// The machines, s2, and the pc's and the box's IDs there; the box
    /// moves first.
    fn setup() -> (OnS1, SyncService, String, String) {
        let machines = on_s1(true);
        machines.s1.remove(&machines.mac_uid);
        machines.pc.ok(&["sync", "status"]);
        machines.bx.ok(&["sync", "status"]);
        let s2 = SyncService::start();
        let bx = move_to(&machines.bx, &s2, "box");
        machines.bx.ok(&["sync", "now"]);
        let pc = move_to(&machines.pc, &s2, "pc");
        (machines, s2, pc, bx)
    }

    #[test]
    fn when_the_box_logs_a_line_in_b1_then_the_refusal_names_the_pc() {
        let (machines, _s2, _, _) = setup();

        let refused = envelope(&machines.bx, &["--session", "b1", "log", "add", LINE]);

        assert_eq!(refused["error"]["details"]["machine"], "pc", "{refused}");
    }

    #[test]
    fn when_the_pc_logs_a_line_before_it_catches_up_then_it_is_refused_as_workspace_not_linked() {
        let (machines, _s2, _, _) = setup();
        go_offline(&machines.pc);

        let refused = envelope(&machines.pc, &["--session", "p1", "log", "add", LINE]);

        assert_eq!(
            refused["error"]["code"], "WORKSPACE_NOT_LINKED",
            "{refused}"
        );
    }

    /// The pc and the box sync, so the pc's snapshot reaches both.
    mod when_both_sync {
        use super::*;

        fn act() -> (OnS1, SyncService, String, String) {
            let (machines, s2, pc, bx) = setup();
            machines.pc.ok(&["sync", "now"]);
            machines.bx.ok(&["sync", "now"]);
            (machines, s2, pc, bx)
        }

        #[test]
        fn then_the_pc_shares_repo_by_its_global_id() {
            let (machines, s2, pc, _) = act();

            assert_eq!(
                sent(&s2, &pc, "workspace.snapshot", &repo_gid(&machines.mac)).len(),
                1
            );
        }

        #[test]
        fn then_the_pc_writes_to_repo_again() {
            let (machines, _, _, _) = act();

            let logged = envelope(&machines.pc, &["--session", "p1", "log", "add", LINE]);

            assert_eq!(logged["ok"], true, "{logged}");
        }

        #[test]
        fn then_the_box_writes_to_repo_again() {
            let (machines, _, _, _) = act();

            let logged = envelope(&machines.bx, &["--session", "b1", "log", "add", LINE]);

            assert_eq!(logged["ok"], true, "{logged}");
        }

        #[test]
        fn then_the_box_records_its_link_of_repo_on_s2() {
            let (machines, s2, _, bx) = act();

            assert_eq!(
                sent(&s2, &bx, "workspace.link", &repo_gid(&machines.mac)).len(),
                1
            );
        }

        #[test]
        fn then_a_reference_qualified_with_the_mac_resolves_on_the_pc() {
            let (machines, _, _, _) = act();

            let shown = envelope(
                &machines.pc,
                &[
                    "--machine",
                    "mac",
                    "--workspace",
                    "repo",
                    "entry",
                    "show",
                    "e1",
                ],
            );

            assert_eq!(
                shown["data"]["entry"]["title"], "Ship the parser",
                "{shown}"
            );
        }

        #[test]
        fn then_a_reference_qualified_with_the_mac_resolves_on_the_box() {
            let (machines, _, _, _) = act();

            let shown = envelope(
                &machines.bx,
                &[
                    "--machine",
                    "mac",
                    "--workspace",
                    "repo",
                    "entry",
                    "show",
                    "e1",
                ],
            );

            assert_eq!(
                shown["data"]["entry"]["title"], "Ship the parser",
                "{shown}"
            );
        }
    }
}

/// s1's admin removes the mac while it's offline, which the pc reads but
/// the mac doesn't. Meanwhile the mac ran a checkpoint, moved e1, and
/// settled a checkpoint item the pc holds unsettled, all of which reached s1
/// but not the pc. The pc moves to s2 first, shares `repo`, and logs a
/// line; then the mac, still reading itself as listed, moves and shares it
/// too.
mod given_the_mac_and_the_pc_both_share_repo_on_s2 {
    use super::*;

    /// The machines and s2, every machine caught up there.
    fn act() -> (OnS1, SyncService) {
        let machines = on_s1(false);
        let s1 = ["--session", "s1"];
        let on_mac = |args: &[&str]| envelope(&machines.mac, &[&s1[..], args].concat());
        // The mac's checkpoint, opened, which the pc and the box receive
        // with its item unsettled.
        let opened = on_mac(&["checkpoint", "run"]);
        let item = opened["checkpoint"]["items"][0]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{opened}"))
            .to_owned();
        machines.sync_all();
        // What only the mac then holds: the item settled, e1 moved, and
        // another checkpoint opened.
        go_offline(&machines.pc);
        go_offline(&machines.bx);
        let settled = on_mac(&["checkpoint", "settle", &item, "--outcome", "none"]);
        assert_eq!(settled["ok"], true, "{settled}");
        let moved = on_mac(&["entry", "status", "e1", "doing"]);
        assert_eq!(moved["ok"], true, "{moved}");
        let again = on_mac(&["checkpoint", "run"]);
        assert_eq!(again["ok"], true, "{again}");
        machines.mac.ok(&["sync", "now"]);
        // The admin removes the mac, which doesn't hear of it.
        go_offline(&machines.mac);
        machines.s1.remove(&machines.mac_uid);
        go_online(&machines.pc);
        machines.pc.ok(&["sync", "status"]);
        go_offline(&machines.pc);
        let s2 = SyncService::start();
        move_to(&machines.pc, &s2, "pc");
        go_online(&machines.pc);
        machines.pc.ok(&["sync", "now"]);
        data(&machines.pc, &["--session", "p1", "log", "add", BETWEEN]);
        machines.pc.ok(&["sync", "now"]);
        go_online(&machines.mac);
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        machines.pc.ok(&["sync", "now"]);
        go_online(&machines.bx);
        move_to(&machines.bx, &s2, "box");
        machines.bx.ok(&["sync", "now"]);
        (machines, s2)
    }

    /// The operation ID of the mac's snapshot of `repo` on s2.
    fn macs_snapshot(machines: &OnS1, s2: &SyncService) -> String {
        let mac = uid_of(&machines.mac);
        sent(s2, &mac, "workspace.snapshot", &repo_gid(&machines.mac))[0]["op"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn then_the_mac_holds_the_line_written_between_the_two_snapshots() {
        let (machines, _) = act();

        assert!(log_texts(&machines.mac).contains(&BETWEEN.to_owned()));
    }

    #[test]
    fn then_the_mac_backed_its_database_up_first() {
        let (machines, _) = act();

        assert_eq!(replace_backups(&machines.mac).len(), 1);
    }

    #[test]
    fn then_the_mac_logs_the_rows_the_snapshot_lacks() {
        let (machines, _) = act();

        let status = data(&machines.mac, &["sync", "status"]);

        assert!(
            status["replaced"][0]["rows"].as_i64().unwrap() > 0,
            "{status}"
        );
    }

    #[test]
    fn then_the_mac_logs_the_operations_the_snapshot_lacks() {
        let (machines, _) = act();

        let status = data(&machines.mac, &["sync", "status"]);

        assert!(
            status["replaced"][0]["operations"].as_i64().unwrap() > 0,
            "{status}"
        );
    }

    #[test]
    fn then_the_mac_logs_the_items_it_settled_that_the_snapshot_holds_unsettled() {
        let (machines, _) = act();

        let status = data(&machines.mac, &["sync", "status"]);

        assert_eq!(status["replaced"][0]["settled_items"], 1, "{status}");
    }

    #[test]
    fn then_the_macs_session_settles_that_item_again_before_it_writes() {
        let (machines, _) = act();

        let refused = envelope(&machines.mac, &["--session", "s1", "log", "add", LINE]);

        assert_eq!(refused["error"]["code"], "CHECKPOINT_PENDING", "{refused}");
    }

    #[test]
    fn then_the_pc_logs_the_macs_snapshot_as_applying_as_nothing() {
        let (machines, s2) = act();

        assert_eq!(
            applied_state(&machines.pc, &macs_snapshot(&machines, &s2)).as_deref(),
            Some("noop")
        );
    }

    #[test]
    fn then_the_mac_logs_its_own_snapshot_as_applying_as_nothing() {
        let (machines, s2) = act();

        assert_eq!(
            applied_state(&machines.mac, &macs_snapshot(&machines, &s2)).as_deref(),
            Some("noop")
        );
    }

    /// #251's review round 1, H1: the pc's session came with its snapshot,
    /// and runs on the pc.
    #[test]
    fn when_the_mac_logs_a_line_in_the_pcs_p1_then_it_is_refused_as_session_on_other_machine() {
        let (machines, _s2) = act();

        let refused = envelope(&machines.mac, &["--session", "p1", "log", "add", LINE]);

        assert_eq!(
            refused["error"]["code"], "SESSION_ON_OTHER_MACHINE",
            "{refused}"
        );
    }

    #[test]
    fn then_the_box_holds_repo_once() {
        let (machines, _) = act();

        assert_eq!(repos_listed(&machines.bx), 1);
    }

    #[test]
    fn then_the_box_holds_the_line_written_between_the_two_snapshots() {
        let (machines, _) = act();

        let texts: Vec<String> = data(
            &machines.bx,
            &["--machine", "pc", "--workspace", "repo", "log"],
        )["log_lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|line| line["text"].as_str().unwrap().to_owned())
            .collect();

        assert!(texts.contains(&BETWEEN.to_owned()), "{texts:?}");
    }
}

/// #251's review round 1, M2: the pc's line reached s1 but its number never
/// reached the pc before it moved to s2, where the mac's snapshot replaces
/// `repo` on the pc and the mac logs another line.
mod given_the_pc_moves_before_s1_confirms_its_line {
    use super::*;

    const UNCONFIRMED: &str = "Sent, never confirmed here.";
    const ON_S2: &str = "The mac, on s2.";

    fn act() -> OnS1 {
        let machines = on_s1(false);
        data(
            &machines.pc,
            &["--session", "p1", "log", "add", UNCONFIRMED],
        );
        machines.mac.ok(&["sync", "now"]);
        let s2 = SyncService::start();
        // s1 hasn't sent the line back, so only a person moves it so (round
        // 2 of #251's review, M-A).
        machines
            .pc
            .ok(&["sync", "disconnect", "--reason", "Moving to s2."]);
        let (_, token) = s2.add_machine("pc");
        let mut args = connect_args(&s2, &token);
        args.push("--abandon-unsent".to_owned());
        let run = run_at_terminal(
            &machines.pc,
            &machines.pc.repo,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
            format!("{}\n", machines.s1.url()).as_bytes(),
            Stdout::Terminal,
        );
        assert_eq!(run.code, 0, "the person's connect failed: {run:?}");
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        machines.pc.ok(&["sync", "now"]);
        data(&machines.mac, &["--session", "s1", "log", "add", ON_S2]);
        for env in [&machines.mac, &machines.pc, &machines.mac, &machines.pc] {
            env.ok(&["sync", "now"]);
        }
        machines
    }

    #[test]
    fn then_the_pc_holds_the_lines_in_the_macs_order() {
        let machines = act();

        assert_eq!(log_texts(&machines.pc), log_texts(&machines.mac));
    }
}

/// #251's review round 1, H2: on s1, the mac shares its unlinked `repo`,
/// which the box holds in its copy; the mac pauses and logs a line, and
/// connects again as mac2 while s1 still lists the mac. Its snapshot
/// replaces the box's copy, as before T6.12: only a linked workspace's
/// snapshot on another service applies as nothing there.
mod given_the_mac_is_added_again_while_s1_still_lists_it {
    use super::*;

    const PAUSED: &str = "Logged while paused.";

    fn act() -> Env {
        let s1 = SyncService::start();
        let (_, token) = s1.add_machine("mac");
        let mac = Env::new();
        set_origin(&mac);
        mac.ok(&["init"]);
        mac.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        mac.ack_pending("s1");
        connect(&mac, &s1, &token);
        mac.ok(&["sync", "now"]);
        let bx = Env::new();
        let (_, token) = s1.add_machine("box");
        connect(&bx, &s1, &token);
        bx.ok(&["sync", "now"]);
        mac.ok(&["sync", "disconnect", "--reason", "A pause."]);
        data(&mac, &["--session", "s1", "log", "add", PAUSED]);
        let (_, token) = s1.add_machine("mac2");
        connect(&mac, &s1, &token);
        for env in [&mac, &bx, &mac, &bx] {
            env.ok(&["sync", "now"]);
        }
        bx
    }

    #[test]
    fn then_the_box_holds_the_line_the_mac_logged_while_paused() {
        let bx = act();

        let texts = |machine: &str| -> Vec<String> {
            envelope(&bx, &["--machine", machine, "--workspace", "repo", "log"])["data"]["log_lines"]
                .as_array()
                .map(|lines| {
                    lines
                        .iter()
                        .map(|line| line["text"].as_str().unwrap().to_owned())
                        .collect()
                })
                .unwrap_or_default()
        };

        assert!(
            texts("mac").contains(&PAUSED.to_owned()) || texts("mac2").contains(&PAUSED.to_owned()),
            "mac: {:?}, mac2: {:?}",
            texts("mac"),
            texts("mac2")
        );
    }
}

/// #251's review round 1, L3: on s1 the pc changes a threshold, which the
/// mac's s1 counts against, and the mac moves to s2 before its next write
/// there; on s2, the box, replaced by the mac's snapshot, changes another.
mod given_the_mac_holds_a_notice_from_s1_when_it_moves {
    use super::*;

    fn set_threshold(env: &Env, session: &str, every: &str) {
        data(
            env,
            &[
                "--session",
                session,
                "workspace",
                "set",
                "--checkpoint-every",
                every,
                "--user-said",
                "Checkpoint less often.",
            ],
        );
    }

    fn act() -> Value {
        let machines = on_s1(true);
        set_threshold(&machines.pc, "p1", "40");
        machines.sync_all();
        let s2 = SyncService::start();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.bx, &s2, "box");
        machines.bx.ok(&["sync", "now"]);
        set_threshold(&machines.bx, "b1", "50");
        machines.bx.ok(&["sync", "now"]);
        machines.mac.ok(&["sync", "now"]);
        envelope(&machines.mac, &["--session", "s1", "log", "add", LINE])
    }

    #[test]
    fn when_the_mac_next_writes_in_s1_then_the_notice_from_s1_comes_first() {
        let written = act();

        let notices: Vec<&str> = written["notices"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let at = |who: &str| notices.iter().position(|notice| notice.contains(who));

        assert!(
            at("pc's `workspace.set`").is_some()
                && at("pc's `workspace.set`") < at("box's `workspace.set`"),
            "{notices:?}"
        );
    }
}

/// #251's review round 1, L6: the pc moves to s2 and back to s1 under a
/// build that kept no record of the service it follows, and then, upgraded,
/// to s2 again as a new identity, after the mac shares repo there.
mod given_the_pc_returns_to_s2_with_no_record_of_its_service {
    use super::*;

    fn act() -> OnS1 {
        let machines = on_s1(false);
        let pc_on_s1 = uid_of(&machines.pc);
        let s2 = SyncService::start();
        let pc_on_s2 = move_to(&machines.pc, &s2, "pc");
        machines.pc.ok(&["sync", "now"]);
        machines
            .pc
            .ok(&["sync", "disconnect", "--reason", "Back to s1."]);
        machines.s1.remove(&pc_on_s1);
        let (_, token) = machines.s1.add_machine("pc");
        connect(&machines.pc, &machines.s1, &token);
        machines.sync_all();
        rusqlite::Connection::open(machines.pc.data.join("orcnotes.db"))
            .unwrap()
            .execute("DELETE FROM sync_state WHERE key = 'order_service'", [])
            .unwrap();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        s2.remove(&pc_on_s2);
        move_to(&machines.pc, &s2, "pc");
        machines.pc.ok(&["sync", "now"]);
        machines.pc.ok(&["sync", "now"]);
        machines
    }

    #[test]
    fn when_it_logs_a_line_in_p1_then_the_line_is_logged() {
        let machines = act();

        data(&machines.pc, &["--session", "p1", "log", "add", LINE]);

        assert!(log_texts(&machines.pc).contains(&LINE.to_owned()));
    }
}

/// Runs `args` in `session` with `--json`, answering a context check, and
/// requiring success: its data.
fn w(env: &Env, session: &str, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--session", session];
    all.extend_from_slice(args);
    let mut written = env.run(&all).json();
    if written["error"]["code"] == "CONTEXT_CHECK" {
        env.ok(&["session", "check", "--session", session, "--have-all"]);
        written = env.run(&all).json();
    }
    assert_eq!(written["ok"], true, "{all:?}: {written}");
    written["data"].clone()
}

/// On s1 the mac deletes e1 while the pc's line about it is on its way, so
/// the line conflicts in p1 as `sc<N>` on every machine. Its ID.
fn conflict_over_e1(machines: &OnS1) -> String {
    w(
        &machines.mac,
        "s1",
        &["entry", "status", "e1", "dropped", "--reason", "Elsewhere."],
    );
    w(
        &machines.mac,
        "s1",
        &["entry", "delete", "e1", "--reason", "Shipped."],
    );
    machines.mac.ok(&["sync", "now"]);
    w(
        &machines.pc,
        "p1",
        &["log", "add", "About e1.", "--entry", "e1"],
    );
    machines.sync_all();
    envelope(&machines.mac, &["sync", "show"])["data"]["conflicts"][0]["id"]
        .as_str()
        .expect("the pc's line conflicts")
        .to_owned()
}

/// #251's review round 1, M1: the mac holds `sc<N>` from s1, which the pc
/// settled there; on s2, where the mac's snapshot decides `repo`, the pc's
/// line about the mac's deleted e2 conflicts at s2's `seq` N too.
mod given_s2_numbers_a_conflict_as_the_mac_numbered_one_on_s1 {
    use super::*;

    fn act() -> (OnS1, String, Value) {
        let machines = on_s1(false);
        for i in 0..20 {
            w(&machines.mac, "s1", &["log", "add", &format!("Pad {i}.")]);
        }
        machines.sync_all();
        let id = conflict_over_e1(&machines);
        let n: i64 = id.trim_start_matches("sc").parse().unwrap();
        machines
            .pc
            .ok(&["sync", "settle", &id, "--drop", "--reason", "e1 is gone."]);
        machines.sync_all();
        let s2 = SyncService::start();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &s2, "pc");
        for env in [&machines.pc, &machines.mac, &machines.pc] {
            env.ok(&["sync", "now"]);
        }
        let added = w(
            &machines.mac,
            "s1",
            &[
                "entry",
                "add",
                "Second",
                "--workflow",
                "work",
                "--status",
                "todo",
            ],
        );
        let e2 = added["entry"]["id"].as_str().unwrap().to_owned();
        machines.mac.ok(&["sync", "now"]);
        machines.pc.ok(&["sync", "now"]);
        w(
            &machines.mac,
            "s1",
            &["entry", "status", &e2, "dropped", "--reason", "Elsewhere."],
        );
        w(
            &machines.mac,
            "s1",
            &["entry", "delete", &e2, "--reason", "Shipped."],
        );
        machines.mac.ok(&["sync", "now"]);
        let mut i = 0;
        while s2.last_seq() < n - 1 {
            w(
                &machines.mac,
                "s1",
                &["log", "add", &format!("Pad {i} on s2.")],
            );
            machines.mac.ok(&["sync", "now"]);
            i += 1;
        }
        envelope(
            &machines.pc,
            &["--session", "p1", "log", "add", "About e2.", "--entry", &e2],
        );
        let synced = envelope(&machines.mac, &["sync", "now"]);
        (machines, id, synced)
    }

    /// A conflict raised is reported among `ignored`, with its refusal.
    #[test]
    fn when_the_mac_syncs_then_no_arrival_fails_on_the_database() {
        let (_, _, synced) = act();

        assert!(
            !synced["data"]["ignored"]
                .as_array()
                .unwrap()
                .iter()
                .any(|ignored| ignored.as_str().unwrap().contains("database error")),
            "{synced}"
        );
    }

    #[test]
    fn when_the_mac_syncs_then_it_lists_s2s_conflict_under_the_number() {
        let (machines, id, _) = act();

        let shown = data(&machines.mac, &["sync", "show"]);

        assert_eq!(
            shown["conflicts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|conflict| conflict["id"].clone())
                .collect::<Vec<_>>(),
            vec![Value::from(id)],
            "{shown}"
        );
    }
}

/// #251's review round 1, M3, and the owner's "Settle first": the pc's line
/// conflicts in p1 on s1, and the mac, which can't settle it, moves to s2
/// first; the pc settles it on s1, which the mac never gets, and moves too.
mod given_the_mac_moves_holding_the_pcs_conflict {
    use super::*;

    fn act() -> (OnS1, String, SyncService) {
        let machines = on_s1(false);
        let id = conflict_over_e1(&machines);
        let s2 = SyncService::start();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        machines
            .pc
            .ok(&["sync", "settle", &id, "--drop", "--reason", "e1 is gone."]);
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.pc, &s2, "pc");
        for env in [&machines.pc, &machines.mac, &machines.pc] {
            env.ok(&["sync", "now"]);
        }
        (machines, id, s2)
    }

    fn listed(machines: &OnS1) -> Value {
        data(&machines.mac, &["sync", "show"])["conflicts"][0].clone()
    }

    #[test]
    fn then_the_mac_lists_it_with_no_id() {
        let (machines, _, _s2) = act();

        assert_eq!(
            listed(&machines)["id"],
            Value::Null,
            "{}",
            listed(&machines)
        );
    }

    #[test]
    fn then_the_mac_marks_it_from_the_earlier_service() {
        let (machines, _, _s2) = act();

        assert_eq!(
            listed(&machines)["earlier_service"],
            true,
            "{}",
            listed(&machines)
        );
    }

    #[test]
    fn when_the_mac_settles_its_old_id_then_it_is_refused_naming_the_earlier_service() {
        let (machines, id, _s2) = act();

        let refused = envelope(
            &machines.mac,
            &["sync", "settle", &id, "--drop", "--reason", "Gone."],
        );

        assert!(
            refused["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .contains("earlier sync service"),
            "{refused}"
        );
    }

    #[test]
    fn when_the_pc_logs_a_line_in_p1_then_the_mac_holds_it() {
        let (machines, _, _s2) = act();
        w(&machines.pc, "p1", &["log", "add", LINE]);

        machines.pc.ok(&["sync", "now"]);
        machines.mac.ok(&["sync", "now"]);

        assert!(log_texts(&machines.mac).contains(&LINE.to_owned()));
    }
}

/// The pc writes a line about e1 in p1 while it can't reach s1, and the
/// mac drops and deletes e1 meanwhile, which s1 numbers first; then the pc
/// can reach s1 again. The line is still unsent.
fn line_about_e1_while_offline(machines: &OnS1) {
    go_offline(&machines.pc);
    w(
        &machines.pc,
        "p1",
        &["log", "add", "About e1.", "--entry", "e1"],
    );
    w(
        &machines.mac,
        "s1",
        &["entry", "status", "e1", "dropped", "--reason", "Elsewhere."],
    );
    w(
        &machines.mac,
        "s1",
        &["entry", "delete", "e1", "--reason", "Shipped."],
    );
    machines.mac.ok(&["sync", "now"]);
    go_online(&machines.pc);
}

/// The arguments that connect a machine to `s2` with `token`, sharing.
fn connect_args(s2: &SyncService, token: &str) -> Vec<String> {
    [
        "sync",
        "connect",
        &s2.url(),
        "--token",
        token,
        "--share-workspaces",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// Pauses `env` and connects it to `s2` with `token`, with `--json`: its
/// envelope.
fn switch_to(env: &Env, s2: &SyncService, token: &str) -> Value {
    env.ok(&["sync", "disconnect", "--reason", "Moving to s2."]);
    let args = connect_args(s2, token);
    envelope(env, &args.iter().map(String::as_str).collect::<Vec<_>>())
}

/// #251's review round 2, M-A: the pc sends its line as it starts p2, with
/// no catch-up after, so it doesn't know yet that the line conflicts on s1
/// after the mac's delete; it pauses to move to s2.
mod given_the_pc_moves_before_s1_sends_its_line_back {
    use super::*;

    fn act() -> (OnS1, SyncService, String, String, Value) {
        let machines = on_s1(false);
        line_about_e1_while_offline(&machines);
        machines
            .pc
            .ok(&["session", "start", "p2", "--harness", "codex"]);
        let pc = uid_of(&machines.pc);
        let s2 = SyncService::start();
        let (_, token) = s2.add_machine("pc");
        let connected = switch_to(&machines.pc, &s2, &token);
        (machines, s2, pc, token, connected)
    }

    #[test]
    fn then_the_connect_is_refused_as_sync_conflict_pending() {
        let (_, _, _, _, connected) = act();

        assert_eq!(
            connected["error"]["code"], "SYNC_CONFLICT_PENDING",
            "{connected}"
        );
    }

    /// The line, and the start of p2.
    #[test]
    fn then_the_refusal_counts_the_writes_s1_hasnt_sent_back() {
        let (_, _, _, _, connected) = act();

        assert_eq!(
            connected["error"]["details"]["unreturned"], 2,
            "{connected}"
        );
    }

    #[test]
    fn then_the_refusal_names_s1() {
        let (machines, _, _, _, connected) = act();

        assert_eq!(
            connected["error"]["details"]["service"],
            machines.s1.url(),
            "{connected}"
        );
    }

    /// As the refusal advises: back on s1, the pc gets its line back,
    /// settles the conflict it raises, and sends the settle.
    #[test]
    fn when_it_settles_on_s1_first_then_the_same_token_connects_it() {
        let (machines, s2, pc, token, _) = act();
        connect(&machines.pc, &machines.s1, &machines.s1.new_token(&pc));
        machines.pc.ok(&["sync", "now"]);
        let id = data(&machines.pc, &["sync", "show"])["conflicts"][0]["id"]
            .as_str()
            .expect("the pc's line conflicts")
            .to_owned();
        machines
            .pc
            .ok(&["sync", "settle", &id, "--drop", "--reason", "e1 is gone."]);
        machines.pc.ok(&["sync", "now"]);

        let connected = switch_to(&machines.pc, &s2, &token);

        assert_eq!(connected["ok"], true, "{connected}");
    }
}

/// #251's review round 1, M3, and round 2, L6 and M-A: the pc catches up
/// the mac's delete before it sends its line, so the line conflicts in p1
/// ahead of its number: its conflict is provisional, with no ID until s1
/// sends the line back, and nothing settles it. s1 no longer lists the
/// mac, and the pc pauses to move to s2.
mod given_the_pc_moves_holding_a_provisional_conflict {
    use super::*;

    fn setup() -> (OnS1, SyncService, String) {
        let machines = on_s1(false);
        line_about_e1_while_offline(&machines);
        machines.pc.close_app();
        machines.pc.ok(&["log"]);
        machines.s1.remove(&machines.mac_uid);
        machines.pc.ok(&["sync", "status"]);
        machines
            .pc
            .ok(&["sync", "disconnect", "--reason", "Moving to s2."]);
        let s2 = SyncService::start();
        let (_, token) = s2.add_machine("pc");
        (machines, s2, token)
    }

    #[test]
    fn when_it_connects_to_s2_then_it_is_refused_as_sync_conflict_pending() {
        let (machines, s2, token) = setup();
        let args = connect_args(&s2, &token);

        let connected = envelope(
            &machines.pc,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
        );

        assert_eq!(
            connected["error"]["code"], "SYNC_CONFLICT_PENDING",
            "{connected}"
        );
    }

    /// The person's route when s1 can't send the line back: the provisional
    /// conflict becomes one from the earlier service, holding nothing.
    #[test]
    fn when_a_person_connects_it_to_s2_abandoning_unsent_then_it_logs_a_line_in_p1() {
        let (machines, s2, token) = setup();
        let mut args = connect_args(&s2, &token);
        args.push("--abandon-unsent".to_owned());
        let run = run_at_terminal(
            &machines.pc,
            &machines.pc.repo,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
            format!("repo\n{}\n", machines.s1.url()).as_bytes(),
            Stdout::Terminal,
        );
        assert_eq!(run.code, 0, "the person's connect failed: {run:?}");
        machines.pc.ok(&["sync", "now"]);

        let logged = envelope(&machines.pc, &["--session", "p1", "log", "add", LINE]);

        assert_eq!(logged["ok"], true, "{logged}");
    }
}

/// Round 2 of #251's review: a pausing `sync disconnect` catches up first,
/// so the pc's line, which it wrote last, comes back from s1 before it
/// pauses; no app is live.
mod given_the_pc_pauses_right_after_a_write {
    use super::*;

    fn act() -> Value {
        let machines = on_s1(false);
        machines.pc.close_app();
        w(&machines.pc, "p1", &["log", "add", LINE]);
        let s2 = SyncService::start();
        let (_, token) = s2.add_machine("pc");
        switch_to(&machines.pc, &s2, &token)
    }

    #[test]
    fn when_it_connects_to_s2_then_it_connects() {
        let connected = act();

        assert_eq!(connected["ok"], true, "{connected}");
    }
}

/// Round 2 of #251's review: as above, but s1 stops answering before the
/// pc pauses, so its line doesn't come back.
mod given_the_pc_pauses_right_after_a_write_while_s1_doesnt_answer {
    use super::*;

    fn act(json: bool) -> support::Run {
        let mut machines = on_s1(false);
        machines.pc.close_app();
        w(&machines.pc, "p1", &["log", "add", LINE]);
        machines.s1.stop();
        let mut args = vec!["sync", "disconnect", "--reason", "Moving to s2."];
        if json {
            args.insert(0, "--json");
        }
        machines.pc.run(&args)
    }

    #[test]
    fn then_it_pauses() {
        let disconnected = act(true).json();

        assert_eq!(
            disconnected["data"]["disconnected"]["paused"], true,
            "{disconnected}"
        );
    }

    #[test]
    fn then_it_counts_the_write_s1_hasnt_sent_back() {
        let disconnected = act(true).json();

        assert_eq!(
            disconnected["data"]["disconnected"]["unreturned"], 1,
            "{disconnected}"
        );
    }

    #[test]
    fn then_its_line_says_s1_hasnt_sent_its_write_back() {
        let run = act(false);

        assert!(run.stdout.contains("hasn't sent back"), "{run:?}");
    }
}

/// Round 3 of #251's review, L-1: the pc pauses before s1 sends back its
/// line and its start of p2, and a person connects it to s2 going ahead
/// without them.
mod given_a_person_abandons_the_writes_s1_hasnt_sent_back {
    use super::*;

    fn setup() -> (OnS1, SyncService, String) {
        let machines = on_s1(false);
        line_about_e1_while_offline(&machines);
        machines
            .pc
            .ok(&["session", "start", "p2", "--harness", "codex"]);
        machines
            .pc
            .ok(&["sync", "disconnect", "--reason", "Moving to s2."]);
        let s2 = SyncService::start();
        let (_, token) = s2.add_machine("pc");
        (machines, s2, token)
    }

    fn abandon_args(s2: &SyncService, token: &str) -> Vec<String> {
        let mut args = connect_args(s2, token);
        args.push("--abandon-unsent".to_owned());
        args
    }

    #[test]
    fn when_they_type_s1s_address_then_it_connects() {
        let (machines, s2, token) = setup();
        let args = abandon_args(&s2, &token);

        let run = run_at_terminal(
            &machines.pc,
            &machines.pc.repo,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
            format!("{}\n", machines.s1.url()).as_bytes(),
            Stdout::Terminal,
        );

        assert_eq!(run.code, 0, "{run:?}");
    }

    /// The text output carries no code: this is `DELETE_NOT_CONFIRMED`'s
    /// message, as the details' `typed` line is its own.
    #[test]
    fn when_they_type_another_address_then_it_is_refused_as_not_confirmed() {
        let (machines, s2, token) = setup();
        let args = abandon_args(&s2, &token);

        let run = run_at_terminal(
            &machines.pc,
            &machines.pc.repo,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
            b"http://elsewhere.example\n",
            Stdout::Terminal,
        );

        assert_eq!(
            run.stderr.lines().next().unwrap_or_default(),
            format!(
                "error: Nothing was changed: you typed 'http://elsewhere.example', not '{}'.",
                machines.s1.url()
            ),
            "{run:?}"
        );
    }

    #[test]
    fn when_an_agent_asks_with_json_then_the_refusal_counts_the_writes() {
        let (machines, s2, token) = setup();
        let args = abandon_args(&s2, &token);

        let refused = envelope(
            &machines.pc,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
        );

        assert_eq!(refused["error"]["details"]["unreturned"], 2, "{refused}");
    }

    #[test]
    fn when_an_agent_asks_with_json_then_the_refusal_names_what_s1_hasnt_sent_back() {
        let (machines, s2, token) = setup();
        let args = abandon_args(&s2, &token);

        let refused = envelope(
            &machines.pc,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
        );

        let message = refused["error"]["message"].as_str().unwrap();
        assert!(
            message.starts_with(&format!(
                "Only the user can go ahead without the 2 writes {} hasn't sent back yet",
                machines.s1.url()
            )),
            "{refused}"
        );
    }
}

/// The ID of `env`'s latest operation in its outbox.
fn last_op(env: &Env) -> String {
    rusqlite::Connection::open(env.data.join("orcnotes.db"))
        .unwrap()
        .query_row(
            "SELECT op FROM sync_outbox ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

/// Round 3 of #251's review, L-2 and L-4: the mac's line, which s1 numbers
/// before the pc's, is of a kind no build here reads, so the pc stops at it
/// as it catches up before pausing, and never gets its own line back.
mod given_the_pc_pauses_behind_a_line_it_cant_read {
    use super::*;

    fn act(json: bool) -> (OnS1, support::Run) {
        let machines = on_s1(false);
        w(&machines.mac, "s1", &["log", "add", "Unreadable here."]);
        let op = last_op(&machines.mac);
        machines.mac.ok(&["sync", "now"]);
        machines.s1.execute(&format!(
            "UPDATE operations SET kind = 'entry.teleport',
                    envelope = json_set(envelope, '$.kind', 'entry.teleport')
              WHERE op = '{op}';"
        ));
        w(&machines.pc, "p1", &["log", "add", LINE]);
        machines.pc.close_app();
        let mut args = vec!["sync", "disconnect", "--reason", "Moving to s2."];
        if json {
            args.insert(0, "--json");
        }
        let run = machines.pc.run(&args);
        (machines, run)
    }

    #[test]
    fn then_the_disconnect_gives_the_update_required_notice() {
        let (_, run) = act(true);

        let notices = run.json()["notices"].clone();

        assert!(
            notices
                .as_array()
                .unwrap()
                .iter()
                .any(|notice| notice.as_str().unwrap().starts_with("SYNC_UPDATE_REQUIRED")),
            "{notices}"
        );
    }

    #[test]
    fn then_the_disconnect_line_says_the_update_comes_first() {
        let (_, run) = act(false);

        assert!(run.stdout.contains("can't read"), "{run:?}");
    }

    #[test]
    fn when_it_connects_to_s2_then_the_refusal_says_the_update_comes_first() {
        let (machines, _) = act(true);
        let s2 = SyncService::start();
        let (_, token) = s2.add_machine("pc");
        let args = connect_args(&s2, &token);

        let refused = envelope(
            &machines.pc,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
        );

        assert_eq!(
            refused["error"]["details"]["update_required"], true,
            "{refused}"
        );
    }
}

/// Round 3 of #251's review, L-2: the pc's own line in p1 can't be taken
/// back when the mac's earlier line arrives, so `repo`'s sync stops here
/// and the pc's line never comes back; it pauses to move to s2.
mod given_the_pc_pauses_with_a_write_in_a_workspace_whose_sync_stopped {
    use super::*;

    fn act() -> Value {
        let machines = on_s1(false);
        w(&machines.mac, "s1", &["log", "add", "From the mac."]);
        machines.mac.ok(&["sync", "now"]);
        w(&machines.pc, "p1", &["log", "add", LINE]);
        machines
            .pc
            .sql("UPDATE sync_undo SET undo = 'not an undo log'");
        machines.pc.ok(&["sync", "now"]);
        let s2 = SyncService::start();
        let (_, token) = s2.add_machine("pc");
        switch_to(&machines.pc, &s2, &token)
    }

    #[test]
    fn then_the_refusal_names_the_stopped_workspace() {
        let refused = act();

        assert_eq!(
            refused["error"]["details"]["stopped"],
            serde_json::json!(["repo"]),
            "{refused}"
        );
    }

    #[test]
    fn then_the_refusal_advises_rebuilding_it() {
        let refused = act();

        assert!(
            refused["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .contains("orcnotes sync rebuild repo"),
            "{refused}"
        );
    }
}

/// The final round of #251's review, M1 and L1: on s1 the box links `repo`
/// and the pc's line conflicts in p1; the box, which can't settle it, moves
/// to s2 first, and then the mac, whose snapshot of `repo` replaces the
/// box's. The pc stays on s1.
mod given_the_box_moves_holding_the_pcs_conflict_before_the_mac {
    use super::*;

    fn act() -> (OnS1, SyncService) {
        let machines = on_s1(true);
        conflict_over_e1(&machines);
        let s2 = SyncService::start();
        move_to(&machines.bx, &s2, "box");
        machines.bx.ok(&["sync", "now"]);
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        machines.bx.ok(&["sync", "now"]);
        (machines, s2)
    }

    fn conflicts(env: &Env) -> Vec<Value> {
        data(env, &["sync", "show"])["conflicts"]
            .as_array()
            .unwrap()
            .clone()
    }

    #[test]
    fn then_the_box_still_lists_it() {
        let (machines, _s2) = act();

        assert_eq!(conflicts(&machines.bx).len(), 1);
    }

    #[test]
    fn then_the_box_lists_it_in_p1() {
        let (machines, _s2) = act();

        assert_eq!(conflicts(&machines.bx)[0]["session"], "p1");
    }

    /// Read from the database: `sync show` would name p1 from the held
    /// operation even with no session row (fix-only review of #251, L1).
    #[test]
    fn then_the_box_keeps_it_on_p1s_row() {
        use rusqlite::OptionalExtension;
        let (machines, _s2) = act();

        let rows = rusqlite::Connection::open(machines.bx.data.join("orcnotes.db"))
            .unwrap()
            .query_row(
                "SELECT s.gid = (SELECT gid FROM sessions WHERE name = 'p1')
                   FROM sync_conflicts c JOIN sessions s ON s.id = c.session_id",
                [],
                |row| row.get::<_, bool>(0),
            )
            .optional()
            .unwrap();

        assert_eq!(rows, Some(true));
    }

    #[test]
    fn then_the_box_names_the_pc_as_its_machine() {
        let (machines, _s2) = act();

        assert_eq!(conflicts(&machines.bx)[0]["machine"], "pc");
    }
}

/// The final round of #251's review, L3: the pc's line conflicts in p1 on
/// s1, a conflict only the pc can settle.
mod given_the_pc_holds_its_conflict_on_s1 {
    use super::*;

    fn setup() -> OnS1 {
        let machines = on_s1(false);
        conflict_over_e1(&machines);
        machines
    }

    #[test]
    fn when_s1_removes_it_then_it_connects_to_s2() {
        let machines = setup();
        machines.s1.remove(&uid_of(&machines.pc));
        machines.pc.ok(&["sync", "status"]);
        let s2 = SyncService::start();
        let (_, token) = s2.add_machine("pc");
        let args = connect_args(&s2, &token);

        let connected = envelope(
            &machines.pc,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
        );

        assert_eq!(connected["ok"], true, "{connected}");
    }

    /// A person at the terminal, past the agent's refusal.
    fn abandon_at_terminal(machines: &OnS1) -> support::terminal::TerminalRun {
        machines
            .pc
            .ok(&["sync", "disconnect", "--reason", "Moving to s2."]);
        let s2 = SyncService::start();
        let (_, token) = s2.add_machine("pc");
        let mut args = connect_args(&s2, &token);
        args.push("--abandon-unsent".to_owned());
        run_at_terminal(
            &machines.pc,
            &machines.pc.repo,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
            format!("{}\n", machines.s1.url()).as_bytes(),
            Stdout::Terminal,
        )
    }

    /// The text output carries no code: this is `SYNC_CONFLICT_PENDING`'s
    /// message for a paused machine.
    #[test]
    fn when_a_person_connects_it_to_s2_abandoning_unsent_then_it_is_refused_as_sync_conflict_pending()
     {
        let machines = setup();

        let run = abandon_at_terminal(&machines);

        assert!(
            run.stderr.starts_with(&format!(
                "error: this machine is paused on the sync service at {}, and it holds",
                machines.s1.url()
            )),
            "{run:?}"
        );
    }

    #[test]
    fn when_a_person_connects_it_to_s2_abandoning_unsent_then_the_token_is_unused() {
        let machines = setup();

        let run = abandon_at_terminal(&machines);

        assert!(
            run.stderr.lines().any(|line| line == "  token_used: false"),
            "{run:?}"
        );
    }
}

/// The final round of #251's review, L3: the box links nothing, so the pc's
/// conflict in p1 is in its read-only copy of the mac.
mod given_the_box_holds_the_pcs_conflict_in_its_copy_of_the_mac {
    use super::*;

    fn setup() -> OnS1 {
        let machines = on_s1(false);
        conflict_over_e1(&machines);
        machines
    }

    fn conflicts(env: &Env) -> Vec<Value> {
        data(env, &["sync", "show"])["conflicts"]
            .as_array()
            .unwrap()
            .clone()
    }

    #[test]
    fn then_the_box_lists_it_in_the_copy() {
        let machines = setup();

        assert_eq!(
            conflicts(&machines.bx)
                .iter()
                .map(|conflict| conflict["copy"].clone())
                .collect::<Vec<_>>(),
            vec![Value::from("mac")]
        );
    }

    #[test]
    fn when_the_box_moves_to_s2_then_the_conflict_goes_with_the_copy() {
        let machines = setup();
        let s2 = SyncService::start();
        move_to(&machines.bx, &s2, "box");

        machines.bx.ok(&["sync", "now"]);

        assert_eq!(conflicts(&machines.bx), Vec::<Value>::new());
    }
}

/// The conflicts `env` lists, its copies' included.
fn conflicts_listed(env: &Env) -> Vec<Value> {
    data(env, &["sync", "show"])["conflicts"]
        .as_array()
        .unwrap()
        .clone()
}

/// The texts of the log lines of `repo` that `env` holds in its copy of
/// `machine`.
fn copy_log_texts(env: &Env, machine: &str) -> Vec<String> {
    data(env, &["--machine", machine, "--workspace", "repo", "log"])["log_lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["text"].as_str().unwrap().to_owned())
        .collect()
}

/// The identities `env`'s service lists that its database takes as another
/// identity, through a successor recorded for them: none, as ADR 0028 has
/// it, since such an identity stays itself on every database.
fn listed_with_a_successor(env: &Env) -> Vec<String> {
    let listed: Vec<String> = orcnotes_core::sync::settings::Files::in_dir(&env.data)
        .connection()
        .unwrap()
        .unwrap()
        .machines
        .iter()
        .map(|machine| machine.id.clone())
        .collect();
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT substr(key, length('successor:') + 1) FROM sync_state
              WHERE key LIKE 'successor:%'",
        )
        .unwrap();
    stmt.query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(Result::unwrap)
        .filter(|former| listed.contains(former))
        .collect()
}

/// Moves the mac, then the pc, then the box from s1 to s2, each catching up
/// after it connects: the mac shares `repo`, the pc takes the mac's snapshot
/// and links it again, and the box holds it in its copy of the mac.
fn all_move_to_s2(machines: &OnS1) -> SyncService {
    let s2 = SyncService::start();
    move_to(&machines.mac, &s2, "mac");
    machines.mac.ok(&["sync", "now"]);
    move_to(&machines.pc, &s2, "pc");
    machines.pc.ok(&["sync", "now"]);
    move_to(&machines.bx, &s2, "box");
    for env in [&machines.mac, &machines.pc, &machines.bx] {
        env.ok(&["sync", "now"]);
    }
    s2
}

/// Issue #248, in a workspace this machine owns: on s1 the mac resumed the
/// pc's p1, which moved it onto the mac's identity there; then every machine
/// moved to s2, and the mac logs a line in p1.
mod given_the_mac_resumed_the_pcs_session_before_moving_to_s2 {
    use super::*;

    fn act() -> (OnS1, SyncService) {
        let machines = on_s1(false);
        let resumed = envelope(
            &machines.mac,
            &[
                "session",
                "resume",
                "p1",
                "--reason",
                "Carry the parser work on from the mac.",
                "--harness",
                "claude-code",
            ],
        );
        assert!(resumed["ok"] == true, "precondition: resume: {resumed}");
        machines.mac.ack_pending("p1");
        machines.sync_all();
        let s2 = all_move_to_s2(&machines);
        let logged = envelope(&machines.mac, &["--session", "p1", "log", "add", LINE]);
        assert!(logged["ok"] == true, "precondition: log: {logged}");
        for env in [&machines.mac, &machines.pc, &machines.bx] {
            env.ok(&["sync", "now"]);
        }
        (machines, s2)
    }

    #[test]
    fn then_the_pc_holds_the_line() {
        let (machines, _s2) = act();
        assert!(log_texts(&machines.pc).contains(&LINE.to_owned()));
    }

    #[test]
    fn then_the_pc_lists_no_conflict() {
        let (machines, _s2) = act();
        assert_eq!(conflicts_listed(&machines.pc), Vec::<Value>::new());
    }

    #[test]
    fn then_the_boxs_copy_of_the_mac_holds_the_line() {
        let (machines, _s2) = act();
        assert!(copy_log_texts(&machines.bx, "mac").contains(&LINE.to_owned()));
    }

    #[test]
    fn then_the_box_lists_no_conflict() {
        let (machines, _s2) = act();
        assert_eq!(conflicts_listed(&machines.bx), Vec::<Value>::new());
    }

    /// A guard: the writer's own database listed no conflict without the
    /// fix either.
    #[test]
    fn then_the_mac_lists_no_conflict() {
        let (machines, _s2) = act();
        assert_eq!(conflicts_listed(&machines.mac), Vec::<Value>::new());
    }

    #[test]
    fn then_the_macs_link_on_s2_names_its_identity_on_s1() {
        let (machines, s2) = act();

        let links = sent(
            &s2,
            &uid_of(&machines.mac),
            "workspace.link",
            &repo_gid(&machines.mac),
        );

        assert_eq!(
            links
                .iter()
                .map(|link| link["body"]["former"].clone())
                .collect::<Vec<_>>(),
            [serde_json::json!([machines.mac_uid])],
            "{links:?}"
        );
    }
}

/// Issue #248: the mac's only session began before it connected to s1, so
/// none runs under its identity there, and its switch to s2 stays as it
/// was. A guard: it passes without the fix too.
mod given_every_machine_moves_to_s2_with_no_session_run_under_the_macs_identity_on_s1 {
    use super::*;

    #[test]
    fn then_the_mac_sends_no_link_of_repo_on_s2() {
        let machines = on_s1(false);

        let s2 = all_move_to_s2(&machines);

        assert_eq!(
            sent(
                &s2,
                &uid_of(&machines.mac),
                "workspace.link",
                &repo_gid(&machines.mac)
            )
            .len(),
            0
        );
    }
}

/// Issue #248, in a linked workspace: on s1 the pc resumed the mac's s1,
/// which moved it onto the pc's identity there; then every machine moved to
/// s2, and the pc logs a line in s1.
mod given_the_pc_resumed_the_macs_session_before_moving_to_s2 {
    use super::*;

    /// The machines, s2, and the pc's ID on s1.
    fn act() -> (OnS1, SyncService, String) {
        let machines = on_s1(false);
        let pc_on_s1 = uid_of(&machines.pc);
        let resumed = envelope(
            &machines.pc,
            &[
                "session",
                "resume",
                "s1",
                "--reason",
                "Carry the parser work on from the pc.",
                "--harness",
                "codex",
            ],
        );
        assert!(resumed["ok"] == true, "precondition: resume: {resumed}");
        machines.pc.ack_pending("s1");
        machines.sync_all();
        let s2 = all_move_to_s2(&machines);
        let logged = envelope(&machines.pc, &["--session", "s1", "log", "add", LINE]);
        assert!(logged["ok"] == true, "precondition: log: {logged}");
        for env in [&machines.pc, &machines.mac, &machines.bx] {
            env.ok(&["sync", "now"]);
        }
        (machines, s2, pc_on_s1)
    }

    #[test]
    fn then_the_pcs_link_on_s2_names_its_identity_on_s1() {
        let (machines, s2, pc_on_s1) = act();

        let links = sent(
            &s2,
            &uid_of(&machines.pc),
            "workspace.link",
            &repo_gid(&machines.mac),
        );

        assert_eq!(
            links
                .iter()
                .map(|link| link["body"]["former"].clone())
                .collect::<Vec<_>>(),
            [serde_json::json!([pc_on_s1])],
            "{links:?}"
        );
    }

    #[test]
    fn then_the_mac_holds_the_line() {
        let (machines, _s2, _) = act();
        assert!(log_texts(&machines.mac).contains(&LINE.to_owned()));
    }

    #[test]
    fn then_the_mac_lists_no_conflict() {
        let (machines, _s2, _) = act();
        assert_eq!(conflicts_listed(&machines.mac), Vec::<Value>::new());
    }

    #[test]
    fn then_the_boxs_copy_of_the_mac_holds_the_line() {
        let (machines, _s2, _) = act();
        assert!(copy_log_texts(&machines.bx, "mac").contains(&LINE.to_owned()));
    }

    #[test]
    fn then_the_box_lists_no_conflict() {
        let (machines, _s2, _) = act();
        assert_eq!(conflicts_listed(&machines.bx), Vec::<Value>::new());
    }

    /// A guard: the writer's own database listed no conflict without the
    /// fix either.
    #[test]
    fn then_the_pc_lists_no_conflict() {
        let (machines, _s2, _) = act();
        assert_eq!(conflicts_listed(&machines.pc), Vec::<Value>::new());
    }
}

/// The reason and the operation of the row by which `env` holds that the
/// machine `machine` links `repo`.
fn link_row(env: &Env, machine: &str) -> (Option<String>, Option<String>) {
    rusqlite::Connection::open(env.data.join("orcnotes.db"))
        .unwrap()
        .query_row(
            "SELECT l.reason, l.op FROM workspace_links l JOIN workspaces w ON w.id = l.workspace_id
              WHERE w.name = 'repo' AND l.machine = ?1",
            [machine],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
}

/// Round 1 of #265's review, L1: on s1 the mac resumed the pc's p1, and
/// then s1's admin removed the mac while it was offline, which the pc read.
/// The pc moves to s2 first and shares `repo`; then the mac, still reading
/// itself as listed, moves and shares it too, so its snapshot loses to the
/// pc's, and it logs a line in p1.
mod given_the_mac_resumed_the_pcs_session_and_its_share_of_repo_on_s2_lost {
    use super::*;

    fn act() -> OnS1 {
        let machines = on_s1(false);
        let resumed = envelope(
            &machines.mac,
            &[
                "session",
                "resume",
                "p1",
                "--reason",
                "Carry the parser work on from the mac.",
                "--harness",
                "claude-code",
            ],
        );
        assert!(resumed["ok"] == true, "precondition: resume: {resumed}");
        machines.mac.ack_pending("p1");
        machines.sync_all();
        go_offline(&machines.mac);
        machines.s1.remove(&machines.mac_uid);
        machines.pc.ok(&["sync", "status"]);
        let s2 = SyncService::start();
        move_to(&machines.pc, &s2, "pc");
        machines.pc.ok(&["sync", "now"]);
        go_online(&machines.mac);
        move_to(&machines.mac, &s2, "mac");
        for env in [&machines.mac, &machines.pc, &machines.mac] {
            env.ok(&["sync", "now"]);
        }
        let logged = envelope(&machines.mac, &["--session", "p1", "log", "add", LINE]);
        assert!(logged["ok"] == true, "precondition: log: {logged}");
        for env in [&machines.mac, &machines.pc] {
            env.ok(&["sync", "now"]);
        }
        machines
    }

    /// A guard against round 1's L1: without the fix no link names the
    /// mac's identity on s1, and this passes too.
    #[test]
    fn then_the_pc_holds_the_macs_link_with_the_reason_the_mac_holds() {
        let machines = act();
        let mac = uid_of(&machines.mac);

        assert_eq!(
            link_row(&machines.pc, &mac).0,
            link_row(&machines.mac, &mac).0
        );
    }

    /// A guard against round 1's L1, as the test above is.
    #[test]
    fn then_the_pc_holds_the_macs_link_as_the_operation_the_mac_holds() {
        let machines = act();
        let mac = uid_of(&machines.mac);

        assert_eq!(
            link_row(&machines.pc, &mac).1,
            link_row(&machines.mac, &mac).1
        );
    }

    #[test]
    fn then_the_pc_holds_the_line() {
        let machines = act();

        assert!(log_texts(&machines.pc).contains(&LINE.to_owned()));
    }

    #[test]
    fn then_the_pc_lists_no_conflict() {
        let machines = act();

        assert_eq!(conflicts_listed(&machines.pc), Vec::<Value>::new());
    }
}

/// Round 1 of #265's review, L3: on s1 the mac resumed the pc's p1 and the
/// pc resumed the mac's s1; then every machine moved to s2, and each logs a
/// line in the session it resumed.
mod given_the_mac_and_the_pc_each_resumed_the_others_session_before_moving_to_s2 {
    use super::*;

    const MACS: &str = "Written by the mac in p1 on s2.";
    const PCS: &str = "Written by the pc in s1 on s2.";

    /// The machines and s2.
    fn act() -> (OnS1, SyncService) {
        let machines = on_s1(false);
        for (env, session, harness) in [
            (&machines.mac, "p1", "claude-code"),
            (&machines.pc, "s1", "codex"),
        ] {
            let resumed = envelope(
                env,
                &[
                    "session",
                    "resume",
                    session,
                    "--reason",
                    "Carry the parser work on from here.",
                    "--harness",
                    harness,
                ],
            );
            assert!(resumed["ok"] == true, "precondition: resume: {resumed}");
            env.ack_pending(session);
            machines.sync_all();
        }
        let s2 = all_move_to_s2(&machines);
        for (env, session, text) in [(&machines.mac, "p1", MACS), (&machines.pc, "s1", PCS)] {
            let logged = envelope(env, &["--session", session, "log", "add", text]);
            assert!(logged["ok"] == true, "precondition: log: {logged}");
        }
        for env in [&machines.mac, &machines.pc, &machines.bx, &machines.mac] {
            env.ok(&["sync", "now"]);
        }
        (machines, s2)
    }

    #[test]
    fn then_the_pc_holds_the_macs_line() {
        let (machines, _s2) = act();

        assert!(log_texts(&machines.pc).contains(&MACS.to_owned()));
    }

    #[test]
    fn then_the_mac_holds_the_pcs_line() {
        let (machines, _s2) = act();

        assert!(log_texts(&machines.mac).contains(&PCS.to_owned()));
    }

    #[test]
    fn then_the_boxs_copy_of_the_mac_holds_the_macs_line() {
        let (machines, _s2) = act();

        assert!(copy_log_texts(&machines.bx, "mac").contains(&MACS.to_owned()));
    }

    #[test]
    fn then_the_boxs_copy_of_the_mac_holds_the_pcs_line() {
        let (machines, _s2) = act();

        assert!(copy_log_texts(&machines.bx, "mac").contains(&PCS.to_owned()));
    }

    #[test]
    fn then_the_mac_lists_no_conflict() {
        let (machines, _s2) = act();

        assert_eq!(conflicts_listed(&machines.mac), Vec::<Value>::new());
    }

    #[test]
    fn then_the_pc_lists_no_conflict() {
        let (machines, _s2) = act();

        assert_eq!(conflicts_listed(&machines.pc), Vec::<Value>::new());
    }

    #[test]
    fn then_the_box_lists_no_conflict() {
        let (machines, _s2) = act();

        assert_eq!(conflicts_listed(&machines.bx), Vec::<Value>::new());
    }
}

/// Round 1 of #265's review, L3: the mac resumed the pc's p1 on s1, every
/// machine moved to s2, where the mac resumed the pc's p2, and then to s3,
/// where the mac logs a line in each.
mod given_the_mac_resumed_a_pc_session_on_s1_and_another_on_s2_before_moving_to_s3 {
    use super::*;

    const IN_P1: &str = "Written by the mac in p1 on s3.";
    const IN_P2: &str = "Written by the mac in p2 on s3.";

    fn resume(machines: &OnS1, session: &str) {
        let resumed = envelope(
            &machines.mac,
            &[
                "session",
                "resume",
                session,
                "--reason",
                "Carry the parser work on from the mac.",
                "--harness",
                "claude-code",
            ],
        );
        assert!(resumed["ok"] == true, "precondition: resume: {resumed}");
        machines.mac.ack_pending(session);
        machines.sync_all();
    }

    /// The machines and s3, kept running with s2.
    fn act() -> (OnS1, SyncService, SyncService) {
        let machines = on_s1(false);
        resume(&machines, "p1");
        let s2 = all_move_to_s2(&machines);
        machines
            .pc
            .ok(&["session", "start", "p2", "--harness", "codex"]);
        machines.pc.ack_pending("p2");
        machines.sync_all();
        resume(&machines, "p2");
        let s3 = SyncService::start();
        move_to(&machines.mac, &s3, "mac");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &s3, "pc");
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.bx, &s3, "box");
        machines.sync_all();
        for (session, text) in [("p1", IN_P1), ("p2", IN_P2)] {
            let logged = envelope(&machines.mac, &["--session", session, "log", "add", text]);
            assert!(logged["ok"] == true, "precondition: log: {logged}");
        }
        machines.sync_all();
        (machines, s2, s3)
    }

    #[test]
    fn then_the_pc_holds_the_line_in_p1() {
        let (machines, _s2, _s3) = act();

        assert!(log_texts(&machines.pc).contains(&IN_P1.to_owned()));
    }

    #[test]
    fn then_the_pc_holds_the_line_in_p2() {
        let (machines, _s2, _s3) = act();

        assert!(log_texts(&machines.pc).contains(&IN_P2.to_owned()));
    }

    #[test]
    fn then_the_boxs_copy_of_the_mac_holds_the_line_in_p2() {
        let (machines, _s2, _s3) = act();

        assert!(copy_log_texts(&machines.bx, "mac").contains(&IN_P2.to_owned()));
    }

    #[test]
    fn then_the_pc_lists_no_conflict() {
        let (machines, _s2, _s3) = act();

        assert_eq!(conflicts_listed(&machines.pc), Vec::<Value>::new());
    }

    #[test]
    fn then_the_box_lists_no_conflict() {
        let (machines, _s2, _s3) = act();

        assert_eq!(conflicts_listed(&machines.bx), Vec::<Value>::new());
    }
}

/// The extra round of #265's review, L1: on s1 the mac resumed the pc's p1;
/// then the mac moved to s2 alone, where it shared `repo` with no machine
/// linking it, and then the mac and the box moved to s3, where nothing
/// links `repo` either, and the mac logs a line in p1.
mod given_the_mac_resumed_the_pcs_session_and_moved_on_alone_with_the_box {
    use super::*;

    /// The machines, the mac's ID on s3, and s2 and s3, kept running.
    fn act() -> (OnS1, String, SyncService, SyncService) {
        let machines = on_s1(false);
        let resumed = envelope(
            &machines.mac,
            &[
                "session",
                "resume",
                "p1",
                "--reason",
                "Carry the parser work on from the mac.",
                "--harness",
                "claude-code",
            ],
        );
        assert!(resumed["ok"] == true, "precondition: resume: {resumed}");
        machines.mac.ack_pending("p1");
        machines.sync_all();
        let s2 = SyncService::start();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        machines.mac.ok(&["sync", "now"]);
        let s3 = SyncService::start();
        let mac = move_to(&machines.mac, &s3, "mac");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.bx, &s3, "box");
        for env in [&machines.bx, &machines.mac] {
            env.ok(&["sync", "now"]);
        }
        let logged = envelope(&machines.mac, &["--session", "p1", "log", "add", LINE]);
        assert!(logged["ok"] == true, "precondition: log: {logged}");
        for env in [&machines.mac, &machines.bx] {
            env.ok(&["sync", "now"]);
        }
        (machines, mac, s2, s3)
    }

    #[test]
    fn then_the_boxs_copy_of_the_mac_holds_the_line() {
        let (machines, _, _s2, _s3) = act();

        assert!(copy_log_texts(&machines.bx, "mac").contains(&LINE.to_owned()));
    }

    /// A guard: without the fix the box's copy refuses the line rather than
    /// listing a conflict over it.
    #[test]
    fn then_the_box_lists_no_conflict() {
        let (machines, _, _s2, _s3) = act();

        assert_eq!(conflicts_listed(&machines.bx), Vec::<Value>::new());
    }

    #[test]
    fn then_the_macs_link_on_s3_names_its_identity_on_s1() {
        let (machines, mac, _s2, s3) = act();

        let links = sent(&s3, &mac, "workspace.link", &repo_gid(&machines.mac));

        assert_eq!(
            links
                .iter()
                .map(|link| link["body"]["former"].clone())
                .collect::<Vec<_>>(),
            [serde_json::json!([machines.mac_uid])],
            "{links:?}"
        );
    }
}

/// The ID of the machine `env` names as `repo`'s owning machine, in the
/// row it lists of `repo`.
fn owning_machine_of_repo(env: &Env) -> Value {
    let all = ["--json", "workspace", "list", "--all-machines"];
    let listed = env.run_with(&env.outside(), &all, &[]).json();
    listed["data"]["workspaces"]
        .as_array()
        .unwrap_or_else(|| panic!("{listed}"))
        .iter()
        .find(|row| row["name"] == "repo")
        .map(|row| row["linked"]["owning_machine"]["id"].clone())
        .unwrap_or_else(|| panic!("{listed}"))
}

/// Issue #266: every machine moves from s1 to s2 and back to s1, the mac
/// first each time, connecting to s1 again as a new machine while s1 still
/// lists the identities each had there before, so each takes a new name
/// there.
mod given_every_machine_moves_to_s2_and_back_to_s1 {
    use super::*;

    const FROM_MAC: &str = "The mac, back on s1.";
    const FROM_PC: &str = "The pc, back on s1.";

    /// The machines and s2, kept running.
    fn act() -> (OnS1, SyncService) {
        let machines = on_s1(false);
        let s2 = all_move_to_s2(&machines);
        move_to(&machines.mac, &machines.s1, "mac2");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &machines.s1, "pc2");
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.bx, &machines.s1, "box2");
        machines.sync_all();
        (machines, s2)
    }

    #[test]
    fn when_the_pc_logs_a_line_in_p1_then_it_is_written() {
        let (machines, _s2) = act();

        let logged = envelope(&machines.pc, &["--session", "p1", "log", "add", FROM_PC]);

        assert_eq!(logged["ok"], true, "{logged}");
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn when_the_mac_logs_a_line_in_s1_then_it_is_written() {
        let (machines, _s2) = act();

        let logged = envelope(&machines.mac, &["--session", "s1", "log", "add", FROM_MAC]);

        assert_eq!(logged["ok"], true, "{logged}");
    }

    #[test]
    fn then_the_pc_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.pc),
            owning_machine_of_repo(&machines.mac)
        );
    }

    #[test]
    fn then_the_box_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.bx),
            owning_machine_of_repo(&machines.mac)
        );
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_box_holds_repo_once() {
        let (machines, _s2) = act();

        assert_eq!(repos_listed(&machines.bx), 1);
    }

    #[test]
    fn then_the_mac_takes_no_identity_s1_lists_as_another() {
        let (machines, _s2) = act();

        assert_eq!(listed_with_a_successor(&machines.mac), Vec::<String>::new());
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_box_takes_no_identity_s1_lists_as_another() {
        let (machines, _s2) = act();

        assert_eq!(listed_with_a_successor(&machines.bx), Vec::<String>::new());
    }

    /// Back on s1, the pc logs a line in p1 and the mac in s1, and every
    /// machine syncs.
    mod when_the_pc_and_the_mac_each_log_a_line {
        use super::*;

        fn act() -> (OnS1, SyncService) {
            let (machines, s2) = super::act();
            for (env, session, text) in [
                (&machines.pc, "p1", FROM_PC),
                (&machines.mac, "s1", FROM_MAC),
            ] {
                let logged = envelope(env, &["--session", session, "log", "add", text]);
                assert!(logged["ok"] == true, "precondition: log: {logged}");
            }
            machines.sync_all();
            (machines, s2)
        }

        #[test]
        fn then_the_mac_holds_the_pcs_line() {
            let (machines, _s2) = act();

            assert!(log_texts(&machines.mac).contains(&FROM_PC.to_owned()));
        }

        #[test]
        fn then_the_pc_holds_the_macs_line() {
            let (machines, _s2) = act();

            assert!(log_texts(&machines.pc).contains(&FROM_MAC.to_owned()));
        }

        #[test]
        fn then_the_boxs_copy_of_the_mac_holds_the_pcs_line() {
            let (machines, _s2) = act();

            assert!(copy_log_texts(&machines.bx, "mac2").contains(&FROM_PC.to_owned()));
        }

        #[test]
        fn then_the_mac_lists_no_conflict() {
            let (machines, _s2) = act();

            assert_eq!(conflicts_listed(&machines.mac), Vec::<Value>::new());
        }

        #[test]
        fn then_the_pc_lists_no_conflict() {
            let (machines, _s2) = act();

            assert_eq!(conflicts_listed(&machines.pc), Vec::<Value>::new());
        }

        #[test]
        fn then_the_box_lists_no_conflict() {
            let (machines, _s2) = act();

            assert_eq!(conflicts_listed(&machines.bx), Vec::<Value>::new());
        }
    }
}

/// Issue #266, a second time: every machine moves from s1 to s2, back to
/// s1, and to s2 again, which numbered the mac's share of the first switch
/// before the one of this switch.
mod given_every_machine_moves_to_s2_back_to_s1_and_to_s2_again {
    use super::*;

    const FROM_PC: &str = "The pc, back on s2.";

    /// The machines and s2, kept running.
    fn act() -> (OnS1, SyncService) {
        let machines = on_s1(false);
        let s2 = all_move_to_s2(&machines);
        move_to(&machines.mac, &machines.s1, "mac2");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &machines.s1, "pc2");
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.bx, &machines.s1, "box2");
        machines.sync_all();
        move_to(&machines.mac, &s2, "mac3");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &s2, "pc3");
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.bx, &s2, "box3");
        machines.sync_all();
        (machines, s2)
    }

    /// A guard: without the fix the pc takes the mac's share of this switch
    /// too, since it applied the share of the first switch already, which
    /// its log of applied operations keeps (round 1 of #268's review, L3).
    #[test]
    fn when_the_pc_logs_a_line_in_p1_then_it_is_written() {
        let (machines, _s2) = act();

        let logged = envelope(&machines.pc, &["--session", "p1", "log", "add", FROM_PC]);

        assert_eq!(logged["ok"], true, "{logged}");
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_pc_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.pc),
            owning_machine_of_repo(&machines.mac)
        );
    }

    /// A guard: it passes without the fix too, as the test above says
    /// (round 1 of #268's review, L3).
    #[test]
    fn then_the_pc_takes_the_share_of_this_switch() {
        let (machines, _s2) = act();

        let status = data(&machines.pc, &["sync", "status"]);

        let taken: Vec<&Value> = status["replaced"]
            .as_array()
            .unwrap_or_else(|| panic!("{status}"))
            .iter()
            .map(|replaced| &replaced["machine"])
            .collect();
        assert_eq!(taken, vec!["mac3"], "{status}");
    }

    #[test]
    fn then_the_box_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.bx),
            owning_machine_of_repo(&machines.mac)
        );
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_box_holds_repo_once() {
        let (machines, _s2) = act();

        assert_eq!(repos_listed(&machines.bx), 1);
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn when_the_pc_logs_a_line_in_p1_and_every_machine_syncs_then_the_mac_holds_it() {
        let (machines, _s2) = act();
        let logged = envelope(&machines.pc, &["--session", "p1", "log", "add", FROM_PC]);
        assert!(logged["ok"] == true, "precondition: log: {logged}");

        machines.sync_all();

        assert!(log_texts(&machines.mac).contains(&FROM_PC.to_owned()));
    }
}

/// Issue #266 with a workspace over what one operation holds: every share
/// of `repo` arrives in parts, and the last part joins them.
mod given_every_machine_moves_to_s2_and_back_to_s1_with_a_large_entry {
    use super::*;

    /// The machines, s2, and the folder holding the large entry's body.
    fn act() -> (OnS1, SyncService, tempfile::TempDir) {
        let machines = on_s1(false);
        let dir = tempfile::tempdir().unwrap();
        let body = dir.path().join("body.md");
        std::fs::write(&body, "Parse it. ".repeat(300 * 1024 / 10)).unwrap();
        machines.mac.write(&[
            "entry",
            "add",
            "Parse the large file",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--body-file",
            &body.to_string_lossy(),
        ]);
        machines.sync_all();
        let s2 = all_move_to_s2(&machines);
        move_to(&machines.mac, &machines.s1, "mac2");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &machines.s1, "pc2");
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.bx, &machines.s1, "box2");
        machines.sync_all();
        (machines, s2, dir)
    }

    #[test]
    fn then_the_box_names_the_owning_machine_the_mac_names() {
        let (machines, _s2, _dir) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.bx),
            owning_machine_of_repo(&machines.mac)
        );
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_box_holds_repo_once() {
        let (machines, _s2, _dir) = act();

        assert_eq!(repos_listed(&machines.bx), 1);
    }

    #[test]
    fn then_the_pc_names_the_owning_machine_the_mac_names() {
        let (machines, _s2, _dir) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.pc),
            owning_machine_of_repo(&machines.mac)
        );
    }

    #[test]
    fn when_the_pc_logs_a_line_in_p1_then_it_is_written() {
        let (machines, _s2, _dir) = act();

        let logged = envelope(
            &machines.pc,
            &["--session", "p1", "log", "add", "The pc, back on s1."],
        );

        assert_eq!(logged["ok"], true, "{logged}");
    }
}

/// Round 1 of #268's review, H1: on s2 the pc starts p2, so the mac's
/// database holds a machine row for the pc's s2 identity before every
/// machine returns to s1.
mod given_the_pc_starts_a_session_on_s2_before_every_machine_returns_to_s1 {
    use super::*;

    const IN_P2: &str = "The pc, in p2 back on s1.";

    /// The machines, s2, and the mac's connect back to s1, with `--json`.
    fn act() -> (OnS1, SyncService, Value) {
        let machines = on_s1(false);
        let s2 = all_move_to_s2(&machines);
        machines
            .pc
            .ok(&["session", "start", "p2", "--harness", "codex"]);
        machines.pc.ack_pending("p2");
        machines.sync_all();
        machines
            .mac
            .ok(&["sync", "disconnect", "--reason", "Moving back to s1."]);
        let (_, token) = machines.s1.add_machine("mac2");
        let args = connect_args(&machines.s1, &token);
        let connected = envelope(
            &machines.mac,
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        (machines, s2, connected)
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn when_the_mac_connects_back_to_s1_then_it_connects() {
        let (_machines, _s2, connected) = act();

        assert_eq!(connected["ok"], true, "{connected}");
    }

    #[test]
    fn when_the_pc_follows_and_logs_a_line_in_p2_then_it_is_written() {
        let (machines, _s2, connected) = act();
        assert!(
            connected["ok"] == true,
            "precondition: connect: {connected}"
        );
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &machines.s1, "pc2");
        machines.sync_all();

        let logged = envelope(&machines.pc, &["--session", "p2", "log", "add", IN_P2]);

        assert_eq!(logged["ok"], true, "{logged}");
    }
}

/// Round 1 of #268's review, H2: the pc pauses on s1; s1 removes the mac,
/// which connects again as a new machine there and links `repo` again,
/// unseen by the pc; then the mac and the pc move to s2.
mod given_the_pc_pauses_while_s1_adds_the_mac_again_before_both_move_to_s2 {
    use super::*;

    /// The machines and s2, kept running.
    fn act() -> (OnS1, SyncService) {
        let machines = on_s1(false);
        machines
            .pc
            .ok(&["sync", "disconnect", "--reason", "A pause."]);
        machines.s1.remove(&machines.mac_uid);
        machines.mac.ok(&["sync", "status"]);
        let (_, token) = machines.s1.add_machine("mac2");
        connect(&machines.mac, &machines.s1, &token);
        machines.mac.ok(&["sync", "now"]);
        let s2 = SyncService::start();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        let (_, token) = s2.add_machine("pc");
        connect(&machines.pc, &s2, &token);
        for env in [&machines.pc, &machines.mac, &machines.pc] {
            env.ok(&["sync", "now"]);
        }
        (machines, s2)
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn when_the_pc_logs_a_line_in_p1_then_it_is_written() {
        let (machines, _s2) = act();

        let logged = envelope(&machines.pc, &["--session", "p1", "log", "add", LINE]);

        assert_eq!(logged["ok"], true, "{logged}");
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_pc_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.pc),
            owning_machine_of_repo(&machines.mac)
        );
    }
}

/// Round 1 of #268's review, H3: the mac moves to s2 and back to s1 before
/// the pc moves to s2, so nothing links `repo` on s2 when the mac leaves it
/// and it shares `repo` on s1 unlinked; then the pc moves to s2 and back.
/// The box stays on s1.
mod given_the_mac_returns_to_s1_before_the_pc_moves_to_s2 {
    use super::*;

    /// The machines and s2, kept running.
    fn act() -> (OnS1, SyncService) {
        let machines = on_s1(false);
        let s2 = SyncService::start();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.mac, &machines.s1, "mac2");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &s2, "pc");
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.pc, &machines.s1, "pc2");
        machines.sync_all();
        (machines, s2)
    }

    #[test]
    fn when_the_pc_logs_a_line_in_p1_then_it_is_written() {
        let (machines, _s2) = act();

        let logged = envelope(&machines.pc, &["--session", "p1", "log", "add", LINE]);

        assert_eq!(logged["ok"], true, "{logged}");
    }

    #[test]
    fn then_the_pc_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.pc),
            owning_machine_of_repo(&machines.mac)
        );
    }

    #[test]
    fn then_the_box_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.bx),
            owning_machine_of_repo(&machines.mac)
        );
    }

    #[test]
    fn then_the_macs_unlinked_share_back_on_s1_names_its_switch_at_body_version_2() {
        let (machines, _s2) = act();

        let shares = sent(
            &machines.s1,
            &uid_of(&machines.mac),
            "workspace.snapshot",
            &repo_gid(&machines.mac),
        );

        assert!(
            shares.iter().any(|share| share["body"]["v"] == 2
                && share["body"]["prior"]
                    .as_array()
                    .is_some_and(|prior| !prior.is_empty())
                && share["body"]["linked"].is_null()),
            "{shares:?}"
        );
    }
}

/// Round 1 of #268's review, L1 and L2: the box stays on s1, holding `repo`
/// in its copy of the mac. The mac moves to s2 and back, connecting to s1
/// as a new machine, and shares `repo` there again. Before the box's
/// catch-up meets that share, it rebuilds its copy of the mac's new
/// identity, stopped to be rebuilt, from s1's first operation.
mod given_the_box_rebuilds_its_copy_of_the_returned_mac_before_meeting_its_share {
    use super::*;

    /// The machines and s2, kept running, after the box's sync.
    fn act() -> (OnS1, SyncService) {
        let machines = on_s1(false);
        let s2 = SyncService::start();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.mac, &machines.s1, "mac2");
        machines.mac.ok(&["sync", "now"]);
        let returned = uid_of(&machines.mac);
        let dir = orcnotes::copies::copy_dir(&machines.bx.data, &returned);
        std::fs::create_dir_all(&dir).unwrap();
        drop(orcnotes_core::Store::open(&dir).unwrap());
        let conn =
            rusqlite::Connection::open(dir.join(orcnotes_core::store::DATABASE_FILE)).unwrap();
        let stopped = serde_json::json!({
            "machine": returned,
            "seq": 1,
            "why": "Rebuilt for the test.",
            "version": orcnotes::copies::REBUILD,
        });
        conn.execute(
            "INSERT INTO sync_state (key, value) VALUES ('copy_stopped', ?1)",
            [stopped.to_string()],
        )
        .unwrap();
        drop(conn);
        machines.bx.ok(&["sync", "now"]);
        (machines, s2)
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_box_holds_repo_once() {
        let (machines, _s2) = act();

        assert_eq!(repos_listed(&machines.bx), 1);
    }

    #[test]
    fn then_the_boxs_copy_of_the_returned_mac_holds_repo() {
        let (machines, _s2) = act();

        let read = envelope(
            &machines.bx,
            &["--machine", "mac2", "--workspace", "repo", "log"],
        );

        assert_eq!(read["ok"], true, "{read}");
    }
}

/// The extra round of #268's review, F3 and F6: the mac alone moves to s2,
/// logs a line in s1 there, and comes back to s1 as a new machine, while
/// the pc, which links `repo`, and the box, which holds it in its copy of
/// the mac, stay on s1. The machines and s2, kept running.
fn mac_alone_round_trip() -> (OnS1, SyncService) {
    let machines = on_s1(false);
    let s2 = SyncService::start();
    move_to(&machines.mac, &s2, "mac");
    machines.mac.ok(&["sync", "now"]);
    data(
        &machines.mac,
        &["--session", "s1", "log", "add", MAC_ON_S2, "--no-promise"],
    );
    machines.mac.ok(&["sync", "now"]);
    move_to(&machines.mac, &machines.s1, "mac2");
    machines.sync_all();
    (machines, s2)
}

/// The line the mac logs in s1 on its stay on s2 alone.
const MAC_ON_S2: &str = "The mac, alone on s2.";

/// The extra round of #268's review, F3: the mac alone moves to s2 and
/// back to s1.
mod given_the_mac_alone_moves_to_s2_and_back_to_s1 {
    use super::*;

    #[test]
    fn then_the_pc_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = mac_alone_round_trip();

        assert_eq!(
            owning_machine_of_repo(&machines.pc),
            owning_machine_of_repo(&machines.mac)
        );
    }

    #[test]
    fn then_the_pc_holds_the_line_the_mac_logged_on_s2() {
        let (machines, _s2) = mac_alone_round_trip();

        assert!(log_texts(&machines.pc).contains(&MAC_ON_S2.to_owned()));
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_box_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = mac_alone_round_trip();

        assert_eq!(
            owning_machine_of_repo(&machines.bx),
            owning_machine_of_repo(&machines.mac)
        );
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_box_holds_repo_once() {
        let (machines, _s2) = mac_alone_round_trip();

        assert_eq!(repos_listed(&machines.bx), 1);
    }
}

/// Round 13 of #268's review, H2: the pc's conflict over e1 is open on
/// s1 when the mac, which can't settle it, moves alone to s2 and back. The
/// mac took it along as one from the earlier service, so the share it sent
/// back carried none, and the pc and the box took that share as a
/// replacement.
mod given_the_mac_alone_moves_to_s2_and_back_holding_the_pcs_conflict {
    use super::*;

    fn act(box_links: bool) -> (OnS1, String, SyncService) {
        let machines = on_s1(box_links);
        let id = conflict_over_e1(&machines);
        let s2 = SyncService::start();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        data(
            &machines.mac,
            &["--session", "s1", "log", "add", MAC_ON_S2, "--no-promise"],
        );
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.mac, &machines.s1, "mac2");
        machines.sync_all();
        (machines, id, s2)
    }

    fn drop_it(machines: &OnS1, id: &str) {
        machines
            .pc
            .ok(&["sync", "settle", id, "--drop", "--reason", "e1 is gone."]);
        machines.sync_all();
    }

    fn listed(env: &Env, id: &str) -> Option<Value> {
        data(env, &["sync", "show"])["conflicts"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|conflict| conflict["id"] == id)
            .cloned()
    }

    #[test]
    fn then_the_pc_lists_it_open() {
        let (machines, id, _s2) = act(true);

        assert_eq!(
            listed(&machines.pc, &id).map(|conflict| conflict["settled"].clone()),
            Some(Value::Null)
        );
    }

    #[test]
    fn then_the_mac_lists_it_open_by_its_id() {
        let (machines, id, _s2) = act(true);

        assert_eq!(
            listed(&machines.mac, &id).map(|conflict| conflict["settled"].clone()),
            Some(Value::Null)
        );
    }

    #[test]
    fn when_the_pc_drops_it_then_the_mac_lists_no_conflict() {
        let (machines, id, _s2) = act(true);

        drop_it(&machines, &id);

        assert_eq!(
            data(&machines.mac, &["sync", "show"])["conflicts"],
            serde_json::json!([])
        );
    }

    #[test]
    fn when_the_pc_drops_it_then_every_database_holds_repo_alike() {
        let (machines, id, _s2) = act(true);

        drop_it(&machines, &id);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }

    #[test]
    fn when_the_box_holds_a_copy_and_the_pc_drops_it_then_every_database_holds_repo_alike() {
        let (machines, id, _s2) = act(false);

        drop_it(&machines, &id);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }
}

/// Round 14 of #268's review, H-A: a machine that links `repo` moves alone
/// to s3 and back to s1, while another logs a line meanwhile. Back on s1 its
/// catch-up started again from the first operation, and met what its link
/// brought it rather than its log of what applied here: the pc's `session
/// start p1`, which raised `SESSION_EXISTS` there and held every later
/// write of p1.
mod given_a_linking_machine_moves_alone_to_s3_and_back_to_s1 {
    use super::*;

    const AWAY: &str = "A line, while a machine is away.";

    /// Moves `away` of `machines` alone to s3 and back to s1 as `name`, while
    /// `stays` logs [`AWAY`] in `session`.
    fn act(away: fn(&OnS1) -> &Env, stays: fn(&OnS1) -> &Env, session: &str) -> OnS1 {
        let machines = on_s1(true);
        let s3 = SyncService::start();
        move_to(away(&machines), &s3, "away");
        away(&machines).ok(&["sync", "now"]);
        data(
            stays(&machines),
            &["--session", session, "log", "add", AWAY, "--no-promise"],
        );
        stays(&machines).ok(&["sync", "now"]);
        move_to(away(&machines), &machines.s1, "back");
        machines.sync_all();
        machines.sync_all();
        machines
    }

    fn the_box(machines: &OnS1) -> &Env {
        &machines.bx
    }

    fn the_pc(machines: &OnS1) -> &Env {
        &machines.pc
    }

    fn the_mac(machines: &OnS1) -> &Env {
        &machines.mac
    }

    #[test]
    fn when_the_box_goes_and_the_pc_logs_in_p1_then_the_box_holds_the_line() {
        let machines = act(the_box, the_pc, "p1");

        assert!(
            log_texts(&machines.bx).contains(&AWAY.to_owned()),
            "{:?}",
            log_texts(&machines.bx)
        );
    }

    #[test]
    fn when_the_box_goes_and_the_pc_logs_in_p1_then_the_box_lists_no_conflict() {
        let machines = act(the_box, the_pc, "p1");

        assert_eq!(conflicts_listed_all(&machines.bx), Vec::<Value>::new());
    }

    #[test]
    fn when_the_box_goes_and_the_pc_logs_in_p1_then_every_database_holds_repo_alike() {
        let machines = act(the_box, the_pc, "p1");

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }

    #[test]
    fn when_the_box_goes_and_the_pc_logs_in_p1_then_a_later_line_of_p1_reaches_the_box() {
        let machines = act(the_box, the_pc, "p1");

        data(
            &machines.pc,
            &["--session", "p1", "log", "add", LINE, "--no-promise"],
        );
        machines.sync_all();

        assert!(
            log_texts(&machines.bx).contains(&LINE.to_owned()),
            "{:?}",
            log_texts(&machines.bx)
        );
    }

    #[test]
    fn when_the_pc_goes_and_the_mac_logs_in_s1_then_the_pc_holds_the_line() {
        let machines = act(the_pc, the_mac, "s1");

        assert!(
            log_texts(&machines.pc).contains(&AWAY.to_owned()),
            "{:?}",
            log_texts(&machines.pc)
        );
    }

    #[test]
    fn when_the_pc_goes_and_the_mac_logs_in_s1_then_the_pc_lists_no_conflict() {
        let machines = act(the_pc, the_mac, "s1");

        assert_eq!(conflicts_listed_all(&machines.pc), Vec::<Value>::new());
    }

    #[test]
    fn when_the_pc_goes_and_the_mac_logs_in_s1_then_every_database_holds_repo_alike() {
        let machines = act(the_pc, the_mac, "s1");

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }
}

/// Round 14 of #268's review, H-B: the mac moves alone to s3, the box,
/// which links `repo`, follows and logs a line there after the mac's last
/// fetch, and both return to s1, the mac first. The box took the mac's
/// share as a replacement, so its line was only in a backup.
mod given_the_mac_and_the_box_move_to_s3_and_back_the_mac_first {
    use super::*;

    const BOX_ON_S3: &str = "The box, on s3.";

    /// The machines, and the box's conflict's ID, if the pc lists one.
    fn act() -> (OnS1, Option<String>) {
        let machines = on_s1(true);
        let s3 = SyncService::start();
        move_to(&machines.mac, &s3, "mac3");
        machines.mac.ok(&["sync", "now"]);
        data(
            &machines.mac,
            &[
                "--session",
                "s1",
                "log",
                "add",
                "The mac, on s3.",
                "--no-promise",
            ],
        );
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.bx, &s3, "box3");
        machines.bx.ok(&["sync", "now"]);
        machines.mac.ok(&["sync", "now"]);
        data(
            &machines.bx,
            &["--session", "b1", "log", "add", BOX_ON_S3, "--no-promise"],
        );
        machines.bx.ok(&["sync", "now"]);
        data(
            &machines.pc,
            &[
                "--session",
                "p1",
                "log",
                "add",
                "The pc, on s1.",
                "--no-promise",
            ],
        );
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.mac, &machines.s1, "mac5");
        machines.mac.ok(&["sync", "now"]);
        machines.pc.ok(&["sync", "now"]);
        machines.mac.ok(&["sync", "now"]);
        machines.bx.ok(&["sync", "now"]);
        move_to(&machines.bx, &machines.s1, "box5");
        machines.sync_all();
        machines.sync_all();
        let id = conflicts_listed_all(&machines.pc)
            .iter()
            .find(|conflict| conflict["code"] == "WORKSPACE_SHARED_FIRST")
            .map(|conflict| conflict["id"].as_str().unwrap_or_default().to_owned());
        (machines, id)
    }

    fn settle(machines: &OnS1, id: &Option<String>, how: &str) {
        let id = id.as_deref().expect("the pc lists the box's conflict");
        machines.bx.ok(&[
            "sync",
            "settle",
            id,
            how,
            "--reason",
            "Keep the box's line.",
        ]);
        machines.sync_all();
    }

    #[test]
    fn then_the_pc_lists_the_boxs_share_as_shared_first() {
        let (_machines, id) = act();

        assert!(id.is_some());
    }

    #[test]
    fn when_the_box_redoes_its_share_then_the_mac_holds_its_line() {
        let (machines, id) = act();

        settle(&machines, &id, "--redo");

        assert!(
            log_texts(&machines.mac).contains(&BOX_ON_S3.to_owned()),
            "{:?}",
            log_texts(&machines.mac)
        );
    }

    #[test]
    fn when_the_box_redoes_its_share_then_every_database_holds_repo_alike() {
        let (machines, id) = act();

        settle(&machines, &id, "--redo");

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }

    #[test]
    fn when_the_box_drops_its_share_then_every_database_holds_repo_alike() {
        let (machines, id) = act();

        settle(&machines, &id, "--drop");

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }
}

/// Round 14 of #268's review, M-A: the pc's conflict is open on s1, the
/// mac moves alone to s3, the pc drops the conflict meanwhile, and the mac
/// returns. The mac held it settled, and the pc and the box, which took the
/// mac's share, held no row of it.
mod given_the_pc_drops_its_conflict_while_the_mac_is_alone_on_s3 {
    use super::*;

    fn act(box_links: bool) -> (OnS1, String) {
        let machines = on_s1(box_links);
        let id = conflict_over_e1(&machines);
        let s3 = SyncService::start();
        move_to(&machines.mac, &s3, "mac3");
        machines.mac.ok(&["sync", "now"]);
        data(
            &machines.mac,
            &[
                "--session",
                "s1",
                "log",
                "add",
                "The mac, alone on s3.",
                "--no-promise",
            ],
        );
        machines.mac.ok(&["sync", "now"]);
        machines
            .pc
            .ok(&["sync", "settle", &id, "--drop", "--reason", "e1 is gone."]);
        machines.pc.ok(&["sync", "now"]);
        machines.bx.ok(&["sync", "now"]);
        move_to(&machines.mac, &machines.s1, "mac5");
        machines.sync_all();
        machines.sync_all();
        (machines, id)
    }

    /// Whether `env` lists the conflict `id` settled.
    fn settled(env: &Env, id: &str) -> bool {
        conflicts_listed_all(env)
            .iter()
            .any(|conflict| conflict["id"] == id && !conflict["settled"].is_null())
    }

    #[test]
    fn then_the_mac_lists_it_settled() {
        let (machines, id) = act(true);

        assert!(settled(&machines.mac, &id));
    }

    #[test]
    fn then_the_pc_lists_it_settled() {
        let (machines, id) = act(true);

        assert!(settled(&machines.pc, &id));
    }

    #[test]
    fn then_the_box_lists_it_settled() {
        let (machines, id) = act(true);

        assert!(settled(&machines.bx, &id));
    }

    #[test]
    fn then_every_database_holds_repo_alike() {
        let (machines, _id) = act(true);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }

    #[test]
    fn when_the_box_holds_a_copy_then_every_database_holds_repo_alike() {
        let (machines, _id) = act(false);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }
}

/// The model's move generator, round 14 of #268's review: the pc drops its
/// conflict on s1, then moves alone to s3, where it waits for the mac's
/// snapshot, and connects to s1 again as the identity it had there. The pc's own row of the
/// settled conflict stayed one from the earlier service, numbered nowhere,
/// while the mac and the box held it numbered (seeds 1990014 and 1990018 of
/// its later-share model, with moves).
mod given_the_pc_drops_its_conflict_on_s1_then_moves_alone_to_s3_and_back {
    use super::*;

    fn act(box_links: bool) -> (OnS1, String) {
        let machines = on_s1(box_links);
        let id = conflict_over_e1(&machines);
        machines
            .pc
            .ok(&["sync", "settle", &id, "--drop", "--reason", "e1 is gone."]);
        machines.sync_all();
        let uid: String = rusqlite::Connection::open(machines.pc.data.join("orcnotes.db"))
            .unwrap()
            .query_row(
                "SELECT value FROM sync_state WHERE key = 'this_machine'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let s3 = SyncService::start();
        move_to(&machines.pc, &s3, "pc3");
        machines.pc.ok(&["sync", "now"]);
        machines
            .pc
            .ok(&["sync", "disconnect", "--reason", "Back to s1."]);
        connect(&machines.pc, &machines.s1, &machines.s1.new_token(&uid));
        machines.sync_all();
        machines.sync_all();
        (machines, id)
    }

    /// Whether `env` lists the conflict `id` settled.
    fn settled(env: &Env, id: &str) -> bool {
        conflicts_listed_all(env)
            .iter()
            .any(|conflict| conflict["id"] == id && !conflict["settled"].is_null())
    }

    #[test]
    fn then_the_pc_lists_it_settled() {
        let (machines, id) = act(true);

        assert!(settled(&machines.pc, &id));
    }

    /// A guard: the mac stayed on s1.
    #[test]
    fn then_the_mac_lists_it_settled() {
        let (machines, id) = act(true);

        assert!(settled(&machines.mac, &id));
    }

    #[test]
    fn then_every_database_holds_repo_alike() {
        let (machines, _id) = act(true);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }

    #[test]
    fn when_the_box_holds_a_copy_then_every_database_holds_repo_alike() {
        let (machines, _id) = act(false);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }
}

/// The model's move generator, round 14 of #268's review: the pc drops its
/// conflict on s1, and then the mac moves alone to s3, logs a line there,
/// and connects to s1 again as a new machine. The mac's row of the settled
/// conflict stayed one from the earlier service, while the pc and the box
/// held it numbered (seeds 1990006 and 1990016 of its later-share model,
/// with moves).
mod given_the_mac_moves_alone_to_s3_and_back_after_the_pc_drops_its_conflict {
    use super::*;

    fn act(box_links: bool) -> (OnS1, String) {
        let machines = on_s1(box_links);
        let id = conflict_over_e1(&machines);
        machines
            .pc
            .ok(&["sync", "settle", &id, "--drop", "--reason", "e1 is gone."]);
        machines.sync_all();
        let s3 = SyncService::start();
        move_to(&machines.mac, &s3, "mac3");
        machines.mac.ok(&["sync", "now"]);
        w(
            &machines.mac,
            "s1",
            &["log", "add", "The mac, alone on s3.", "--no-promise"],
        );
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.mac, &machines.s1, "mac5");
        machines.sync_all();
        machines.sync_all();
        (machines, id)
    }

    /// Whether `env` lists the conflict `id` settled.
    fn settled(env: &Env, id: &str) -> bool {
        conflicts_listed_all(env)
            .iter()
            .any(|conflict| conflict["id"] == id && !conflict["settled"].is_null())
    }

    #[test]
    fn then_the_mac_lists_it_settled() {
        let (machines, id) = act(true);

        assert!(settled(&machines.mac, &id));
    }

    /// A guard: the pc settled it and stayed on s1.
    #[test]
    fn then_the_pc_lists_it_settled() {
        let (machines, id) = act(true);

        assert!(settled(&machines.pc, &id));
    }

    #[test]
    fn then_every_database_holds_repo_alike() {
        let (machines, _id) = act(true);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }

    #[test]
    fn when_the_box_holds_a_copy_then_every_database_holds_repo_alike() {
        let (machines, _id) = act(false);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }
}

/// The extra round of #268's review, F1: after the mac's round trip alone,
/// every machine moves to s3, the mac first.
mod given_the_mac_alone_moves_to_s2_and_back_before_every_machine_moves_to_s3 {
    use super::*;

    /// The machines, s2 and s3, kept running.
    fn act() -> (OnS1, SyncService, SyncService) {
        let (machines, s2) = mac_alone_round_trip();
        let s3 = SyncService::start();
        move_to(&machines.mac, &s3, "mac");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &s3, "pc");
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.bx, &s3, "box");
        machines.sync_all();
        (machines, s2, s3)
    }

    #[test]
    fn when_the_pc_logs_a_line_in_p1_then_it_is_written() {
        let (machines, _s2, _s3) = act();

        let logged = envelope(&machines.pc, &["--session", "p1", "log", "add", LINE]);

        assert_eq!(logged["ok"], true, "{logged}");
    }

    #[test]
    fn then_the_pc_names_the_owning_machine_the_mac_names() {
        let (machines, _s2, _s3) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.pc),
            owning_machine_of_repo(&machines.mac)
        );
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_box_names_the_owning_machine_the_mac_names() {
        let (machines, _s2, _s3) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.bx),
            owning_machine_of_repo(&machines.mac)
        );
    }
}

/// The extra round of #268's review, F2: after the mac's round trip alone,
/// the pc logs a line in p1 on s1, every machine syncs, and every machine
/// moves back to s2, the mac first, where s2 numbered the mac's share of
/// its stay alone first.
mod given_the_mac_alone_moves_to_s2_and_back_before_every_machine_moves_to_s2 {
    use super::*;

    const FROM_PC: &str = "The pc, on s1 after the mac came back.";

    /// The machines and s2, kept running.
    fn act() -> (OnS1, SyncService) {
        let (machines, s2) = mac_alone_round_trip();
        data(
            &machines.pc,
            &["--session", "p1", "log", "add", FROM_PC, "--no-promise"],
        );
        machines.sync_all();
        move_to(&machines.mac, &s2, "mac2");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &s2, "pc");
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.bx, &s2, "box");
        machines.sync_all();
        (machines, s2)
    }

    #[test]
    fn then_the_pc_holds_its_line_from_s1() {
        let (machines, _s2) = act();

        assert!(log_texts(&machines.pc).contains(&FROM_PC.to_owned()));
    }

    #[test]
    fn then_the_pc_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.pc),
            owning_machine_of_repo(&machines.mac)
        );
    }

    /// A guard: it passes without the fix too. The pc's line from s1
    /// opened a checkpoint in p1, which a line declaring its promise goes
    /// through.
    #[test]
    fn when_the_pc_logs_a_line_in_p1_then_it_is_written() {
        let (machines, _s2) = act();

        let logged = envelope(
            &machines.pc,
            &["--session", "p1", "log", "add", LINE, "--no-promise"],
        );

        assert_eq!(logged["ok"], true, "{logged}");
    }
}

/// The extra round of #268's review, F4: the mac and the pc move to s2,
/// where the mac's share decides `repo`; the box stays on s1. s2 removes
/// the mac, which leaves sync and connects to s1 again as a new machine;
/// then the pc moves back to s1 too.
mod given_s2_removes_the_mac_which_leaves_sync_and_returns_to_s1 {
    use super::*;

    /// The machines and s2, kept running.
    fn act() -> (OnS1, SyncService) {
        let machines = on_s1(false);
        let s2 = SyncService::start();
        let mac_on_s2 = move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &s2, "pc");
        for env in [&machines.pc, &machines.mac, &machines.pc] {
            env.ok(&["sync", "now"]);
        }
        s2.remove(&mac_on_s2);
        machines.mac.ok(&["sync", "status"]);
        machines
            .mac
            .ok(&["sync", "disconnect", "--reason", "Removed from s2."]);
        let (_, token) = machines.s1.add_machine("mac2");
        connect(&machines.mac, &machines.s1, &token);
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &machines.s1, "pc2");
        machines.sync_all();
        (machines, s2)
    }

    #[test]
    fn then_the_box_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.bx),
            owning_machine_of_repo(&machines.mac)
        );
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_box_holds_repo_once() {
        let (machines, _s2) = act();

        assert_eq!(repos_listed(&machines.bx), 1);
    }

    /// A guard of cacfbaea's fix: it passes without that fix too, relying
    /// on what #268's earlier rounds fixed, up to 63c6f5ee; it fails on
    /// main.
    #[test]
    fn then_the_pc_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.pc),
            owning_machine_of_repo(&machines.mac)
        );
    }

    /// A guard of cacfbaea's fix: it passes without that fix too, relying
    /// on what #268's earlier rounds fixed, up to 63c6f5ee; it fails on
    /// main.
    #[test]
    fn when_the_pc_logs_a_line_in_p1_then_it_is_written() {
        let (machines, _s2) = act();

        let logged = envelope(&machines.pc, &["--session", "p1", "log", "add", LINE]);

        assert_eq!(logged["ok"], true, "{logged}");
    }
}

/// The extra round of #268's review, F4's mixed case: every machine moves
/// to s2, where the mac's share decides `repo`. s2 removes the mac, which
/// the pc reads; the mac leaves sync and connects to s1 again as a new
/// machine, sharing `repo` there first; then the pc, which shares it too,
/// as the first machine that linked it among those s2 still listed, and
/// the box move back to s1.
mod given_s2_removes_the_mac_and_both_it_and_the_pc_share_repo_on_s1 {
    use super::*;

    /// The machines and s2, kept running.
    fn act() -> (OnS1, SyncService) {
        let machines = on_s1(false);
        let s2 = SyncService::start();
        let mac_on_s2 = move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &s2, "pc");
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.bx, &s2, "box");
        for env in [&machines.mac, &machines.pc, &machines.bx] {
            env.ok(&["sync", "now"]);
        }
        s2.remove(&mac_on_s2);
        machines.pc.ok(&["sync", "now"]);
        machines.mac.ok(&["sync", "status"]);
        machines
            .mac
            .ok(&["sync", "disconnect", "--reason", "Removed from s2."]);
        let (_, token) = machines.s1.add_machine("mac2");
        connect(&machines.mac, &machines.s1, &token);
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &machines.s1, "pc2");
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.bx, &machines.s1, "box2");
        machines.sync_all();
        (machines, s2)
    }

    /// A guard of cacfbaea's fix: it passes without that fix too, relying
    /// on what #268's earlier rounds fixed, up to 63c6f5ee; it fails on
    /// main.
    #[test]
    fn then_the_pc_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.pc),
            owning_machine_of_repo(&machines.mac)
        );
    }

    #[test]
    fn then_the_box_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = act();

        assert_eq!(
            owning_machine_of_repo(&machines.bx),
            owning_machine_of_repo(&machines.mac)
        );
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_box_holds_repo_once() {
        let (machines, _s2) = act();

        assert_eq!(repos_listed(&machines.bx), 1);
    }

    /// A guard of cacfbaea's fix: it passes without that fix too, relying
    /// on what #268's earlier rounds fixed, up to 63c6f5ee; it fails on
    /// main.
    #[test]
    fn when_the_pc_logs_a_line_in_p1_then_it_is_written() {
        let (machines, _s2) = act();

        let logged = envelope(&machines.pc, &["--session", "p1", "log", "add", LINE]);

        assert_eq!(logged["ok"], true, "{logged}");
    }
}

/// The extra round of #268's review, F5: the mac alone moves to s2 and back
/// to s1, and the box's copy of the returned mac can't record the switch
/// its share is of, as when the database is busy just then.
mod given_the_box_cant_record_the_switch_of_the_returned_macs_share {
    use super::*;

    /// The box and its copy of the returned mac, with s1 and s2 kept
    /// running.
    fn act() -> (OnS1, SyncService, std::path::PathBuf) {
        let machines = on_s1(false);
        let s2 = SyncService::start();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        let returned = move_to(&machines.mac, &machines.s1, "mac2");
        machines.mac.ok(&["sync", "now"]);
        let dir = orcnotes::copies::copy_dir(&machines.bx.data, &returned);
        std::fs::create_dir_all(&dir).unwrap();
        drop(orcnotes_core::Store::open(&dir).unwrap());
        rusqlite::Connection::open(dir.join(orcnotes_core::store::DATABASE_FILE))
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER busy BEFORE INSERT ON sync_state
                  WHEN NEW.key LIKE '%switch:%'
                  BEGIN SELECT RAISE(ABORT, 'database is locked'); END;",
            )
            .unwrap();
        envelope(&machines.bx, &["sync", "now"]);
        (machines, s2, dir)
    }

    #[test]
    fn then_its_copy_holds_repo_only_with_the_switch() {
        let (machines, _s2, dir) = act();

        let conn =
            rusqlite::Connection::open(dir.join(orcnotes_core::store::DATABASE_FILE)).unwrap();
        let gid = repo_gid(&machines.mac);
        let holds: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM workspaces WHERE gid = ?1",
                [&gid],
                |row| row.get(0),
            )
            .unwrap();
        let switch: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_state WHERE key LIKE '%switch:' || ?1",
                [&gid],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(holds > 0, switch > 0, "holds {holds}, switch {switch}");
    }
}

/// The line the pc logs in p1 on s1 while the mac is away on s2.
const PC_WHILE_AWAY: &str = "The pc, on s1 while the mac is away.";

/// The reason the pc gives for moving e1 into p1 while the mac is away.
const TAKEN_OVER: &str = "The pc takes it over while the mac is away.";

/// The owner's decision of 2026-12-17, "Share every workspace when a
/// machine connects": the mac alone moves to s2, where it logs a line in
/// s1, while on s1 the pc moves e1 into p1 and logs a line there; then the
/// mac comes back to s1 as a new machine and every machine syncs. The
/// machines and s2, kept running.
fn pc_writes_while_the_mac_is_away() -> (OnS1, SyncService) {
    let machines = on_s1(false);
    let s2 = SyncService::start();
    move_to(&machines.mac, &s2, "mac");
    machines.mac.ok(&["sync", "now"]);
    data(
        &machines.mac,
        &["--session", "s1", "log", "add", MAC_ON_S2, "--no-promise"],
    );
    machines.mac.ok(&["sync", "now"]);
    w(
        &machines.pc,
        "p1",
        &[
            "entry",
            "move",
            "e1",
            "--to-session",
            "p1",
            "--reason",
            TAKEN_OVER,
        ],
    );
    data(
        &machines.pc,
        &[
            "--session",
            "p1",
            "log",
            "add",
            PC_WHILE_AWAY,
            "--no-promise",
        ],
    );
    machines.pc.ok(&["sync", "now"]);
    machines.bx.ok(&["sync", "now"]);
    move_to(&machines.mac, &machines.s1, "mac2");
    machines.sync_all();
    (machines, s2)
}

/// The session of e1 in the row `env` lists of it, in its copy of
/// `machine` when one is given.
fn e1_session(env: &Env, machine: Option<&str>) -> Value {
    let mut args = Vec::new();
    if let Some(machine) = machine {
        args.extend(["--machine", machine, "--workspace", "repo"]);
    }
    args.extend(["entry", "show", "e1"]);
    data(env, &args)["entry"]["session"].clone()
}

/// The owner's decision of 2026-12-17: a machine that stayed keeps the
/// writes it made while another machine was away, since the returning
/// machine catches up on them before it shares.
mod given_the_pc_writes_while_the_mac_alone_moves_to_s2_and_back {
    use super::*;

    #[test]
    fn then_the_mac_holds_the_pcs_line() {
        let (machines, _s2) = pc_writes_while_the_mac_is_away();

        assert!(log_texts(&machines.mac).contains(&PC_WHILE_AWAY.to_owned()));
    }

    #[test]
    fn then_the_mac_holds_e1_in_p1() {
        let (machines, _s2) = pc_writes_while_the_mac_is_away();

        assert_eq!(e1_session(&machines.mac, None), "p1");
    }

    #[test]
    fn then_the_pc_holds_its_line() {
        let (machines, _s2) = pc_writes_while_the_mac_is_away();

        assert!(log_texts(&machines.pc).contains(&PC_WHILE_AWAY.to_owned()));
    }

    #[test]
    fn then_the_pc_holds_e1_in_p1() {
        let (machines, _s2) = pc_writes_while_the_mac_is_away();

        assert_eq!(e1_session(&machines.pc, None), "p1");
    }

    /// A guard of 6c02abc3's fix: it passes without that fix too, relying
    /// on cacfbaea's; it fails on main.
    #[test]
    fn then_the_pc_holds_the_line_the_mac_logged_on_s2() {
        let (machines, _s2) = pc_writes_while_the_mac_is_away();

        assert!(log_texts(&machines.pc).contains(&MAC_ON_S2.to_owned()));
    }

    #[test]
    fn then_the_boxs_copy_of_the_mac_holds_the_pcs_line() {
        let (machines, _s2) = pc_writes_while_the_mac_is_away();

        assert!(copy_log_texts(&machines.bx, "mac2").contains(&PC_WHILE_AWAY.to_owned()));
    }

    #[test]
    fn then_the_boxs_copy_of_the_mac_holds_e1_in_p1() {
        let (machines, _s2) = pc_writes_while_the_mac_is_away();

        assert_eq!(e1_session(&machines.bx, Some("mac2")), "p1");
    }

    /// A guard of 6c02abc3's fix: it passes without that fix too, relying
    /// on cacfbaea's; it fails on main.
    #[test]
    fn then_the_boxs_copy_of_the_mac_holds_the_line_the_mac_logged_on_s2() {
        let (machines, _s2) = pc_writes_while_the_mac_is_away();

        assert!(copy_log_texts(&machines.bx, "mac2").contains(&MAC_ON_S2.to_owned()));
    }

    /// A guard of 6c02abc3's fix: it passes without that fix too, relying
    /// on cacfbaea's; it fails on main.
    #[test]
    fn then_the_pc_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = pc_writes_while_the_mac_is_away();

        assert_eq!(
            owning_machine_of_repo(&machines.pc),
            owning_machine_of_repo(&machines.mac)
        );
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_box_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = pc_writes_while_the_mac_is_away();

        assert_eq!(
            owning_machine_of_repo(&machines.bx),
            owning_machine_of_repo(&machines.mac)
        );
    }

    #[test]
    fn then_the_pcs_replacement_lacks_no_row_or_operation() {
        let (machines, _s2) = pc_writes_while_the_mac_is_away();

        let status = data(&machines.pc, &["sync", "status"]);

        assert_eq!(
            [
                &status["replaced"][0]["rows"],
                &status["replaced"][0]["operations"]
            ],
            [&Value::from(0), &Value::from(0)],
            "{status}"
        );
    }
}

/// The owner's decision of 2026-12-17, with a clash: the mac alone moves to
/// s2, where it drops e1 and deletes it, while on s1 the pc moves e1 into
/// p1; then the mac comes back to s1 as a new machine and every machine
/// syncs. The machines, s2, and the operation of the pc's move.
fn both_change_e1_while_the_mac_is_away() -> (OnS1, SyncService, String) {
    let machines = on_s1(false);
    let s2 = SyncService::start();
    move_to(&machines.mac, &s2, "mac");
    machines.mac.ok(&["sync", "now"]);
    w(
        &machines.mac,
        "s1",
        &["entry", "status", "e1", "dropped", "--reason", "Elsewhere."],
    );
    w(
        &machines.mac,
        "s1",
        &["entry", "delete", "e1", "--reason", "Shipped."],
    );
    machines.mac.ok(&["sync", "now"]);
    w(
        &machines.pc,
        "p1",
        &[
            "entry",
            "move",
            "e1",
            "--to-session",
            "p1",
            "--reason",
            TAKEN_OVER,
        ],
    );
    let moved = last_op(&machines.pc);
    machines.pc.ok(&["sync", "now"]);
    machines.bx.ok(&["sync", "now"]);
    move_to(&machines.mac, &machines.s1, "mac2");
    machines.sync_all();
    (machines, s2, moved)
}

/// The IDs of the sync conflicts `env` lists.
fn conflict_ids(env: &Env) -> Vec<Value> {
    conflicts_listed(env)
        .iter()
        .map(|conflict| conflict["id"].clone())
        .collect()
}

/// The ID of the sync conflict the operation `op` raises where s1 numbered
/// it: `sc<N>`, N its `seq` there.
fn conflict_at(s1: &SyncService, op: &str) -> Value {
    let seq: i64 = rusqlite::Connection::open(s1.database())
        .unwrap()
        .query_row("SELECT seq FROM operations WHERE op = ?1", [op], |row| {
            row.get(0)
        })
        .unwrap();
    Value::from(format!("sc{seq}"))
}

/// The owner's decision of 2026-12-17: a clash between what the returning
/// machine wrote away and what a machine that stayed wrote meanwhile is an
/// ordinary sync conflict, which agents settle.
mod given_the_mac_and_the_pc_change_e1_while_the_mac_alone_moves_to_s2_and_back {
    use super::*;

    #[test]
    fn then_the_mac_lists_the_pcs_move_as_its_one_conflict() {
        let (machines, _s2, moved) = both_change_e1_while_the_mac_is_away();

        assert_eq!(
            conflict_ids(&machines.mac),
            [conflict_at(&machines.s1, &moved)]
        );
    }

    #[test]
    fn then_the_pc_lists_its_move_as_its_one_conflict() {
        let (machines, _s2, moved) = both_change_e1_while_the_mac_is_away();

        assert_eq!(
            conflict_ids(&machines.pc),
            [conflict_at(&machines.s1, &moved)]
        );
    }

    #[test]
    fn then_the_box_lists_the_pcs_move_as_its_one_conflict() {
        let (machines, _s2, moved) = both_change_e1_while_the_mac_is_away();

        assert_eq!(
            conflict_ids(&machines.bx),
            [conflict_at(&machines.s1, &moved)]
        );
    }

    #[test]
    fn then_the_pcs_conflict_keeps_its_move_to_apply_again() {
        let (machines, _s2, moved) = both_change_e1_while_the_mac_is_away();

        let conn = rusqlite::Connection::open(machines.pc.data.join("orcnotes.db")).unwrap();
        let held: Vec<String> = conn
            .prepare("SELECT held_with FROM sync_conflicts")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();

        assert!(held.iter().any(|held| held.contains(&moved)), "{held:?}");
    }

    #[test]
    fn when_the_pc_drops_it_then_the_mac_lists_no_conflict() {
        let (machines, _s2, moved) = both_change_e1_while_the_mac_is_away();
        let id = conflict_at(&machines.s1, &moved);
        data(
            &machines.pc,
            &[
                "sync",
                "settle",
                id.as_str().unwrap(),
                "--drop",
                "--reason",
                "The mac deleted e1 while away.",
            ],
        );

        machines.sync_all();

        assert_eq!(conflict_ids(&machines.mac), Vec::<Value>::new());
    }
}

/// The line the pc logs in p1 after the returned mac caught up on s1 and
/// before s1 numbers the mac's share.
const PC_BEFORE_THE_SHARE: &str = "The pc, before s1 numbers the mac's share.";

/// The owner's decision of 2026-12-17, as a write races the share: the mac
/// alone moves to s2, logs a line in s1 there, and comes back to s1 as a
/// new machine; s1 refuses its share at first, so the mac catches up and
/// keeps the share waiting, while the pc logs a line in p1 that s1 numbers
/// first; then s1 takes the share and every machine syncs. The machines and
/// s2, kept running.
fn pc_writes_before_s1_numbers_the_macs_share() -> (OnS1, SyncService) {
    let machines = on_s1(false);
    let s2 = SyncService::start();
    move_to(&machines.mac, &s2, "mac");
    machines.mac.ok(&["sync", "now"]);
    data(
        &machines.mac,
        &["--session", "s1", "log", "add", MAC_ON_S2, "--no-promise"],
    );
    machines.mac.ok(&["sync", "now"]);
    move_to(&machines.mac, &machines.s1, "mac2");
    machines.s1.execute(
        "CREATE TRIGGER hold_shares BEFORE INSERT ON operations
          WHEN NEW.kind = 'workspace.snapshot'
         BEGIN SELECT RAISE(ABORT, 'held for the test'); END",
    );
    machines.mac.run(&["sync", "now"]);
    data(
        &machines.pc,
        &[
            "--session",
            "p1",
            "log",
            "add",
            PC_BEFORE_THE_SHARE,
            "--no-promise",
        ],
    );
    machines.pc.ok(&["sync", "now"]);
    machines.s1.execute("DROP TRIGGER hold_shares");
    machines.sync_all();
    machines.sync_all();
    (machines, s2)
}

/// The owner's decision of 2026-12-17: a write a machine that stayed makes
/// after the returning machine caught up, which the service numbers before
/// the returning machine's share, is kept too.
mod given_the_pc_writes_before_s1_numbers_the_returned_macs_share {
    use super::*;

    #[test]
    fn then_the_pc_holds_its_line() {
        let (machines, _s2) = pc_writes_before_s1_numbers_the_macs_share();

        assert!(log_texts(&machines.pc).contains(&PC_BEFORE_THE_SHARE.to_owned()));
    }

    #[test]
    fn then_the_mac_holds_the_pcs_line() {
        let (machines, _s2) = pc_writes_before_s1_numbers_the_macs_share();

        assert!(log_texts(&machines.mac).contains(&PC_BEFORE_THE_SHARE.to_owned()));
    }

    #[test]
    fn then_the_boxs_copy_of_the_mac_holds_the_pcs_line() {
        let (machines, _s2) = pc_writes_before_s1_numbers_the_macs_share();

        assert!(copy_log_texts(&machines.bx, "mac2").contains(&PC_BEFORE_THE_SHARE.to_owned()));
    }

    /// A guard of 6c02abc3's fix: it passes without that fix too, relying
    /// on cacfbaea's; it fails on main.
    #[test]
    fn then_the_pc_holds_the_line_the_mac_logged_on_s2() {
        let (machines, _s2) = pc_writes_before_s1_numbers_the_macs_share();

        assert!(log_texts(&machines.pc).contains(&MAC_ON_S2.to_owned()));
    }

    /// A guard of 6c02abc3's fix: it passes without that fix too, relying
    /// on cacfbaea's; it fails on main.
    #[test]
    fn then_the_pc_names_the_owning_machine_the_mac_names() {
        let (machines, _s2) = pc_writes_before_s1_numbers_the_macs_share();

        assert_eq!(
            owning_machine_of_repo(&machines.pc),
            owning_machine_of_repo(&machines.mac)
        );
    }

    /// Round 4 of #268's review, N3: the mac's second share restores what
    /// its first lacked, so no replacement the pc lists lacks it still.
    #[test]
    fn then_no_replacement_the_pc_lists_lacks_a_row_or_operation() {
        let (machines, _s2) = pc_writes_before_s1_numbers_the_macs_share();

        let status = data(&machines.pc, &["sync", "status"]);
        let lacking: Vec<(Value, Value, Value)> = status["replaced"]
            .as_array()
            .unwrap()
            .iter()
            .map(|replaced| {
                (
                    replaced["seq"].clone(),
                    replaced["rows"].clone(),
                    replaced["operations"].clone(),
                )
            })
            .filter(|(_, rows, operations)| *rows != 0 || *operations != 0)
            .collect();

        assert_eq!(lacking, Vec::new(), "{status}");
    }
}

/// The line the pc logs right after s1 numbers the returned mac's share,
/// before the pc has applied it.
const PC_RIGHT_AFTER: &str = "The pc, right after s1 numbers the mac's share.";

/// More lines the mac logs on s2, so its share's rows take the row IDs the
/// pc's write took.
const MORE_ON_S2: [&str; 3] = [
    "The mac, alone on s2, again.",
    "The mac, alone on s2, once more.",
    "The mac, alone on s2, at last.",
];

/// Round 4 of #268's review, N1: the mac alone moves to s2, where it logs a
/// line, or, when `locates`, four, and back to s1, where its `sync now` shares `repo`; then, when
/// `locates` the mac syncs once more, so s1 numbers what it records after
/// its share; and only then the pc, which hasn't applied the share yet,
/// logs a line in p1, which its `sync now` sends before it catches up, so
/// s1 numbers it after the share; then every machine syncs. The machines and s2, kept running.
fn pc_writes_right_after_the_macs_share(locates: bool) -> (OnS1, SyncService) {
    let machines = on_s1(false);
    let s2 = SyncService::start();
    move_to(&machines.mac, &s2, "mac");
    machines.mac.ok(&["sync", "now"]);
    data(
        &machines.mac,
        &["--session", "s1", "log", "add", MAC_ON_S2, "--no-promise"],
    );
    if locates {
        for line in MORE_ON_S2 {
            data(
                &machines.mac,
                &["--session", "s1", "log", "add", line, "--no-promise"],
            );
        }
    }
    machines.mac.ok(&["sync", "now"]);
    move_to(&machines.mac, &machines.s1, "mac2");
    machines.mac.ok(&["sync", "now"]);
    if locates {
        machines.mac.ok(&["sync", "now"]);
    }
    go_offline(&machines.pc);
    data(
        &machines.pc,
        &[
            "--session",
            "p1",
            "log",
            "add",
            PC_RIGHT_AFTER,
            "--no-promise",
        ],
    );
    go_online(&machines.pc);
    machines.pc.ok(&["sync", "now"]);
    machines.sync_all();
    machines.sync_all();
    (machines, s2)
}

/// Round 4 of #268's review, N1: a write the pc makes before it applies the
/// returned mac's share, which s1 numbers after the share, is applied again
/// on top of the share on the pc, as on every other machine.
mod given_the_pc_writes_before_it_applies_the_returned_macs_share {
    use super::*;

    #[test]
    fn then_the_pc_holds_its_line() {
        let (machines, _s2) = pc_writes_right_after_the_macs_share(false);

        assert!(log_texts(&machines.pc).contains(&PC_RIGHT_AFTER.to_owned()));
    }

    /// A guard: it passes without round 4's N1 fix too (round 5 of #268's
    /// review, L3).
    #[test]
    fn then_the_mac_holds_the_pcs_line() {
        let (machines, _s2) = pc_writes_right_after_the_macs_share(false);

        assert!(log_texts(&machines.mac).contains(&PC_RIGHT_AFTER.to_owned()));
    }

    /// A guard: it passes without round 4's N1 fix too (round 5 of #268's
    /// review, L3).
    #[test]
    fn then_the_boxs_copy_of_the_mac_holds_the_pcs_line() {
        let (machines, _s2) = pc_writes_right_after_the_macs_share(false);

        assert!(copy_log_texts(&machines.bx, "mac2").contains(&PC_RIGHT_AFTER.to_owned()));
    }

    #[test]
    fn then_the_pcs_replacement_lacks_no_row_or_operation() {
        let (machines, _s2) = pc_writes_right_after_the_macs_share(false);

        let status = data(&machines.pc, &["sync", "status"]);

        assert_eq!(
            [
                &status["replaced"][0]["rows"],
                &status["replaced"][0]["operations"]
            ],
            [&Value::from(0), &Value::from(0)],
            "{status}"
        );
    }
}

/// Round 4 of #268's review, N1's second ordering: s1 numbers what the mac
/// records after its share between the share and the pc's write, so the pc
/// applies an operation of `repo` between the share and its own write's
/// return. The share's rows may take the row IDs of the pc's write, which
/// it must not take back through them.
mod given_the_mac_records_more_between_its_share_and_the_pcs_write {
    use super::*;

    /// A guard: it passes without round 4's N1 fix too (round 5 of #268's
    /// review, L3).
    #[test]
    fn then_the_pc_holds_its_line() {
        let (machines, _s2) = pc_writes_right_after_the_macs_share(true);

        assert!(log_texts(&machines.pc).contains(&PC_RIGHT_AFTER.to_owned()));
    }

    #[test]
    fn then_the_pc_holds_every_line_the_mac_holds() {
        let (machines, _s2) = pc_writes_right_after_the_macs_share(true);

        let mut pc = log_texts(&machines.pc);
        let mut mac = log_texts(&machines.mac);
        pc.sort();
        mac.sort();

        assert_eq!(pc, mac);
    }
}

/// The line the returned pc logs once one `sync now` has shared `repo`.
const AFTER_ONE_SYNC: &str = "The pc, back on s1 after one sync.";

/// Round 4 of #268's review, N4: the mac and the pc move to s2, where the
/// mac's share decides `repo`, and s2 removes the mac, which the pc reads;
/// then the pc moves back to s1 alone, where it shares `repo`, which it
/// links, as the first machine that linked it among those s2 still lists.
/// It runs `sync now` once, as the refusal while its share waits for its
/// catch-up says, and writes to `repo` while commands skip catching up, as
/// within 30 seconds of a failed request. The write's envelope.
fn pc_writes_after_one_sync_now() -> Value {
    let machines = on_s1(false);
    let s2 = SyncService::start();
    let mac_on_s2 = move_to(&machines.mac, &s2, "mac");
    machines.mac.ok(&["sync", "now"]);
    move_to(&machines.pc, &s2, "pc");
    for env in [&machines.pc, &machines.mac, &machines.pc] {
        env.ok(&["sync", "now"]);
    }
    s2.remove(&mac_on_s2);
    machines.pc.ok(&["sync", "now"]);
    move_to(&machines.pc, &machines.s1, "pc2");
    machines.pc.ok(&["sync", "now"]);
    go_offline(&machines.pc);
    envelope(
        &machines.pc,
        &[
            "--session",
            "p1",
            "log",
            "add",
            AFTER_ONE_SYNC,
            "--no-promise",
        ],
    )
}

/// Round 4 of #268's review, N4: one `sync now` both shares what waited for
/// the returning machine's catch-up and takes its share back, so a write
/// after it goes through, as the refusal's advice says.
mod given_the_returned_pc_runs_sync_now_once {
    use super::*;

    #[test]
    fn when_it_writes_to_repo_without_catching_up_then_it_is_written() {
        let written = pc_writes_after_one_sync_now();

        assert_eq!(written["ok"], true, "{written}");
    }
}

/// The line the pc logs in p1 on s2 once s2 has removed the mac.
const PC_AFTER_REMOVAL: &str = "The pc, on s2 after it removed the mac.";

/// Round 4 of #268's review, N2: the mac and the pc move to s2, where the
/// mac's share decides `repo`, and, when `box_moves`, the box too, which
/// holds `repo` in its copy of the mac. s2 removes the mac, which the pc
/// reads, and the pc logs a line in p1 there. The mac leaves sync and
/// connects to s1 again as a new machine, sharing `repo` there first; then
/// the pc, which shares it too, as the first machine that linked it among
/// those s2 still lists, and the box, when it moved, move back to s1. The
/// machines, s2, and the operation of the pc's share on s1.
fn pc_logs_after_s2_removes_the_mac(box_moves: bool) -> (OnS1, SyncService, String) {
    let (machines, s2, shares) = after_s2_removes_the_mac(Removal {
        box_moves,
        ..Removal::default()
    });
    (machines, s2, shares.pc)
}

/// What [`after_s2_removes_the_mac`] does at each step.
struct Removal<'a> {
    /// Whether the box links `repo`, rather than holding it in a copy.
    box_links: bool,
    /// Whether the box moves to s2 and back with the mac and the pc.
    box_moves: bool,
    /// Run on s1 first, every machine caught up after it.
    prepare: &'a dyn Fn(&OnS1),
    /// Run on s2 once s2 has removed the mac and the pc has read it: by
    /// default the pc logs [`PC_AFTER_REMOVAL`] in p1 and syncs, and the
    /// box, when it moved, syncs.
    on_s2: &'a dyn Fn(&OnS1, bool),
    /// Run once every machine is back on s1 and caught up, every machine
    /// caught up after it.
    after_return: &'a dyn Fn(&OnS1),
}

impl Default for Removal<'_> {
    fn default() -> Self {
        Removal {
            box_links: false,
            box_moves: false,
            prepare: &|_| {},
            on_s2: &|machines, box_moves| {
                data(
                    &machines.pc,
                    &[
                        "--session",
                        "p1",
                        "log",
                        "add",
                        PC_AFTER_REMOVAL,
                        "--no-promise",
                    ],
                );
                machines.pc.ok(&["sync", "now"]);
                if box_moves {
                    machines.bx.ok(&["sync", "now"]);
                }
            },
            after_return: &|_| {},
        }
    }
}

/// The operations of the shares of `repo` the pc and the box sent s1 on
/// their return, each `""` when it sent none.
struct Shares {
    pc: String,
    bx: String,
}

/// Round 4 of #268's review, N2, and round 5: the mac and the pc move to
/// s2, where the mac's share decides `repo`, and the box too when
/// `box_moves`. s2 removes the mac, which the pc reads, and the pc writes
/// there (`on_s2`). The mac leaves sync and connects to s1 again as a new
/// machine, sharing `repo` there first; then the pc, and the box when it
/// moved, move back to s1, sharing it too.
fn after_s2_removes_the_mac(how: Removal<'_>) -> (OnS1, SyncService, Shares) {
    let machines = on_s1(how.box_links);
    (how.prepare)(&machines);
    machines.sync_all();
    let s2 = SyncService::start();
    let mac_on_s2 = move_to(&machines.mac, &s2, "mac");
    machines.mac.ok(&["sync", "now"]);
    move_to(&machines.pc, &s2, "pc");
    machines.pc.ok(&["sync", "now"]);
    if how.box_moves {
        move_to(&machines.bx, &s2, "box");
    }
    for env in [&machines.mac, &machines.pc, &machines.bx] {
        env.ok(&["sync", "now"]);
    }
    s2.remove(&mac_on_s2);
    machines.pc.ok(&["sync", "now"]);
    (how.on_s2)(&machines, how.box_moves);
    machines.mac.ok(&["sync", "status"]);
    machines
        .mac
        .ok(&["sync", "disconnect", "--reason", "Removed from s2."]);
    let (_, token) = machines.s1.add_machine("mac2");
    connect(&machines.mac, &machines.s1, &token);
    machines.mac.ok(&["sync", "now"]);
    let pc_on_s1 = move_to(&machines.pc, &machines.s1, "pc2");
    machines.pc.ok(&["sync", "now"]);
    let box_on_s1 = how
        .box_moves
        .then(|| move_to(&machines.bx, &machines.s1, "box2"));
    machines.sync_all();
    (how.after_return)(&machines);
    machines.sync_all();
    let gid = repo_gid(&machines.mac);
    let share = |uid: &str| {
        sent(&machines.s1, uid, "workspace.snapshot", &gid)
            .last()
            .map(|share| share["op"].as_str().unwrap().to_owned())
            .unwrap_or_default()
    };
    let shares = Shares {
        pc: share(&pc_on_s1),
        bx: box_on_s1.as_deref().map(share).unwrap_or_default(),
    };
    (machines, s2, shares)
}

/// Settles the pc's share's conflict on the pc, `--redo` or `--drop`, and
/// syncs every machine.
fn settle_the_pcs_share(machines: &OnS1, s1_share: &str, how: &str) {
    settle_share(machines, &machines.pc, s1_share, how);
}

/// How `env` lists the conflict the pc's share `share` on s1 raised as
/// settled: `drop` or `redo`, or null while it's unsettled
/// (round 5 of #268's review, L3).
fn settlement_of(env: &Env, s1: &SyncService, share: &str) -> Value {
    let id = conflict_at(s1, share);
    data(env, &["sync", "show", id.as_str().unwrap()])["conflict"]["settled"]["settlement"].clone()
}

/// Settles the conflict of the share `s1_share` on `on`, `--redo` or
/// `--drop`, and syncs every machine.
fn settle_share(machines: &OnS1, on: &Env, s1_share: &str, how: &str) {
    let id = conflict_at(&machines.s1, s1_share);
    data(
        on,
        &[
            "sync",
            "settle",
            id.as_str().unwrap(),
            how,
            "--reason",
            "Settled by the pc's agent.",
        ],
    );
    machines.sync_all();
}

/// Round 4 of #268's review, N2, as the owner chose: what a later share of
/// the switch holds that the first lacks becomes an ordinary sync conflict,
/// which every machine lists and agents settle, so nothing vanishes into
/// only a backup.
mod given_the_pc_logs_on_s2_after_it_removes_the_mac_and_both_share_repo_on_s1 {
    use super::*;

    #[test]
    fn then_the_mac_lists_the_pcs_share_as_its_one_conflict() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(false);

        assert_eq!(
            conflict_ids(&machines.mac),
            vec![conflict_at(&machines.s1, &share)]
        );
    }

    #[test]
    fn then_the_pc_lists_its_share_as_its_one_conflict() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(false);

        assert_eq!(
            conflict_ids(&machines.pc),
            vec![conflict_at(&machines.s1, &share)]
        );
    }

    #[test]
    fn then_the_box_lists_the_pcs_share_as_its_one_conflict() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(false);

        assert_eq!(
            conflict_ids(&machines.bx),
            vec![conflict_at(&machines.s1, &share)]
        );
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_mac_holds_the_pcs_line() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(false);

        settle_the_pcs_share(&machines, &share, "--redo");

        assert!(log_texts(&machines.mac).contains(&PC_AFTER_REMOVAL.to_owned()));
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_pc_holds_its_line() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(false);

        settle_the_pcs_share(&machines, &share, "--redo");

        assert!(log_texts(&machines.pc).contains(&PC_AFTER_REMOVAL.to_owned()));
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_boxs_copy_of_the_mac_holds_the_pcs_line() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(false);

        settle_the_pcs_share(&machines, &share, "--redo");

        assert!(copy_log_texts(&machines.bx, "mac2").contains(&PC_AFTER_REMOVAL.to_owned()));
    }

    #[test]
    fn when_the_pc_drops_it_then_the_mac_lists_it_dropped() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(false);

        settle_the_pcs_share(&machines, &share, "--drop");

        assert_eq!(settlement_of(&machines.mac, &machines.s1, &share), "drop");
    }

    #[test]
    fn when_the_pc_drops_it_then_the_pc_lists_it_dropped() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(false);

        settle_the_pcs_share(&machines, &share, "--drop");

        assert_eq!(settlement_of(&machines.pc, &machines.s1, &share), "drop");
    }

    #[test]
    fn when_the_pc_drops_it_then_the_box_lists_it_dropped() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(false);

        settle_the_pcs_share(&machines, &share, "--drop");

        assert_eq!(settlement_of(&machines.bx, &machines.s1, &share), "drop");
    }

    /// A guard: the mac lacks the line before the fix too, which raises no
    /// conflict to drop (round 5 of #268's review, L3).
    #[test]
    fn when_the_pc_drops_it_then_the_mac_lacks_the_pcs_line() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(false);

        settle_the_pcs_share(&machines, &share, "--drop");

        assert!(!log_texts(&machines.mac).contains(&PC_AFTER_REMOVAL.to_owned()));
    }
}

/// Round 4 of #268's review, N2's three-way case: the box moves to s2 and
/// back to s1 too, holding `repo` in its copy of the mac.
mod given_the_pc_logs_on_s2_after_it_removes_the_mac_and_the_box_moves_with_them {
    use super::*;

    #[test]
    fn then_the_box_lists_the_pcs_share_as_its_one_conflict() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(true);

        assert_eq!(
            conflict_ids(&machines.bx),
            vec![conflict_at(&machines.s1, &share)]
        );
    }

    #[test]
    fn then_the_mac_lists_the_pcs_share_as_its_one_conflict() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(true);

        assert_eq!(
            conflict_ids(&machines.mac),
            vec![conflict_at(&machines.s1, &share)]
        );
    }

    #[test]
    fn then_the_pc_lists_its_share_as_its_one_conflict() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(true);

        assert_eq!(
            conflict_ids(&machines.pc),
            vec![conflict_at(&machines.s1, &share)]
        );
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_boxs_copy_of_the_mac_holds_the_pcs_line() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(true);

        settle_the_pcs_share(&machines, &share, "--redo");

        assert!(copy_log_texts(&machines.bx, "mac2").contains(&PC_AFTER_REMOVAL.to_owned()));
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_mac_holds_the_pcs_line() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(true);

        settle_the_pcs_share(&machines, &share, "--redo");

        assert!(log_texts(&machines.mac).contains(&PC_AFTER_REMOVAL.to_owned()));
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_pc_holds_its_line() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(true);

        settle_the_pcs_share(&machines, &share, "--redo");

        assert!(log_texts(&machines.pc).contains(&PC_AFTER_REMOVAL.to_owned()));
    }

    #[test]
    fn when_the_pc_drops_it_then_the_box_lists_it_dropped() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(true);

        settle_the_pcs_share(&machines, &share, "--drop");

        assert_eq!(settlement_of(&machines.bx, &machines.s1, &share), "drop");
    }

    #[test]
    fn when_the_pc_drops_it_then_the_mac_lists_it_dropped() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(true);

        settle_the_pcs_share(&machines, &share, "--drop");

        assert_eq!(settlement_of(&machines.mac, &machines.s1, &share), "drop");
    }

    #[test]
    fn when_the_pc_drops_it_then_the_pc_lists_it_dropped() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(true);

        settle_the_pcs_share(&machines, &share, "--drop");

        assert_eq!(settlement_of(&machines.pc, &machines.s1, &share), "drop");
    }
}

/// The evidence the pc ticks e2's checklist item with on s2.
const PC_TICKED: &str = "Ran them.";
/// The title the pc gives e2 on s2.
const PC_TITLE: &str = "Ship the tests";
/// The line the box logs in b1 on s2 once s2 has removed the mac.
const BOX_AFTER_REMOVAL: &str = "The box, on s2 after it removed the mac.";
/// The line the mac logs once every machine is back on s1.
const MAC_LATER: &str = "The mac, later.";

/// The pc's entry e2 in p1, with one checklist item, `Run the tests`; p1's
/// first checkpoint, which the add opens, is settled.
fn pc_adds_e2(machines: &OnS1) {
    let added = data(
        &machines.pc,
        &[
            "--session",
            "p1",
            "entry",
            "add",
            "Write the tests",
            "--workflow",
            "work",
            "--status",
            "todo",
        ],
    );
    assert_eq!(added["entry"]["id"], "e2", "{added}");
    data(
        &machines.pc,
        &[
            "--session",
            "p1",
            "checkpoint",
            "settle",
            "c1.1",
            "--outcome",
            "none",
        ],
    );
    data(
        &machines.pc,
        &[
            "--session",
            "p1",
            "entry",
            "checklist",
            "add",
            "e2",
            "Run the tests",
        ],
    );
}

/// e2 as `env` shows it, from its copy of `machine` when one is named.
fn e2(env: &Env, machine: Option<&str>) -> Value {
    let mut args = Vec::new();
    if let Some(machine) = machine {
        args.extend(["--machine", machine, "--workspace", "repo"]);
    }
    args.extend(["entry", "show", "e2"]);
    data(env, &args)["entry"].clone()
}

/// How many checklist items of p1's checkpoints `env` holds unsettled: the
/// one the pc settles on s2, as its checkpoint's friction item stays open.
fn unsettled_in_p1(env: &Env) -> i64 {
    rusqlite::Connection::open(env.data.join("orcnotes.db"))
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM checkpoint_items i
               JOIN checkpoints c ON c.id = i.checkpoint_id
               JOIN sessions s ON s.id = c.session_id
              WHERE s.name = 'p1' AND i.kind = 'checklist_open'
                AND i.settled_at IS NULL",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

/// Round 5 of #268's review, H1: the pc settles a checkpoint item of p1 on
/// s2 once s2 has removed the mac, which writes no history row.
fn pc_settles_on_s2() -> (OnS1, SyncService, Shares) {
    let item = std::cell::RefCell::new(String::new());
    after_s2_removes_the_mac(Removal {
        prepare: &|machines| {
            pc_adds_e2(machines);
            let opened = data(&machines.pc, &["--session", "p1", "checkpoint", "run"]);
            *item.borrow_mut() = opened["checkpoint"]["items"][0]["id"]
                .as_str()
                .unwrap_or_else(|| panic!("{opened}"))
                .to_owned();
        },
        on_s2: &|machines, _| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "checkpoint",
                    "settle",
                    &item.borrow(),
                    "--outcome",
                    "still-open",
                    "--note",
                    "Not run yet.",
                ],
            );
            machines.pc.ok(&["sync", "now"]);
        },
        ..Removal::default()
    })
}

/// Round 5 of #268's review, H1: a checkpoint item the pc's share holds
/// settled, which the mac's holds unsettled, is what the share holds beyond
/// it, and a redo settles it.
mod given_the_pc_settles_an_item_on_s2_after_it_removes_the_mac {
    use super::*;

    #[test]
    fn then_the_mac_lists_the_pcs_share_as_its_one_conflict() {
        let (machines, _s2, shares) = pc_settles_on_s2();

        assert_eq!(
            conflict_ids(&machines.mac),
            vec![conflict_at(&machines.s1, &shares.pc)]
        );
    }

    #[test]
    fn then_the_box_lists_the_pcs_share_as_its_one_conflict() {
        let (machines, _s2, shares) = pc_settles_on_s2();

        assert_eq!(
            conflict_ids(&machines.bx),
            vec![conflict_at(&machines.s1, &shares.pc)]
        );
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_mac_holds_the_item_settled() {
        let (machines, _s2, shares) = pc_settles_on_s2();

        settle_the_pcs_share(&machines, &shares.pc, "--redo");

        assert_eq!(unsettled_in_p1(&machines.mac), 0);
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_pc_holds_the_item_settled() {
        let (machines, _s2, shares) = pc_settles_on_s2();

        settle_the_pcs_share(&machines, &shares.pc, "--redo");

        assert_eq!(unsettled_in_p1(&machines.pc), 0);
    }
}

/// Round 5 of #268's review, H2: the pc ticks e2's checklist item on s2 once
/// s2 has removed the mac.
fn pc_ticks_on_s2() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        prepare: &pc_adds_e2,
        on_s2: &|machines, _| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "checklist",
                    "tick",
                    "e2",
                    "1",
                    "--evidence",
                    PC_TICKED,
                ],
            );
            machines.pc.ok(&["sync", "now"]);
        },
        ..Removal::default()
    })
}

/// Round 5 of #268's review, H2: a redo of the pc's share carries its tick
/// of e2's checklist item, a row of an entry the share changed.
mod given_the_pc_ticks_e2s_item_on_s2_after_it_removes_the_mac {
    use super::*;

    #[test]
    fn when_the_pc_redoes_it_then_the_mac_holds_the_item_ticked() {
        let (machines, _s2, shares) = pc_ticks_on_s2();

        settle_the_pcs_share(&machines, &shares.pc, "--redo");

        assert_eq!(e2(&machines.mac, None)["checklist"][0]["state"], "ticked");
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_pc_holds_the_item_ticked() {
        let (machines, _s2, shares) = pc_ticks_on_s2();

        settle_the_pcs_share(&machines, &shares.pc, "--redo");

        assert_eq!(e2(&machines.pc, None)["checklist"][0]["state"], "ticked");
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_boxs_copy_of_the_mac_holds_the_item_ticked() {
        let (machines, _s2, shares) = pc_ticks_on_s2();

        settle_the_pcs_share(&machines, &shares.pc, "--redo");

        assert_eq!(
            e2(&machines.bx, Some("mac2"))["checklist"][0]["state"],
            "ticked"
        );
    }
}

/// Round 5 of #268's review, H2: the pc relates e2 to e1 on s1, then, on s2
/// once s2 has removed the mac, takes the link away.
fn pc_unlinks_e2_on_s2() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        prepare: &|machines| {
            pc_adds_e2(machines);
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "link",
                    "e2",
                    "--related-to",
                    "e1",
                    "--reason",
                    "They touch the same code.",
                ],
            );
        },
        on_s2: &|machines, _| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "unlink",
                    "e2",
                    "--related-to",
                    "e1",
                    "--reason",
                    "They don't after all.",
                ],
            );
            machines.pc.ok(&["sync", "now"]);
        },
        ..Removal::default()
    })
}

/// Round 5 of #268's review, H2: a redo of the pc's share carries its
/// removal of e2's link, a row the share lacks.
mod given_the_pc_unlinks_e2_on_s2_after_it_removes_the_mac {
    use super::*;

    /// A guard: the link is there before the redo.
    #[test]
    fn then_the_macs_e2_is_still_related_to_e1() {
        let (machines, _s2, _shares) = pc_unlinks_e2_on_s2();

        assert_eq!(
            e2(&machines.mac, None)["related_to"],
            serde_json::json!(["e1"])
        );
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_macs_e2_is_related_to_nothing() {
        let (machines, _s2, shares) = pc_unlinks_e2_on_s2();

        settle_the_pcs_share(&machines, &shares.pc, "--redo");

        assert_eq!(e2(&machines.mac, None)["related_to"], serde_json::json!([]));
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_macs_e1_is_related_to_nothing() {
        let (machines, _s2, shares) = pc_unlinks_e2_on_s2();

        settle_the_pcs_share(&machines, &shares.pc, "--redo");

        let e1 = data(&machines.mac, &["entry", "show", "e1"]);
        assert_eq!(e1["entry"]["related_to"], serde_json::json!([]));
    }
}

/// Round 5 of #268's review, H3: the pc renames e2 and logs a line on s2
/// once s2 has removed the mac; back on s1, after the pc's share, the mac
/// takes e2 over into s1.
fn both_change_e2() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        prepare: &pc_adds_e2,
        on_s2: &|machines, _| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "edit",
                    "e2",
                    "--title",
                    PC_TITLE,
                ],
            );
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "log",
                    "add",
                    PC_AFTER_REMOVAL,
                    "--no-promise",
                ],
            );
            machines.pc.ok(&["sync", "now"]);
        },
        after_return: &|machines| {
            data(
                &machines.mac,
                &[
                    "--session",
                    "s1",
                    "entry",
                    "move",
                    "e2",
                    "--to-session",
                    "s1",
                    "--reason",
                    "The mac takes it over.",
                ],
            );
        },
        ..Removal::default()
    })
}

/// Settles `s1_share`'s conflict on the pc, `--redo`, returning the
/// envelope, and syncs every machine.
fn pc_redoes(machines: &OnS1, s1_share: &str) -> Value {
    let id = conflict_at(&machines.s1, s1_share);
    let redone = envelope(
        &machines.pc,
        &[
            "sync",
            "settle",
            id.as_str().unwrap(),
            "--redo",
            "--reason",
            "Settled by the pc's agent.",
        ],
    );
    machines.sync_all();
    redone
}

/// Round 5 of #268's review, H3: a redo still adds what the share lacks
/// when the share and the workspace both changed one entry since the
/// switch, taking the share's change of a field only the share changed.
mod given_the_pc_and_the_mac_both_change_e2_across_the_switch {
    use super::*;

    #[test]
    fn when_the_pc_redoes_its_share_then_it_is_settled() {
        let (machines, _s2, shares) = both_change_e2();

        let redone = pc_redoes(&machines, &shares.pc);

        assert_eq!(redone["ok"], true, "{redone}");
    }

    #[test]
    fn when_the_pc_redoes_its_share_then_the_mac_holds_the_pcs_line() {
        let (machines, _s2, shares) = both_change_e2();

        pc_redoes(&machines, &shares.pc);

        assert!(log_texts(&machines.mac).contains(&PC_AFTER_REMOVAL.to_owned()));
    }

    #[test]
    fn when_the_pc_redoes_its_share_then_the_macs_e2_takes_the_pcs_title() {
        let (machines, _s2, shares) = both_change_e2();

        pc_redoes(&machines, &shares.pc);

        assert_eq!(e2(&machines.mac, None)["title"], PC_TITLE);
    }

    /// A guard: it passes without the fix too, since the redo then fails
    /// and changes nothing.
    #[test]
    fn when_the_pc_redoes_its_share_then_the_macs_e2_stays_in_s1() {
        let (machines, _s2, shares) = both_change_e2();

        pc_redoes(&machines, &shares.pc);

        assert_eq!(e2(&machines.mac, None)["session"], "s1");
    }

    /// Round 5 of #268's review, M1: `sync show` names what a redo would
    /// change, the workspace's value beside the share's.
    #[test]
    fn then_the_mac_lists_e2s_title_here_and_in_the_pcs_share() {
        let (machines, _s2, _shares) = both_change_e2();

        let listed = conflicts_listed(&machines.mac);

        assert!(
            listed[0]["share"]["changed"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|changed| changed["what"] == "e2"
                    && changed["field"] == "title"
                    && changed["here"] == "Write the tests"
                    && changed["share"] == PC_TITLE),
            "{listed:?}"
        );
    }
}

/// Round 5 of #268's review, M1: `sync show` names each row a later share
/// holds that the workspace lacks.
mod given_the_pc_logs_on_s2_after_it_removes_the_mac_and_sync_show_lists_it {
    use super::*;

    #[test]
    fn then_the_mac_lists_the_pcs_line_among_what_the_workspace_lacks() {
        let (machines, _s2, _share) = pc_logs_after_s2_removes_the_mac(false);

        let listed = conflicts_listed(&machines.mac);

        assert!(
            listed[0]["share"]["lacked"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|lacked| lacked["what"]
                    .as_str()
                    .is_some_and(|what| what.contains(PC_AFTER_REMOVAL))),
            "{listed:?}"
        );
    }
}

/// Round 5 of #268's review, M2: the box links `repo` and moves with the
/// mac and the pc. On s2, after s2 removes the mac, the pc logs a line,
/// which the box reads, and the box logs one the pc doesn't read; both
/// share `repo` on s1 after the mac.
fn pc_and_box_log_on_s2() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        box_links: true,
        box_moves: true,
        on_s2: &|machines, _| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "log",
                    "add",
                    PC_AFTER_REMOVAL,
                    "--no-promise",
                ],
            );
            machines.pc.ok(&["sync", "now"]);
            machines.bx.ok(&["sync", "now"]);
            data(
                &machines.bx,
                &[
                    "--session",
                    "b1",
                    "log",
                    "add",
                    BOX_AFTER_REMOVAL,
                    "--no-promise",
                ],
            );
            machines.bx.ok(&["sync", "now"]);
        },
        ..Removal::default()
    })
}

/// Round 5 of #268's review, M2: each row two later shares hold sits in the
/// earlier one's conflict alone, so dropping it there isn't undone by a
/// redo of the other.
mod given_the_pc_and_the_box_both_log_on_s2_after_it_removes_the_mac {
    use super::*;

    fn pc_drops_and_box_redoes() -> OnS1 {
        let (machines, _s2, shares) = pc_and_box_log_on_s2();
        settle_share(&machines, &machines.pc, &shares.pc, "--drop");
        settle_share(&machines, &machines.bx, &shares.bx, "--redo");
        machines
    }

    /// Round 6 of #268's review, H-2: a row only a dropped earlier share
    /// covers comes back into the later share's judgement, so the box's
    /// redo brings back the pc's line its share holds too.
    #[test]
    fn when_the_pc_drops_its_share_and_the_box_redoes_its_then_the_mac_holds_the_pcs_line() {
        let machines = pc_drops_and_box_redoes();

        assert!(log_texts(&machines.mac).contains(&PC_AFTER_REMOVAL.to_owned()));
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn when_the_pc_drops_its_share_and_the_box_redoes_its_then_the_mac_holds_the_boxs_line() {
        let machines = pc_drops_and_box_redoes();

        assert!(log_texts(&machines.mac).contains(&BOX_AFTER_REMOVAL.to_owned()));
    }
}

/// Round 5 of #268's review, H4: the pc's entry e2; the mac, alone on s2,
/// takes it over into s1 and returns to s1, sharing `repo`; before the pc
/// applies the share, it moves e2 to `doing`, which s1 numbers after the
/// share; then, once every machine is caught up, the mac logs a line.
fn pc_moves_e2_right_after_the_macs_share() -> OnS1 {
    let machines = on_s1(false);
    pc_adds_e2(&machines);
    machines.sync_all();
    let s2 = SyncService::start();
    move_to(&machines.mac, &s2, "mac");
    machines.mac.ok(&["sync", "now"]);
    data(
        &machines.mac,
        &[
            "--session",
            "s1",
            "entry",
            "move",
            "e2",
            "--to-session",
            "s1",
            "--reason",
            "The mac takes it over.",
        ],
    );
    machines.mac.ok(&["sync", "now"]);
    move_to(&machines.mac, &machines.s1, "mac2");
    machines.mac.ok(&["sync", "now"]);
    go_offline(&machines.pc);
    data(
        &machines.pc,
        &["--session", "p1", "entry", "status", "e2", "doing"],
    );
    go_online(&machines.pc);
    machines.pc.ok(&["sync", "now"]);
    machines.sync_all();
    machines.sync_all();
    data(
        &machines.mac,
        &["--session", "s1", "log", "add", MAC_LATER, "--no-promise"],
    );
    machines.sync_all();
    machines
}

/// Round 5 of #268's review, H4: the box's copy of the returned mac raises
/// the conflict a stayed machine's clashing write raises on the mac and
/// the pc, rather than stopping.
mod given_the_pc_moves_e2_before_it_applies_the_returned_macs_share {
    use super::*;

    /// A guard: it passes without the fix too.
    #[test]
    fn then_the_mac_lists_one_conflict() {
        let machines = pc_moves_e2_right_after_the_macs_share();

        assert_eq!(conflict_ids(&machines.mac).len(), 1);
    }

    #[test]
    fn then_the_box_lists_the_conflict_the_mac_lists() {
        let machines = pc_moves_e2_right_after_the_macs_share();

        assert_eq!(conflict_ids(&machines.bx), conflict_ids(&machines.mac));
    }

    #[test]
    fn then_the_boxs_copy_of_the_mac_holds_the_macs_later_line() {
        let machines = pc_moves_e2_right_after_the_macs_share();

        assert!(copy_log_texts(&machines.bx, "mac2").contains(&MAC_LATER.to_owned()));
    }
}

/// Logs `text` in `session` on `env`.
fn logs(env: &Env, session: &str, text: &str) {
    data(
        env,
        &["--session", session, "log", "add", text, "--no-promise"],
    );
}

/// Round 15 of #268's review, M1, as the owner decided on 2026-12-21: on a
/// first move, a machine that waits for the owning machine's share keeps
/// what the share lacks of its writes as a later share of the switch, a
/// `WORKSPACE_SHARED_FIRST` conflict on every machine, as on a return. The
/// mac moves to a new s2 and shares `repo`; the pc logs a line on s1 after
/// the mac's last fetch there and follows it to s2, and so does the box.
mod given_the_pc_logs_on_s1_after_the_mac_moves_to_a_new_s2 {
    use super::*;

    const LINE: &str = "The pc, after the mac left.";

    /// The machines, and s2, which they're all on.
    fn act(box_links: bool) -> (OnS1, SyncService) {
        let machines = on_s1(box_links);
        let s2 = SyncService::start();
        move_to(&machines.mac, &s2, "mac2");
        machines.mac.ok(&["sync", "now"]);
        logs(&machines.pc, "p1", LINE);
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.pc, &s2, "pc2");
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.bx, &s2, "box2");
        machines.sync_all();
        (machines, s2)
    }

    /// The `WORKSPACE_SHARED_FIRST` conflict `env` lists, if it lists one.
    fn shared_first(env: &Env) -> Option<Value> {
        conflicts_listed_all(env)
            .into_iter()
            .find(|conflict| conflict["code"] == "WORKSPACE_SHARED_FIRST")
    }

    /// The pc settles its conflict `how`, and every machine syncs.
    fn settle(machines: &OnS1, how: &str) {
        let conflict = shared_first(&machines.pc).expect("the pc lists its share");
        let id = conflict["id"].as_str().unwrap();
        machines.pc.ok(&[
            "sync",
            "settle",
            id,
            how,
            "--reason",
            "The pc's line from s1.",
        ]);
        machines.sync_all();
    }

    /// Whether each of `envs` holds `LINE` in its log.
    fn holding_the_line(envs: &[&Env]) -> Vec<bool> {
        envs.iter()
            .map(|env| log_texts(env).contains(&LINE.to_owned()))
            .collect()
    }

    /// The pc leaves s2 and connects to a new s3; the envelope.
    fn pc_connects_to_s3(machines: &OnS1) -> Value {
        machines
            .pc
            .ok(&["sync", "disconnect", "--reason", "Moving to s3."]);
        let s3 = SyncService::start();
        let (_uid, token) = s3.add_machine("pc3");
        machines
            .pc
            .run(&[
                "--json",
                "sync",
                "connect",
                &s3.url(),
                "--token",
                &token,
                "--share-workspaces",
            ])
            .json()
    }

    mod when_the_box_links_repo {
        use super::*;

        #[test]
        fn then_every_machine_lists_the_pcs_share_as_shared_first() {
            let (machines, _s2) = act(true);

            let listed: Vec<bool> = [&machines.mac, &machines.pc, &machines.bx]
                .into_iter()
                .map(|env| shared_first(env).is_some())
                .collect();
            assert_eq!(listed, vec![true, true, true]);
        }

        #[test]
        fn then_the_pcs_conflict_holds_its_line() {
            let (machines, _s2) = act(true);

            let conflict = shared_first(&machines.pc).expect("the pc lists its share");
            let shown = data(
                &machines.pc,
                &["sync", "show", conflict["id"].as_str().unwrap()],
            );
            assert!(shown.to_string().contains(LINE), "{shown}");
        }

        #[test]
        fn when_the_pc_redoes_it_then_every_machine_holds_the_line() {
            let (machines, _s2) = act(true);

            settle(&machines, "--redo");

            assert_eq!(
                holding_the_line(&[&machines.mac, &machines.pc, &machines.bx]),
                vec![true, true, true]
            );
        }

        #[test]
        fn when_the_pc_redoes_it_then_every_database_holds_repo_alike() {
            let (machines, _s2) = act(true);

            settle(&machines, "--redo");

            assert_eq!(orderings::differences(&machines), Vec::<String>::new());
        }

        #[test]
        fn when_the_pc_drops_it_then_no_machine_holds_the_line() {
            let (machines, _s2) = act(true);

            settle(&machines, "--drop");

            assert_eq!(
                holding_the_line(&[&machines.mac, &machines.pc, &machines.bx]),
                vec![false, false, false]
            );
        }

        #[test]
        fn when_the_pc_drops_it_then_every_database_holds_repo_alike() {
            let (machines, _s2) = act(true);

            settle(&machines, "--drop");

            assert_eq!(orderings::differences(&machines), Vec::<String>::new());
        }

        #[test]
        fn when_the_pc_moves_on_to_s3_unsettled_then_its_connect_is_refused_as_sync_conflict_pending()
         {
            let (machines, _s2) = act(true);

            let connected = pc_connects_to_s3(&machines);

            assert_eq!(
                connected["error"]["code"], "SYNC_CONFLICT_PENDING",
                "{connected}"
            );
        }

        #[test]
        fn when_the_pc_moves_on_to_s3_once_it_redid_it_then_its_connect_goes_ahead() {
            let (machines, _s2) = act(true);
            settle(&machines, "--redo");

            let connected = pc_connects_to_s3(&machines);

            assert_eq!(connected["ok"], true, "{connected}");
        }
    }

    /// Seed 2005277 of the later-share model, with moves: the pc moves on
    /// from s2 before its catch-up there reaches its own share, which only
    /// the mac had raised as a conflict, so its line was left on no machine
    /// but the mac.
    mod when_the_pc_moves_on_before_its_share_comes_back {
        use super::*;

        /// The mac moves to a new s2 and syncs; the pc logs `LINE` on s1,
        /// syncs, moves to s2 and syncs once; the box stays on s1. The
        /// machines, s2, and the pc's identity there.
        fn act() -> (OnS1, SyncService, String) {
            let machines = on_s1(true);
            let s2 = SyncService::start();
            move_to(&machines.mac, &s2, "mac2");
            machines.mac.ok(&["sync", "now"]);
            logs(&machines.pc, "p1", LINE);
            machines.pc.ok(&["sync", "now"]);
            let pc = move_to(&machines.pc, &s2, "pc2");
            machines.pc.ok(&["sync", "now"]);
            (machines, s2, pc)
        }

        #[test]
        fn then_its_connect_to_s3_is_refused_as_sync_conflict_pending() {
            let (machines, _s2, _pc) = act();

            let connected = pc_connects_to_s3(&machines);

            assert_eq!(
                connected["error"]["code"], "SYNC_CONFLICT_PENDING",
                "{connected}"
            );
        }

        #[test]
        fn when_it_syncs_on_s2_again_then_it_lists_its_share_as_shared_first() {
            let (machines, s2, pc) = act();
            pc_connects_to_s3(&machines);
            connect(&machines.pc, &s2, &s2.new_token(&pc));

            machines.pc.ok(&["sync", "now"]);

            assert!(shared_first(&machines.pc).is_some());
        }
    }

    mod when_the_box_holds_a_copy {
        use super::*;

        #[test]
        fn then_the_mac_and_the_pc_list_the_pcs_share_as_shared_first() {
            let (machines, _s2) = act(false);

            let listed: Vec<bool> = [&machines.mac, &machines.pc]
                .into_iter()
                .map(|env| shared_first(env).is_some())
                .collect();
            assert_eq!(listed, vec![true, true]);
        }

        #[test]
        fn then_the_box_lists_the_pcs_share_as_shared_first_in_its_copy_of_the_mac() {
            let (machines, _s2) = act(false);

            let listed: Vec<(Value, Value)> = conflicts_listed(&machines.bx)
                .into_iter()
                .filter(|conflict| conflict["code"] == "WORKSPACE_SHARED_FIRST")
                .map(|conflict| (conflict["machine"].clone(), conflict["copy"].clone()))
                .collect();
            assert_eq!(listed, vec![(Value::from("pc2"), Value::from("mac2"))]);
        }

        #[test]
        fn then_the_pcs_conflict_holds_its_line() {
            let (machines, _s2) = act(false);

            let conflict = shared_first(&machines.pc).expect("the pc lists its share");
            let shown = data(
                &machines.pc,
                &["sync", "show", conflict["id"].as_str().unwrap()],
            );
            assert!(shown.to_string().contains(LINE), "{shown}");
        }

        #[test]
        fn when_the_pc_redoes_it_then_every_database_holds_repo_alike() {
            let (machines, _s2) = act(false);

            settle(&machines, "--redo");

            assert_eq!(orderings::differences(&machines), Vec::<String>::new());
        }

        #[test]
        fn when_the_pc_redoes_it_then_the_mac_and_the_pc_hold_the_line() {
            let (machines, _s2) = act(false);

            settle(&machines, "--redo");

            assert_eq!(
                holding_the_line(&[&machines.mac, &machines.pc]),
                vec![true, true]
            );
        }

        #[test]
        fn when_the_pc_redoes_it_then_the_boxs_copy_holds_the_line() {
            let (machines, _s2) = act(false);

            settle(&machines, "--redo");

            assert!(copy_log_texts(&machines.bx, "mac2").contains(&LINE.to_owned()));
        }

        #[test]
        fn when_the_pc_drops_it_then_every_database_holds_repo_alike() {
            let (machines, _s2) = act(false);

            settle(&machines, "--drop");

            assert_eq!(orderings::differences(&machines), Vec::<String>::new());
        }

        #[test]
        fn when_the_pc_drops_it_then_neither_the_mac_nor_the_pc_holds_the_line() {
            let (machines, _s2) = act(false);

            settle(&machines, "--drop");

            assert_eq!(
                holding_the_line(&[&machines.mac, &machines.pc]),
                vec![false, false]
            );
        }

        #[test]
        fn when_the_pc_drops_it_then_the_boxs_copy_lacks_the_line() {
            let (machines, _s2) = act(false);

            settle(&machines, "--drop");

            assert!(!copy_log_texts(&machines.bx, "mac2").contains(&LINE.to_owned()));
        }

        #[test]
        fn when_the_pc_moves_on_to_s3_unsettled_then_its_connect_is_refused_as_sync_conflict_pending()
         {
            let (machines, _s2) = act(false);

            let connected = pc_connects_to_s3(&machines);

            assert_eq!(
                connected["error"]["code"], "SYNC_CONFLICT_PENDING",
                "{connected}"
            );
        }

        #[test]
        fn when_the_pc_moves_on_to_s3_once_it_dropped_it_then_its_connect_goes_ahead() {
            let (machines, _s2) = act(false);
            settle(&machines, "--drop");

            let connected = pc_connects_to_s3(&machines);

            assert_eq!(connected["ok"], true, "{connected}");
        }
    }
}

/// The lines every machine logs in [`round_trip_through_s3`], in order.
const ROUND_TRIP: [&str; 7] = [
    "The pc, on s1 while the mac is away.",
    "The mac, on s2.",
    "The pc, on s2.",
    "The box, on s2.",
    "The mac, on s3.",
    "The pc, on s3.",
    "The box, on s3.",
];

/// The name of the machine `env` holds `repo` as: its owning machine when
/// `env` links it, else the machine whose copy holds it.
fn owner_of_repo(env: &Env) -> String {
    let all = ["--json", "workspace", "list", "--all-machines"];
    let listed = env.run_with(&env.outside(), &all, &[]).json();
    let row = listed["data"]["workspaces"]
        .as_array()
        .unwrap_or_else(|| panic!("{listed}"))
        .iter()
        .find(|row| row["name"] == "repo")
        .unwrap_or_else(|| panic!("{listed}"))
        .clone();
    row["linked"]["owning_machine"]["name"]
        .as_str()
        .or(row["machine"]["name"].as_str())
        .unwrap_or_else(|| panic!("{row}"))
        .to_owned()
}

/// Round 16 of #268's review, H1, AC-036's case: s1 removes the paused
/// mac, which doesn't hear of it; the pc moves to a new s2, shares `repo`
/// first and logs a line; the box follows and catches up, then pauses and
/// resumes on s2 as itself; then the mac connects to s2 and shares `repo`
/// second. A pause and resume on the same service keeps what a copy took
/// there as numbered first.
mod given_the_box_pauses_and_resumes_on_s2_before_the_mac_shares_second {
    use super::*;

    const LINE: &str = "The pc, on s2.";

    /// The machines, and s2, which they're all on.
    fn act(box_links: bool) -> (OnS1, SyncService) {
        let machines = on_s1(box_links);
        machines
            .mac
            .ok(&["sync", "disconnect", "--reason", "A pause."]);
        machines.s1.remove(&machines.mac_uid);
        machines.pc.ok(&["sync", "status"]);
        machines.bx.ok(&["sync", "status"]);
        let s2 = SyncService::start();
        move_to(&machines.pc, &s2, "pc2");
        machines.pc.ok(&["sync", "now"]);
        logs(&machines.pc, "p1", LINE);
        machines.pc.ok(&["sync", "now"]);
        let bx = move_to(&machines.bx, &s2, "box2");
        machines.bx.ok(&["sync", "now"]);
        machines.bx.ok(&["sync", "now"]);
        machines
            .bx
            .ok(&["sync", "disconnect", "--reason", "A pause."]);
        connect(&machines.bx, &s2, &s2.new_token(&bx));
        machines.bx.ok(&["sync", "now"]);
        let (_uid, token) = s2.add_machine("mac2");
        connect(&machines.mac, &s2, &token);
        machines.mac.ok(&["sync", "now"]);
        machines.sync_all();
        (machines, s2)
    }

    mod when_the_box_holds_a_copy {
        use super::*;

        #[test]
        fn then_every_machine_holds_repo_as_the_pcs() {
            let (machines, _s2) = act(false);

            let owners: Vec<String> = [&machines.mac, &machines.pc, &machines.bx]
                .into_iter()
                .map(owner_of_repo)
                .collect();
            assert_eq!(owners, vec!["pc2", "pc2", "pc2"]);
        }

        #[test]
        fn then_the_boxs_copy_holds_the_pcs_line() {
            let (machines, _s2) = act(false);

            assert!(copy_log_texts(&machines.bx, "pc2").contains(&LINE.to_owned()));
        }

        #[test]
        fn then_every_database_holds_repo_alike() {
            let (machines, _s2) = act(false);

            assert_eq!(orderings::differences(&machines), Vec::<String>::new());
        }
    }

    mod when_the_box_links_repo {
        use super::*;

        /// A guard: a linking machine keeps what s2 numbered across a pause
        /// and resume without the fix too.
        #[test]
        fn then_every_machine_names_the_pc_as_the_owning_machine() {
            let (machines, _s2) = act(true);

            let owners: Vec<String> = [&machines.mac, &machines.pc, &machines.bx]
                .into_iter()
                .map(owner_of_repo)
                .collect();
            assert_eq!(owners, vec!["pc2", "pc2", "pc2"]);
        }

        /// A guard: a linking machine keeps what s2 numbered across a pause
        /// and resume without the fix too.
        #[test]
        fn then_the_box_holds_the_pcs_line() {
            let (machines, _s2) = act(true);

            assert!(log_texts(&machines.bx).contains(&LINE.to_owned()));
        }

        /// A guard: a linking machine keeps what s2 numbered across a pause
        /// and resume without the fix too.
        #[test]
        fn then_every_database_holds_repo_alike() {
            let (machines, _s2) = act(true);

            assert_eq!(orderings::differences(&machines), Vec::<String>::new());
        }
    }
}

/// Round 17 of #268's review, H: H1's case, but s2 removes the box once
/// it caught up there, and the box leaves sync, then joins s2 again as a
/// new machine, box2c. The mac connects to s2 and shares `repo` second,
/// after the box joins again or while it's out of sync. Leaving sync and
/// joining the same service again keeps what a copy took there as numbered
/// first, as it keeps the copy.
mod given_the_box_leaves_sync_on_s2_and_joins_it_again {
    use super::*;

    const LINE: &str = "The pc, on s2.";

    /// The machines, s2, which they're all on, and when the box came to s2
    /// before it left, as its `sync.json` said.
    fn act(box_links: bool, mac_while_out: bool) -> (OnS1, SyncService, String) {
        let machines = on_s1(box_links);
        machines
            .mac
            .ok(&["sync", "disconnect", "--reason", "A pause."]);
        machines.s1.remove(&machines.mac_uid);
        machines.pc.ok(&["sync", "status"]);
        machines.bx.ok(&["sync", "status"]);
        let s2 = SyncService::start();
        move_to(&machines.pc, &s2, "pc2");
        machines.pc.ok(&["sync", "now"]);
        logs(&machines.pc, "p1", LINE);
        machines.pc.ok(&["sync", "now"]);
        let bx = move_to(&machines.bx, &s2, "box2");
        machines.bx.ok(&["sync", "now"]);
        machines.bx.ok(&["sync", "now"]);
        let arrived = arrived(&machines.bx);
        s2.remove(&bx);
        machines.bx.run(&["sync", "status"]);
        machines
            .bx
            .ok(&["sync", "disconnect", "--reason", "Leaving."]);
        let mac_shares = || {
            let (_uid, token) = s2.add_machine("mac2");
            connect(&machines.mac, &s2, &token);
            machines.mac.ok(&["sync", "now"]);
        };
        if mac_while_out {
            mac_shares();
            machines.pc.ok(&["sync", "now"]);
            machines.mac.ok(&["sync", "now"]);
        }
        let (_uid, token) = s2.add_machine("box2c");
        connect(&machines.bx, &s2, &token);
        machines.bx.ok(&["sync", "now"]);
        if !mac_while_out {
            mac_shares();
        }
        machines.sync_all();
        (machines, s2, arrived)
    }

    /// When the machine in `env` came to the service it's on, as its
    /// `sync.json` says.
    fn arrived(env: &Env) -> String {
        orcnotes_core::sync::settings::Files::in_dir(&env.data)
            .connection()
            .unwrap()
            .unwrap()
            .arrived()
            .to_owned()
    }

    fn owners(machines: &OnS1) -> Vec<String> {
        [&machines.mac, &machines.pc, &machines.bx]
            .into_iter()
            .map(owner_of_repo)
            .collect()
    }

    mod when_the_box_holds_a_copy {
        use super::*;

        #[test]
        fn then_the_box_stays_where_it_came_to_s2() {
            let (machines, _s2, before) = act(false, false);

            assert_eq!(arrived(&machines.bx), before);
        }

        #[test]
        fn then_every_machine_holds_repo_as_the_pcs() {
            let (machines, _s2, _) = act(false, false);

            assert_eq!(owners(&machines), vec!["pc2", "pc2", "pc2"]);
        }

        #[test]
        fn then_the_boxs_copy_holds_the_pcs_line() {
            let (machines, _s2, _) = act(false, false);

            assert!(copy_log_texts(&machines.bx, "pc2").contains(&LINE.to_owned()));
        }

        #[test]
        fn then_every_database_holds_repo_alike() {
            let (machines, _s2, _) = act(false, false);

            assert_eq!(orderings::differences(&machines), Vec::<String>::new());
        }

        mod when_the_mac_shares_while_the_box_is_out {
            use super::*;

            #[test]
            fn then_every_machine_holds_repo_as_the_pcs() {
                let (machines, _s2, _) = act(false, true);

                assert_eq!(owners(&machines), vec!["pc2", "pc2", "pc2"]);
            }

            #[test]
            fn then_the_boxs_copy_holds_the_pcs_line() {
                let (machines, _s2, _) = act(false, true);

                assert!(copy_log_texts(&machines.bx, "pc2").contains(&LINE.to_owned()));
            }

            #[test]
            fn then_every_database_holds_repo_alike() {
                let (machines, _s2, _) = act(false, true);

                assert_eq!(orderings::differences(&machines), Vec::<String>::new());
            }
        }
    }

    mod when_the_box_links_repo {
        use super::*;

        /// A guard: a linking machine keeps what s2 numbered across leaving
        /// sync and joining s2 again without the fix too.
        #[test]
        fn then_every_machine_names_the_pc_as_the_owning_machine() {
            let (machines, _s2, _) = act(true, false);

            assert_eq!(owners(&machines), vec!["pc2", "pc2", "pc2"]);
        }

        /// A guard: a linking machine keeps what s2 numbered across leaving
        /// sync and joining s2 again without the fix too.
        #[test]
        fn then_the_box_holds_the_pcs_line() {
            let (machines, _s2, _) = act(true, false);

            assert!(log_texts(&machines.bx).contains(&LINE.to_owned()));
        }

        /// A guard: a linking machine keeps what s2 numbered across leaving
        /// sync and joining s2 again without the fix too.
        #[test]
        fn then_every_database_holds_repo_alike() {
            let (machines, _s2, _) = act(true, false);

            assert_eq!(orderings::differences(&machines), Vec::<String>::new());
        }

        mod when_the_mac_shares_while_the_box_is_out {
            use super::*;

            /// A guard: a linking machine keeps what s2 numbered across
            /// leaving sync and joining s2 again without the fix too.
            #[test]
            fn then_every_machine_names_the_pc_as_the_owning_machine() {
                let (machines, _s2, _) = act(true, true);

                assert_eq!(owners(&machines), vec!["pc2", "pc2", "pc2"]);
            }

            /// A guard: a linking machine keeps what s2 numbered across
            /// leaving sync and joining s2 again without the fix too.
            #[test]
            fn then_the_box_holds_the_pcs_line() {
                let (machines, _s2, _) = act(true, true);

                assert!(log_texts(&machines.bx).contains(&LINE.to_owned()));
            }

            /// A guard: a linking machine keeps what s2 numbered across
            /// leaving sync and joining s2 again without the fix too.
            #[test]
            fn then_every_database_holds_repo_alike() {
                let (machines, _s2, _) = act(true, true);

                assert_eq!(orderings::differences(&machines), Vec::<String>::new());
            }
        }
    }

    /// The box leaves sync on s2 and joins a new s3 instead, which begins
    /// a new stay there.
    mod when_the_box_joins_a_new_s3_instead {
        use super::*;

        /// A guard: the stay the box left on s2 isn't carried to another
        /// service.
        #[test]
        fn then_the_box_comes_to_s3_when_it_connects_there() {
            let machines = on_s1(false);
            let s2 = SyncService::start();
            let bx = move_to(&machines.bx, &s2, "box2");
            machines.bx.ok(&["sync", "now"]);
            s2.remove(&bx);
            machines.bx.run(&["sync", "status"]);
            machines
                .bx
                .ok(&["sync", "disconnect", "--reason", "Leaving."]);
            let s3 = SyncService::start();
            let (_uid, token) = s3.add_machine("box3");

            connect(&machines.bx, &s3, &token);

            let connection = orcnotes_core::sync::settings::Files::in_dir(&machines.bx.data)
                .connection()
                .unwrap()
                .unwrap();
            assert_eq!(connection.arrived(), connection.connected_at);
        }
    }
}

/// Round 16 of #268's review, H2, which main does too (#278): the owning
/// mac moves alone to a new s4, shares `repo` there and logs a line; s1
/// removes it; the pc moves to a new s2 and shares `repo` first, as the
/// first linking machine, and the box follows; the pc logs a line; then
/// the mac moves from s4 to s2 and shares `repo` second. No machine
/// returns to a service it was on.
mod given_the_mac_comes_to_s2_from_s4_after_the_pc_shared_first {
    use super::*;

    const LINE: &str = "The mac, on s4.";

    /// The machines, and s2 and s4.
    fn act(box_links: bool) -> (OnS1, SyncService, SyncService) {
        let machines = on_s1(box_links);
        let s4 = SyncService::start();
        move_to(&machines.mac, &s4, "mac4");
        machines.mac.ok(&["sync", "now"]);
        logs(&machines.mac, "s1", LINE);
        machines.mac.ok(&["sync", "now"]);
        machines.s1.remove(&machines.mac_uid);
        machines.pc.ok(&["sync", "status"]);
        machines.bx.ok(&["sync", "status"]);
        let s2 = SyncService::start();
        move_to(&machines.pc, &s2, "pc2");
        machines.pc.ok(&["sync", "now"]);
        move_to(&machines.bx, &s2, "box2");
        machines.bx.ok(&["sync", "now"]);
        machines.pc.ok(&["sync", "now"]);
        machines.bx.ok(&["sync", "now"]);
        logs(&machines.pc, "p1", "The pc, on s2.");
        machines.pc.ok(&["sync", "now"]);
        machines.bx.ok(&["sync", "now"]);
        move_to(&machines.mac, &s2, "mac2");
        machines.mac.ok(&["sync", "now"]);
        machines.sync_all();
        (machines, s2, s4)
    }

    /// Whether `env` lists a sync conflict holding `LINE`.
    fn holds_the_line_in_a_conflict(env: &Env) -> bool {
        conflicts_listed(env).iter().any(|conflict| {
            conflict["id"]
                .as_str()
                .is_some_and(|id| data(env, &["sync", "show", id]).to_string().contains(LINE))
        })
    }

    mod when_the_box_holds_a_copy {
        use super::*;

        #[test]
        #[ignore = "#278: the mac, sharing unlinked from s4, names itself the owning machine"]
        fn then_every_machine_holds_repo_as_the_pcs() {
            let (machines, _s2, _s4) = act(false);

            let owners: Vec<String> = [&machines.mac, &machines.pc, &machines.bx]
                .into_iter()
                .map(owner_of_repo)
                .collect();
            assert_eq!(owners, vec!["pc2", "pc2", "pc2"]);
        }

        #[test]
        #[ignore = "#278: the mac's line from s4 is in no sync conflict"]
        fn then_the_mac_lists_its_line_from_s4_in_a_conflict() {
            let (machines, _s2, _s4) = act(false);

            assert!(holds_the_line_in_a_conflict(&machines.mac));
        }
    }

    mod when_the_box_links_repo {
        use super::*;

        #[test]
        #[ignore = "#278: the mac, sharing unlinked from s4, names itself the owning machine"]
        fn then_every_machine_names_the_pc_as_the_owning_machine() {
            let (machines, _s2, _s4) = act(true);

            let owners: Vec<String> = [&machines.mac, &machines.pc, &machines.bx]
                .into_iter()
                .map(owner_of_repo)
                .collect();
            assert_eq!(owners, vec!["pc2", "pc2", "pc2"]);
        }

        #[test]
        #[ignore = "#278: the mac's line from s4 is in no sync conflict"]
        fn then_the_mac_lists_its_line_from_s4_in_a_conflict() {
            let (machines, _s2, _s4) = act(true);

            assert!(holds_the_line_in_a_conflict(&machines.mac));
        }
    }
}

/// Round 5 of #268's review, H5: the box links `repo`. The mac moves to
/// s2; the pc logs a line on s1 and follows it, and the box too; each logs
/// a line on s2; all three move to s3 and log a line each there; then they
/// return to s1, the box first, then the mac, then the pc.
fn round_trip_through_s3() -> OnS1 {
    let machines = on_s1(true);
    let s2 = SyncService::start();
    let s3 = SyncService::start();
    move_to(&machines.mac, &s2, "mac");
    machines.mac.ok(&["sync", "now"]);
    logs(&machines.pc, "p1", ROUND_TRIP[0]);
    machines.pc.ok(&["sync", "now"]);
    move_to(&machines.pc, &s2, "pc");
    machines.pc.ok(&["sync", "now"]);
    move_to(&machines.bx, &s2, "box");
    machines.sync_all();
    // The pc's line on s1, which the mac's share lacks, is a later share on
    // s2, which the pc redoes before it moves on, as "Settle first" asks
    // (round 14 of #268's review, H-B).
    redo_everything(&machines);
    logs(&machines.mac, "s1", ROUND_TRIP[1]);
    logs(&machines.pc, "p1", ROUND_TRIP[2]);
    logs(&machines.bx, "b1", ROUND_TRIP[3]);
    machines.sync_all();
    for (env, name) in [
        (&machines.mac, "mac3"),
        (&machines.pc, "pc3"),
        (&machines.bx, "box3"),
    ] {
        move_to(env, &s3, name);
        env.ok(&["sync", "now"]);
    }
    machines.sync_all();
    logs(&machines.mac, "s1", ROUND_TRIP[4]);
    logs(&machines.pc, "p1", ROUND_TRIP[5]);
    logs(&machines.bx, "b1", ROUND_TRIP[6]);
    machines.sync_all();
    for (env, name) in [
        (&machines.bx, "box4"),
        (&machines.mac, "mac4"),
        (&machines.pc, "pc4"),
    ] {
        move_to(env, &machines.s1, name);
        env.ok(&["sync", "now"]);
    }
    machines.sync_all();
    machines.sync_all();
    machines
}

/// Redoes every unsettled sync conflict each machine settles, then syncs
/// every machine.
fn redo_everything(machines: &OnS1) {
    for env in [&machines.mac, &machines.pc, &machines.bx] {
        for conflict in conflicts_listed(env) {
            if conflict["settled"].is_null()
                && let Some(command) = conflict["commands"]
                    .as_array()
                    .and_then(|commands| commands.first())
                    .and_then(Value::as_str)
                && command.contains("--redo")
            {
                data(
                    env,
                    &[
                        "sync",
                        "settle",
                        conflict["id"].as_str().unwrap(),
                        "--redo",
                        "--reason",
                        "Keep every write.",
                    ],
                );
            }
        }
        machines.sync_all();
    }
}

/// Round 5 of #268's review, H5: across a round trip through a third
/// service, every machine treats each operation alike, so each write is on
/// every machine or held in a conflict every machine lists.
mod given_every_machine_goes_round_through_s3_and_back_to_s1 {
    use super::*;

    /// A guard: it passes without the fix too, every machine listing the
    /// same raw conflict there.
    #[test]
    fn then_the_pc_lists_the_conflicts_the_mac_lists() {
        let machines = round_trip_through_s3();

        assert_eq!(conflict_ids(&machines.pc), conflict_ids(&machines.mac));
    }

    /// A guard: it passes without the fix too, every machine listing the
    /// same raw conflict there.
    #[test]
    fn then_the_box_lists_the_conflicts_the_mac_lists() {
        let machines = round_trip_through_s3();

        assert_eq!(conflict_ids(&machines.bx), conflict_ids(&machines.mac));
    }

    #[test]
    fn when_each_machine_redoes_its_conflicts_then_the_mac_holds_every_line() {
        let machines = round_trip_through_s3();

        redo_everything(&machines);

        let held = log_texts(&machines.mac);
        let missing: Vec<&str> = ROUND_TRIP
            .into_iter()
            .filter(|line| !held.contains(&(*line).to_owned()))
            .collect();
        assert_eq!(missing, Vec::<&str>::new());
    }

    #[test]
    fn when_each_machine_redoes_its_conflicts_then_the_pc_holds_every_line() {
        let machines = round_trip_through_s3();

        redo_everything(&machines);

        let held = log_texts(&machines.pc);
        let missing: Vec<&str> = ROUND_TRIP
            .into_iter()
            .filter(|line| !held.contains(&(*line).to_owned()))
            .collect();
        assert_eq!(missing, Vec::<&str>::new());
    }

    #[test]
    fn then_no_conflict_quotes_a_database_error() {
        let machines = round_trip_through_s3();

        let quoting: Vec<Value> = [&machines.mac, &machines.pc, &machines.bx]
            .into_iter()
            .flat_map(conflicts_listed)
            .filter(|conflict| {
                conflict["message"]
                    .as_str()
                    .is_some_and(|message| message.contains("constraint failed"))
            })
            .collect();
        assert_eq!(quoting, Vec::<Value>::new());
    }
}

/// Round 5 of #268's review: every ordering in the standing list, with the
/// box linking `repo` and with it holding `repo` in a copy. Each ordering
/// logs one line per stop per machine that writes, and returns them.
mod orderings {
    use super::*;

    /// The lines an ordering logged, which every machine must hold once
    /// each machine redoes its conflicts.
    pub type Logged = Vec<String>;

    /// Logs `text`, tagged with where it is, in `session` on `env`, and
    /// keeps it in `logged`.
    fn log(logged: &mut Logged, env: &Env, session: &str, text: &str) {
        partial_before(env, session, text);
        logs(env, session, text);
        logged.push(text.to_owned());
    }

    /// Logs a line on every machine that writes to `repo`, tagged `when`.
    fn everyone_logs(machines: &OnS1, box_links: bool, logged: &mut Logged, when: &str) {
        log(logged, &machines.mac, "s1", &format!("The mac, {when}."));
        log(logged, &machines.pc, "p1", &format!("The pc, {when}."));
        if box_links {
            log(logged, &machines.bx, "b1", &format!("The box, {when}."));
        }
    }

    /// Every machine moves to s2 together and back to s1, each writing at
    /// every stop: all three share on the return.
    pub fn together(box_links: bool) -> (OnS1, Logged) {
        let machines = on_s1(box_links);
        let mut logged = Vec::new();
        everyone_logs(&machines, box_links, &mut logged, "on s1");
        machines.sync_all();
        let _s2 = all_move_to_s2(&machines);
        everyone_logs(&machines, box_links, &mut logged, "on s2");
        machines.sync_all();
        for (env, name) in [
            (&machines.mac, "mac2"),
            (&machines.pc, "pc2"),
            (&machines.bx, "box2"),
        ] {
            move_to(env, &machines.s1, name);
            env.ok(&["sync", "now"]);
        }
        machines.sync_all();
        everyone_logs(&machines, box_links, &mut logged, "back on s1");
        machines.sync_all();
        machines.sync_all();
        (machines, logged)
    }

    /// The mac alone moves to s2 and back while the others keep writing,
    /// the pc right after the mac's share too.
    pub fn alone_and_back(box_links: bool) -> (OnS1, Logged) {
        let machines = on_s1(box_links);
        let mut logged = Vec::new();
        let s2 = SyncService::start();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        log(&mut logged, &machines.mac, "s1", "The mac, alone on s2.");
        machines.mac.ok(&["sync", "now"]);
        log(
            &mut logged,
            &machines.pc,
            "p1",
            "The pc, while the mac is away.",
        );
        if box_links {
            log(
                &mut logged,
                &machines.bx,
                "b1",
                "The box, while the mac is away.",
            );
        }
        machines.pc.ok(&["sync", "now"]);
        machines.bx.ok(&["sync", "now"]);
        move_to(&machines.mac, &machines.s1, "mac2");
        machines.mac.ok(&["sync", "now"]);
        go_offline(&machines.pc);
        log(
            &mut logged,
            &machines.pc,
            "p1",
            "The pc, right after the mac's share.",
        );
        go_online(&machines.pc);
        machines.pc.ok(&["sync", "now"]);
        if box_links {
            log(
                &mut logged,
                &machines.bx,
                "b1",
                "The box, after the mac returns.",
            );
        }
        machines.sync_all();
        machines.sync_all();
        (machines, logged)
    }

    /// Every machine moves to s2, then to s3, then back to s1, each writing
    /// at every stop.
    pub fn through_s3(box_links: bool) -> (OnS1, Logged) {
        let machines = on_s1(box_links);
        let mut logged = Vec::new();
        let _s2 = all_move_to_s2(&machines);
        everyone_logs(&machines, box_links, &mut logged, "on s2");
        machines.sync_all();
        let s3 = SyncService::start();
        for (env, name) in [
            (&machines.mac, "mac3"),
            (&machines.pc, "pc3"),
            (&machines.bx, "box3"),
        ] {
            move_to(env, &s3, name);
            env.ok(&["sync", "now"]);
        }
        machines.sync_all();
        everyone_logs(&machines, box_links, &mut logged, "on s3");
        machines.sync_all();
        for (env, name) in [
            (&machines.bx, "box4"),
            (&machines.mac, "mac4"),
            (&machines.pc, "pc4"),
        ] {
            move_to(env, &machines.s1, name);
            env.ok(&["sync", "now"]);
        }
        machines.sync_all();
        everyone_logs(&machines, box_links, &mut logged, "back on s1");
        machines.sync_all();
        machines.sync_all();
        (machines, logged)
    }

    /// Every machine moves to s2, s2 removes the mac and adds it again,
    /// and every machine returns to s1, sharing there.
    pub fn removed_and_added_again(box_links: bool) -> (OnS1, Logged) {
        let logged = std::cell::RefCell::new(Vec::new());
        let (machines, _s2, _shares) = after_s2_removes_the_mac(Removal {
            box_links,
            box_moves: true,
            on_s2: &|machines, _| {
                let mut logged = logged.borrow_mut();
                log(
                    &mut logged,
                    &machines.pc,
                    "p1",
                    "The pc, once s2 removed the mac.",
                );
                machines.pc.ok(&["sync", "now"]);
                machines.bx.ok(&["sync", "now"]);
                if box_links {
                    log(
                        &mut logged,
                        &machines.bx,
                        "b1",
                        "The box, once s2 removed the mac.",
                    );
                }
                machines.bx.ok(&["sync", "now"]);
            },
            after_return: &|machines| {
                everyone_logs(machines, box_links, &mut logged.borrow_mut(), "back on s1");
            },
            ..Removal::default()
        });
        machines.sync_all();
        (machines, logged.into_inner())
    }

    /// The mac and the pc move to s2, s2 removes the mac, which leaves
    /// sync and connects to s1 again, and the pc follows; the box stays on
    /// s1 throughout.
    pub fn leaves_sync(box_links: bool) -> (OnS1, Logged) {
        let machines = on_s1(box_links);
        let mut logged = Vec::new();
        let s2 = SyncService::start();
        let mac_on_s2 = move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &s2, "pc");
        for env in [&machines.pc, &machines.mac, &machines.pc] {
            env.ok(&["sync", "now"]);
        }
        log(&mut logged, &machines.mac, "s1", "The mac, on s2.");
        machines.mac.ok(&["sync", "now"]);
        machines.pc.ok(&["sync", "now"]);
        if box_links {
            log(&mut logged, &machines.bx, "b1", "The box, alone on s1.");
            machines.bx.ok(&["sync", "now"]);
        }
        s2.remove(&mac_on_s2);
        machines.mac.ok(&["sync", "status"]);
        machines
            .mac
            .ok(&["sync", "disconnect", "--reason", "Removed from s2."]);
        log(
            &mut logged,
            &machines.pc,
            "p1",
            "The pc, once s2 removed the mac.",
        );
        machines.pc.ok(&["sync", "now"]);
        let (_, token) = machines.s1.add_machine("mac2");
        connect(&machines.mac, &machines.s1, &token);
        machines.mac.ok(&["sync", "now"]);
        move_to(&machines.pc, &machines.s1, "pc2");
        machines.sync_all();
        everyone_logs(&machines, box_links, &mut logged, "back on s1");
        machines.sync_all();
        machines.sync_all();
        (machines, logged)
    }

    /// The name of the machine `env` names as `repo`'s owning machine.
    fn owner_name(env: &Env) -> String {
        let all = ["--json", "workspace", "list", "--all-machines"];
        let listed = env.run_with(&env.outside(), &all, &[]).json();
        listed["data"]["workspaces"]
            .as_array()
            .unwrap_or_else(|| panic!("{listed}"))
            .iter()
            .find(|row| row["name"] == "repo")
            .and_then(|row| row["linked"]["owning_machine"]["name"].as_str())
            .unwrap_or_else(|| panic!("{listed}"))
            .to_owned()
    }

    /// Each line of `logged` a machine lacks, by machine: the box's copy of
    /// the owning machine when the box doesn't link `repo`.
    pub fn missing(machines: &OnS1, box_links: bool, logged: &Logged) -> Vec<String> {
        let held = |name: &str, texts: Vec<String>| {
            logged
                .iter()
                .filter(|line| !texts.contains(line))
                .map(|line| format!("{name}: {line}"))
                .collect::<Vec<_>>()
        };
        let mut missing = held("mac", log_texts(&machines.mac));
        missing.extend(held("pc", log_texts(&machines.pc)));
        if box_links {
            missing.extend(held("box", log_texts(&machines.bx)));
        } else {
            let owner = owner_name(&machines.bx);
            missing.extend(held("box's copy", copy_log_texts(&machines.bx, &owner)));
        }
        missing
    }

    /// Every database under `env`'s data that holds the workspace `gid`,
    /// this machine's and each copy, but no backup.
    pub fn databases_with(env: &Env, gid: &str) -> Vec<std::path::PathBuf> {
        let mut found = Vec::new();
        let mut stack = vec![env.data.clone()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|extension| extension == "db")
                    && !path.to_string_lossy().contains("backup")
                    && let Ok(conn) = rusqlite::Connection::open(&path)
                    && conn
                        .query_row(
                            "SELECT EXISTS (SELECT 1 FROM workspaces WHERE gid = ?1)",
                            [gid],
                            |row| row.get::<_, bool>(0),
                        )
                        .unwrap_or(false)
                {
                    found.push(path);
                }
            }
        }
        found.sort();
        found
    }

    /// What the database at `path` holds of the workspace `gid`, row by
    /// row, sorted: every table and column a share of it carries, each row
    /// named by its global ID, or, with none, by what it holds, and each
    /// reference by the row it names, rather than by row IDs; but the times
    /// a row was applied and the checkout, which only that database keeps.
    /// And its sync conflicts, settled or not (round 7 of #268's review,
    /// M-A), but those of an earlier service (round 8, L3). It names each
    /// machine by the identity it holds, and collapses none: a database that
    /// names a row's machine by another identity than the rest differs from
    /// them (round 8, M1).
    pub fn fingerprint(path: &std::path::Path, gid: &str) -> Vec<String> {
        let conn = rusqlite::Connection::open(path).unwrap();
        let workspace: i64 = conn
            .query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
                row.get(0)
            })
            .unwrap();
        let snapshot = orcnotes_core::sync::snapshot::take(&conn, workspace).unwrap();
        let local = [
            "id",
            "applied_at",
            "settled_applied_at",
            "repo_root",
            "received_at",
        ];
        let mut keys: std::collections::BTreeMap<String, std::collections::BTreeMap<i64, String>> =
            std::collections::BTreeMap::new();
        // No database lists itself among its machines: a session without
        // one is this database's own machine's.
        let this_machine: Option<String> = conn
            .query_row(
                "SELECT value FROM sync_state WHERE key = 'this_machine'",
                [],
                |row| row.get(0),
            )
            .ok()
            // A copy of another machine's data is that machine's.
            .or_else(|| {
                let dir = path.parent()?;
                (dir.parent()?.file_name()? == "machines")
                    .then(|| dir.file_name()?.to_str().map(str::to_owned))
                    .flatten()
            });
        let mut out = Vec::new();
        for table in &snapshot.tables {
            if table.table == "machines" {
                let (gid, id) = (
                    table.columns.iter().position(|c| c == "gid").unwrap(),
                    table.columns.iter().position(|c| c == "id").unwrap(),
                );
                for row in &table.rows {
                    keys.entry("machines".to_owned()).or_default().insert(
                        row[id].as_i64().unwrap(),
                        format!("m:{}", row[gid].as_str().unwrap()),
                    );
                }
                continue;
            }
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT \"from\", \"table\" FROM pragma_foreign_key_list('{}')",
                    table.table
                ))
                .unwrap();
            let references: Vec<(String, String)> = stmt
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            let at = |column: &str| table.columns.iter().position(|c| c == column);
            for row in &table.rows {
                let mut cells = Vec::new();
                for (index, column) in table.columns.iter().enumerate() {
                    if local.contains(&column.as_str()) {
                        continue;
                    }
                    let value = match references.iter().find(|(from, _)| from == column) {
                        Some((_, target)) => match row[index].as_i64() {
                            Some(id) => keys
                                .get(target)
                                .and_then(|map| map.get(&id))
                                .cloned()
                                .unwrap_or_else(|| format!("{target}?{id}")),
                            None if table.table == "sessions" && column == "machine_id" => {
                                this_machine
                                    .as_deref()
                                    .map_or_else(|| "null".to_owned(), |gid| format!("m:{gid}"))
                            }
                            None => "null".to_owned(),
                        },
                        None => row[index].to_string(),
                    };
                    cells.push(format!("{column}={value}"));
                }
                let text = format!("{}: {}", table.table, cells.join(", "));
                let key = match at("gid").and_then(|at| row[at].as_str()) {
                    Some(gid) => gid.to_owned(),
                    None => text.clone(),
                };
                if let Some(id) = at("id").and_then(|at| row[at].as_i64()) {
                    keys.entry(table.table.clone()).or_default().insert(id, key);
                }
                out.push(text);
            }
        }
        let mut stmt = conn
            .prepare(
                "SELECT 'Q', number, code, settled_at IS NOT NULL, settlement
                   FROM sync_conflicts WHERE workspace_id = ?1 AND seq >= 0",
            )
            .unwrap();
        let count = stmt.column_count();
        out.extend(
            stmt.query_map([workspace], |row| {
                Ok((0..count)
                    .map(|at| format!("{:?}", row.get_ref(at).unwrap()))
                    .collect::<Vec<_>>()
                    .join("|"))
            })
            .unwrap()
            .map(Result::unwrap),
        );
        out.sort();
        out
    }

    /// How each database holding `repo` differs from the mac's: the rows
    /// only one of the two holds, by database.
    pub fn differences(machines: &OnS1) -> Vec<String> {
        let gid: String = rusqlite::Connection::open(machines.mac.data.join("orcnotes.db"))
            .unwrap()
            .query_row(
                "SELECT gid FROM workspaces ORDER BY id LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let mut all = Vec::new();
        for (name, env) in [
            ("mac", &machines.mac),
            ("pc", &machines.pc),
            ("box", &machines.bx),
        ] {
            for database in databases_with(env, &gid) {
                let at = database
                    .strip_prefix(&env.data)
                    .unwrap()
                    .display()
                    .to_string();
                all.push((format!("{name}:{at}"), fingerprint(&database, &gid)));
            }
        }
        let Some((base_name, base)) = all.first().cloned() else {
            return vec!["no database holds repo".to_owned()];
        };
        let mut found = Vec::new();
        for (name, rows) in &all[1..] {
            for row in base.iter().filter(|row| !rows.contains(row)) {
                found.push(format!("only {base_name}, not {name}: {row}"));
            }
            for row in rows.iter().filter(|row| !base.contains(row)) {
                found.push(format!("only {name}, not {base_name}: {row}"));
            }
        }
        found
    }

    /// Generates, for an ordering and the box's part, the four checks:
    /// every machine names one owning machine, lists the same conflicts,
    /// and, once each redoes its conflicts, holds every line, every
    /// database holding `repo` alike.
    macro_rules! checks {
        ($module:ident, $ordering:ident, $box_links:expr) => {
            mod $module {
                use super::*;

                #[test]
                fn then_every_machine_names_the_owning_machine_the_mac_names() {
                    let (machines, _logged) = $ordering($box_links);

                    let owners = [&machines.pc, &machines.bx].map(owning_machine_of_repo);
                    let mac = owning_machine_of_repo(&machines.mac);
                    assert_eq!(owners, [mac.clone(), mac]);
                }

                #[test]
                fn then_every_machine_lists_the_conflicts_the_mac_lists() {
                    let (machines, _logged) = $ordering($box_links);

                    let listed = [&machines.pc, &machines.bx].map(conflict_ids);
                    let mac = conflict_ids(&machines.mac);
                    assert_eq!(listed, [mac.clone(), mac]);
                }

                #[test]
                fn when_each_machine_redoes_its_conflicts_then_every_machine_holds_every_line() {
                    let (machines, logged) = $ordering($box_links);

                    redo_everything(&machines);

                    assert_eq!(
                        missing(&machines, $box_links, &logged),
                        Vec::<String>::new()
                    );
                }

                /// Round 6 of #268's review: every database that holds
                /// `repo`, each copy included, holds it alike.
                ///
                /// A guard: it passes without the fixes of rounds 6 and 7 too (round 7 of #268's review, M-A).
                #[test]
                fn when_each_machine_redoes_its_conflicts_then_every_database_holds_repo_alike() {
                    let (machines, _logged) = $ordering($box_links);

                    redo_everything(&machines);

                    assert_eq!(differences(&machines), Vec::<String>::new());
                }
            }
        };
    }

    checks!(
        given_every_machine_moves_together_and_the_box_links_repo,
        together,
        true
    );
    checks!(
        given_every_machine_moves_together_and_the_box_holds_a_copy,
        together,
        false
    );
    checks!(
        given_the_mac_alone_moves_and_back_and_the_box_links_repo,
        alone_and_back,
        true
    );
    checks!(
        given_the_mac_alone_moves_and_back_and_the_box_holds_a_copy,
        alone_and_back,
        false
    );
    checks!(
        given_every_machine_goes_through_s3_and_the_box_links_repo,
        through_s3,
        true
    );
    checks!(
        given_every_machine_goes_through_s3_and_the_box_holds_a_copy,
        through_s3,
        false
    );
    checks!(
        given_s2_removes_the_mac_and_adds_it_again_and_the_box_links_repo,
        removed_and_added_again,
        true
    );
    checks!(
        given_s2_removes_the_mac_and_adds_it_again_and_the_box_holds_a_copy,
        removed_and_added_again,
        false
    );
    checks!(
        given_the_mac_leaves_sync_and_the_box_links_repo,
        leaves_sync,
        true
    );
    checks!(
        given_the_mac_leaves_sync_and_the_box_holds_a_copy,
        leaves_sync,
        false
    );
    thread_local! {
        /// Whether an ordering also removes `waiting` on the pc's first
        /// write on s2, and moves e1 into it on the mac's first write back
        /// on s1 (round 8 of #268's review), and what of that it has done.
        static PARTIAL: std::cell::Cell<(bool, bool, bool)> =
            const { std::cell::Cell::new((false, false, false)) };
    }

    /// The removal and the move [`PARTIAL`] asks for, before `text` is
    /// logged in `session` on `env`. Either may not fit, as when `waiting`
    /// went with the machines that moved together: then it does nothing.
    fn partial_before(env: &Env, session: &str, text: &str) {
        let (on, removed, moved) = PARTIAL.get();
        if !on {
            return;
        }
        if session == "p1" && text.contains("s2") && !removed {
            // p1's first checkpoint may still be open.
            env.run(&[
                "--session",
                "p1",
                "checkpoint",
                "settle",
                "c1.1",
                "--outcome",
                "none",
            ]);
            let mut args = vec!["--session", "p1"];
            args.extend_from_slice(REMOVE_WAITING);
            data(env, &args);
            PARTIAL.set((on, true, moved));
        }
        if session == "s1" && text.contains("back on s1") && !moved {
            for (status, step) in [("doing", "Do it"), ("waiting", "Wait")] {
                env.run(&[
                    "--session",
                    "s1",
                    "entry",
                    "status",
                    "e1",
                    status,
                    "--next-step",
                    step,
                    "--next-by",
                    "agent",
                ]);
            }
            PARTIAL.set((on, removed, true));
        }
    }

    /// `ordering`, the pc removing `waiting` on s2 and the mac moving e1
    /// into it back on s1.
    pub fn with_a_removal(ordering: fn(bool) -> (OnS1, Logged), box_links: bool) -> (OnS1, Logged) {
        PARTIAL.set((true, false, false));
        let made = ordering(box_links);
        PARTIAL.set((false, false, false));
        made
    }

    /// Each machine redoes its conflicts, the mac moves e1 off `waiting`
    /// when it's there, and each redoes again.
    pub fn redo_around_e1_moving_off(machines: &OnS1) {
        redo_everything(machines);
        machines.mac.run(&[
            "--session",
            "s1",
            "entry",
            "status",
            "e1",
            "dropped",
            "--reason",
            "Not needed.",
        ]);
        machines.sync_all();
        redo_everything(machines);
    }

    /// Generates, for an ordering and the box's part, with the pc removing
    /// `waiting` on s2 and the mac moving e1 into it back on s1, the
    /// checks once each machine redoes around e1 moving off: no machine
    /// holds `waiting`, every machine holds every line, and every database
    /// holding `repo` holds it alike (round 8 of #268's review).
    macro_rules! removal_checks {
        ($(#[$note:meta])* $module:ident, $ordering:ident, $box_links:expr) => {
            $(#[$note])*
            mod $module {
                use super::*;

                #[test]
                fn when_each_machine_redoes_around_e1_moving_off_then_no_machine_holds_waiting() {
                    let (machines, _logged) = with_a_removal($ordering, $box_links);

                    redo_around_e1_moving_off(&machines);

                    let held = statuses_named(&machines, "waiting");
                    assert!(held.iter().all(|(_, count)| count == "0"), "{held:?}");
                }

                #[test]
                fn when_each_machine_redoes_around_e1_moving_off_then_every_machine_holds_every_line() {
                    let (machines, logged) = with_a_removal($ordering, $box_links);

                    redo_around_e1_moving_off(&machines);

                    assert_eq!(
                        missing(&machines, $box_links, &logged),
                        Vec::<String>::new()
                    );
                }

                #[test]
                fn when_each_machine_redoes_around_e1_moving_off_then_every_database_holds_repo_alike() {
                    let (machines, _logged) = with_a_removal($ordering, $box_links);

                    redo_around_e1_moving_off(&machines);

                    assert_eq!(differences(&machines), Vec::<String>::new());
                }
            }
        };
    }

    removal_checks!(
        /// Its checks that every machine holds every line and every database holds `repo` alike are guards: they pass without round 8's fixes too, while the check that no machine holds `waiting` fails without them (round 9 of #268's review, R9-M3).
        given_a_removal_and_every_machine_moving_together_and_the_box_links_repo,
        together,
        true
    );
    removal_checks!(
        /// Its checks that every machine holds every line and every database holds `repo` alike are guards: they pass without round 8's fixes too, while the check that no machine holds `waiting` fails without them (round 9 of #268's review, R9-M3).
        given_a_removal_and_every_machine_moving_together_and_the_box_holds_a_copy,
        together,
        false
    );
    removal_checks!(
        /// A guard: its three checks pass without round 8's fixes too (round 9 of #268's review, R9-M3).
        given_a_removal_and_every_machine_going_through_s3_and_the_box_links_repo,
        through_s3,
        true
    );
    removal_checks!(
        /// A guard: its three checks pass without round 8's fixes too (round 9 of #268's review, R9-M3).
        given_a_removal_and_every_machine_going_through_s3_and_the_box_holds_a_copy,
        through_s3,
        false
    );
    removal_checks!(
        /// A guard: its three checks pass without round 9's fixes too (round 10 of #268's review, R10-L1).
        given_a_removal_and_s2_removing_the_mac_and_adding_it_again_and_the_box_links_repo,
        removed_and_added_again,
        true
    );
    removal_checks!(
        /// A guard: its three checks pass without round 9's fixes too (round 10 of #268's review, R10-L1).
        given_a_removal_and_s2_removing_the_mac_and_adding_it_again_and_the_box_holds_a_copy,
        removed_and_added_again,
        false
    );
    removal_checks!(
        /// Its checks that every machine holds every line and every database holds `repo` alike are guards: they pass without round 8's fixes too, while the check that no machine holds `waiting` fails without them (round 10 of #268's review, R10-L1).
        given_a_removal_and_the_mac_leaving_sync_and_the_box_links_repo,
        leaves_sync,
        true
    );
    removal_checks!(
        /// Its checks that every machine holds every line and every database holds `repo` alike are guards: they pass without round 8's fixes too, while the check that no machine holds `waiting` fails without them (round 10 of #268's review, R10-L1).
        given_a_removal_and_the_mac_leaving_sync_and_the_box_holds_a_copy,
        leaves_sync,
        false
    );
}

/// The step the pc gives e2 on s2, for a subagent on the pc.
const PC_STEP: &str = "Run the suite on the pc";

/// Round 6 of #268's review, H-1: on s2, once s2 has removed the mac, the
/// pc gives e2 a step for a subagent that runs on the pc.
fn pc_gives_e2_a_step_on_s2() -> (OnS1, SyncService, Shares) {
    pc_gives_e2_a_step_on_s2_with(false)
}

/// [`pc_gives_e2_a_step_on_s2`], the box linking `repo` when `box_links`.
fn pc_gives_e2_a_step_on_s2_with(box_links: bool) -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        box_links,
        prepare: &pc_adds_e2,
        on_s2: &|machines, _| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "next",
                    "e2",
                    "--next-step",
                    PC_STEP,
                    "--next-by",
                    "subagent",
                    "--runs-on",
                    "pc",
                ],
            );
            machines.pc.ok(&["sync", "now"]);
        },
        ..Removal::default()
    })
}

/// Round 6 of #268's review, H-1: a redo of the pc's share carries the
/// machine e2's step runs on with the step.
mod given_the_pc_gives_e2_a_subagents_step_on_s2_after_it_removes_the_mac {
    use super::*;

    /// A guard: it passes without the fix too.
    #[test]
    fn when_the_pc_redoes_it_then_the_macs_e2_takes_the_pcs_step() {
        let (machines, _s2, shares) = pc_gives_e2_a_step_on_s2();

        pc_redoes(&machines, &shares.pc);

        assert_eq!(e2(&machines.mac, None)["next_step"], PC_STEP);
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_macs_e2_names_the_machine_its_step_runs_on() {
        let (machines, _s2, shares) = pc_gives_e2_a_step_on_s2();

        pc_redoes(&machines, &shares.pc);

        let e2 = e2(&machines.mac, None);
        assert!(!e2["runs_on"].is_null(), "{e2}");
    }

    #[test]
    fn then_the_mac_lists_the_machine_e2s_step_runs_on_in_the_pcs_share() {
        let (machines, _s2, _shares) = pc_gives_e2_a_step_on_s2();

        let listed = conflicts_listed(&machines.mac);

        assert!(
            listed[0]["share"]["changed"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|changed| changed["what"] == "e2" && changed["field"] == "runs_on"),
            "{listed:?}"
        );
    }

    /// A guard: it passes without the fixes of rounds 6 and 7 too (round 7 of #268's review, M-A).
    #[test]
    fn when_each_machine_redoes_its_conflicts_then_every_database_holds_repo_alike() {
        let (machines, _s2, _shares) = pc_gives_e2_a_step_on_s2();

        redo_everything(&machines);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }

    /// A guard: it passes without the fixes of rounds 6 and 7 too (round 7 of #268's review, M-A).
    #[test]
    fn when_the_box_links_repo_and_each_machine_redoes_its_conflicts_then_every_database_holds_repo_alike()
     {
        let (machines, _s2, _shares) = pc_gives_e2_a_step_on_s2_with(true);

        redo_everything(&machines);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }
}

/// The title the box gives the entry the pc adds on s2.
const BOX_TITLE: &str = "The box renamed it";

/// Round 6 of #268's review, H-2: the box links `repo` and moves with the
/// others. On s2, once s2 has removed the mac, the pc adds an entry, which
/// the box reads, moves into b1 and renames. The pc's share and the box's
/// each become a conflict on s1, the box's depending on the pc's entry.
fn box_takes_the_pcs_new_entry_on_s2() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        box_links: true,
        box_moves: true,
        on_s2: &|machines, _| {
            let added = data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "add",
                    "The pc's new entry",
                    "--workflow",
                    "work",
                    "--status",
                    "todo",
                ],
            );
            let id = added["entry"]["id"].as_str().unwrap().to_owned();
            machines.pc.ok(&["sync", "now"]);
            machines.bx.ok(&["sync", "now"]);
            data(
                &machines.bx,
                &[
                    "--session",
                    "b1",
                    "entry",
                    "move",
                    &id,
                    "--to-session",
                    "b1",
                    "--reason",
                    "The box takes it.",
                ],
            );
            data(
                &machines.bx,
                &[
                    "--session",
                    "b1",
                    "entry",
                    "edit",
                    &id,
                    "--title",
                    BOX_TITLE,
                ],
            );
            machines.bx.ok(&["sync", "now"]);
        },
        ..Removal::default()
    })
}

/// The titles of the entries `env` holds of `repo`.
fn entry_titles(env: &Env) -> Vec<String> {
    data(env, &["entry", "list", "--all"])["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["title"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// Round 6 of #268's review, H-2: the box's share holds the pc's new entry
/// with the box's changes, so a drop of the pc's share leaves the box's
/// redo nothing missing, and a redo of the box's before the pc's is
/// settled names the pc's to settle first.
mod given_the_box_takes_the_pcs_new_entry_on_s2_after_it_removes_the_mac {
    use super::*;

    fn pc_drops_and_box_redoes(machines: &OnS1, shares: &Shares) -> Value {
        settle_share(machines, &machines.pc, &shares.pc, "--drop");
        let id = conflict_at(&machines.s1, &shares.bx);
        let redone = envelope(
            &machines.bx,
            &[
                "sync",
                "settle",
                id.as_str().unwrap(),
                "--redo",
                "--reason",
                "Settled by the box's agent.",
            ],
        );
        machines.sync_all();
        redone
    }

    #[test]
    fn when_the_pc_drops_its_share_and_the_box_redoes_its_then_it_is_settled() {
        let (machines, _s2, shares) = box_takes_the_pcs_new_entry_on_s2();

        let redone = pc_drops_and_box_redoes(&machines, &shares);

        assert_eq!(redone["ok"], true, "{redone}");
    }

    #[test]
    fn when_the_pc_drops_its_share_and_the_box_redoes_its_then_the_mac_holds_the_boxs_title() {
        let (machines, _s2, shares) = box_takes_the_pcs_new_entry_on_s2();

        pc_drops_and_box_redoes(&machines, &shares);

        assert!(entry_titles(&machines.mac).contains(&BOX_TITLE.to_owned()));
    }

    /// A guard: it passes without the fixes of rounds 6 and 7 too (round 7 of #268's review, M-A).
    #[test]
    fn when_the_pc_drops_its_share_and_the_box_redoes_its_then_every_database_holds_repo_alike() {
        let (machines, _s2, shares) = box_takes_the_pcs_new_entry_on_s2();

        pc_drops_and_box_redoes(&machines, &shares);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }

    #[test]
    fn when_the_box_redoes_its_share_first_then_it_is_told_to_settle_the_pcs_first() {
        let (machines, _s2, shares) = box_takes_the_pcs_new_entry_on_s2();
        let id = conflict_at(&machines.s1, &shares.bx);

        let redone = envelope(
            &machines.bx,
            &[
                "sync",
                "settle",
                id.as_str().unwrap(),
                "--redo",
                "--reason",
                "Settled by the box's agent.",
            ],
        );

        let pcs = conflict_at(&machines.s1, &shares.pc);
        let message = redone["error"]["message"].as_str().unwrap_or_default();
        assert!(
            message.contains(&format!("settle {} first", pcs.as_str().unwrap())),
            "{redone}"
        );
    }

    /// A guard: it passes without the fixes of rounds 6 and 7 too (round 7 of #268's review, M-A).
    #[test]
    fn when_each_machine_redoes_its_conflicts_then_the_mac_holds_the_boxs_title() {
        let (machines, _s2, _shares) = box_takes_the_pcs_new_entry_on_s2();

        redo_everything(&machines);

        assert!(entry_titles(&machines.mac).contains(&BOX_TITLE.to_owned()));
    }

    /// A guard: it passes without the fixes of rounds 6 and 7 too (round 7 of #268's review, M-A).
    #[test]
    fn when_each_machine_redoes_its_conflicts_then_every_database_holds_repo_alike() {
        let (machines, _s2, _shares) = box_takes_the_pcs_new_entry_on_s2();

        redo_everything(&machines);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }

    /// Round 6 of #268's review, L-1: a lacked checkpoint item names the
    /// session of its checkpoint.
    #[test]
    fn then_the_mac_names_the_session_of_each_lacked_checkpoint_item() {
        let (machines, _s2, _shares) = box_takes_the_pcs_new_entry_on_s2();

        let unnamed: Vec<Value> = conflicts_listed(&machines.mac)
            .iter()
            .flat_map(|conflict| {
                conflict["share"]["lacked"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            })
            .filter(|lacked| {
                lacked["what"]
                    .as_str()
                    .is_some_and(|what| what.ends_with("of ?"))
            })
            .collect();
        assert_eq!(unnamed, Vec::<Value>::new());
    }
}

/// What `sql` reads, one value, from `env`'s own database.
fn read_one<T: rusqlite::types::FromSql>(env: &Env, sql: &str) -> T {
    rusqlite::Connection::open(env.data.join("orcnotes.db"))
        .unwrap()
        .query_row(sql, [], |row| row.get(0))
        .unwrap()
}

/// Round 6 of #268's review, M-1: on s2, once s2 has removed the mac, the
/// pc sets `repo` to count drift after 7 writes.
fn pc_sets_drift_after_on_s2() -> (OnS1, SyncService, Shares) {
    pc_sets_drift_after_on_s2_with(false)
}

/// [`pc_sets_drift_after_on_s2`], the box linking `repo` when `box_links`.
fn pc_sets_drift_after_on_s2_with(box_links: bool) -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        box_links,
        on_s2: &|machines, _| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "workspace",
                    "set",
                    "--drift-after",
                    "7",
                    "--user-said",
                    "Seven is enough.",
                ],
            );
            machines.pc.ok(&["sync", "now"]);
        },
        ..Removal::default()
    })
}

/// Round 6 of #268's review, M-1: a redo takes a setting the share changed
/// into the workspace, not only into its history.
mod given_the_pc_sets_drift_after_on_s2_after_it_removes_the_mac {
    use super::*;

    #[test]
    fn when_the_pc_redoes_it_then_the_macs_repo_counts_drift_after_7() {
        let (machines, _s2, shares) = pc_sets_drift_after_on_s2();

        pc_redoes(&machines, &shares.pc);

        let drift_after: Option<i64> = read_one(
            &machines.mac,
            "SELECT drift_after FROM workspaces WHERE name = 'repo'",
        );
        assert_eq!(drift_after, Some(7));
    }

    #[test]
    fn then_the_mac_lists_drift_after_in_the_pcs_share() {
        let (machines, _s2, _shares) = pc_sets_drift_after_on_s2();

        let listed = conflicts_listed(&machines.mac);

        assert!(
            listed[0]["share"]["changed"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|changed| changed["field"] == "drift_after" && changed["share"] == 7),
            "{listed:?}"
        );
    }

    /// A guard: it passes without the fixes of rounds 6 and 7 too (round 7 of #268's review, M-A).
    #[test]
    fn when_each_machine_redoes_its_conflicts_then_every_database_holds_repo_alike() {
        let (machines, _s2, _shares) = pc_sets_drift_after_on_s2();

        redo_everything(&machines);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }

    /// A guard: it passes without the fixes of rounds 6 and 7 too (round 7 of #268's review, M-A).
    #[test]
    fn when_the_box_links_repo_and_each_machine_redoes_its_conflicts_then_every_database_holds_repo_alike()
     {
        let (machines, _s2, _shares) = pc_sets_drift_after_on_s2_with(true);

        redo_everything(&machines);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }
}

/// The name the mac gives `repo` on s2.
const RENAMED: &str = "repo-renamed";

/// Round 6 of #268's review, M-1: only the owning machine renames a
/// workspace, so here the mac's share is the later one. The mac and the pc
/// move to s2. The mac, unable to reach s2, renames `repo`, and s2 removes
/// it before the rename reaches s2; the pc reads the removal. The pc moves
/// back to s1, sharing `repo` there first. The mac leaves sync and connects
/// to s1 again as a new machine, letting the rename's send to s2 go as the
/// user chose, and shares `repo`, rename and all. The mac's share on s1.
fn mac_renames_repo_after_the_pc_returns() -> (OnS1, String) {
    mac_renames_repo_after_the_pc_returns_with(false)
}

/// [`mac_renames_repo_after_the_pc_returns`], the box linking `repo` when
/// `box_links`.
fn mac_renames_repo_after_the_pc_returns_with(box_links: bool) -> (OnS1, String) {
    let machines = on_s1(box_links);
    let s2 = SyncService::start();
    let mac_on_s2 = move_to(&machines.mac, &s2, "mac");
    machines.mac.ok(&["sync", "now"]);
    move_to(&machines.pc, &s2, "pc");
    for env in [&machines.pc, &machines.mac, &machines.pc] {
        env.ok(&["sync", "now"]);
    }
    let gid = repo_gid_of(&machines.mac);
    go_offline(&machines.mac);
    data(
        &machines.mac,
        &[
            "--session",
            "s1",
            "workspace",
            "rename",
            RENAMED,
            "--reason",
            "A clearer name.",
        ],
    );
    s2.remove(&mac_on_s2);
    machines.pc.ok(&["sync", "now"]);
    move_to(&machines.pc, &machines.s1, "pc2");
    machines.pc.ok(&["sync", "now"]);
    go_online(&machines.mac);
    machines.mac.ok(&["sync", "status"]);
    machines
        .mac
        .ok(&["sync", "disconnect", "--reason", "Removed from s2."]);
    let (mac_on_s1, token) = machines.s1.add_machine("mac2");
    let mut args = connect_args(&machines.s1, &token);
    args.push("--abandon-unsent".to_owned());
    let run = run_at_terminal(
        &machines.mac,
        &machines.mac.repo,
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
        format!("{RENAMED}\n").as_bytes(),
        Stdout::Terminal,
    );
    assert_eq!(run.code, 0, "the person's connect failed: {run:?}");
    machines.mac.ok(&["sync", "now"]);
    machines.sync_all();
    machines.sync_all();
    let share = sent(&machines.s1, &mac_on_s1, "workspace.snapshot", &gid)
        .last()
        .map(|envelope| envelope["op"].as_str().unwrap().to_owned())
        .unwrap_or_default();
    (machines, share)
}

/// The global ID of the first workspace `env` holds, whatever its name.
fn repo_gid_of(env: &Env) -> String {
    read_one(env, "SELECT gid FROM workspaces ORDER BY id LIMIT 1")
}

/// Redoes the mac's share `share` on s1, then syncs every machine.
fn mac_redoes(machines: &OnS1, share: &str) -> Value {
    let id = conflict_at(&machines.s1, share);
    let redone = envelope(
        &machines.mac,
        &[
            "sync",
            "settle",
            id.as_str().unwrap(),
            "--redo",
            "--reason",
            "Settled by the mac's agent.",
        ],
    );
    machines.sync_all();
    redone
}

/// Round 6 of #268's review, M-1: a redo takes a rename the share holds,
/// keeping the former name's pointer.
mod given_the_mac_renames_repo_on_s2_after_the_pc_returns_to_s1 {
    use super::*;

    #[test]
    fn when_the_mac_redoes_its_share_then_the_pcs_workspace_takes_the_new_name() {
        let (machines, share) = mac_renames_repo_after_the_pc_returns();

        mac_redoes(&machines, &share);

        let name: String = read_one(
            &machines.pc,
            &format!(
                "SELECT name FROM workspaces WHERE gid = '{}'",
                repo_gid_of(&machines.mac)
            ),
        );
        assert_eq!(name, RENAMED);
    }

    #[test]
    fn when_the_mac_redoes_its_share_then_the_former_name_is_refused_as_renamed_on_the_pc() {
        let (machines, share) = mac_renames_repo_after_the_pc_returns();
        mac_redoes(&machines, &share);

        let all = ["--json", "--workspace", "repo", "entry", "list"];
        let listed = machines
            .pc
            .run_with(&machines.pc.outside(), &all, &[])
            .json();

        assert_eq!(listed["error"]["code"], "WORKSPACE_RENAMED", "{listed}");
    }

    #[test]
    fn then_the_pc_lists_the_name_in_the_macs_share() {
        let (machines, _share) = mac_renames_repo_after_the_pc_returns();

        let listed = conflicts_listed(&machines.pc);

        assert!(
            listed.iter().any(|conflict| conflict["share"]["changed"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|changed| changed["field"] == "name" && changed["share"] == RENAMED)),
            "{listed:?}"
        );
    }

    /// A guard: it passes without the fixes of rounds 6 and 7 too (round 7 of #268's review, M-A).
    #[test]
    fn when_each_machine_redoes_its_conflicts_then_every_database_holds_repo_alike() {
        let (machines, _share) = mac_renames_repo_after_the_pc_returns();

        redo_everything(&machines);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }

    /// A guard: it passes without the fixes of rounds 6 and 7 too (round 7 of #268's review, M-A).
    #[test]
    fn when_the_box_links_repo_and_each_machine_redoes_its_conflicts_then_every_database_holds_repo_alike()
     {
        let (machines, _share) = mac_renames_repo_after_the_pc_returns_with(true);

        redo_everything(&machines);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }
}

/// Round 6 of #268's review, L-2: a redo never moves an entry's
/// `updated_at` back.
mod given_both_change_e2_and_the_pc_redoes_its_share {
    use super::*;

    #[test]
    fn then_the_macs_e2_was_updated_no_earlier_than_before_the_redo() {
        let (machines, _s2, shares) = both_change_e2();
        let sql = "SELECT updated_at FROM entries WHERE number = 2";
        let before: String = read_one(&machines.mac, sql);

        pc_redoes(&machines, &shares.pc);

        let after: String = read_one(&machines.mac, sql);
        assert!(after >= before, "{after} < {before}");
    }
}

/// Round 6 of #268's review, L-3: the pc adds e12 on s1; on s2, once s2 has
/// removed the mac, it renames e2 and parks e12 until e2 finishes; back on
/// s1 the mac renames e2 too, so the redo numbers the pc's versions of e2
/// after the mac's.
fn pc_parks_an_entry_on_e2_on_s2() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        prepare: &|machines| {
            pc_adds_e2(machines);
            let added = data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "add",
                    "Wait for the tests",
                    "--workflow",
                    "work",
                    "--status",
                    "todo",
                ],
            );
            assert_eq!(added["entry"]["id"], "e12", "{added}");
        },
        on_s2: &|machines, _| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "edit",
                    "e2",
                    "--title",
                    PC_TITLE,
                ],
            );
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "next",
                    "e12",
                    "--next-step",
                    "Run it once e2 is done",
                    "--next-by",
                    "agent",
                    "--wake-on",
                    "e2",
                    "--reason",
                    "It needs the tests.",
                ],
            );
            machines.pc.ok(&["sync", "now"]);
        },
        after_return: &|machines| {
            data(
                &machines.mac,
                &[
                    "--session",
                    "s1",
                    "entry",
                    "move",
                    "e2",
                    "--to-session",
                    "s1",
                    "--reason",
                    "The mac takes it over.",
                ],
            );
            data(
                &machines.mac,
                &[
                    "--session",
                    "s1",
                    "entry",
                    "edit",
                    "e2",
                    "--title",
                    "The mac's title",
                ],
            );
        },
        ..Removal::default()
    })
}

/// Round 6 of #268's review, L-3: the version a parked entry waits past
/// follows the renumbering of the entry it waits on.
mod given_the_pc_parks_e12_on_e2_while_both_change_e2 {
    use super::*;

    #[test]
    fn when_the_pc_redoes_it_then_the_macs_e12_waits_past_the_pcs_version_of_e2() {
        let (machines, _s2, shares) = pc_parks_an_entry_on_e2_on_s2();

        pc_redoes(&machines, &shares.pc);

        let snapshot: String = read_one(
            &machines.mac,
            "SELECT v.snapshot FROM entries w
               JOIN entry_versions v ON v.entry_id = w.wake_on_id AND v.version = w.wake_on_version
              WHERE w.number = 12",
        );
        assert!(snapshot.contains(PC_TITLE), "{snapshot}");
    }
}

/// Round 6 of #268's review, L-4: the H1 scenario, and then, back on s1,
/// the pc settles the same item again, otherwise.
fn pc_settles_twice() -> (OnS1, SyncService, Shares) {
    let item = std::cell::RefCell::new(String::new());
    after_s2_removes_the_mac(Removal {
        prepare: &|machines| {
            pc_adds_e2(machines);
            let opened = data(&machines.pc, &["--session", "p1", "checkpoint", "run"]);
            *item.borrow_mut() = opened["checkpoint"]["items"][0]["id"]
                .as_str()
                .unwrap_or_else(|| panic!("{opened}"))
                .to_owned();
        },
        on_s2: &|machines, _| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "checkpoint",
                    "settle",
                    &item.borrow(),
                    "--outcome",
                    "still-open",
                    "--note",
                    "Not run yet.",
                ],
            );
            machines.pc.ok(&["sync", "now"]);
        },
        after_return: &|machines| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "checkpoint",
                    "settle",
                    &item.borrow(),
                    "--outcome",
                    "still-open",
                    "--note",
                    "Still not run.",
                ],
            );
        },
        ..Removal::default()
    })
}

/// Round 6 of #268's review, L-4: an item both sides settled otherwise is
/// a clash, listed before the redo and after it.
mod given_the_pc_settles_an_item_on_s2_and_again_back_on_s1 {
    use super::*;

    fn clashes(env: &Env) -> Vec<Value> {
        conflicts_listed_all(env)
            .iter()
            .flat_map(|conflict| {
                conflict["share"]["changed"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            })
            .filter(|changed| changed["clash"] == true && changed["field"] == "note")
            .collect()
    }

    #[test]
    fn then_the_mac_lists_the_items_note_as_a_clash() {
        let (machines, _s2, _shares) = pc_settles_twice();

        let found = clashes(&machines.mac);

        assert_eq!(
            found.first().map(|changed| changed["share"].clone()),
            Some(Value::from("Not run yet.")),
            "{found:?}"
        );
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_mac_still_lists_the_shares_note_as_left() {
        let (machines, _s2, shares) = pc_settles_twice();

        pc_redoes(&machines, &shares.pc);

        let found = clashes(&machines.mac);
        assert_eq!(
            found.first().map(|changed| changed["share"].clone()),
            Some(Value::from("Not run yet.")),
            "{found:?}"
        );
    }
}

/// Every conflict `env` holds, settled ones included, as `sync show <id>`
/// gives each.
fn conflicts_listed_all(env: &Env) -> Vec<Value> {
    let numbers: Vec<i64> = {
        let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
        let mut stmt = conn
            .prepare("SELECT number FROM sync_conflicts WHERE seq >= 0 ORDER BY number")
            .unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    numbers
        .into_iter()
        .map(|number| data(env, &["sync", "show", &format!("sc{number}")])["conflict"].clone())
        .collect()
}

/// Round 7 of #268's review: every kind of write a later share can hold,
/// one at a time. Given the pc makes only that write on s2 once s2 has
/// removed the mac, when every machine is back on s1, the mac's share first,
/// and the pc redoes its share, then every database holding `repo` holds
/// the write, and holds `repo` alike. For a write that changes a row in
/// place, the same again when the workspace changed the same thing back on
/// s1: the mac lists a clash, and the redo keeps the workspace's change
/// with the share's value still in view on every database. The box holds
/// `repo` in a copy here; the ordering sweep runs it linking `repo` too.
///
/// Each write kind's operation, and what it writes, is listed at the top of
/// `orcnotes_core::sync::later`. Writes no later share of `repo` can hold
/// aren't here: making, linking, locating, sharing, and deleting a
/// workspace, machines and harnesses, which aren't in a workspace, and the
/// sync operations themselves (`operation.*`, `sync.settle`). Only the
/// owning machine renames a workspace, so a rename is the mac's share, in
/// `given_the_mac_renames_repo_on_s2_after_the_pc_returns_to_s1`.
///
/// The matrix is coverage: it pins every write kind, and most of its tests
/// passed before the fix they came with, as guards. At 6db9c007, the commit
/// that added it, these were red, and the fix of round 7 turned them green
/// (round 8 of #268's review, L2):
///
/// - holds its write: `entry_link_new_entry_blocked_by_a_changed_one`,
///   `entry_next_runs_on`, `friction_policy_clear`, `friction_settle`,
///   `workflow_delete`, `workflow_status_merge`, `workflow_status_remove`,
///   `workflow_status_rename`, `workflow_status_set`,
///   `workflow_transition_remove`, and `workflow_transition_set`;
/// - lists a clash: `entry_next_runs_on`, `friction_policy_set`,
///   `workflow_status_rename`, and `workflow_status_set`;
/// - keeps the share's value in view: `entry_next_runs_on` and
///   `friction_policy_set`.
mod write_kinds {
    use super::*;

    /// Who makes a write: the pc in p1, the mac in s1, or the pc outside
    /// any session, acknowledging what a session it starts has pending.
    #[derive(Clone, Copy)]
    pub enum Who {
        Pc,
        Mac,
        PcAlone,
        /// The pc outside any session, for a `session` subcommand, which
        /// names its session itself.
        PcBare,
        /// SQL run straight on the pc's database, as time passing would
        /// leave it.
        PcSql,
    }

    /// One kind of write.
    pub struct Kind {
        /// Made on s1, after `pc_adds_e2`, every machine caught up after.
        pub prepare: &'static [(Who, &'static [&'static str])],
        /// The pc's write on s2.
        pub on_s2: &'static [(Who, &'static [&'static str])],
        /// The workspace's change of the same thing, back on s1.
        pub clash: &'static [(Who, &'static [&'static str])],
        /// What a database holds of the write, read as one text.
        pub holds: &'static str,
        /// What `holds` reads once the pc's write is there.
        pub written: &'static str,
        /// What `holds` reads once the workspace's change is there.
        pub clashed: &'static str,
        /// Where a database keeps the share's value of a clash, read as one
        /// text holding `written`; empty for `sync show <id>`.
        pub in_view: &'static str,
        /// What `in_view` holds of the share's value, when not `written`.
        pub shown: &'static str,
    }

    fn run(machines: &OnS1, who: Who, args: &[&str]) {
        let (env, session) = match who {
            Who::Pc => (&machines.pc, Some("p1")),
            Who::Mac => (&machines.mac, Some("s1")),
            Who::PcAlone | Who::PcBare => (&machines.pc, None),
            Who::PcSql => {
                machines.pc.sql(args[0]);
                return;
            }
        };
        if let ["session", "close", name, ..] = args {
            env.ack_close(name);
        }
        let mut all = Vec::new();
        if let Some(session) = session {
            all.extend_from_slice(&["--session", session]);
        }
        all.extend_from_slice(args);
        data(env, &all);
        if let (Who::PcAlone, ["session", "start", name, ..]) = (who, args) {
            env.ack_pending(name);
        }
    }

    pub fn scenario(kind: &Kind, clash: bool) -> (OnS1, SyncService, Shares) {
        after_s2_removes_the_mac(Removal {
            prepare: &|machines| {
                pc_adds_e2(machines);
                for (who, args) in kind.prepare {
                    run(machines, *who, args);
                }
            },
            on_s2: &|machines, _| {
                for (who, args) in kind.on_s2 {
                    run(machines, *who, args);
                }
                machines.pc.ok(&["sync", "now"]);
            },
            after_return: &|machines| {
                if clash {
                    for (who, args) in kind.clash {
                        run(machines, *who, args);
                    }
                }
            },
            ..Removal::default()
        })
    }

    /// What every database holding `repo` reads of `sql`, by database.
    pub fn everywhere(machines: &OnS1, sql: &str) -> Vec<(String, String)> {
        let gid = repo_gid_of(&machines.mac);
        let mut found = Vec::new();
        for (name, env) in [
            ("mac", &machines.mac),
            ("pc", &machines.pc),
            ("box", &machines.bx),
        ] {
            for database in orderings::databases_with(env, &gid) {
                let value: Option<String> = rusqlite::Connection::open(&database)
                    .unwrap()
                    .query_row(sql, [], |row| {
                        Ok(match row.get_ref(0)? {
                            rusqlite::types::ValueRef::Null => None,
                            rusqlite::types::ValueRef::Integer(n) => Some(n.to_string()),
                            rusqlite::types::ValueRef::Text(text) => {
                                Some(String::from_utf8_lossy(text).into_owned())
                            }
                            other => Some(format!("{other:?}")),
                        })
                    })
                    .unwrap_or_else(|error| panic!("{sql}: {error}"));
                found.push((
                    format!("{name}:{}", database.display()),
                    value.unwrap_or_default(),
                ));
            }
        }
        found
    }

    /// The databases whose `holds` isn't `expected`, with what they read.
    pub fn not_holding(machines: &OnS1, sql: &str, expected: &str) -> Vec<(String, String)> {
        everywhere(machines, sql)
            .into_iter()
            .filter(|(_, value)| value != expected)
            .collect()
    }

    /// The machines whose `sync show <id>` of the pc's share lists no change
    /// whose share's value holds `written`.
    pub fn out_of_view(machines: &OnS1, share: &str, written: &str) -> Vec<String> {
        let id = conflict_at(&machines.s1, share);
        let mut missing = Vec::new();
        for (name, env) in [
            ("mac", &machines.mac),
            ("pc", &machines.pc),
            ("box", &machines.bx),
        ] {
            let shown = data(env, &["sync", "show", id.as_str().unwrap()]);
            let listed = shown["conflict"]["share"]["changed"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|changed| changed["share"].to_string().contains(written));
            if !listed {
                missing.push(format!("{name}: {shown}"));
            }
        }
        missing
    }

    /// The clashes `env` lists in the conflicts it holds.
    pub fn clashes(env: &Env) -> Vec<Value> {
        conflicts_listed(env)
            .iter()
            .flat_map(|conflict| {
                conflict["share"]["changed"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            })
            .filter(|changed| changed["clash"] == true)
            .collect()
    }

    /// The tests of a write kind; with `clash`, of a write the workspace
    /// can change too.
    macro_rules! kind {
        ($name:ident, $kind:expr) => {
            mod $name {
                use super::*;

                #[test]
                fn when_the_pc_redoes_its_share_then_every_database_holds_its_write() {
                    let kind = $kind;
                    let (machines, _s2, shares) = scenario(&kind, false);

                    pc_redoes(&machines, &shares.pc);

                    assert_eq!(
                        not_holding(&machines, kind.holds, kind.written),
                        Vec::<(String, String)>::new()
                    );
                }

                /// A guard: it passes without the fixes of rounds 6 and 7 too (round 7 of #268's review, M-A).
                #[test]
                fn when_the_pc_redoes_its_share_then_every_database_holds_repo_alike() {
                    let (machines, _s2, shares) = scenario(&$kind, false);

                    pc_redoes(&machines, &shares.pc);

                    assert_eq!(orderings::differences(&machines), Vec::<String>::new());
                }
            }
        };
        ($name:ident, $kind:expr, clash) => {
            mod $name {
                use super::*;

                #[test]
                fn when_the_pc_redoes_its_share_then_every_database_holds_its_write() {
                    let kind = $kind;
                    let (machines, _s2, shares) = scenario(&kind, false);

                    pc_redoes(&machines, &shares.pc);

                    assert_eq!(
                        not_holding(&machines, kind.holds, kind.written),
                        Vec::<(String, String)>::new()
                    );
                }

                /// A guard: it passes without the fixes of rounds 6 and 7 too (round 7 of #268's review, M-A).
                #[test]
                fn when_the_pc_redoes_its_share_then_every_database_holds_repo_alike() {
                    let (machines, _s2, shares) = scenario(&$kind, false);

                    pc_redoes(&machines, &shares.pc);

                    assert_eq!(orderings::differences(&machines), Vec::<String>::new());
                }

                #[test]
                fn when_the_workspace_changed_it_too_then_the_mac_lists_a_clash() {
                    let (machines, _s2, _shares) = scenario(&$kind, true);

                    let clashes = clashes(&machines.mac);

                    assert!(!clashes.is_empty(), "{:?}", conflicts_listed(&machines.mac));
                }

                #[test]
                fn when_the_workspace_changed_it_too_and_the_pc_redoes_then_every_database_keeps_the_workspaces_change()
                 {
                    let kind = $kind;
                    let (machines, _s2, shares) = scenario(&kind, true);

                    pc_redoes(&machines, &shares.pc);

                    assert_eq!(
                        not_holding(&machines, kind.holds, kind.clashed),
                        Vec::<(String, String)>::new()
                    );
                }

                #[test]
                fn when_the_workspace_changed_it_too_and_the_pc_redoes_then_every_database_keeps_the_shares_value_in_view()
                 {
                    let kind = $kind;
                    let (machines, _s2, shares) = scenario(&kind, true);

                    pc_redoes(&machines, &shares.pc);

                    if kind.in_view.is_empty() {
                        assert_eq!(
                            out_of_view(&machines, &shares.pc, kind.written),
                            Vec::<String>::new()
                        );
                    } else {
                        let shown = if kind.shown.is_empty() {
                            kind.written
                        } else {
                            kind.shown
                        };
                        let missing: Vec<(String, String)> = everywhere(&machines, kind.in_view)
                            .into_iter()
                            .filter(|(_, value)| !value.contains(shown))
                            .collect();
                        assert_eq!(missing, Vec::<(String, String)>::new());
                    }
                }

                /// A guard: it passes without the fixes of rounds 6 and 7 too (round 7 of #268's review, M-A).
                #[test]
                fn when_the_workspace_changed_it_too_and_the_pc_redoes_then_every_database_holds_repo_alike()
                 {
                    let (machines, _s2, shares) = scenario(&$kind, true);

                    pc_redoes(&machines, &shares.pc);

                    assert_eq!(orderings::differences(&machines), Vec::<String>::new());
                }
            }
        };
    }

    use Who::{Mac, Pc, PcAlone, PcBare, PcSql};

    const NONE: &[(Who, &[&str])] = &[];

    /// What e2's versions hold, their snapshots and reasons.
    const E2_VERSIONS: &str =
        "SELECT group_concat(v.snapshot || ' ' || IFNULL(v.reason, ''), ' | ')
          FROM entry_versions v JOIN entries e ON e.id = v.entry_id WHERE e.number = 2";

    /// The entries' links, as `<number> <kind> <number>`.
    const LINKS: &str = "SELECT IFNULL(group_concat(t, ', '), '') FROM (
          SELECT a.number || ' ' || l.kind || ' ' || b.number AS t FROM links l
            JOIN entries a ON a.id = l.entry_id JOIN entries b ON b.id = l.target_id ORDER BY t)";

    const FINISH_E2: &[(Who, &[&str])] = &[
        (
            Pc,
            &[
                "entry",
                "checklist",
                "tick",
                "e2",
                "1",
                "--evidence",
                "Ran them.",
            ],
        ),
        (
            Pc,
            &[
                "entry",
                "status",
                "e2",
                "doing",
                "--next-step",
                "Finish it",
                "--next-by",
                "agent",
            ],
        ),
        (Pc, &["entry", "status", "e2", "done"]),
    ];

    kind!(
        entry_add,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "entry",
                    "add",
                    "Added on s2",
                    "--workflow",
                    "work",
                    "--status",
                    "todo"
                ]
            )],
            clash: NONE,
            holds: "SELECT IFNULL(group_concat(title), '') FROM entries WHERE title = 'Added on s2'",
            written: "Added on s2",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        entry_edit_title,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["entry", "edit", "e2", "--title", "Titled on s2"])],
            clash: &[(Pc, &["entry", "edit", "e2", "--title", "Titled back on s1"])],
            holds: "SELECT title FROM entries WHERE number = 2",
            written: "Titled on s2",
            clashed: "Titled back on s1",
            shown: "",
            in_view: E2_VERSIONS,
        },
        clash
    );

    kind!(
        entry_edit_body,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["entry", "edit", "e2", "--body", "Body on s2"])],
            clash: &[(Pc, &["entry", "edit", "e2", "--body", "Body back on s1"])],
            holds: "SELECT body FROM entries WHERE number = 2",
            written: "Body on s2",
            clashed: "Body back on s1",
            shown: "",
            in_view: E2_VERSIONS,
        },
        clash
    );

    kind!(
        entry_status,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "entry",
                    "status",
                    "e2",
                    "doing",
                    "--next-step",
                    "Doing it on s2",
                    "--next-by",
                    "agent"
                ]
            )],
            clash: &[
                (
                    Pc,
                    &[
                        "entry",
                        "checklist",
                        "waive",
                        "e2",
                        "1",
                        "--reason",
                        "Not needed."
                    ]
                ),
                (
                    Pc,
                    &[
                        "entry",
                        "status",
                        "e2",
                        "dropped",
                        "--reason",
                        "Not needed."
                    ]
                ),
            ],
            holds: "SELECT s.name FROM entries e JOIN statuses s ON s.id = e.status_id WHERE e.number = 2",
            written: "doing",
            clashed: "dropped",
            shown: "",
            in_view: E2_VERSIONS,
        },
        clash
    );

    kind!(
        entry_workflow,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &["entry", "workflow", "e2", "question", "--status", "open"]
            )],
            clash: &[(
                Pc,
                &["entry", "workflow", "e2", "check", "--status", "todo"]
            )],
            holds: "SELECT w.name FROM entries e JOIN workflows w ON w.id = e.workflow_id WHERE e.number = 2",
            written: "question",
            clashed: "check",
            shown: "",
            in_view: E2_VERSIONS,
        },
        clash
    );

    kind!(
        entry_move,
        Kind {
            prepare: &[(PcAlone, &["session", "start", "p2", "--harness", "codex"])],
            on_s2: &[(
                Pc,
                &[
                    "entry",
                    "move",
                    "e2",
                    "--to-session",
                    "p2",
                    "--reason",
                    "It goes on in p2."
                ]
            )],
            clash: &[(
                Pc,
                &[
                    "entry",
                    "move",
                    "e2",
                    "--to-session",
                    "s1",
                    "--reason",
                    "The mac takes it."
                ]
            )],
            holds: "SELECT s.name FROM entries e JOIN sessions s ON s.id = e.session_id WHERE e.number = 2",
            written: "p2",
            clashed: "s1",
            shown: "",
            in_view: E2_VERSIONS,
        },
        clash
    );

    kind!(
        entry_next,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "entry",
                    "next",
                    "e2",
                    "--next-step",
                    "Step on s2",
                    "--next-by",
                    "agent"
                ]
            )],
            clash: &[(
                Pc,
                &[
                    "entry",
                    "next",
                    "e2",
                    "--next-step",
                    "Step back on s1",
                    "--next-by",
                    "agent"
                ]
            )],
            holds: "SELECT next_step FROM entries WHERE number = 2",
            written: "Step on s2",
            clashed: "Step back on s1",
            shown: "",
            in_view: E2_VERSIONS,
        },
        clash
    );

    // H-A: only the machine the step runs on changes.
    kind!(
        entry_next_runs_on,
        Kind {
            prepare: &[(
                Pc,
                &[
                    "entry",
                    "next",
                    "e2",
                    "--next-step",
                    "Run it",
                    "--next-by",
                    "subagent",
                    "--runs-on",
                    "pc"
                ]
            )],
            on_s2: &[(
                Pc,
                &[
                    "entry",
                    "next",
                    "e2",
                    "--next-step",
                    "Run it",
                    "--next-by",
                    "subagent",
                    "--runs-on",
                    "mac"
                ]
            )],
            clash: &[(
                Pc,
                &[
                    "entry",
                    "next",
                    "e2",
                    "--next-step",
                    "Run it",
                    "--next-by",
                    "subagent",
                    "--runs-on",
                    "box"
                ]
            )],
            holds: "SELECT m.name FROM entries e JOIN machines m ON m.id = e.runs_on WHERE e.number = 2",
            written: "mac",
            clashed: "box",
            shown: "",
            in_view: E2_VERSIONS,
        },
        clash
    );

    kind!(
        entry_deadline,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["entry", "deadline", "set", "e2", "2027-01-15"])],
            clash: &[(
                Pc,
                &[
                    "entry",
                    "deadline",
                    "set",
                    "e2",
                    "2027-02-20",
                    "--reason",
                    "Later."
                ]
            )],
            holds: "SELECT substr(deadline_at, 1, 10) FROM entries WHERE number = 2",
            written: "2027-01-15",
            clashed: "2027-02-20",
            shown: "",
            in_view: E2_VERSIONS,
        },
        clash
    );

    kind!(
        entry_touch,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["entry", "touch", "e2", "--note", "Touched on s2."])],
            clash: NONE,
            holds: "SELECT count(*) FROM entry_versions WHERE reason LIKE '%Touched on s2.%'",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        entry_delete,
        Kind {
            prepare: FINISH_E2,
            on_s2: &[(Pc, &["entry", "delete", "e2", "--reason", "Shipped."])],
            clash: NONE,
            holds: "SELECT deleted_at IS NOT NULL FROM entries WHERE number = 2",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        entry_restore,
        Kind {
            prepare: &[
                (
                    Pc,
                    &[
                        "entry",
                        "checklist",
                        "tick",
                        "e2",
                        "1",
                        "--evidence",
                        "Ran them.",
                    ],
                ),
                (
                    Pc,
                    &[
                        "entry",
                        "status",
                        "e2",
                        "doing",
                        "--next-step",
                        "Finish it",
                        "--next-by",
                        "agent",
                    ],
                ),
                (Pc, &["entry", "status", "e2", "done"]),
                (Pc, &["entry", "delete", "e2", "--reason", "Shipped."]),
            ],
            on_s2: &[(Pc, &["entry", "restore", "e2", "--reason", "Still needed."])],
            clash: NONE,
            holds: "SELECT deleted_at IS NULL FROM entries WHERE number = 2",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        entry_reopen,
        Kind {
            prepare: FINISH_E2,
            on_s2: &[(
                Pc,
                &[
                    "entry",
                    "reopen",
                    "e2",
                    "--reason",
                    "Not done after all.",
                    "--next-step",
                    "Finish it again",
                    "--next-by",
                    "agent"
                ]
            )],
            clash: NONE,
            holds: "SELECT s.name FROM entries e JOIN statuses s ON s.id = e.status_id WHERE e.number = 2",
            written: "todo",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    /// A human note of the required shape, `$what` in its first section.
    macro_rules! note {
        ($what:literal) => {
            concat!(
                "## What this is\n\n",
                $what,
                "\n\n## What I need from you\n\nPick one.\n\n## Why it needs you\n\n",
                "Only you decide.\n\n## Options\n\n1. One.\n2. Two.\n\n",
                "## My recommendation\n\nOption 1.\n\n## How to answer\n\nSay which.\n"
            )
        };
    }
    const NOTE_ON_S2: &str = note!("Note on s2.");
    const NOTE_BACK_ON_S1: &str = note!("Note back on s1.");

    kind!(
        entry_human_note,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &["entry", "human-note", "set", "e2", "--text", NOTE_ON_S2]
            )],
            clash: &[(
                Pc,
                &[
                    "entry",
                    "human-note",
                    "set",
                    "e2",
                    "--text",
                    NOTE_BACK_ON_S1
                ]
            )],
            holds: "SELECT CASE WHEN human_note LIKE '%Note on s2%' THEN 'Note on s2'
                    WHEN human_note LIKE '%Note back on s1%' THEN 'Note back on s1'
                    ELSE IFNULL(human_note, '') END FROM entries WHERE number = 2",
            written: "Note on s2",
            clashed: "Note back on s1",
            shown: "",
            in_view:
                "SELECT group_concat(IFNULL(v.human_note, ''), ' | ')
                       FROM entry_versions v JOIN entries e ON e.id = v.entry_id WHERE e.number = 2",
        },
        clash
    );

    kind!(
        entry_checklist_add,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["entry", "checklist", "add", "e2", "Check on s2"])],
            clash: NONE,
            holds:
                "SELECT group_concat(text, ', ') FROM (SELECT k.text FROM entry_checklist_items k
                      JOIN entries e ON e.id = k.entry_id WHERE e.number = 2 ORDER BY k.number)",
            written: "Run the tests, Check on s2",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        entry_checklist_tick,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "entry",
                    "checklist",
                    "tick",
                    "e2",
                    "1",
                    "--evidence",
                    "Ran on s2."
                ]
            )],
            clash: &[(
                Pc,
                &[
                    "entry",
                    "checklist",
                    "waive",
                    "e2",
                    "1",
                    "--reason",
                    "Not needed."
                ]
            )],
            holds: "SELECT k.state FROM entry_checklist_items k JOIN entries e ON e.id = k.entry_id
                     WHERE e.number = 2 AND k.number = 1",
            written: "ticked",
            clashed: "waived",
            shown: "",
            in_view: E2_VERSIONS,
        },
        clash
    );

    kind!(
        entry_checklist_waive,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "entry",
                    "checklist",
                    "waive",
                    "e2",
                    "1",
                    "--reason",
                    "Not needed."
                ]
            )],
            clash: NONE,
            holds: "SELECT k.state FROM entry_checklist_items k JOIN entries e ON e.id = k.entry_id
                     WHERE e.number = 2 AND k.number = 1",
            written: "waived",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        entry_link_blocked_by,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["entry", "link", "e2", "--blocked-by", "e1"])],
            clash: NONE,
            holds: LINKS,
            written: "2 blocked_by 1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        entry_link_related_to,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["entry", "link", "e2", "--related-to", "e1"])],
            clash: NONE,
            holds: LINKS,
            written: "2 related_to 1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        entry_link_part_of,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["entry", "link", "e2", "--part-of", "e1"])],
            clash: NONE,
            holds: "SELECT IFNULL(p.number, '') FROM entries e LEFT JOIN entries p ON p.id = e.parent_id
                     WHERE e.number = 2",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    // H-B: a new entry blocked by an entry the share changed too.
    kind!(
        entry_link_new_entry_blocked_by_a_changed_one,
        Kind {
            prepare: NONE,
            on_s2: &[
                (Pc, &["entry", "edit", "e2", "--title", "Titled on s2"]),
                (
                    Pc,
                    &[
                        "entry",
                        "add",
                        "Blocked on s2",
                        "--workflow",
                        "work",
                        "--status",
                        "todo"
                    ]
                ),
                (Pc, &["entry", "link", "e12", "--blocked-by", "e2"]),
            ],
            clash: NONE,
            holds: LINKS,
            written: "12 blocked_by 2",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        entry_unlink,
        Kind {
            prepare: &[(Pc, &["entry", "link", "e2", "--blocked-by", "e1"])],
            on_s2: &[(
                Pc,
                &[
                    "entry",
                    "unlink",
                    "e2",
                    "--blocked-by",
                    "e1",
                    "--reason",
                    "Not blocked."
                ]
            )],
            clash: NONE,
            holds: LINKS,
            written: "",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        log_add,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["log", "add", "Logged on s2.", "--no-promise"])],
            clash: NONE,
            holds: "SELECT IFNULL(group_concat(text), '') FROM log_lines WHERE text = 'Logged on s2.'",
            written: "Logged on s2.",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        log_add_about_an_entry,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "log",
                    "add",
                    "e2 is under way.",
                    "--entry",
                    "e2",
                    "--no-promise"
                ]
            )],
            clash: NONE,
            holds: "SELECT group_concat(e.number) FROM log_line_entries le
                      JOIN log_lines l ON l.id = le.log_line_id JOIN entries e ON e.id = le.entry_id
                     WHERE l.text = 'e2 is under way.'",
            written: "2",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        log_add_with_a_follow_up,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "log",
                    "add",
                    "I'll check CI later.",
                    "--follow-up",
                    "Check CI",
                    "--follow-up-workflow",
                    "work",
                    "--follow-up-status",
                    "todo",
                    "--follow-up-next",
                    "Read the CI run",
                    "--follow-up-by",
                    "agent"
                ]
            )],
            clash: NONE,
            holds: "SELECT group_concat(e.title) FROM log_line_follow_ups f
                      JOIN log_lines l ON l.id = f.log_line_id JOIN entries e ON e.id = f.entry_id
                     WHERE l.text = 'I''ll check CI later.'",
            written: "Check CI",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        checkpoint_run,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["checkpoint", "run"])],
            clash: NONE,
            holds: "SELECT count(*) FROM checkpoints c JOIN sessions s ON s.id = c.session_id
                     WHERE s.name = 'p1'",
            written: "2",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        checkpoint_settle,
        Kind {
            prepare: &[(Pc, &["checkpoint", "run"])],
            on_s2: &[(
                Pc,
                &[
                    "checkpoint",
                    "settle",
                    "c2.1",
                    "--outcome",
                    "still-open",
                    "--note",
                    "Open on s2."
                ]
            )],
            clash: &[(
                Pc,
                &[
                    "checkpoint",
                    "settle",
                    "c2.1",
                    "--outcome",
                    "still-open",
                    "--note",
                    "Open back on s1."
                ]
            )],
            holds: "SELECT IFNULL(i.note, '') FROM checkpoint_items i
                      JOIN checkpoints c ON c.id = i.checkpoint_id JOIN sessions s ON s.id = c.session_id
                     WHERE s.name = 'p1' AND c.number = 2 AND i.number = 1",
            written: "Open on s2.",
            clashed: "Open back on s1.",
            shown: "",
            in_view: "",
        },
        clash
    );

    const FOG_F2: &[(Who, &[&str])] = &[(Pc, &["fog", "add", "Which DB?"])];

    kind!(
        fog_add,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["fog", "add", "Fog on s2"])],
            clash: NONE,
            holds: "SELECT IFNULL(group_concat(title), '') FROM fog_items WHERE title = 'Fog on s2'",
            written: "Fog on s2",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        fog_edit,
        Kind {
            prepare: FOG_F2,
            on_s2: &[(Pc, &["fog", "edit", "f2", "--title", "Fog on s2"])],
            clash: &[(Pc, &["fog", "edit", "f2", "--title", "Fog back on s1"])],
            holds: "SELECT title FROM fog_items WHERE number = 2",
            written: "Fog on s2",
            clashed: "Fog back on s1",
            shown: "",
            in_view:
                "SELECT group_concat(IFNULL(e.details, '') || ' ' || IFNULL(e.reason, ''), ' | ')
                       FROM fog_events e JOIN fog_items f ON f.id = e.fog_id WHERE f.number = 2",
        },
        clash
    );

    kind!(
        fog_dismiss,
        Kind {
            prepare: FOG_F2,
            on_s2: &[(Pc, &["fog", "dismiss", "f2", "--reason", "Answered on s2."])],
            clash: &[(
                Pc,
                &["fog", "dismiss", "f2", "--reason", "Answered back on s1."]
            )],
            holds: "SELECT IFNULL(resolution, '') || ': ' || IFNULL(reason, '') FROM fog_items WHERE number = 2",
            written: "dismissed: Answered on s2.",
            clashed: "dismissed: Answered back on s1.",
            shown: "Answered on s2.",
            in_view:
                "SELECT group_concat(IFNULL(e.details, '') || ' ' || IFNULL(e.reason, ''), ' | ')
                       FROM fog_events e JOIN fog_items f ON f.id = e.fog_id WHERE f.number = 2",
        },
        clash
    );

    kind!(
        fog_move,
        Kind {
            prepare: &[
                (Pc, &["fog", "add", "Which DB?"]),
                (PcAlone, &["session", "start", "p2", "--harness", "codex"]),
            ],
            on_s2: &[(
                Pc,
                &[
                    "fog",
                    "move",
                    "f2",
                    "--to-session",
                    "p2",
                    "--reason",
                    "It goes on in p2."
                ]
            )],
            clash: &[(
                Pc,
                &[
                    "fog",
                    "move",
                    "f2",
                    "--to-session",
                    "s1",
                    "--reason",
                    "The mac takes it."
                ]
            )],
            holds: "SELECT s.name FROM fog_items f JOIN sessions s ON s.id = f.session_id WHERE f.number = 2",
            written: "p2",
            clashed: "s1",
            shown: "",
            in_view:
                "SELECT group_concat(IFNULL(e.details, '') || ' ' || IFNULL(e.reason, ''), ' | ')
                       FROM fog_events e JOIN fog_items f ON f.id = e.fog_id WHERE f.number = 2",
        },
        clash
    );

    kind!(
        fog_promote,
        Kind {
            prepare: FOG_F2,
            on_s2: &[(
                Pc,
                &[
                    "fog",
                    "promote",
                    "f2",
                    "--workflow",
                    "work",
                    "--status",
                    "todo",
                    "--next-step",
                    "Pick one",
                    "--next-by",
                    "agent"
                ]
            )],
            clash: NONE,
            holds: "SELECT IFNULL(f.resolution, '') || ': ' || IFNULL(e.title, '') FROM fog_items f
                      LEFT JOIN entries e ON e.id = f.promoted_entry_id WHERE f.number = 2",
            written: "promoted: Which DB?",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        session_start,
        Kind {
            prepare: NONE,
            on_s2: &[(PcAlone, &["session", "start", "p3", "--harness", "codex"])],
            clash: NONE,
            holds: "SELECT count(*) FROM sessions WHERE name = 'p3'",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        session_keep,
        Kind {
            prepare: &[
                (Pc, &["workspace", "set", "--idle-after", "3d"]),
                (PcAlone, &["session", "start", "p2", "--harness", "codex"]),
            ],
            on_s2: &[
                (
                    PcSql,
                    &[
                        "UPDATE sessions SET last_activity_at = '2026-01-01T00:00:00.000Z' WHERE name = 'p2'"
                    ]
                ),
                (
                    PcBare,
                    &["session", "keep", "p2", "--reason", "Kept on s2."]
                ),
            ],
            clash: NONE,
            holds: "SELECT count(*) FROM session_events WHERE reason = 'Kept on s2.'",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    const P2_STARTED: &[(Who, &[&str])] =
        &[(PcAlone, &["session", "start", "p2", "--harness", "codex"])];

    kind!(
        session_close,
        Kind {
            prepare: P2_STARTED,
            on_s2: &[(PcBare, &["session", "close", "p2"])],
            clash: NONE,
            holds: "SELECT closed_at IS NOT NULL FROM sessions WHERE name = 'p2'",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        session_reopen,
        Kind {
            prepare: &[
                (PcAlone, &["session", "start", "p2", "--harness", "codex"]),
                (PcBare, &["session", "close", "p2"])
            ],
            on_s2: &[(PcBare, &["session", "reopen", "p2", "--reason", "On s2."])],
            clash: NONE,
            holds: "SELECT closed_at IS NULL FROM sessions WHERE name = 'p2'",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        session_delete,
        Kind {
            prepare: &[
                (PcAlone, &["session", "start", "p2", "--harness", "codex"]),
                (PcBare, &["session", "close", "p2"])
            ],
            on_s2: &[(
                PcBare,
                &[
                    "session",
                    "delete",
                    "p2",
                    "--user-said",
                    "Yes, delete it.",
                    "--reason",
                    "On s2."
                ]
            )],
            clash: NONE,
            holds: "SELECT deleted_at IS NOT NULL FROM sessions WHERE name = 'p2'",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        session_restore,
        Kind {
            prepare: &[
                (PcAlone, &["session", "start", "p2", "--harness", "codex"]),
                (PcBare, &["session", "close", "p2"]),
                (
                    PcBare,
                    &[
                        "session",
                        "delete",
                        "p2",
                        "--user-said",
                        "Yes, delete it.",
                        "--reason",
                        "On s2."
                    ]
                ),
            ],
            on_s2: &[(PcBare, &["session", "restore", "p2", "--reason", "On s2."])],
            clash: NONE,
            holds: "SELECT deleted_at IS NULL FROM sessions WHERE name = 'p2'",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        session_check,
        Kind {
            prepare: NONE,
            on_s2: &[
                (Pc, &["session", "check"]),
                (Pc, &["session", "check", "--have-all"]),
            ],
            clash: NONE,
            holds: "SELECT count(*) FROM session_events e JOIN sessions s ON s.id = e.session_id
                     WHERE s.name = 'p1' AND e.kind = 'context_checked'",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        workspace_set,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "workspace",
                    "set",
                    "--drift-after",
                    "7",
                    "--user-said",
                    "Seven is enough."
                ]
            )],
            clash: &[(
                Mac,
                &[
                    "workspace",
                    "set",
                    "--drift-after",
                    "9",
                    "--user-said",
                    "Nine is enough."
                ]
            )],
            holds: "SELECT drift_after FROM workspaces",
            written: "7",
            clashed: "9",
            shown: "",
            in_view: "SELECT group_concat(new_value, ' | ') FROM workspace_setting_events",
        },
        clash
    );

    kind!(
        instructions_add,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "instructions",
                    "add",
                    "Run lint first.",
                    "--layer",
                    "workspace",
                    "--cadence",
                    "close"
                ]
            )],
            clash: NONE,
            holds: "SELECT count(*) FROM instructions WHERE text = 'Run lint first.'",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    const LINT_ADDED: &[(Who, &[&str])] = &[(
        Pc,
        &[
            "instructions",
            "add",
            "Run lint first.",
            "--layer",
            "workspace",
            "--cadence",
            "close",
        ],
    )];

    kind!(
        instructions_edit,
        Kind {
            prepare: LINT_ADDED,
            on_s2: &[(
                Pc,
                &["instructions", "edit", "i2", "--text", "Run lint on s2."]
            )],
            clash: &[(
                Mac,
                &[
                    "instructions",
                    "edit",
                    "i2",
                    "--text",
                    "Run lint back on s1."
                ]
            )],
            holds: "SELECT text FROM instructions WHERE number = 2",
            written: "Run lint on s2.",
            clashed: "Run lint back on s1.",
            shown: "",
            in_view: "SELECT group_concat(IFNULL(new_text, ''), ' | ') FROM instruction_events",
        },
        clash
    );

    kind!(
        instructions_remove,
        Kind {
            prepare: LINT_ADDED,
            on_s2: &[(
                Pc,
                &[
                    "instructions",
                    "remove",
                    "i2",
                    "--reason",
                    "Lint runs itself."
                ]
            )],
            clash: NONE,
            holds: "SELECT IFNULL(removed_reason, '') FROM instructions WHERE number = 2",
            written: "Lint runs itself.",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        instructions_ack,
        Kind {
            prepare: &[(
                Pc,
                &[
                    "instructions",
                    "add",
                    "Read the plan.",
                    "--layer",
                    "workspace",
                    "--cadence",
                    "start"
                ]
            )],
            on_s2: &[(PcAlone, &["session", "start", "p3", "--harness", "codex"])],
            clash: NONE,
            holds: "SELECT count(*) FROM instruction_acks a JOIN sessions s ON s.id = a.session_id
                      JOIN instructions i ON i.id = a.instruction_id
                     WHERE s.name = 'p3' AND i.text = 'Read the plan.'",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        retro_record,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["retro", "record", "--summary", "Retro on s2.", "--entry", "e2"])],
            clash: NONE,
            holds: "SELECT r.summary || ': ' || IFNULL(group_concat(e.number), '') FROM retros r
                      LEFT JOIN retro_links l ON l.retro_id = r.id LEFT JOIN entries e ON e.id = l.entry_id
                     WHERE r.summary = 'Retro on s2.'",
            written: "Retro on s2.: 2",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        friction_add,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["friction", "add", "shell", "--key", "shell:quote"])],
            clash: NONE,
            holds:
                "SELECT count(*) FROM friction_occurrences o JOIN friction_keys k ON k.id = o.key_id
                     WHERE k.key = 'shell:quote'",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    const SHELL_THRICE: &[(Who, &[&str])] = &[
        (Pc, &["friction", "add", "shell", "--key", "shell:quote"]),
        (Pc, &["friction", "add", "shell", "--key", "shell:quote"]),
        (Pc, &["friction", "add", "shell", "--key", "shell:quote"]),
    ];

    kind!(
        friction_pending,
        Kind {
            prepare: NONE,
            on_s2: SHELL_THRICE,
            clash: NONE,
            holds: "SELECT IFNULL(s.name, '') FROM friction_keys k LEFT JOIN sessions s ON s.id = k.pending_session_id
                     WHERE k.key = 'shell:quote'",
            written: "p1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        friction_settle,
        Kind {
            prepare: SHELL_THRICE,
            on_s2: &[(
                Pc,
                &[
                    "friction",
                    "settle",
                    "shell:quote",
                    "--outcome",
                    "dismissed",
                    "--reason",
                    "A one-off."
                ]
            )],
            clash: NONE,
            holds: "SELECT IFNULL(group_concat(st.outcome), '') || ' ' || IFNULL(k.pending_session_id, 'none')
                      FROM friction_keys k LEFT JOIN friction_settlements st ON st.key_id = k.id
                     WHERE k.key = 'shell:quote'",
            written: "dismissed none",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        friction_policy_set,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "friction",
                    "policy",
                    "set",
                    "shell",
                    "fix",
                    "--scope",
                    "workspace",
                    "--user-said",
                    "Fix them."
                ]
            )],
            clash: &[(
                Mac,
                &[
                    "friction",
                    "policy",
                    "set",
                    "shell",
                    "instruct",
                    "--scope",
                    "workspace",
                    "--user-said",
                    "Write an instruction."
                ]
            )],
            holds: "SELECT IFNULL(group_concat(mode), '') FROM friction_policies
                     WHERE scope = 'workspace' AND kind = 'shell'",
            written: "fix",
            clashed: "instruct",
            shown: "",
            in_view: "SELECT group_concat(IFNULL(new_mode, ''), ' | ') FROM friction_policy_events",
        },
        clash
    );

    kind!(
        friction_policy_clear,
        Kind {
            prepare: &[(
                Pc,
                &[
                    "friction",
                    "policy",
                    "set",
                    "shell",
                    "fix",
                    "--scope",
                    "workspace",
                    "--user-said",
                    "Fix them."
                ]
            )],
            on_s2: &[(
                Pc,
                &[
                    "friction",
                    "policy",
                    "clear",
                    "shell",
                    "--scope",
                    "workspace",
                    "--user-said",
                    "Back to the default."
                ]
            )],
            clash: NONE,
            holds: "SELECT count(*) FROM friction_policies WHERE scope = 'workspace' AND kind = 'shell'",
            written: "0",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        workflow_create,
        Kind {
            prepare: NONE,
            on_s2: &[(Pc, &["workflow", "create", "w2"])],
            clash: NONE,
            holds: "SELECT count(*) FROM workflows WHERE name = 'w2'",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    const W2_CREATED: &[(Who, &[&str])] = &[(Pc, &["workflow", "create", "w2"])];

    kind!(
        workflow_rename,
        Kind {
            prepare: W2_CREATED,
            on_s2: &[(Pc, &["workflow", "rename", "w2", "w3"])],
            clash: &[(Mac, &["workflow", "rename", "w2", "w4"])],
            holds: "SELECT IFNULL(group_concat(name), '') FROM workflows WHERE name IN ('w2', 'w3', 'w4')",
            written: "w3",
            clashed: "w4",
            shown: "",
            in_view:
                "SELECT group_concat(IFNULL(change, '') || ' ' || IFNULL(workflow_name, ''), ' | ')
                       FROM workflow_changes",
        },
        clash
    );

    kind!(
        workflow_delete,
        Kind {
            prepare: W2_CREATED,
            on_s2: &[(Pc, &["workflow", "delete", "w2"])],
            clash: NONE,
            holds: "SELECT count(*) FROM workflows WHERE name = 'w2'",
            written: "0",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    /// The `work` workflow's statuses, in order.
    const WORK_STATUSES: &str =
        "SELECT group_concat(name, ', ') FROM (SELECT s.name FROM statuses s
          JOIN workflows w ON w.id = s.workflow_id WHERE w.name = 'work' ORDER BY s.position)";

    kind!(
        workflow_status_add,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "workflow", "status", "add", "work", "parked", "--group", "waiting"
                ]
            )],
            clash: NONE,
            holds: "SELECT count(*) FROM statuses s JOIN workflows w ON w.id = s.workflow_id
                     WHERE w.name = 'work' AND s.name = 'parked'",
            written: "1",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        workflow_status_rename,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &["workflow", "status", "rename", "work", "waiting", "held"]
            )],
            clash: &[(
                Mac,
                &["workflow", "status", "rename", "work", "waiting", "stalled"]
            )],
            holds: WORK_STATUSES,
            written: "todo, doing, held, needs-human, done, dropped",
            clashed: "todo, doing, stalled, needs-human, done, dropped",
            shown: "\"to\":\"held\"",
            in_view: "SELECT group_concat(IFNULL(change, ''), ' | ') FROM workflow_changes",
        },
        clash
    );

    kind!(
        workflow_status_set,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &["workflow", "status", "set", "work", "waiting", "--check-within", "2d"]
            )],
            clash: &[(
                Mac,
                &["workflow", "status", "set", "work", "waiting", "--check-within", "5d"]
            )],
            holds: "SELECT IFNULL(s.check_within_secs, '') FROM statuses s JOIN workflows w ON w.id = s.workflow_id
                     WHERE w.name = 'work' AND s.name = 'waiting'",
            written: "172800",
            clashed: "432000",
            shown: "\"check_within\":\"2d\"",
            in_view: "SELECT group_concat(IFNULL(change, ''), ' | ') FROM workflow_changes",
        },
        clash
    );

    kind!(
        workflow_status_remove,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "workflow",
                    "status",
                    "remove",
                    "work",
                    "waiting",
                    "--move-to",
                    "doing",
                    "--reason",
                    "Unused."
                ]
            )],
            clash: NONE,
            holds: WORK_STATUSES,
            written: "todo, doing, needs-human, done, dropped",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        workflow_status_merge,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "workflow", "status", "merge", "work", "waiting", "--into", "doing",
                    "--reason", "Simpler."
                ]
            )],
            clash: NONE,
            holds: WORK_STATUSES,
            written: "todo, doing, needs-human, done, dropped",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    /// The `work` workflow's transitions from todo.
    const FROM_TODO: &str = "SELECT IFNULL(group_concat(t, ', '), '') FROM (
          SELECT b.name || IIF(t.requires_reason, ' (reason)', '') AS t FROM transitions t
            JOIN workflows w ON w.id = t.workflow_id JOIN statuses a ON a.id = t.from_status_id
            JOIN statuses b ON b.id = t.to_status_id
           WHERE w.name = 'work' AND a.name = 'todo' ORDER BY t)";

    kind!(
        workflow_transition_add,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "workflow",
                    "transition",
                    "add",
                    "work",
                    "--from",
                    "todo",
                    "--to",
                    "waiting"
                ]
            )],
            clash: NONE,
            holds: FROM_TODO,
            written: "doing, waiting",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        workflow_transition_set,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "workflow",
                    "transition",
                    "set",
                    "work",
                    "--from",
                    "todo",
                    "--to",
                    "doing",
                    "--requires-reason"
                ]
            )],
            clash: NONE,
            holds: FROM_TODO,
            written: "doing (reason)",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );

    kind!(
        workflow_transition_remove,
        Kind {
            prepare: NONE,
            on_s2: &[(
                Pc,
                &[
                    "workflow",
                    "transition",
                    "remove",
                    "work",
                    "--from",
                    "todo",
                    "--to",
                    "doing"
                ]
            )],
            clash: NONE,
            holds: FROM_TODO,
            written: "",
            clashed: "",
            shown: "",
            in_view: "",
        }
    );
}

/// Round 7 of #268's review, H-1 across a remove and re-add: on s2, once s2
/// has removed the mac, the pc gives e2 a step for a subagent that runs on
/// the mac, which comes back to s1 as a new machine.
fn pc_gives_e2_a_step_on_the_mac_on_s2(box_links: bool) -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        box_links,
        prepare: &pc_adds_e2,
        on_s2: &|machines, _| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "next",
                    "e2",
                    "--next-step",
                    "Run the suite on the mac",
                    "--next-by",
                    "subagent",
                    "--runs-on",
                    "mac",
                ],
            );
            machines.pc.ok(&["sync", "now"]);
        },
        ..Removal::default()
    })
}

/// Round 7 of #268's review, H-1 across a remove and re-add: every machine
/// names the same machine for e2's step once the pc redoes its share.
mod given_the_pc_gives_e2_a_step_on_the_removed_mac_on_s2 {
    use super::*;

    /// The machine each database holding `repo` names for e2's step, by
    /// its global ID.
    fn runs_on_everywhere(machines: &OnS1) -> Vec<String> {
        write_kinds::everywhere(
            machines,
            "SELECT IFNULL((SELECT m.gid FROM machines m WHERE m.id = e.runs_on), 'none')
               FROM entries e WHERE e.number = 2",
        )
        .into_iter()
        .map(|(_, gid)| gid)
        .collect()
    }

    /// A guard: it passes without round 7's fixes too.
    #[test]
    fn when_the_pc_redoes_it_then_every_machine_names_the_same_machine_for_e2s_step() {
        let (machines, _s2, shares) = pc_gives_e2_a_step_on_the_mac_on_s2(false);

        pc_redoes(&machines, &shares.pc);

        let named = runs_on_everywhere(&machines);
        assert!(named.iter().all(|gid| *gid == named[0]), "{named:?}");
    }

    /// A guard: it passes without round 7's fixes too.
    #[test]
    fn when_the_box_links_repo_and_the_pc_redoes_it_then_every_machine_names_the_same_machine_for_e2s_step()
     {
        let (machines, _s2, shares) = pc_gives_e2_a_step_on_the_mac_on_s2(true);

        pc_redoes(&machines, &shares.pc);

        let named = runs_on_everywhere(&machines);
        assert!(named.iter().all(|gid| *gid == named[0]), "{named:?}");
    }
}

/// Round 7 of #268's review, H-C: on s1 the box adds its own entry. On s2,
/// once s2 has removed the mac, the pc adds an entry, which the box reads,
/// and the box blocks its entry on the pc's. All three return to s1, the
/// mac's share first; the pc's share, then the box's, become conflicts. The
/// box links `repo`, so it writes there.
fn box_blocks_its_entry_on_the_pcs_on_s2() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        box_links: true,
        box_moves: true,
        prepare: &|machines| {
            let added = data(
                &machines.bx,
                &[
                    "--session",
                    "b1",
                    "entry",
                    "add",
                    "The box's entry",
                    "--workflow",
                    "work",
                    "--status",
                    "todo",
                ],
            );
            assert_eq!(added["entry"]["id"], "e3", "{added}");
        },
        on_s2: &|machines, _| {
            let added = data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "add",
                    "The pc's entry",
                    "--workflow",
                    "work",
                    "--status",
                    "todo",
                ],
            );
            assert_eq!(added["entry"]["id"], "e12", "{added}");
            machines.pc.ok(&["sync", "now"]);
            machines.bx.ok(&["sync", "now"]);
            data(
                &machines.bx,
                &[
                    "--session",
                    "b1",
                    "checkpoint",
                    "settle",
                    "c1.1",
                    "--outcome",
                    "none",
                ],
            );
            data(
                &machines.bx,
                &[
                    "--session",
                    "b1",
                    "entry",
                    "link",
                    "e3",
                    "--blocked-by",
                    "e12",
                    "--reason",
                    "Needs the pc's entry.",
                ],
            );
            machines.bx.ok(&["sync", "now"]);
        },
        ..Removal::default()
    })
}

/// The links `env` holds, each as "<entry> <kind> <target>".
fn links_held(env: &Env) -> Vec<String> {
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT 'e' || a.number || ' ' || l.kind || ' e' || b.number FROM links l
               JOIN entries a ON a.id = l.entry_id JOIN entries b ON b.id = l.target_id
              ORDER BY 1",
        )
        .unwrap();
    stmt.query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// Settles the conflict of the share `s1_share` on `on`, `how`, and syncs
/// every machine: the settle's whole envelope.
fn settle_share_envelope(machines: &OnS1, on: &Env, s1_share: &str, how: &str) -> Value {
    let id = conflict_at(&machines.s1, s1_share);
    let settled = envelope(
        on,
        &[
            "sync",
            "settle",
            id.as_str().unwrap(),
            how,
            "--reason",
            "Settled by an agent.",
        ],
    );
    machines.sync_all();
    settled
}

/// The row of the box's share `sync show` on `env` lists as lacked for its
/// link.
fn lacked_link(machines: &OnS1, env: &Env, s1_share: &str) -> Value {
    let id = conflict_at(&machines.s1, s1_share);
    let shown = data(env, &["sync", "show", id.as_str().unwrap()]);
    shown["conflict"]["share"]["lacked"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|row| row["table"] == "links")
        .cloned()
        .unwrap_or(Value::Null)
}

/// Round 7 of #268's review, H-C and L-A: a redo whose link names an entry
/// only an unsettled earlier share holds waits for it, and a link left by a
/// redo keeps its conflict open, named row by row.
mod given_the_box_blocks_its_entry_on_the_pcs_new_entry_on_s2 {
    use super::*;

    #[test]
    fn when_the_box_redoes_before_the_pc_then_the_redo_is_refused_naming_the_pcs_conflict() {
        let (machines, _s2, shares) = box_blocks_its_entry_on_the_pcs_on_s2();
        let pcs = conflict_at(&machines.s1, &shares.pc);

        let refused = settle_share_envelope(&machines, &machines.bx, &shares.bx, "--redo");

        let message = refused["error"]["message"].as_str().unwrap_or_default();
        assert!(
            message.contains(&format!("settle {} first", pcs.as_str().unwrap())),
            "{refused}"
        );
    }

    #[test]
    fn when_the_box_redoes_before_the_pc_and_again_after_it_then_every_machine_holds_the_link() {
        let (machines, _s2, shares) = box_blocks_its_entry_on_the_pcs_on_s2();
        settle_share_envelope(&machines, &machines.bx, &shares.bx, "--redo");

        settle_share(&machines, &machines.pc, &shares.pc, "--redo");
        settle_share(&machines, &machines.bx, &shares.bx, "--redo");

        let held: Vec<_> = [&machines.mac, &machines.pc, &machines.bx]
            .iter()
            .map(|env| links_held(env))
            .collect();
        assert_eq!(held, vec![vec!["e3 blocked_by e12".to_owned()]; 3]);
    }

    #[test]
    fn then_the_mac_shows_the_boxs_link_waiting_on_the_pcs_entry_in_the_pcs_conflict() {
        let (machines, _s2, shares) = box_blocks_its_entry_on_the_pcs_on_s2();
        let pcs = conflict_at(&machines.s1, &shares.pc);

        let link = lacked_link(&machines, &machines.mac, &shares.bx);

        assert_eq!(
            link["needs"],
            serde_json::json!([{"what": "e12", "held_by": pcs}]),
            "{link}"
        );
    }

    #[test]
    fn then_the_mac_names_the_boxs_link_by_its_entries() {
        let (machines, _s2, shares) = box_blocks_its_entry_on_the_pcs_on_s2();

        let link = lacked_link(&machines, &machines.mac, &shares.bx);

        assert_eq!(link["what"], "e3 blocked by e12", "{link}");
    }

    /// A guard: it passes without the fix too, the box's share bringing
    /// the pc's entry itself once the pc's share is dropped (round 6, H-2).
    #[test]
    fn when_the_pc_drops_its_share_and_the_box_redoes_then_every_machine_holds_the_link() {
        let (machines, _s2, shares) = box_blocks_its_entry_on_the_pcs_on_s2();
        settle_share(&machines, &machines.pc, &shares.pc, "--drop");

        settle_share(&machines, &machines.bx, &shares.bx, "--redo");

        let held: Vec<_> = [&machines.mac, &machines.pc, &machines.bx]
            .iter()
            .map(|env| links_held(env))
            .collect();
        assert_eq!(held, vec![vec!["e3 blocked_by e12".to_owned()]; 3]);
    }
}

/// The title of the entry the pc adds in `waiting` on s2.
const WAITS_ON_S2: &str = "Waits on s2";

/// Round 7 of #268's review, H-C: on s2, once s2 has removed the mac, the
/// pc adds an entry in `waiting`; back on s1, with every machine returned,
/// the mac removes `waiting`, so the pc's entry names a status the
/// workspace removed.
fn pc_adds_an_entry_in_a_status_the_mac_removes() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        on_s2: &|machines, _| {
            let added = data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "add",
                    WAITS_ON_S2,
                    "--workflow",
                    "work",
                    "--status",
                    "waiting",
                ],
            );
            assert_eq!(added["entry"]["id"], "e2", "{added}");
            machines.pc.ok(&["sync", "now"]);
        },
        after_return: &|machines| {
            data(
                &machines.mac,
                &[
                    "--session",
                    "s1",
                    "workflow",
                    "status",
                    "remove",
                    "work",
                    "waiting",
                    "--move-to",
                    "doing",
                    "--reason",
                    "Unused.",
                ],
            );
        },
        ..Removal::default()
    })
}

/// Round 7 of #268's review, H-C, and round 8, H3: a redo writes an entry
/// in a status the workspace removed where the workspace's removal moved
/// that status's entries.
mod given_the_pc_adds_an_entry_in_a_status_the_mac_removes_back_on_s1 {
    use super::*;

    #[test]
    fn when_the_pc_redoes_its_share_then_every_machine_holds_its_entry_in_doing() {
        let (machines, _s2, shares) = pc_adds_an_entry_in_a_status_the_mac_removes();

        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");

        let statuses = write_kinds::everywhere(
            &machines,
            "SELECT IFNULL(group_concat(s.name), 'none') FROM entries e
               JOIN statuses s ON s.id = e.status_id WHERE e.title = 'Waits on s2'",
        );
        assert!(
            statuses.iter().all(|(_, status)| status == "doing"),
            "{statuses:?}"
        );
    }

    #[test]
    fn when_the_pc_redoes_its_share_then_its_conflict_is_settled_on_every_machine() {
        let (machines, _s2, shares) = pc_adds_an_entry_in_a_status_the_mac_removes();

        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");

        assert_eq!(
            settled_everywhere(&machines, &shares.pc),
            vec![Value::from("redo"); 3]
        );
    }
}

/// Round 7 of #268's review, L-B: the owning machine's share holds its own
/// sessions without a machine; `sync show` reads that as the writer's.
mod given_the_mac_renames_repo_on_s2_after_the_pc_returns_to_s1_and_shows_its_share {
    use super::*;

    #[test]
    fn then_the_pc_lists_no_change_to_a_sessions_machine() {
        let (machines, _share) = mac_renames_repo_after_the_pc_returns();

        let listed = conflicts_listed(&machines.pc);

        let machine_changes: Vec<_> = listed
            .iter()
            .flat_map(|conflict| {
                conflict["share"]["changed"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            })
            .filter(|changed| changed["field"] == "machine_id")
            .collect();
        assert_eq!(machine_changes, Vec::<Value>::new());
    }
}

/// Issue #291: e1 is in `waiting` when the pc removes that status on s2. Back
/// on s1 the pc redoes its share, which takes `waiting` away and moves e1 to
/// `doing`, and before that reaches s1 the mac logs a line, which the pc
/// rewinds its redo beneath.
mod given_the_mac_logs_a_line_before_the_pcs_redo_of_a_removed_status_is_numbered {
    use super::*;

    const FIRST: &str = "Before the redo is numbered.";

    fn act() -> (OnS1, Shares) {
        let (machines, _s2, shares) = after_s2_removes_the_mac(Removal {
            prepare: &mac_moves_e1_to_waiting,
            on_s2: &|machines, _| {
                let mut args = vec!["--session", "p1"];
                args.extend_from_slice(REMOVE_WAITING);
                data(&machines.pc, &args);
                machines.pc.ok(&["sync", "now"]);
            },
            ..Removal::default()
        });
        machines.mac.write(&["log", "add", FIRST, "--no-promise"]);
        settle_share(&machines, &machines.pc, &shares.pc, "--redo");
        (machines, shares)
    }

    #[test]
    fn then_the_pc_still_takes_writes_to_the_workspace() {
        let (machines, _) = act();

        let written = envelope(
            &machines.pc,
            &["--session", "p1", "log", "add", "Later.", "--no-promise"],
        );

        assert_eq!(written["ok"], true, "{written}");
    }

    #[test]
    fn then_its_conflict_is_settled_on_every_machine() {
        let (machines, shares) = act();

        assert_eq!(
            settled_everywhere(&machines, &shares.pc),
            vec![Value::from("redo"); 3]
        );
    }

    #[test]
    fn then_every_machine_holds_the_line_and_e1_in_doing() {
        let (machines, _) = act();

        let held = write_kinds::everywhere(
            &machines,
            &format!(
                "SELECT s.name || ' ' || (SELECT COUNT(*) FROM log_lines WHERE text = '{FIRST}')
                   FROM entries e JOIN statuses s ON s.id = e.status_id
                   JOIN workspaces w ON w.id = e.workspace_id
                  WHERE e.number = 1 AND w.name = 'repo'"
            ),
        );
        assert!(held.iter().all(|(_, held)| held == "doing 1"), "{held:?}");
    }

    /// The redo holds the removed status under a name of its own until it
    /// deletes it.
    #[test]
    fn then_no_machine_holds_the_name_the_redo_gave_the_status_meanwhile() {
        let (machines, _) = act();

        let mut held = Vec::new();
        for env in [&machines.mac, &machines.pc, &machines.bx] {
            for database in orderings::databases_with(env, &repo_gid_of(&machines.mac)) {
                held.extend(texts_with(&database, "\u{1}redo "));
                held.extend(texts_with(&database, "\\u0001redo "));
            }
        }
        assert_eq!(held, Vec::<String>::new());
    }
}

/// Issue #295: the pc's share holds two entries the workspace lacks, the first part of
/// the second, so its redo adds the first before the one it names. The mac
/// adds an entry before the redo is numbered, which takes the first's row ID
/// on the pc.
mod given_the_mac_adds_an_entry_before_the_pcs_redo_of_a_linked_pair_is_numbered {
    use super::*;

    #[test]
    fn when_every_machine_syncs_then_each_entry_has_the_parent_it_was_given() {
        let (machines, _s2, shares) = after_s2_removes_the_mac(Removal {
            on_s2: &|machines, _| {
                let add = |title: &str| {
                    let args = [
                        "--session",
                        "p1",
                        "entry",
                        "add",
                        title,
                        "--workflow",
                        "work",
                        "--status",
                        "todo",
                    ];
                    data(&machines.pc, &args)["entry"]["id"]
                        .as_str()
                        .unwrap()
                        .to_owned()
                };
                let part = add("The part");
                data(
                    &machines.pc,
                    &[
                        "--session",
                        "p1",
                        "checkpoint",
                        "settle",
                        "c1.1",
                        "--outcome",
                        "none",
                    ],
                );
                let whole = add("The whole");
                data(
                    &machines.pc,
                    &[
                        "--session",
                        "p1",
                        "entry",
                        "link",
                        &part,
                        "--part-of",
                        &whole,
                    ],
                );
                machines.pc.ok(&["sync", "now"]);
            },
            ..Removal::default()
        });
        machines.mac.write(&[
            "entry",
            "add",
            "The mac's",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        settle_share(&machines, &machines.pc, &shares.pc, "--redo");

        let parents = write_kinds::everywhere(
            &machines,
            "SELECT group_concat(what, ', ') FROM (
                 SELECT e.title || ' in ' || IFNULL(p.title, 'none') AS what
                   FROM entries e LEFT JOIN entries p ON p.id = e.parent_id
                   JOIN workspaces w ON w.id = e.workspace_id
                  WHERE w.name = 'repo' ORDER BY e.title)",
        );
        assert!(
            parents.iter().all(|(_, parents)| parents
                == "Ship the parser in none, The mac's in none, The part in The whole, The whole in none"),
            "{parents:?}"
        );
    }
}

/// The columns of the tables of `database` that hold `text`, with how many
/// rows do.
fn texts_with(database: &std::path::Path, text: &str) -> Vec<String> {
    let conn = rusqlite::Connection::open(database).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT m.name, c.name FROM sqlite_master m, pragma_table_info(m.name) c
              WHERE m.type = 'table'",
        )
        .unwrap();
    let columns: Vec<(String, String)> = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    columns
        .into_iter()
        .filter_map(|(table, column)| {
            let rows: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM \"{table}\" WHERE instr(\"{column}\", ?1) > 0"),
                    [text],
                    |row| row.get(0),
                )
                .unwrap();
            (rows > 0).then(|| format!("{table}.{column}: {rows}"))
        })
        .collect()
}

/// How each machine lists the conflict the pc's share `share` on s1 raised
/// as settled: `redo` or `drop`, or null while it's open.
fn settled_everywhere(machines: &OnS1, share: &str) -> Vec<Value> {
    [&machines.mac, &machines.pc, &machines.bx]
        .iter()
        .map(|env| settlement_of(env, &machines.s1, share))
        .collect()
}

/// Redoes the conflict of the pc's share `share` again on the pc, and
/// syncs every machine.
fn pc_redoes_again(machines: &OnS1, share: &str) -> Value {
    let id = conflict_at(&machines.s1, share);
    let redone = envelope(
        &machines.pc,
        &[
            "sync",
            "settle",
            id.as_str().unwrap(),
            "--redo",
            "--reason",
            "Again.",
        ],
    );
    machines.sync_all();
    redone
}

/// What the mac's `sync show` lists of the pc's share `share`.
fn share_shown(machines: &OnS1, share: &str) -> Value {
    let id = conflict_at(&machines.s1, share);
    data(&machines.mac, &["sync", "show", id.as_str().unwrap()])["conflict"]["share"].clone()
}

/// How many statuses named `status` every database holding `repo` holds
/// in `work`.
fn statuses_named(machines: &OnS1, status: &str) -> Vec<(String, String)> {
    write_kinds::everywhere(
        machines,
        &format!(
            "SELECT count(*) FROM statuses s JOIN workflows w ON w.id = s.workflow_id
              WHERE w.name = 'work' AND s.name = '{status}'"
        ),
    )
}

/// The mac moves e1 to `waiting`, through `doing`.
fn mac_moves_e1_to_waiting(machines: &OnS1) {
    for (status, step) in [("doing", "Do it"), ("waiting", "Wait")] {
        data(
            &machines.mac,
            &[
                "--session",
                "s1",
                "entry",
                "status",
                "e1",
                status,
                "--next-step",
                step,
                "--next-by",
                "agent",
            ],
        );
    }
}

/// How many transitions of `work` from or to `waiting` every database
/// holding `repo` holds.
fn transitions_of_waiting(machines: &OnS1) -> Vec<(String, String)> {
    write_kinds::everywhere(
        machines,
        "SELECT count(*) FROM transitions t JOIN workflows w ON w.id = t.workflow_id
           LEFT JOIN statuses a ON a.id = t.from_status_id
           JOIN statuses b ON b.id = t.to_status_id
          WHERE w.name = 'work' AND (a.name = 'waiting' OR b.name = 'waiting')",
    )
}

/// The mac moves e1 off `waiting`, to `dropped`, and every machine syncs.
fn mac_moves_e1_off_waiting(machines: &OnS1) {
    data(
        &machines.mac,
        &[
            "--session",
            "s1",
            "entry",
            "status",
            "e1",
            "dropped",
            "--reason",
            "Not needed.",
        ],
    );
    machines.sync_all();
}

/// `session start` arguments for the pc's `p1`, removing `waiting` from
/// `work`, its entries moving to `doing`.
const REMOVE_WAITING: &[&str] = &[
    "workflow",
    "status",
    "remove",
    "work",
    "waiting",
    "--move-to",
    "doing",
    "--reason",
    "Unused.",
];

/// Round 8 of #268's review, R8-H1, P3: on s2, once s2 has removed the mac,
/// the pc removes `waiting`; back on s1 the mac moves e1 into it.
fn pc_removes_waiting_while_the_mac_moves_e1_there() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        on_s2: &|machines, _| {
            let mut args = vec!["--session", "p1"];
            args.extend_from_slice(REMOVE_WAITING);
            data(&machines.pc, &args);
            machines.pc.ok(&["sync", "now"]);
        },
        after_return: &mac_moves_e1_to_waiting,
        ..Removal::default()
    })
}

/// Round 8 of #268's review, R8-H1: a redo leaves the removal of a status
/// an entry here is in, and a later redo, once the entry moves off it,
/// removes it.
mod given_the_pc_removes_waiting_on_s2_while_the_mac_moves_e1_there_back_on_s1 {
    use super::*;

    #[test]
    fn when_the_pc_redoes_then_the_mac_still_lists_the_removal_of_waiting() {
        let (machines, _s2, shares) = pc_removes_waiting_while_the_mac_moves_e1_there();
        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");

        let shown = share_shown(&machines, &shares.pc);

        assert!(
            shown["changed"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|change| change["field"] == "removed"
                    && change["what"] == "status waiting of workflow work"),
            "{shown}"
        );
    }

    /// Round 9 of #268's review, R9-M1: the removal the redo leaves
    /// leaves `waiting`'s transitions with it.
    #[test]
    fn when_the_pc_redoes_then_every_machine_holds_waitings_transitions() {
        let (machines, _s2, shares) = pc_removes_waiting_while_the_mac_moves_e1_there();
        let before = transitions_of_waiting(&machines);

        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");
        machines.sync_all();

        assert_eq!(transitions_of_waiting(&machines), before);
    }

    /// Round 9 of #268's review, R9-M1: the removal's history row goes
    /// with it. A guard: it passes at d47c10b6 too.
    #[test]
    fn when_the_mac_moves_e1_off_and_the_pc_redoes_again_then_every_machine_records_the_removal() {
        let (machines, _s2, shares) = pc_removes_waiting_while_the_mac_moves_e1_there();
        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");
        mac_moves_e1_off_waiting(&machines);

        pc_redoes_again(&machines, &shares.pc);

        let recorded = write_kinds::everywhere(
            &machines,
            "SELECT count(*) FROM workflow_changes WHERE workflow_name = 'work'
                AND json_extract(change, '$.action') = 'remove_status'
                AND json_extract(change, '$.status') = 'waiting'",
        );
        assert!(
            recorded.iter().all(|(_, count)| count == "1"),
            "{recorded:?}"
        );
    }

    #[test]
    fn when_the_mac_moves_e1_off_and_the_pc_redoes_again_then_no_machine_holds_waiting() {
        let (machines, _s2, shares) = pc_removes_waiting_while_the_mac_moves_e1_there();
        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");
        mac_moves_e1_off_waiting(&machines);

        pc_redoes_again(&machines, &shares.pc);

        let held = statuses_named(&machines, "waiting");
        assert!(held.iter().all(|(_, count)| count == "0"), "{held:?}");
    }

    /// A guard: it passes without round 8's fixes too (round 9 of #268's review, R9-M3).
    #[test]
    fn when_the_mac_moves_e1_off_and_the_pc_redoes_again_then_its_conflict_is_settled_everywhere() {
        let (machines, _s2, shares) = pc_removes_waiting_while_the_mac_moves_e1_there();
        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");
        mac_moves_e1_off_waiting(&machines);

        pc_redoes_again(&machines, &shares.pc);

        assert_eq!(
            settled_everywhere(&machines, &shares.pc),
            vec![Value::from("redo"); 3]
        );
    }

    /// A guard: it passes without round 8's fixes too (round 9 of #268's review, R9-M3).
    #[test]
    fn when_the_mac_moves_e1_off_and_the_pc_redoes_again_then_every_database_holds_repo_alike() {
        let (machines, _s2, shares) = pc_removes_waiting_while_the_mac_moves_e1_there();
        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");
        mac_moves_e1_off_waiting(&machines);

        pc_redoes_again(&machines, &shares.pc);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }
}

/// Round 8 of #268's review, R8-H3, P7: on s2, once s2 has removed the mac,
/// the pc moves e2 to `waiting`; back on s1 the mac removes `waiting`.
fn pc_moves_e2_to_waiting_the_mac_removes() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        prepare: &pc_adds_e2,
        on_s2: &|machines, _| {
            for (status, step) in [("doing", "Do it"), ("waiting", "Wait")] {
                data(
                    &machines.pc,
                    &[
                        "--session",
                        "p1",
                        "entry",
                        "status",
                        "e2",
                        status,
                        "--next-step",
                        step,
                        "--next-by",
                        "agent",
                    ],
                );
            }
            machines.pc.ok(&["sync", "now"]);
        },
        after_return: &|machines| {
            let mut args = vec!["--session", "s1"];
            args.extend_from_slice(REMOVE_WAITING);
            data(&machines.mac, &args);
        },
        ..Removal::default()
    })
}

/// Round 8 of #268's review, R8-H3: a redo takes a status the workspace
/// removed as the status the workspace's removal moved its entries to.
mod given_the_pc_moves_e2_to_waiting_on_s2_and_the_mac_removes_waiting_back_on_s1 {
    use super::*;

    #[test]
    fn when_the_pc_redoes_then_every_machine_holds_e2_in_doing() {
        let (machines, _s2, shares) = pc_moves_e2_to_waiting_the_mac_removes();

        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");

        let statuses = write_kinds::everywhere(
            &machines,
            "SELECT s.name FROM entries e JOIN statuses s ON s.id = e.status_id WHERE e.number = 2",
        );
        assert!(
            statuses.iter().all(|(_, status)| status == "doing"),
            "{statuses:?}"
        );
    }

    #[test]
    fn when_the_pc_redoes_then_its_conflict_is_settled_everywhere() {
        let (machines, _s2, shares) = pc_moves_e2_to_waiting_the_mac_removes();

        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");

        assert_eq!(
            settled_everywhere(&machines, &shares.pc),
            vec![Value::from("redo"); 3]
        );
    }
}

/// The mac's setup of the workflow `side`: `shut` to finish, a transition
/// from any status to it, and `open`.
fn mac_creates_side(machines: &OnS1) {
    for args in [
        &["workflow", "create", "side"][..],
        &[
            "workflow", "status", "add", "side", "shut", "--group", "done",
        ],
        &[
            "workflow",
            "transition",
            "add",
            "side",
            "--from",
            "any",
            "--to",
            "shut",
        ],
        &[
            "workflow", "status", "add", "side", "open", "--group", "todo",
        ],
    ] {
        let mut all = vec!["--session", "s1"];
        all.extend_from_slice(args);
        data(&machines.mac, &all);
    }
}

/// Round 8 of #268's review, R8-H1 and R8-H3: on s1 the mac sets up the
/// workflow `side`, and the pc adds e2. On s2, once s2 has removed the mac,
/// the pc moves e2 to `side` and adds an entry there; back on s1 the mac
/// deletes `side`, which records no place its entries went.
fn pc_uses_side_the_mac_deletes() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        prepare: &|machines| {
            mac_creates_side(machines);
            machines.sync_all();
            pc_adds_e2(machines);
        },
        on_s2: &|machines, _| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "workflow",
                    "e2",
                    "side",
                    "--status",
                    "open",
                ],
            );
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "add",
                    "Opened on s2",
                    "--workflow",
                    "side",
                    "--status",
                    "open",
                ],
            );
            machines.pc.ok(&["sync", "now"]);
        },
        after_return: &|machines| {
            data(
                &machines.mac,
                &["--session", "s1", "workflow", "delete", "side"],
            );
        },
        ..Removal::default()
    })
}

/// The workflow and status every database holding `repo` holds e2 and the
/// entry `Opened on s2` in.
fn side_entries(machines: &OnS1) -> Vec<(String, String)> {
    write_kinds::everywhere(
        machines,
        "SELECT IFNULL(group_concat(w.name || ':' || s.name, ', '), 'none') FROM entries e
           JOIN workflows w ON w.id = e.workflow_id JOIN statuses s ON s.id = e.status_id
          WHERE e.number = 2 OR e.title = 'Opened on s2'",
    )
}

/// Round 8 of #268's review, R8-H1 and R8-H3: what names a workflow the
/// workspace deleted waits for a workflow of its name, and the conflict
/// keeps listing it until a redo writes it.
mod given_the_pc_uses_side_on_s2_and_the_mac_deletes_side_back_on_s1 {
    use super::*;

    #[test]
    fn when_the_pc_redoes_then_the_mac_still_lists_e2s_workflow() {
        let (machines, _s2, shares) = pc_uses_side_the_mac_deletes();
        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");

        let shown = share_shown(&machines, &shares.pc);

        assert!(
            shown["changed"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|change| change["what"] == "e2" && change["field"] == "workflow"),
            "{shown}"
        );
    }

    #[test]
    fn when_the_pc_redoes_then_its_settle_says_re_creating_side_by_hand_or_a_drop_ends_it() {
        let (machines, _s2, shares) = pc_uses_side_the_mac_deletes();
        let id = conflict_at(&machines.s1, &shares.pc);

        let settled = machines.pc.ok(&[
            "sync",
            "settle",
            id.as_str().unwrap(),
            "--redo",
            "--reason",
            "Keep it.",
        ]);

        assert!(
            settled.stdout.contains("re-create") && settled.stdout.contains("--drop"),
            "{settled:?}"
        );
    }

    #[test]
    fn when_the_mac_re_creates_side_and_the_pc_redoes_again_then_every_machine_holds_both_entries_in_side()
     {
        let (machines, _s2, shares) = pc_uses_side_the_mac_deletes();
        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");
        mac_creates_side(&machines);
        machines.sync_all();

        pc_redoes_again(&machines, &shares.pc);

        let held = side_entries(&machines);
        assert!(
            held.iter().all(|(_, held)| held == "side:open, side:open"),
            "{held:?}"
        );
    }
}

/// Round 8 of #268's review, R8-H2, P9: a change to a workflow names only
/// the statuses it touches, so one the workspace removed stays removed.
mod given_the_pc_adds_a_status_on_s2_and_the_mac_removes_waiting_back_on_s1 {
    use super::*;

    #[test]
    fn when_the_pc_redoes_then_no_machine_holds_waiting() {
        let (machines, _s2, shares) = after_s2_removes_the_mac(Removal {
            on_s2: &|machines, _| {
                data(
                    &machines.pc,
                    &[
                        "--session",
                        "p1",
                        "workflow",
                        "status",
                        "add",
                        "work",
                        "parked",
                        "--group",
                        "waiting",
                    ],
                );
                machines.pc.ok(&["sync", "now"]);
            },
            after_return: &|machines| {
                let mut args = vec!["--session", "s1"];
                args.extend_from_slice(REMOVE_WAITING);
                data(&machines.mac, &args);
            },
            ..Removal::default()
        });

        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");

        let held = statuses_named(&machines, "waiting");
        assert!(held.iter().all(|(_, count)| count == "0"), "{held:?}");
    }
}

/// Round 8 of #268's review, R8-H2, P10: a change to a workflow names only
/// the transitions it touches, so one the workspace removed stays removed.
mod given_the_pc_adds_a_transition_on_s2_and_the_mac_removes_todo_to_doing_back_on_s1 {
    use super::*;

    #[test]
    fn when_the_pc_redoes_then_no_machine_holds_todo_to_doing() {
        let (machines, _s2, shares) = after_s2_removes_the_mac(Removal {
            on_s2: &|machines, _| {
                data(
                    &machines.pc,
                    &[
                        "--session",
                        "p1",
                        "workflow",
                        "transition",
                        "add",
                        "work",
                        "--from",
                        "todo",
                        "--to",
                        "waiting",
                    ],
                );
                machines.pc.ok(&["sync", "now"]);
            },
            after_return: &|machines| {
                data(
                    &machines.mac,
                    &[
                        "--session",
                        "s1",
                        "workflow",
                        "transition",
                        "remove",
                        "work",
                        "--from",
                        "todo",
                        "--to",
                        "doing",
                    ],
                );
            },
            ..Removal::default()
        });

        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");

        let held = write_kinds::everywhere(
            &machines,
            "SELECT count(*) FROM transitions t JOIN statuses a ON a.id = t.from_status_id
               JOIN statuses b ON b.id = t.to_status_id JOIN workflows w ON w.id = t.workflow_id
              WHERE w.name = 'work' AND a.name = 'todo' AND b.name = 'doing'",
        );
        assert!(held.iter().all(|(_, count)| count == "0"), "{held:?}");
    }
}

/// Round 8 of #268's review, P11: two later shares of several kinds. On
/// s2, once s2 has removed the mac, the pc edits e2's title, logs, adds a
/// fog item, and removes `waiting`; the box logs. Back on s1 the mac edits
/// e1's body and moves e1 to `waiting`.
fn two_later_shares_of_several_kinds() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        box_links: true,
        box_moves: true,
        prepare: &pc_adds_e2,
        on_s2: &|machines, _| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "edit",
                    "e2",
                    "--title",
                    "Titled on s2",
                ],
            );
            logs(&machines.pc, "p1", "The pc on s2.");
            data(
                &machines.pc,
                &["--session", "p1", "fog", "add", "Fog on s2"],
            );
            let mut args = vec!["--session", "p1"];
            args.extend_from_slice(REMOVE_WAITING);
            data(&machines.pc, &args);
            machines.pc.ok(&["sync", "now"]);
            machines.bx.ok(&["sync", "now"]);
            logs(&machines.bx, "b1", "The box on s2.");
            machines.bx.ok(&["sync", "now"]);
            machines.pc.ok(&["sync", "now"]);
        },
        after_return: &|machines| {
            data(
                &machines.mac,
                &[
                    "--session",
                    "s1",
                    "entry",
                    "edit",
                    "e1",
                    "--body",
                    "Body back on s1",
                ],
            );
            mac_moves_e1_to_waiting(machines);
        },
    })
}

/// Round 8 of #268's review, P11: once each machine redoes, the mac moves
/// e1 off `waiting`, and each redoes again, every database holds `repo`
/// alike, without `waiting`.
mod given_two_later_shares_of_several_kinds {
    use super::*;

    fn redo_twice_around_e1_moving_off(machines: &OnS1) {
        redo_everything(machines);
        redo_everything(machines);
        mac_moves_e1_off_waiting(machines);
        redo_everything(machines);
        redo_everything(machines);
    }

    #[test]
    fn when_each_redoes_around_e1_moving_off_then_no_machine_holds_waiting() {
        let (machines, _s2, _shares) = two_later_shares_of_several_kinds();

        redo_twice_around_e1_moving_off(&machines);

        let held = statuses_named(&machines, "waiting");
        assert!(held.iter().all(|(_, count)| count == "0"), "{held:?}");
    }

    /// A guard: it passes without round 8's fixes too (round 9 of #268's review, R9-M3).
    #[test]
    fn when_each_redoes_around_e1_moving_off_then_every_database_holds_repo_alike() {
        let (machines, _s2, _shares) = two_later_shares_of_several_kinds();

        redo_twice_around_e1_moving_off(&machines);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }
}

/// Round 8 of #268's review, R8-M1, P13: the fingerprint tells apart two
/// identities the service lists as machines of their own.
mod given_every_database_holds_repo_alike_once_the_pc_redoes {
    use super::*;

    #[test]
    fn when_the_pcs_database_alone_names_p1_on_pc2_then_the_databases_differ() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(false);
        pc_redoes(&machines, &share);
        machines.pc.sql(
            "UPDATE sessions SET machine_id = (SELECT id FROM machines WHERE name = 'pc2')
              WHERE name = 'p1'",
        );

        assert_ne!(orderings::differences(&machines), Vec::<String>::new());
    }
}

/// Round 8 of #268's review, R8-L1: `needs` is absent from what waits on
/// nothing, as ADR 0004 says.
mod given_the_pc_logs_on_s2_after_it_removes_the_mac_and_the_mac_shows_its_share {
    use super::*;

    #[test]
    fn then_no_row_it_lacks_carries_needs() {
        let (machines, _s2, share) = pc_logs_after_s2_removes_the_mac(false);

        let shown = share_shown(&machines, &share);

        assert!(
            shown["lacked"]
                .as_array()
                .into_iter()
                .flatten()
                .all(|row| row.get("needs").is_none()),
            "{shown}"
        );
    }
}

/// Round 8 of #268's review, R8-L5: a redo never moves a session onto
/// another identity of its machine.
mod given_the_pc_adds_a_status_in_p1_on_s2_after_it_removes_the_mac {
    use super::*;

    fn pc_adds_parked() -> (OnS1, SyncService, Shares) {
        after_s2_removes_the_mac(Removal {
            on_s2: &|machines, _| {
                data(
                    &machines.pc,
                    &[
                        "--session",
                        "p1",
                        "workflow",
                        "status",
                        "add",
                        "work",
                        "parked",
                        "--group",
                        "waiting",
                    ],
                );
                machines.pc.ok(&["sync", "now"]);
            },
            ..Removal::default()
        })
    }

    /// The machine every database holding `repo` names p1 on.
    fn p1_machine(machines: &OnS1) -> Vec<(String, String)> {
        write_kinds::everywhere(
            machines,
            "SELECT IFNULL((SELECT m.gid FROM machines m WHERE m.id = s.machine_id), 'none')
               FROM sessions s WHERE s.name = 'p1'",
        )
    }

    #[test]
    fn then_the_mac_lists_no_change_to_p1s_machine() {
        let (machines, _s2, shares) = pc_adds_parked();

        let shown = share_shown(&machines, &shares.pc);

        assert!(
            !shown["changed"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|change| change["field"] == "machine_id"),
            "{shown}"
        );
    }

    #[test]
    fn when_the_pc_redoes_then_every_database_names_p1_on_the_machine_it_named_before() {
        let (machines, _s2, shares) = pc_adds_parked();
        let before = p1_machine(&machines);

        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");

        assert_eq!(p1_machine(&machines), before);
    }
}

/// The workspaces named `name` that `env` lists across every machine.
fn workspaces_listed(env: &Env, name: &str) -> usize {
    let all = ["--json", "workspace", "list", "--all-machines"];
    let listed = env.run_with(&env.outside(), &all, &[]).json();
    listed["data"]["workspaces"]
        .as_array()
        .unwrap_or_else(|| panic!("{listed}"))
        .iter()
        .filter(|row| row["name"] == name)
        .count()
}

/// Whether `env`'s own database holds a workspace named `name`.
fn holds_workspace(env: &Env, name: &str) -> bool {
    rusqlite::Connection::open(env.data.join("orcnotes.db"))
        .unwrap()
        .query_row(
            "SELECT count(*) FROM workspaces WHERE name = ?1",
            [name],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
        > 0
}

/// The mac and the pc move to s2, while the box, linking `repo`, stays on
/// s1; `on_s2` runs there, and both return to s1.
fn mac_and_pc_visit_s2(on_s2: &dyn Fn(&OnS1)) -> OnS1 {
    let machines = on_s1(true);
    let s2 = SyncService::start();
    move_to(&machines.mac, &s2, "mac");
    machines.mac.ok(&["sync", "now"]);
    move_to(&machines.pc, &s2, "pc");
    for env in [&machines.pc, &machines.mac, &machines.pc] {
        env.ok(&["sync", "now"]);
    }
    on_s2(&machines);
    for env in [&machines.mac, &machines.pc, &machines.mac] {
        env.ok(&["sync", "now"]);
    }
    move_to(&machines.mac, &machines.s1, "mac2");
    machines.mac.ok(&["sync", "now"]);
    move_to(&machines.pc, &machines.s1, "pc2");
    machines.pc.ok(&["sync", "now"]);
    machines.sync_all();
    machines.sync_all();
    machines
}

/// Round 8 of #268's review: a workspace deleted on another service either
/// reaches every machine or is a conflict every machine lists.
mod given_the_mac_deletes_repo_on_s2_while_the_box_stays_on_s1 {
    use super::*;

    #[test]
    #[ignore = "red, as on main: the s1 service takes a delete only from repo's first sender; see #270"]
    fn when_both_return_then_no_machine_holds_repo_or_every_machine_lists_a_conflict() {
        let machines = mac_and_pc_visit_s2(&|machines| {
            let deleted = run_at_terminal(
                &machines.mac,
                &machines.mac.repo,
                &["workspace", "delete", "repo"],
                b"repo\n",
                Stdout::Terminal,
            );
            assert_eq!(deleted.code, 0, "{deleted:?}");
        });

        let held: Vec<bool> = [&machines.mac, &machines.pc, &machines.bx]
            .iter()
            .map(|env| holds_workspace(env, "repo"))
            .collect();
        let listing: Vec<bool> = [&machines.mac, &machines.pc, &machines.bx]
            .iter()
            .map(|env| !conflicts_listed(env).is_empty())
            .collect();
        assert!(
            held == [false; 3] || listing == [true; 3],
            "held {held:?}, listing {listing:?}"
        );
    }
}

/// Round 8 of #268's review: a workspace linked on another service reaches
/// every machine back on the first, as one made there does.
mod given_the_mac_makes_beta_on_s2_and_the_pc_links_it {
    use super::*;

    /// A checkout of beta's repository on `env`, with its origin.
    fn beta_checkout(env: &Env) -> std::path::PathBuf {
        let dir = env.outside().join("beta");
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(
            dir.join(".git/config"),
            "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = git@github.com:Acme/Beta.git\n",
        )
        .unwrap();
        dir
    }

    fn beta_on_s2() -> OnS1 {
        mac_and_pc_visit_s2(&|machines| {
            let made = machines.mac.run_with(
                &beta_checkout(&machines.mac),
                &["init", "--name", "beta"],
                &[],
            );
            assert_eq!(made.code, 0, "{made:?}");
            machines.mac.ok(&["sync", "now"]);
            machines.pc.ok(&["sync", "now"]);
            let linked = machines.pc.run_with(
                &beta_checkout(&machines.pc),
                &["workspace", "link", "beta", "--reason", "Work on beta too."],
                &[],
            );
            assert_eq!(linked.code, 0, "{linked:?}");
        })
    }

    /// A guard: it passes without round 8's fixes too (round 9 of #268's review, R9-M3).
    #[test]
    fn when_both_return_then_the_mac_and_the_pc_hold_beta() {
        let machines = beta_on_s2();

        let held = [&machines.mac, &machines.pc].map(|env| holds_workspace(env, "beta"));

        assert_eq!(held, [true, true]);
    }

    /// A guard: it passes without round 8's fixes too (round 9 of #268's review, R9-M3).
    #[test]
    fn when_both_return_then_the_box_lists_beta() {
        let machines = beta_on_s2();

        assert!(workspaces_listed(&machines.bx, "beta") > 0);
    }
}

/// Round 8 of #268's review, R8-L3, P6: on s2, once s2 has removed the mac,
/// the pc logs about the box's entry while offline, the box deletes it,
/// and the pc's line becomes a conflict, which the pc redoes there once the
/// box restores the entry.
fn pc_settles_a_conflict_on_s2() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        box_links: true,
        box_moves: true,
        on_s2: &|machines, _| {
            let added = data(
                &machines.bx,
                &[
                    "--session",
                    "b1",
                    "entry",
                    "add",
                    "The box's",
                    "--workflow",
                    "work",
                    "--status",
                    "todo",
                ],
            );
            let id = added["entry"]["id"].as_str().unwrap().to_owned();
            data(
                &machines.bx,
                &[
                    "--session",
                    "b1",
                    "checkpoint",
                    "settle",
                    "c1.1",
                    "--outcome",
                    "none",
                ],
            );
            machines.bx.ok(&["sync", "now"]);
            machines.pc.ok(&["sync", "now"]);
            go_offline(&machines.pc);
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "log",
                    "add",
                    "About the box's entry on s2.",
                    "--entry",
                    &id,
                    "--no-promise",
                ],
            );
            for args in [
                &["entry", "status", &id, "dropped", "--reason", "Gone."][..],
                &["entry", "delete", &id, "--reason", "Gone."],
            ] {
                let mut all = vec!["--session", "b1"];
                all.extend_from_slice(args);
                data(&machines.bx, &all);
            }
            machines.bx.ok(&["sync", "now"]);
            go_online(&machines.pc);
            machines.pc.ok(&["sync", "now"]);
            machines.pc.ok(&["sync", "now"]);
            data(
                &machines.bx,
                &[
                    "--session",
                    "b1",
                    "entry",
                    "restore",
                    &id,
                    "--reason",
                    "Back.",
                ],
            );
            machines.bx.ok(&["sync", "now"]);
            machines.pc.ok(&["sync", "now"]);
            for conflict in conflicts_listed(&machines.pc) {
                if conflict["settled"].is_null() {
                    data(
                        &machines.pc,
                        &[
                            "sync",
                            "settle",
                            conflict["id"].as_str().unwrap(),
                            "--redo",
                            "--reason",
                            "Restored.",
                        ],
                    );
                }
            }
            machines.pc.ok(&["sync", "now"]);
            machines.bx.ok(&["sync", "now"]);
        },
        ..Removal::default()
    })
}

/// Round 8 of #268's review, R8-L3: a conflict settled on s2, which only
/// the machines on s2 keep, leaves the databases alike.
mod given_the_pc_settles_a_conflict_on_s2_after_it_removes_the_mac {
    use super::*;

    #[test]
    fn when_each_machine_redoes_its_conflicts_then_every_database_holds_repo_alike() {
        let (machines, _s2, _shares) = pc_settles_a_conflict_on_s2();

        redo_everything(&machines);

        assert_eq!(orderings::differences(&machines), Vec::<String>::new());
    }

    /// A guard: it passes without round 8's fixes too (round 9 of #268's review, R9-M3).
    #[test]
    fn when_each_machine_redoes_its_conflicts_then_every_machine_holds_the_pcs_line() {
        let (machines, _s2, _shares) = pc_settles_a_conflict_on_s2();

        redo_everything(&machines);

        let held = write_kinds::everywhere(
            &machines,
            "SELECT count(*) FROM log_lines WHERE text = 'About the box''s entry on s2.'",
        );
        assert!(held.iter().all(|(_, count)| count == "1"), "{held:?}");
    }
}

/// Round 9 of #268's review, R9-L2: once a redo took the share's title
/// of e2, the pc retitles it again back on s1.
fn pc_retitles_e2_after_a_redo_took_the_shares() -> (OnS1, SyncService, Shares) {
    let retitle = |machines: &OnS1, title: &str| {
        data(
            &machines.pc,
            &["--session", "p1", "entry", "edit", "e2", "--title", title],
        );
    };
    let (machines, s2, shares) = after_s2_removes_the_mac(Removal {
        prepare: &pc_adds_e2,
        on_s2: &|machines, _| {
            retitle(machines, "Titled on s2");
            machines.pc.ok(&["sync", "now"]);
        },
        ..Removal::default()
    });
    settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");
    machines.sync_all();
    retitle(&machines, "Titled back on s1");
    machines.sync_all();
    (machines, s2, shares)
}

mod given_a_redo_takes_the_shares_title_of_e2_and_the_pc_retitles_it_after {
    use super::*;

    /// A guard: it passes at d47c10b6 too, the settled conflict listing
    /// nothing of e2 there either.
    #[test]
    fn when_the_mac_shows_the_conflict_then_it_doesnt_say_the_redo_left_e2s_title() {
        let (machines, _s2, shares) = pc_retitles_e2_after_a_redo_took_the_shares();
        let id = conflict_at(&machines.s1, &shares.pc);

        let shown = machines.mac.ok(&["sync", "show", id.as_str().unwrap()]);

        assert!(
            !shown
                .stdout
                .lines()
                .any(|line| line.contains("e2 title") && line.contains("the redo left it")),
            "{shown:?}"
        );
    }
}

/// `workflow status add work review` in `session` on `env`.
fn adds_review(env: &Env, session: &str) {
    data(
        env,
        &[
            "--session",
            session,
            "workflow",
            "status",
            "add",
            "work",
            "review",
            "--group",
            "waiting",
        ],
    );
}

/// Round 9 of #268's review, R9-H2, P9: on s2, once s2 has removed the
/// mac, the pc adds `review`, a transition to it from `todo`, and moves e2
/// into it; back on s1 the mac adds a `review` of its own.
fn both_add_review() -> (OnS1, SyncService, Shares) {
    after_s2_removes_the_mac(Removal {
        prepare: &pc_adds_e2,
        on_s2: &|machines, _| {
            adds_review(&machines.pc, "p1");
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "workflow",
                    "transition",
                    "add",
                    "work",
                    "--from",
                    "todo",
                    "--to",
                    "review",
                ],
            );
            data(
                &machines.pc,
                &["--session", "p1", "entry", "status", "e2", "review"],
            );
            machines.pc.ok(&["sync", "now"]);
        },
        after_return: &|machines| adds_review(&machines.mac, "s1"),
        ..Removal::default()
    })
}

mod given_both_add_review_and_the_pc_moves_e2_into_it_on_s2 {
    use super::*;

    #[test]
    fn when_the_mac_shows_the_pcs_share_then_it_lists_no_removal() {
        let (machines, _s2, shares) = both_add_review();

        let shown = share_shown(&machines, &shares.pc);

        assert!(
            !shown["changed"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|change| change["field"] == "removed"),
            "{shown}"
        );
    }

    #[test]
    fn when_the_pc_redoes_then_every_machine_holds_e2_in_review() {
        let (machines, _s2, shares) = both_add_review();

        settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");
        machines.sync_all();

        let held = write_kinds::everywhere(
            &machines,
            "SELECT s.name FROM entries e JOIN statuses s ON s.id = e.status_id
              WHERE e.number = 2",
        );
        assert!(held.iter().all(|(_, name)| name == "review"), "{held:?}");
    }
}

/// Round 10 of #268's review, R10-H1 and P10: the box links `repo` and
/// moves with the mac and the pc. On s2 the pc retitles e2 and adds
/// `review`, and the box logs a line and adds `qa`; back on s1 the pc
/// rewrites e2's body. The pc redoes its share, retitles e2 again, and the
/// box redoes its share; then every machine moves back to s2.
fn two_later_shares_then_back_to_s2() -> OnS1 {
    let (machines, s2, shares) = after_s2_removes_the_mac(Removal {
        box_links: true,
        box_moves: true,
        prepare: &|machines| {
            mac_creates_side(machines);
            machines.sync_all();
            pc_adds_e2(machines);
        },
        on_s2: &|machines, _| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "edit",
                    "e2",
                    "--title",
                    "Pc S2 title",
                ],
            );
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "workflow",
                    "status",
                    "add",
                    "work",
                    "review",
                    "--group",
                    "waiting",
                ],
            );
            machines.pc.ok(&["sync", "now"]);
            machines.bx.ok(&["sync", "now"]);
            logs(&machines.bx, "b1", "Box S2 line.");
            data(
                &machines.bx,
                &[
                    "--session",
                    "b1",
                    "checkpoint",
                    "settle",
                    "c1.1",
                    "--outcome",
                    "none",
                ],
            );
            data(
                &machines.bx,
                &[
                    "--session",
                    "b1",
                    "workflow",
                    "status",
                    "add",
                    "work",
                    "qa",
                    "--group",
                    "waiting",
                ],
            );
            machines.bx.ok(&["sync", "now"]);
        },
        after_return: &|machines| {
            data(
                &machines.pc,
                &[
                    "--session",
                    "p1",
                    "entry",
                    "edit",
                    "e2",
                    "--body",
                    "Pc body back on s1",
                ],
            );
        },
    });
    settle_share_envelope(&machines, &machines.pc, &shares.pc, "--redo");
    data(
        &machines.pc,
        &[
            "--session",
            "p1",
            "entry",
            "edit",
            "e2",
            "--title",
            "Pc title between redos",
        ],
    );
    machines.sync_all();
    settle_share_envelope(&machines, &machines.bx, &shares.bx, "--redo");
    for (env, name) in [
        (&machines.mac, "mac"),
        (&machines.pc, "pc"),
        (&machines.bx, "box"),
    ] {
        move_to(env, &s2, &format!("{name}-back"));
        env.ok(&["sync", "now"]);
    }
    machines.sync_all();
    machines.sync_all();
    machines
}

mod given_two_later_shares_redone_on_s1_and_every_machine_back_on_s2 {
    use super::*;

    #[test]
    fn then_every_database_holds_the_title_the_pc_gave_e2_between_the_redos() {
        let machines = two_later_shares_then_back_to_s2();

        let titles =
            write_kinds::everywhere(&machines, "SELECT title FROM entries WHERE number = 2");

        assert!(
            titles
                .iter()
                .all(|(_, title)| title == "Pc title between redos"),
            "{titles:?}"
        );
    }

    #[test]
    fn then_no_machine_lists_an_open_conflict() {
        let machines = two_later_shares_then_back_to_s2();

        let open: Vec<Value> = [&machines.mac, &machines.pc, &machines.bx]
            .into_iter()
            .flat_map(conflicts_listed_all)
            .filter(|conflict| conflict["settled"].is_null())
            .collect();

        assert_eq!(open, Vec::<Value>::new());
    }
}

/// Issue #279: the mac, back on s1 after a stay on s2, pauses there, or
/// leaves sync, before it has caught up, so its share of `repo` is still
/// due. Out of sync it writes to `repo` as any machine does, and the share
/// waits all the same until it has caught up (the owner's decision of
/// 2026-12-17), then carries what it wrote.
mod given_the_mac_goes_out_of_sync_before_it_shares_on_its_return_to_s1 {
    use super::*;

    const PC_BEFORE: &str = "The pc, on s1 before the mac paused.";
    const MAC_OUT: &str = "The mac, out of sync.";
    const PC_DURING: &str = "The pc, on s1 while the mac was out of sync.";
    /// Every line the machines log in these cases.
    const LINES: [&str; 4] = [MAC_ON_S2, PC_BEFORE, MAC_OUT, PC_DURING];

    /// The mac alone goes to s2, logs a line there, and connects to s1
    /// again, without catching up, while the pc and the box stay and the
    /// pc logs a line. The machines, s2, and the mac's identity on s1.
    fn setup(box_links: bool) -> (OnS1, SyncService, String) {
        let machines = on_s1(box_links);
        let s2 = SyncService::start();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        logs(&machines.mac, "s1", MAC_ON_S2);
        machines.mac.ok(&["sync", "now"]);
        logs(&machines.pc, "p1", PC_BEFORE);
        machines.pc.ok(&["sync", "now"]);
        let uid = move_to(&machines.mac, &machines.s1, "mac2");
        (machines, s2, uid)
    }

    /// Pauses `env`.
    fn pause(env: &Env) {
        env.ok(&["sync", "disconnect", "--reason", "A pause."]);
    }

    /// `service` removes `env`, its machine `uid`, which leaves sync.
    fn leave(env: &Env, service: &SyncService, uid: &str) {
        service.remove(uid);
        env.run(&["sync", "status"]);
        env.ok(&["sync", "disconnect", "--reason", "Leaving."]);
    }

    /// The mac logs a line out of sync, and the pc one on s1.
    fn both_write(machines: &OnS1) {
        logs(&machines.mac, "s1", MAC_OUT);
        logs(&machines.pc, "p1", PC_DURING);
        machines.pc.ok(&["sync", "now"]);
    }

    /// The lines of `lines` each database that holds `repo` lacks.
    fn lacked(machines: &OnS1, box_links: bool, mac: &str, lines: &[&str]) -> Vec<String> {
        let bx = if box_links {
            log_texts(&machines.bx)
        } else {
            copy_log_texts(&machines.bx, mac)
        };
        [
            ("mac", log_texts(&machines.mac)),
            ("pc", log_texts(&machines.pc)),
            ("box", bx),
        ]
        .into_iter()
        .flat_map(|(name, held)| {
            lines
                .iter()
                .filter(move |line| !held.contains(&(**line).to_owned()))
                .map(move |line| format!("{name}: {line}"))
        })
        .collect()
    }

    fn owners(machines: &OnS1) -> Vec<String> {
        [&machines.mac, &machines.pc, &machines.bx]
            .into_iter()
            .map(owner_of_repo)
            .collect()
    }

    /// The mac's outcome of logging [`MAC_OUT`] in s1.
    fn mac_logs(machines: &OnS1) -> Value {
        envelope(
            &machines.mac,
            &["--session", "s1", "log", "add", MAC_OUT, "--no-promise"],
        )
    }

    /// What a paused mac says of its writes in `repo`, whose share is due.
    const WITH_THE_SHARE: &str =
        "What it writes in these workspaces isn't queued: it goes with the share of each";

    #[test]
    fn when_it_pauses_then_it_says_its_writes_in_repo_go_with_the_share() {
        let (machines, _s2, _uid) = setup(true);

        let run = machines
            .mac
            .ok(&["sync", "disconnect", "--reason", "A pause."]);

        assert!(run.stdout.contains(WITH_THE_SHARE), "{}", run.stdout);
    }

    #[test]
    fn when_it_pauses_and_reads_its_status_then_it_says_its_writes_in_repo_go_with_the_share() {
        let (machines, _s2, _uid) = setup(true);
        pause(&machines.mac);

        let run = machines.mac.ok(&["sync", "status"]);

        assert!(run.stdout.contains(WITH_THE_SHARE), "{}", run.stdout);
    }

    #[test]
    fn when_it_pauses_and_logs_a_line_then_it_is_written() {
        let (machines, _s2, _uid) = setup(true);
        pause(&machines.mac);

        let written = mac_logs(&machines);

        assert_eq!(written["ok"], true, "{written}");
    }

    #[test]
    fn when_s1_stops_answering_and_it_pauses_and_logs_a_line_then_it_is_written() {
        let (mut machines, _s2, _uid) = setup(true);
        machines.s1.stop();
        pause(&machines.mac);

        let written = mac_logs(&machines);

        assert_eq!(written["ok"], true, "{written}");
    }

    #[test]
    fn when_it_leaves_sync_and_logs_a_line_then_it_is_written() {
        let (machines, _s2, uid) = setup(true);
        leave(&machines.mac, &machines.s1, &uid);

        let written = mac_logs(&machines);

        assert_eq!(written["ok"], true, "{written}");
    }

    /// The owner's decision of 2026-12-17: connected, it still waits.
    #[test]
    fn when_it_stays_connected_and_logs_a_line_then_it_waits_for_the_catch_up() {
        let (machines, _s2, _uid) = setup(true);

        let refused = mac_logs(&machines);

        assert_eq!(
            refused["error"]["details"]["waiting_for"], "catch_up",
            "{refused}"
        );
    }

    /// The owner's decision of 2026-12-17: a pause doesn't share early,
    /// and what the share will carry isn't sent before it.
    #[test]
    fn when_it_pauses_and_logs_a_line_then_it_queues_neither_a_share_nor_the_line() {
        let (machines, _s2, uid) = setup(true);
        let gid = repo_gid(&machines.mac);
        pause(&machines.mac);
        logs(&machines.mac, "s1", MAC_OUT);

        let queued: i64 = rusqlite::Connection::open(machines.mac.data.join("orcnotes.db"))
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM sync_outbox
                  WHERE machine = ?1 AND workspace = ?2 AND kind <> 'workspace.locate'",
                [uid, gid],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(queued, 0);
    }

    /// Generates, for the case `act` makes, the box linking `repo` or
    /// holding it in a copy, the three checks: no database lacks a line,
    /// every machine names the mac the owning machine, and every database
    /// holds `repo` alike.
    macro_rules! ends_alike {
        ($box_links:expr, $act:expr) => {
            ends_alike!($box_links, $act, LINES);
        };
        ($box_links:expr, $act:expr, $lines:expr) => {
            #[test]
            fn then_no_database_lacks_a_line() {
                let (machines, _services, mac) = $act($box_links);

                assert_eq!(
                    lacked(&machines, $box_links, mac, &$lines),
                    Vec::<String>::new()
                );
            }

            #[test]
            fn then_every_machine_names_the_mac_the_owning_machine() {
                let (machines, _services, mac) = $act($box_links);

                assert_eq!(owners(&machines), [mac, mac, mac]);
            }

            #[test]
            fn then_every_database_holds_repo_alike() {
                let (machines, _services, _mac) = $act($box_links);

                assert_eq!(orderings::differences(&machines), Vec::<String>::new());
            }
        };
    }

    /// The machines, the services kept running, and the mac's name.
    type Ended = (OnS1, Vec<SyncService>, &'static str);

    fn pauses_writes_and_resumes(box_links: bool) -> Ended {
        let (machines, s2, uid) = setup(box_links);
        pause(&machines.mac);
        both_write(&machines);
        connect(&machines.mac, &machines.s1, &machines.s1.new_token(&uid));
        machines.sync_all();
        (machines, vec![s2], "mac2")
    }

    mod when_it_pauses_writes_and_resumes {
        use super::*;
        ends_alike!(true, pauses_writes_and_resumes);
    }

    mod when_it_pauses_writes_and_resumes_while_the_box_holds_a_copy {
        use super::*;
        ends_alike!(false, pauses_writes_and_resumes);
    }

    fn leaves_writes_and_joins_s1_again(box_links: bool) -> Ended {
        let (machines, s2, uid) = setup(box_links);
        leave(&machines.mac, &machines.s1, &uid);
        both_write(&machines);
        let (_uid, token) = machines.s1.add_machine("mac3");
        connect(&machines.mac, &machines.s1, &token);
        machines.sync_all();
        (machines, vec![s2], "mac3")
    }

    mod when_it_leaves_sync_writes_and_joins_s1_again {
        use super::*;
        ends_alike!(true, leaves_writes_and_joins_s1_again);
    }

    mod when_it_leaves_sync_writes_and_joins_s1_again_while_the_box_holds_a_copy {
        use super::*;
        ends_alike!(false, leaves_writes_and_joins_s1_again);
    }

    /// Removed from s1 while it's paused and added there again, the mac
    /// connects as a new machine, its share still due.
    fn pauses_writes_and_is_added_again(box_links: bool) -> Ended {
        let (machines, s2, uid) = setup(box_links);
        pause(&machines.mac);
        both_write(&machines);
        machines.s1.remove(&uid);
        let (_uid, token) = machines.s1.add_machine("mac3");
        connect(&machines.mac, &machines.s1, &token);
        machines.sync_all();
        (machines, vec![s2], "mac3")
    }

    mod when_it_pauses_writes_and_s1_adds_it_again {
        use super::*;
        ends_alike!(true, pauses_writes_and_is_added_again);
    }

    /// The mac leaves s1 for a new s3, and the pc and the box follow it.
    fn leaves_writes_and_joins_s3(box_links: bool) -> Ended {
        let (machines, s2, uid) = setup(box_links);
        leave(&machines.mac, &machines.s1, &uid);
        both_write(&machines);
        let s3 = SyncService::start();
        let (_uid, token) = s3.add_machine("mac3");
        connect(&machines.mac, &s3, &token);
        machines.mac.ok(&["sync", "now"]);
        for (env, name) in [(&machines.pc, "pc3"), (&machines.bx, "box3")] {
            move_to(env, &s3, name);
            env.ok(&["sync", "now"]);
        }
        machines.sync_all();
        (machines, vec![s2, s3], "mac3")
    }

    /// The mac's lines only: what the pc wrote on s1 that the mac never
    /// fetched stays in the pc's backup alone, as it does when the mac goes
    /// from s2 to s3 without returning to s1.
    mod when_it_leaves_sync_writes_and_every_machine_joins_s3 {
        use super::*;
        ends_alike!(false, leaves_writes_and_joins_s3, [MAC_ON_S2, MAC_OUT]);
    }

    /// Every machine goes to s2 and back to s1; the mac, whose share the
    /// others wait for, pauses before it has caught up, writes and resumes.
    fn returns_with_every_machine_pauses_and_resumes(box_links: bool) -> Ended {
        let machines = on_s1(box_links);
        let s2 = SyncService::start();
        for (env, name) in [
            (&machines.mac, "mac"),
            (&machines.pc, "pc"),
            (&machines.bx, "box"),
        ] {
            move_to(env, &s2, name);
            env.ok(&["sync", "now"]);
        }
        machines.sync_all();
        logs(&machines.mac, "s1", MAC_ON_S2);
        logs(&machines.pc, "p1", PC_BEFORE);
        machines.sync_all();
        let uid = move_to(&machines.mac, &machines.s1, "mac2");
        move_to(&machines.pc, &machines.s1, "pc2");
        move_to(&machines.bx, &machines.s1, "box2");
        pause(&machines.mac);
        logs(&machines.mac, "s1", MAC_OUT);
        for env in [&machines.pc, &machines.bx] {
            env.ok(&["sync", "now"]);
        }
        connect(&machines.mac, &machines.s1, &machines.s1.new_token(&uid));
        machines.sync_all();
        logs(&machines.pc, "p1", PC_DURING);
        machines.sync_all();
        (machines, vec![s2], "mac2")
    }

    mod when_every_machine_returns_and_it_pauses_writes_and_resumes {
        use super::*;
        ends_alike!(true, returns_with_every_machine_pauses_and_resumes);
    }

    mod when_every_machine_returns_and_it_pauses_writes_and_resumes_while_the_box_holds_a_copy {
        use super::*;
        ends_alike!(false, returns_with_every_machine_pauses_and_resumes);
    }
}

/// Issue #279: one machine alone goes from s1 to s2 and back, and pauses
/// before it has caught up on s1.
mod given_a_single_machine_pauses_before_it_shares_on_its_return_to_s1 {
    use super::*;

    const OUT: &str = "Written while paused.";
    const AFTER: &str = "Written once resumed.";

    /// The machine, s1, s2, and its identity on s1.
    fn setup() -> (Env, SyncService, SyncService, String) {
        let (s1, s2) = (SyncService::start(), SyncService::start());
        let env = Env::with_session();
        connect(&env, &s1, &s1.add_machine("mac").1);
        env.ok(&["sync", "now"]);
        move_to(&env, &s2, "mac");
        env.ok(&["sync", "now"]);
        let uid = move_to(&env, &s1, "mac2");
        env.ok(&["sync", "disconnect", "--reason", "A pause."]);
        (env, s1, s2, uid)
    }

    mod when_it_logs_a_line_and_resumes {
        use super::*;

        fn act() -> (Env, SyncService, SyncService, String) {
            let (env, s1, s2, uid) = setup();
            logs(&env, "s1", OUT);
            connect(&env, &s1, &s1.new_token(&uid));
            env.ok(&["sync", "now"]);
            (env, s1, s2, uid)
        }

        #[test]
        fn then_it_sends_s1_one_share_carrying_the_line() {
            let (env, s1, _s2, uid) = act();

            let shares = sent(&s1, &uid, "workspace.snapshot", &repo_gid(&env));

            assert_eq!(
                shares
                    .iter()
                    .map(|share| share.to_string().contains(OUT))
                    .collect::<Vec<_>>(),
                [true]
            );
        }

        #[test]
        fn then_it_writes_again() {
            let (env, _s1, _s2, _uid) = act();

            logs(&env, "s1", AFTER);

            assert!(log_texts(&env).contains(&AFTER.to_owned()));
        }
    }
}

/// Issue #280: back on s1, the mac refuses writes to `repo` until `sync
/// now`, so `sync connect` says that comes next.
mod given_the_mac_comes_back_to_s1_with_a_share_due {
    use super::*;

    const NEXT: &str = "Run `orcnotes sync now` next";

    /// The mac on s2, to connect to s1 with the token given.
    fn setup() -> (OnS1, SyncService, String) {
        let machines = on_s1(false);
        let s2 = SyncService::start();
        move_to(&machines.mac, &s2, "mac");
        machines.mac.ok(&["sync", "now"]);
        machines
            .mac
            .ok(&["sync", "disconnect", "--reason", "Moving back."]);
        let (_uid, token) = machines.s1.add_machine("mac2");
        (machines, s2, token)
    }

    fn connected(machines: &OnS1, token: &str, json: bool) -> support::Run {
        let url = machines.s1.url();
        let mut args = vec!["sync", "connect", &url, "--token", token];
        args.push("--share-workspaces");
        if json {
            args.insert(0, "--json");
        }
        machines.mac.ok(&args)
    }

    #[test]
    fn when_it_connects_then_it_says_sync_now_comes_next() {
        let (machines, _s2, token) = setup();

        let run = connected(&machines, &token, false);

        assert!(run.stdout.contains(NEXT), "{}", run.stdout);
    }

    #[test]
    fn when_it_connects_with_json_then_it_names_repo_as_waiting_for_the_catch_up() {
        let (machines, _s2, token) = setup();

        let run = connected(&machines, &token, true);

        assert_eq!(
            run.json()["data"]["waiting_for_catch_up"],
            serde_json::json!(["repo"])
        );
    }

    /// A first connect leaves no share due.
    #[test]
    fn when_a_machine_first_connects_then_it_doesnt_say_sync_now_comes_next() {
        let s1 = SyncService::start();
        let env = Env::with_session();
        let (_uid, token) = s1.add_machine("mac");
        let url = s1.url();

        let run = env.ok(&[
            "sync",
            "connect",
            &url,
            "--token",
            &token,
            "--share-workspaces",
        ]);

        assert!(!run.stdout.contains(NEXT), "{}", run.stdout);
    }
}

#[path = "another_service/later_share_model.rs"]
mod later_share_model;
