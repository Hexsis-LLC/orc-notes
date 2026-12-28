//! Deleting a shared workspace end to end (workspace-delete T2.6, AC-005,
//! AC-006, AC-007, NFR-006): machine A deletes it with some of its
//! operations sent and some not, the service in process erases it, and
//! machine B, syncing afterwards, removes its copy, so nothing on the
//! service, A, or B holds the workspace's name or work.
#![cfg(unix)]

mod support;

use orcnotes::copies;
use orcnotes_core::Store;
use std::path::{Path, PathBuf};
use support::Env;
use support::sync_service::SyncService;
use support::terminal::{Stdout, run_at_terminal};

/// The workspace's name and every piece of its work hold this word, and
/// nothing else does, so finding it anywhere finds what the delete missed.
const MARK: &str = "turnip";
const WORKSPACE: &str = "turnip-secret";

/// The machine A that shares the workspace, and its ID on the service.
struct MachineA {
    env: Env,
    uid: String,
}

/// A connected to the service, sharing [`WORKSPACE`] with a session `s1`
/// and a log line, all sent.
fn machine_a(service: &SyncService) -> MachineA {
    machine_a_at(service, &service.url())
}

/// [`machine_a`], connected to the service at `url`.
fn machine_a_at(service: &SyncService, url: &str) -> MachineA {
    let (uid, token) = service.add_machine("mac");
    let env = Env::new();
    env.ok(&["init", "--name", WORKSPACE]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env.ack_pending("s1");
    env.write(&["log", "add", "Planted the turnip beds."]);
    env.ok(&[
        "sync",
        "connect",
        url,
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env.ok(&["sync", "now"]);
    MachineA { env, uid }
}

/// A machine with its own workspace, connected and sharing it.
fn other_machine(service: &SyncService, name: &str) -> Env {
    let (_, token) = service.add_machine(name);
    let env = Env::new();
    env.ok(&["init"]);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env
}

/// Makes the next writes of `env` skip the network, as after a send to a
/// service that didn't answer.
fn unreachable(env: &Env) {
    env.sql(&format!(
        "INSERT INTO sync_state (key, value) VALUES ('send_failed_at', '{}')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        orcnotes_core::clock::now()
    ));
}

/// Deletes [`WORKSPACE`] at a terminal, typing its name.
fn delete(env: &Env) -> support::terminal::TerminalRun {
    let run = run_at_terminal(
        env,
        &env.repo,
        &["workspace", "delete", WORKSPACE],
        format!("{WORKSPACE}\n").as_bytes(),
        Stdout::Terminal,
    );
    assert_eq!(run.code, 0, "{run:?}");
    run
}

fn sync_now(env: &Env) {
    env.ok(&["sync", "now"]);
}

fn workspace_gid(env: &Env) -> String {
    let store = Store::open(&env.data).unwrap();
    store
        .connection()
        .query_row(
            "SELECT gid FROM workspaces WHERE name = ?1",
            [WORKSPACE],
            |row| row.get(0),
        )
        .unwrap()
}

fn names_in(dir: &Path) -> Vec<String> {
    let store = Store::open(dir).unwrap();
    let mut stmt = store
        .connection()
        .prepare("SELECT name FROM workspaces ORDER BY id")
        .unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn part_keys_in(dir: &Path) -> Vec<String> {
    let store = Store::open(dir).unwrap();
    let mut stmt = store
        .connection()
        .prepare("SELECT key FROM sync_state WHERE key LIKE 'part:%' ORDER BY key")
        .unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// The kinds of the operations the service holds for the workspace `gid`,
/// as `env`'s machine catches up from the start.
fn service_kinds(service: &SyncService, env: &Env, gid: &str) -> Vec<String> {
    let token = std::fs::read_to_string(env.data.join("sync-token")).unwrap();
    let url = orcnotes_sync_client::ServiceUrl::parse(&service.url()).unwrap();
    let client = orcnotes_sync_client::Client::new(&url, orcnotes_sync_client::INTERACTIVE);
    let mut kinds: Vec<String> = client
        .catch_up(token.trim(), 0)
        .unwrap()
        .ops
        .into_iter()
        .filter(|raw| raw["envelope"]["workspace"] == gid)
        .map(|raw| raw["envelope"]["kind"].as_str().unwrap().to_owned())
        .collect();
    kinds.sort();
    kinds.dedup();
    kinds
}

/// Every database of a machine: its own and each read-only copy.
fn databases_of(env: &Env) -> Vec<PathBuf> {
    let mut found = vec![env.data.join(orcnotes_core::store::DATABASE_FILE)];
    if let Ok(entries) = std::fs::read_dir(env.data.join("sync").join("machines")) {
        for entry in entries.flatten() {
            let database = entry.path().join(orcnotes_core::store::DATABASE_FILE);
            if database.exists() {
                found.push(database);
            }
        }
    }
    found
}

/// Each `table.column` of the database at `path` with a value holding
/// `text`, read through SQL, so it finds rows, not free pages.
fn rows_holding(path: &Path, text: &str) -> Vec<String> {
    let conn =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    let tables: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
            .unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    };
    let mut found = Vec::new();
    for table in tables {
        let mut stmt = conn.prepare(&format!("SELECT * FROM \"{table}\"")).unwrap();
        let columns: Vec<String> = stmt.column_names().map(str::to_owned).collect();
        let mut rows = stmt.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            for (at, column) in columns.iter().enumerate() {
                let holds = match row.get_ref(at).unwrap() {
                    rusqlite::types::ValueRef::Text(bytes)
                    | rusqlite::types::ValueRef::Blob(bytes) => bytes
                        .windows(text.len())
                        .any(|window| window == text.as_bytes()),
                    _ => false,
                };
                if holds {
                    found.push(format!("{}: {table}.{column}", path.display()));
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// A, B, and the service after the whole round trip (AC-005). In the
/// workspace's sessions A makes, with every operation sent:
/// - an entry blocked by another that finishes;
/// - in a second session, as its first write, a global instruction added
///   with `--for`, carrying out its start instruction and opening a
///   checkpoint with a `blocker_finished` item;
/// - a friction settlement adding a global instruction.
///
/// Then two operations over 256 KiB, sent in parts: the workspace's own
/// instruction, and a global instruction added in the session, then edited.
/// B syncs once the workspace instruction's first part is sent, so it holds
/// that part unfinished. A sends the rest of that instruction and the global
/// add's first part, then deletes the workspace while the service doesn't
/// answer, leaving the global add's second part, its edit, and the delete
/// unsent; then A reaches the service and B syncs.
struct RoundTrip {
    service: SyncService,
    a: MachineA,
    b: Env,
    gid: String,
    /// The workspace instruction's parts on A, sent, before the delete.
    workspace_parts_sent: Vec<bool>,
    /// The global add's parts on A, sent, before the delete.
    global_parts_sent: Vec<bool>,
    /// B's part keys while it held the workspace instruction unfinished.
    b_parts_before: Vec<String>,
    /// The kinds of the items of the checkpoint the global add in s1 opened,
    /// before the delete.
    checkpoint_kinds: Vec<String>,
    /// The op IDs of the global add with `--for`, of the global add that
    /// opened the checkpoint, and of the friction settlement.
    for_add: String,
    session_add: String,
    settlement: String,
}

/// The friction key the settlement settles, and the user's words for the
/// policy that makes it pending.
const KEY: &str = "shell:quote-in-log-text";
const WORDS: &str = "fix shell friction, don't just tell me";

fn last_op(env: &Env) -> String {
    let store = Store::open(&env.data).unwrap();
    store
        .connection()
        .query_row(
            "SELECT op FROM sync_outbox ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

/// The kinds of the items of s1's latest checkpoint on `env`.
fn latest_checkpoint_kinds(env: &Env) -> Vec<String> {
    let store = Store::open(&env.data).unwrap();
    let mut stmt = store
        .connection()
        .prepare(
            "SELECT i.kind FROM checkpoint_items i
              WHERE i.checkpoint_id = (SELECT c.id FROM checkpoints c
                 JOIN sessions s ON s.id = c.session_id
                WHERE s.name = 's1' ORDER BY c.number DESC LIMIT 1)
              ORDER BY i.id",
        )
        .unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// Settles every item of s1's open checkpoint, if it has one, with an
/// outcome its kind takes, or, for a `next_step_stale` one, by confirming
/// the step.
fn settle_open_checkpoint(env: &Env) {
    let shown = env.json(&["--session", "s1", "checkpoint", "show"]);
    let items = shown["data"]["checkpoint"]["items"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for item in &items {
        if item["state"] != "pending" {
            continue;
        }
        let id = item["id"].as_str().unwrap();
        let settle = |outcome| vec!["checkpoint", "settle", id, "--outcome", outcome];
        let mut args = match item["kind"].as_str().unwrap() {
            "log_line" => settle("no-promise"),
            "friction" => settle("none"),
            "entry_not_updated" => settle("no-update-needed"),
            "open_fog" | "checklist_open" => settle("still-open"),
            "next_step_stale" => {
                let entry = item["subject"].as_str().unwrap();
                vec!["entry", "next", entry, "--still-current"]
            }
            _ => settle("still-current"),
        };
        if !["log_line", "friction"].contains(&item["kind"].as_str().unwrap()) {
            args.extend(["--note", "Read it."]);
        }
        env.write(&args);
    }
}

/// Whether each of A's parts naming `workspace`, or naming none, was sent,
/// in order: the workspace instruction's parts, or the global add's.
fn parts_sent(env: &Env, workspace: Option<&str>) -> Vec<bool> {
    let store = Store::open(&env.data).unwrap();
    let mut stmt = store
        .connection()
        .prepare(
            "SELECT sent_at IS NOT NULL FROM sync_outbox
              WHERE kind = 'operation.part' AND workspace IS ?1 ORDER BY id",
        )
        .unwrap();
    stmt.query_map([workspace], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn round_trip() -> RoundTrip {
    let service = SyncService::start();
    let a = machine_a(&service);
    let b = other_machine(&service, "pc");
    // A second session's first write, carrying out its start instruction.
    let started = a
        .env
        .json(&["session", "start", "s2", "--harness", "claude-code"]);
    let start = started["data"]["instructions"][0]["id"]
        .as_str()
        .or_else(|| started["instructions"][0]["id"].as_str())
        .unwrap()
        .to_owned();
    a.env.ok(&[
        "--json",
        "--session",
        "s2",
        "instructions",
        "add",
        "Keep the build green.",
        "--layer",
        "global",
        "--cadence",
        "start",
        "--for",
        &start,
    ]);
    let for_add = last_op(&a.env);
    // In s1, an entry blocked by another whose blocker then finishes, and,
    // once s1's open checkpoint is settled an hour ago, a global instruction
    // added in the session that opens the next, with a `blocker_finished`
    // item.
    a.env.write(&[
        "workspace",
        "set",
        "--checkpoint-every",
        "1",
        "--checkpoint-min-interval",
        "1h",
        "--user-said",
        "Check after every write, an hour apart.",
    ]);
    let entry = |title: &str, workflow: &str| -> String {
        a.env.write(&[
            "entry",
            "add",
            title,
            "--workflow",
            workflow,
            "--status",
            "doing",
            "--next-step",
            "Carry on.",
            "--next-by",
            "agent",
        ])["data"]["entry"]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let blocked = entry("Dig the turnip trench", "work");
    let blocker = entry("Approve the turnip plan", "check");
    a.env
        .write(&["entry", "link", &blocked, "--blocked-by", &blocker]);
    a.env.write(&["entry", "status", &blocker, "done"]);
    settle_open_checkpoint(&a.env);
    // An hour on since it was settled, so the next write opens the next.
    a.env.sql(
        "UPDATE checkpoints SET settled_at = '2000-01-01T00:00:00.000Z'
          WHERE settled_at IS NOT NULL",
    );
    a.env.write(&[
        "instructions",
        "add",
        "Keep the tests fast.",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    let session_add = last_op(&a.env);
    let checkpoint_kinds = latest_checkpoint_kinds(&a.env);
    // Settled, and no more checkpoints, so the rest of s1's writes go on.
    settle_open_checkpoint(&a.env);
    a.env.write(&[
        "workspace",
        "set",
        "--checkpoint-every",
        "1000",
        "--user-said",
        "Check rarely now.",
    ]);
    a.env.write(&[
        "friction",
        "policy",
        "set",
        "all",
        "instruct",
        "--scope",
        "global",
        "--user-said",
        WORDS,
    ]);
    for _ in 0..3 {
        a.env.write(&["friction", "add", "shell", "--key", KEY]);
    }
    a.env.write(&[
        "friction",
        "settle",
        KEY,
        "--outcome",
        "instruction",
        "--add-instruction",
        "Quote log text with single quotes",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    let settlement = last_op(&a.env);
    // Recorded in process, since Linux refuses an argument over 128 KiB;
    // the next write through the CLI sends what they recorded, an after-
    // write send carrying about one part.
    let plan = "Secret turnip plan. ".repeat(300 * 1024 / 20);
    a.env.in_process(&[
        "--session",
        "s1",
        "instructions",
        "add",
        &plan,
        "--layer",
        "workspace",
        "--cadence",
        "start",
    ]);
    let big = "Keep it. ".repeat(300 * 1024 / 9);
    a.env.in_process(&[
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
    let id = a.env.json(&["instructions", "list", "--layer", "global"])["data"]["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|instruction| {
            instruction["text"]
                .as_str()
                .is_some_and(|text| text.starts_with("Keep it. Keep it."))
        })
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    a.env
        .write(&["instructions", "edit", &id, "--text", "Keep it short."]);
    sync_now(&b);
    let b_parts_before = part_keys_in(&copies::copy_dir(&b.data, &a.uid));
    a.env.write(&["log", "add", "Watered the turnip rows."]);
    a.env.write(&["log", "add", "Thinned the turnip rows."]);
    let gid = workspace_gid(&a.env);
    let workspace_parts_sent = parts_sent(&a.env, Some(&gid));
    let global_parts_sent = parts_sent(&a.env, None);
    unreachable(&a.env);
    delete(&a.env);
    sync_now(&a.env);
    sync_now(&b);
    RoundTrip {
        service,
        a,
        b,
        gid,
        workspace_parts_sent,
        global_parts_sent,
        b_parts_before,
        checkpoint_kinds,
        for_add,
        session_add,
        settlement,
    }
}

/// Each operation the service relays to `env`'s machine, as `(op, seq,
/// envelope)`.
fn relayed(service: &SyncService, env: &Env) -> Vec<(String, i64, serde_json::Value)> {
    let token = std::fs::read_to_string(env.data.join("sync-token")).unwrap();
    let url = orcnotes_sync_client::ServiceUrl::parse(&service.url()).unwrap();
    let client = orcnotes_sync_client::Client::new(&url, orcnotes_sync_client::INTERACTIVE);
    client
        .catch_up(token.trim(), 0)
        .unwrap()
        .ops
        .into_iter()
        .map(|raw| {
            (
                raw["envelope"]["op"].as_str().unwrap().to_owned(),
                raw["seq"].as_i64().unwrap(),
                raw["envelope"].clone(),
            )
        })
        .collect()
}

/// A's outbox rows, as `(op, seq, envelope)`, those of `kind` naming no
/// workspace when `kind` is given.
fn outbox_of(env: &Env, kind: Option<&str>) -> Vec<(String, i64, serde_json::Value)> {
    let store = Store::open(&env.data).unwrap();
    let mut stmt = store
        .connection()
        .prepare(
            "SELECT op, seq, envelope FROM sync_outbox
              WHERE ?1 IS NULL OR (kind = ?1 AND workspace IS NULL) ORDER BY id",
        )
        .unwrap();
    stmt.query_map([kind], |row| {
        Ok((
            row.get(0)?,
            row.get::<_, Option<i64>>(1)?.unwrap_or(-1),
            serde_json::from_str(&row.get::<_, String>(2)?).unwrap(),
        ))
    })
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap()
}

/// The envelope of `op` in `rows`.
fn envelope_of(rows: &[(String, i64, serde_json::Value)], op: &str) -> serde_json::Value {
    rows.iter()
        .find(|(id, _, _)| id == op)
        .map(|(_, _, envelope)| envelope.clone())
        .unwrap_or_else(|| panic!("no operation {op}"))
}

mod given_two_machines_and_a_workspace_deleted_with_some_of_its_operations_unsent {
    use super::*;

    #[test]
    fn then_some_parts_were_sent_before_the_delete_and_some_not() {
        let trip = round_trip();
        let parts: Vec<bool> = trip
            .workspace_parts_sent
            .iter()
            .chain(&trip.global_parts_sent)
            .copied()
            .collect();
        assert!(parts.contains(&true) && parts.contains(&false), "{parts:?}");
    }

    #[test]
    fn then_the_global_add_in_the_session_opened_a_checkpoint_with_a_blocker_finished_item() {
        let trip = round_trip();
        assert!(
            trip.checkpoint_kinds
                .contains(&"blocker_finished".to_owned()),
            "{:?}",
            trip.checkpoint_kinds
        );
    }

    #[test]
    fn then_the_service_relays_to_b_the_scrubbed_global_add_made_with_for_as_a_holds_it() {
        let trip = round_trip();
        assert_eq!(
            envelope_of(&relayed(&trip.service, &trip.b), &trip.for_add),
            envelope_of(&outbox_of(&trip.a.env, None), &trip.for_add)
        );
    }

    #[test]
    fn then_the_global_add_that_opened_the_checkpoint_is_scrubbed() {
        let trip = round_trip();
        let envelope = envelope_of(&outbox_of(&trip.a.env, None), &trip.session_add);
        assert!(envelope["body"].get("scrubbed").is_some(), "{envelope}");
    }

    #[test]
    fn then_the_global_add_that_opened_the_checkpoint_keeps_no_checkpoint_in_its_effects() {
        let trip = round_trip();
        let envelope = envelope_of(&outbox_of(&trip.a.env, None), &trip.session_add);
        assert_eq!(
            envelope["body"]["effects"]["checkpoints"],
            serde_json::json!([]),
            "{envelope}"
        );
    }

    #[test]
    fn then_the_service_relays_to_b_the_scrubbed_global_add_that_opened_the_checkpoint_as_a_holds_it()
     {
        let trip = round_trip();
        assert_eq!(
            envelope_of(&relayed(&trip.service, &trip.b), &trip.session_add),
            envelope_of(&outbox_of(&trip.a.env, None), &trip.session_add)
        );
    }

    // Review of #184: `instructions.add` is at body version 2, so its
    // scrubbed form is at 3, the settlement's included.
    #[test]
    fn then_the_friction_settlement_is_kept_as_a_scrubbed_add_at_body_version_3() {
        let trip = round_trip();
        let envelope = envelope_of(&outbox_of(&trip.a.env, None), &trip.settlement);
        assert_eq!(
            (&envelope["kind"], &envelope["body"]["v"]),
            (
                &serde_json::json!("instructions.add"),
                &serde_json::json!(3)
            ),
            "{envelope}"
        );
    }

    #[test]
    fn then_the_service_relays_to_b_the_scrubbed_friction_settlement_as_a_holds_it() {
        let trip = round_trip();
        assert_eq!(
            envelope_of(&relayed(&trip.service, &trip.b), &trip.settlement),
            envelope_of(&outbox_of(&trip.a.env, None), &trip.settlement)
        );
    }

    #[test]
    fn then_the_global_instructions_parts_keep_their_op_ids_and_sequence_numbers_on_the_service() {
        let trip = round_trip();
        let parts: Vec<(String, i64)> = outbox_of(&trip.a.env, Some("operation.part"))
            .into_iter()
            .map(|(op, seq, _)| (op, seq))
            .collect();
        assert!(
            !parts.is_empty(),
            "A holds no part of the global instruction"
        );
        let relayed: Vec<(String, i64)> = relayed(&trip.service, &trip.b)
            .into_iter()
            .filter(|(op, _, _)| parts.iter().any(|(part, _)| part == op))
            .map(|(op, seq, _)| (op, seq))
            .collect();
        assert_eq!(relayed, parts);
    }

    #[test]
    fn then_the_service_relays_to_b_the_global_instructions_rewritten_parts_as_a_holds_them() {
        let trip = round_trip();
        let parts = outbox_of(&trip.a.env, Some("operation.part"));
        assert!(
            !parts.is_empty(),
            "A holds no part of the global instruction"
        );
        let relayed = relayed(&trip.service, &trip.b);
        let differing: Vec<&String> = parts
            .iter()
            .filter(|(op, _, envelope)| envelope_of(&relayed, op) != *envelope)
            .map(|(op, _, _)| op)
            .collect();
        assert_eq!(differing, Vec::<&String>::new());
    }

    #[test]
    fn then_b_held_a_part_unfinished_before_the_delete() {
        let trip = round_trip();
        assert!(!trip.b_parts_before.is_empty());
    }

    #[test]
    fn then_the_service_holds_its_operations_only_erased_beside_its_tombstone() {
        let trip = round_trip();
        assert_eq!(
            service_kinds(&trip.service, &trip.b, &trip.gid),
            vec!["operation.erased", "workspace.delete"]
        );
    }

    #[test]
    fn then_bs_copy_of_a_no_longer_holds_it() {
        let trip = round_trip();
        let copy = copies::copy_dir(&trip.b.data, &trip.a.uid);
        assert!(!names_in(&copy).contains(&WORKSPACE.to_owned()));
    }

    #[test]
    fn then_bs_copy_holds_no_part_unfinished() {
        let trip = round_trip();
        let copy = copies::copy_dir(&trip.b.data, &trip.a.uid);
        assert_eq!(part_keys_in(&copy), Vec::<String>::new());
    }

    #[test]
    fn then_bs_record_of_deletions_names_it() {
        let trip = round_trip();
        let record = orcnotes_core::deletion::record(&trip.b.data).unwrap();
        assert_eq!(
            record
                .iter()
                .map(|deleted| deleted.workspace.as_str())
                .collect::<Vec<_>>(),
            vec![WORKSPACE]
        );
    }

    #[test]
    fn then_bs_copy_holds_the_global_instructions_as_a_has_them() {
        let trip = round_trip();
        let copy = copies::copy_dir(&trip.b.data, &trip.a.uid);
        assert_eq!(
            global_instructions(&copy),
            global_instructions(&trip.a.env.data)
        );
    }

    #[test]
    fn then_no_row_on_the_service_a_or_b_holds_its_name_or_work() {
        let trip = round_trip();
        let mut databases = vec![trip.service.database()];
        databases.extend(databases_of(&trip.a.env));
        databases.extend(databases_of(&trip.b));
        let found: Vec<String> = databases
            .iter()
            .flat_map(|database| rows_holding(database, MARK))
            .collect();
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn then_a_workspace_a_makes_afterwards_reaches_b() {
        let trip = round_trip();
        trip.a.env.ok(&["init", "--name", "fresh"]);
        sync_now(&trip.a.env);
        sync_now(&trip.b);
        let copy = copies::copy_dir(&trip.b.data, &trip.a.uid);
        assert_eq!(names_in(&copy), vec!["fresh".to_owned()]);
    }
}

/// The global instructions of the database in `dir`, as `(gid, text)`.
fn global_instructions(dir: &Path) -> Vec<(String, String)> {
    let store = Store::open(dir).unwrap();
    let mut stmt = store
        .connection()
        .prepare("SELECT gid, text FROM instructions WHERE workspace_id IS NULL ORDER BY gid")
        .unwrap();
    stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// The service, A after deleting the workspace while the service didn't
/// answer, the delete's output, and B, which synced since (AC-006).
fn deleted_unreachable() -> (SyncService, MachineA, Env, String) {
    let service = SyncService::start();
    let a = machine_a(&service);
    let b = other_machine(&service, "pc");
    sync_now(&b);
    unreachable(&a.env);
    let run = delete(&a.env);
    sync_now(&b);
    (service, a, b, run.terminal)
}

mod given_a_workspace_deleted_while_the_service_doesnt_answer {
    use super::*;

    #[test]
    fn then_the_output_says_the_delete_is_queued() {
        let (_service, _a, _b, output) = deleted_unreachable();
        assert!(output.contains("Sync: queued"), "{output}");
    }

    #[test]
    fn then_b_keeps_the_workspace() {
        let (_service, a, b, _) = deleted_unreachable();
        let copy = copies::copy_dir(&b.data, &a.uid);
        assert!(names_in(&copy).contains(&WORKSPACE.to_owned()));
    }

    #[test]
    fn then_rows_of_bs_copy_hold_its_name_and_work() {
        let (_service, a, b, _) = deleted_unreachable();
        let copy = copies::copy_dir(&b.data, &a.uid);
        assert!(!rows_holding(&copy.join(orcnotes_core::store::DATABASE_FILE), MARK).is_empty());
    }

    #[test]
    fn when_a_next_reaches_the_service_then_b_removes_it() {
        let (_service, a, b, _) = deleted_unreachable();
        sync_now(&a.env);
        sync_now(&b);
        let copy = copies::copy_dir(&b.data, &a.uid);
        assert!(!names_in(&copy).contains(&WORKSPACE.to_owned()));
    }
}

/// The service, A after deleting the workspace while paused, and B, which
/// synced since (AC-006).
fn deleted_paused() -> (SyncService, MachineA, Env) {
    let service = SyncService::start();
    let a = machine_a(&service);
    let b = other_machine(&service, "pc");
    sync_now(&b);
    a.env
        .ok(&["sync", "disconnect", "--reason", "Pausing for the night."]);
    delete(&a.env);
    sync_now(&b);
    (service, a, b)
}

mod given_a_workspace_deleted_while_paused {
    use super::*;

    #[test]
    fn then_b_keeps_the_workspace() {
        let (_service, a, b) = deleted_paused();
        let copy = copies::copy_dir(&b.data, &a.uid);
        assert!(names_in(&copy).contains(&WORKSPACE.to_owned()));
    }

    #[test]
    fn when_a_connects_again_to_the_same_service_then_b_removes_it() {
        let (service, a, b) = deleted_paused();
        let token = service.new_token(&a.uid);
        a.env
            .ok(&["sync", "connect", &service.url(), "--token", &token]);
        sync_now(&a.env);
        sync_now(&b);
        let copy = copies::copy_dir(&b.data, &a.uid);
        assert!(!names_in(&copy).contains(&WORKSPACE.to_owned()));
    }
}

/// The service, A after deleting the workspace and sending the delete, and
/// C, a machine that connects for the first time afterwards and syncs
/// (AC-007).
fn first_connected_after() -> (SyncService, MachineA, Env) {
    let service = SyncService::start();
    let a = machine_a(&service);
    delete(&a.env);
    let c = other_machine(&service, "laptop");
    sync_now(&c);
    (service, a, c)
}

mod given_a_machine_first_connected_after_the_delete {
    use super::*;

    #[test]
    fn then_its_copy_of_a_never_holds_the_workspace() {
        let (_service, a, c) = first_connected_after();
        let copy = copies::copy_dir(&c.data, &a.uid);
        assert!(!names_in(&copy).contains(&WORKSPACE.to_owned()));
    }

    #[test]
    fn then_no_row_on_it_holds_the_workspaces_name_or_work() {
        let (_service, _a, c) = first_connected_after();
        let found: Vec<String> = databases_of(&c)
            .iter()
            .flat_map(|database| rows_holding(database, MARK))
            .collect();
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn then_no_copy_stops() {
        let (_service, _a, c) = first_connected_after();
        assert!(copies::stopped(&c.data).unwrap().is_empty());
    }
}

/// The JSON envelope `env` prints for `args` with `--json`.
fn refused(env: &Env, args: &[&str]) -> serde_json::Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_ne!(run.code, 0, "{}", run.stdout);
    run.json()
}

/// Runs `args` at a terminal in `env`'s checkout, typing `typed`.
fn at_terminal(env: &Env, args: &[&str], typed: &str) -> support::terminal::TerminalRun {
    run_at_terminal(
        env,
        &env.repo,
        args,
        format!("{typed}\n").as_bytes(),
        Stdout::Terminal,
    )
}

/// The first service, A paused on it with its delete of [`WORKSPACE`]
/// unsent, a second service, and a connect token A has there (AC-009).
fn paused_with_a_delete_unsent() -> (SyncService, SyncService, MachineA, String) {
    let first = SyncService::start();
    let a = machine_a(&first);
    a.env.ok(&[
        "sync",
        "disconnect",
        "--reason",
        "Moving to another service.",
    ]);
    delete(&a.env);
    let second = SyncService::start();
    let (_, token) = second.add_machine("mac");
    (first, second, a, token)
}

mod given_a_paused_machine_with_a_delete_unsent {
    use super::*;

    fn connect(second: &SyncService, token: &str) -> Vec<String> {
        [
            "sync",
            "connect",
            &second.url(),
            "--token",
            token,
            "--share-workspaces",
        ]
        .map(str::to_owned)
        .to_vec()
    }

    fn args(owned: &[String]) -> Vec<&str> {
        owned.iter().map(String::as_str).collect()
    }

    mod when_it_connects_to_another_service {
        use super::*;

        /// The first service, the refusal, A, and A's sync settings before.
        fn act() -> (SyncService, serde_json::Value, MachineA, String) {
            let (first, second, a, token) = paused_with_a_delete_unsent();
            let before = std::fs::read_to_string(a.env.data.join("sync.json")).unwrap();
            let refusal = refused(&a.env, &args(&connect(&second, &token)));
            (first, refusal, a, before)
        }

        #[test]
        fn then_it_is_refused_as_a_delete_unsent() {
            assert_eq!(act().1["error"]["code"], "SYNC_DELETE_UNSENT");
        }

        #[test]
        fn then_the_refusal_names_the_workspace_and_the_old_service() {
            let (first, refusal, _, _) = act();
            let details = &refusal["error"]["details"];
            assert_eq!(
                (details["workspaces"].clone(), details["service"].clone()),
                (
                    serde_json::json!([WORKSPACE]),
                    serde_json::json!(first.url())
                )
            );
        }

        #[test]
        fn then_its_details_name_the_step_as_a_switch() {
            let (_, refusal, _, _) = act();
            assert_eq!(refusal["error"]["details"]["step"], "switch");
        }

        #[test]
        fn then_its_details_say_the_connect_token_was_used_up() {
            let (_, refusal, _, _) = act();
            assert_eq!(refusal["error"]["details"]["token_used"], true);
        }

        #[test]
        fn then_its_details_say_the_deletes_can_still_be_sent() {
            let (_, refusal, _, _) = act();
            assert_eq!(refusal["error"]["details"]["can_send"], true);
        }

        #[test]
        fn then_the_refusal_says_the_connect_token_is_used_up() {
            let (_, refusal, _, _) = act();
            let message = refusal["error"]["message"].as_str().unwrap();
            assert!(message.contains("that token is used up"), "{message}");
        }

        #[test]
        fn then_the_refusal_doesnt_advise_a_new_connect_token() {
            let (_, refusal, _, _) = act();
            let message = refusal["error"]["message"].as_str().unwrap();
            assert!(!message.contains("Make a new connect token"), "{message}");
        }

        #[test]
        fn then_its_settings_are_unchanged() {
            let (_, _, a, before) = act();
            assert_eq!(
                std::fs::read_to_string(a.env.data.join("sync.json")).unwrap(),
                before
            );
        }

        #[test]
        fn then_it_holds_no_sync_token() {
            let (_, _, a, _) = act();
            assert!(!a.env.data.join("sync-token").exists());
        }
    }

    #[test]
    fn when_it_abandons_the_deletes_with_json_then_it_is_refused_as_human_only() {
        let (_first, second, a, token) = paused_with_a_delete_unsent();
        let refusal = refused(
            &a.env,
            &[args(&connect(&second, &token)), vec!["--abandon-deletes"]].concat(),
        );
        assert_eq!(refusal["error"]["code"], "HUMAN_ONLY");
    }

    #[test]
    fn when_it_abandons_the_deletes_with_json_then_the_refusal_names_the_workspaces() {
        let (_first, second, a, token) = paused_with_a_delete_unsent();
        let refusal = refused(
            &a.env,
            &[args(&connect(&second, &token)), vec!["--abandon-deletes"]].concat(),
        );
        assert_eq!(
            refusal["error"]["details"]["workspaces"],
            serde_json::json!([WORKSPACE])
        );
    }

    #[test]
    fn when_it_abandons_the_deletes_at_a_terminal_with_standard_output_piped_then_it_is_refused_as_human_only()
     {
        let (_first, second, a, token) = paused_with_a_delete_unsent();
        let run = run_at_terminal(
            &a.env,
            &a.env.repo,
            &[args(&connect(&second, &token)), vec!["--abandon-deletes"]].concat(),
            format!("{WORKSPACE}\n").as_bytes(),
            Stdout::Pipe,
        );
        assert!(
            run.stderr.starts_with("error: Only the user can abandon"),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_it_abandons_the_deletes_off_a_terminal_then_it_is_refused_as_human_only() {
        let (_first, second, a, token) = paused_with_a_delete_unsent();
        let run = a
            .env
            .run(&[args(&connect(&second, &token)), vec!["--abandon-deletes"]].concat());
        assert!(
            run.stderr.starts_with("error: Only the user can abandon"),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_it_abandons_the_deletes_typing_another_name_then_it_is_refused_as_not_confirmed() {
        let (_first, second, a, token) = paused_with_a_delete_unsent();
        let run = at_terminal(
            &a.env,
            &[args(&connect(&second, &token)), vec!["--abandon-deletes"]].concat(),
            "radish",
        );
        assert_eq!(
            run.stderr.lines().next().unwrap(),
            format!("error: Nothing was changed: you typed 'radish', not '{WORKSPACE}'.")
        );
    }

    mod when_it_abandons_the_deletes_typing_each_name {
        use super::*;

        fn act() -> (SyncService, MachineA, support::terminal::TerminalRun) {
            let (first, second, a, token) = paused_with_a_delete_unsent();
            let run = at_terminal(
                &a.env,
                &[args(&connect(&second, &token)), vec!["--abandon-deletes"]].concat(),
                WORKSPACE,
            );
            drop(second);
            (first, a, run)
        }

        #[test]
        fn then_it_says_the_old_service_keeps_the_workspace_for_good() {
            let (first, _, run) = act();
            assert!(
                run.terminal.contains(&format!(
                    "haven't reached {}. Going ahead leaves them on that service and its other machines for good",
                    first.url()
                )),
                "{run:?}"
            );
        }

        #[test]
        fn then_it_connects() {
            let (_, _, run) = act();
            assert!(run.terminal.contains("Connected this machine"), "{run:?}");
        }

        #[test]
        fn then_the_old_service_keeps_the_workspace() {
            let (first, _, _) = act();
            assert_eq!(first.workspace_names(), vec![WORKSPACE.to_owned()]);
        }
    }
}

/// The service and A, which deleted [`WORKSPACE`] while the service didn't
/// answer and then learned that the admin removed it (AC-010).
fn removed_with_a_delete_unsent() -> (SyncService, MachineA) {
    let service = SyncService::start();
    let a = machine_a(&service);
    unreachable(&a.env);
    delete(&a.env);
    service.remove(&a.uid);
    a.env.run(&["sync", "now"]);
    (service, a)
}

mod given_a_removed_machine_with_a_delete_unsent {
    use super::*;

    #[test]
    fn when_it_disconnects_then_the_refusals_details_name_the_step_as_leaving() {
        let (_service, a) = removed_with_a_delete_unsent();
        let refusal = refused(&a.env, &["sync", "disconnect", "--reason", "Removed."]);
        assert_eq!(refusal["error"]["details"]["step"], "leave");
    }

    #[test]
    fn when_it_disconnects_then_it_is_refused_as_a_delete_unsent() {
        let (_service, a) = removed_with_a_delete_unsent();
        let refusal = refused(&a.env, &["sync", "disconnect", "--reason", "Removed."]);
        assert_eq!(refusal["error"]["code"], "SYNC_DELETE_UNSENT");
    }

    #[test]
    fn when_it_disconnects_abandoning_the_deletes_off_a_terminal_then_it_is_refused_as_human_only()
    {
        let (_service, a) = removed_with_a_delete_unsent();
        let run = a.env.run(&[
            "sync",
            "disconnect",
            "--reason",
            "Removed.",
            "--abandon-deletes",
        ]);
        assert!(
            run.stderr.starts_with("error: Only the user can abandon"),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_it_disconnects_abandoning_only_other_deletes_then_it_is_refused_as_a_delete_unsent() {
        let (_service, a) = removed_with_a_delete_unsent();
        let error = orcnotes_sync_client::connection::disconnect(
            &orcnotes_core::sync::settings::Files::in_dir(&a.env.data),
            "Removed.",
            orcnotes_sync_client::connection::UnsentDeletes::Abandon(vec!["gid-other".to_owned()]),
        )
        .unwrap_err();
        assert_eq!(error.code, orcnotes_core::ErrorCode::SyncDeleteUnsent);
    }

    mod when_it_connects_to_another_service {
        use super::*;

        /// The refusal's message, and the second service's address.
        fn act() -> (String, String) {
            let (_service, a) = removed_with_a_delete_unsent();
            let second = SyncService::start();
            let (_, token) = second.add_machine("mac");
            let refusal = refused(
                &a.env,
                &["sync", "connect", &second.url(), "--token", &token],
            );
            (
                refusal["error"]["message"].as_str().unwrap().to_owned(),
                second.url(),
            )
        }

        #[test]
        fn then_the_refusal_names_the_switch() {
            let (message, second) = act();
            assert!(
                message.contains(&format!("connecting to {second}, another service,")),
                "{message}"
            );
        }

        #[test]
        fn then_the_refusal_says_the_deletes_cant_be_sent() {
            let (message, _) = act();
            assert!(
                message.contains("The service removed this machine, so they can't be sent."),
                "{message}"
            );
        }

        #[test]
        fn then_the_refusal_doesnt_advise_connecting_to_the_old_service_again() {
            let (message, _) = act();
            assert!(!message.contains("again first"), "{message}");
        }

        #[test]
        fn then_the_refusal_gives_the_switchs_command_to_abandon_the_deletes() {
            let (message, second) = act();
            assert!(
                message.contains(&format!(
                    "orcnotes sync connect {second} --token <connect-token> --abandon-deletes"
                )),
                "{message}"
            );
        }
    }

    mod when_it_is_refused_connecting_again_and_abandons_the_deletes_with_the_same_token {
        use super::*;

        fn act() -> support::terminal::TerminalRun {
            let (service, a) = removed_with_a_delete_unsent();
            let (_, token) = service.add_machine("mac");
            let connect = [
                "sync",
                "connect",
                &service.url(),
                "--token",
                &token,
                "--share-workspaces",
            ];
            refused(&a.env, &connect);
            at_terminal(
                &a.env,
                &[connect.as_slice(), &["--abandon-deletes"]].concat(),
                WORKSPACE,
            )
        }

        #[test]
        fn then_it_connects() {
            let run = act();
            assert!(run.terminal.contains("Connected this machine"), "{run:?}");
        }
    }

    #[test]
    fn when_it_disconnects_abandoning_the_deletes_typing_each_name_then_it_leaves_sync() {
        let (_service, a) = removed_with_a_delete_unsent();
        let run = at_terminal(
            &a.env,
            &[
                "sync",
                "disconnect",
                "--reason",
                "Removed.",
                "--abandon-deletes",
            ],
            WORKSPACE,
        );
        assert!(run.terminal.contains("It has left sync"), "{run:?}");
    }

    /// The refusal's details when it connects again to its own service as a
    /// new machine, before the connect token is taken.
    fn again_as_a_new_machine() -> serde_json::Value {
        let (service, a) = removed_with_a_delete_unsent();
        let (_, token) = service.add_machine("mac");
        let refusal = refused(
            &a.env,
            &["sync", "connect", &service.url(), "--token", &token],
        );
        refusal["error"]["details"].clone()
    }

    #[test]
    fn when_it_connects_again_as_a_new_machine_then_the_details_name_the_step_as_a_new_identity() {
        assert_eq!(again_as_a_new_machine()["step"], "new_identity");
    }

    #[test]
    fn when_it_connects_again_as_a_new_machine_then_the_details_connect_to_its_own_service() {
        let details = again_as_a_new_machine();
        assert_eq!(details["to"], details["service"]);
    }

    #[test]
    fn when_it_connects_again_as_a_new_machine_then_the_details_say_no_token_was_used() {
        assert_eq!(again_as_a_new_machine()["token_used"], false);
    }

    #[test]
    fn when_it_connects_again_as_a_new_machine_then_it_is_refused_as_a_delete_unsent() {
        let (service, a) = removed_with_a_delete_unsent();
        let (_, token) = service.add_machine("mac");
        let refusal = refused(
            &a.env,
            &["sync", "connect", &service.url(), "--token", &token],
        );
        assert_eq!(refusal["error"]["code"], "SYNC_DELETE_UNSENT");
    }

    #[test]
    fn when_it_connects_again_as_a_new_machine_abandoning_the_deletes_typing_each_name_then_it_connects()
     {
        let (service, a) = removed_with_a_delete_unsent();
        let (_, token) = service.add_machine("mac");
        let run = at_terminal(
            &a.env,
            &[
                "sync",
                "connect",
                &service.url(),
                "--token",
                &token,
                "--share-workspaces",
                "--abandon-deletes",
            ],
            WORKSPACE,
        );
        assert!(run.terminal.contains("Connected this machine"), "{run:?}");
    }
}

/// The service and A, paused with its delete of [`WORKSPACE`] unsent, which
/// the admin removed and added again meanwhile, and A's new connect token.
fn removed_while_paused() -> (SyncService, MachineA, String) {
    let service = SyncService::start();
    let a = machine_a(&service);
    a.env
        .ok(&["sync", "disconnect", "--reason", "Pausing for the night."]);
    delete(&a.env);
    service.remove(&a.uid);
    let (_, token) = service.add_machine("mac");
    (service, a, token)
}

mod given_a_paused_machine_the_service_removed_and_added_again_with_a_delete_unsent {
    use super::*;

    fn act() -> serde_json::Value {
        let (service, a, token) = removed_while_paused();
        refused(
            &a.env,
            &["sync", "connect", &service.url(), "--token", &token],
        )
    }

    #[test]
    fn when_it_connects_again_then_it_is_refused_as_a_delete_unsent() {
        assert_eq!(act()["error"]["code"], "SYNC_DELETE_UNSENT");
    }

    #[test]
    fn when_it_connects_again_then_the_refusal_says_the_connect_token_is_used_up() {
        let refusal = act();
        assert!(
            refusal["error"]["message"]
                .as_str()
                .unwrap()
                .contains("that token is used up"),
            "{refusal}"
        );
    }
}

/// A, which shared [`WORKSPACE`], was removed by the admin, left sync, and
/// connected again as a new machine after the admin added it again, sharing
/// every workspace afresh (AC-010).
fn added_again() -> (SyncService, MachineA) {
    let service = SyncService::start();
    let a = machine_a(&service);
    service.remove(&a.uid);
    a.env.run(&["sync", "now"]);
    a.env.ok(&["sync", "disconnect", "--reason", "Removed."]);
    let (_, token) = service.add_machine("mac");
    a.env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    (service, a)
}

mod given_a_machine_added_again_after_sharing_a_workspace_as_its_earlier_identity {
    use super::*;

    #[test]
    fn when_it_deletes_the_workspace_then_it_is_refused_as_shared_under_its_earlier_identity() {
        let (_service, a) = added_again();
        let run = at_terminal(&a.env, &["workspace", "delete", WORKSPACE], WORKSPACE);
        assert!(
            run.stderr.starts_with(&format!(
                "error: The workspace '{WORKSPACE}' was first shared under this machine's earlier identity"
            )),
            "{}",
            run.stderr
        );
    }
}

/// A connected at `connected` to the service, then paused with its delete
/// of [`WORKSPACE`] unsent, and a new connect token for it.
fn paused_at(connected: impl Fn(&SyncService) -> String) -> (SyncService, MachineA, String) {
    let service = SyncService::start();
    let a = machine_a_at(&service, &connected(&service));
    a.env
        .ok(&["sync", "disconnect", "--reason", "Pausing for the night."]);
    delete(&a.env);
    let token = service.new_token(&a.uid);
    (service, a, token)
}

/// The service's address with its host `host`.
fn at_host(service: &SyncService, host: &str) -> String {
    service.url().replace("127.0.0.1", host)
}

mod given_a_paused_machine_with_a_delete_unsent_for_its_service {
    use super::*;

    #[test]
    fn when_it_connects_again_with_the_host_cased_otherwise_then_it_connects() {
        let (service, a, token) = paused_at(|service| at_host(service, "localhost"));
        let run = a.env.run(&[
            "sync",
            "connect",
            &at_host(&service, "LOCALHOST"),
            "--token",
            &token,
        ]);
        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn when_it_connects_again_at_another_address_of_the_same_service_then_it_connects() {
        let (service, a, token) = paused_at(SyncService::url);
        let run = a.env.run(&[
            "sync",
            "connect",
            &at_host(&service, "localhost"),
            "--token",
            &token,
        ]);
        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }
}

/// A writer for a fresh share of `env`'s machine with another service.
fn fresh_writer() -> orcnotes_core::sync::scope::Writer {
    let this = orcnotes_core::sync::scope::Machine {
        gid: "gid-new-identity".to_owned(),
        name: "mac".to_owned(),
        slot: 1,
    };
    orcnotes_core::sync::scope::Writer {
        known: vec![this.clone()],
        this,
        service: Some("svc-other".to_owned()),
    }
}

/// A fresh share, by `env`'s machine, that abandons the deletes of
/// `abandoned`.
fn share_fresh(env: &Env, abandoned: &[String]) -> orcnotes_core::Result<()> {
    let mut store = Store::open(&env.data).unwrap();
    orcnotes_core::sync::snapshot::share_all_with(
        &mut store,
        "svc-other",
        fresh_writer(),
        None,
        &orcnotes_core::sync::outbox::Backlog::Fresh,
        abandoned,
    )
    .map(|_| ())
}

mod given_a_paused_machine_whose_delete_was_recorded_after_the_person_confirmed {
    use super::*;

    #[test]
    fn when_a_fresh_share_abandons_other_deletes_then_it_is_refused_as_a_delete_unsent() {
        let (_first, _second, a, _) = paused_with_a_delete_unsent();
        let error = share_fresh(&a.env, &["gid-other".to_owned()]).unwrap_err();
        assert_eq!(error.code, orcnotes_core::ErrorCode::SyncDeleteUnsent);
    }

    #[test]
    fn when_a_fresh_share_abandons_other_deletes_then_the_details_name_the_step_as_a_connect() {
        let (_first, _second, a, _) = paused_with_a_delete_unsent();
        let error = share_fresh(&a.env, &["gid-other".to_owned()]).unwrap_err();
        assert_eq!(error.details.unwrap()["step"], "connect");
    }

    #[test]
    fn when_a_fresh_share_abandons_its_delete_then_it_shares() {
        let (_first, _second, a, _) = paused_with_a_delete_unsent();
        let gid = {
            let store = Store::open(&a.env.data).unwrap();
            orcnotes_core::sync::delete::unsent(store.connection()).unwrap()
        };
        assert!(share_fresh(&a.env, &gid).is_ok());
    }
}
