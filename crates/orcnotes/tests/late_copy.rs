//! A machine that connects late replays what the other machines did, from
//! the service's first operation, into its read-only copies (sync-service
//! FR-018): its rows are numbered otherwise than the writers', and it
//! judges nothing again that the writer judged by its own rows (FR-019).

mod support;

use orcnotes::copies;
use orcnotes_core::Store;
use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;
#[cfg(unix)]
use support::terminal::{Stdout, run_at_terminal};

const REASON: &str = "It isn't needed any more.";

/// The writer's deleted workspace held friction the service erased, so the
/// writer numbers its later friction above what a late copy does. Only a
/// person at a terminal deletes a workspace, which these tests play on Unix.
#[cfg(unix)]
mod given_a_writer_that_deleted_a_workspace_with_friction_after_it_connected {
    use super::*;

    fn setup() -> (SyncService, Machine) {
        let service = SyncService::start();
        let mac = Machine::connected(&service, "mac");
        add_friction_then_delete_its_workspace(&mac.env);
        (service, mac)
    }

    mod when_it_settles_friction_as_recorded_and_a_machine_connects_late {
        use super::*;

        fn act() -> (SyncService, Machine, Env, Value) {
            let (service, mac) = setup();
            open_checkpoint(&mac.env);
            settle_as_recorded(&mac.env, "shell:quote");
            mac.env.ok(&["sync", "now"]);
            let late = Machine::connected(&service, "pc").env;
            let synced = late.json(&["sync", "now"]);
            (service, mac, late, synced)
        }

        #[test]
        fn then_no_copy_stops() {
            let (_service, _mac, _late, synced) = act();
            assert_eq!(stops(&synced), Vec::<String>::new());
        }

        #[test]
        fn then_the_copys_item_holds_the_friction_the_writer_settled_it_with() {
            let (_service, mac, late, _) = act();
            assert_eq!(
                recorded_friction(&copy_of(&late, &mac)),
                recorded_friction(&Store::open(&mac.env.data).unwrap())
            );
        }
    }

    /// As a copy an earlier version applied it into keeps it.
    #[test]
    fn when_the_copy_holds_the_writers_own_mark_then_the_settle_still_applies() {
        let (service, mac) = setup();
        open_checkpoint(&mac.env);
        mac.env.ok(&["sync", "now"]);
        let late = Machine::connected(&service, "pc").env;
        late.ok(&["sync", "now"]);
        copy_of(&late, &mac)
            .connection()
            .execute(
                "UPDATE checkpoint_items SET details = '{\"occurrence_mark\":99}'
                  WHERE kind = 'friction' AND outcome IS NULL",
                [],
            )
            .unwrap();
        settle_as_recorded(&mac.env, "shell:quote");
        mac.env.ok(&["sync", "now"]);

        let synced = late.json(&["sync", "now"]);

        assert_eq!(stops(&synced), Vec::<String>::new());
        assert_eq!(recorded_friction(&copy_of(&late, &mac)).len(), 1);
    }
}

/// The share holds the item with the writer's mark, and the copy moves the
/// workspace's rows up past those of the one shared before it.
#[test]
fn given_a_shared_checkpoint_when_its_friction_is_settled_then_the_copy_holds_what_the_writer_did()
{
    let service = SyncService::start();
    let mac = Machine::unconnected(&service, "mac");
    in_second_workspace(&mac.env, &["friction", "add", "shell", "--key", "shell:o"]);
    add_friction(&mac.env, "shell:before");
    open_checkpoint(&mac.env);
    mac.connect(&service);
    settle_as_recorded(&mac.env, "shell:after");
    mac.env.ok(&["sync", "now"]);
    let late = Machine::connected(&service, "pc").env;

    late.ok(&["sync", "now"]);

    assert_eq!(
        recorded_friction(&copy_of(&late, &mac)),
        recorded_friction(&Store::open(&mac.env.data).unwrap())
    );
}

/// Each machine's session acts under the other's global instruction, so
/// each copy needs the other's to go on, whichever is read first.
mod given_two_copies_an_earlier_version_stopped_that_name_each_others_instructions {
    use super::*;

    fn setup() -> (SyncService, [Machine; 2], Env) {
        let service = SyncService::start();
        let both = ["mac", "omarchy"].map(|name| Machine::connected(&service, name));
        for machine in &both {
            machine.env.write(&[
                "instructions",
                "add",
                "Say what you ran.",
                "--layer",
                "global",
                "--cadence",
                "start",
            ]);
            machine.env.ok(&["sync", "now"]);
        }
        for Machine { env, .. } in &both {
            env.ok(&["sync", "now"]);
            env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
            env.ack_pending("s2");
            env.ok(&["--session", "s2", "log", "add", "Under the other's."]);
            env.ok(&["sync", "now"]);
        }
        let late = Machine::connected(&service, "pc").env;
        late.ok(&["sync", "now"]);
        for machine in &both {
            stop_at_the_start(&late, machine);
        }
        (service, both, late)
    }

    #[test]
    fn when_the_machine_syncs_now_then_neither_copy_stays_stopped() {
        let (_service, _both, late) = setup();

        let synced = late.json(&["sync", "now"]);

        assert_eq!(stops(&synced), Vec::<String>::new());
    }

    #[test]
    fn when_the_machine_syncs_now_then_each_copy_holds_its_machines_last_line() {
        let (_service, both, late) = setup();

        late.ok(&["sync", "now"]);

        assert_eq!(
            both.map(|machine| last_line(&copy_of(&late, &machine))),
            ["Under the other's."; 2]
        );
    }

    /// The first can't be written, as on a failing disk: neither rebuilt nor
    /// stopped again.
    #[test]
    fn when_one_cant_be_written_during_a_rebuild_then_the_next_sync_now_rebuilds_both() {
        let (_service, both, late) = setup();
        let blocked = block_the_first_copy(&late, &both);
        let failed = late.run(&["sync", "now"]);
        assert_ne!(failed.code, 0, "{failed:?}");
        std::fs::remove_dir(blocked).unwrap();

        late.ok(&["sync", "now"]);

        assert_eq!(
            both.map(|machine| last_line(&copy_of(&late, &machine))),
            ["Under the other's."; 2]
        );
    }
}

/// The copy keeps the other machine's instruction as it was when a session
/// first acted under it.
mod given_a_global_close_instruction_its_machine_removed_after_anothers_session_closed_under_it {
    use super::*;

    fn setup() -> (SyncService, Machine, Env) {
        let service = SyncService::start();
        let [mac, omarchy] = ["mac", "omarchy"].map(|name| Machine::connected(&service, name));
        let added = omarchy.env.write(&[
            "instructions",
            "add",
            "Tidy up.",
            "--layer",
            "global",
            "--cadence",
            "close",
        ]);
        let id = added["data"]["instruction"]["id"].as_str().unwrap();
        omarchy.env.ok(&["sync", "now"]);
        mac.env.ok(&["sync", "now"]);
        close_new_session(&mac.env, "s2");
        omarchy
            .env
            .write(&["instructions", "remove", id, "--reason", REASON]);
        omarchy.env.ok(&["sync", "now"]);
        mac.env.ok(&["sync", "now"]);
        let late = Machine::connected(&service, "pc").env;
        (service, mac, late)
    }

    #[test]
    fn when_the_session_closed_next_is_replayed_then_it_is_closed_in_the_copy() {
        let (_service, mac, late) = setup();
        close_new_session(&mac.env, "s3");
        mac.env.ok(&["sync", "now"]);

        late.ok(&["sync", "now"]);

        let closed: bool = copy_of(&late, &mac)
            .connection()
            .query_row(
                "SELECT closed_at IS NOT NULL FROM sessions WHERE name = 's3'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(closed);
    }

    #[test]
    fn when_that_sessions_reopening_is_replayed_then_the_copy_doesnt_stop() {
        let (_service, mac, late) = setup();
        close_new_session(&mac.env, "s3");
        mac.env
            .ok(&["session", "reopen", "s3", "--reason", "More came up."]);
        mac.env.ok(&["sync", "now"]);

        let synced = late.json(&["sync", "now"]);

        assert_eq!(stops(&synced), Vec::<String>::new());
    }
}

#[test]
fn given_a_copy_holding_a_checkpoint_its_writer_settled_when_the_next_run_is_replayed_then_it_doesnt_stop()
 {
    let service = SyncService::start();
    let mac = Machine::connected(&service, "mac");
    let late = Machine::connected(&service, "pc").env;
    late.ok(&["sync", "now"]);
    copy_of(&late, &mac)
        .connection()
        .execute_batch(
            "UPDATE checkpoint_items SET outcome = NULL, settled_at = NULL;
             UPDATE checkpoints SET settled_at = NULL;",
        )
        .unwrap();
    open_checkpoint(&mac.env);
    mac.env.ok(&["sync", "now"]);

    let synced = late.json(&["sync", "now"]);

    assert_eq!(stops(&synced), Vec::<String>::new());
}

/// Moving to another service sends each machine's snapshots again, the mac's
/// with a checkpoint open in one, and their links after those.
#[cfg(not(feature = "sharing"))]
mod given_two_linked_machines_that_moved_to_another_service_with_a_checkpoint_open {
    use super::*;
    use support::linked;

    fn setup() -> (SyncService, Machine, Env) {
        let first = SyncService::start();
        let mac = Machine::unconnected(&first, "mac");
        linked::set_origin(&mac.env, linked::ORIGIN);
        in_second_workspace(&mac.env, &["friction", "add", "shell", "--key", "shell:o"]);
        add_friction(&mac.env, "shell:before");
        mac.connect(&first);
        let pc = linked::working(&first, "pc", Some(linked::ORIGIN));
        linked::linked(&pc);
        mac.env.ok(&["sync", "now"]);
        open_checkpoint(&mac.env);
        for env in [&mac.env, &pc] {
            env.ok(&["sync", "disconnect", "--reason", "Another service."]);
        }
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        let mac = Machine { uid, token, ..mac };
        mac.connect(&service);
        linked::connect(&pc, &service, "pc");
        settle_as_recorded(&mac.env, "shell:after");
        mac.env.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    #[test]
    fn when_the_other_syncs_then_no_copy_stops_and_they_stay_linked() {
        let (_service, _mac, pc) = setup();

        let synced = pc.json(&["sync", "now"]);

        assert_eq!(
            (stops(&synced), linked::machines(&pc)),
            (Vec::new(), linked::names(&["pc", "mac"]))
        );
    }

    #[test]
    fn when_the_other_syncs_then_its_copy_holds_the_friction_the_writer_settled_with() {
        let (_service, mac, pc) = setup();

        pc.ok(&["sync", "now"]);

        assert_eq!(
            recorded_friction(&copy_of(&pc, &mac)),
            recorded_friction(&Store::open(&mac.env.data).unwrap())
        );
    }
}

/// A machine with its own workspace and the session s1, and its ID and
/// connect token on the service.
struct Machine {
    env: Env,
    uid: String,
    token: String,
}

impl Machine {
    fn unconnected(service: &SyncService, name: &str) -> Machine {
        let (uid, token) = service.add_machine(name);
        Machine {
            env: Env::with_session(),
            uid,
            token,
        }
    }

    fn connected(service: &SyncService, name: &str) -> Machine {
        let machine = Machine::unconnected(service, name);
        machine.connect(service);
        machine
    }

    fn connect(&self, service: &SyncService) {
        self.env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &self.token,
            "--share-workspaces",
        ]);
        self.env.ok(&["sync", "now"]);
    }
}

/// `late`'s copy of `machine`.
fn copy_of(late: &Env, machine: &Machine) -> Store {
    Store::open(&copies::copy_dir(&late.data, &machine.uid)).unwrap()
}

/// Leaves `late`'s copy of `machine` empty and stopped at the first
/// operation under another version, so a rebuild starts from nothing.
fn stop_at_the_start(late: &Env, machine: &Machine) {
    let dir = copies::copy_dir(&late.data, &machine.uid);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(
            dir.join(format!("{}{suffix}", orcnotes_core::store::DATABASE_FILE)),
        );
    }
    let stopped = serde_json::json!({
        "machine": machine.uid, "seq": 1, "why": "It couldn't.", "version": "0.0.1",
    });
    copy_of(late, machine)
        .connection()
        .execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
            [copies::STOPPED, &stopped.to_string()],
        )
        .unwrap();
}

/// Keeps `late` from writing the copy it rebuilds first, one an interrupted
/// rebuild left with only its marker: a folder stands where SQLite's journal
/// goes. Returns that folder.
fn block_the_first_copy(late: &Env, machines: &[Machine; 2]) -> std::path::PathBuf {
    let dir = copies::copy_dir(&late.data, &machines[0].uid);
    let database = dir.join(orcnotes_core::store::DATABASE_FILE);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", database.display()));
    }
    std::fs::write(dir.join(copies::REBUILDING), "").unwrap();
    let journal = std::path::PathBuf::from(format!("{}-journal", database.display()));
    std::fs::create_dir(&journal).unwrap();
    journal
}

/// Why each stopped copy a `sync now` lists stopped.
fn stops(synced: &Value) -> Vec<String> {
    synced["data"]["stopped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|stop| stop["why"].as_str().unwrap().to_owned())
        .collect()
}

/// Runs `args` in the session o1 of the workspace `other`, made when it
/// isn't there.
fn in_second_workspace(env: &Env, args: &[&str]) {
    let dir = env.root.path().join("other");
    if !dir.exists() {
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        let run = |args: &[&str]| {
            let run = env.run_with(&dir, args, &[]);
            assert_eq!(run.code, 0, "{args:?}: {run:?}");
            run
        };
        run(&["init", "--name", "other"]);
        run(&["session", "start", "o1", "--harness", "claude-code"]);
        let pending = run(&["--json", "--session", "o1", "instructions", "pending"]).json();
        for pending in pending["data"]["pending_instructions"].as_array().unwrap() {
            let id = pending["id"].as_str().unwrap();
            run(&["--session", "o1", "instructions", "ack", id]);
        }
    }
    let all = [&["--session", "o1"], args].concat();
    let run = env.run_with(&dir, &all, &[]);
    assert_eq!(run.code, 0, "{all:?}: {run:?}");
}

/// Records friction in the workspace `other`, sent, then deletes it.
#[cfg(unix)]
fn add_friction_then_delete_its_workspace(env: &Env) {
    for key in ["shell:a", "shell:b", "shell:c"] {
        in_second_workspace(env, &["friction", "add", "shell", "--key", key]);
    }
    env.ok(&["sync", "now"]);
    let run = run_at_terminal(
        env,
        &env.repo,
        &["workspace", "delete", "other"],
        b"other\n",
        Stdout::Terminal,
    );
    assert_eq!(run.code, 0, "{run:?}");
    // The next friction takes the number after the deleted ones.
    add_friction(env, "shell:first");
}

fn add_friction(env: &Env, key: &str) {
    env.write(&["friction", "add", "shell", "--key", key]);
}

fn open_checkpoint(env: &Env) {
    env.write(&["checkpoint", "run"]);
}

/// Records friction with `key`, then settles the open checkpoint's
/// friction item as recorded.
fn settle_as_recorded(env: &Env, key: &str) {
    add_friction(env, key);
    let shown = env.json(&["--session", "s1", "checkpoint", "show"]);
    let items = shown["data"]["checkpoint"]["items"].as_array().unwrap();
    let friction = items.iter().find(|item| item["kind"] == "friction");
    let id = friction.unwrap()["id"].as_str().unwrap();
    env.write(&["checkpoint", "settle", id, "--outcome", "recorded"]);
}

/// The friction each item settled as recorded holds, by the item.
fn recorded_friction(store: &Store) -> Vec<(String, String)> {
    let mut stmt = store
        .connection()
        .prepare("SELECT gid, details FROM checkpoint_items WHERE outcome = 'recorded'")
        .unwrap();
    let items: Vec<(String, String)> = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert!(!items.is_empty());
    items
}

/// Starts the session `name`, writes in it, and closes it, acknowledging
/// what holds the close.
fn close_new_session(env: &Env, name: &str) {
    env.ok(&["session", "start", name, "--harness", "claude-code"]);
    env.ack_pending(name);
    env.ok(&["--session", name, "log", "add", "Worked."]);
    env.ack_close(name);
    env.ok(&["session", "close", name]);
}

fn last_line(store: &Store) -> String {
    store
        .connection()
        .query_row(
            "SELECT text FROM log_lines ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap()
}
