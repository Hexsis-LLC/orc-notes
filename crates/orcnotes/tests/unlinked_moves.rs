//! Machines that share no workspace, moving between sync services in every
//! order: `mac` and `pc` each write a workspace of their own for the same
//! repository, and `box` only reads the others. Every machine keeps its own
//! writes, and ends holding every write of the others, once, in a read-only
//! copy. Each write is a line in the session's log, a global instruction
//! added in that session, and the one before it removed there, so rows
//! outside the workspace name its session (issues #303 and #309).

mod support;

use serde_json::Value;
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
    fn when_they_go_on_to_a_third_and_back_to_the_first_then_every_machine_holds_every_write() {
        let mut world = setup();
        let third = world.start_service();
        world.move_all([BOX, MAC, PC], third);
        world.move_all_back(As::Itself);
        world.assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_it_removes_a_writer_which_returns_to_the_first_then_every_machine_holds_every_write() {
        let mut world = setup();
        world.leave(MAC);
        world.write(MAC, "removed there");
        for machine in [BOX, PC] {
            world.pause(machine);
            world.resume(machine);
        }
        world.resume(MAC);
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

/// Whatever a writer changed while it was away from the service, the reader
/// then reads as the writer does: a return shares the workspace again, and
/// what it held before is replaced.
mod given_a_writer_that_changes_what_it_shared_while_it_is_away {
    use super::*;

    /// The mac makes what it changes later, and every machine holds it; then
    /// it leaves, changes it, and comes back, as `trip` says.
    fn act(trip: fn(&mut World, &Work)) -> World {
        let mut world = World::on_one_service();
        let work = Work::made_on(world.env(MAC));
        world.sync();
        trip(&mut world, &work);
        world.sync();
        world
    }

    #[test]
    fn when_it_pauses_and_resumes_then_the_reader_reads_what_it_reads() {
        let world = act(|world, work| {
            world.pause(MAC);
            work.change_on(world.env(MAC));
            world.resume(MAC);
        });
        assert_eq!(world.reads_that_differ(MAC, BOX), Vec::<String>::new());
    }

    #[test]
    fn when_it_visits_another_service_as_itself_then_the_reader_reads_what_it_reads() {
        let world = act(|world, work| visit(world, work, As::Itself));
        assert_eq!(world.reads_that_differ(MAC, BOX), Vec::<String>::new());
    }

    #[test]
    fn when_it_visits_another_service_and_returns_as_new_then_the_reader_reads_what_it_reads() {
        let world = act(|world, work| visit(world, work, As::New));
        assert_eq!(world.reads_that_differ(MAC, BOX), Vec::<String>::new());
    }

    #[test]
    fn when_it_is_removed_and_added_again_then_the_reader_reads_what_it_reads() {
        let world = act(|world, work| {
            world.leave(MAC);
            work.change_on(world.env(MAC));
            world.join_first(MAC);
        });
        assert_eq!(world.reads_that_differ(MAC, BOX), Vec::<String>::new());
    }

    #[test]
    fn when_every_machine_moves_to_another_service_then_the_reader_reads_what_it_reads() {
        let world = act(|world, work| {
            let second = world.start_service();
            world.pause(MAC);
            work.change_on(world.env(MAC));
            world.join(MAC, second);
            for machine in [PC, BOX] {
                world.pause(machine);
                world.join(machine, second);
            }
        });
        assert_eq!(world.reads_that_differ(MAC, BOX), Vec::<String>::new());
    }

    /// The mac changes its work on another service, then comes back.
    fn visit(world: &mut World, work: &Work, back: As) {
        let second = world.start_service();
        world.pause(MAC);
        world.join(MAC, second);
        work.change_on(world.env(MAC));
        world.now(MAC);
        world.pause(MAC);
        world.come_back(MAC, back);
    }
}

/// The mac renames `repo`, or deletes it, on another service, while the
/// reader stays on the first, then comes back.
mod given_a_writer_that_renames_or_deletes_its_workspace_on_another_service {
    use super::*;

    fn setup(change: fn(&Env)) -> World {
        let mut world = World::on_one_service();
        let second = world.start_service();
        world.pause(MAC);
        world.join(MAC, second);
        change(world.env(MAC));
        world.now(MAC);
        world.pause(MAC);
        world.come_back(MAC, As::Itself);
        world.sync();
        world
    }

    fn renamed() -> World {
        setup(|env| {
            env.write(&["workspace", "rename", "app", "--reason", "Clearer."]);
        })
    }

    #[test]
    fn when_a_renamed_one_comes_back_then_the_reader_lists_it_once_by_its_new_name() {
        let world = renamed();
        assert_eq!(world.workspaces_listed(BOX, MAC), ["app", "side"]);
    }

    #[test]
    fn when_a_renamed_one_comes_back_then_its_former_name_is_refused_on_the_reader() {
        let world = renamed();
        let on = ["--machine", &world.machines[MAC].uid, "--workspace", "repo"];
        let read = [&["entry", "list"], &on[..]].concat();
        assert_eq!(
            world.env(BOX).json(&read)["error"]["code"],
            "WORKSPACE_RENAMED"
        );
    }

    // Only a person at a terminal deletes a workspace, and the tests' terminal
    // is Unix's.
    #[cfg(unix)]
    #[test]
    #[ignore = "red, as on main: the delete never reaches the first service; see #270"]
    fn when_a_deleted_one_comes_back_then_the_reader_no_longer_lists_it() {
        let world = setup(|env| {
            let delete = ["workspace", "delete", "repo"];
            let typed = support::terminal::Stdout::Terminal;
            let run = support::terminal::run_at_terminal(env, &env.repo, &delete, b"repo\n", typed);
            assert_eq!(run.code, 0, "{run:?}");
        });
        assert_eq!(world.workspaces_listed(BOX, MAC), ["side"]);
    }
}

mod given_a_writer_whose_workspace_is_sent_in_parts {
    use super::*;

    /// The mac holds an entry over what one operation holds.
    fn setup() -> World {
        let world = World::on_one_service();
        let env = world.env(MAC);
        let body = env.root.path().join("large.md");
        std::fs::write(&body, LARGE.repeat(300 * 1024 / LARGE.len())).unwrap();
        let add = ["--session", "s1", "entry", "add", "Parse the large file"];
        let status = ["--workflow", "work", "--status", "todo", "--body-file"];
        env.ok(&[&add[..], &status, &[body.to_str().unwrap()]].concat());
        world.sync();
        world
    }

    const LARGE: &str = "Parse it. ";

    #[test]
    fn when_every_machine_moves_and_comes_back_then_every_machine_holds_every_write() {
        let mut world = setup();
        let second = world.start_service();
        world.move_all([MAC, PC, BOX], second);
        world.move_all_back(As::Itself);
        world.assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_every_machine_moves_and_comes_back_then_the_reader_reads_what_it_reads() {
        let mut world = setup();
        let second = world.start_service();
        world.move_all([MAC, PC, BOX], second);
        world.move_all_back(As::Itself);
        assert_eq!(world.reads_that_differ(MAC, BOX), Vec::<String>::new());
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

/// The mac visited another service and came back to the first, which hasn't
/// taken its share yet: the return has recorded its share but not sent it.
mod given_a_writer_back_on_the_first_service_before_it_shared_there {
    use super::*;

    fn setup(back: As) -> World {
        let mut world = World::on_one_service();
        let second = world.start_service();
        world.pause(MAC);
        world.join(MAC, second);
        world.write(MAC, "away");
        world.now(MAC);
        world.pause(MAC);
        world.come_back(MAC, back);
        world
    }

    #[test]
    fn when_it_pauses_writes_and_resumes_then_every_machine_holds_every_write() {
        let mut world = setup(As::Itself);
        world.pause(MAC);
        world.write(MAC, "paused before it shared");
        world.resume(MAC);
        world.assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_it_is_removed_writes_and_is_added_again_then_every_machine_holds_every_write() {
        let mut world = setup(As::Itself);
        world.leave(MAC);
        world.write(MAC, "removed before it shared");
        world.join_first(MAC);
        world.assert_every_machine_holds_every_write();
    }

    #[test]
    fn when_the_reader_must_rebuild_its_copy_first_then_every_machine_holds_every_write() {
        let world = setup(As::New);
        world.now(MAC);
        let uid = &world.machines[MAC].uid;
        let copy = orcnotes::copies::copy_dir(&world.env(BOX).data, uid);
        std::fs::create_dir_all(&copy).unwrap();
        drop(orcnotes_core::Store::open(&copy).unwrap());
        let stopped = serde_json::json!({
            "machine": uid,
            "seq": 1,
            "why": "Rebuilt for the test.",
            "version": orcnotes::copies::REBUILD,
        });
        open(&copy)
            .execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                [orcnotes::copies::STOPPED, &stopped.to_string()],
            )
            .unwrap();
        world.assert_every_machine_holds_every_write();
    }
}

/// The mac's connect records its shares, then stops before it writes
/// `sync.json`, so the mac is still out of sync and writes on.
#[test]
fn given_a_writers_connect_that_stopped_part_way_when_it_connects_again_then_every_machine_holds_every_write()
 {
    let mut world = World::on_one_service();
    world.leave(MAC);
    let settings = world.env(MAC).data.join("sync.json");
    let before = std::fs::read(&settings).unwrap();
    world.join_first(MAC);
    std::fs::write(&settings, before).unwrap();
    world.services[0].remove(&world.machines[MAC].uid);
    world.write(MAC, "after it stopped");
    world.join_first(MAC);
    world.assert_every_machine_holds_every_write();
}

#[test]
fn given_a_removed_writer_that_never_disconnects_when_it_is_added_again_then_every_machine_holds_every_write()
 {
    let mut world = World::on_one_service();
    world.write(MAC, "before it was removed");
    world.services[0].remove(&world.machines[MAC].uid);
    world.env(MAC).ok(&["sync", "status"]);
    world.join_first(MAC);
    world.assert_every_machine_holds_every_write();
}

#[test]
fn given_a_service_that_stopped_answering_when_every_machine_moves_then_each_holds_every_write() {
    let mut world = World::on_one_service();
    world.services[0].stop();
    world.write_all("unsent");
    let second = world.start_service();
    world.move_all([MAC, PC, BOX], second);
    world.assert_every_machine_holds_every_write();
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

#[test]
fn given_a_reader_that_pauses_on_another_service_when_a_writer_joins_then_every_machine_holds_every_write()
 {
    let mut world = World::on_one_service();
    let second = world.start_service();
    for machine in [PC, BOX] {
        world.pause(machine);
        world.join(machine, second);
        world.now(machine);
    }
    world.pause(BOX);
    let token = world.services[second].new_token(&world.machines[BOX].uid);
    let uid = world.machines[BOX].uid.clone();
    world.connect(BOX, second, uid, &token);
    world.pause(MAC);
    world.write(MAC, "moving second");
    world.join(MAC, second);
    world.assert_every_machine_holds_every_write();
}

/// The user adds the mac again without removing the old one, whose copy
/// every reader keeps.
#[test]
fn given_a_writer_added_again_while_the_service_lists_it_when_all_sync_then_every_machine_holds_every_write()
 {
    let mut world = World::on_one_service();
    world.pause(MAC);
    world.write(MAC, "paused");
    let (uid, token) = world.services[0].add_machine("mac2");
    world.connect(MAC, 0, uid, &token);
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
    /// The service it's on.
    service: usize,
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
                    service: 0,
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
        self.machines[machine].service = service;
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

    /// Its service removes `machine`, which learns of it and leaves. It
    /// wrote just before, so once it's added again it receives that write as
    /// another machine's (issue #303).
    fn leave(&mut self, machine: usize) {
        self.write(machine, "before it left");
        let service = self.machines[machine].service;
        self.services[service].remove(&self.machines[machine].uid);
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

    /// The names of the workspaces of `writer` that `reader` lists.
    fn workspaces_listed(&self, reader: usize, writer: usize) -> Vec<String> {
        let listed = self
            .env(reader)
            .json(&["workspace", "list", "--all-machines"]);
        let all = listed["data"]["workspaces"].as_array().unwrap().iter();
        all.filter(|one| one["machine"]["name"] == NAMES[writer])
            .map(|one| one["name"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Each read of the writer's `repo` that `reader` answers otherwise than
    /// the writer does.
    fn reads_that_differ(&self, writer: usize, reader: usize) -> Vec<String> {
        let (writer, reader) = (&self.machines[writer], &self.machines[reader].env);
        let entries = writer.env.json(&["entry", "list", "--all"])["data"]["entries"].clone();
        let ids = entries.as_array().unwrap().iter();
        let ids: Vec<String> = ids.map(|e| e["id"].as_str().unwrap().to_owned()).collect();
        let mut reads: Vec<Vec<&str>> = READS.iter().map(|read| read.to_vec()).collect();
        for id in &ids {
            for read in ["show", "history", "human-note"] {
                reads.push(vec!["entry", read, id]);
            }
        }
        let workflows = writer.env.json(&["workflow", "list"])["data"]["workflows"].clone();
        for workflow in workflows
            .as_array()
            .unwrap_or_else(|| panic!("{workflows}"))
        {
            reads.push(vec!["workflow", "show", workflow["name"].as_str().unwrap()]);
        }
        let mut differing = Vec::new();
        for read in reads {
            let own = writer.env.json(&read);
            let on = ["--machine", &writer.uid, "--workspace", "repo"];
            let all = [&["--json"], &read[..], &on].concat();
            let copied = reader.run_with(&reader.outside(), &all, &[]).json();
            assert_eq!(own["ok"], true, "{read:?}: {own}");
            let (own, copied) = (alike(&own["data"]), alike(&copied["data"]));
            if own != copied {
                differing.push(format!("{read:?}: {own}\n  but {copied}"));
            }
        }
        differing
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

/// What the mac makes before it goes away, and changes while it's away, a
/// change of each kind a workspace holds.
struct Work {
    /// The entry it changes, and the one it waits on.
    build: String,
    ask: String,
    fog: String,
}

impl Work {
    fn made_on(env: &Env) -> Work {
        // More writes than the default context check allows without a resume.
        let often = ["workspace", "set", "--context-check-every", "500"];
        env.write(&[&often[..], &["--user-said", "Check less."]].concat());
        let build = added(env, "Build it");
        let ask = added(env, "Ask first");
        env.write(&["entry", "checklist", "add", &build, "Test it"]);
        env.write(&["entry", "link", &build, "--blocked-by", &ask]);
        let fog = env.write(&["fog", "add", "Unclear scope"]);
        env.write(&["workflow", "create", "side"]);
        env.write(&["workflow", "create", "spare"]);
        Work {
            build,
            ask,
            fog: fog["data"]["fog_item"]["id"].as_str().unwrap().to_owned(),
        }
    }

    fn change_on(&self, env: &Env) {
        let Work { build, ask, fog } = self;
        let over = ["--group", "done"];
        let step = ["--next-step", "Build it on the pc.", "--next-by"];
        let friction = ["friction", "add", "error", "--key", "flaky"];
        let unlink = ["entry", "unlink", build, "--blocked-by", ask];
        let tick = ["entry", "checklist", "tick", build, "1"];
        for args in [
            &[&tick[..], &["--evidence", "It passed."]].concat()[..],
            &[&unlink[..], &["--reason", "It can start."]].concat(),
            &["entry", "edit", build, "--title", "Build it well"],
            &["entry", "edit", build, "--append", "More."],
            &["entry", "deadline", "set", build, "5d"],
            &[&["entry", "next", build], &step[..], &["agent"]].concat(),
            &["entry", "status", ask, "dropped", "--reason", "Answered."],
            &["entry", "delete", ask, "--reason", "Tidy."],
            &["fog", "dismiss", fog, "--reason", "Clear now."],
            &["workflow", "rename", "side", "lane"],
            &["workflow", "delete", "spare"],
            &[&["workflow", "status", "add", "lane", "over"], &over[..]].concat(),
            &["workflow", "status", "rename", "work", "waiting", "held"],
            &[&friction[..], &["--note", "Failed once."]].concat(),
            &["retro", "record", "--summary", "One failed test."],
            &["workspace", "set", "--idle-after", "5d"],
        ] {
            env.write(args);
        }
        // Not through `Env::ok`, which settles the session's first checkpoint
        // in the database, sending no operation.
        let start = ["session", "start", "s2", "--harness", "codex"];
        let started = env.command(&env.repo).args(start).output().unwrap();
        assert!(started.status.success(), "{started:?}");
        // Last: with items left open, s1 writes nothing else.
        let opened = env.write(&["checkpoint", "run"])["data"]["checkpoint"].clone();
        let items = opened["items"].as_array().unwrap();
        let asked = items
            .iter()
            .find(|item| item["kind"] == "friction")
            .unwrap();
        let item = asked["id"].as_str().unwrap();
        env.write(&["checkpoint", "settle", item, "--outcome", "none"]);
    }
}

/// The reads of a workspace, apart from those of one entry.
const READS: &[&[&str]] = &[
    &["session", "list"],
    &["entry", "list", "--all"],
    &["fog", "list"],
    &["workflow", "list"],
    &["friction", "list"],
    &["checkpoint", "list", "--session", "s1"],
    &["changes", "--since", "1d"],
    &["log", "--session", "s1"],
    &["map"],
    &["workspace", "show"],
];

/// `read` without what a copy can't give: its checkout's folder, and the name
/// of the machine a version was written on, which a reader never on that
/// service doesn't know.
fn alike(read: &Value) -> Value {
    let mut read = read.clone();
    if let Some(workspace) = read["workspace"].as_object_mut() {
        workspace.remove("repo_root");
    }
    for version in read["versions"].as_array_mut().into_iter().flatten() {
        version["written_on"] = Value::Null;
    }
    read
}

/// Adds an entry in s1 and returns its ID.
fn added(env: &Env, title: &str) -> String {
    let status = ["--workflow", "work", "--status", "todo"];
    let entry = env.write(&[&["entry", "add", title], &status[..]].concat());
    entry["data"]["entry"]["id"].as_str().unwrap().to_owned()
}

fn open(folder: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(folder.join("orcnotes.db")).unwrap()
}

fn count(conn: &rusqlite::Connection, sql: &str, text: &str) -> i64 {
    conn.query_row(sql, [text], |row| row.get(0)).unwrap()
}
