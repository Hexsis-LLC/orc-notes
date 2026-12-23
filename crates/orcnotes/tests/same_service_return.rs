//! What a machine wrote after it left a sync service, once it joins the
//! same one again (sync-service FR-041, AC-036, issues #275 and #285),
//! through the in-process service: the mac, whose workspace `repo` is, with
//! the session s1 and the entry e1; the pc, which links `repo`, with the
//! session p1; and the box, which holds `repo` in its copy of the mac.
//!
//! The admin removes the mac or the pc, which leaves sync, writes on in
//! `repo`, and connects again as a new machine. What it wrote since it left
//! is a `WORKSPACE_SHARED_FIRST` sync conflict on every machine, which its
//! agent redoes or drops, and every machine names the mac's first identity
//! as `repo`'s owning machine.
// Only a build that shares workspaces between machines runs these.
#![cfg(feature = "sharing")]

mod support;

use orcnotes_core::clock;
use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;
use support::terminal::{Stdout, TerminalRun, run_at_terminal};

const ORIGIN: &str = "git@github.com:Acme/App.git";
/// What the machine that leaves logs just before the admin removes it: the
/// service has it, but hasn't sent it back.
const BEFORE: &str = "Written just before it left sync.";
/// What it logs after it leaves.
const AWAY: &str = "Written after it left sync.";
/// What it logs after it leaves a second time.
const AWAY_AGAIN: &str = "Written after it left sync again.";
/// What the other machine logs meanwhile.
const MEANWHILE: &str = "Written by the other machine meanwhile.";
/// The title the machine that leaves gives e1, which the pc has moved into
/// p1, and the one the other gives.
const AWAY_TITLE: &str = "Ship the parser, as the machine away has it";
const MEANWHILE_TITLE: &str = "Ship the parser, as the other has it";

/// The machine the admin removes and adds again.
#[derive(Clone, Copy, PartialEq)]
enum Who {
    /// The one that first shared `repo`.
    Mac,
    /// One that links it.
    Pc,
}

struct Machines {
    service: SyncService,
    mac: Env,
    pc: Env,
    bx: Env,
    mac_uid: String,
    pc_uid: String,
}

impl Machines {
    /// Each machine syncs, and the mac and pc once more, so every machine
    /// has received every operation.
    fn sync_all(&self) {
        for env in [&self.mac, &self.pc, &self.bx, &self.mac, &self.pc, &self.bx] {
            env.ok(&["sync", "now"]);
        }
    }

    /// Every machine with its name, the mac first.
    fn named(&self) -> [(&'static str, &Env); 3] {
        [("mac", &self.mac), ("pc", &self.pc), ("box", &self.bx)]
    }

    /// The machine `who`, its session, its first identity, and its name.
    fn of(&self, who: Who) -> (&Env, &str, &str, &str) {
        match who {
            Who::Mac => (&self.mac, "s1", &self.mac_uid, "mac"),
            Who::Pc => (&self.pc, "p1", &self.pc_uid, "pc"),
        }
    }

    /// The other machine that writes in `repo`.
    fn other(&self, who: Who) -> (&Env, &str) {
        match who {
            Who::Mac => (&self.pc, "p1"),
            Who::Pc => (&self.mac, "s1"),
        }
    }

    /// `who` writes `args` in its session.
    fn write(&self, who: Who, args: &[&str]) {
        let (env, session, ..) = self.of(who);
        data_in(env, session, args);
    }

    /// The other machine than `who` writes `args` in its session.
    fn write_other(&self, who: Who, args: &[&str]) {
        let (env, session) = self.other(who);
        data_in(env, session, args);
    }

    /// The pc moves e1 into p1, so it can write to it.
    fn pc_takes_e1(&self) {
        let why = "The pc carries on.";
        data_in(
            &self.pc,
            "p1",
            &["entry", "move", "e1", "--to-session", "p1", "--reason", why],
        );
    }

    /// `who` moves e1 into its session, so it can write to it, and
    /// everything syncs.
    fn takes_e1(&self, who: Who) {
        let (_, session, ..) = self.of(who);
        let why = "It carries on.";
        self.write(
            who,
            &[
                "entry",
                "move",
                "e1",
                "--to-session",
                session,
                "--reason",
                why,
            ],
        );
        self.sync_all();
    }

    /// The admin removes the identity `uid` of `who`, which learns of it
    /// and leaves sync.
    fn leave(&self, who: Who, uid: &str) {
        let (env, ..) = self.of(who);
        self.service.remove(uid);
        env.ok(&["sync", "status"]);
        env.ok(&["sync", "disconnect", "--reason", "Removed from sync."]);
    }

    /// The admin adds `who` again, which connects as the new machine: its
    /// identity.
    fn join(&self, who: Who) -> String {
        let (env, _, _, name) = self.of(who);
        let (uid, token) = self.service.add_machine(name);
        connect(env, &self.service, &token);
        uid
    }
}

fn set_origin(env: &Env) {
    std::fs::write(
        env.repo.join(".git/config"),
        format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {ORIGIN}\n"),
    )
    .unwrap();
}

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

/// The three machines, every one caught up.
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
    pc.ok(&["workspace", "link", "repo", "--reason", "Work from the pc."]);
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

/// `who` leaves sync, having logged [`BEFORE`], then logs [`AWAY`].
fn away(who: Who) -> Machines {
    let machines = setup();
    machines.write(who, &["log", "add", BEFORE]);
    let uid = machines.of(who).2.to_owned();
    machines.leave(who, &uid);
    machines.write(who, &["log", "add", AWAY]);
    machines
}

/// [`away`], then `who` joins again and everything syncs.
fn returned(who: Who) -> Machines {
    let machines = away(who);
    machines.join(who);
    machines.sync_all();
    machines
}

/// [`away`], both machines renaming e1 and the other logging [`MEANWHILE`],
/// then `who` joins again and everything syncs.
fn returned_after_a_clash(who: Who) -> Machines {
    let machines = away(who);
    machines.pc_takes_e1();
    machines.write(who, &["entry", "edit", "e1", "--title", AWAY_TITLE]);
    machines.write_other(who, &["log", "add", MEANWHILE]);
    machines.write_other(who, &["entry", "edit", "e1", "--title", MEANWHILE_TITLE]);
    machines.join(who);
    machines.sync_all();
    machines
}

/// `who`'s agent settles every conflict `who` lists, `how`, and everything
/// syncs.
fn settle(machines: &Machines, who: Who, how: &str) {
    let (env, ..) = machines.of(who);
    for conflict in conflicts(env) {
        let id = conflict["id"].as_str().unwrap();
        env.ok(&[
            "sync",
            "settle",
            id,
            how,
            "--reason",
            "Settled by its agent.",
        ]);
    }
    machines.sync_all();
}

/// Runs a command with `--json`, whatever its outcome.
fn envelope(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    env.run(&all).json()
}

/// Runs a command with `--json`, requiring success, and returns its data.
fn data(env: &Env, args: &[&str]) -> Value {
    let answer = envelope(env, args);
    assert_eq!(answer["ok"], true, "{args:?}: {answer}");
    answer["data"].clone()
}

fn data_in(env: &Env, session: &str, args: &[&str]) -> Value {
    let mut all = vec!["--session", session];
    all.extend_from_slice(args);
    data(env, &all)
}

/// `args` read of `repo`: in its own database, or on the box in its copy
/// of the mac.
fn read(machines: &Machines, env: &Env, args: &[&str]) -> Value {
    let mut all = Vec::new();
    if std::ptr::eq(env, &machines.bx) {
        all.extend(["--machine", "mac", "--workspace", "repo"]);
    }
    all.extend_from_slice(args);
    data(env, &all)
}

/// How many log lines of `repo` with the text `text` the mac, the pc and
/// the box hold.
fn lines(machines: &Machines, text: &str) -> [usize; 3] {
    [&machines.mac, &machines.pc, &machines.bx].map(|env| {
        read(machines, env, &["log"])["log_lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|line| line["text"] == text)
            .count()
    })
}

/// e1's title on the mac, the pc and the box.
fn titles(machines: &Machines) -> [String; 3] {
    [&machines.mac, &machines.pc, &machines.bx].map(|env| {
        read(machines, env, &["entry", "show", "e1"])["entry"]["title"]
            .as_str()
            .unwrap()
            .to_owned()
    })
}

/// The unsettled sync conflicts `env` lists.
fn conflicts(env: &Env) -> Vec<Value> {
    data(env, &["sync", "show"])["conflicts"]
        .as_array()
        .unwrap()
        .clone()
}

/// The code of each unsettled sync conflict the mac, the pc and the box
/// list.
fn conflict_codes(machines: &Machines) -> [Vec<String>; 3] {
    [&machines.mac, &machines.pc, &machines.bx].map(|env| {
        conflicts(env)
            .iter()
            .map(|conflict| conflict["code"].as_str().unwrap().to_owned())
            .collect()
    })
}

/// One `WORKSPACE_SHARED_FIRST` on each machine.
fn one_each() -> [Vec<String>; 3] {
    [(); 3].map(|()| vec!["WORKSPACE_SHARED_FIRST".to_owned()])
}

/// The ID of the machine the mac, the pc and the box name as `repo`'s
/// owning machine.
fn owners(machines: &Machines) -> [Value; 3] {
    [&machines.mac, &machines.pc, &machines.bx].map(|env| {
        let all = ["--json", "workspace", "list", "--all-machines"];
        let listed = env.run_with(&env.outside(), &all, &[]).json();
        listed["data"]["workspaces"]
            .as_array()
            .unwrap_or_else(|| panic!("{listed}"))
            .iter()
            .find(|row| row["name"] == "repo")
            .map(|row| row["linked"]["owning_machine"]["id"].clone())
            .unwrap_or_else(|| panic!("{listed}"))
    })
}

/// The snapshots of `repo` the machine `uid` sent the service.
fn snapshots_of(machines: &Machines, uid: &str) -> Vec<Value> {
    let conn = rusqlite::Connection::open(machines.service.database()).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT o.envelope FROM operations o JOIN machines m ON m.id = o.machine_id
              WHERE m.uid = ?1 AND o.kind = 'workspace.snapshot' ORDER BY o.seq",
        )
        .unwrap();
    stmt.query_map([uid], |row| row.get::<_, String>(0))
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

/// `who`'s connect as a new machine, refused or not.
fn try_join(machines: &Machines, who: Who) -> Value {
    let (env, _, _, name) = machines.of(who);
    let (_, token) = machines.service.add_machine(name);
    let args = connect_args(&machines.service, &token);
    envelope(env, &args.iter().map(String::as_str).collect::<Vec<_>>())
}

/// `who`'s connect as a new machine at a terminal, where the person
/// abandons its unsent writes to `repo`.
fn join_abandoning(machines: &Machines, who: Who) -> TerminalRun {
    let (env, _, _, name) = machines.of(who);
    let (_, token) = machines.service.add_machine(name);
    let mut args = connect_args(&machines.service, &token);
    args.push("--abandon-unsent".to_owned());
    let run = run_at_terminal(
        env,
        &env.repo,
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
        b"repo\n",
        Stdout::Terminal,
    );
    assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    run
}

/// The tests of the machine `$who`, the mac or the pc, alike.
macro_rules! given_a_machine_writes_after_it_left {
    ($given:ident, $clash:ident, $twice:ident, $silent:ident, $who:expr) => {
        mod $given {
            use super::*;

            mod when_it_joins_again {
                use super::*;

                #[test]
                fn then_every_machine_lists_one_workspace_shared_first() {
                    let machines = returned($who);

                    assert_eq!(conflict_codes(&machines), one_each());
                }

                #[test]
                fn then_the_conflict_says_it_wrote_that_out_of_sync() {
                    let machines = returned($who);

                    let (env, ..) = machines.of($who);
                    let listed = conflicts(env);
                    assert!(
                        listed[0]["message"]
                            .as_str()
                            .unwrap()
                            .contains("what it wrote while it was out of sync"),
                        "{listed:?}"
                    );
                }

                #[test]
                fn then_no_machine_holds_its_line_in_repo_yet() {
                    let machines = returned($who);

                    assert_eq!(lines(&machines, AWAY), [0; 3]);
                }

                #[test]
                fn then_every_machine_holds_the_line_it_sent_before_once() {
                    let machines = returned($who);

                    assert_eq!(lines(&machines, BEFORE), [1; 3]);
                }

                #[test]
                fn then_every_machine_names_the_macs_first_identity_as_the_owner() {
                    let machines = returned($who);

                    assert_eq!(
                        owners(&machines),
                        [(); 3].map(|()| machines.mac_uid.clone())
                    );
                }

                #[test]
                fn then_it_backs_up_its_database_with_its_line() {
                    let machines = returned($who);

                    let (env, ..) = machines.of($who);
                    let held: Vec<i64> = backups(env, "replace")
                        .iter()
                        .map(|backup| {
                            rusqlite::Connection::open(backup)
                                .unwrap()
                                .query_row(
                                    "SELECT COUNT(*) FROM log_lines WHERE text = ?1",
                                    [AWAY],
                                    |row| row.get(0),
                                )
                                .unwrap()
                        })
                        .collect();

                    assert_eq!(held, [1]);
                }
            }

            #[test]
            fn when_its_agent_redoes_them_then_every_machine_holds_its_line_once() {
                let machines = returned($who);

                settle(&machines, $who, "--redo");

                assert_eq!(lines(&machines, AWAY), [1; 3]);
            }

            #[test]
            fn when_its_agent_drops_them_then_no_machine_holds_its_line() {
                let machines = returned($who);

                settle(&machines, $who, "--drop");

                assert_eq!(lines(&machines, AWAY), [0; 3]);
            }

            #[test]
            fn when_its_agent_settles_them_then_no_machine_lists_a_conflict() {
                let machines = returned($who);

                settle(&machines, $who, "--redo");

                assert_eq!(
                    conflict_codes(&machines),
                    [(); 3].map(|()| Vec::<String>::new())
                );
            }

            #[test]
            fn when_it_writes_before_it_catches_up_then_it_is_refused_as_not_linked() {
                let machines = away($who);
                machines.join($who);
                let (env, session, ..) = machines.of($who);

                let refused = envelope(env, &["--session", session, "log", "add", MEANWHILE]);

                assert_eq!(
                    refused["error"]["code"], "WORKSPACE_NOT_LINKED",
                    "{refused}"
                );
            }

            #[test]
            fn when_it_runs_sync_now_once_then_it_lists_the_conflict() {
                let machines = away($who);
                machines.join($who);
                let (env, ..) = machines.of($who);

                env.ok(&["sync", "now"]);

                assert_eq!(conflicts(env).len(), 1);
            }

            #[test]
            fn when_it_writes_after_it_caught_up_then_every_machine_holds_that_line_once() {
                let machines = returned($who);

                machines.write($who, &["log", "add", MEANWHILE]);
                machines.sync_all();

                assert_eq!(lines(&machines, MEANWHILE), [1; 3]);
            }

            /// Left before this was kept, as by an earlier build.
            #[test]
            fn when_it_joins_again_with_nothing_kept_then_no_machine_lists_a_conflict() {
                let machines = away($who);
                let (env, ..) = machines.of($who);
                env.sql("DELETE FROM sync_state WHERE key LIKE 'left:%'");

                machines.join($who);
                machines.sync_all();

                assert_eq!(
                    conflict_codes(&machines),
                    [(); 3].map(|()| Vec::<String>::new())
                );
            }
        }

        mod $clash {
            use super::*;

            #[test]
            fn when_it_joins_again_then_every_machine_lists_one_workspace_shared_first() {
                let machines = returned_after_a_clash($who);

                assert_eq!(conflict_codes(&machines), one_each());
            }

            #[test]
            fn when_it_joins_again_then_every_machine_keeps_the_others_title() {
                let machines = returned_after_a_clash($who);

                assert_eq!(titles(&machines), [MEANWHILE_TITLE; 3]);
            }

            #[test]
            fn when_its_agent_redoes_them_then_every_machine_holds_its_line_once() {
                let machines = returned_after_a_clash($who);

                settle(&machines, $who, "--redo");

                assert_eq!(lines(&machines, AWAY), [1; 3]);
            }

            #[test]
            fn when_its_agent_redoes_them_then_every_machine_holds_the_others_line_once() {
                let machines = returned_after_a_clash($who);

                settle(&machines, $who, "--redo");

                assert_eq!(lines(&machines, MEANWHILE), [1; 3]);
            }

            #[test]
            fn when_its_agent_redoes_them_then_every_machine_keeps_the_others_title() {
                let machines = returned_after_a_clash($who);

                settle(&machines, $who, "--redo");

                assert_eq!(titles(&machines), [MEANWHILE_TITLE; 3]);
            }

            #[test]
            fn when_its_agent_drops_them_then_every_machine_holds_the_others_line_once() {
                let machines = returned_after_a_clash($who);

                settle(&machines, $who, "--drop");

                assert_eq!(lines(&machines, MEANWHILE), [1; 3]);
            }
        }

        mod $twice {
            use super::*;

            /// Back, its conflict redone, it's removed again, and logs
            /// [`AWAY_AGAIN`] before it joins once more.
            fn act() -> Machines {
                let machines = away($who);
                let uid = machines.join($who);
                machines.sync_all();
                settle(&machines, $who, "--redo");
                machines.leave($who, &uid);
                machines.write($who, &["log", "add", AWAY_AGAIN]);
                machines.join($who);
                machines.sync_all();
                machines
            }

            #[test]
            fn then_every_machine_lists_one_workspace_shared_first() {
                let machines = act();

                assert_eq!(conflict_codes(&machines), one_each());
            }

            #[test]
            fn then_every_machine_holds_the_first_line_once() {
                let machines = act();

                assert_eq!(lines(&machines, AWAY), [1; 3]);
            }

            #[test]
            fn then_every_machine_names_the_macs_first_identity_as_the_owner() {
                let machines = act();

                assert_eq!(
                    owners(&machines),
                    [(); 3].map(|()| machines.mac_uid.clone())
                );
            }

            #[test]
            fn when_its_agent_redoes_the_second_then_every_machine_holds_its_line_once() {
                let machines = act();

                settle(&machines, $who, "--redo");

                assert_eq!(lines(&machines, AWAY_AGAIN), [1; 3]);
            }

            /// It leaves again before it ever caught up, so neither its new
            /// link nor its first line reached the service, and a person
            /// abandons what waits unsent.
            #[test]
            fn when_it_never_caught_up_between_then_its_redo_brings_both_lines_once() {
                let machines = away($who);
                let uid = machines.join($who);
                machines.leave($who, &uid);
                machines.write($who, &["log", "add", AWAY_AGAIN]);
                join_abandoning(&machines, $who);
                machines.sync_all();

                settle(&machines, $who, "--redo");

                assert_eq!(
                    [lines(&machines, AWAY), lines(&machines, AWAY_AGAIN)],
                    [[1; 3]; 2]
                );
            }

            /// Its first conflict stays open over the second return.
            #[test]
            fn when_it_leaves_with_the_first_unsettled_then_redoing_both_brings_each_line_once() {
                let machines = away($who);
                let uid = machines.join($who);
                machines.sync_all();
                machines.leave($who, &uid);
                machines.write($who, &["log", "add", AWAY_AGAIN]);
                machines.join($who);
                machines.sync_all();

                settle(&machines, $who, "--redo");

                assert_eq!(
                    [lines(&machines, AWAY), lines(&machines, AWAY_AGAIN)],
                    [[1; 3]; 2]
                );
            }
        }

        mod $silent {
            use super::*;

            /// It leaves with [`BEFORE`] sent, writes nothing while the
            /// other logs [`MEANWHILE`], and joins again: its identity.
            fn act() -> (Machines, String) {
                let machines = setup();
                machines.write($who, &["log", "add", BEFORE]);
                let uid = machines.of($who).2.to_owned();
                machines.leave($who, &uid);
                machines.write_other($who, &["log", "add", MEANWHILE]);
                let new = machines.join($who);
                machines.sync_all();
                (machines, new)
            }

            #[test]
            fn then_it_sends_no_snapshot_of_repo() {
                let (machines, new) = act();

                assert_eq!(snapshots_of(&machines, &new), Vec::<Value>::new());
            }

            #[test]
            fn then_no_machine_lists_a_conflict() {
                let (machines, _) = act();

                assert_eq!(
                    conflict_codes(&machines),
                    [(); 3].map(|()| Vec::<String>::new())
                );
            }

            #[test]
            fn then_every_machine_holds_the_others_line_once() {
                let (machines, _) = act();

                assert_eq!(lines(&machines, MEANWHILE), [1; 3]);
            }

            #[test]
            fn then_every_machine_names_the_macs_first_identity_as_the_owner() {
                let (machines, _) = act();

                assert_eq!(
                    owners(&machines),
                    [(); 3].map(|()| machines.mac_uid.clone())
                );
            }
        }
    };
}

given_a_machine_writes_after_it_left!(
    given_the_mac_writes_after_it_left_sync,
    given_the_mac_and_the_pc_both_write_while_the_mac_is_away,
    given_the_mac_leaves_sync_and_joins_again_twice,
    given_the_mac_writes_nothing_after_it_left_sync,
    Who::Mac
);

given_a_machine_writes_after_it_left!(
    given_the_pc_writes_after_it_left_sync,
    given_the_pc_and_the_mac_both_write_while_the_pc_is_away,
    given_the_pc_leaves_sync_and_joins_again_twice,
    given_the_pc_writes_nothing_after_it_left_sync,
    Who::Pc
);

/// The backups of `env`'s database taken to `why`.
fn backups(env: &Env, why: &str) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(&env.data)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(&format!("orcnotes.db.backup-{why}-"))
        })
        .collect()
}

/// The pc logs [`BEFORE`] and starts e1 while it can't reach the service,
/// then leaves with both unsent, and logs [`AWAY`] and finishes e1.
mod given_the_pc_left_with_unsent_writes_and_wrote_on {
    use super::*;

    fn setup() -> Machines {
        let machines = super::setup();
        machines.pc_takes_e1();
        machines.sync_all();
        go_offline(&machines.pc);
        machines.write(Who::Pc, &["log", "add", BEFORE]);
        machines.write(
            Who::Pc,
            &["entry", "edit", "e1", "--title", MEANWHILE_TITLE],
        );
        machines.leave(Who::Pc, &machines.pc_uid);
        machines.write(Who::Pc, &["log", "add", AWAY]);
        machines.write(Who::Pc, &["entry", "edit", "e1", "--title", AWAY_TITLE]);
        machines
    }

    #[test]
    fn when_it_joins_again_then_it_is_refused_as_sync_linked_unsent() {
        let machines = setup();

        let refused = try_join(&machines, Who::Pc);

        assert_eq!(refused["error"]["code"], "SYNC_LINKED_UNSENT", "{refused}");
    }

    #[test]
    fn when_it_joins_again_then_the_refusal_names_abandon_unsent() {
        let machines = setup();

        let refused = try_join(&machines, Who::Pc);

        assert!(
            refused["error"]["message"]
                .as_str()
                .unwrap()
                .contains("--abandon-unsent"),
            "{refused}"
        );
    }

    mod when_a_person_abandons_them_and_it_joins_again {
        use super::*;

        fn act() -> Machines {
            let machines = setup();
            join_abandoning(&machines, Who::Pc);
            machines.sync_all();
            machines
        }

        #[test]
        fn then_every_machine_lists_one_workspace_shared_first() {
            let machines = act();

            assert_eq!(conflict_codes(&machines), one_each());
        }

        #[test]
        fn then_its_redo_brings_the_unsent_line_once() {
            let machines = act();

            settle(&machines, Who::Pc, "--redo");

            assert_eq!(lines(&machines, BEFORE), [1; 3]);
        }

        #[test]
        fn then_its_redo_brings_the_later_line_once() {
            let machines = act();

            settle(&machines, Who::Pc, "--redo");

            assert_eq!(lines(&machines, AWAY), [1; 3]);
        }

        #[test]
        fn then_its_redo_brings_the_last_title() {
            let machines = act();

            settle(&machines, Who::Pc, "--redo");

            assert_eq!(titles(&machines), [AWAY_TITLE; 3]);
        }
    }
}

/// The pc pauses, logs [`AWAY`], and resumes as the machine it was.
mod given_the_pc_pauses_and_writes {
    use super::*;

    fn paused() -> Machines {
        let machines = setup();
        machines
            .pc
            .ok(&["sync", "disconnect", "--reason", "Off for the day."]);
        machines.write(Who::Pc, &["log", "add", AWAY]);
        machines
    }

    mod when_it_resumes {
        use super::*;

        fn act() -> Machines {
            let machines = paused();
            let token = machines.service.new_token(&machines.pc_uid);
            connect(&machines.pc, &machines.service, &token);
            machines.sync_all();
            machines
        }

        #[test]
        fn then_every_machine_holds_its_line_once() {
            let machines = act();

            assert_eq!(lines(&machines, AWAY), [1; 3]);
        }

        #[test]
        fn then_no_machine_lists_a_conflict() {
            let machines = act();

            assert_eq!(
                conflict_codes(&machines),
                [(); 3].map(|()| Vec::<String>::new())
            );
        }
    }

    /// The admin removes it while it's paused.
    #[test]
    fn when_it_is_removed_and_connects_as_a_new_machine_then_it_is_refused_as_sync_linked_unsent() {
        let machines = paused();
        machines.service.remove(&machines.pc_uid);

        let refused = try_join(&machines, Who::Pc);

        assert_eq!(refused["error"]["code"], "SYNC_LINKED_UNSENT", "{refused}");
    }
}

/// The pc logs [`AWAY`] while it can't reach the service, and the admin
/// removes it; it never disconnects.
mod given_the_pc_is_removed_with_an_unsent_line_and_never_disconnects {
    use super::*;

    #[test]
    fn when_it_connects_as_a_new_machine_then_it_is_refused_as_sync_linked_unsent() {
        let machines = setup();
        go_offline(&machines.pc);
        machines.write(Who::Pc, &["log", "add", AWAY]);
        machines.service.remove(&machines.pc_uid);
        machines.pc.ok(&["sync", "status"]);

        let refused = try_join(&machines, Who::Pc);

        assert_eq!(refused["error"]["code"], "SYNC_LINKED_UNSENT", "{refused}");
    }

    /// Once it knows it was removed, it writes nothing it could lose.
    #[test]
    fn when_it_writes_again_then_it_is_refused_as_machine_removed() {
        let machines = setup();
        machines.service.remove(&machines.pc_uid);
        machines.pc.ok(&["sync", "status"]);

        let refused = envelope(&machines.pc, &["--session", "p1", "log", "add", AWAY]);

        assert_eq!(
            refused["error"]["code"], "SYNC_MACHINE_REMOVED",
            "{refused}"
        );
    }
}

#[test]
fn given_the_pc_wrote_after_it_left_sync_when_it_joins_again_then_the_connect_says_repo_waits() {
    let machines = away(Who::Pc);

    let joined = try_join(&machines, Who::Pc);

    assert_eq!(
        joined["data"]["waiting_for_catch_up"],
        serde_json::json!(["repo"]),
        "{joined}"
    );
}

/// The pc joins again and its share reaches the service, but the admin
/// removes it once more before the service sends the share back.
mod given_the_pc_leaves_again_before_its_share_comes_back {
    use super::*;

    #[test]
    fn when_it_joins_once_more_then_every_machine_lists_one_workspace_shared_first() {
        let machines = away(Who::Pc);
        let uid = machines.join(Who::Pc);
        let files = orcnotes_core::sync::settings::Files::in_dir(&machines.pc.data);
        orcnotes::linked::rejoin(&machines.pc.data).unwrap();
        orcnotes_sync_client::send::send(&files, orcnotes_sync_client::INTERACTIVE, true);
        machines.leave(Who::Pc, &uid);

        machines.join(Who::Pc);
        machines.sync_all();

        assert_eq!(conflict_codes(&machines), one_each());
    }
}

/// The pc adds an entry whose body is too large for one operation after it
/// leaves, so its share goes in parts.
mod given_the_pc_adds_a_large_entry_after_it_left_sync {
    use super::*;

    fn act() -> Machines {
        let machines = away(Who::Pc);
        let dir = tempfile::tempdir().unwrap();
        let body = dir.path().join("body.md");
        std::fs::write(&body, "Parse it. ".repeat(300 * 1024 / 10)).unwrap();
        machines.write(
            Who::Pc,
            &[
                "entry",
                "add",
                "Parse the large file",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--body-file",
                &body.to_string_lossy(),
            ],
        );
        machines.join(Who::Pc);
        machines.sync_all();
        machines
    }

    #[test]
    fn when_it_joins_again_then_every_machine_lists_one_workspace_shared_first() {
        let machines = act();

        assert_eq!(conflict_codes(&machines), one_each());
    }

    #[test]
    fn when_its_agent_redoes_it_then_every_machine_holds_the_entry() {
        let machines = act();

        settle(&machines, Who::Pc, "--redo");

        let held = [&machines.mac, &machines.pc, &machines.bx]
            .map(|env| read(&machines, env, &["entry", "show", "e2"])["entry"]["title"].clone());
        assert_eq!(held, ["Parse the large file"; 3]);
    }
}

/// Every machine moves to s2 and back to s1 as a new machine there, the mac
/// first, so its share on its return decides `repo` on s1.
mod given_every_machine_came_back_to_s1_from_s2 {
    use super::*;

    /// The machines, s2, and the mac's identity on s1 now.
    fn setup() -> (Machines, SyncService, String) {
        let machines = super::setup();
        let s2 = SyncService::start();
        for (name, env) in machines.named() {
            move_to(env, &s2, name);
        }
        machines.sync_all();
        // The checkpoint p1 opened as it listed its pending instructions,
        // which no operation carries, is a conflict on s2.
        settle(&machines, Who::Pc, "--drop");
        let mut macs = None;
        for (name, env) in machines.named() {
            let uid = move_to(env, &machines.service, &format!("{name}2"));
            macs.get_or_insert(uid);
        }
        machines.sync_all();
        (machines, s2, macs.unwrap())
    }

    /// `env` pauses where it is and connects to `service` as `name`, and
    /// catches up: its identity.
    fn move_to(env: &Env, service: &SyncService, name: &str) -> String {
        env.ok(&["sync", "disconnect", "--reason", "Moving."]);
        let (uid, token) = service.add_machine(name);
        connect(env, service, &token);
        env.ok(&["sync", "now"]);
        uid
    }

    mod when_the_mac_is_removed_writes_and_joins_again {
        use super::*;

        fn act() -> (Machines, SyncService, String) {
            let (machines, s2, uid) = setup();
            machines.leave(Who::Mac, &uid);
            machines.write(Who::Mac, &["log", "add", AWAY]);
            let (_, token) = machines.service.add_machine("mac3");
            connect(&machines.mac, &machines.service, &token);
            machines.sync_all();
            (machines, s2, uid)
        }

        #[test]
        fn then_every_machine_names_the_identity_whose_share_decided_it() {
            let (machines, _s2, uid) = act();

            assert_eq!(owners(&machines), [uid.clone(), uid.clone(), uid]);
        }

        #[test]
        fn then_every_machine_lists_one_workspace_shared_first() {
            let (machines, _s2, _) = act();

            assert_eq!(conflict_codes(&machines), one_each());
        }
    }

    /// The machine that first shared it keeps a row for that identity, which
    /// is itself, so on another service it shares `repo` as before.
    #[test]
    fn when_the_mac_joined_s1_again_and_all_move_to_s2_then_all_name_the_macs_new_identity() {
        let machines = returned(Who::Mac);
        settle(&machines, Who::Mac, "--redo");
        let s2 = SyncService::start();
        let mut macs = None;
        for (name, env) in machines.named() {
            macs.get_or_insert(move_to(env, &s2, name));
        }
        machines.sync_all();

        assert_eq!(owners(&machines), [(); 3].map(|()| macs.clone().unwrap()));
    }
}

/// A delete erases what the mac kept of `repo`, which holds its text.
#[test]
fn given_the_mac_left_sync_when_it_deletes_repo_then_it_keeps_nothing_of_it() {
    let machines = away(Who::Mac);
    let mut store = orcnotes_core::Store::open(&machines.mac.data).unwrap();

    orcnotes_core::deletion::delete(&mut store, "repo").unwrap();

    let kept: i64 = store
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM sync_state WHERE key LIKE 'left:%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(kept, 0);
}

/// Where the share of what a machine wrote away stands when the admin
/// removes the machine again (round 1 of #294's review).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Share {
    /// It joined, and never ran `sync now`.
    NotRecorded,
    /// Recorded by the `sync now` that learns it's removed.
    NotSent,
    /// The service has it, and hasn't sent it back.
    NotBack,
    /// It's a conflict on every machine.
    Unsettled,
    /// Its agent redid it, which hasn't reached the service.
    RedoneUnsent,
    /// Its agent dropped it, which hasn't reached the service.
    DroppedUnsent,
}

/// Whether e1 clashes with what the other machine gave it meanwhile.
#[derive(Clone, Copy, PartialEq)]
enum Titles {
    Alike,
    Clash,
}

/// `who` leaves sync, logs [`AWAY`], joins again, and is removed again
/// while the share of that line stands at `share`.
fn left_again(who: Who, share: Share, titles: Titles) -> Machines {
    let machines = away(who);
    if titles == Titles::Clash {
        machines.pc_takes_e1();
        machines.write(who, &["entry", "edit", "e1", "--title", AWAY_TITLE]);
        machines.write_other(who, &["entry", "edit", "e1", "--title", MEANWHILE_TITLE]);
    }
    let uid = machines.join(who);
    leave_with(&machines, who, &uid, share);
    machines
}

/// The admin removes `who`, now the identity `uid`, while its share stands
/// at `share`.
fn leave_with(machines: &Machines, who: Who, uid: &str, share: Share) {
    bring_share_to(machines, who, share);
    machines.leave(who, uid);
}

/// `who`, connected again, brings its share to where `share` says.
fn bring_share_to(machines: &Machines, who: Who, share: Share) {
    let (env, ..) = machines.of(who);
    match share {
        Share::NotRecorded => {}
        Share::NotSent => {
            orcnotes::linked::rejoin(&env.data).unwrap();
        }
        Share::NotBack => {
            let files = orcnotes_core::sync::settings::Files::in_dir(&env.data);
            orcnotes::linked::rejoin(&env.data).unwrap();
            orcnotes_sync_client::send::send(&files, orcnotes_sync_client::INTERACTIVE, true);
        }
        Share::Unsettled => machines.sync_all(),
        Share::RedoneUnsent | Share::DroppedUnsent => {
            machines.sync_all();
            go_offline(env);
            let how = match share {
                Share::RedoneUnsent => "--redo",
                _ => "--drop",
            };
            for conflict in conflicts(env) {
                let id = conflict["id"].as_str().unwrap();
                env.ok(&["sync", "settle", id, how, "--reason", "Settled offline."]);
            }
        }
    }
}

/// `who` joins again, the person abandoning its unsent writes where the
/// connect asks for it, and everything syncs.
fn back(machines: &Machines, who: Who) {
    join_anyway(machines, who);
    machines.sync_all();
}

/// `who` joins again, the person abandoning its unsent writes where the
/// connect asks for it: its identity.
fn join_anyway(machines: &Machines, who: Who) -> String {
    let (env, _, _, name) = machines.of(who);
    let (uid, token) = machines.service.add_machine(name);
    connect_anyway(env, &machines.service, &token);
    uid
}

/// Connects `env`, the person abandoning its unsent writes where the
/// connect asks for it.
fn connect_anyway(env: &Env, service: &SyncService, token: &str) {
    let mut args = connect_args(service, token);
    let joined = envelope(env, &args.iter().map(String::as_str).collect::<Vec<_>>());
    if joined["ok"] == true {
        return;
    }
    args.push("--abandon-unsent".to_owned());
    let run = run_at_terminal(
        env,
        &env.repo,
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
        b"repo\n",
        Stdout::Terminal,
    );
    assert_eq!(run.code, 0, "{}{}{}", run.terminal, run.stdout, run.stderr);
}

/// `who` moves to `service`, paused or out of sync, the person abandoning
/// its unsent writes where the connect asks for it.
fn move_on(env: &Env, service: &SyncService, name: &str) {
    // Refused when it left sync already, which is as good.
    env.run(&["sync", "disconnect", "--reason", "Moving."]);
    let (_, token) = service.add_machine(name);
    connect_anyway(env, service, &token);
}

/// Every machine moves to a new service, `first` before the others, and
/// everything syncs there: the service.
fn all_move(machines: &Machines, first: Who) -> SyncService {
    let s2 = SyncService::start();
    // Those still on s1 have had back what they wrote.
    for (_, env) in machines.named() {
        env.run(&["sync", "now"]);
        env.run(&["sync", "now"]);
    }
    let mut order = machines.named();
    if first == Who::Pc {
        order.swap(0, 1);
    }
    for (name, env) in order {
        move_on(env, &s2, name);
        env.ok(&["sync", "now"]);
    }
    machines.sync_all();
    machines.sync_all();
    s2
}

/// Every machine redoes each conflict it can settle, until none is left.
fn redo_all(machines: &Machines) {
    for _ in 0..4 {
        for env in [&machines.mac, &machines.pc] {
            for conflict in conflicts(env) {
                let id = conflict["id"].as_str().unwrap_or_default();
                env.run(&["sync", "settle", id, "--redo", "--reason", "Bring it back."]);
            }
            env.ok(&["sync", "now"]);
        }
        machines.sync_all();
    }
}

/// Whether each machine lists a conflict it isn't too late to settle that
/// names `text`.
fn conflicts_naming(machines: &Machines, text: &str) -> [bool; 3] {
    [&machines.mac, &machines.pc, &machines.bx].map(|env| {
        conflicts(env).iter().any(|conflict| {
            conflict["earlier_service"] != true && conflict.to_string().contains(text)
        })
    })
}

/// The tests of `$who` removed again while its share stands at `$share`.
macro_rules! given_a_machine_left_again {
    ($given:ident, $who:expr, $share:expr) => {
        mod $given {
            use super::*;

            #[test]
            fn when_it_joins_once_more_and_its_agent_redoes_it_then_every_machine_holds_the_line_once()
             {
                let machines = left_again($who, $share, Titles::Alike);

                back(&machines, $who);
                redo_all(&machines);

                assert_eq!(lines(&machines, AWAY), [1; 3]);
            }

            #[test]
            fn when_it_writes_on_and_joins_once_more_and_its_agent_redoes_it_then_every_machine_holds_both_lines_once()
             {
                let machines = left_again($who, $share, Titles::Alike);

                machines.write($who, &["log", "add", AWAY_AGAIN]);
                back(&machines, $who);
                redo_all(&machines);

                assert_eq!(
                    [lines(&machines, AWAY), lines(&machines, AWAY_AGAIN)],
                    [[1; 3]; 2]
                );
            }

            #[test]
            fn when_its_connect_is_refused_then_it_keeps_what_it_held() {
                let machines = left_again($who, $share, Titles::Alike);
                let (env, ..) = machines.of($who);
                let held = lines(&machines, AWAY);

                let joined = try_join(&machines, $who);

                if joined["ok"] != true {
                    assert_eq!(joined["error"]["code"], "SYNC_LINKED_UNSENT", "{joined}");
                    assert_eq!(lines(&machines, AWAY), held);
                    assert_eq!(connected_to(env), None);
                }
            }
        }
    };
}

/// The address of the service `env` is connected to, if it is.
fn connected_to(env: &Env) -> Option<String> {
    orcnotes_core::sync::settings::Files::in_dir(&env.data)
        .connection()
        .unwrap()
        .map(|connection| connection.service.url)
}

/// The tests of `$who` removed again while its share stands at `$share`,
/// undecided, so what it wrote is still its own to keep.
macro_rules! given_a_machine_left_again_undecided {
    ($given:ident, $who:expr, $share:expr) => {
        mod $given {
            use super::*;

            #[test]
            fn then_it_holds_its_line() {
                let machines = left_again($who, $share, Titles::Alike);

                let held = lines(&machines, AWAY)[if $who == Who::Mac { 0 } else { 1 }];

                assert_eq!(held, 1);
            }

            #[test]
            fn when_every_machine_moves_to_s2_and_redoes_then_every_machine_holds_the_line_once() {
                let machines = left_again($who, $share, Titles::Alike);

                let _s2 = all_move(&machines, Who::Mac);
                redo_all(&machines);

                assert_eq!(lines(&machines, AWAY), [1; 3]);
            }

            #[test]
            fn when_every_machine_moves_to_s2_the_pc_first_and_redoes_then_every_machine_holds_the_line_once()
             {
                let machines = left_again($who, $share, Titles::Alike);

                let _s2 = all_move(&machines, Who::Pc);
                redo_all(&machines);

                assert_eq!(lines(&machines, AWAY), [1; 3]);
            }

            #[test]
            fn when_its_title_clashed_and_it_joins_once_more_then_every_machine_lists_the_title() {
                let machines = left_again($who, $share, Titles::Clash);

                back(&machines, $who);

                assert_eq!(conflicts_naming(&machines, AWAY_TITLE), [true; 3]);
            }

            #[test]
            fn when_its_title_clashed_and_every_machine_moves_to_s2_then_every_machine_lists_or_holds_the_title()
             {
                let machines = left_again($who, $share, Titles::Clash);

                let _s2 = all_move(&machines, Who::Mac);

                let listed = conflicts_naming(&machines, AWAY_TITLE);
                let held = titles(&machines).map(|title| title == AWAY_TITLE);
                assert_eq!([0, 1, 2].map(|at| listed[at] || held[at]), [true; 3]);
            }

            #[test]
            fn when_it_leaves_twice_more_and_its_agent_redoes_it_then_every_machine_holds_the_line_once()
             {
                let machines = left_again($who, $share, Titles::Alike);

                for _ in 0..2 {
                    let uid = join_anyway(&machines, $who);
                    leave_with(&machines, $who, &uid, $share);
                }
                back(&machines, $who);
                redo_all(&machines);

                assert_eq!(lines(&machines, AWAY), [1; 3]);
            }

            #[test]
            fn when_it_leaves_again_and_every_machine_moves_to_s2_then_every_machine_holds_the_line_once()
             {
                let machines = left_again($who, $share, Titles::Alike);

                let uid = join_anyway(&machines, $who);
                leave_with(&machines, $who, &uid, Share::Unsettled);
                let _s2 = all_move(&machines, Who::Mac);
                redo_all(&machines);

                assert_eq!(lines(&machines, AWAY), [1; 3]);
            }
        }
    };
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

given_a_machine_left_again!(
    given_the_mac_left_before_sync_now,
    Who::Mac,
    Share::NotRecorded
);
given_a_machine_left_again!(
    given_the_pc_left_before_sync_now,
    Who::Pc,
    Share::NotRecorded
);
given_a_machine_left_again!(
    given_the_mac_left_before_its_share_was_sent,
    Who::Mac,
    Share::NotSent
);
given_a_machine_left_again!(
    given_the_pc_left_before_its_share_was_sent,
    Who::Pc,
    Share::NotSent
);
given_a_machine_left_again!(
    given_the_mac_left_before_its_share_was_back,
    Who::Mac,
    Share::NotBack
);
given_a_machine_left_again!(
    given_the_pc_left_before_its_share_was_back,
    Who::Pc,
    Share::NotBack
);
given_a_machine_left_again!(
    given_the_mac_left_with_its_share_unsettled,
    Who::Mac,
    Share::Unsettled
);
given_a_machine_left_again!(
    given_the_pc_left_with_its_share_unsettled,
    Who::Pc,
    Share::Unsettled
);
given_a_machine_left_again!(
    given_the_mac_left_with_its_redo_unsent,
    Who::Mac,
    Share::RedoneUnsent
);
given_a_machine_left_again!(
    given_the_pc_left_with_its_redo_unsent,
    Who::Pc,
    Share::RedoneUnsent
);
given_a_machine_left_again!(
    given_the_mac_left_with_its_drop_unsent,
    Who::Mac,
    Share::DroppedUnsent
);
given_a_machine_left_again!(
    given_the_pc_left_with_its_drop_unsent,
    Who::Pc,
    Share::DroppedUnsent
);

given_a_machine_left_again_undecided!(
    given_the_mac_left_undecided_before_sync_now,
    Who::Mac,
    Share::NotRecorded
);
given_a_machine_left_again_undecided!(
    given_the_pc_left_undecided_before_sync_now,
    Who::Pc,
    Share::NotRecorded
);
given_a_machine_left_again_undecided!(
    given_the_mac_left_undecided_before_its_share_was_sent,
    Who::Mac,
    Share::NotSent
);
given_a_machine_left_again_undecided!(
    given_the_pc_left_undecided_before_its_share_was_sent,
    Who::Pc,
    Share::NotSent
);
given_a_machine_left_again_undecided!(
    given_the_mac_left_undecided_before_its_share_was_back,
    Who::Mac,
    Share::NotBack
);
given_a_machine_left_again_undecided!(
    given_the_pc_left_undecided_before_its_share_was_back,
    Who::Pc,
    Share::NotBack
);
given_a_machine_left_again_undecided!(
    given_the_mac_left_undecided_with_its_share_unsettled,
    Who::Mac,
    Share::Unsettled
);
given_a_machine_left_again_undecided!(
    given_the_pc_left_undecided_with_its_share_unsettled,
    Who::Pc,
    Share::Unsettled
);

/// The mac, whose workspace `repo` is, came back and redid its conflict
/// (round 1 of #294's review: `repo` read as another machine's).
mod given_the_mac_came_back_and_redid_its_conflict {
    use super::*;

    fn setup() -> Machines {
        let machines = returned(Who::Mac);
        settle(&machines, Who::Mac, "--redo");
        machines
    }

    /// It leaves sync for good.
    fn left_for_good() -> Machines {
        let machines = setup();
        machines.leave(Who::Mac, &uid_of(&machines.mac));
        machines
    }

    #[test]
    fn then_repo_isnt_marked_as_received() {
        let machines = setup();

        let received: Option<String> = orcnotes_core::Store::open(&machines.mac.data)
            .unwrap()
            .connection()
            .query_row(
                "SELECT received_at FROM workspaces WHERE name = 'repo'",
                [],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(received, None);
    }

    #[test]
    fn when_it_leaves_for_good_then_it_renames_repo() {
        let machines = left_for_good();

        let renamed = envelope(
            &machines.mac,
            &[
                "--session",
                "s1",
                "workspace",
                "rename",
                "app",
                "--reason",
                "Its new name.",
            ],
        );

        assert_eq!(renamed["ok"], true, "{renamed}");
    }

    #[test]
    fn when_it_leaves_for_good_then_a_person_deletes_repo() {
        let machines = left_for_good();
        let mut store = orcnotes_core::Store::open(&machines.mac.data).unwrap();

        let deleted = orcnotes_core::deletion::delete(&mut store, "repo");

        assert!(deleted.is_ok(), "{:?}", deleted.err());
    }
}

/// The pc added e2 out of sync and came back, its conflict not settled yet.
#[test]
fn given_the_pc_added_an_entry_out_of_sync_when_it_adds_another_before_the_redo_then_it_takes_another_number()
 {
    let machines = away(Who::Pc);
    let add = |title: &str| {
        let args = [
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "todo",
        ];
        data_in(&machines.pc, "p1", &args)["entry"]["id"].clone()
    };
    let first = add("Added out of sync");
    machines.join(Who::Pc);
    machines.sync_all();

    let second = add("Added before the redo");

    assert_ne!(first, second);
}

/// The pc's connect commits its share, but stops before it writes
/// `sync.json`, so the pc is still out of sync and writes on.
mod given_the_pcs_connect_stopped_before_it_was_written {
    use super::*;

    /// The pc wrote nothing before that connect.
    fn setup() -> Machines {
        let machines = super::setup();
        machines.leave(Who::Pc, &machines.pc_uid);
        let settings = machines.pc.data.join("sync.json");
        let before = std::fs::read(&settings).unwrap();
        let uid = machines.join(Who::Pc);
        std::fs::write(&settings, before).unwrap();
        machines.service.remove(&uid);
        machines.write(Who::Pc, &["log", "add", AWAY]);
        machines
    }

    #[test]
    fn when_it_connects_again_then_every_machine_lists_one_workspace_shared_first() {
        let machines = setup();

        back(&machines, Who::Pc);

        assert_eq!(conflict_codes(&machines), one_each());
    }

    #[test]
    fn when_it_connects_again_and_redoes_then_every_machine_holds_the_line_once() {
        let machines = setup();

        back(&machines, Who::Pc);
        redo_all(&machines);

        assert_eq!(lines(&machines, AWAY), [1; 3]);
    }
}

/// The pc never disconnects: the admin removes it with its share unsettled,
/// and it connects to s2, or s1, straight away.
mod given_the_pc_is_removed_with_its_share_unsent_and_never_disconnects {
    use super::*;

    fn setup() -> Machines {
        let machines = away(Who::Pc);
        let uid = machines.join(Who::Pc);
        orcnotes::linked::rejoin(&machines.pc.data).unwrap();
        machines.service.remove(&uid);
        machines.pc.ok(&["sync", "status"]);
        machines
    }

    #[test]
    fn when_it_connects_again_and_redoes_then_every_machine_holds_the_line_once() {
        let machines = setup();

        back(&machines, Who::Pc);
        redo_all(&machines);

        assert_eq!(lines(&machines, AWAY), [1; 3]);
    }

    #[test]
    fn when_every_machine_moves_to_s2_and_redoes_then_every_machine_holds_the_line_once() {
        let machines = setup();
        let s2 = SyncService::start();
        let (_, token) = s2.add_machine("pc");
        connect_anyway(&machines.pc, &s2, &token);
        for (name, env) in [("mac", &machines.mac), ("box", &machines.bx)] {
            move_on(env, &s2, name);
        }
        machines.sync_all();
        machines.sync_all();
        redo_all(&machines);

        assert_eq!(lines(&machines, AWAY), [1; 3]);
    }
}

/// The pc starts a session out of sync, comes back, and is removed again.
#[test]
fn given_the_pc_started_a_session_out_of_sync_when_it_left_again_then_it_writes_in_that_session() {
    let machines = away(Who::Pc);
    machines
        .pc
        .ok(&["session", "start", "p2", "--harness", "codex"]);
    machines.pc.ack_pending("p2");
    let uid = machines.join(Who::Pc);
    leave_with(&machines, Who::Pc, &uid, Share::Unsettled);

    let logged = envelope(&machines.pc, &["--session", "p2", "log", "add", AWAY_AGAIN]);

    assert_eq!(logged["ok"], true, "{logged}");
}

/// `who` left with its share unsent, in a form this build can't read, so it
/// can't go back into `repo`.
fn left_with_a_share_that_cant_go_back(who: Who) -> Machines {
    let machines = away(who);
    let uid = machines.join(who);
    let (env, ..) = machines.of(who);
    orcnotes::linked::rejoin(&env.data).unwrap();
    env.sql(
        "UPDATE sync_outbox SET envelope = json_set(envelope, '$.schema', 999)
          WHERE kind = 'workspace.snapshot' AND sent_at IS NULL",
    );
    machines.leave(who, &uid);
    machines
}

/// How many shares holding [`AWAY`] the backups of `env` named `kind` hold.
fn shares_in_backups(env: &Env, kind: &str) -> i64 {
    std::fs::read_dir(&env.data)
        .unwrap()
        .map(|file| file.unwrap().path())
        .filter(|path| path.to_string_lossy().contains(&format!("backup-{kind}-")))
        .map(|path| {
            rusqlite::Connection::open(path)
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM sync_outbox
                      WHERE kind = 'workspace.snapshot' AND instr(envelope, ?1) > 0",
                    [AWAY],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap()
        })
        .sum()
}

/// `who`'s connect to `service` at a terminal, the person abandoning.
fn abandon_on(env: &Env, service: &SyncService, name: &str) -> TerminalRun {
    let (_, token) = service.add_machine(name);
    let mut args = connect_args(service, &token);
    args.push("--abandon-unsent".to_owned());
    let run = run_at_terminal(
        env,
        &env.repo,
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
        b"repo\n",
        Stdout::Terminal,
    );
    assert_eq!(run.code, 0, "{}{}{}", run.terminal, run.stdout, run.stderr);
    run
}

/// The tests of `$who`'s share that can't go back into `repo`.
macro_rules! given_a_share_cant_go_back {
    ($given:ident, $who:expr, $name:expr) => {
        mod $given {
            use super::*;

            #[test]
            fn when_it_connects_again_then_its_refused_as_writes_wait_unsent() {
                let machines = left_with_a_share_that_cant_go_back($who);

                let joined = try_join(&machines, $who);

                assert_eq!(joined["error"]["code"], "SYNC_LINKED_UNSENT", "{joined}");
            }

            #[test]
            fn when_the_person_abandons_then_the_prompt_says_what_only_the_backup_keeps() {
                let machines = left_with_a_share_that_cant_go_back($who);

                let run = abandon_on(machines.of($who).0, &machines.service, $name);

                let said = run.terminal.find("only the backup taken first keeps it");
                assert!(said < run.terminal.find("Type 'repo'") && said.is_some());
            }

            #[test]
            fn when_the_person_abandons_on_the_same_service_then_the_backup_holds_the_share() {
                let machines = left_with_a_share_that_cant_go_back($who);
                let (env, ..) = machines.of($who);

                abandon_on(env, &machines.service, $name);

                assert_eq!(shares_in_backups(env, "abandon"), 1);
            }

            #[test]
            fn when_the_person_abandons_on_another_service_then_the_backup_holds_the_share() {
                let machines = left_with_a_share_that_cant_go_back($who);
                let (env, ..) = machines.of($who);

                abandon_on(env, &SyncService::start(), $name);

                assert_eq!(shares_in_backups(env, "abandon"), 1);
            }
        }
    };
}

given_a_share_cant_go_back!(given_the_macs_share_cant_go_back, Who::Mac, "mac");
given_a_share_cant_go_back!(given_the_pcs_share_cant_go_back, Who::Pc, "pc");

/// Each change to e1's title the unsettled conflicts of the mac list: the
/// title here, the share's, and whether it's a clash.
fn title_changes(machines: &Machines) -> Vec<(Value, Value, Value)> {
    conflicts(&machines.mac)
        .iter()
        .filter(|conflict| conflict["earlier_service"] != true)
        .flat_map(|conflict| conflict["share"]["changed"].as_array().unwrap().clone())
        .filter(|change| change["what"] == "e1" && change["field"] == "title")
        .map(|change| {
            (
                change["here"].clone(),
                change["share"].clone(),
                change["clash"].clone(),
            )
        })
        .collect()
}

/// The tests of `$who` leaving with its share unsettled, e1's title a clash
/// in it.
macro_rules! given_a_machine_left_with_a_clash_unsettled {
    ($given:ident, $who:expr, $other:expr) => {
        mod $given {
            use super::*;

            fn clash() -> (Value, Value, Value) {
                (MEANWHILE_TITLE.into(), AWAY_TITLE.into(), true.into())
            }

            #[test]
            fn then_e1s_history_there_says_which_title_it_kept() {
                let machines = left_again($who, Share::Unsettled, Titles::Clash);
                let (env, ..) = machines.of($who);

                let shown = data(env, &["entry", "history", "e1"]).to_string();

                let kept = format!(
                    "Leaving sync kept this machine's title (the workspace's: {MEANWHILE_TITLE})"
                );
                assert!(shown.contains(&kept), "{shown}");
            }

            #[test]
            fn when_it_writes_on_and_joins_again_then_every_title_change_listed_is_a_clash() {
                let machines = left_again($who, Share::Unsettled, Titles::Clash);
                machines.write($who, &["log", "add", AWAY_AGAIN]);

                back(&machines, $who);

                let changes = title_changes(&machines);
                assert!(!changes.is_empty() && changes.iter().all(|change| *change == clash()));
            }

            #[test]
            fn when_every_machine_moves_to_s2_the_other_first_then_the_title_change_listed_is_a_clash()
             {
                let machines = left_again($who, Share::Unsettled, Titles::Clash);

                let _s2 = all_move(&machines, $other);

                assert_eq!(title_changes(&machines), [clash()]);
            }
        }
    };
}

given_a_machine_left_with_a_clash_unsettled!(
    given_the_mac_left_with_a_clash_unsettled,
    Who::Mac,
    Who::Pc
);
given_a_machine_left_with_a_clash_unsettled!(
    given_the_pc_left_with_a_clash_unsettled,
    Who::Pc,
    Who::Mac
);

/// What `env`'s database holds of `repo`, its sync bookkeeping, conflicts
/// and outbox included.
fn all_held(env: &Env) -> Vec<String> {
    let store = orcnotes_core::Store::open(&env.data).unwrap();
    let conn = store.connection();
    let mut held = Vec::new();
    let id = conn
        .query_row("SELECT id FROM workspaces WHERE name = 'repo'", [], |row| {
            row.get(0)
        })
        .unwrap();
    let snapshot = orcnotes_core::sync::snapshot::take(conn, id).unwrap();
    held.push(serde_json::to_string(&snapshot).unwrap());
    for sql in [
        "SELECT key || value FROM sync_state ORDER BY key",
        "SELECT op || envelope FROM sync_outbox ORDER BY op",
        "SELECT op || number || IFNULL(settled_at, '') || workspace_id FROM sync_conflicts ORDER BY op",
        "SELECT op || state || IFNULL(seq, '') FROM sync_applied ORDER BY op",
    ] {
        let mut stmt = conn.prepare(sql).unwrap();
        let rows = stmt.query_map([], |row| row.get::<_, String>(0)).unwrap();
        held.extend(rows.map(Result::unwrap));
    }
    held
}

/// Keeping what a machine that left holds again changes nothing.
macro_rules! given_a_machine_kept_repo_as_it_left_when_it_keeps_it_again_then_nothing_changes {
    ($($given:ident: $who:expr, $share:expr;)*) => {$(
        #[test]
        fn $given() {
            let machines = left_again($who, $share, Titles::Clash);
            let (env, ..) = machines.of($who);
            let before = all_held(env);

            orcnotes_core::Store::open(&env.data)
                .unwrap()
                .write_unscoped(orcnotes_core::sync::left::keep)
                .unwrap();

            assert_eq!(all_held(env), before);
        }
    )*};
}

given_a_machine_kept_repo_as_it_left_when_it_keeps_it_again_then_nothing_changes! {
    given_the_mac_kept_repo_with_its_share_unsent_when_it_keeps_it_again_then_nothing_changes: Who::Mac, Share::NotSent;
    given_the_pc_kept_repo_with_its_share_unsent_when_it_keeps_it_again_then_nothing_changes: Who::Pc, Share::NotSent;
    given_the_mac_kept_repo_with_its_share_unsettled_when_it_keeps_it_again_then_nothing_changes: Who::Mac, Share::Unsettled;
    given_the_pc_kept_repo_with_its_share_unsettled_when_it_keeps_it_again_then_nothing_changes: Who::Pc, Share::Unsettled;
}

/// `who` adds an entry with a body of `bytes`.
fn add_large(machines: &Machines, who: Who, bytes: usize) {
    let (env, ..) = machines.of(who);
    let body = env.data.join("body.md");
    std::fs::write(&body, "Parse it. ".repeat(bytes / 10)).unwrap();
    let body = body.to_str().unwrap();
    machines.write(
        who,
        &[
            "entry",
            "add",
            "Large",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--body-file",
            body,
        ],
    );
}

/// `who`'s share is large enough to go in parts, each sent, and `who` left
/// with its conflict unsettled.
fn left_with_a_large_share(who: Who) -> Machines {
    let machines = away(who);
    add_large(&machines, who, 300 * 1024);
    let uid = machines.join(who);
    leave_with(&machines, who, &uid, Share::Unsettled);
    machines
}

#[test]
fn given_the_mac_left_with_a_large_share_unsettled_then_it_holds_its_line() {
    let machines = left_with_a_large_share(Who::Mac);

    assert_eq!(lines(&machines, AWAY)[0], 1);
}

#[test]
fn given_the_pc_left_with_a_large_share_unsettled_then_it_holds_its_line() {
    let machines = left_with_a_large_share(Who::Pc);

    assert_eq!(lines(&machines, AWAY)[1], 1);
}

/// The pc started a session after its share went out, which is no part of
/// it, and left with its conflict unsettled.
#[test]
fn given_the_pc_started_a_session_after_its_share_when_it_leaves_then_it_writes_in_that_session() {
    let machines = away(Who::Pc);
    let uid = machines.join(Who::Pc);
    machines.sync_all();
    machines
        .pc
        .ok(&["session", "start", "p2", "--harness", "codex"]);
    machines.pc.ack_pending("p2");
    machines.leave(Who::Pc, &uid);

    let logged = envelope(&machines.pc, &["--session", "p2", "log", "add", AWAY_AGAIN]);

    assert_eq!(logged["ok"], true, "{logged}");
}

/// The title the machine gives e1 once it's back, before its share is
/// settled.
const NEWEST_TITLE: &str = "Ship the parser, as the machine back has it";
/// The title of the entry it adds then, in the workflow its share deletes.
const IN_SIDE: &str = "Write the side notes";

/// Where the machine's writes stand when it leaves again: its share, and
/// what it wrote after it came back (round 2 of #294's review).
#[derive(Clone, Copy)]
enum Stands {
    /// Neither has reached the service.
    BothUnsent,
    /// The service has the share, and hasn't sent it back.
    ShareNotBack,
    /// The share is a conflict on every machine; the write is unsent.
    WriteUnsent,
    /// So is the share, and every machine has the write.
    BothSent,
}

/// `who`, back as `uid`, writes `args` before its share is settled, and the
/// admin removes it as `stands` says.
fn write_on_and_leave(machines: &Machines, who: Who, uid: &str, stands: Stands, args: &[&str]) {
    let share = match stands {
        Stands::BothUnsent => Share::NotSent,
        Stands::ShareNotBack => Share::NotBack,
        Stands::WriteUnsent | Stands::BothSent => Share::Unsettled,
    };
    bring_share_to(machines, who, share);
    if matches!(stands, Stands::BothSent) {
        machines.write(who, args);
        machines.sync_all();
    } else {
        go_offline(machines.of(who).0);
        machines.write(who, args);
    }
    machines.leave(who, uid);
}

/// `who`, with e1 in its session, leaves sync, then logs [`AWAY`].
fn away_with_e1(who: Who) -> Machines {
    let machines = setup();
    if who == Who::Pc {
        machines.takes_e1(who);
    }
    let uid = machines.of(who).2.to_owned();
    machines.leave(who, &uid);
    machines.write(who, &["log", "add", AWAY]);
    machines
}

/// `who`'s share gives e1 a title; back, it gives it [`NEWEST_TITLE`].
fn left_with_a_newer_title(who: Who, stands: Stands) -> Machines {
    let machines = away_with_e1(who);
    machines.write(who, &["entry", "edit", "e1", "--title", AWAY_TITLE]);
    let uid = machines.join(who);
    let newest = ["entry", "edit", "e1", "--title", NEWEST_TITLE];
    write_on_and_leave(&machines, who, &uid, stands, &newest);
    machines
}

/// Every machine holds the workflow `side`, with the status `open`, and
/// `who`, which left sync and logged [`AWAY`], deletes it.
fn away_deleting_side(who: Who) -> Machines {
    let machines = setup();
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
        machines.write(who, args);
    }
    machines.sync_all();
    let uid = machines.of(who).2.to_owned();
    machines.leave(who, &uid);
    machines.write(who, &["log", "add", AWAY]);
    let delete = ["workflow", "delete", "side", "--move-to", "work:todo"];
    machines.write(who, &[&delete[..], &["--reason", "Not needed."]].concat());
    machines
}

const ADD_IN_SIDE: [&str; 7] = [
    "entry",
    "add",
    IN_SIDE,
    "--workflow",
    "side",
    "--status",
    "open",
];

/// `who`'s share deletes `side`; back, it adds [`IN_SIDE`] there, so the
/// workspace can't take the share.
fn left_with_an_entry_its_share_has_no_place_for(who: Who, stands: Stands) -> Machines {
    let machines = away_deleting_side(who);
    let uid = machines.join(who);
    write_on_and_leave(&machines, who, &uid, stands, &ADD_IN_SIDE);
    machines
}

/// Whether the mac, the pc and the box list the entry titled `title`.
fn listing(machines: &Machines, title: &str) -> [bool; 3] {
    [&machines.mac, &machines.pc, &machines.bx].map(|env| {
        read(machines, env, &["entry", "list", "--all"])
            .to_string()
            .contains(title)
    })
}

/// The tests of `$who` leaving again while its writes stand at `$stands`.
macro_rules! given_a_machine_wrote_on_before_its_share_was_settled {
    ($($given:ident: $who:expr, $stands:expr;)*) => {$(
        mod $given {
            use super::*;

            #[test]
            fn when_it_stays_out_then_it_holds_its_newest_title() {
                let machines = left_with_a_newer_title($who, $stands);

                assert_eq!(titles(&machines)[$who as usize], NEWEST_TITLE);
            }

            #[test]
            fn when_all_move_to_s2_the_mac_first_and_all_is_redone_then_every_machine_holds_its_newest_title() {
                let machines = left_with_a_newer_title($who, $stands);

                let _s2 = all_move(&machines, Who::Mac);
                redo_all(&machines);

                assert_eq!(titles(&machines), [NEWEST_TITLE; 3]);
            }

            #[test]
            fn when_all_move_to_s2_the_pc_first_and_all_is_redone_then_every_machine_holds_its_newest_title() {
                let machines = left_with_a_newer_title($who, $stands);

                let _s2 = all_move(&machines, Who::Pc);
                redo_all(&machines);

                assert_eq!(titles(&machines), [NEWEST_TITLE; 3]);
            }

            #[test]
            fn when_it_stays_out_then_it_holds_the_entry_its_share_has_no_place_for() {
                let machines = left_with_an_entry_its_share_has_no_place_for($who, $stands);

                assert!(listing(&machines, IN_SIDE)[$who as usize]);
            }

            #[test]
            fn when_all_move_to_s2_the_mac_first_and_all_is_redone_then_every_machine_holds_that_entry() {
                let machines = left_with_an_entry_its_share_has_no_place_for($who, $stands);

                let _s2 = all_move(&machines, Who::Mac);
                redo_all(&machines);

                assert_eq!(listing(&machines, IN_SIDE), [true; 3]);
            }

            #[test]
            fn when_all_move_to_s2_the_pc_first_and_all_is_redone_then_every_machine_holds_that_entry() {
                let machines = left_with_an_entry_its_share_has_no_place_for($who, $stands);

                let _s2 = all_move(&machines, Who::Pc);
                redo_all(&machines);

                assert_eq!(listing(&machines, IN_SIDE), [true; 3]);
            }
        }
    )*};
}

given_a_machine_wrote_on_before_its_share_was_settled! {
    given_the_mac_wrote_on_with_its_share_unsent: Who::Mac, Stands::BothUnsent;
    given_the_pc_wrote_on_with_its_share_unsent: Who::Pc, Stands::BothUnsent;
    given_the_mac_wrote_on_with_its_share_not_back: Who::Mac, Stands::ShareNotBack;
    given_the_pc_wrote_on_with_its_share_not_back: Who::Pc, Stands::ShareNotBack;
    given_the_mac_wrote_on_unsent_with_its_share_unsettled: Who::Mac, Stands::WriteUnsent;
    given_the_pc_wrote_on_unsent_with_its_share_unsettled: Who::Pc, Stands::WriteUnsent;
    given_the_mac_wrote_on_and_sent_it_with_its_share_unsettled: Who::Mac, Stands::BothSent;
    given_the_pc_wrote_on_and_sent_it_with_its_share_unsettled: Who::Pc, Stands::BothSent;
}

/// The tests of `$who` joining the same service again when what it wrote on
/// reached it.
macro_rules! given_a_machine_wrote_on_and_sent_it {
    ($given:ident, $who:expr) => {
        mod $given {
            use super::*;

            #[test]
            fn when_it_joins_again_and_all_is_redone_then_every_machine_holds_its_newest_title() {
                let machines = left_with_a_newer_title($who, Stands::BothSent);

                back(&machines, $who);
                redo_all(&machines);

                assert_eq!(titles(&machines), [NEWEST_TITLE; 3]);
            }

            #[test]
            fn when_it_joins_again_and_all_is_redone_then_every_machine_holds_that_entry() {
                let machines =
                    left_with_an_entry_its_share_has_no_place_for($who, Stands::BothSent);

                back(&machines, $who);
                redo_all(&machines);

                assert_eq!(listing(&machines, IN_SIDE), [true; 3]);
            }
        }
    };
}

given_a_machine_wrote_on_and_sent_it!(given_the_mac_wrote_on_and_sent_it, Who::Mac);
given_a_machine_wrote_on_and_sent_it!(given_the_pc_wrote_on_and_sent_it, Who::Pc);

/// The tests of `$who` joining the same service again when what it wrote on
/// hasn't reached it, which only a person can drop.
macro_rules! given_a_machine_wrote_on_unsent {
    ($($given:ident: $who:expr, $stands:expr;)*) => {$(
        mod $given {
            use super::*;

            #[test]
            fn when_it_joins_again_with_a_newer_title_then_its_refused_as_writes_wait_unsent() {
                let machines = left_with_a_newer_title($who, $stands);

                refused_on(&machines, $who, &machines.service);
            }

            #[test]
            fn when_it_joins_again_with_an_entry_its_share_has_no_place_for_then_its_refused_as_writes_wait_unsent() {
                let machines = left_with_an_entry_its_share_has_no_place_for($who, $stands);

                refused_on(&machines, $who, &machines.service);
            }
        }
    )*};
}

given_a_machine_wrote_on_unsent! {
    given_the_mac_wrote_on_unsent_and_its_share_is_unsent: Who::Mac, Stands::BothUnsent;
    given_the_pc_wrote_on_unsent_and_its_share_is_unsent: Who::Pc, Stands::BothUnsent;
    given_the_mac_wrote_on_unsent_and_its_share_isnt_back: Who::Mac, Stands::ShareNotBack;
    given_the_pc_wrote_on_unsent_and_its_share_isnt_back: Who::Pc, Stands::ShareNotBack;
    given_the_mac_wrote_on_unsent_and_its_share_is_unsettled: Who::Mac, Stands::WriteUnsent;
    given_the_pc_wrote_on_unsent_and_its_share_is_unsettled: Who::Pc, Stands::WriteUnsent;
}

/// What the other machine calls e1 the second time.
const MEANWHILE_AGAIN: &str = "Ship the parser, as the other has it again";

/// `who`'s share gives e1 a title, which the other machine changes twice,
/// `who` changing it between the two when `between`; then `who` leaves.
fn left_after_the_other_changed_the_title_twice(who: Who, between: bool) -> Machines {
    let other = if who == Who::Mac { Who::Pc } else { Who::Mac };
    let machines = away_with_e1(who);
    machines.write(who, &["entry", "edit", "e1", "--title", AWAY_TITLE]);
    let uid = machines.join(who);
    machines.sync_all();
    let give = |to: Who, title: &str| {
        machines.write(to, &["entry", "edit", "e1", "--title", title]);
        machines.sync_all();
    };
    machines.takes_e1(other);
    give(other, MEANWHILE_TITLE);
    if between {
        machines.takes_e1(who);
        give(who, NEWEST_TITLE);
        machines.takes_e1(other);
    }
    give(other, MEANWHILE_AGAIN);
    machines.leave(who, &uid);
    machines
}

/// The one version of e1 the other machine wrote meanwhile changed its
/// title and its status, as far as `who` holds, whose share changed the
/// title alone; then `who` leaves.
fn left_after_one_version_changed_the_title_and_the_status(who: Who) -> Machines {
    let other = if who == Who::Mac { Who::Pc } else { Who::Mac };
    let machines = away_with_e1(who);
    machines.write(who, &["entry", "edit", "e1", "--title", AWAY_TITLE]);
    let uid = machines.join(who);
    machines.sync_all();
    machines.takes_e1(other);
    machines.write(other, &["entry", "edit", "e1", "--title", MEANWHILE_TITLE]);
    machines.write(other, &["entry", "status", "e1", "doing"]);
    machines.sync_all();
    let (env, ..) = machines.of(who);
    env.sql(&format!(
        "UPDATE entry_versions SET changed = json_insert(changed, '$[#]', 'title')
          WHERE json_extract(snapshot, '$.title') = '{MEANWHILE_TITLE}'
            AND json_extract(snapshot, '$.status') = 'doing';
         DELETE FROM entry_versions
          WHERE json_extract(snapshot, '$.title') = '{MEANWHILE_TITLE}'
            AND json_extract(snapshot, '$.status') <> 'doing';"
    ));
    machines.leave(who, &uid);
    machines
}

/// The tests of a field another machine changed as well as `$who`.
macro_rules! given_the_other_machine_changed_e1_too {
    ($given:ident, $who:expr) => {
        mod $given {
            use super::*;

            #[test]
            fn when_it_changed_the_title_twice_then_the_machine_that_leaves_holds_its_shares_title() {
                let machines = left_after_the_other_changed_the_title_twice($who, false);

                assert_eq!(titles(&machines)[$who as usize], AWAY_TITLE);
            }

            #[test]
            fn when_it_changed_the_title_twice_and_the_machine_joins_again_then_the_change_listed_is_a_clash() {
                let machines = left_after_the_other_changed_the_title_twice($who, false);
                machines.write($who, &["log", "add", AWAY_AGAIN]);

                back(&machines, $who);

                let clash = (MEANWHILE_AGAIN.into(), AWAY_TITLE.into(), true.into());
                let changes = title_changes(&machines);
                assert!(!changes.is_empty() && changes.iter().all(|change| *change == clash));
            }

            #[test]
            fn when_both_changed_the_title_since_then_the_machine_that_leaves_holds_the_workspaces() {
                let machines = left_after_the_other_changed_the_title_twice($who, true);

                assert_eq!(titles(&machines)[$who as usize], MEANWHILE_AGAIN);
            }

            #[test]
            fn when_one_version_changed_the_title_and_the_status_then_the_machine_that_leaves_holds_its_shares_title() {
                let machines = left_after_one_version_changed_the_title_and_the_status($who);

                assert_eq!(titles(&machines)[$who as usize], AWAY_TITLE);
            }

            #[test]
            fn when_one_version_changed_the_title_and_the_status_then_the_machine_that_leaves_holds_that_status() {
                let machines = left_after_one_version_changed_the_title_and_the_status($who);
                let (env, ..) = machines.of($who);

                let shown = read(&machines, env, &["entry", "show", "e1"]);

                assert_eq!(shown["entry"]["status"], "doing", "{shown}");
            }
        }
    };
}

given_the_other_machine_changed_e1_too!(
    given_the_other_machine_changed_e1_as_the_mac_did,
    Who::Mac
);
given_the_other_machine_changed_e1_too!(given_the_other_machine_changed_e1_as_the_pc_did, Who::Pc);

/// What `env` holds before and after it keeps `repo` as it leaves, but for
/// what it kept.
fn held_around_keep(env: &Env) -> [Vec<String>; 2] {
    let before = all_held(env);
    orcnotes_core::Store::open(&env.data)
        .unwrap()
        .write_unscoped(orcnotes_core::sync::left::keep)
        .unwrap();
    let mut after = all_held(env);
    after.retain(|row| !row.starts_with("left:"));
    [before, after]
}

/// `who` is back, its share a conflict whose removal of `waiting` it can't
/// judge: the workspace's own change of `waiting` holds no IDs.
fn back_with_a_share_it_is_unsure_of(who: Who) -> Machines {
    let machines = setup();
    let uid = machines.of(who).2.to_owned();
    machines.leave(who, &uid);
    let remove = ["workflow", "status", "remove", "work", "waiting"];
    let to = ["--move-to", "todo", "--reason", "Not needed."];
    machines.write(who, &[&remove[..], &to].concat());
    machines.join(who);
    machines.sync_all();
    let mark = ["workflow", "status", "set", "work", "waiting"];
    machines.write_other(who, &[&mark[..], &["--check-within", "3d"]].concat());
    machines.sync_all();
    machines.of(who).0.sql(
        "UPDATE workflow_changes SET change = json_remove(change, '$.ids')
          WHERE json_extract(change, '$.ids') IS NOT NULL",
    );
    machines
}

/// The tests of `$who` keeping `repo` when its share can't go in whole.
macro_rules! given_a_share_that_cant_go_in_whole {
    ($given:ident, $who:expr) => {
        mod $given {
            use super::*;

            #[test]
            fn when_the_workspace_has_no_place_for_some_of_it_then_keeping_it_changes_nothing_else()
            {
                let machines = away_deleting_side($who);
                machines.join($who);
                machines.sync_all();
                go_offline(machines.of($who).0);
                machines.write($who, &ADD_IN_SIDE);

                let [before, after] = held_around_keep(machines.of($who).0);

                assert_eq!(after, before);
            }

            #[test]
            fn when_it_is_unsure_of_some_of_it_then_its_conflict_lists_that_as_unsure() {
                let machines = back_with_a_share_it_is_unsure_of($who);

                let listed = data(machines.of($who).0, &["sync", "show"]).to_string();

                assert!(listed.contains("\"unsure\":true"), "{listed}");
            }

            #[test]
            fn when_it_is_unsure_of_some_of_it_then_keeping_it_changes_nothing_else() {
                let machines = back_with_a_share_it_is_unsure_of($who);

                let [before, after] = held_around_keep(machines.of($who).0);

                assert_eq!(after, before);
            }
        }
    };
}

given_a_share_that_cant_go_in_whole!(given_the_macs_share_cant_go_in_whole, Who::Mac);
given_a_share_that_cant_go_in_whole!(given_the_pcs_share_cant_go_in_whole, Who::Pc);

/// `who`'s share, at `share` as it leaves, holds [`AWAY`] and clashes with
/// what the other machine did since: e1's title and how long `doing` may
/// take.
fn left_with_a_status_clash(who: Who, share: Share) -> Machines {
    let machines = away(who);
    machines.pc_takes_e1();
    machines.write_other(who, &["entry", "edit", "e1", "--title", MEANWHILE_TITLE]);
    machines.write(who, &["entry", "edit", "e1", "--title", AWAY_TITLE]);
    let within = [
        "workflow",
        "status",
        "set",
        "work",
        "doing",
        "--check-within",
    ];
    machines.write_other(who, &[&within[..], &["3d"]].concat());
    machines.write(who, &[&within[..], &["2d"]].concat());
    let uid = machines.join(who);
    leave_with(&machines, who, &uid, share);
    machines
}

/// `who`'s connect to `service`, refused: the error.
fn refused_on(machines: &Machines, who: Who, service: &SyncService) -> Value {
    let (env, _, _, name) = machines.of(who);
    let (_, token) = service.add_machine(name);
    let args = connect_args(service, &token);
    let refused = envelope(env, &args.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(refused["error"]["code"], "SYNC_LINKED_UNSENT", "{refused}");
    refused["error"].clone()
}

/// The tests of `$who`'s share the service has, whose status clash the
/// workspace doesn't hold.
macro_rules! given_a_sent_share_with_a_status_clash {
    ($given:ident, $who:expr, $name:expr) => {
        mod $given {
            use super::*;

            fn left() -> Machines {
                left_with_a_status_clash($who, Share::Unsettled)
            }

            #[test]
            fn then_it_holds_the_line_of_its_share() {
                let machines = left();

                assert_eq!(lines(&machines, AWAY)[$who as usize], 1);
            }

            #[test]
            fn when_it_joins_again_then_every_machine_lists_one_workspace_shared_first() {
                let machines = left();

                back(&machines, $who);

                assert_eq!(conflict_codes(&machines), one_each());
            }

            #[test]
            fn when_it_joins_again_and_all_is_redone_then_every_machine_holds_the_line_once() {
                let machines = left();

                back(&machines, $who);
                redo_all(&machines);

                assert_eq!(lines(&machines, AWAY), [1; 3]);
            }

            #[test]
            fn when_it_connects_to_s2_then_the_refusal_names_repo_and_an_unused_token() {
                let machines = left();

                let error = refused_on(&machines, $who, &SyncService::start());

                assert_eq!(
                    error["details"],
                    serde_json::json!({
                        "workspaces": ["repo"], "step": "connect", "token_used": false,
                    })
                );
            }

            #[test]
            fn when_it_connects_to_s2_then_the_refusal_says_to_settle_on_the_service_that_has_it() {
                let machines = left();

                let error = refused_on(&machines, $who, &SyncService::start());

                let said = error["message"].as_str().unwrap();
                assert!(
                    said.contains("reached the service it was on, but isn't settled there")
                        && said.contains("connect to it again, run `orcnotes sync now`, settle the conflict `orcnotes sync show` lists there"),
                    "{said}"
                );
            }

            #[test]
            fn when_it_connects_to_s2_then_the_refusal_says_what_a_person_can_do_if_that_is_gone() {
                let machines = left();

                let error = refused_on(&machines, $who, &SyncService::start());

                let said = error["message"].as_str().unwrap();
                assert!(
                    said.contains("If it's gone, only the user can go ahead without the rest, which then stays only in the backup taken first")
                        && said.contains("`--abandon-unsent`"),
                    "{said}"
                );
            }

            #[test]
            fn when_it_settles_on_the_service_that_has_it_then_it_connects_to_s2() {
                let machines = left();
                let (env, ..) = machines.of($who);
                back(&machines, $who);
                settle(&machines, $who, "--redo");
                env.ok(&["sync", "disconnect", "--reason", "Moving."]);
                let s2 = SyncService::start();

                let (_, token) = s2.add_machine($name);
                connect(env, &s2, &token);

                assert_eq!(connected_to(env), Some(s2.url()));
            }

            #[test]
            fn when_another_service_answers_at_the_address_then_the_refusal_says_the_token_is_used() {
                let machines = left();
                machines
                    .service
                    .execute("UPDATE service SET id = 'another-service'");

                let error = refused_on(&machines, $who, &machines.service);

                assert_eq!(error["details"]["token_used"], true, "{error}");
            }

            #[test]
            fn when_a_connect_to_s2_is_refused_then_it_holds_what_it_did() {
                let machines = left();
                let (env, ..) = machines.of($who);
                let before = all_held(env);

                refused_on(&machines, $who, &SyncService::start());

                assert_eq!(all_held(env), before);
            }

            #[test]
            fn when_a_person_abandons_it_on_s2_then_the_prompt_says_what_only_the_backup_keeps() {
                let machines = left();

                let run = abandon_on(machines.of($who).0, &SyncService::start(), $name);

                let said = run.terminal.find("On another service, the machines holding them never get the rest, and only the backup taken first keeps it");
                assert!(said < run.terminal.find("Type 'repo'") && said.is_some());
            }

            #[test]
            fn when_a_person_abandons_it_on_s2_then_the_prompt_says_nothing_waits_unsent() {
                let machines = left();

                let run = abandon_on(machines.of($who).0, &SyncService::start(), $name);

                assert!(!run.terminal.contains("haven't reached the sync service"));
            }

            #[test]
            fn when_a_person_abandons_it_on_s2_then_the_backup_holds_the_share() {
                let machines = left();
                let (env, ..) = machines.of($who);

                abandon_on(env, &SyncService::start(), $name);

                assert_eq!(shares_in_backups(env, "abandon"), 1);
            }
        }
    };
}

given_a_sent_share_with_a_status_clash!(
    given_the_macs_sent_share_with_a_status_clash,
    Who::Mac,
    "mac"
);
given_a_sent_share_with_a_status_clash!(
    given_the_pcs_sent_share_with_a_status_clash,
    Who::Pc,
    "pc"
);

/// `who`'s share is in parts, one of them gone and the rest unsent, so
/// nothing can put it back together.
fn left_with_an_unsent_share_missing_a_part(who: Who) -> Machines {
    let machines = away(who);
    add_large(&machines, who, 300 * 1024);
    let uid = machines.join(who);
    bring_share_to(&machines, who, Share::NotSent);
    machines.of(who).0.sql(
        "DELETE FROM sync_outbox WHERE id =
            (SELECT MAX(id) FROM sync_outbox WHERE kind = 'operation.part' AND sent_at IS NULL)",
    );
    machines.leave(who, &uid);
    machines
}

/// `who` wrote an entry too large for one operation, of which the service
/// took only some parts, left and came back, which dropped the rest: its
/// identity.
fn back_without_the_rest_of_a_large_write(who: Who, machines: &Machines) -> String {
    let (env, _, uid, _) = machines.of(who);
    add_large(machines, who, 600 * 1024);
    let parts = |sent: &str| -> i64 {
        let sql = format!(
            "SELECT COUNT(*) FROM sync_outbox WHERE kind = 'operation.part' AND sent_at {sent}"
        );
        let store = orcnotes_core::Store::open(&env.data).unwrap();
        store
            .connection()
            .query_row(&sql, [], |row| row.get(0))
            .unwrap()
    };
    assert!(parts("IS NOT NULL") > 0 && parts("IS NULL") > 0);
    machines.leave(who, uid);
    let uid = join_anyway(machines, who);
    machines.sync_all();
    uid
}

/// The tests of `$who`'s operations in parts that aren't all there.
macro_rules! given_an_operation_missing_parts {
    ($given:ident, $who:expr, $name:expr) => {
        mod $given {
            use super::*;

            #[test]
            fn when_its_unsent_share_misses_one_then_its_connect_is_refused() {
                let machines = left_with_an_unsent_share_missing_a_part($who);

                let joined = try_join(&machines, $who);

                assert_eq!(joined["error"]["code"], "SYNC_LINKED_UNSENT", "{joined}");
            }

            #[test]
            fn when_its_unsent_share_misses_one_then_its_connect_to_s2_is_refused() {
                let machines = left_with_an_unsent_share_missing_a_part($who);

                let error = refused_on(&machines, $who, &SyncService::start());

                assert_eq!(error["details"]["token_used"], false);
            }

            #[test]
            fn when_a_sent_write_misses_some_then_it_can_leave() {
                let machines = setup();
                let uid = back_without_the_rest_of_a_large_write($who, &machines);

                machines.leave($who, &uid);

                assert_eq!(connected_to(machines.of($who).0), None);
            }

            #[test]
            fn when_a_sent_write_misses_some_then_it_can_move_to_s2() {
                let machines = setup();
                back_without_the_rest_of_a_large_write($who, &machines);
                let (env, ..) = machines.of($who);
                let s2 = SyncService::start();
                env.ok(&["sync", "disconnect", "--reason", "Moving."]);

                let (_, token) = s2.add_machine($name);
                connect(env, &s2, &token);

                assert_eq!(connected_to(env), Some(s2.url()));
            }
        }
    };
}

given_an_operation_missing_parts!(given_the_macs_operation_misses_parts, Who::Mac, "mac");
given_an_operation_missing_parts!(given_the_pcs_operation_misses_parts, Who::Pc, "pc");

/// `who` holds two shares, the second recorded with the first left out: the
/// first deletes `side`, where the workspace has an entry since, and the
/// second logs [`AWAY_AGAIN`]. Then `who` leaves.
fn left_with_the_older_share_left_out(who: Who) -> Machines {
    let machines = left_with_an_entry_its_share_has_no_place_for(who, Stands::BothSent);
    machines.write(who, &["log", "add", AWAY_AGAIN]);
    let uid = join_anyway(&machines, who);
    leave_with(&machines, who, &uid, Share::Unsettled);
    machines
}

/// `who` holds two shares, the second recorded from the workspace with the
/// first in it, deleting `side`, where the workspace has an entry since;
/// then `who` leaves.
fn left_with_two_shares_the_workspace_has_no_place_for(who: Who) -> Machines {
    let machines = away_deleting_side(who);
    let uid = machines.join(who);
    leave_with(&machines, who, &uid, Share::Unsettled);
    machines.write(who, &["log", "add", AWAY_AGAIN]);
    let uid = join_anyway(&machines, who);
    write_on_and_leave(&machines, who, &uid, Stands::BothSent, &ADD_IN_SIDE);
    machines
}

/// `who` holds two shares, each giving e1 a title, the second's
/// [`NEWEST_TITLE`]; then `who` leaves.
fn left_with_two_shares_of_the_title(who: Who) -> Machines {
    let machines = away_with_e1(who);
    machines.write(who, &["entry", "edit", "e1", "--title", AWAY_TITLE]);
    let uid = machines.join(who);
    leave_with(&machines, who, &uid, Share::Unsettled);
    machines.write(who, &["entry", "edit", "e1", "--title", NEWEST_TITLE]);
    let uid = join_anyway(&machines, who);
    leave_with(&machines, who, &uid, Share::Unsettled);
    machines
}

/// The tests of `$who` leaving with two shares open.
macro_rules! given_a_machine_left_with_two_shares_open {
    ($given:ident, $who:expr) => {
        mod $given {
            use super::*;

            #[test]
            fn when_only_the_older_cant_go_in_then_it_holds_the_newers_line() {
                let machines = left_with_the_older_share_left_out($who);

                assert_eq!(lines(&machines, AWAY_AGAIN)[$who as usize], 1);
            }

            #[test]
            fn when_only_the_older_cant_go_in_then_it_holds_none_of_the_older() {
                let machines = left_with_the_older_share_left_out($who);

                assert_eq!(lines(&machines, AWAY)[$who as usize], 0);
            }

            #[test]
            fn when_only_the_older_cant_go_in_and_all_is_redone_then_every_machine_holds_both_lines_once() {
                let machines = left_with_the_older_share_left_out($who);

                back(&machines, $who);
                redo_all(&machines);

                assert_eq!(
                    [lines(&machines, AWAY), lines(&machines, AWAY_AGAIN)],
                    [[1; 3]; 2]
                );
            }

            #[test]
            fn when_the_newer_needs_what_the_older_cant_bring_then_it_holds_neithers_line() {
                let machines = left_with_two_shares_the_workspace_has_no_place_for($who);

                let held = [AWAY, AWAY_AGAIN].map(|line| lines(&machines, line)[$who as usize]);

                assert_eq!(held, [0; 2]);
            }

            #[test]
            fn when_the_newer_needs_what_the_older_cant_bring_then_it_holds_the_workspaces_entry() {
                let machines = left_with_two_shares_the_workspace_has_no_place_for($who);

                assert!(listing(&machines, IN_SIDE)[$who as usize]);
            }

            #[test]
            fn when_each_gives_e1_a_title_then_it_holds_the_newers() {
                let machines = left_with_two_shares_of_the_title($who);

                assert_eq!(titles(&machines)[$who as usize], NEWEST_TITLE);
            }
        }
    };
}

given_a_machine_left_with_two_shares_open!(given_the_mac_left_with_two_shares_open, Who::Mac);
given_a_machine_left_with_two_shares_open!(given_the_pc_left_with_two_shares_open, Who::Pc);
