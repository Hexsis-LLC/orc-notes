//! The service's drop, end to end (prune-old-work FR-001 to FR-004, AC-001,
//! AC-003): a machine records a full copy of its work and asks its service
//! to drop what the copy replaces, and every other machine, wherever it had
//! read to, still ends with the same work. Most tests ask at a moment of
//! their own, through `support::full_copy`; the others let the machine run its
//! round.

mod support;

use orcnotes::copies;
use orcnotes_core::sync::full_copy::READERS_SINCE;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use support::linked::{go_offline, go_online, linked};
use support::machines::{Machine, RARELY, assert_same, reports};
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
        // So the mac's own sync runs no round before the ask here.
        reports(&service, "0.9.0");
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

/// A machine with two workspaces asks about one of them and its machine
/// share, so the other's changes still name a global instruction before the
/// share brings it, and the reader finds it elsewhere: it keeps it itself,
/// or its copy of the sender's old identity does.
mod given_an_instruction_the_reader_holds_elsewhere_before_the_senders_share_brings_it {
    use super::*;

    const RULE: &str = "Say what broke.";

    /// The mac, whose session in its second workspace acts under the rule.
    fn mac(service: &SyncService) -> (Machine, PathBuf) {
        let mac = Machine::working(service, "mac");
        let scope = ["--layer", "global", "--cadence", "start"];
        mac.env
            .write(&[&["instructions", "add", RULE][..], &scope].concat());
        let other = second_workspace(&mac.env, &["init"]);
        start_in(&mac.env, &other, "s1");
        mac.sync();
        (mac, other)
    }

    fn replace_only_the_first(mac: &Machine) {
        let mut asked = full_copy::record(&mac.env);
        mac.sync();
        asked["copies"].as_array_mut().unwrap().truncate(1);
        full_copy::ask(&mac.env, &asked);
    }

    /// The reader kept the rule. It was removed as the changes went, its
    /// place among them, so once added again it starts from the beginning.
    fn a_reader_added_again() -> (SyncService, Machine, Machine) {
        let service = SyncService::start();
        let (mac, _) = mac(&service);
        let mut reader = Machine::reading(&service, "reader");
        mac.env.write(&["log", "add", "The last line it read."]);
        mac.sync();
        reader.sync();
        reader.env.ok(&["init"]);
        service.remove(&reader.uid);
        replace_only_the_first(&mac);
        reader.add_again(&service, "reader");
        (service, mac, reader)
    }

    /// The sender was removed and added again, and the reader is new.
    fn a_sender_added_again() -> (SyncService, Machine, Machine) {
        let service = SyncService::start();
        let (mut mac, other) = mac(&service);
        mac.remove_and_add_again(&service, "mac");
        start_in(&mac.env, &other, "s2");
        replace_only_the_first(&mac);
        let reader = Machine::reading(&service, "reader");
        (service, mac, reader)
    }

    fn assert_no_copy_stops((_service, _, reader): (SyncService, Machine, Machine)) {
        let synced = reader.env.json(&["sync", "now"]);
        assert_eq!(synced["data"]["stopped"], json!([]), "{synced}");
    }

    fn assert_it_is_the_senders_own((_service, mac, reader): (SyncService, Machine, Machine)) {
        reader.env.json(&["sync", "now"]);
        let copy = orcnotes_core::Store::open(&reader.copy_of(&mac)).unwrap();
        let owner: Option<String> = copy
            .connection()
            .query_row(
                "SELECT owner_machine FROM instructions WHERE text = ?1",
                [RULE],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(owner, None);
    }

    #[test]
    fn when_the_reader_was_removed_and_added_again_then_no_copy_stops() {
        assert_no_copy_stops(a_reader_added_again());
    }

    #[test]
    fn when_the_reader_was_removed_and_added_again_then_the_instruction_is_the_senders_own() {
        assert_it_is_the_senders_own(a_reader_added_again());
    }

    #[test]
    fn when_the_sender_was_removed_and_added_again_then_no_copy_stops() {
        assert_no_copy_stops(a_sender_added_again());
    }

    #[test]
    fn when_the_sender_was_removed_and_added_again_then_the_instruction_is_the_senders_own() {
        assert_it_is_the_senders_own(a_sender_added_again());
    }
}

/// The mac made a workspace from its first, and one from that, and asks
/// about them all.
#[test]
fn given_workspaces_made_from_another_when_all_their_changes_go_then_a_new_machine_ends_with_the_same_work()
 {
    let service = SyncService::start();
    let mac = Machine::working(&service, "mac");
    let made = second_workspace(&mac.env, &["init", "--from", "repo"]);
    start_in(&mac.env, &made, "s1");
    let again = mac.env.root.path().join("third");
    std::fs::create_dir_all(again.join(".git")).unwrap();
    in_folder(&mac.env, &again, &["init", "--from", "second"]);
    mac.replace_its_changes();

    let new = Machine::reading(&service, "new");
    new.sync();

    assert_same(&new.work_of(&mac), &mac.work());
}

/// An entry's next step and a checkpoint keep how far the log was, which may
/// be a line of another workspace, and that one's copy may come first.
#[test]
fn given_work_that_followed_another_workspaces_log_line_when_that_ones_copy_comes_then_no_copy_stops()
 {
    let service = SyncService::start();
    let mac = Machine::working(&service, "mac");
    let second = second_workspace(&mac.env, &["init"]);
    start_in(&mac.env, &second, "s1");
    mac.sync();
    let reader = Machine::reading(&service, "box");
    // So `repo`'s lines come back under other row numbers.
    let acting = ["--session", "s1"];
    let first = ["log", "add", "A line of `second`.", "--no-promise"];
    in_folder(&mac.env, &second, &[&acting[..], &first].concat());
    let settle = ["checkpoint", "settle", "c1.1", "--outcome", "none"];
    in_folder(&mac.env, &second, &[&acting[..], &settle].concat());
    mac.env.write(&["log", "add", "A line of `repo`."]);
    let place = ["--workflow", "work", "--status", "todo"];
    let add = ["--session", "s1", "entry", "add", "Follow it"];
    let next = ["--next-step", "Read it.", "--next-by", "agent"];
    in_folder(&mac.env, &second, &[&add[..], &place, &next].concat());
    mac.sync();
    reader.sync();
    // Its round copies only `repo`.
    mac.have_a_round_due(&service);
    reports(&service, READERS_SINCE);
    mac.sync();

    let synced = reader.env.json(&["sync", "now"]);

    assert_eq!(synced["data"]["stopped"], json!([]));
}

/// Settling friction adds a global instruction under its workspace's label.
#[test]
fn given_a_settlement_that_added_a_global_instruction_when_it_goes_then_a_new_machine_ends_with_the_same_work()
 {
    let service = SyncService::start();
    let mac = Machine::working(&service, "mac");
    settle_with_a_global_instruction(&mac.env, "shell:quote");
    mac.sync();
    mac.replace_its_changes();

    let new = Machine::reading(&service, "new");
    new.sync();

    assert_same(&new.work_of(&mac), &mac.work());
}

/// A session's global change names no workspace, so a workspace's copy
/// doesn't replace it, but it can raise or carry out an instruction of the
/// session's workspace, whose making the copy does replace.
mod given_a_global_change_made_under_an_instruction_of_the_workspace {
    use super::*;

    /// A reader that had read up to the session, the instruction and what
    /// `change` does after it, then a full copy and a drop without the
    /// machine share.
    fn act(change: impl Fn(&Env, &str)) -> (Machine, Machine, Value) {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        let reader = Machine::reading(&service, "box");
        mac.sync();
        reader.sync();
        let scope = ["--layer", "workspace", "--cadence", "every:1"];
        let add = ["instructions", "add", "Say what changed."];
        let added = mac.env.write(&[&add[..], &scope].concat());
        change(
            &mac.env,
            added["data"]["instruction"]["id"].as_str().unwrap(),
        );
        let mut asked = full_copy::record(&mac.env);
        mac.sync();
        asked.as_object_mut().unwrap().remove("machine");
        assert!(full_copy::ask(&mac.env, &asked) > 0);
        let synced = reader.env.json(&["sync", "now"]);
        (mac, reader, synced["data"]["stopped"].clone())
    }

    const GLOBAL: [&str; 4] = ["--layer", "global", "--cadence", "every:900"];

    fn raise_it(env: &Env, _: &str) {
        env.write(&[&["instructions", "add", "Quote it."][..], &GLOBAL].concat());
    }

    fn carry_it_out(env: &Env, id: &str) {
        env.write(&["log", "add", "Raises it."]);
        let add = ["instructions", "add", "Quote it.", "--for", id];
        env.write(&[&add[..], &GLOBAL].concat());
    }

    #[test]
    fn when_the_change_raised_it_then_no_copy_stops() {
        let (_mac, _reader, stopped) = act(raise_it);
        assert_eq!(stopped, json!([]));
    }

    #[test]
    fn when_the_change_raised_it_then_the_reader_ends_with_the_same_work() {
        let (mac, reader, _) = act(raise_it);
        assert_same(&reader.work_of(&mac), &mac.work());
    }

    #[test]
    fn when_the_change_carried_it_out_then_no_copy_stops() {
        let (_mac, _reader, stopped) = act(carry_it_out);
        assert_eq!(stopped, json!([]));
    }

    #[test]
    fn when_the_change_carried_it_out_then_the_reader_ends_with_the_same_work() {
        let (mac, reader, _) = act(carry_it_out);
        assert_same(&reader.work_of(&mac), &mac.work());
    }
}

/// Made-up orders of everything three machines do around drops: the mac and
/// the pc work and drop, the box only reads, and each may be offline, have
/// stopped anywhere, or be removed and added again. The mac's and the pc's
/// first workspaces are one project, and each has a second of its own.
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

    /// The machines' own rounds, some of them killed, in place of copies the
    /// test records and asks about.
    #[test]
    fn when_the_machines_run_their_own_rounds_then_each_ends_with_the_others_work_order_1() {
        run_with_rounds(1);
    }

    #[test]
    fn when_the_machines_run_their_own_rounds_then_each_ends_with_the_others_work_order_2() {
        run_with_rounds(2);
    }

    fn run(seed: u64) {
        run_fleet(Fleet::new(seed), seed, STEPS);
    }

    /// Fewer steps, since each round has 2,000 changes.
    fn run_with_rounds(seed: u64) {
        let mut fleet = Fleet::new(seed);
        fleet.own_rounds = true;
        // Whatever each reports.
        fleet.service.execute(&format!(
            "CREATE TRIGGER newer AFTER UPDATE OF version ON machines
             BEGIN UPDATE machines SET version = '{READERS_SINCE}' WHERE id = NEW.id; END;
             UPDATE machines SET version = '{READERS_SINCE}';"
        ));
        run_fleet(fleet, seed, STEPS / 2);
    }

    fn run_fleet(mut fleet: Fleet, seed: u64, steps: usize) {
        for _ in 0..steps {
            fleet.step();
        }
        for writer in 0..WRITERS {
            fleet.start_under_instructions(writer);
        }
        println!("seed {seed}: {}", fleet.did.join(", "));
        for _ in 0..2 {
            for machine in &fleet.machines {
                go_online(&machine.env);
                machine.sync();
            }
        }
        let new = Machine::reading(&fleet.service, "new");
        new.sync();
        fleet.machines.push(new);
        fleet.read.push(Vec::new());
        for (reader, read) in fleet.machines.iter().zip(&fleet.read) {
            for writer in &fleet.machines[..WRITERS] {
                if reader.uid != writer.uid {
                    assert_same(&reader.work_of(writer), &writer.work());
                    assert_same_holds(&fleet.service, reader, read, writer);
                }
            }
        }
    }

    /// The machines that write come first.
    const WRITERS: usize = 2;
    const NAMES: [&str; 3] = ["mac", "pc", "box"];
    /// The friction kind each writer sets a policy for.
    const KINDS: [&str; WRITERS] = ["slow-command", "error"];
    const SAID: [&str; 2] = ["--user-said", "Do."];
    const WHY: [&str; 2] = ["--reason", "It has to be."];

    /// The entries each writer starts with, besides `e1`.
    const ENTRIES: [&str; 5] = ["Move it", "Drop it", "Merge it", "Part it", "Adopt it"];

    struct Fleet {
        service: SyncService,
        machines: Vec<Machine>,
        made: [Made; WRITERS],
        /// Where each machine had read to after each step, since it was last
        /// added.
        read: Vec<Vec<Read>>,
        random: u64,
        did: Vec<String>,
        /// Whether each drop comes of a machine's own round of full copies.
        own_rounds: bool,
    }

    /// How far a machine had read, and each instruction its copies held then,
    /// by the machine the copy is of and the instruction's global ID.
    struct Read {
        cursor: i64,
        held: BTreeSet<(String, String)>,
    }

    /// What a writer did that its next steps go by.
    #[derive(Default)]
    struct Made {
        /// Its [`ENTRIES`], by ID.
        entries: [String; 5],
        /// The last copy it recorded, asked about or not.
        asked: Option<Value>,
        /// Whether a session of each workspace changed something global
        /// since the last copy recorded, and before it but after the last
        /// one an ask named.
        global: [bool; 2],
        global_replaced: [bool; 2],
        /// How many friction policies it set.
        policies: usize,
        /// The standing instructions it added, one global and one of the
        /// workspace's own at a time.
        instructions: Vec<String>,
        /// The sessions it left with every start instruction pending.
        waiting: Vec<String>,
        /// Whether the entry it moves is under way, and the one it deletes
        /// is deleted.
        doing: bool,
        deleted: bool,
    }

    impl Fleet {
        fn new(seed: u64) -> Fleet {
            let service = SyncService::start();
            let mac = Machine::working(&service, NAMES[0]);
            let pc = Machine::working(&service, NAMES[1]);
            for machine in [&mac, &pc] {
                let second = second_workspace(&machine.env, &["init", "--from", "repo"]);
                start_in(&machine.env, &second, "s1");
                let acting = ["--session", "s1"];
                in_folder(&machine.env, &second, &[&acting[..], &RARELY].concat());
                let settle = ["checkpoint", "settle", "c1.1", "--outcome", "none"];
                in_folder(&machine.env, &second, &[&acting[..], &settle].concat());
                settle_with_an_instruction(&machine.env);
                machine.sync();
            }
            let made = [&mac, &pc].map(|machine| Made {
                entries: ENTRIES.map(|title| add_entry(&machine.env, title)),
                global: [true; 2],
                ..Default::default()
            });
            for ((machine, name), made) in [&mac, &pc].into_iter().zip(NAMES).zip(&made) {
                let drop = ["entry", "status", &made.entries[1], "dropped"];
                machine.env.write(&[&drop[..], &WHY].concat());
                let add = ["instructions", "add", "Say where.", "--cadence", "start"];
                for layer in [
                    ["machine", "--machine", name],
                    ["harness", "--harness", "codex"],
                ] {
                    machine
                        .env
                        .write(&[&add[..], &["--layer"], &layer].concat());
                }
                machine.sync();
            }
            linked(&pc.env);
            let [.., merged, parted, adopted] = made[0]
                .entries
                .each_ref()
                .map(|id| format!("orcnotes://mac@repo/entry/{id}"));
            for macs in [&merged, &parted] {
                let merge = ["entry", "merge", macs, "--into", "e1"];
                pc.env.ok(&[&merge[..], &WHY].concat());
            }
            pc.env
                .ok(&[&["entry", "unmerge", &parted][..], &WHY].concat());
            pc.env
                .write(&[&["entry", "adopt", &adopted][..], &WHY].concat());
            let reader = Machine::reading(&service, NAMES[2]);
            Fleet {
                service,
                machines: vec![mac, pc, reader],
                made,
                read: NAMES.iter().map(|_| Vec::new()).collect(),
                random: seed,
                did: Vec::new(),
                own_rounds: false,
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
            let action = self.pick(22);
            let any = self.pick(NAMES.len());
            let writer = self.pick(WRITERS);
            let what = match action {
                0..=8 => format!("{}, {}", self.write(writer), self.write(writer)),
                9 | 10 => {
                    go_online(&self.machines[any].env);
                    self.machines[any].sync();
                    format!("{} syncs", NAMES[any])
                }
                11 | 12 => {
                    go_offline(&self.machines[any].env);
                    format!("{} goes offline", NAMES[any])
                }
                13..=20 if self.own_rounds => self.round(writer),
                13 => {
                    self.record(writer);
                    format!("{} records a copy", NAMES[writer])
                }
                14 | 15 => self.ask(writer),
                16 | 17 => self.ask_while_another_syncs(writer),
                18 => self.ask_wrongly(writer),
                19 | 20 => self.instruct_and_ask(writer),
                _ => {
                    self.machines[any].remove_and_add_again(&self.service, NAMES[any]);
                    self.read[any].clear();
                    if any < WRITERS {
                        self.made[any].asked = None;
                    }
                    format!("{} is removed and added again", NAMES[any])
                }
            };
            self.did.push(what);
            for (machine, read) in self.machines.iter().zip(&mut self.read) {
                read.push(read_by(machine));
            }
        }

        fn write(&mut self, writer: usize) -> String {
            let change = self.pick(15);
            self.change(writer, change)
        }

        /// Adds instructions of both layers, each made under the last, and
        /// asks for the workspaces alone, so the making of a workspace's own
        /// goes and a global one's stays.
        fn instruct_and_ask(&mut self, writer: usize) -> String {
            for _ in 0..3 {
                self.change(writer, 4);
            }
            self.record(writer);
            let asking = self.asking(writer, 2);
            let answer = asking.send(&self.machines[writer].env);
            format!("{} adds instructions, asks and {answer}", NAMES[writer])
        }

        fn change(&mut self, writer: usize, change: usize) -> String {
            let env = &self.machines[writer].env;
            let made = &mut self.made[writer];
            // One step may add several instructions, each its own text.
            let text = format!("Change {}-{}.", self.random, made.instructions.len());
            made.global[0] |= matches!(change, 3..=6);
            made.global[1] |= change == 9;
            if change != 4 {
                env.ack_pending("s1");
            }
            if matches!(change, 5 | 6) {
                // One that's pending can't be changed.
                for session in made.waiting.drain(..) {
                    env.ack_pending(&session);
                }
            }
            match change {
                0 => {
                    env.write(&["log", "add", &text, "--entry", "e1"]);
                }
                1 => {
                    add_entry(env, &text);
                }
                2 => {
                    env.write(&["fog", "add", &text]);
                }
                3 => {
                    // A new mode each time, as the one it has is no change.
                    made.policies += 1;
                    let mode = ["fix", "surface", "instruct"][made.policies % 3];
                    let policy = ["friction", "policy", "set", KINDS[writer], mode];
                    env.write(&[&policy[..], &["--scope", "global"], &SAID].concat());
                }
                4 => {
                    let (layer, cadence) = [("global", "start"), ("workspace", "every:1")]
                        [made.instructions.len() % 2];
                    let how = ["--layer", layer, "--cadence", cadence];
                    // It carries out what is pending, a workspace's own too.
                    let pending = pending_in(env, "s1");
                    let carried = pending.iter().flat_map(|id| ["--for", id.as_str()]);
                    let add = ["instructions", "add", &text].into_iter().chain(how);
                    let added = env.write(&add.chain(carried).collect::<Vec<_>>());
                    let id = added["data"]["instruction"]["id"].as_str().unwrap();
                    made.instructions.push(id.to_owned());
                }
                5 => {
                    if let Some(id) = made.instructions.last() {
                        env.write(&["instructions", "edit", id, "--text", &text]);
                    }
                }
                6 => {
                    if let Some(id) = made.instructions.pop() {
                        env.write(&[&["instructions", "remove", &id][..], &WHY].concat());
                    }
                }
                7 => {
                    made.doing = !made.doing;
                    let to = if made.doing { "doing" } else { "waiting" };
                    env.write(&["entry", "status", &made.entries[0], to]);
                }
                8 => {
                    let act = if made.deleted { "restore" } else { "delete" };
                    made.deleted = !made.deleted;
                    env.write(&[&["entry", act, &made.entries[1]][..], &WHY].concat());
                }
                9 => {
                    let folder = env.root.path().join("second");
                    ack_in(env, &folder, "s1");
                    let global = ["--layer", "global", "--cadence", "every:900"];
                    let add = ["--session", "s1", "instructions", "add", &text];
                    in_folder(env, &folder, &[&add[..], &global].concat());
                    let log = ["--session", "s1", "log", "add", &text];
                    in_folder(env, &folder, &log);
                }
                10 => settle_again(env, &format!("shell:{}", self.random)),
                14 => self.start_under_instructions(writer),
                _ => work_in_a_session_of_its_own(env, &format!("n{}", self.random), change),
            }
            format!("{} makes change {change}", NAMES[writer])
        }

        /// Starts a session and leaves what it starts under pending.
        fn start_under_instructions(&mut self, writer: usize) {
            let waiting = &mut self.made[writer].waiting;
            let name = format!("w{}-{}", self.random, waiting.len());
            let start = ["session", "start", &name, "--harness", "codex"];
            self.machines[writer].env.ok(&start);
            waiting.push(name);
        }

        /// The writer's own round, with every other machine on a release that
        /// reads its copies: let finish, as another syncs, or killed, to go
        /// on with its next sync.
        fn round(&mut self, writer: usize) -> String {
            let how = self.pick(6);
            let machine = &self.machines[writer];
            go_online(&machine.env);
            // The change that is made again and again.
            machine.env.ack_pending("s1");
            machine.env.write(&["log", "add", "Before a round."]);
            machine.sync();
            machine.a_day_later();
            machine.have_a_round_due(&self.service);
            let points = ["round:recorded", "round:sent", "round:dropped"];
            if let Some(point) = points.get(how) {
                machine.end_at(point);
                return format!("{}'s round ends at {point}", NAMES[writer]);
            }
            let other = &self.machines[(writer + 1) % NAMES.len()];
            let synced = std::thread::scope(|threads| {
                if how == 3 {
                    go_online(&other.env);
                    threads.spawn(|| other.sync());
                }
                machine.sync()
            });
            let dropped = &synced["data"]["dropped"];
            assert!(
                dropped.as_i64() >= Some(2_000),
                "{synced} after {:?}",
                self.did
            );
            format!("{}'s round has {dropped} dropped", NAMES[writer])
        }

        fn record(&mut self, writer: usize) {
            let made = &mut self.made[writer];
            made.asked = Some(full_copy::record(&self.machines[writer].env));
            for (replaced, global) in made.global_replaced.iter_mut().zip(&mut made.global) {
                *replaced |= std::mem::take(global);
            }
        }

        /// What to ask for the writer's last copy, sent; it records one when
        /// it has none.
        fn sent_copy(&mut self, writer: usize) -> Value {
            if self.made[writer].asked.is_none() {
                self.record(writer);
            }
            go_online(&self.machines[writer].env);
            self.machines[writer].sync();
            self.made[writer].asked.clone().unwrap()
        }

        /// [`Fleet::sent_copy`], without one of the workspaces for 0 and 1,
        /// and without the machine share for 2. An ask that names the share
        /// names every workspace whose sessions changed something global, as
        /// ADR 0017 asks: the change may have raised what a later one there
        /// carries out.
        fn asking(&mut self, writer: usize, left_out: usize) -> Asking {
            let mut asked = self.sent_copy(writer);
            let replaced = &mut self.made[writer].global_replaced;
            let changed_global = left_out < 2 && replaced[left_out];
            match left_out {
                0 | 1 => {
                    asked["copies"].as_array_mut().unwrap().remove(left_out);
                }
                2 => {
                    asked.as_object_mut().unwrap().remove("machine");
                }
                _ => {}
            }
            if changed_global {
                asked.as_object_mut().unwrap().remove("machine");
            } else if left_out != 2 {
                *replaced = [false; 2];
            }
            Asking {
                asked,
                whole: left_out > 2,
            }
        }

        fn ask(&mut self, writer: usize) -> String {
            let left_out = self.pick(5);
            let asking = self.asking(writer, left_out);
            let answer = asking.send(&self.machines[writer].env);
            format!("{} asks and {answer}", NAMES[writer])
        }

        fn ask_while_another_syncs(&mut self, writer: usize) -> String {
            let left_out = self.pick(5);
            let asking = self.asking(writer, left_out);
            let other = &self.machines[(writer + 1) % NAMES.len()];
            go_online(&other.env);
            let answer = std::thread::scope(|threads| {
                threads.spawn(|| other.sync());
                asking.send(&self.machines[writer].env)
            });
            format!("{} asks as another syncs and {answer}", NAMES[writer])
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

    struct Asking {
        asked: Value,
        whole: bool,
    }

    impl Asking {
        /// What came of the ask: only one that leaves something out may be
        /// refused, for what it leaves out.
        fn send(&self, env: &Env) -> String {
            if self.whole {
                return format!("{} go", full_copy::ask(env, &self.asked));
            }
            let answer = full_copy::try_ask(env, &self.asked);
            match answer["error"]["code"].as_str() {
                Some(code @ ("REPLACED_NEEDS_SHARE" | "REPLACED_NEEDS_COPY")) => code.to_owned(),
                Some(_) => panic!("{answer}"),
                None => format!("{} go, in part", answer["dropped"]),
            }
        }
    }

    fn add_entry(env: &Env, title: &str) -> String {
        let place = ["--workflow", "work", "--status", "todo"];
        let added = env.write(&[&["entry", "add", title][..], &place].concat());
        added["data"]["entry"]["id"].as_str().unwrap().to_owned()
    }

    /// Starts the session `name`, under every start instruction there is,
    /// and works in it: for 11 it's closed, for 12 its first write carries
    /// its instructions out, and otherwise it answers a context check and
    /// records a retro.
    fn work_in_a_session_of_its_own(env: &Env, name: &str, change: usize) {
        let acting = |args: &[&str]| {
            env.ok(&[&["--session", name][..], args].concat());
            // Each write raises an `every:1` instruction.
            env.ack_pending(name);
        };
        env.ok(&["session", "start", name, "--harness", "codex"]);
        let ids = pending_in(env, name);
        if change == 12 {
            let mut log = vec!["log", "add", "Under them.", "--no-promise"];
            for id in &ids {
                log.extend(["--for", id]);
            }
            return acting(&log);
        }
        env.ack_pending(name);
        acting(&["checkpoint", "run"]);
        acting(&["checkpoint", "settle", "c1.1", "--outcome", "none"]);
        if change == 11 {
            // The first close is refused over the close instructions.
            env.run(&["session", "close", name]);
            env.ack_pending(name);
            env.ok(&["session", "close", name]);
            return;
        }
        acting(&["session", "check", "--missing", &ids.join(",")]);
        // A full copy leaves out its links to a global one and a machine's.
        let mut retro = vec!["retro", "record", "--summary", "It held."];
        for id in &ids {
            retro.extend(["--instruction", id]);
        }
        acting(&retro);
    }

    /// The instructions pending in the session `name`, by ID.
    fn pending_in(env: &Env, name: &str) -> Vec<String> {
        let pending = env.json(&["--session", name, "instructions", "pending"]);
        let pending = pending["data"]["pending_instructions"].as_array().unwrap();
        let ids = pending.iter().map(|it| it["id"].as_str().unwrap());
        ids.map(str::to_owned).collect()
    }

    fn read_by(machine: &Machine) -> Read {
        let mut held = BTreeSet::new();
        let copies = std::fs::read_dir(machine.env.data.join("sync/machines"));
        for copy in copies.into_iter().flatten() {
            let copy = copy.unwrap();
            let of = copy.file_name().into_string().unwrap();
            if copy.path().join("orcnotes.db").exists() {
                let gids = texts_in(&copy.path(), "SELECT gid FROM instructions");
                held.extend(gids.into_iter().map(|gid| (of.clone(), gid)));
            }
        }
        let cursor = "SELECT value FROM sync_state WHERE key = 'cursor'";
        let cursor = texts_in(&machine.env.data, cursor);
        Read {
            cursor: cursor.first().map_or(0, |cursor| cursor.parse().unwrap()),
            held,
        }
    }

    /// Checks that `reader`'s copy of `writer` holds every instruction that
    /// an operation after its workspace's last full copy raised, as the
    /// writer does: still pending, or acknowledged; and that nothing else is
    /// pending there. A full copy leaves out the earlier ones of a global
    /// instruction, and one of an instruction the reader couldn't hold yet
    /// isn't raised (ADR 0017).
    fn assert_same_holds(service: &SyncService, reader: &Machine, read: &[Read], writer: &Machine) {
        let mut pending: BTreeMap<(String, String), i64> = BTreeMap::new();
        let mut acked = BTreeMap::new();
        let store = orcnotes_core::Store::open(&writer.env.data).unwrap();
        let workspaces: BTreeMap<String, String> = store
            .connection()
            .prepare(
                "SELECT s.gid, w.gid FROM sessions s JOIN workspaces w ON w.id = s.workspace_id",
            )
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let numbered = numbers(service);
        for sent in writer.recorded() {
            let body = &sent["body"];
            if sent["kind"] == "workspace.snapshot" || body["workspace_name"].is_string() {
                let elsewhere = |(session, _): &(String, String)| {
                    Some(workspaces[session].as_str()) != sent["workspace"].as_str()
                };
                pending.retain(|hold, _| elsewhere(hold));
                acked.retain(|hold, _| elsewhere(hold));
                continue;
            }
            let gid = |named: &Value| named["gid"].as_str().unwrap().to_owned();
            let named = |list: &Value| list.as_array().cloned().unwrap_or_default();
            let mut done = named(&body["carry_out"]);
            if sent["kind"] == "instructions.ack" {
                done.extend(named(&body["instructions"]));
            }
            for instruction in &done {
                let hold = (gid(&body["session"]), gid(instruction));
                if let Some(seq) = pending.remove(&hold) {
                    acked.insert(hold, seq);
                }
            }
            // One the service dropped is before a full copy.
            let seq = numbered.get(sent["op"].as_str().unwrap());
            for raised in named(&body["effects"]["pending"]) {
                let hold = (gid(&raised["session"]), gid(&raised["instruction"]));
                pending.insert(hold, seq.copied().unwrap_or(0));
            }
        }
        let could_hold = |gid: &str, seq: i64| {
            let own = "SELECT gid FROM instructions WHERE owner_machine IS NULL";
            let own = |machine: &Machine| {
                let own = texts_in(&machine.env.data, own);
                own.iter().any(|own| own == gid)
            };
            let had_read = read.iter().rfind(|read| read.cursor < seq);
            own(writer)
                || own(reader)
                || makes_instruction(service, gid)
                || had_read.is_some_and(|read| {
                    let mut held = read.held.iter().filter(|(_, held)| held == gid);
                    held.any(|(of, _)| copies::copy_dir(&reader.env.data, of).exists())
                })
        };
        let dir = reader.copy_of(writer);
        let (held, written) = (acks_in(&dir), acks_in(&writer.env.data));
        for (hold, seq) in &acked {
            if could_hold(&hold.1, *seq) {
                let found = held.get(hold).and_then(|acks| acks.last());
                assert_eq!(found, written[hold].last(), "{hold:?} in {}", dir.display());
            }
        }
        let (held, written) = (pending_rows(&dir), pending_rows(&writer.env.data));
        for (hold, seq) in &pending {
            // Removing its instruction clears one too.
            if written.contains_key(hold) && could_hold(&hold.1, *seq) {
                let at = dir.display();
                assert_eq!(held.get(hold), written.get(hold), "{hold:?} in {at}");
            }
        }
        // A machine clears the holds of a removed machine's instructions
        // itself, and records nothing.
        let cleared = "SELECT gid FROM instructions WHERE owner_machine IS NOT NULL
            AND EXISTS (SELECT 1 FROM sync_state WHERE key LIKE 'unlisted_owner:%')";
        let cleared = texts_in(&writer.env.data, cleared);
        for hold in held.keys().filter(|hold| !cleared.contains(&hold.1)) {
            assert!(written.contains_key(hold), "only a copy holds {hold:?}");
        }
    }

    /// The number the service gave each operation it holds, by its ID.
    fn numbers(service: &SyncService) -> BTreeMap<String, i64> {
        rusqlite::Connection::open(service.database())
            .unwrap()
            .prepare("SELECT op, seq FROM operations")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// The instructions pending in the database in `dir`, by the global IDs
    /// of their session and their instruction.
    fn pending_rows(dir: &Path) -> BTreeMap<(String, String), String> {
        let store = orcnotes_core::Store::open(dir).unwrap();
        store
            .connection()
            .prepare(
                "SELECT s.gid, i.gid, json_array(p.moment, p.write_count, p.due_at)
                   FROM pending_instructions p
                   JOIN sessions s ON s.id = p.session_id
                   JOIN instructions i ON i.id = p.instruction_id",
            )
            .unwrap()
            .query_map([], |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// The first column of what `sql` finds in the database in `dir`.
    fn texts_in(dir: &Path, sql: &str) -> Vec<String> {
        let store = orcnotes_core::Store::open(dir).unwrap();
        let mut found = store.connection().prepare(sql).unwrap();
        let rows = found.query_map([], |row| row.get(0)).unwrap();
        rows.collect::<rusqlite::Result<_>>().unwrap()
    }

    /// Whether the service still has the operation that made the instruction
    /// with global ID `gid`.
    fn makes_instruction(service: &SyncService, gid: &str) -> bool {
        rusqlite::Connection::open(service.database())
            .unwrap()
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM operations
                                 WHERE kind IN ('instructions.add', 'friction.settle')
                                   AND instr(envelope, ?1) > 0)",
                [gid],
                |row| row.get(0),
            )
            .unwrap()
    }

    /// The acknowledgements in the database in `dir`, by the global IDs of
    /// their session and their instruction.
    fn acks_in(dir: &Path) -> BTreeMap<(String, String), Vec<String>> {
        let store = orcnotes_core::Store::open(dir).unwrap();
        let mut acks: BTreeMap<_, Vec<String>> = BTreeMap::new();
        let mut rows = store
            .connection()
            .prepare(
                "SELECT s.gid, i.gid, json_array(a.moment, a.due_at, a.acked_at, a.note,
                                                 a.write_count)
                   FROM instruction_acks a
                   JOIN sessions s ON s.id = a.session_id
                   JOIN instructions i ON i.id = a.instruction_id
                  ORDER BY a.id",
            )
            .unwrap();
        let rows = rows.query_map([], |row| {
            Ok(((row.get(0)?, row.get(1)?), row.get::<_, String>(2)?))
        });
        for row in rows.unwrap() {
            let (hold, ack) = row.unwrap();
            acks.entry(hold).or_default().push(ack);
        }
        acks
    }
}

/// Makes a second workspace, `second`, with `init`, and gives its folder.
fn second_workspace(env: &Env, init: &[&str]) -> PathBuf {
    let folder = env.root.path().join("second");
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    in_folder(env, &folder, init);
    folder
}

/// Runs the CLI in `folder`, which succeeds.
fn in_folder(env: &Env, folder: &Path, args: &[&str]) {
    let run = env.run_with(folder, args, &[]);
    assert_eq!(run.code, 0, "{args:?}: {}{}", run.stdout, run.stderr);
}

/// Starts the session `name` in the workspace of `folder`, and acknowledges
/// what it's under.
fn start_in(env: &Env, folder: &Path, name: &str) {
    in_folder(
        env,
        folder,
        &["session", "start", name, "--harness", "codex"],
    );
    ack_in(env, folder, name);
}

/// Acknowledges what is pending in the session `name` of `folder`.
fn ack_in(env: &Env, folder: &Path, name: &str) {
    let pending = ["--json", "--session", name, "instructions", "pending"];
    let listed = env.run_with(folder, &pending, &[]).json();
    for pending in listed["data"]["pending_instructions"].as_array().unwrap() {
        let id = pending["id"].as_str().unwrap();
        in_folder(env, folder, &["--session", name, "instructions", "ack", id]);
    }
}

/// Records friction under a new `key` and settles it with a global
/// instruction.
fn settle_with_a_global_instruction(env: &Env, key: &str) {
    settle_with_an_instruction(env);
    settle_again(env, key);
}

/// Has the first friction of the kind `shell` settled with an instruction.
fn settle_with_an_instruction(env: &Env) {
    let said = ["--user-said", "Do."];
    env.write(&[&["workspace", "set", "--friction-after", "1"][..], &said].concat());
    let policy = ["friction", "policy", "set", "shell", "instruct"];
    env.write(&[&policy[..], &["--scope", "workspace"], &said].concat());
}

/// The rest of [`settle_with_a_global_instruction`], for each `key`.
fn settle_again(env: &Env, key: &str) {
    env.write(&["friction", "add", "shell", "--key", key]);
    env.ack_pending("s1");
    let settle = ["friction", "settle", key, "--outcome", "instruction"];
    let text = format!("Quote it, as {key} says.");
    let rule = ["--add-instruction", &text, "--layer", "global"];
    env.write(&[&settle[..], &rule, &["--cadence", "every:900"]].concat());
}
