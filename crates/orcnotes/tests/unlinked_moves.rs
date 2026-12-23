//! Machines that share no workspace, moving between sync services in every
//! order: `mac` and `pc` each write a workspace of their own for the same
//! repository, and `box` only reads the others. Every machine keeps its own
//! writes, and ends holding every write of the others, once, in a read-only
//! copy. Each write is a line in the session's log, a global instruction
//! added in that session, and the one before it removed there, so rows
//! outside the workspace name its session (issues #303 and #309).

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use support::Env;
use support::sync_service::SyncService;

const MAC: usize = 0;
const PC: usize = 1;
const BOX: usize = 2;
const NAMES: [&str; 3] = ["mac", "pc", "box"];

/// Under which identity a machine comes back to a service it was on.
#[derive(Clone, Copy, PartialEq)]
enum As {
    /// The one it had, with a new connect token.
    Itself,
    /// A new one: the user removed the old one and added it again.
    New,
}

mod given_every_machine_moves_to_another_service {
    use super::*;

    fn act(order: [usize; 3]) -> World {
        let mut world = World::on_one_service();
        let second = world.start_service();
        world.move_all(order, second);
        world
    }

    #[test]
    fn when_the_writers_move_first_then_every_machine_holds_every_write() {
        act([MAC, PC, BOX]).assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_the_reader_moves_first_then_every_machine_holds_every_write() {
        act([BOX, PC, MAC]).assert_every_machine_holds_every_write();
    }
}

mod given_every_machine_moved_to_another_service {
    use super::*;

    fn setup() -> World {
        let mut world = World::on_one_service();
        let second = world.start_service();
        world.move_all([MAC, PC, BOX], second);
        world
    }

    #[test]
    fn when_they_move_to_a_third_then_every_machine_holds_every_write() {
        let mut world = setup();
        let third = world.start_service();
        world.move_all([PC, BOX, MAC], third);
        world.assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_they_move_back_as_themselves_then_every_machine_holds_every_write() {
        let mut world = setup();
        world.move_all_back(As::Itself);
        world.assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_they_move_back_as_new_machines_then_every_machine_holds_every_write() {
        let mut world = setup();
        world.move_all_back(As::New);
        world.assert_every_machine_holds_every_write();
    }
}

mod given_one_machine_moves_alone_while_the_others_write {
    use super::*;

    /// `machine` goes to another service, writes there, and comes back.
    fn act(machine: usize, back: As) -> World {
        let mut world = World::on_one_service();
        let second = world.start_service();
        world.pause(machine);
        world.write(machine, "paused");
        world.join(machine, second);
        world.others_write(machine, "stayed");
        world.write(machine, "away");
        world.now(machine);
        world.others_write(machine, "stayed on");
        world.pause(machine);
        world.write(machine, "paused again");
        world.come_back(machine, back);
        world
    }

    #[test]
    fn when_a_writer_comes_back_as_itself_then_every_machine_holds_every_write() {
        act(MAC, As::Itself).assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_a_writer_comes_back_as_a_new_machine_then_every_machine_holds_every_write() {
        act(MAC, As::New).assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_the_reader_comes_back_as_itself_then_every_machine_holds_every_write() {
        act(BOX, As::Itself).assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_the_reader_comes_back_as_a_new_machine_then_every_machine_holds_every_write() {
        act(BOX, As::New).assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_a_writer_comes_back_then_it_writes_before_it_syncs() {
        let mut world = World::on_one_service();
        let second = world.start_service();
        world.pause(MAC);
        world.join(MAC, second);
        world.pause(MAC);
        world.come_back(MAC, As::Itself);

        let run = world.log(MAC, "Back, before a sync now.");

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn when_a_writer_comes_back_then_every_snapshot_it_sent_is_one_0_6_0_reads() {
        let world = act(MAC, As::Itself);
        let newer = world.count_on_the_first_service(
            "SELECT COUNT(*) FROM operations
              WHERE kind = 'workspace.snapshot' AND json_extract(envelope, '$.body.v') <> 1",
        );
        assert_eq!(newer, 0);
    }
}

mod given_a_machine_the_service_removed {
    use super::*;

    /// `machine` left sync and wrote on its own while the others wrote on.
    fn setup(machine: usize) -> World {
        let mut world = World::on_one_service();
        world.leave(machine);
        world.write(machine, "out of sync");
        world.others_write(machine, "stayed");
        world
    }

    #[test]
    fn when_a_writer_is_added_again_then_every_machine_holds_every_write() {
        let mut world = setup(MAC);
        world.join_first(MAC);
        world.assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_the_reader_is_added_again_then_every_machine_holds_every_write() {
        let mut world = setup(BOX);
        world.join_first(BOX);
        world.assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_every_machine_then_moves_to_another_service_then_each_holds_every_write() {
        let mut world = setup(MAC);
        let second = world.start_service();
        world.join(MAC, second);
        for machine in [PC, BOX] {
            world.pause(machine);
            world.join(machine, second);
        }
        world.assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_a_writer_is_removed_and_added_twice_then_every_machine_holds_every_write() {
        let mut world = setup(MAC);
        world.join_first(MAC);
        world.write(MAC, "added again");
        world.leave(MAC);
        world.write(MAC, "out again");
        world.join_first(MAC);
        world.assert_every_machine_holds_every_write();
    }
}

#[test]
fn given_a_writer_that_pauses_and_writes_when_it_resumes_then_every_machine_holds_every_write() {
    let mut world = World::on_one_service();
    world.pause(MAC);
    world.write(MAC, "paused");
    world.others_write(MAC, "stayed");
    world.resume(MAC);
    world.assert_every_machine_holds_every_write();
}

/// Three machines, what each wrote, and the services they move between.
struct World {
    /// The services, the one they started on first.
    services: Vec<SyncService>,
    machines: Vec<Machine>,
    /// Every line written, by any machine.
    lines: Vec<String>,
    /// The one global instruction each writer has kept.
    kept: BTreeMap<usize, String>,
}

struct Machine {
    env: Env,
    /// Its identity on the first service, and on the one it's on.
    first_uid: String,
    uid: String,
    /// How many writes it made, and whether it has a workspace to write in.
    writes: usize,
    writer: bool,
}

impl World {
    fn on_one_service() -> World {
        let machines = NAMES
            .iter()
            .map(|name| {
                let env = Env::new();
                let writer = *name != "box";
                if writer {
                    std::fs::write(
                        env.repo.join(".git/config"),
                        "[remote \"origin\"]\n\turl = git@github.com:Acme/App.git\n",
                    )
                    .unwrap();
                    // A workspace before it, so a copy that takes a new
                    // snapshot of `repo` gives its rows other row IDs.
                    let side = env.root.path().join("side");
                    std::fs::create_dir_all(side.join(".git")).unwrap();
                    let start = ["session", "start", "s0", "--harness", "claude-code"];
                    for args in [&["init"][..], &start] {
                        let run = env.run_with(&side, args, &[]);
                        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
                    }
                    env.ok(&["init"]);
                    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
                    env.ack_pending("s1");
                }
                Machine {
                    env,
                    first_uid: String::new(),
                    uid: String::new(),
                    writes: 0,
                    writer,
                }
            })
            .collect();
        let mut world = World {
            services: vec![SyncService::start()],
            machines,
            lines: Vec::new(),
            kept: BTreeMap::new(),
        };
        for machine in [MAC, PC, BOX] {
            world.join_first(machine);
        }
        world.write_all("start");
        world.sync();
        world
    }

    fn env(&self, machine: usize) -> &Env {
        &self.machines[machine].env
    }

    fn start_service(&mut self) -> usize {
        self.services.push(SyncService::start());
        self.services.len() - 1
    }

    fn connect(&mut self, machine: usize, service: usize, uid: String, token: &str) {
        self.env(machine).ok(&[
            "sync",
            "connect",
            &self.services[service].url(),
            "--token",
            token,
            "--share-workspaces",
        ]);
        if service == 0 {
            self.machines[machine].first_uid = uid.clone();
        }
        self.machines[machine].uid = uid;
    }

    /// Adds `machine` to `service` and connects it.
    fn join(&mut self, machine: usize, service: usize) {
        let (uid, token) = self.services[service].add_machine(NAMES[machine]);
        self.connect(machine, service, uid, &token);
    }

    fn join_first(&mut self, machine: usize) {
        self.join(machine, 0);
    }

    /// Connects `machine` to the first service as the machine it was there.
    fn resume(&mut self, machine: usize) {
        let uid = self.machines[machine].first_uid.clone();
        let token = self.services[0].new_token(&uid);
        self.connect(machine, 0, uid, &token);
    }

    fn come_back(&mut self, machine: usize, back: As) {
        if back == As::New {
            self.services[0].remove(&self.machines[machine].first_uid);
            self.join_first(machine);
        } else {
            self.resume(machine);
        }
    }

    fn pause(&self, machine: usize) {
        self.env(machine)
            .ok(&["sync", "disconnect", "--reason", "It moves."]);
    }

    /// The first service removes `machine`, which learns of it and leaves. It
    /// wrote just before, so once it's added again it receives that write as
    /// another machine's (issue #303).
    fn leave(&mut self, machine: usize) {
        self.write(machine, "before it left");
        self.services[0].remove(&self.machines[machine].uid);
        self.env(machine).ok(&["sync", "status"]);
        self.pause(machine);
    }

    fn move_all(&mut self, order: [usize; 3], to: usize) {
        for machine in order {
            self.pause(machine);
            self.write(machine, "moving");
            self.join(machine, to);
        }
        self.sync();
    }

    fn move_all_back(&mut self, back: As) {
        for machine in [MAC, PC, BOX] {
            self.pause(machine);
            self.write(machine, "moving back");
            self.come_back(machine, back);
        }
        self.sync();
    }

    fn log(&self, machine: usize, text: &str) -> support::Run {
        self.env(machine)
            .run(&["--session", "s1", "log", "add", text, "--no-promise"])
    }

    /// One write, which must stand whatever its machine's connection is.
    fn write(&mut self, machine: usize, when: &str) {
        if !self.machines[machine].writer {
            return;
        }
        self.machines[machine].writes += 1;
        let text = format!(
            "{} {when} {}",
            NAMES[machine], self.machines[machine].writes
        );
        let run = self.log(machine, &text);
        assert_eq!(run.code, 0, "{text}: {}{}", run.stdout, run.stderr);
        let env = self.env(machine);
        let session = ["--session", "s1", "instructions"];
        env.ok(&[
            &session[..],
            &["add", &text, "--layer", "global", "--cadence", "close"],
        ]
        .concat());
        if let Some(before) = self.kept.get(&machine) {
            let id: String = open(&env.data)
                .query_row(
                    "SELECT 'i' || number FROM instructions WHERE text = ?1",
                    [before],
                    |row| row.get(0),
                )
                .unwrap();
            env.ok(&[&session[..], &["remove", &id, "--reason", "Replaced."]].concat());
        }
        self.kept.insert(machine, text.clone());
        self.lines.push(text);
    }

    fn write_all(&mut self, when: &str) {
        for machine in [MAC, PC, BOX] {
            self.write(machine, when);
        }
    }

    /// The machines but `away` write and sync.
    fn others_write(&mut self, away: usize, when: &str) {
        for machine in [MAC, PC, BOX] {
            if machine != away {
                self.write(machine, when);
                self.now(machine);
            }
        }
    }

    fn now(&self, machine: usize) {
        let synced = self.env(machine).json(&["sync", "now"]);
        assert_eq!(synced["ok"], true, "{}: {synced}", NAMES[machine]);
        assert_eq!(
            synced["data"]["stopped"],
            serde_json::json!([]),
            "{} stopped a copy",
            NAMES[machine]
        );
    }

    fn sync(&self) {
        for _ in 0..2 {
            for machine in [MAC, PC, BOX] {
                self.now(machine);
            }
        }
    }

    fn count_on_the_first_service(&self, sql: &str) -> i64 {
        rusqlite::Connection::open(self.services[0].database())
            .unwrap()
            .query_row(sql, [], |row| row.get(0))
            .unwrap()
    }

    /// Every database `machine` keeps: its own, then each copy.
    fn databases(&self, machine: usize) -> Vec<PathBuf> {
        let data = &self.env(machine).data;
        let copies = std::fs::read_dir(data.join("sync/machines")).unwrap();
        let mut folders = vec![data.clone()];
        folders.extend(copies.flatten().map(|dir| dir.path()));
        folders.retain(|dir| dir.join("orcnotes.db").exists());
        folders
    }

    /// Writes and syncs once more on every machine, then checks that each
    /// holds every line once: its own in its database, and each other
    /// machine's in its copy of that machine alone; that it applies the one
    /// instruction each writer kept; and that no row names a missing one.
    fn assert_every_machine_holds_every_write(mut self) {
        self.sync();
        self.write_all("at the end");
        self.sync();
        let mut wrong = Vec::new();
        for reader in [MAC, PC, BOX] {
            let (name, data) = (NAMES[reader], self.env(reader).data.clone());
            // The first command after a sync keeps the others' instructions.
            self.env(reader)
                .run(&["instructions", "list", "--layer", "global"]);
            let own = open(&data);
            for writer in [MAC, PC] {
                let copy = data.join("sync/machines").join(&self.machines[writer].uid);
                let held = open(if writer == reader { &data } else { &copy });
                let prefix = format!("{} ", NAMES[writer]);
                for line in self.lines.iter().filter(|line| line.starts_with(&prefix)) {
                    let lines = "SELECT COUNT(*) FROM log_lines WHERE text = ?1";
                    let applied = "SELECT COUNT(*) FROM instructions
                                    WHERE text = ?1 AND removed_at IS NULL";
                    let kept = i64::from(self.kept.get(&writer) == Some(line));
                    for (what, found, expected) in [
                        ("holds the line", count(&held, lines, line), 1),
                        (
                            "has the line in its own database",
                            count(&own, lines, line),
                            i64::from(writer == reader),
                        ),
                        ("applies the instruction", count(&own, applied, line), kept),
                    ] {
                        if found != expected {
                            wrong.push(format!("{name} {what} '{line}' {found} times"));
                        }
                    }
                }
            }
            for folder in self.databases(reader) {
                let broken = "SELECT COUNT(*) FROM pragma_foreign_key_check WHERE ?1 = ''";
                let broken = count(&open(&folder), broken, "");
                if broken != 0 {
                    wrong.push(format!(
                        "{name}'s {} breaks {broken} references",
                        folder.display()
                    ));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}

fn open(folder: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(folder.join("orcnotes.db")).unwrap()
}

fn count(conn: &rusqlite::Connection, sql: &str, text: &str) -> i64 {
    conn.query_row(sql, [text], |row| row.get(0)).unwrap()
}
