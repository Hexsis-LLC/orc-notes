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
