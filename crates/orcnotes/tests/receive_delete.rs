//! Applying another machine's delete (workspace-delete FR-011, T2.3): a
//! receiving machine removes the workspace from that machine's read-only
//! copy, drops the parts it holds unfinished of what the delete names, and
//! records the deletion; a copy part-way through an operation its machine
//! rewrote pulls that machine's operations again, so old and new slices
//! never join.
#![cfg(unix)]

mod support;

use orcnotes::copies::{self, Relayed};
use orcnotes_core::sync::operation::Envelope;
use std::path::Path;
use support::Env;
use support::sync_service::SyncService;
use support::terminal::{Stdout, run_at_terminal};

/// Machine B's ID, for applying without a service.
const B: &str = "0193a1b2-0000-7000-8000-00000000000b";

/// Machine A: connected, sharing its workspace `repo`, with a log line and
/// a global instruction its session wrote after.
fn machine_a() -> (SyncService, Env, String) {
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
    env.write(&[
        "instructions",
        "add",
        "Keep it tidy.",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    (service, env, uid)
}

/// The operations in `env`'s outbox from the `from`th on, numbered as the
/// service would number them, from `from` + 1.
fn relayed(env: &Env, from: usize) -> Vec<Relayed> {
    let mut store = orcnotes_core::Store::open(&env.data).unwrap();
    let envelopes: Vec<Envelope> = store.read(orcnotes_core::sync::outbox::all).unwrap();
    envelopes
        .into_iter()
        .enumerate()
        .skip(from)
        .map(|(index, envelope)| Relayed {
            seq: index as i64 + 1,
            received_at: "2026-12-03T10:00:00.000Z".to_owned(),
            envelope,
        })
        .collect()
}

fn delete_repo(env: &Env) {
    let run = run_at_terminal(
        env,
        &env.repo,
        &["workspace", "delete", "repo"],
        b"repo\n",
        Stdout::Terminal,
    );
    assert_eq!(run.code, 0, "{run:?}");
}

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

fn state_keys_in(dir: &Path, like: &str) -> Vec<String> {
    let store = orcnotes_core::Store::open(dir).unwrap();
    let mut stmt = store
        .connection()
        .prepare("SELECT key FROM sync_state WHERE key LIKE ?1 ORDER BY key")
        .unwrap();
    stmt.query_map([like], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// B, with its own workspace, holding A's copy of `repo`; and A after
/// deleting `repo`, with A's ID and its operations before and since.
struct Seeded {
    _service: SyncService,
    a: Env,
    uid: String,
    b: Env,
    since: Vec<Relayed>,
}

fn seeded() -> Seeded {
    let (service, a, uid) = machine_a();
    let b = Env::new();
    b.ok(&["init"]);
    let before = relayed(&a, 0);
    copies::apply(&b.data, B, &before).unwrap();
    delete_repo(&a);
    let since = relayed(&a, before.len());
    Seeded {
        _service: service,
        a,
        uid,
        b,
        since,
    }
}

mod given_a_copy_holding_a_workspace_its_machine_deleted {
    use super::*;

    fn act() -> Seeded {
        let seeded = seeded();
        copies::apply(&seeded.b.data, B, &seeded.since).unwrap();
        seeded
    }

    #[test]
    fn then_the_only_operation_since_is_the_delete() {
        let seeded = seeded();
        let kinds: Vec<String> = seeded
            .since
            .iter()
            .map(|op| op.envelope.operation.kind())
            .collect();
        assert_eq!(kinds, vec!["workspace.delete"]);
    }

    #[test]
    fn when_b_applies_it_then_its_copy_of_a_no_longer_holds_the_workspace() {
        let seeded = act();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        assert!(!names_in(&copy).contains(&"repo".to_owned()));
    }

    #[test]
    fn when_b_applies_it_then_bs_own_workspace_is_still_there() {
        let seeded = act();
        assert_eq!(names_in(&seeded.b.data), vec!["repo".to_owned()]);
    }

    #[test]
    fn when_b_applies_it_then_bs_record_of_deletions_names_it_and_the_machine_that_deleted_it() {
        let seeded = act();
        let record = orcnotes_core::deletion::record(&seeded.b.data).unwrap();
        assert_eq!(
            record
                .iter()
                .map(|deleted| (deleted.workspace.as_str(), deleted.deleted_on.as_deref()))
                .collect::<Vec<_>>(),
            vec![("repo", Some("mac"))]
        );
    }

    #[test]
    fn when_b_applies_it_then_no_copy_stops() {
        let seeded = act();
        assert!(copies::stopped(&seeded.b.data).unwrap().is_empty());
    }

    #[test]
    fn when_b_applies_it_twice_then_nothing_more_changes() {
        let seeded = act();
        let again: Vec<Relayed> = seeded
            .since
            .iter()
            .map(|op| Relayed {
                seq: op.seq + 100,
                ..op.clone()
            })
            .collect();
        copies::apply(&seeded.b.data, B, &again).unwrap();
        let record = orcnotes_core::deletion::record(&seeded.b.data).unwrap();
        assert_eq!(
            (record.len(), copies::stopped(&seeded.b.data).unwrap().len()),
            (1, 0)
        );
    }

    #[test]
    fn when_another_machine_sends_it_then_the_copy_of_a_keeps_the_workspace() {
        let seeded = seeded();
        let forged: Vec<Relayed> = seeded
            .since
            .iter()
            .map(|op| {
                let mut envelope = op.envelope.clone();
                envelope.machine = "0193a1b2-0000-7000-8000-00000000000c".to_owned();
                Relayed {
                    envelope,
                    ..op.clone()
                }
            })
            .collect();
        copies::apply(&seeded.b.data, B, &forged).unwrap();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        assert!(names_in(&copy).contains(&"repo".to_owned()));
    }
}

/// Sets the `details` of every global instruction event in `copy` to name
/// the sessions `names`.
fn name_sessions_in(copy: &Path, names: &[&str]) {
    let store = orcnotes_core::Store::open(copy).unwrap();
    store
        .connection()
        .execute(
            "UPDATE instruction_events SET details = ?1
              WHERE instruction_id IN (SELECT id FROM instructions WHERE workspace_id IS NULL)",
            [serde_json::json!({ "sessions": names }).to_string()],
        )
        .unwrap();
}

fn global_details_in(copy: &Path) -> Vec<String> {
    let store = orcnotes_core::Store::open(copy).unwrap();
    let mut stmt = store
        .connection()
        .prepare(
            "SELECT IFNULL(details, '') FROM instruction_events
              WHERE instruction_id IN (SELECT id FROM instructions WHERE workspace_id IS NULL)",
        )
        .unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

mod given_a_copy_whose_instruction_events_name_the_deleted_workspaces_session {
    use super::*;

    fn act(shared_name: bool) -> Vec<String> {
        let seeded = seeded();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        name_sessions_in(&copy, &["s1", "elsewhere"]);
        if shared_name {
            // Another workspace in the copy with a session of the same name.
            let store = orcnotes_core::Store::open(&copy).unwrap();
            store
                .connection()
                .execute_batch(
                    "INSERT INTO workspaces (name, repo_root, created_at, gid)
                     VALUES ('other', NULL, '2026-12-03T10:00:00.000Z', 'gid-other');
                     INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at, gid, machine_id)
                     SELECT w.id, 's1', 'codex', '2026-12-03T10:00:00.000Z', '2026-12-03T10:00:00.000Z', 'gid-other-s1', s.machine_id
                       FROM workspaces w, sessions s WHERE w.name = 'other' LIMIT 1;",
                )
                .unwrap();
        }
        copies::apply(&seeded.b.data, B, &seeded.since).unwrap();
        global_details_in(&copy)
    }

    #[test]
    fn then_the_copy_holds_global_instruction_events() {
        let seeded = seeded();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        assert!(!global_details_in(&copy).is_empty());
    }

    #[test]
    fn when_b_applies_the_delete_then_they_no_longer_name_it() {
        let details = act(false);
        assert!(
            details
                .iter()
                .all(|details| details == "{\"sessions\":[\"elsewhere\"]}"),
            "{details:?}"
        );
    }

    #[test]
    fn when_another_workspace_in_the_copy_shares_the_name_then_they_still_name_it() {
        let details = act(true);
        assert!(
            details
                .iter()
                .all(|details| details == "{\"sessions\":[\"s1\",\"elsewhere\"]}"),
            "{details:?}"
        );
    }
}

mod given_a_machine_that_never_received_the_workspace {
    use super::*;

    #[test]
    fn when_it_applies_the_delete_then_it_records_nothing() {
        let seeded = seeded();
        let fresh = Env::new();
        fresh.ok(&["init"]);
        copies::apply(&fresh.data, B, &seeded.since).unwrap();
        assert!(
            orcnotes_core::deletion::record(&fresh.data)
                .unwrap()
                .is_empty()
        );
    }
}

// Review of #184, L6: the CLI reports an ignored delete, as the app logs it.
mod given_a_machine_that_joins_after_another_deleted_a_workspace {
    use super::*;

    /// A shares `repo`, deletes it and sends the delete; then B connects,
    /// so its copy of A never holds `repo`.
    fn arrange() -> (SyncService, Env) {
        let (service, a, _) = machine_a();
        a.ok(&["sync", "now"]);
        delete_repo(&a);
        a.ok(&["sync", "now"]);
        let (_, token) = service.add_machine("box");
        let b = Env::new();
        b.ok(&["init"]);
        b.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        (service, b)
    }

    #[test]
    fn when_it_syncs_then_sync_now_lists_the_delete_it_ignored() {
        let (_service, b) = arrange();
        let synced = b.json(&["sync", "now"]);
        let ignored = synced["data"]["ignored"].as_array().map(Vec::len);
        assert_eq!(ignored, Some(1), "{synced}");
    }

    #[test]
    fn when_it_syncs_then_sync_now_says_it_ignored_the_delete() {
        let (_service, b) = arrange();
        let run = b.ok(&["sync", "now"]);
        assert!(run.stdout.contains("Ignored a delete from "), "{run:?}");
    }
}

/// Machine A, synced; and machine B, connected, then sharing a workspace it
/// made with `orcnotes init`, so B's outbox holds that workspace's
/// `workspace.create`, whose source is a word, not a copy, as every
/// connected machine that made a workspace has (AC-018). A then deletes
/// `repo` and sends the delete.
fn a_delete_for_a_machine_sharing_its_own_workspace() -> (SyncService, Env) {
    let (service, a, _) = machine_a();
    a.ok(&["sync", "now"]);
    let (_, token) = service.add_machine("box");
    let b = Env::new();
    b.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    b.ok(&["init"]);
    b.ok(&["sync", "now"]);
    delete_repo(&a);
    a.ok(&["sync", "now"]);
    (service, b)
}

mod given_a_machine_sharing_a_workspace_it_made_when_another_machine_deletes_one {
    use super::*;

    #[test]
    fn when_it_syncs_then_it_succeeds() {
        let (_service, b) = a_delete_for_a_machine_sharing_its_own_workspace();
        let run = b.run(&["sync", "now"]);
        assert_eq!(run.code, 0, "{}", run.stderr);
    }

    #[test]
    fn when_it_syncs_then_its_record_of_deletions_names_the_workspace() {
        let (_service, b) = a_delete_for_a_machine_sharing_its_own_workspace();
        b.run(&["sync", "now"]);
        let record = orcnotes_core::deletion::record(&b.data).unwrap();
        assert_eq!(
            record
                .iter()
                .map(|deleted| (deleted.workspace.as_str(), deleted.deleted_on.as_deref()))
                .collect::<Vec<_>>(),
            vec![("repo", Some("mac"))]
        );
    }

    #[test]
    fn when_it_syncs_then_its_own_workspaces_create_keeps_its_source() {
        let (_service, b) = a_delete_for_a_machine_sharing_its_own_workspace();
        b.run(&["sync", "now"]);
        let envelope: String = rusqlite::Connection::open(b.data.join("orcnotes.db"))
            .unwrap()
            .query_row(
                "SELECT envelope FROM sync_outbox WHERE kind = 'workspace.create'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let envelope: serde_json::Value = serde_json::from_str(&envelope).unwrap();
        assert_eq!(envelope["body"]["source"], "baseline");
    }
}

mod given_a_copy_holding_an_unfinished_part_the_delete_names {
    use super::*;

    #[test]
    fn when_b_applies_it_then_the_part_is_gone() {
        let seeded = seeded();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        {
            let store = orcnotes_core::Store::open(&copy).unwrap();
            store
                .connection()
                .execute(
                    "INSERT INTO sync_state (key, value) VALUES ('part:whole-1:1', 'old slice')",
                    [],
                )
                .unwrap();
        }
        let mut delete = serde_json::to_value(&seeded.since[0].envelope).unwrap();
        delete["body"]["parted"] = serde_json::json!(["whole-1"]);
        let named = Relayed {
            envelope: Envelope::from_json(&delete.to_string()).unwrap(),
            ..seeded.since[0].clone()
        };
        copies::apply(&seeded.b.data, B, &[named]).unwrap();
        assert!(state_keys_in(&copy, "part:%").is_empty());
    }
}

// Review of #184, L1: a delete's part before its last drops parts too.
mod given_a_reader_holding_the_copys_log_when_a_first_delete_part_drops_a_part {
    use super::*;

    const SLICE: &str = "a slice of the whole operation";

    /// B's copy holds a part of `whole-1`; a connection holds the copy's
    /// log open and reads through the first of the delete's two parts,
    /// which names `whole-1`; then its read ends, the connection still
    /// open.
    fn act() -> (Seeded, std::path::PathBuf, rusqlite::Connection) {
        let seeded = seeded();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        {
            let store = orcnotes_core::Store::open(&copy).unwrap();
            store
                .connection()
                .execute(
                    "INSERT INTO sync_state (key, value) VALUES ('part:whole-1:1', ?1)",
                    [SLICE],
                )
                .unwrap();
        }
        let mut delete = serde_json::to_value(&seeded.since[0].envelope).unwrap();
        delete["body"]["parted"] = serde_json::json!(["whole-1"]);
        delete["body"]["part"] = serde_json::json!(1);
        delete["body"]["parts"] = serde_json::json!(2);
        let first = Relayed {
            envelope: Envelope::from_json(&delete.to_string()).unwrap(),
            ..seeded.since[0].clone()
        };
        let reader = rusqlite::Connection::open(copy.join("orcnotes.db")).unwrap();
        reader
            .execute_batch("BEGIN; SELECT COUNT(*) FROM workspaces;")
            .unwrap();
        copies::apply(&seeded.b.data, B, &[first]).unwrap();
        reader.execute_batch("COMMIT;").unwrap();
        (seeded, copy, reader)
    }

    #[test]
    fn when_the_copy_next_opens_then_none_of_its_files_holds_the_part() {
        let (_seeded, copy, _reader) = act();
        drop(orcnotes_core::Store::open(&copy).unwrap());
        assert!(!files_hold(&copy, SLICE));
    }
}

mod given_an_erased_operation {
    use super::*;

    #[test]
    fn when_b_applies_it_then_its_copy_is_unchanged_and_its_cursor_moves_past_it() {
        let seeded = seeded();
        let erased = relayed(&seeded.a, 0)
            .into_iter()
            .find(|op| op.envelope.operation.kind() == "operation.erased")
            .unwrap();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        let before = names_in(&copy);
        let later = Relayed { seq: 500, ..erased };
        copies::apply(&seeded.b.data, B, &[later]).unwrap();
        assert_eq!(
            (names_in(&copy), copies::cursor(&seeded.b.data).unwrap()),
            (before, 500)
        );
    }
}

/// Machines A and B on one service, B having caught up. A adds a global
/// instruction of about 300 KiB in its session, sent in parts.
fn two_machines_and_a_large_global_instruction() -> (SyncService, Env, Env, String) {
    let service = SyncService::start();
    let (uid, a_token) = service.add_machine("mac");
    let (_, b_token) = service.add_machine("box");
    let a = Env::with_session();
    a.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &a_token,
        "--share-workspaces",
    ]);
    let b = Env::new();
    b.ok(&["init"]);
    b.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &b_token,
        "--share-workspaces",
    ]);
    b.ok(&["sync", "now"]);
    let big = "Keep it. ".repeat(300 * 1024 / 9);
    a.in_process(&[
        "--session",
        "s1",
        "instructions",
        "add",
        &big,
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    // A write through the CLI sends what the in-process one recorded.
    a.write(&["log", "add", "Sent the instruction."]);
    (service, a, b, uid)
}

/// B's client and token for its service.
fn client_of(env: &Env) -> (orcnotes_sync_client::Client, String) {
    let files = orcnotes_core::sync::settings::Files::in_dir(&env.data);
    let connection = files.connection().unwrap().unwrap();
    let url = orcnotes_sync_client::ServiceUrl::parse(&connection.service.url).unwrap();
    let client = orcnotes_sync_client::Client::new(&url, orcnotes_sync_client::INTERACTIVE);
    (client, files.token().unwrap().unwrap())
}

mod given_a_copy_part_way_through_an_operation_its_machine_rewrote {
    use super::*;

    /// B applies only the first part of A's large instruction; then A
    /// deletes its workspace, which rewrites the parts in place, and sends
    /// the delete; then B catches up. Also gives the start of the part B
    /// held, up to the instruction's session: the rewrite scrubbed the
    /// instruction at another body version, so no part of it starts so.
    fn act() -> (SyncService, Env, String, String) {
        let (service, a, b, uid) = two_machines_and_a_large_global_instruction();
        let (client, token) = client_of(&b);
        let after = copies::cursor(&b.data).unwrap();
        let pending = client.catch_up(&token, after).unwrap().ops;
        let first = pending
            .iter()
            .find(|raw| raw["envelope"]["kind"] == "operation.part")
            .unwrap()
            .clone();
        let seen = copies::cursor(&b.data).unwrap();
        copies::apply_relayed(&b.data, "not-b", &[first], seen).unwrap();
        let held = held_part_start(&copies::copy_dir(&b.data, &uid));
        delete_repo(&a);
        a.ok(&["sync", "now"]);
        b.ok(&["sync", "now"]);
        (service, b, uid, held)
    }

    #[test]
    fn then_bs_copy_of_a_holds_the_instruction_whole() {
        let (_service, b, uid, _) = act();
        let copy = copies::copy_dir(&b.data, &uid);
        let store = orcnotes_core::Store::open(&copy).unwrap();
        let length: i64 = store
            .connection()
            .query_row(
                "SELECT length(text) FROM instructions WHERE workspace_id IS NULL AND text LIKE 'Keep it.%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(length > 256 * 1024);
    }

    #[test]
    fn then_no_copy_stops() {
        let (_service, b, _, _) = act();
        assert!(copies::stopped(&b.data).unwrap().is_empty());
    }

    #[test]
    fn then_the_copy_holds_no_part_and_waits_to_pull_nothing() {
        let (_service, b, uid, _) = act();
        let copy = copies::copy_dir(&b.data, &uid);
        assert_eq!(
            (
                state_keys_in(&copy, "part:%"),
                state_keys_in(&copy, "copy_repull_after")
            ),
            (Vec::<String>::new(), Vec::<String>::new())
        );
    }

    #[test]
    fn then_bs_copy_of_a_no_longer_holds_the_deleted_workspace() {
        let (_service, b, uid, _) = act();
        let copy = copies::copy_dir(&b.data, &uid);
        assert!(!names_in(&copy).contains(&"repo".to_owned()));
    }

    // Review of #184, M2.
    #[test]
    fn then_no_file_of_bs_copy_of_a_holds_the_part_it_dropped() {
        let (_service, b, uid, held) = act();
        let copy = copies::copy_dir(&b.data, &uid);
        assert!(!files_hold(&copy, &held));
    }
}

/// The start of the one unfinished part the copy in `dir` holds, as stored,
/// up to its operation's session.
fn held_part_start(dir: &Path) -> String {
    let store = orcnotes_core::Store::open(dir).unwrap();
    let value: String = store
        .connection()
        .query_row(
            "SELECT value FROM sync_state WHERE key LIKE 'part:%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    value[..value.find("session").unwrap()].to_owned()
}

/// Whether any file of the database in `dir` holds `text`.
fn files_hold(dir: &Path, text: &str) -> bool {
    ["orcnotes.db", "orcnotes.db-wal"].iter().any(|name| {
        std::fs::read(dir.join(name)).is_ok_and(|bytes| {
            bytes
                .windows(text.len())
                .any(|window| window == text.as_bytes())
        })
    })
}

/// Whether `dir`'s write-ahead log holds `text`. The log exists only while a
/// connection to the database is open.
fn wal_holds(dir: &Path, text: &str) -> bool {
    std::fs::read(dir.join("orcnotes.db-wal")).is_ok_and(|bytes| {
        bytes
            .windows(text.len())
            .any(|window| window == text.as_bytes())
    })
}

/// A machine whose own database keeps A's workspace as a received one its
/// checkout `repo` is linked to, under the name `linked-secret`, with a copy
/// of A that never held it, as one rebuilt after the service erased it; and
/// a copy source naming it in its own outbox.
fn rebuilt_after_the_erase(seeded: &Seeded) -> Env {
    let c = linked_without_a_copy(seeded);
    copies::apply(&c.data, B, &seeded.since).unwrap();
    c
}

/// [`rebuilt_after_the_erase`]'s machine before the delete comes.
fn linked_without_a_copy(seeded: &Seeded) -> Env {
    let c = Env::new();
    let gid = seeded.since[0].envelope.workspace.clone().unwrap();
    let source = serde_json::json!({
        "kind": "workspace.create",
        "body": {"source": {"copy_from": {"gid": gid, "was": "linked-secret"}}}
    });
    let store = orcnotes_core::Store::open(&c.data).unwrap();
    store
        .connection()
        .execute(
            "INSERT INTO workspaces (name, repo_root, created_at, gid, received_at)
             VALUES ('linked-secret', ?1, '2026-12-03T10:00:00.000Z', ?2, '2026-12-03T10:00:00.000Z')",
            rusqlite::params![c.repo.canonicalize().unwrap().display().to_string(), gid],
        )
        .unwrap();
    store
        .connection()
        .execute(
            "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
             VALUES ('op-copy', 'gid-c', 1, 'gid-copy', 'workspace.create', ?1, '2026-12-03T10:00:00.000Z')",
            [source.to_string()],
        )
        .unwrap();
    drop(store);
    c
}

mod given_a_copy_rebuilt_after_the_service_erased_a_workspace_this_machine_linked {
    use super::*;

    #[test]
    fn when_the_delete_comes_then_the_linked_checkout_is_told_it_was_deleted() {
        let seeded = seeded();
        let c = rebuilt_after_the_erase(&seeded);
        let run = c.run(&["--json", "session", "list"]);
        assert_eq!(
            run.json()["error"]["code"],
            "WORKSPACE_DELETED",
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_the_delete_comes_then_its_own_database_no_longer_holds_it() {
        let seeded = seeded();
        let c = rebuilt_after_the_erase(&seeded);
        assert!(!names_in(&c.data).contains(&"linked-secret".to_owned()));
    }

    #[test]
    fn when_the_delete_comes_then_no_file_of_its_database_holds_its_name() {
        let seeded = seeded();
        let c = rebuilt_after_the_erase(&seeded);
        let store = orcnotes_core::Store::open(&c.data).unwrap();
        drop(store);
        assert!(!files_hold(&c.data, "linked-secret"));
    }

    #[test]
    fn when_the_delete_comes_then_the_copy_source_in_its_outbox_loses_the_name() {
        let seeded = seeded();
        let c = rebuilt_after_the_erase(&seeded);
        let store = orcnotes_core::Store::open(&c.data).unwrap();
        let envelope: String = store
            .connection()
            .query_row(
                "SELECT envelope FROM sync_outbox WHERE op = 'op-copy'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let envelope: serde_json::Value = serde_json::from_str(&envelope).unwrap();
        assert_eq!(envelope["body"]["source"]["copy_from"]["was"], "");
    }
}

mod given_a_copy_holding_a_workspace_its_machine_deleted_and_wrote_to {
    use super::*;

    #[test]
    fn when_b_applies_the_delete_then_no_file_of_the_copy_holds_its_work() {
        let seeded = seeded();
        copies::apply(&seeded.b.data, B, &seeded.since).unwrap();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        assert!(!files_hold(&copy, "Shipped the parser."));
    }
}

mod given_a_reader_holding_the_copys_log_when_the_delete_comes {
    use super::*;

    fn act() -> Seeded {
        let seeded = seeded();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        let reader = rusqlite::Connection::open(copy.join("orcnotes.db")).unwrap();
        reader
            .execute_batch("BEGIN; SELECT COUNT(*) FROM workspaces;")
            .unwrap();
        copies::apply(&seeded.b.data, B, &seeded.since).unwrap();
        drop(reader);
        seeded
    }

    #[test]
    fn then_the_record_marks_the_copys_checkpoint_owed() {
        let seeded = act();
        let record = orcnotes_core::deletion::record(&seeded.b.data).unwrap();
        assert_eq!(
            record
                .iter()
                .map(|deleted| (deleted.checkpointed, deleted.copy.clone()))
                .collect::<Vec<_>>(),
            vec![(false, Some(seeded.uid.clone()))]
        );
    }

    #[test]
    fn when_the_reader_ends_and_the_store_opens_then_the_copys_checkpoint_is_done() {
        let seeded = act();
        drop(orcnotes_core::Store::open(&seeded.b.data).unwrap());
        let record = orcnotes_core::deletion::record(&seeded.b.data).unwrap();
        assert!(record.iter().all(|deleted| deleted.checkpointed));
    }
}

mod given_a_delete_from_a_machine_whose_copy_doesnt_hold_the_workspace {
    use super::*;

    #[test]
    fn when_b_applies_it_then_it_is_ignored_and_said_so() {
        let seeded = seeded();
        let forged: Vec<Relayed> = seeded
            .since
            .iter()
            .map(|op| {
                let mut envelope = op.envelope.clone();
                envelope.machine = "0193a1b2-0000-7000-8000-00000000000c".to_owned();
                Relayed {
                    envelope,
                    ..op.clone()
                }
            })
            .collect();
        let applied = copies::apply(&seeded.b.data, B, &forged).unwrap();
        assert_eq!(applied.ignored.len(), 1, "{applied:?}");
    }
}

/// B, part way through A's large instruction when A deletes its workspace
/// and the service rewrites the parts: B holds the first part from before,
/// and is handed the rewritten second, so its copy waits to pull again.
fn waiting_to_pull_again() -> (SyncService, Env, String) {
    let (service, a, b, uid) = two_machines_and_a_large_global_instruction();
    let (client, token) = client_of(&b);
    // A send after a write holds about one part; `sync now` sends the rest.
    a.ok(&["sync", "now"]);
    // A page of a catch-up holds what fits, so the parts come one by one.
    let mut parts: Vec<serde_json::Value> = Vec::new();
    let mut after = copies::cursor(&b.data).unwrap();
    while parts.len() < 2 {
        let page = client.catch_up(&token, after).unwrap().ops;
        assert!(!page.is_empty(), "the service holds fewer than two parts");
        after = page.last().unwrap()["seq"].as_i64().unwrap();
        parts.extend(
            page.into_iter()
                .filter(|raw| raw["envelope"]["kind"] == "operation.part"),
        );
    }
    let seen = copies::cursor(&b.data).unwrap();
    copies::apply_relayed(&b.data, "not-b", &parts[..1], seen).unwrap();
    delete_repo(&a);
    a.ok(&["sync", "now"]);
    let before_second = parts[1]["seq"].as_i64().unwrap() - 1;
    let second = client.catch_up(&token, before_second).unwrap().ops[0].clone();
    assert_eq!(second["envelope"]["op"], parts[1]["envelope"]["op"]);
    let seen = copies::cursor(&b.data).unwrap();
    copies::apply_relayed(&b.data, "not-b", &[second], seen).unwrap();
    (service, b, uid)
}

mod given_a_copy_waiting_to_pull_again {
    use super::*;

    #[test]
    fn then_it_waits() {
        let (_service, b, uid) = waiting_to_pull_again();
        let copy = copies::copy_dir(&b.data, &uid);
        assert_eq!(state_keys_in(&copy, "copy_repull_after").len(), 1);
    }

    #[test]
    fn when_the_pull_fails_then_it_still_waits() {
        let (_service, b, uid) = waiting_to_pull_again();
        let url = orcnotes_sync_client::ServiceUrl::parse("http://localhost:9").unwrap();
        let unreachable =
            orcnotes_sync_client::Client::new(&url, orcnotes_sync_client::INTERACTIVE);
        let (_, token) = client_of(&b);
        assert!(copies::repull(&b.data, &unreachable, &token, &[]).is_err());
        let copy = copies::copy_dir(&b.data, &uid);
        assert_eq!(state_keys_in(&copy, "copy_repull_after").len(), 1);
    }

    #[test]
    fn when_a_failed_pull_is_followed_by_a_sync_then_the_copy_holds_the_instruction_whole() {
        let (_service, b, uid) = waiting_to_pull_again();
        let url = orcnotes_sync_client::ServiceUrl::parse("http://localhost:9").unwrap();
        let unreachable =
            orcnotes_sync_client::Client::new(&url, orcnotes_sync_client::INTERACTIVE);
        let (_, token) = client_of(&b);
        let _ = copies::repull(&b.data, &unreachable, &token, &[]);
        b.ok(&["sync", "now"]);
        let copy = copies::copy_dir(&b.data, &uid);
        let store = orcnotes_core::Store::open(&copy).unwrap();
        let length: i64 = store
            .connection()
            .query_row(
                "SELECT length(text) FROM instructions WHERE workspace_id IS NULL AND text LIKE 'Keep it.%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(length > 256 * 1024);
    }
}

mod given_a_copy_holding_a_part_an_earlier_orc_notes_kept_as_bare_text {
    use super::*;

    #[test]
    fn when_a_rewritten_part_of_it_comes_then_the_copy_is_rebuilt_at_the_next_sync() {
        let (service, a, b, uid) = two_machines_and_a_large_global_instruction();
        let _ = &service;
        let (client, token) = client_of(&b);
        let after = copies::cursor(&b.data).unwrap();
        let pending = client.catch_up(&token, after).unwrap().ops;
        let first = pending
            .iter()
            .find(|raw| raw["envelope"]["kind"] == "operation.part")
            .unwrap()
            .clone();
        let seen = copies::cursor(&b.data).unwrap();
        copies::apply_relayed(&b.data, "not-b", std::slice::from_ref(&first), seen).unwrap();
        // As an earlier Orc Notes kept it: the slice alone.
        let copy = copies::copy_dir(&b.data, &uid);
        {
            let store = orcnotes_core::Store::open(&copy).unwrap();
            store
                .connection()
                .execute(
                    "UPDATE sync_state SET value = ?1 WHERE key LIKE 'part:%'",
                    [first["envelope"]["body"]["text"].as_str().unwrap()],
                )
                .unwrap();
        }
        delete_repo(&a);
        a.ok(&["sync", "now"]);
        b.ok(&["sync", "now"]);
        b.ok(&["sync", "now"]);
        assert!(
            copies::stopped(&b.data).unwrap().is_empty(),
            "{:?}",
            copies::stopped(&b.data)
        );
    }
}

mod given_a_linked_workspace_and_a_reader_holding_this_machines_log {
    use super::*;

    fn act() -> Env {
        let seeded = seeded();
        let c = linked_without_a_copy(&seeded);
        let reader = rusqlite::Connection::open(c.data.join("orcnotes.db")).unwrap();
        reader
            .execute_batch("BEGIN; SELECT COUNT(*) FROM workspaces;")
            .unwrap();
        copies::apply(&c.data, B, &seeded.since).unwrap();
        drop(reader);
        c
    }

    #[test]
    fn when_the_delete_comes_then_the_record_marks_this_machines_checkpoint_owed() {
        let c = act();
        let record = orcnotes_core::deletion::record(&c.data).unwrap();
        assert_eq!(
            record
                .iter()
                .map(|deleted| (deleted.checkpointed, deleted.copy.clone()))
                .collect::<Vec<_>>(),
            vec![(false, None)]
        );
    }

    #[test]
    fn when_the_reader_ends_and_the_store_opens_then_the_checkpoint_is_done() {
        let c = act();
        drop(orcnotes_core::Store::open(&c.data).unwrap());
        let record = orcnotes_core::deletion::record(&c.data).unwrap();
        assert!(record.iter().all(|deleted| deleted.checkpointed));
    }
}

mod given_a_linked_workspace_the_copy_never_held {
    use super::*;

    #[test]
    fn when_the_delete_comes_then_it_isnt_logged_as_ignored() {
        let seeded = seeded();
        let c = linked_without_a_copy(&seeded);
        let applied = copies::apply(&c.data, B, &seeded.since).unwrap();
        assert!(applied.ignored.is_empty(), "{applied:?}");
    }
}

mod given_a_linked_workspace_whose_removal_fails_in_this_machines_database {
    use super::*;

    /// A trigger refuses removing a workspace, so the delete's write to this
    /// machine's own database fails while the rest of the sync goes on.
    fn act() -> (Seeded, Env) {
        let seeded = seeded();
        let c = linked_without_a_copy(&seeded);
        rusqlite::Connection::open(c.data.join("orcnotes.db"))
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER refuse BEFORE DELETE ON workspaces BEGIN SELECT RAISE(ABORT, 'refused'); END;",
            )
            .unwrap();
        copies::apply(&c.data, B, &seeded.since).unwrap();
        (seeded, c)
    }

    #[test]
    fn when_the_delete_comes_then_no_copy_stops() {
        let (_, c) = act();
        assert!(copies::stopped(&c.data).unwrap().is_empty());
    }

    #[test]
    fn when_the_delete_comes_then_the_copy_waits_to_pull_it_again() {
        let (seeded, c) = act();
        let copy = copies::copy_dir(&c.data, &seeded.uid);
        let store = orcnotes_core::Store::open(&copy).unwrap();
        let after: String = store
            .connection()
            .query_row(
                "SELECT value FROM sync_state WHERE key = 'copy_repull_after'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(after, (seeded.since[0].seq - 1).to_string());
    }

    #[test]
    fn when_the_delete_comes_then_this_machines_database_still_holds_it_to_retry() {
        let (_, c) = act();
        assert!(names_in(&c.data).contains(&"linked-secret".to_owned()));
    }
}

mod given_a_copy_whose_pull_again_had_finished_when_it_is_asked_to_resume {
    use super::*;

    /// The pull again ran to its end, with the copy's cursor past every
    /// operation; then its markers are set as a pull that failed there
    /// would leave them. Pulling from the first operation again would apply
    /// each twice, and stop the copy.
    #[test]
    fn when_the_next_sync_resumes_then_no_copy_stops() {
        let (_service, b, uid) = waiting_to_pull_again();
        b.ok(&["sync", "now"]);
        let copy = copies::copy_dir(&b.data, &uid);
        {
            let store = orcnotes_core::Store::open(&copy).unwrap();
            store
                .connection()
                .execute_batch(
                    "INSERT INTO sync_state (key, value) VALUES ('copy_repull_after', '1'), ('copy_repull_started', '1');",
                )
                .unwrap();
        }
        b.ok(&["sync", "now"]);
        assert!(
            copies::stopped(&b.data).unwrap().is_empty(),
            "{:?}",
            copies::stopped(&b.data)
        );
    }
}

/// A connected machine C linked to A's shared `repo`, whose own database
/// refuses removing a workspace, after A deleted `repo` and sent the
/// delete and C synced.
/// Where the checkout [`synced_while_the_removal_fails`] links lives.
const LINKED_CHECKOUT: &str = "/checkouts/linked";

fn synced_while_the_removal_fails() -> (SyncService, Env, String) {
    let (service, a, uid) = machine_a();
    a.ok(&["sync", "now"]);
    let (_, token) = service.add_machine("box");
    let c = Env::new();
    c.ok(&["init"]);
    c.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    c.ok(&["sync", "now"]);
    let gid: String = rusqlite::Connection::open(a.data.join("orcnotes.db"))
        .unwrap()
        .query_row(
            "SELECT gid FROM workspaces WHERE name = 'repo'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let store = orcnotes_core::Store::open(&c.data).unwrap();
    let own = store.connection();
    own.execute(
        "INSERT INTO workspaces (name, repo_root, created_at, gid, received_at)
         VALUES ('linked-secret', ?1, '2026-12-03T10:00:00.000Z', ?2, '2026-12-03T10:00:00.000Z')",
        [LINKED_CHECKOUT, &gid],
    )
    .unwrap();
    own.execute_batch(
        "CREATE TRIGGER refuse BEFORE DELETE ON workspaces BEGIN SELECT RAISE(ABORT, 'refused'); END;",
    )
    .unwrap();
    drop(store);
    delete_repo(&a);
    a.ok(&["sync", "now"]);
    c.ok(&["sync", "now"]);
    (service, c, uid)
}

mod given_a_sync_whose_removal_failed_in_this_machines_database {
    use super::*;

    fn allow_the_removal(c: &Env) {
        rusqlite::Connection::open(c.data.join("orcnotes.db"))
            .unwrap()
            .execute_batch("DROP TRIGGER refuse;")
            .unwrap();
    }

    #[test]
    fn then_sync_status_says_why_the_copy_waits_to_apply_it_again() {
        let (_service, c, _) = synced_while_the_removal_fails();
        let status = c.json(&["sync", "status"]);
        let why = status["data"]["retrying"][0]["why"]
            .as_str()
            .unwrap_or_default();
        assert!(why.contains("refused"), "{status}");
    }

    #[test]
    fn when_the_removal_is_allowed_and_it_syncs_again_then_the_record_names_the_copys_workspace_its_checkout_and_its_copy()
     {
        let (_service, c, uid) = synced_while_the_removal_fails();
        allow_the_removal(&c);
        c.ok(&["sync", "now"]);
        let record = orcnotes_core::deletion::record(&c.data).unwrap();
        assert_eq!(
            record
                .iter()
                .map(|deleted| (
                    deleted.workspace.as_str(),
                    deleted.repo_root.as_deref(),
                    deleted.copy.as_deref()
                ))
                .collect::<Vec<_>>(),
            vec![("repo", Some(LINKED_CHECKOUT), Some(uid.as_str()))]
        );
    }

    #[test]
    fn when_the_removal_is_allowed_and_it_syncs_again_then_no_copy_waits_to_apply_it_again() {
        let (_service, c, _) = synced_while_the_removal_fails();
        allow_the_removal(&c);
        c.ok(&["sync", "now"]);
        assert_eq!(copies::retrying(&c.data).unwrap(), vec![]);
    }

    #[test]
    fn when_it_keeps_failing_then_the_copy_stops_saying_why() {
        let (_service, c, _) = synced_while_the_removal_fails();
        // A few syncs pass the tries a delete gets; the one after the copy
        // stops would rebuild it, so the syncs end once it has.
        for _ in 0..2 * copies::DELETE_TRIES {
            if !copies::stopped(&c.data).unwrap().is_empty() {
                break;
            }
            c.ok(&["sync", "now"]);
        }
        let stopped = copies::stopped(&c.data).unwrap();
        assert!(
            stopped.len() == 1 && stopped[0].why.contains("refused"),
            "{stopped:?}"
        );
    }

    // Review of #184, L3: pulling again after the page that failed used a
    // second try.
    #[test]
    fn then_the_delete_has_used_one_try() {
        let (_service, c, _) = synced_while_the_removal_fails();
        let tries: Vec<u32> = copies::retrying(&c.data)
            .unwrap()
            .into_iter()
            .map(|retrying| retrying.tries)
            .collect();
        assert_eq!(tries, vec![1]);
    }

    #[test]
    fn then_the_copy_still_waits_to_pull_the_delete_again() {
        let (_service, c, uid) = synced_while_the_removal_fails();
        let copy = copies::copy_dir(&c.data, &uid);
        assert_eq!(state_keys_in(&copy, "copy_repull_after").len(), 1);
    }

    #[test]
    fn when_the_removal_is_allowed_and_it_syncs_again_then_the_workspace_goes() {
        let (_service, c, _) = synced_while_the_removal_fails();
        rusqlite::Connection::open(c.data.join("orcnotes.db"))
            .unwrap()
            .execute_batch("DROP TRIGGER refuse;")
            .unwrap();
        c.ok(&["sync", "now"]);
        assert!(!names_in(&c.data).contains(&"linked-secret".to_owned()));
    }
}

/// A machine ID no machine on the service has.
const STRAY: &str = "0193a1b2-0000-7000-8000-00000000000d";

// Review of #184, L3.
mod given_a_folder_among_the_copies_with_no_database {
    use super::*;

    #[test]
    fn when_it_syncs_then_the_folder_still_has_none() {
        let (_service, a, _) = machine_a();
        let stray = copies::copy_dir(&a.data, STRAY);
        std::fs::create_dir_all(&stray).unwrap();
        a.ok(&["sync", "now"]);
        assert!(!stray.join("orcnotes.db").exists());
    }
}

// Review of #184, L3.
mod given_a_copy_at_a_newer_schema {
    use super::*;

    #[test]
    fn when_it_syncs_then_sync_now_succeeds() {
        let (_service, a, _) = machine_a();
        let stray = copies::copy_dir(&a.data, STRAY);
        std::fs::create_dir_all(&stray).unwrap();
        rusqlite::Connection::open(stray.join("orcnotes.db"))
            .unwrap()
            .execute_batch("CREATE TABLE sync_state (key TEXT PRIMARY KEY, value TEXT); PRAGMA user_version = 999;")
            .unwrap();
        a.ok(&["sync", "now"]);
    }
}

mod given_a_pull_again_that_meets_a_part_from_before_its_operation_was_rewritten {
    use super::*;

    /// The copy holds a part of the rewritten operation from before the
    /// rewrite, two past where the pull starts, so meeting the rewritten
    /// part asks for another pull from just before it.
    #[test]
    fn when_the_pull_ends_then_the_copy_waits_to_pull_from_that_part() {
        let (_service, b, uid) = waiting_to_pull_again();
        let (client, token) = client_of(&b);
        let copy = copies::copy_dir(&b.data, &uid);
        let store = orcnotes_core::Store::open(&copy).unwrap();
        let after: i64 = store
            .connection()
            .query_row(
                "SELECT value FROM sync_state WHERE key = 'copy_repull_after'",
                [],
                |row| row.get::<_, String>(0),
            )
            .unwrap()
            .parse()
            .unwrap();
        let of = client.catch_up(&token, after).unwrap().ops[0]["envelope"]["body"]["of"]
            .as_str()
            .unwrap()
            .to_owned();
        let older = serde_json::json!({"seq": after + 2, "v": 1, "text": "older"});
        store
            .connection()
            .execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                rusqlite::params![format!("part:{of}:1"), older.to_string()],
            )
            .unwrap();
        drop(store);
        copies::repull(&b.data, &client, &token, &[]).unwrap();
        let store = orcnotes_core::Store::open(&copy).unwrap();
        let waiting: String = store
            .connection()
            .query_row(
                "SELECT value FROM sync_state WHERE key = 'copy_repull_after'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(waiting, (after + 1).to_string());
    }
}

/// A connected machine C holding A's shared `repo` in its copy, with a
/// workspace copied from it, whose database refuses changing an
/// outbox envelope, after A deleted `repo` and sent the delete and C
/// synced: blanking the copy source's name fails, and nothing is linked.
fn synced_while_blanking_the_copy_source_fails() -> (SyncService, Env, String) {
    let (service, a, uid) = machine_a();
    a.ok(&["sync", "now"]);
    let (_, token) = service.add_machine("box");
    let c = Env::new();
    c.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    c.ok(&["sync", "now"]);
    // A copy made from `repo` and sent, as by an earlier identity of this
    // machine, so no send or recovery picks it up again.
    let gid: String = rusqlite::Connection::open(a.data.join("orcnotes.db"))
        .unwrap()
        .query_row(
            "SELECT gid FROM workspaces WHERE name = 'repo'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let source = serde_json::json!({
        "kind": "workspace.create",
        "body": {"source": {"copy_from": {"gid": gid, "was": "repo"}}}
    });
    let store = orcnotes_core::Store::open(&c.data).unwrap();
    store
        .connection()
        .execute_batch(&format!(
            "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at, sent_at, seq)
             VALUES ('op-copy', 'gid-earlier', 1, 'gid-copy', 'workspace.create', '{source}', '2026-12-03T10:00:00.000Z', '2026-12-03T10:00:00.000Z', 1);
             CREATE TRIGGER refuse BEFORE UPDATE OF envelope ON sync_outbox BEGIN SELECT RAISE(ABORT, 'refused'); END;"
        ))
        .unwrap();
    drop(store);
    delete_repo(&a);
    a.ok(&["sync", "now"]);
    c.ok(&["sync", "now"]);
    (service, c, uid)
}

mod given_a_copy_that_held_the_workspace_and_a_sync_whose_write_failed_in_this_machines_database {
    use super::*;

    /// Lets the blanking through, then pulls the delete again.
    fn retried() -> (SyncService, Env, String, copies::Pulled) {
        let (service, c, uid) = synced_while_blanking_the_copy_source_fails();
        rusqlite::Connection::open(c.data.join("orcnotes.db"))
            .unwrap()
            .execute_batch("DROP TRIGGER refuse;")
            .unwrap();
        let (client, token) = client_of(&c);
        let pulled = copies::repull(&c.data, &client, &token, &[]).unwrap();
        (service, c, uid, pulled)
    }

    #[test]
    fn when_it_is_tried_again_then_it_isnt_logged_as_ignored() {
        let (_service, _c, _, pulled) = retried();
        assert!(pulled.ignored.is_empty(), "{pulled:?}");
    }

    #[test]
    fn when_it_is_tried_again_then_the_record_names_the_copys_workspace_and_the_copy_owing_its_checkpoint()
     {
        let (_service, c, uid, _) = retried();
        let record = orcnotes_core::deletion::record(&c.data).unwrap();
        assert_eq!(
            record
                .iter()
                .map(|deleted| (deleted.workspace.as_str(), deleted.copy.as_deref()))
                .collect::<Vec<_>>(),
            vec![("repo", Some(uid.as_str()))]
        );
    }
}

/// [`synced_while_the_removal_fails`], synced on until its copy stops for
/// good, with how many times it stopped to be rebuilt on the way.
fn stopped_for_good() -> (SyncService, Env, String, usize) {
    let (service, c, uid) = synced_while_the_removal_fails();
    let mut rebuilds = 0;
    for _ in 0..4 * copies::DELETE_TRIES {
        c.ok(&["sync", "now"]);
        match copies::stopped(&c.data).unwrap().first() {
            Some(stopped) if stopped.version == copies::OWN_DATABASE => {
                return (service, c, uid, rebuilds);
            }
            Some(_) => rebuilds += 1,
            None => {}
        }
    }
    panic!("the copy never stopped for good, after {rebuilds} rebuilds");
}

/// Marks the copy of `uid` in `c`, so a rebuild, which starts it afresh,
/// shows by the mark's going.
fn mark_the_copy(c: &Env, uid: &str) {
    let store = orcnotes_core::Store::open(&copies::copy_dir(&c.data, uid)).unwrap();
    store
        .connection()
        .execute(
            "INSERT INTO sync_state (key, value) VALUES ('test_mark', '1')",
            [],
        )
        .unwrap();
}

mod given_a_copy_whose_delete_kept_failing_in_this_machines_database {
    use super::*;

    #[test]
    fn then_it_was_rebuilt_once() {
        let (_service, _c, _, rebuilds) = stopped_for_good();
        assert_eq!(rebuilds, 1);
    }

    #[test]
    fn then_the_copy_stops_saying_a_rebuild_didnt_help() {
        let (_service, c, _, _) = stopped_for_good();
        let why = copies::stopped(&c.data).unwrap()[0].why.clone();
        assert!(why.contains("rebuilding the copy didn't help"), "{why}");
    }

    #[test]
    fn when_it_syncs_on_then_the_copy_stays_stopped() {
        let (_service, c, _, _) = stopped_for_good();
        for _ in 0..3 {
            c.ok(&["sync", "now"]);
        }
        let stopped = copies::stopped(&c.data).unwrap();
        assert_eq!(
            stopped
                .iter()
                .map(|stopped| stopped.version.as_str())
                .collect::<Vec<_>>(),
            vec![copies::OWN_DATABASE]
        );
    }

    #[test]
    fn when_it_syncs_on_then_the_copy_isnt_rebuilt() {
        let (_service, c, uid, _) = stopped_for_good();
        mark_the_copy(&c, &uid);
        for _ in 0..3 {
            c.ok(&["sync", "now"]);
        }
        let copy = copies::copy_dir(&c.data, &uid);
        assert_eq!(state_keys_in(&copy, "test_mark"), vec!["test_mark"]);
    }

    #[test]
    fn when_the_database_is_fixed_and_it_syncs_then_the_workspace_goes() {
        let (_service, c, _, _) = stopped_for_good();
        rusqlite::Connection::open(c.data.join("orcnotes.db"))
            .unwrap()
            .execute_batch("DROP TRIGGER refuse;")
            .unwrap();
        c.ok(&["sync", "now"]);
        assert!(!names_in(&c.data).contains(&"linked-secret".to_owned()));
    }

    #[test]
    fn when_the_database_is_fixed_and_it_syncs_then_no_copy_is_stopped() {
        let (_service, c, _, _) = stopped_for_good();
        rusqlite::Connection::open(c.data.join("orcnotes.db"))
            .unwrap()
            .execute_batch("DROP TRIGGER refuse;")
            .unwrap();
        c.ok(&["sync", "now"]);
        assert_eq!(copies::stopped(&c.data).unwrap(), vec![]);
    }
}

fn renames_in(dir: &Path) -> i64 {
    let store = orcnotes_core::Store::open(dir).unwrap();
    store
        .connection()
        .query_row("SELECT COUNT(*) FROM workspace_renames", [], |row| {
            row.get(0)
        })
        .unwrap()
}

/// B, with its own workspace, holding A's copy of its workspace after A
/// renamed it from `repo` to `parsnip-former`, then to `renamed`; and A after
/// deleting it, with A's ID and its operations since.
fn seeded_renamed() -> Seeded {
    let (service, a, uid) = machine_a();
    for name in ["parsnip-former", "renamed"] {
        a.write(&["workspace", "rename", name, "--reason", "A clearer name"]);
    }
    let b = Env::new();
    b.ok(&["init"]);
    let before = relayed(&a, 0);
    copies::apply(&b.data, B, &before).unwrap();
    let run = run_at_terminal(
        &a,
        &a.repo,
        &["workspace", "delete", "renamed"],
        b"renamed\n",
        Stdout::Terminal,
    );
    assert_eq!(run.code, 0, "{run:?}");
    let since = relayed(&a, before.len());
    Seeded {
        _service: service,
        a,
        uid,
        b,
        since,
    }
}

mod given_a_copy_holding_a_workspace_its_machine_renamed_then_deleted {
    use super::*;

    #[test]
    fn then_the_copy_holds_its_rename() {
        let seeded = seeded_renamed();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        assert_eq!(renames_in(&copy), 2);
    }

    #[test]
    fn then_the_copys_files_hold_its_former_name() {
        let seeded = seeded_renamed();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        assert!(files_hold(&copy, "parsnip-former"));
    }

    #[test]
    fn when_b_applies_the_delete_with_the_copy_open_then_no_file_of_it_holds_its_former_name() {
        let seeded = seeded_renamed();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        let _held = orcnotes_core::Store::open(&copy).unwrap();
        copies::apply(&seeded.b.data, B, &seeded.since).unwrap();
        assert!(!files_hold(&copy, "parsnip-former"));
    }

    #[test]
    fn when_b_applies_the_delete_then_the_copy_holds_no_rename() {
        let seeded = seeded_renamed();
        copies::apply(&seeded.b.data, B, &seeded.since).unwrap();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        assert_eq!(renames_in(&copy), 0);
    }

    #[test]
    fn when_b_applies_the_delete_then_no_copy_stops() {
        let seeded = seeded_renamed();
        copies::apply(&seeded.b.data, B, &seeded.since).unwrap();
        assert!(copies::stopped(&seeded.b.data).unwrap().is_empty());
    }
}

/// [`linked_without_a_copy`]'s machine, whose linked workspace has a session
/// and was renamed from `linked-before` in it; with the store that wrote
/// them still open, so the rename is in the write-ahead log alone.
fn linked_and_renamed_without_a_copy(seeded: &Seeded) -> (Env, orcnotes_core::Store) {
    let c = linked_without_a_copy(seeded);
    let store = orcnotes_core::Store::open(&c.data).unwrap();
    store
        .connection()
        .execute_batch(
            "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at)
             SELECT id, 's1', 'claude-code', '2026-12-03T10:00:00.000Z', '2026-12-03T10:00:00.000Z'
               FROM workspaces WHERE name = 'linked-secret';
             INSERT INTO workspace_renames (workspace_id, from_name, to_name, reason, session_id, renamed_at)
             SELECT w.id, 'linked-before', 'linked-secret', 'A clearer name', s.id, '2026-12-03T10:00:00.000Z'
               FROM workspaces w JOIN sessions s ON s.workspace_id = w.id
              WHERE w.name = 'linked-secret';",
        )
        .unwrap();
    (c, store)
}

mod given_a_linked_workspace_renamed_here_whose_machine_deleted_it {
    use super::*;

    #[test]
    fn then_its_own_database_holds_its_rename() {
        let seeded = seeded();
        let (c, _held) = linked_and_renamed_without_a_copy(&seeded);
        assert_eq!(renames_in(&c.data), 1);
    }

    #[test]
    fn then_its_write_ahead_log_holds_its_former_name() {
        let seeded = seeded();
        let (c, _held) = linked_and_renamed_without_a_copy(&seeded);
        assert!(wal_holds(&c.data, "linked-before"));
    }

    #[test]
    fn when_the_delete_comes_then_its_own_database_holds_no_rename() {
        let seeded = seeded();
        let (c, _held) = linked_and_renamed_without_a_copy(&seeded);
        copies::apply(&c.data, B, &seeded.since).unwrap();
        assert_eq!(renames_in(&c.data), 0);
    }

    #[test]
    fn when_the_delete_comes_while_it_is_open_then_no_file_of_it_holds_its_former_name() {
        let seeded = seeded();
        let (c, _held) = linked_and_renamed_without_a_copy(&seeded);
        copies::apply(&c.data, B, &seeded.since).unwrap();
        assert!(!files_hold(&c.data, "linked-before"));
    }
}

/// The `folder:`, `located:`, and `location:` keys in `dir`'s `sync_state`,
/// which say where a workspace lives (workspace-locations).
fn location_keys_in(dir: &Path) -> Vec<String> {
    ["folder:%", "located:%", "location:%"]
        .into_iter()
        .flat_map(|like| state_keys_in(dir, like))
        .collect()
}

mod given_a_copy_holding_where_its_machine_said_the_deleted_workspace_lives {
    use super::*;

    #[test]
    fn then_the_copy_holds_its_location() {
        let seeded = seeded();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        assert_eq!(location_keys_in(&copy).len(), 1);
    }

    #[test]
    fn when_b_applies_the_delete_then_the_copy_holds_no_location_key() {
        let seeded = seeded();
        copies::apply(&seeded.b.data, B, &seeded.since).unwrap();
        let copy = copies::copy_dir(&seeded.b.data, &seeded.uid);
        assert_eq!(location_keys_in(&copy), Vec::<String>::new());
    }
}

/// [`linked_without_a_copy`]'s machine, which recorded a folder for its
/// linked workspace, what it last said of it, and where A said it lives;
/// with the store that wrote them still open, so they are in the write-ahead
/// log alone.
fn linked_and_located_without_a_copy(seeded: &Seeded) -> (Env, orcnotes_core::Store) {
    let c = linked_without_a_copy(seeded);
    let gid = seeded.since[0].envelope.workspace.clone().unwrap();
    let store = orcnotes_core::Store::open(&c.data).unwrap();
    for (key, value) in [
        ("folder", "/folders/linked-secret".to_owned()),
        ("located", "repository:/checkouts/linked-secret".to_owned()),
        (
            "location",
            r#"{"path":"/repos/linked-secret","kind":"repository"}"#.to_owned(),
        ),
    ] {
        store
            .connection()
            .execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                rusqlite::params![format!("{key}:{gid}"), value],
            )
            .unwrap();
    }
    (c, store)
}

mod given_a_linked_workspace_located_here_whose_machine_deleted_it {
    use super::*;

    #[test]
    fn then_its_write_ahead_log_holds_its_folder() {
        let seeded = seeded();
        let (c, _held) = linked_and_located_without_a_copy(&seeded);
        assert!(wal_holds(&c.data, "/folders/linked-secret"));
    }

    #[test]
    fn when_the_delete_comes_then_its_own_database_holds_no_location_key() {
        let seeded = seeded();
        let (c, _held) = linked_and_located_without_a_copy(&seeded);
        copies::apply(&c.data, B, &seeded.since).unwrap();
        assert_eq!(location_keys_in(&c.data), Vec::<String>::new());
    }

    #[test]
    fn when_the_delete_comes_while_it_is_open_then_no_file_of_it_holds_its_folder() {
        let seeded = seeded();
        let (c, _held) = linked_and_located_without_a_copy(&seeded);
        copies::apply(&c.data, B, &seeded.since).unwrap();
        assert!(!files_hold(&c.data, "/folders/linked-secret"));
    }
}
