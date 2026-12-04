//! Read-only copies of the other machines (sync-service FR-018): a machine
//! applies every other machine's operations into a copy of that machine, and
//! never into its own database.

mod support;

use orcnotes::copies::{self, Relayed};
use orcnotes_core::sync::operation::Envelope;
use std::path::Path;
use support::Env;
use support::sync_service::SyncService;

/// Machine A: connected, sharing its workspace `repo`, with a log line its
/// session wrote after. Its service, environment, ID, and operations as the
/// service would number them.
fn machine_a() -> (SyncService, Env, String, Vec<Relayed>) {
    let service = SyncService::start();
    let (uid, token) = service.add_machine("mac");
    let env = Env::with_session();
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env.write(&["log", "add", "Shipped the parser."]);
    let ops = relayed(&env, 0);
    (service, env, uid, ops)
}

/// The operations in `env`'s outbox, numbered from `after` + 1 in order.
fn relayed(env: &Env, after: i64) -> Vec<Relayed> {
    let mut store = orcnotes_core::Store::open(&env.data).unwrap();
    let envelopes: Vec<Envelope> = store.read(orcnotes_core::sync::outbox::all).unwrap();
    envelopes
        .into_iter()
        .enumerate()
        .map(|(index, envelope)| Relayed {
            seq: after + index as i64 + 1,
            received_at: "2026-12-03T10:00:00.000Z".to_owned(),
            envelope,
        })
        .collect()
}

/// Machine B: a workspace of its own and nothing of A's.
fn machine_b() -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    env
}

const B: &str = "0193a1b2-0000-7000-8000-00000000000b";

fn names_in(dir: &Path) -> Vec<String> {
    let mut store = orcnotes_core::Store::open(dir).unwrap();
    store
        .read(|tx| {
            let mut stmt = tx.prepare("SELECT name FROM workspaces ORDER BY id")?;
            let names = stmt
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(names)
        })
        .unwrap()
}

fn log_texts_in(dir: &Path) -> Vec<String> {
    let mut store = orcnotes_core::Store::open(dir).unwrap();
    store
        .read(|tx| {
            let mut stmt = tx.prepare("SELECT text FROM log_lines ORDER BY id")?;
            let texts = stmt
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(texts)
        })
        .unwrap()
}

mod given_machine_as_operations_on_machine_b {
    use super::*;

    fn act() -> (Env, String, copies::Applied) {
        let (_service, _a, uid, ops) = machine_a();
        let b = machine_b();
        let applied = copies::apply(&b.data, B, &ops).unwrap();
        (b, uid, applied)
    }

    #[test]
    fn when_b_applies_them_then_its_copy_of_a_holds_as_workspace() {
        let (b, uid, _) = act();
        assert_eq!(names_in(&copies::copy_dir(&b.data, &uid)), ["repo"]);
    }

    #[test]
    fn when_b_applies_them_then_its_copy_of_a_holds_as_log_line() {
        let (b, uid, _) = act();
        assert!(
            log_texts_in(&copies::copy_dir(&b.data, &uid))
                .contains(&"Shipped the parser.".to_owned())
        );
    }

    #[test]
    fn when_b_applies_them_then_bs_own_database_holds_only_its_own_workspace() {
        let (b, _, _) = act();
        assert_eq!(names_in(&b.data), ["repo"]);
    }

    #[test]
    fn when_b_applies_them_then_its_cursor_is_the_last_seq() {
        let (b, _, applied) = act();
        assert_eq!(
            (applied.cursor, copies::cursor(&b.data).unwrap()),
            (applied.applied as i64, applied.applied as i64)
        );
    }
}

#[test]
fn given_operations_a_copy_already_applied_when_they_come_again_then_it_holds_each_once() {
    let (_service, _a, uid, ops) = machine_a();
    let b = machine_b();
    copies::apply(&b.data, B, &ops).unwrap();

    copies::apply(&b.data, B, &ops).unwrap();

    let texts = log_texts_in(&copies::copy_dir(&b.data, &uid));
    assert_eq!(
        texts
            .iter()
            .filter(|text| *text == "Shipped the parser.")
            .count(),
        1
    );
}

#[test]
fn given_a_machines_own_operations_when_it_applies_them_then_it_makes_no_copy() {
    let (_service, a, uid, ops) = machine_a();

    copies::apply(&a.data, &uid, &ops).unwrap();

    assert!(!copies::copy_dir(&a.data, &uid).exists());
}

/// Issue #84's handling: a machine that connected afresh sends a newer
/// snapshot of a workspace the copy holds, which replaces it.
#[test]
fn given_a_copy_holding_a_workspace_when_a_newer_snapshot_of_it_comes_then_it_holds_it_once() {
    let (_service, _a, uid, ops) = machine_a();
    let b = machine_b();
    copies::apply(&b.data, B, &ops).unwrap();
    let mut again = ops[0].clone();
    again.seq = ops.len() as i64 + 1;
    again.envelope.op = "0193a1b2-0000-7000-8000-0000000000ff".to_owned();

    copies::apply(&b.data, B, &[again]).unwrap();

    assert_eq!(names_in(&copies::copy_dir(&b.data, &uid)), ["repo"]);
}

mod given_an_operation_a_copy_cant_apply {
    use super::*;

    /// A's operations with the log line's session made unknown, then one
    /// more of A's after it.
    fn act() -> (Env, String, copies::Applied) {
        let (_service, a, uid, mut ops) = machine_a();
        let last = ops.len() - 1;
        let mut broken = serde_json::to_value(&ops[last].envelope).unwrap();
        broken["body"]["session"]["gid"] = "0193a1b2-0000-7000-8000-0000000000ee".into();
        ops[last].envelope = serde_json::from_value(broken).unwrap();
        a.write(&["log", "add", "And the tests."]);
        let later = relayed(&a, 0).pop().unwrap();
        ops.push(later);
        let b = machine_b();
        let applied = copies::apply(&b.data, B, &ops).unwrap();
        (b, uid, applied)
    }

    #[test]
    fn when_b_applies_them_then_the_copy_stops_at_it() {
        let (_, uid, applied) = act();
        assert_eq!(applied.stopped[0].machine, uid);
    }

    #[test]
    fn when_b_applies_them_then_the_copy_applies_none_after_it() {
        let (b, uid, _) = act();
        assert!(
            !log_texts_in(&copies::copy_dir(&b.data, &uid)).contains(&"And the tests.".to_owned())
        );
    }

    #[test]
    fn when_b_applies_them_then_its_cursor_still_moves_past_them() {
        let (b, _, applied) = act();
        assert_eq!(copies::cursor(&b.data).unwrap(), applied.cursor);
    }
}

#[test]
fn given_an_operation_naming_a_machine_that_isnt_an_id_when_b_applies_it_then_it_makes_no_folder_outside_the_copies()
 {
    let (_service, _a, _uid, mut ops) = machine_a();
    ops[0].envelope.machine = "../escaped".to_owned();
    let b = machine_b();

    copies::apply(&b.data, B, &ops[..1]).unwrap();

    assert!(!b.data.join("sync").join("escaped").exists() && !b.data.join("escaped").exists());
}

/// The app's worker and a Sync now may apply the same operations at once:
/// a copy applies each once and never stops over it.
mod given_four_appliers_at_once {
    use super::*;

    fn act() -> (Env, String) {
        let (_service, _a, uid, ops) = machine_a();
        let b = machine_b();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| copies::apply(&b.data, B, &ops).unwrap());
            }
        });
        (b, uid)
    }

    #[test]
    fn when_they_apply_the_same_operations_then_the_copy_holds_each_once() {
        let (b, uid) = act();
        let texts = log_texts_in(&copies::copy_dir(&b.data, &uid));
        assert_eq!(
            texts
                .iter()
                .filter(|text| *text == "Shipped the parser.")
                .count(),
            1
        );
    }

    #[test]
    fn when_they_apply_the_same_operations_then_no_copy_stops() {
        let (b, _) = act();
        assert_eq!(copies::stopped(&b.data).unwrap(), Vec::new());
    }
}

/// Review B M1: a newer snapshot that can't apply leaves the copy's old
/// workspace, since the removal and the apply are one transaction.
mod given_a_copy_holding_a_workspace_and_a_newer_snapshot_that_cant_apply {
    use super::*;

    fn act() -> (Env, String, copies::Applied) {
        let (_service, _a, uid, ops) = machine_a();
        let b = machine_b();
        copies::apply(&b.data, B, &ops).unwrap();
        let mut broken = serde_json::to_value(&ops[0].envelope).unwrap();
        broken["op"] = "0193a1b2-0000-7000-8000-0000000000fe".into();
        broken["body"]["tables"][0]["table"] = "no_such_table".into();
        let again = Relayed {
            seq: ops.len() as i64 + 1,
            received_at: "2026-12-03T10:00:00.000Z".to_owned(),
            envelope: serde_json::from_value(broken).unwrap(),
        };
        let applied = copies::apply(&b.data, B, &[again]).unwrap();
        (b, uid, applied)
    }

    #[test]
    fn when_it_comes_then_the_copy_still_holds_the_workspace() {
        let (b, uid, _) = act();
        assert_eq!(names_in(&copies::copy_dir(&b.data, &uid)), ["repo"]);
    }

    #[test]
    fn when_it_comes_then_the_copy_stops_at_it() {
        let (_, uid, applied) = act();
        assert_eq!(applied.stopped[0].machine, uid);
    }
}

/// Review B L2 of PR #101: an older batch arriving after a newer one never
/// moves the cursor back.
#[test]
fn given_a_machine_caught_up_when_an_older_batch_comes_again_then_its_cursor_stays() {
    let (_service, _a, _uid, ops) = machine_a();
    let b = machine_b();
    copies::apply(&b.data, B, &ops).unwrap();

    copies::apply(&b.data, B, &ops[..1]).unwrap();

    assert_eq!(copies::cursor(&b.data).unwrap(), ops.len() as i64);
}

/// Review round 2 of PR #101: a whole sent in parts is the sending
/// machine's own operation, so parts from one machine carrying another's
/// whole stop the copy rather than writing as that other machine.
mod given_parts_whose_whole_names_another_machine {
    use super::*;

    const X: &str = "0193a1b2-0000-7000-8000-0000000000cc";

    /// A's queued snapshot of a 400 KiB log line, split into parts, each
    /// part then claiming to come from X.
    fn act() -> (Env, copies::Applied) {
        let service = SyncService::start();
        let (_, token) = service.add_machine("mac");
        let a = Env::with_session();
        a.write(&["log", "add", "A big line."]);
        a.sql("UPDATE log_lines SET text = hex(zeroblob(200 * 1024))");
        a.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        let machine = {
            let settings: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(a.data.join("sync.json")).unwrap())
                    .unwrap();
            settings["connection"]["machine"]["id"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let mut store = orcnotes_core::Store::open(&a.data).unwrap();
        store
            .write_unscoped(|tx| orcnotes_core::sync::outbox::split_oversized(tx, &machine))
            .unwrap();
        let parts: Vec<Relayed> = relayed(&a, 0)
            .into_iter()
            .filter(|op| op.envelope.operation.kind() == "operation.part")
            .map(|mut op| {
                op.envelope.machine = X.to_owned();
                op
            })
            .collect();
        let b = machine_b();
        let applied = copies::apply(&b.data, B, &parts).unwrap();
        (b, applied)
    }

    #[test]
    fn when_b_applies_them_then_the_copy_stops() {
        let (_, applied) = act();
        assert_eq!(applied.stopped[0].machine, X);
    }

    #[test]
    fn when_b_applies_them_then_the_copy_holds_no_workspace() {
        let (b, _) = act();
        assert_eq!(
            names_in(&copies::copy_dir(&b.data, X)),
            Vec::<String>::new()
        );
    }
}

/// A machine's share from a schema newer than this build's isn't mirrored:
/// the copy stops at it (workspace-rename FR-016, review of phases 1 and 2).
mod given_a_machine_share_from_a_newer_schema {
    use super::*;

    /// Machine A with a global instruction, so connecting shares the
    /// machine: its ID and operations.
    fn machine_a_sharing_itself() -> (SyncService, Env, String, Vec<Relayed>) {
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        let env = Env::with_session();
        env.write(&[
            "instructions",
            "add",
            "Read the plan.",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        let ops = relayed(&env, 0);
        (service, env, uid, ops)
    }

    fn act() -> (Env, String, copies::Applied) {
        let (_service, _a, uid, mut ops) = machine_a_sharing_itself();
        let share = ops
            .iter()
            .position(|op| op.envelope.operation.kind() == "machine.snapshot")
            .expect("connecting shares the machine");
        ops[share].envelope.schema = orcnotes_core::schema::SCHEMA_VERSION + 1;
        let b = machine_b();
        let applied = copies::apply(&b.data, B, &ops[..=share]).unwrap();
        (b, uid, applied)
    }

    #[test]
    fn when_b_applies_it_then_the_copy_stops_at_it() {
        let (_, uid, applied) = act();
        assert_eq!(
            applied
                .stopped
                .iter()
                .map(|stopped| &stopped.machine)
                .collect::<Vec<_>>(),
            [&uid]
        );
    }

    #[test]
    fn when_b_applies_it_then_the_copy_says_the_schema_is_newer() {
        let (_, _, applied) = act();
        assert!(
            applied.stopped[0]
                .why
                .contains("can't be applied at schema"),
            "{}",
            applied.stopped[0].why
        );
    }
}
