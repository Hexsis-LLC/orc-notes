//! Deadlines across machines (wake-triggers-deadlines FR-032, AC-011;
//! ADR 0029), through the in-process sync service: the mac, whose workspace
//! `repo` is, with the session s1 and its entry e1; and the box, which holds
//! the workspace in its read-only copy of the mac. Every deadline change and
//! deadline-warning change replays to the same state in the copy.

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

/// A deadline far enough ahead that no test reaches it.
const DEADLINE: &str = "2099-06-01T09:00:00.000Z";
/// A deadline after [`DEADLINE`].
const LATER: &str = "2099-07-01T09:00:00.000Z";

fn connect(env: &Env, service: &SyncService, name: &str) {
    let (_, token) = service.add_machine(name);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
}

/// The two machines.
struct Machines {
    _service: SyncService,
    mac: Env,
    bx: Env,
}

impl Machines {
    /// The mac sends what it wrote, and the box receives it.
    fn sync(&self) {
        self.mac.ok(&["sync", "now"]);
        self.bx.ok(&["sync", "now"]);
    }

    /// The data of a read on the mac, and of the same one from the box's
    /// copy of it.
    fn read(&self, args: &[&str]) -> [Value; 2] {
        let copy = [&["--machine", "mac", "--workspace", "repo"], args].concat();
        [json(&self.mac, args), json(&self.bx, &copy)]
    }

    /// The deadline of `entry` on the mac and in the box's copy.
    fn deadlines(&self, entry: &str) -> [Value; 2] {
        self.read(&["entry", "show", entry])
            .map(|read| read["entry"]["deadline_at"].clone())
    }

    /// Runs a write in the mac's session, requiring success.
    fn write(&self, args: &[&str]) -> Value {
        let written = self.mac.write(args);
        assert_eq!(written["ok"], true, "{args:?} gave {written}");
        written
    }
}

/// The mac, with the workspace `repo`, its session s1 and the entry e1; and
/// the box; both caught up.
fn setup() -> Machines {
    let service = SyncService::start();
    let mac = Env::with_session();
    mac.write(&[
        "entry",
        "add",
        "Ship the parser",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    connect(&mac, &service, "mac");
    let bx = Env::new();
    connect(&bx, &service, "box");
    let machines = Machines {
        _service: service,
        mac,
        bx,
    };
    machines.sync();
    machines
}

/// Runs a command with `--json`, requiring success, and returns its data.
fn json(env: &Env, args: &[&str]) -> Value {
    let read = env.json(args);
    assert_eq!(read["ok"], true, "{args:?} gave {read}");
    read["data"].clone()
}

#[test]
fn given_an_entry_when_its_deadline_is_set_then_the_copy_holds_it_too() {
    let machines = setup();
    machines.write(&["entry", "deadline", "set", "e1", DEADLINE]);
    machines.sync();
    assert_eq!(machines.deadlines("e1"), [DEADLINE, DEADLINE]);
}

mod given_an_entry_with_a_deadline {
    use super::*;

    fn setup_with_deadline() -> Machines {
        let machines = setup();
        machines.write(&["entry", "deadline", "set", "e1", DEADLINE]);
        machines
    }

    mod when_it_moves {
        use super::*;

        fn act() -> Machines {
            let machines = setup_with_deadline();
            machines.write(&[
                "entry",
                "deadline",
                "set",
                "e1",
                LATER,
                "--reason",
                "The launch moved.",
            ]);
            machines.sync();
            machines
        }

        #[test]
        fn then_the_copy_holds_the_moved_deadline_too() {
            assert_eq!(act().deadlines("e1"), [LATER, LATER]);
        }

        #[test]
        fn then_the_copy_keeps_the_moves_reason_too() {
            let reasons = act().read(&["entry", "history", "e1"]).map(|history| {
                history["versions"].as_array().unwrap().last().unwrap()["reason"].clone()
            });
            assert_eq!(reasons, ["The launch moved.", "The launch moved."]);
        }
    }

    #[test]
    fn when_it_is_cleared_then_the_copy_holds_none_either() {
        let machines = setup_with_deadline();
        machines.write(&[
            "entry",
            "deadline",
            "clear",
            "e1",
            "--reason",
            "No date any more.",
        ]);
        machines.sync();
        assert_eq!(machines.deadlines("e1"), [Value::Null, Value::Null]);
    }
}

#[test]
fn given_a_synced_workspace_when_an_entry_is_added_with_a_deadline_then_the_copy_holds_it_too() {
    let machines = setup();
    let added = machines.write(&[
        "entry",
        "add",
        "Test the parser",
        "--workflow",
        "work",
        "--status",
        "todo",
        "--deadline",
        DEADLINE,
    ]);
    machines.sync();
    let id = added["data"]["entry"]["id"].as_str().unwrap();
    assert_eq!(machines.deadlines(id), [DEADLINE, DEADLINE]);
}

#[test]
fn given_a_synced_workspace_when_its_deadline_warning_changes_then_the_copy_holds_it_too() {
    let machines = setup();
    machines.write(&[
        "workspace",
        "set",
        "--deadline-warning",
        "1d",
        "--user-said",
        "Warn me a day before.",
    ]);
    machines.sync();
    let warnings = machines
        .read(&["workspace", "show"])
        .map(|shown| shown["settings"]["deadline_warning_secs"]["value"].clone());
    assert_eq!(warnings, [86_400, 86_400]);
}
