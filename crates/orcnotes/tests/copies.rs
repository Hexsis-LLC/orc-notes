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

/// Issue #383: an entry's next step remembers the last log line of any
/// workspace, so an entry of `repo` holds a log mark on `second`'s line in the
/// copy when a new full copy of `second` replaces that line.
#[test]
fn given_a_copy_where_an_entry_marks_another_workspaces_log_line_when_a_newer_snapshot_of_that_workspace_comes_then_no_copy_stops()
 {
    let service = SyncService::start();
    let (_uid, token) = service.add_machine("mac");
    let a = Env::with_session();
    let second = a.root.path().join("second");
    std::fs::create_dir_all(second.join(".git")).unwrap();
    for args in [
        &["init"][..],
        &["session", "start", "s1", "--harness", "codex"],
    ] {
        let run = a.run_with(&second, args, &[]);
        assert_eq!(run.code, 0, "{run:?}");
    }
    a.sql(
        "INSERT INTO log_lines (session_id, text, written_at, gid)
         SELECT id, 'The other one''s.', created_at, 'line-of-second' FROM sessions
          WHERE workspace_id = (SELECT id FROM workspaces WHERE name = 'second')",
    );
    let connect = ["sync", "connect", &service.url(), "--token", &token];
    a.ok(&[&connect[..], &["--share-workspaces"]].concat());
    let add = ["entry", "add", "Follow it", "--workflow", "work"];
    a.write(&[&add[..], &["--status", "todo"]].concat());
    // A later line, so the replacement's line can't take the old one's row ID.
    a.write(&["log", "add", "Its own."]);
    let ops = relayed(&a, 0);
    let b = machine_b();
    copies::apply(&b.data, B, &ops).unwrap();
    let of_second = |op: &&Relayed| {
        let body = serde_json::to_string(&op.envelope).unwrap();
        op.envelope.operation.kind() == "workspace.snapshot" && body.contains("line-of-second")
    };
    let mut again = ops.iter().find(of_second).unwrap().clone();
    again.seq = ops.len() as i64 + 1;
    again.envelope.op = "0193a1b2-0000-7000-8000-0000000000fd".to_owned();

    let applied = copies::apply(&b.data, B, &[again]).unwrap();

    assert!(applied.stopped.is_empty(), "{:?}", applied.stopped);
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

/// Issue #114: Mac's session had a write-cadence instruction and work that
/// went stale while nothing was sent, then a write opened a cadence
/// checkpoint with an item per entry and made the instruction pending. The
/// rows aged here, as days passing do, are in no operation, so a copy
/// re-deriving those holds gets others; it applies the recorded ones.
mod given_a_write_that_opened_a_cadence_checkpoint_after_work_went_stale {
    use super::*;

    /// A's operations, with the last write's recorded effects, and B's
    /// copy of A after applying them.
    fn act() -> (Env, String, Vec<Relayed>, copies::Applied) {
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        let a = Env::with_session();
        a.relax_context_check();
        a.write(&[
            "workspace",
            "set",
            "--checkpoint-every",
            "2",
            "--checkpoint-min-interval",
            "1m",
            "--user-said",
            "Check every two writes.",
        ]);
        a.write(&[
            "instructions",
            "add",
            "Re-read the plan.",
            "--layer",
            "global",
            "--cadence",
            "every:3/1h",
        ]);
        a.ack_pending("s1");
        a.write(&[
            "entry",
            "add",
            "Ship the parser",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        a.ack_pending("s1");
        a.write(&[
            "entry",
            "add",
            "Write the docs",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        a.ack_pending("s1");
        a.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        // Days pass with nothing sent: the entries and the last checkpoint
        // age where only this machine sees it.
        a.sql(
            "UPDATE entries SET updated_at = '2026-11-01T00:00:00.000Z',
                    checked_at = '2026-11-01T00:00:00.000Z',
                    next_step_changed_at = '2026-11-01T00:00:00.000Z';
             UPDATE checkpoints SET settled_at = '2026-11-01T00:00:00.000Z',
                    opened_at = '2026-11-01T00:00:00.000Z'
              WHERE settled_at IS NOT NULL;
             UPDATE entries SET next_by = 'human' WHERE title = 'Write the docs';
             UPDATE instruction_acks SET acked_at = '2026-11-01T00:00:00.000Z';
             UPDATE instruction_events SET at = '2026-11-01T00:00:00.000Z';
             UPDATE session_events SET at = '2026-10-31T00:00:00.000Z';
             UPDATE sessions SET write_count = write_count + 40;",
        );
        a.ok(&["--session", "s1", "log", "add", "Back at it."]);
        let ops = relayed(&a, 0);
        let b = machine_b();
        let applied = copies::apply(&b.data, B, &ops).unwrap();
        (b, uid, ops, applied)
    }

    /// The checkpoints the operations recorded opening, with their items'
    /// global IDs.
    fn recorded_checkpoints(ops: &[Relayed]) -> Vec<(String, Vec<String>)> {
        ops.iter()
            .flat_map(|op| {
                op.envelope
                    .operation
                    .common(|common| common.effects.clone())
                    .checkpoints
            })
            .map(|checkpoint| {
                (
                    checkpoint.gid,
                    checkpoint.items.into_iter().map(|item| item.gid).collect(),
                )
            })
            .collect()
    }

    fn copied_checkpoints(b: &Env, uid: &str) -> Vec<(String, Vec<String>)> {
        let mut store = orcnotes_core::Store::open(&copies::copy_dir(&b.data, uid)).unwrap();
        store
            .read(|tx| {
                let mut stmt = tx.prepare(
                    "SELECT c.gid, (SELECT json_group_array(gid) FROM
                         (SELECT gid FROM checkpoint_items WHERE checkpoint_id = c.id ORDER BY number))
                       FROM checkpoints c WHERE c.gid IS NOT NULL ORDER BY c.id",
                )?;
                let rows = stmt
                    .query_map([], |row| {
                        let items: String = row.get(1)?;
                        Ok((row.get(0)?, serde_json::from_str(&items).unwrap()))
                    })?
                    .collect::<rusqlite::Result<_>>()?;
                Ok(rows)
            })
            .unwrap()
    }

    #[test]
    fn when_b_applies_them_then_no_copy_stops() {
        let (_, _, _, applied) = act();
        assert_eq!(applied.stopped, Vec::new());
    }

    #[test]
    fn when_b_applies_them_then_the_copy_holds_the_recorded_checkpoints_with_their_global_ids() {
        let (b, uid, ops, _) = act();
        let recorded = recorded_checkpoints(&ops);
        let copied = copied_checkpoints(&b, &uid);
        assert!(
            !recorded.is_empty() && copied.ends_with(&recorded),
            "recorded {recorded:?}, copied {copied:?}"
        );
    }

    #[test]
    fn when_b_applies_them_then_the_copy_holds_the_recorded_pending_instruction() {
        let (b, uid, ops, _) = act();
        let recorded: Vec<(String, i64)> = ops
            .iter()
            .flat_map(|op| {
                op.envelope
                    .operation
                    .common(|common| common.effects.clone())
                    .pending
            })
            .map(|pending| (pending.instruction.gid, pending.write_count))
            .collect();
        let mut store = orcnotes_core::Store::open(&copies::copy_dir(&b.data, &uid)).unwrap();
        let copied: Vec<(String, i64)> = store
            .read(|tx| {
                let mut stmt = tx.prepare(
                    "SELECT i.gid, p.write_count FROM pending_instructions p
                       JOIN instructions i ON i.id = p.instruction_id ORDER BY i.gid",
                )?;
                let rows = stmt
                    .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                Ok(rows)
            })
            .unwrap();
        assert!(
            recorded.iter().any(|pending| copied.contains(pending)),
            "recorded {recorded:?}, copied {copied:?}"
        );
    }
}

/// Review of PR #129: one of two overdue entries resolved, so the write
/// records a cadence checkpoint with an `overdue` item for the other, a
/// friction item, and a pending `every:3/1h` instruction; then the writer
/// clears the instruction, settles the checkpoint, and writes twice more.
mod given_a_write_that_left_an_entry_overdue {
    use super::*;

    /// A's operations, and what B's copy did applying them.
    fn act() -> (Vec<Relayed>, copies::Applied) {
        let service = SyncService::start();
        let (_, token) = service.add_machine("mac");
        let a = Env::with_session();
        a.relax_context_check();
        a.write(&[
            "workspace",
            "set",
            "--checkpoint-every",
            "2",
            "--checkpoint-min-interval",
            "1m",
            "--user-said",
            "Check every two writes.",
        ]);
        a.write(&[
            "instructions",
            "add",
            "Re-read the plan.",
            "--layer",
            "global",
            "--cadence",
            "every:3/1h",
        ]);
        for title in ["Ship the parser", "Write the docs"] {
            a.ack_pending("s1");
            a.write(&[
                "entry",
                "add",
                title,
                "--workflow",
                "work",
                "--status",
                "todo",
            ]);
        }
        a.ack_pending("s1");
        a.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        // Days pass with nothing sent: both entries go overdue, and the
        // instruction and the last checkpoint come due.
        a.sql(
            "UPDATE entries SET updated_at = '2026-11-01T00:00:00.000Z',
                    checked_at = '2026-11-01T00:00:00.000Z',
                    next_step_changed_at = '2026-11-01T00:00:00.000Z';
             UPDATE checkpoints SET settled_at = '2026-11-01T00:00:00.000Z',
                    opened_at = '2026-11-01T00:00:00.000Z'
              WHERE settled_at IS NOT NULL;
             UPDATE statuses SET check_within_secs = 86400 WHERE name = 'todo';
             UPDATE instruction_acks SET acked_at = '2026-11-01T00:00:00.000Z';
             UPDATE instruction_events SET at = '2026-11-01T00:00:00.000Z';
             UPDATE session_events SET at = '2026-10-31T00:00:00.000Z';
             UPDATE sessions SET write_count = write_count + 40;",
        );
        a.write(&[
            "entry",
            "next",
            "e1",
            "--next-step",
            "Pick it up again",
            "--next-by",
            "agent",
        ]);
        a.ack_pending("s1");
        a.write(&["entry", "touch", "e2", "--note", "Still on it."]);
        a.write(&["checkpoint", "settle", "c2.2", "--outcome", "none"]);
        a.write(&["log", "add", "Back at it."]);
        a.write(&["log", "add", "Still going."]);
        let ops = relayed(&a, 0);
        let b = machine_b();
        let applied = copies::apply(&b.data, B, &ops).unwrap();
        (ops, applied)
    }

    #[test]
    fn when_a_records_it_then_one_operation_holds_an_overdue_item_and_a_pending_instruction() {
        let (ops, _) = act();
        let shaped = ops.iter().any(|op| {
            let effects = op
                .envelope
                .operation
                .common(|common| common.effects.clone());
            !effects.pending.is_empty()
                && effects
                    .checkpoints
                    .iter()
                    .any(|checkpoint| checkpoint.items.iter().any(|item| item.kind == "overdue"))
        });
        assert!(shaped);
    }

    #[test]
    fn when_b_applies_them_then_no_copy_stops() {
        let (_, applied) = act();
        assert_eq!(applied.stopped, Vec::new());
    }
}

/// Review of PR #129: a recorded hold naming a friction key the copy
/// doesn't hold stops the copy, as one naming any missing row does.
#[test]
fn given_an_operation_recording_pending_friction_for_a_key_the_copy_lacks_when_b_applies_it_then_the_copy_stops_naming_the_key()
 {
    let (_service, _a, _uid, mut ops) = machine_a();
    let last = ops.len() - 1;
    let mut changed = serde_json::to_value(&ops[last].envelope).unwrap();
    let session = changed["body"]["session"].clone();
    changed["body"]["effects"]["friction_pending"] =
        serde_json::json!([{ "key": "no-such-key", "session": session }]);
    ops[last].envelope = serde_json::from_value(changed).unwrap();
    let b = machine_b();

    let applied = copies::apply(&b.data, B, &ops).unwrap();

    assert!(
        applied
            .stopped
            .first()
            .is_some_and(|stopped| stopped.why.contains("the friction key no-such-key")),
        "{:?}",
        applied.stopped
    );
}

/// Review of PR #129: a stop's plain line is chosen by its kind.
mod given_a_stops_reason {
    use orcnotes::copies::Cause;

    #[test]
    fn when_this_build_cant_read_the_operation_then_it_is_unreadable() {
        assert_eq!(
            Cause::of("an operation's body is version 9, which this build doesn't read"),
            Cause::Unreadable
        );
    }

    #[test]
    fn when_replay_re_judged_the_recorded_holds_then_the_holds_differed() {
        assert_eq!(
            Cause::of(
                "replaying an operation raised other holds than it recorded: {} instead of {}"
            ),
            Cause::HoldsDiffered
        );
    }

    #[test]
    fn when_the_operation_names_a_row_the_copy_lacks_then_it_is_another_kind() {
        assert_eq!(
            Cause::of("an operation's recorded holds name the session x this copy doesn't hold"),
            Cause::Other
        );
    }
}

/// Review of the phase-4 PR, on #129's code: listing the stopped copies
/// reads each copy without changing it, so a copy one schema behind, as
/// after an update that moves the schema on, isn't migrated outside its
/// `apply.lock`.
mod given_a_stopped_copy_one_schema_behind {
    use super::*;

    const BEHIND: i64 = orcnotes_core::schema::SCHEMA_VERSION - 1;

    /// B's data folder and the copy's folder, after listing the stops.
    fn act() -> (Env, std::path::PathBuf) {
        let (_service, _a, uid, ops) = machine_a();
        let b = machine_b();
        copies::apply(&b.data, B, &ops).unwrap();
        let dir = copies::copy_dir(&b.data, &uid);
        let conn =
            rusqlite::Connection::open(dir.join(orcnotes_core::store::DATABASE_FILE)).unwrap();
        let stopped = serde_json::json!({
            "machine": uid,
            "seq": 1,
            "why": "the operation's kind is one this version doesn't know",
            "version": "0.5.0",
        });
        conn.execute(
            "INSERT INTO sync_state (key, value) VALUES ('copy_stopped', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [stopped.to_string()],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", BEHIND).unwrap();
        drop(conn);

        copies::stopped(&b.data).unwrap();

        (b, dir)
    }

    #[test]
    fn when_the_stops_are_listed_then_no_backup_appears_in_the_copys_folder() {
        let (_b, dir) = act();
        let backups: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("orcnotes.db.backup-"))
            .collect();
        assert_eq!(backups, Vec::<String>::new());
    }

    #[test]
    fn when_the_stops_are_listed_then_the_copys_schema_is_unchanged() {
        let (_b, dir) = act();
        let conn =
            rusqlite::Connection::open(dir.join(orcnotes_core::store::DATABASE_FILE)).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, BEHIND);
    }

    #[test]
    fn when_the_stops_are_listed_then_its_stop_is_among_them() {
        let (_service, _a, uid, ops) = machine_a();
        let b = machine_b();
        copies::apply(&b.data, B, &ops).unwrap();
        let dir = copies::copy_dir(&b.data, &uid);
        let conn =
            rusqlite::Connection::open(dir.join(orcnotes_core::store::DATABASE_FILE)).unwrap();
        conn.execute(
            "INSERT INTO sync_state (key, value) VALUES ('copy_stopped', ?1)",
            [
                serde_json::json!({ "machine": uid, "seq": 1, "why": "x", "version": "0.5.0" })
                    .to_string(),
            ],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", BEHIND).unwrap();
        drop(conn);

        let stopped = copies::stopped(&b.data).unwrap();

        assert_eq!(stopped.first().map(|copy| copy.machine.clone()), Some(uid));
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

/// A machine that connected before instructions took slot numbers, as on
/// 0.5.0, then moved its global instruction to its slot on its first
/// command under 0.5.1, sharing itself again (issue #169: a copy stopped at that
/// share with "FOREIGN KEY constraint failed").
mod given_a_machine_that_shares_itself_again_after_its_sessions_acted_on_its_instructions {
    use super::*;

    /// Machine A: connected with a global instruction, a session started
    /// and acknowledged after it connected, then its instruction moved to
    /// its slot: its ID and operations.
    fn machine_a_renumbered_after_acting() -> (SyncService, Env, String, Vec<Relayed>) {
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
        // Its numbers are left as 0.5.0 left them while its sessions act.
        env.sql("INSERT INTO sync_state (key, value) VALUES ('instruction_slot', '1')");
        env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        env.ack_pending("s2");
        // 0.5.1's first command moves them to its slot and shares it again.
        env.sql(
            "DELETE FROM sync_state WHERE key = 'instruction_slot';
             UPDATE instructions SET number = 7 WHERE workspace_id IS NULL;",
        );
        env.ok(&["instructions", "list", "--layer", "global"]);
        let ops = relayed(&env, 0);
        (service, env, uid, ops)
    }

    fn act() -> (Env, String, Vec<Relayed>, copies::Applied) {
        let (_service, _a, uid, ops) = machine_a_renumbered_after_acting();
        let b = machine_b();
        let applied = copies::apply(&b.data, B, &ops).unwrap();
        (b, uid, ops, applied)
    }

    #[test]
    fn when_b_applies_its_operations_then_no_copy_stops() {
        let (_, _, ops, applied) = act();
        let kinds: Vec<String> = ops.iter().map(|op| op.envelope.operation.kind()).collect();
        assert!(
            applied.stopped.is_empty(),
            "{:?} {kinds:?}",
            applied.stopped
        );
    }
}

/// Issue #303: a machine removed and added again keeps its sessions in copies
/// that hold nothing of its workspaces, and a global instruction names the
/// session that wrote it.
mod given_a_global_instruction_written_in_a_session_the_copy_lacks {
    use super::*;

    const RULE_GID: &str = "SELECT gid FROM instructions WHERE text = 'Back up first.'";

    /// A's operations from adding the instruction, which also acknowledges a
    /// pending one, with the session made unknown, then a second global
    /// instruction.
    fn act() -> (Env, Env, String, copies::Applied) {
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        let a = Env::new();
        a.ok(&["init"]);
        let share = "--share-workspaces";
        a.ok(&["sync", "connect", &service.url(), "--token", &token, share]);
        a.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        let sent = relayed(&a, 0).len();
        for rule in [
            &["Back up first.", "--for", "i1"][..],
            &["Say what broke."][..],
        ] {
            let add = ["--session", "s1", "instructions", "add"];
            let whole = ["--layer", "global", "--cadence", "close"];
            a.ok(&[&add[..], rule, &whole[..]].concat());
        }
        let mut ops = relayed(&a, 0).split_off(sent);
        for op in &mut ops {
            let mut unknown = serde_json::to_value(&op.envelope).unwrap();
            unknown["body"]["session"]["gid"] = "0193a1b2-0000-7000-8000-0000000000ee".into();
            op.envelope = serde_json::from_value(unknown).unwrap();
        }
        let b = machine_b();
        let applied = copies::apply(&b.data, B, &ops).unwrap();
        (a, b, uid, applied)
    }

    fn text_in(dir: &Path, sql: &str) -> Vec<String> {
        let mut store = orcnotes_core::Store::open(dir).unwrap();
        store
            .read(|tx| {
                let mut stmt = tx.prepare(sql)?;
                let texts = stmt
                    .query_map([], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                Ok(texts)
            })
            .unwrap()
    }

    #[test]
    fn when_b_applies_it_then_no_copy_stops() {
        let (_, _, _, applied) = act();
        assert!(applied.stopped.is_empty(), "{:?}", applied.stopped);
    }

    #[test]
    fn when_b_applies_it_then_the_copy_holds_it_under_its_global_id() {
        let (a, b, uid, _) = act();
        let copy = copies::copy_dir(&b.data, &uid);
        assert_eq!(text_in(&copy, RULE_GID), text_in(&a.data, RULE_GID));
    }

    #[test]
    fn when_b_applies_it_then_the_copy_holds_the_one_written_after_it() {
        let (_, b, uid, _) = act();
        let second = "SELECT text FROM instructions WHERE text = 'Say what broke.'";
        assert_eq!(
            text_in(&copies::copy_dir(&b.data, &uid), second),
            ["Say what broke."]
        );
    }
}
