//! The service's drop, end to end (prune-old-work FR-001 to FR-004, AC-001,
//! AC-003): a machine records a full copy of its work and asks its service
//! to drop what the copy replaces, and every other machine, wherever it had
//! read to, still ends with the same work. No command asks yet, so the
//! tests do, through `support::full_copy`.

// A build that shares workspaces sends no full copy of a linked one yet,
// and the service's own tests cover what it drops of one.
#![cfg(not(feature = "sharing"))]

mod support;

use orcnotes::copies;
use orcnotes_core::sync::snapshot;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use support::linked::{connect_with, go_offline, go_online};
use support::sync_service::SyncService;
use support::{Env, full_copy};

/// AC-001, and a machine that stopped partway through the changes that go.
mod given_fifteen_thousand_changes_a_full_copy_replaces {
    use super::*;

    /// The service, the mac, the machine that stopped partway, and how many
    /// operations the mac's ask dropped.
    fn setup() -> (SyncService, Machine, Machine, i64) {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        mac.make_changes(100);
        mac.repeat_a_line(1_000);
        mac.sync();
        let partway = Machine::reading(&service, "partway");
        partway.sync();
        mac.repeat_a_line(13_900);
        mac.hand_over(&service);
        let (_, dropped) = mac.replace_its_changes();
        (service, mac, partway, dropped)
    }

    #[test]
    fn then_the_service_drops_them_all() {
        let (_service, _mac, _partway, dropped) = setup();
        assert!(dropped >= 15_000, "{dropped}");
    }

    #[test]
    fn when_a_new_machine_connects_then_it_ends_with_the_same_work() {
        let (service, mac, _partway, _) = setup();
        let new = Machine::reading(&service, "new");
        new.sync();
        assert_same(&new.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_a_new_machine_connects_then_it_receives_the_copy_instead_of_the_changes() {
        let (service, _mac, _partway, _) = setup();
        let new = Machine::reading(&service, "new");
        let received = new.sync()["data"]["received"].as_i64().unwrap();
        assert!(received < 100, "{received}");
    }

    #[test]
    fn when_a_machine_that_stopped_partway_returns_then_it_ends_with_the_same_work() {
        let (_service, mac, partway, _) = setup();
        partway.sync();
        assert_same(&partway.work_of(&mac), &mac.work());
    }
}

/// The mac's changes, and where each other machine had read to when the mac
/// recorded its full copy and the service dropped what it replaces.
mod given_a_few_changes_a_full_copy_replaces {
    use super::*;

    /// A service, the mac with some changes sent, and another machine that
    /// has read them, all but the last few when it `stopped_early`.
    fn setup(stopped_early: bool) -> (SyncService, Machine, Machine) {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        mac.make_changes(10);
        mac.sync();
        let pc = Machine::working(&service, "pc");
        pc.sync();
        mac.make_changes(10);
        mac.sync();
        if !stopped_early {
            pc.sync();
        }
        (service, mac, pc)
    }

    #[test]
    fn when_a_machine_that_stopped_partway_returns_then_it_ends_with_the_same_work() {
        let (_service, mac, pc) = setup(true);
        mac.replace_its_changes();
        pc.sync();
        assert_same(&pc.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_a_machine_that_had_read_everything_returns_then_it_ends_with_the_same_work() {
        let (_service, mac, pc) = setup(false);
        mac.replace_its_changes();
        pc.sync();
        assert_same(&pc.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_the_mac_writes_on_then_a_machine_that_stopped_partway_ends_with_the_same_work() {
        let (_service, mac, pc) = setup(true);
        mac.replace_its_changes();
        mac.make_changes(10);
        mac.sync();
        pc.sync();
        assert_same(&pc.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_a_machine_returns_with_its_own_unsent_changes_then_the_mac_ends_with_them() {
        let (_service, mac, pc) = setup(true);
        go_offline(&pc.env);
        pc.make_changes(10);
        mac.replace_its_changes();
        go_online(&pc.env);

        pc.sync();
        mac.sync();

        assert_same(&mac.work_of(&pc), &pc.work());
    }

    #[test]
    fn when_the_mac_asks_twice_then_a_machine_that_stopped_partway_ends_with_the_same_work() {
        let (_service, mac, pc) = setup(true);
        let (asked, _) = mac.replace_its_changes();
        full_copy::ask(&mac.env, &asked);
        pc.sync();
        assert_same(&pc.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_the_mac_asks_twice_then_the_second_drops_nothing() {
        let (_service, mac, _pc) = setup(false);
        let (asked, _) = mac.replace_its_changes();
        assert_eq!(full_copy::ask(&mac.env, &asked), 0);
    }

    #[test]
    fn when_the_range_asked_for_is_wrong_then_a_new_machine_still_receives_every_change() {
        let (service, mac, _pc) = setup(false);
        let before = service.last_seq();
        let mut asked = full_copy::record(&mac.env);
        mac.sync();
        asked["copies"][0]["last"] = json!(asked["copies"][0]["last"].as_i64().unwrap() + 1);

        full_copy::try_ask(&mac.env, &asked);

        let new = Machine::reading(&service, "new");
        let received = new.sync()["data"]["received"].as_i64().unwrap();
        assert!(received >= before, "{received} of {before}");
    }

    #[test]
    fn when_the_mac_is_removed_and_added_again_then_a_new_machine_ends_with_its_work() {
        let (service, mut mac, _pc) = setup(false);
        mac.replace_its_changes();
        mac.remove_and_add_again(&service, "mac");
        mac.make_changes(10);
        mac.replace_its_changes();

        let new = Machine::reading(&service, "new");
        new.sync();

        assert_same(&new.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_a_reader_is_removed_and_added_again_then_it_ends_with_the_same_work() {
        let (service, mac, mut pc) = setup(true);
        mac.replace_its_changes();
        pc.remove_and_add_again(&service, "pc");
        pc.sync();
        assert_same(&pc.work_of(&mac), &mac.work());
    }
}

/// What a machine share carries of the changes that name no workspace, which
/// the service drops for it (FR-002).
mod given_a_change_of_each_kind_that_names_no_workspace {
    use super::*;

    const WORDS: [&str; 2] = ["--user-said", "Do."];

    fn act() -> (SyncService, Machine, Machine) {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        let env = &mac.env;
        let id = |added: Value| {
            let id = added["data"]["instruction"]["id"].as_str();
            id.unwrap_or_else(|| panic!("{added}")).to_owned()
        };
        let add = |text: &str, scope: &[&str]| {
            let add = ["instructions", "add", text, "--cadence", "every:900"];
            id(env.write(&[&add[..], scope].concat()))
        };
        let edited = add("Say what broke.", &["--layer", "global"]);
        env.write(&[
            "instructions",
            "edit",
            &edited,
            "--text",
            "Say why it broke.",
        ]);
        let removed = add("Say it twice.", &["--layer", "global"]);
        env.write(&[
            "instructions",
            "remove",
            &removed,
            "--reason",
            "Once is enough.",
        ]);
        add("Quote it.", &["--layer", "harness", "--harness", "codex"]);
        add("Only here.", &["--layer", "machine", "--machine", "mac"]);
        let policy = ["friction", "policy"];
        let global = ["--scope", "global"];
        env.write(&[&policy[..], &["set", "shell", "fix"], &global, &WORDS].concat());
        env.write(&[&policy[..], &["set", "error", "fix"], &global, &WORDS].concat());
        env.write(&[&policy[..], &["clear", "error"], &global, &WORDS].concat());
        env.ok(&["harness", "add", "pi", "--name", "Pi"]);
        env.ok(&["machine", "add", "buildbox", "--reason", "It builds."]);
        mac.sync();
        mac.replace_its_changes();
        let new = Machine::reading(&service, "new");
        new.sync();
        (service, mac, new)
    }

    #[test]
    fn when_a_new_machine_reads_after_the_drop_then_it_holds_what_each_did() {
        let (_service, mac, new) = act();
        assert_same(&new.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_a_new_machine_reads_after_the_drop_then_it_knows_the_machine_that_was_added() {
        let (_service, mac, new) = act();
        mac.env.write(&[
            "entry",
            "next",
            "e1",
            "--next-step",
            "Build it.",
            "--next-by",
            "agent",
            "--runs-on",
            "buildbox",
        ]);
        mac.sync();
        new.sync();
        assert_same(&new.work_of(&mac), &mac.work());
    }
}

/// Made-up orders of everything three machines do around drops: the mac and
/// the pc work and drop, the box only reads, and each may be offline, have
/// stopped anywhere, or be removed and added again.
mod given_any_order_of_writes_syncs_copies_and_drops {
    use super::*;

    const STEPS: usize = 40;

    #[test]
    fn when_every_machine_returns_then_each_ends_with_the_others_work_order_1() {
        run(1);
    }

    #[test]
    fn when_every_machine_returns_then_each_ends_with_the_others_work_order_2() {
        run(2);
    }

    #[test]
    fn when_every_machine_returns_then_each_ends_with_the_others_work_order_3() {
        run(3);
    }

    #[test]
    fn when_every_machine_returns_then_each_ends_with_the_others_work_order_4() {
        run(4);
    }

    fn run(seed: u64) {
        let mut fleet = Fleet::new(seed);
        for _ in 0..STEPS {
            fleet.step();
        }
        for _ in 0..2 {
            for machine in &fleet.machines {
                go_online(&machine.env);
                machine.sync();
            }
        }
        let new = Machine::reading(&fleet.service, "new");
        new.sync();
        fleet.machines.push(new);
        for reader in &fleet.machines {
            for writer in &fleet.machines[..WRITERS] {
                if reader.uid != writer.uid {
                    println!("seed {seed}: {}", fleet.did.join(", "));
                    assert_same(&reader.work_of(writer), &writer.work());
                }
            }
        }
    }

    /// The machines that write come first.
    const WRITERS: usize = 2;
    const NAMES: [&str; 3] = ["mac", "pc", "box"];
    /// The friction kind each writer sets a policy for.
    const KINDS: [&str; WRITERS] = ["shell", "error"];

    struct Fleet {
        service: SyncService,
        machines: Vec<Machine>,
        /// The last copy each writer recorded, and asked about or not.
        asked: [Option<Value>; WRITERS],
        random: u64,
        /// How many friction policies each writer set.
        policies: [usize; WRITERS],
        did: Vec<String>,
    }

    impl Fleet {
        fn new(seed: u64) -> Fleet {
            let service = SyncService::start();
            let machines = vec![
                Machine::working(&service, NAMES[0]),
                Machine::working(&service, NAMES[1]),
                Machine::reading(&service, NAMES[2]),
            ];
            Fleet {
                service,
                machines,
                asked: [None, None],
                random: seed,
                policies: [0; WRITERS],
                did: Vec::new(),
            }
        }

        /// A made-up number below `below`, the same for a seed on each run
        /// (the constants are those of Knuth's MMIX generator).
        fn pick(&mut self, below: usize) -> usize {
            self.random = self
                .random
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from((self.random >> 33) % below as u64).unwrap()
        }

        fn step(&mut self) {
            let action = self.pick(20);
            let any = self.pick(NAMES.len());
            let writer = self.pick(WRITERS);
            let what = match action {
                0..=7 => self.write(writer),
                8..=10 => {
                    go_online(&self.machines[any].env);
                    self.machines[any].sync();
                    format!("{} syncs", NAMES[any])
                }
                11 | 12 => {
                    go_offline(&self.machines[any].env);
                    format!("{} goes offline", NAMES[any])
                }
                13 => {
                    self.record(writer);
                    format!("{} records a copy", NAMES[writer])
                }
                14 | 15 => self.ask(writer),
                16 | 17 => self.ask_while_another_syncs(writer),
                18 => self.ask_wrongly(writer),
                _ => {
                    self.machines[any].remove_and_add_again(&self.service, NAMES[any]);
                    if any < WRITERS {
                        self.asked[any] = None;
                    }
                    format!("{} is removed and added again", NAMES[any])
                }
            };
            self.did.push(what);
        }

        fn write(&mut self, writer: usize) -> String {
            let change = self.pick(6);
            let number = self.did.len();
            let env = &self.machines[writer].env;
            env.ack_pending("s1");
            let text = format!("Change {number}.");
            let words = ["--user-said", "Do."];
            match change {
                0 => env.write(&["log", "add", &text, "--entry", "e1"]),
                1 => env.write(&[
                    "entry",
                    "add",
                    &text,
                    "--workflow",
                    "work",
                    "--status",
                    "todo",
                ]),
                2 => env.write(&["fog", "add", &text]),
                3 => {
                    let layer = ["--layer", "global", "--cadence", "start"];
                    env.write(&[&["instructions", "add", &text][..], &layer].concat())
                }
                4 => {
                    // A new mode each time, as the one it has is no change.
                    self.policies[writer] += 1;
                    let mode = ["fix", "surface", "instruct"][self.policies[writer] % 3];
                    let policy = ["friction", "policy", "set", KINDS[writer], mode];
                    env.write(&[&policy[..], &["--scope", "global"], &words].concat())
                }
                _ => {
                    // A session of its own, under every start instruction
                    // there is.
                    let session = format!("n{number}");
                    env.ok(&["session", "start", &session, "--harness", "codex"]);
                    env.ack_pending(&session);
                    let checkpoint = ["--session", &session, "checkpoint"];
                    env.ok(&[&checkpoint[..], &["run"]].concat());
                    env.ok(&[&checkpoint[..], &["settle", "c1.1", "--outcome", "none"]].concat());
                    env.json(&["--session", &session, "log", "add", &text])
                }
            };
            format!("{} makes change {change}", NAMES[writer])
        }

        fn record(&mut self, writer: usize) {
            self.asked[writer] = Some(full_copy::record(&self.machines[writer].env));
        }

        /// What to ask for the writer's last copy, sent; it records one when
        /// it has none.
        fn sent_copy(&mut self, writer: usize) -> Value {
            if self.asked[writer].is_none() {
                self.record(writer);
            }
            go_online(&self.machines[writer].env);
            self.machines[writer].sync();
            self.asked[writer].clone().unwrap()
        }

        fn ask(&mut self, writer: usize) -> String {
            let asked = self.sent_copy(writer);
            let dropped = full_copy::ask(&self.machines[writer].env, &asked);
            format!("{} asks and {dropped} go", NAMES[writer])
        }

        fn ask_while_another_syncs(&mut self, writer: usize) -> String {
            let asked = self.sent_copy(writer);
            let other = &self.machines[(writer + 1) % NAMES.len()];
            go_online(&other.env);
            let dropped = std::thread::scope(|threads| {
                threads.spawn(|| other.sync());
                full_copy::ask(&self.machines[writer].env, &asked)
            });
            format!("{} asks as another syncs and {dropped} go", NAMES[writer])
        }

        /// An ask about the other writer's copy, which drops nothing.
        fn ask_wrongly(&mut self, writer: usize) -> String {
            let other = 1 - writer;
            let asked = self.sent_copy(other);
            let answer = full_copy::try_ask(&self.machines[writer].env, &asked);
            assert_eq!(answer["error"]["code"], "REPLACED_MISMATCH", "{answer}");
            format!("{} asks about {}'s copy", NAMES[writer], NAMES[other])
        }
    }
}

/// A connected machine.
struct Machine {
    env: Env,
    uid: String,
}

impl Machine {
    /// One with a workspace `repo`, its session `s1` and the entry `e1`,
    /// that no checkpoint, context check, or drift interrupts.
    fn working(service: &SyncService, name: &str) -> Machine {
        let env = Env::with_session();
        let set = ["workspace", "set", "--checkpoint-every", "1000000"];
        let more = [
            "--drift-after",
            "1000000",
            "--context-check-every",
            "1000000",
            "--user-said",
            "Rarely.",
        ];
        env.write(&[&set[..], &more].concat());
        let add = [
            "entry",
            "add",
            "Ship it",
            "--workflow",
            "work",
            "--status",
            "todo",
        ];
        env.write(&add);
        Machine::connected(service, name, env)
    }

    /// One that only reads the others' work.
    fn reading(service: &SyncService, name: &str) -> Machine {
        Machine::connected(service, name, Env::new())
    }

    fn connected(service: &SyncService, name: &str, mut env: Env) -> Machine {
        let (uid, token) = service.add_machine(name);
        connect_with(&env, service, &token);
        // Settling a new session's first checkpoint for it records nothing.
        env.settle_first_checkpoints = false;
        Machine { env, uid }
    }

    /// Sends and receives everything, and stops no copy.
    fn sync(&self) -> Value {
        let synced = self.env.json(&["sync", "now"]);
        assert_eq!(synced["data"]["stopped"], json!([]), "{synced}");
        synced
    }

    /// Records a full copy of its work, sends it, and asks the service to
    /// drop what it replaces: what it asked, and how many operations went.
    fn replace_its_changes(&self) -> (Value, i64) {
        let asked = full_copy::record(&self.env);
        self.sync();
        let dropped = full_copy::ask(&self.env, &asked);
        (asked, dropped)
    }

    /// The admin removes it and adds it again under `name`, so it connects
    /// afresh under a new identity.
    fn remove_and_add_again(&mut self, service: &SyncService, name: &str) {
        service.remove(&self.uid);
        go_online(&self.env);
        self.env.ok(&["sync", "status"]);
        self.env
            .ok(&["sync", "disconnect", "--reason", "Removed from sync."]);
        let (uid, token) = service.add_machine(name);
        connect_with(&self.env, service, &token);
        self.uid = uid;
    }

    /// Makes `count` changes with the CLI's own commands, in this process,
    /// so thousands take seconds. They wait to be sent.
    fn make_changes(&self, count: usize) {
        use clap::Parser;
        use orcnotes_core::sync::settings::{Files, writer};
        let mut store = orcnotes_core::Store::open(&self.env.data).unwrap();
        store.set_writer(writer(&Files::in_dir(&self.env.data)).unwrap());
        let quick = "PRAGMA synchronous = OFF";
        store.connection().execute_batch(quick).unwrap();
        for change in 0..count {
            let text = format!("Made-up change {change}: the parser drops a quote.");
            let args = match change % 5 {
                0 => vec!["entry", "edit", "e1", "--title", &text],
                1 => vec![
                    "entry",
                    "next",
                    "e1",
                    "--next-step",
                    &text,
                    "--next-by",
                    "agent",
                ],
                _ => vec!["log", "add", &text],
            };
            let all = [&["orcnotes", "--session", "s1"][..], &args].concat();
            let mut cli = orcnotes::cli::Cli::parse_from(all);
            let mut ctx = orcnotes::context::Context::new(&cli, String::new())
                .with_store(store)
                .with_cwd(self.env.repo.clone());
            let prepared = orcnotes::operations::prepare(&mut cli.command).unwrap();
            ctx.record_as(cli.command.clone(), prepared);
            if let Err(failure) = orcnotes::commands::run(&cli.command, &mut ctx) {
                panic!("change {change}: {}", failure.error.message);
            }
            store = ctx.into_store();
        }
    }

    /// Makes `count` changes at once: one line logged with the CLI, then
    /// the same again with its own IDs and text, as `log add` leaves it.
    fn repeat_a_line(&self, count: usize) {
        self.env.write(&["log", "add", "A line of its own."]);
        let new_gid = orcnotes_core::sync::scope::new_gid;
        let mut store = orcnotes_core::Store::open(&self.env.data).unwrap();
        store
            .write(|tx| {
                let last: String = tx.query_row(
                    "SELECT envelope FROM sync_outbox ORDER BY machine_seq DESC LIMIT 1",
                    [],
                    |row| row.get(0),
                )?;
                let mut line: Value = serde_json::from_str(&last)?;
                let repeated = line["op"].as_str().unwrap().to_owned();
                let logged = line["body"]["new"]["gids"][0].as_str().unwrap().to_owned();
                let machine_seq = line["machine_seq"].as_i64().unwrap();
                for seq in (machine_seq + 1..).take(count - 1) {
                    let (op, gid) = (new_gid(), new_gid());
                    let text = format!("Made-up change {seq}: the parser drops a quote.");
                    line["op"] = json!(op);
                    line["machine_seq"] = json!(seq);
                    line["body"]["text"] = json!(text);
                    line["body"]["new"]["gids"][0] = json!(gid);
                    tx.prepare_cached(
                        "INSERT INTO log_lines (session_id, text, written_at, gid, applied_at)
                         SELECT session_id, ?2, written_at, ?3, applied_at
                           FROM log_lines WHERE gid = ?1",
                    )?
                    .execute([&logged, &text, &gid])?;
                    tx.prepare_cached(
                        "INSERT INTO sync_outbox
                             (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
                         SELECT ?2, machine, ?3, workspace, kind, ?4, recorded_at
                           FROM sync_outbox WHERE op = ?1",
                    )?
                    .execute(rusqlite::params![
                        repeated,
                        op,
                        seq,
                        line.to_string()
                    ])?;
                }
                let made = i64::try_from(count - 1).unwrap();
                tx.execute(
                    "UPDATE sessions SET write_count = write_count + ?1 WHERE name = 's1'",
                    [made],
                )?;
                tx.execute(
                    "UPDATE sync_state SET value = ?1 WHERE key LIKE 'machine_seq:%'",
                    [(machine_seq + made).to_string()],
                )?;
                Ok(())
            })
            .unwrap();
    }

    /// Puts everything unsent in the service's database, as sending it in
    /// pages leaves it, since thousands of operations take a minute to send
    /// in a debug build.
    fn hand_over(&self, service: &SyncService) {
        let outbox = self.env.data.join("orcnotes.db");
        service.execute(&format!(
            "ATTACH '{}' AS sender;
             INSERT INTO operations
               (op, machine_id, machine_seq, workspace, kind, envelope, size, received_at)
             SELECT op, (SELECT id FROM machines WHERE uid = machine), machine_seq, workspace,
                    kind, envelope, length(CAST(envelope AS BLOB)), recorded_at
               FROM sender.sync_outbox WHERE sent_at IS NULL ORDER BY machine_seq;
             UPDATE sender.sync_outbox SET sent_at = recorded_at,
                    seq = (SELECT o.seq FROM main.operations o WHERE o.op = sync_outbox.op)
              WHERE sent_at IS NULL;
             DETACH sender;",
            outbox.display()
        ));
    }

    fn work(&self) -> Work {
        work_in(&self.env.data)
    }

    /// The other machine's work, as this one's copy holds it.
    fn work_of(&self, other: &Machine) -> Work {
        work_in(&self.copy_of(other))
    }

    fn copy_of(&self, other: &Machine) -> PathBuf {
        copies::copy_dir(&self.env.data, &other.uid)
    }
}

/// Every row a machine's work is made of, by its workspace, or `machine`
/// for what belongs to none, and its table.
type Work = BTreeMap<(String, String), Vec<String>>;

/// The work in the database in `dir`: what its full copies carry, with each
/// row named by its place in its table, since two databases number the same
/// rows differently, and without when each arrived.
fn work_in(dir: &Path) -> Work {
    let store = orcnotes_core::Store::open(dir).unwrap();
    let conn = store.connection();
    let own: Vec<(i64, String)> = conn
        .prepare("SELECT id, gid FROM workspaces ORDER BY gid")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let mut work = Work::new();
    for (id, gid) in own {
        let tables = snapshot::take(conn, id).unwrap().tables;
        add_tables(conn, &gid, &tables, &mut work);
    }
    let share = snapshot::take_machine(conn).unwrap().tables;
    add_tables(conn, "machine", &share, &mut work);
    work
}

fn add_tables(
    conn: &rusqlite::Connection,
    of: &str,
    tables: &[orcnotes_core::sync::operation::SnapshotTable],
    work: &mut Work,
) {
    let places: BTreeMap<&str, BTreeMap<i64, usize>> = tables
        .iter()
        .filter_map(|table| {
            let id = table.columns.iter().position(|column| column == "id")?;
            let ids = table.rows.iter().enumerate();
            let ids = ids.map(|(place, row)| (row[id].as_i64().unwrap(), place));
            Some((table.table.as_str(), ids.collect()))
        })
        .collect();
    for table in tables {
        let mut names: BTreeMap<String, String> = conn
            .prepare("SELECT \"from\", \"table\" FROM pragma_foreign_key_list(?1)")
            .unwrap()
            .query_map([&table.table], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        names.insert("id".to_owned(), table.table.clone());
        let rows = table.rows.iter().map(|row| {
            let columns = table.columns.iter().zip(row);
            columns
                .filter(|(column, _)| !column.ends_with("applied_at"))
                // A machine share brings no operation of its rows, which
                // only sharing a workspace between machines reads.
                .filter(|(column, _)| {
                    of != "machine" || !["op", "written_on"].contains(&column.as_str())
                })
                .map(|(column, value)| {
                    let place = names
                        .get(column)
                        .and_then(|target| places.get(target.as_str()))
                        .zip(value.as_i64())
                        .and_then(|(places, id)| places.get(&id));
                    match place {
                        Some(place) => format!("{column}=#{place}"),
                        None => format!("{column}={value}"),
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        });
        work.insert((of.to_owned(), table.table.clone()), rows.collect());
    }
}

/// `held` is the work `written` is, showing the first rows that differ when
/// it isn't.
fn assert_same(held: &Work, written: &Work) {
    let places: Vec<_> = held.keys().collect();
    assert_eq!(places, written.keys().collect::<Vec<_>>());
    for (table, rows) in written {
        let differs = rows
            .iter()
            .map(Some)
            .chain(std::iter::repeat(None))
            .zip(held[table].iter().map(Some).chain(std::iter::repeat(None)))
            .take(rows.len().max(held[table].len()))
            .find(|(written, held)| written != held);
        assert_eq!(differs, None, "{table:?}: (written, held)");
    }
}
