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
    /// the delete; then B catches up.
    fn act() -> (SyncService, Env, String) {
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
        delete_repo(&a);
        a.ok(&["sync", "now"]);
        b.ok(&["sync", "now"]);
        (service, b, uid)
    }

    #[test]
    fn then_bs_copy_of_a_holds_the_instruction_whole() {
        let (_service, b, uid) = act();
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
        let (_service, b, _) = act();
        assert!(copies::stopped(&b.data).unwrap().is_empty());
    }

    #[test]
    fn then_the_copy_holds_no_part_and_waits_to_pull_nothing() {
        let (_service, b, uid) = act();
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
        let (_service, b, uid) = act();
        let copy = copies::copy_dir(&b.data, &uid);
        assert!(!names_in(&copy).contains(&"repo".to_owned()));
    }
}
