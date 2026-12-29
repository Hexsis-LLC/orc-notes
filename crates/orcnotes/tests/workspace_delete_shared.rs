//! Deleting a shared workspace on the machine it belongs to
//! (workspace-delete FR-009, FR-010, T2.1): every outbox row of the
//! workspace, sent or not, becomes an erased operation; machine-level writes
//! made in its sessions, and a friction settlement's global instruction,
//! are kept scrubbed; a machine-level operation sent in parts is rewritten
//! in place; one `workspace.delete` carries what the service and the other
//! machines need; and the whole stream still replays in order.
#![cfg(unix)]

mod support;

use orcnotes_core::Store;
use serde_json::Value;
use support::Env;
use support::linked::{checkout, working};
use support::sync_service::SyncService;
use support::terminal::{Stdout, TerminalRun, run_at_terminal};

/// The friction key the settlement settles, and the user's words for the
/// policy that makes it pending.
const KEY: &str = "shell:quote-in-log-text";
const WORDS: &str = "fix shell friction, don't just tell me";

/// A connected machine with the workspace `repo` and its session `s1`,
/// whose start instructions are still pending, and the service.
fn connected() -> (SyncService, Env, String) {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let env = Env::new();
    env.ok(&["sync", "connect", &service.url(), "--token", &token]);
    env.ok(&["init"]);
    let started = env.json(&["session", "start", "s1", "--harness", "claude-code"]);
    let start = started["data"]["instructions"][0]["id"]
        .as_str()
        .or_else(|| started["instructions"][0]["id"].as_str())
        .unwrap()
        .to_owned();
    (service, env, start)
}

/// The outbox, oldest first, as stored.
fn outbox(env: &Env) -> Vec<Row> {
    let store = Store::open(&env.data).unwrap();
    let mut stmt = store
        .connection()
        .prepare(
            "SELECT op, machine_seq, kind, workspace, sent_at IS NOT NULL, envelope FROM sync_outbox ORDER BY id",
        )
        .unwrap();
    stmt.query_map([], |row| {
        Ok(Row {
            op: row.get(0)?,
            machine_seq: row.get(1)?,
            kind: row.get(2)?,
            workspace: row.get(3)?,
            sent: row.get(4)?,
            envelope: serde_json::from_str(&row.get::<_, String>(5)?).unwrap(),
        })
    })
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap()
}

#[derive(Debug, Clone)]
struct Row {
    op: String,
    machine_seq: i64,
    kind: String,
    workspace: Option<String>,
    sent: bool,
    envelope: Value,
}

fn workspace_gid(env: &Env) -> String {
    let store = Store::open(&env.data).unwrap();
    store
        .connection()
        .query_row(
            "SELECT gid FROM workspaces WHERE name = 'repo'",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

/// Deletes the workspace `repo` at a terminal, typing its name.
fn delete(env: &Env) {
    let run = run_at_terminal(
        env,
        &env.repo,
        &["workspace", "delete", "repo"],
        b"repo\n",
        Stdout::Terminal,
    );
    assert_eq!(run.code, 0, "{run:?}");
}

/// Replays `rows` into an empty database, in order.
fn replayed(rows: &[Row]) -> (tempfile::TempDir, Result<(), String>) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    for (index, row) in rows.iter().enumerate() {
        let envelope =
            match orcnotes_core::sync::operation::Envelope::from_json(&row.envelope.to_string()) {
                Ok(envelope) => envelope,
                Err(error) => {
                    return (
                        dir,
                        Err(format!(
                            "operation {index} ({}) unreadable: {error}",
                            row.kind
                        )),
                    );
                }
            };
        let (back, result) =
            orcnotes::operations::replay(store, &envelope, "2026-12-01T12:00:00.000Z");
        store = back;
        if let Err(error) = result {
            return (
                dir,
                Err(format!("operation {index} ({}): {error}", row.kind)),
            );
        }
    }
    (dir, Ok(()))
}

/// The global instructions of the database in `dir`, as `(gid, text)`.
fn global_instructions(dir: &std::path::Path) -> Vec<(String, String)> {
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

mod given_a_shared_workspace_with_machine_level_writes_in_its_session {
    use super::*;

    /// The machine, its outbox before the delete, the workspace's global
    /// ID, and the op ID of each named write.
    struct Seeded {
        _service: SyncService,
        env: Env,
        before: Vec<Row>,
        gid: String,
        ops: Ops,
    }

    struct Ops {
        global_add: String,
        settlement: String,
        outside: String,
        unsent: String,
    }

    fn last_op(env: &Env) -> String {
        outbox(env).last().unwrap().op.clone()
    }

    fn setup() -> Seeded {
        let (service, env, start) = connected();
        // A global instruction added in the session, carrying out its start
        // instruction with `--for`, so it holds a carry-out and the
        // acknowledgement it made.
        env.write(&[
            "instructions",
            "add",
            "Keep the build green",
            "--layer",
            "global",
            "--cadence",
            "start",
            "--for",
            &start,
        ]);
        let global_add = last_op(&env);
        env.ack_pending("s1");
        env.write(&[
            "entry",
            "add",
            "Secret plan",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        // `machine add` takes no session, so it is never one of its writes.
        env.ok(&["machine", "add", "buildbox", "--reason", "The build box."]);
        env.write(&[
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
            env.write(&["friction", "add", "shell", "--key", KEY]);
        }
        env.write(&[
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
        let settlement = last_op(&env);
        // A global instruction added outside any session is an ordinary
        // machine-level write.
        env.ok(&[
            "instructions",
            "add",
            "Outside any session",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        let outside = last_op(&env);
        let mut service = service;
        service.stop();
        env.write(&[
            "instructions",
            "add",
            "Written while the service is down",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        let unsent = last_op(&env);
        let gid = workspace_gid(&env);
        let before = outbox(&env);
        delete(&env);
        Seeded {
            _service: service,
            env,
            before,
            gid,
            ops: Ops {
                global_add,
                settlement,
                outside,
                unsent,
            },
        }
    }

    fn row<'a>(rows: &'a [Row], op: &str) -> &'a Row {
        rows.iter().find(|row| row.op == op).unwrap()
    }

    #[test]
    fn then_some_of_its_operations_were_sent_and_some_not() {
        let seeded = setup();
        let sent: Vec<bool> = seeded.before.iter().map(|row| row.sent).collect();
        assert!(sent.contains(&true) && sent.contains(&false), "{sent:?}");
    }

    #[test]
    fn then_every_outbox_row_of_the_workspace_is_an_erased_operation() {
        let seeded = setup();
        let after = outbox(&seeded.env);
        let kinds: Vec<&str> = after
            .iter()
            .filter(|row| row.workspace.as_deref() == Some(&seeded.gid))
            .filter(|row| row.kind != "workspace.delete")
            .map(|row| row.kind.as_str())
            .collect();
        assert!(
            !kinds.is_empty() && kinds.iter().all(|kind| *kind == "operation.erased"),
            "{kinds:?}"
        );
    }

    #[test]
    fn then_each_erased_operation_keeps_its_ids_and_sequence_numbers() {
        let seeded = setup();
        let after = outbox(&seeded.env);
        for before in seeded
            .before
            .iter()
            .filter(|row| row.workspace.as_deref() == Some(&seeded.gid))
        {
            let now = row(&after, &before.op);
            assert_eq!(
                (now.machine_seq, now.sent, now.envelope["machine"].clone()),
                (
                    before.machine_seq,
                    before.sent,
                    before.envelope["machine"].clone()
                )
            );
        }
    }

    #[test]
    fn then_no_outbox_row_holds_its_work() {
        let seeded = setup();
        let text: String = outbox(&seeded.env)
            .iter()
            .map(|row| row.envelope.to_string())
            .collect();
        assert!(!text.contains("Secret plan"));
    }

    #[test]
    fn then_it_records_one_workspace_delete_after_everything_else() {
        let seeded = setup();
        let after = outbox(&seeded.env);
        let deletes: Vec<&Row> = after
            .iter()
            .filter(|row| row.kind == "workspace.delete")
            .collect();
        assert_eq!(
            (
                deletes.len(),
                after.last().unwrap().kind.as_str(),
                deletes[0].workspace.as_deref()
            ),
            (1, "workspace.delete", Some(seeded.gid.as_str()))
        );
    }

    #[test]
    fn then_its_shared_keys_are_gone() {
        let seeded = setup();
        let store = Store::open(&seeded.env.data).unwrap();
        let keys: i64 = store
            .connection()
            .query_row(
                "SELECT COUNT(*) FROM sync_state WHERE key LIKE 'shared:%:' || ?1",
                [&seeded.gid],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(keys, 0);
    }

    #[test]
    fn then_the_global_instruction_added_in_the_session_is_scrubbed_keeping_its_session() {
        let seeded = setup();
        let after = outbox(&seeded.env);
        let body = &row(&after, &seeded.ops.global_add).envelope["body"];
        assert_eq!(
            (
                body["v"].clone(),
                body["scrubbed"]["workspace"].as_str(),
                body["session"]["was"].as_str(),
                body["text"].as_str()
            ),
            (
                Value::from(3),
                Some(seeded.gid.as_str()),
                Some("s1"),
                Some("Keep the build green")
            )
        );
    }

    #[test]
    fn then_its_carry_out_holds_and_the_acknowledgement_it_made_are_gone() {
        let seeded = setup();
        let before = &row(&seeded.before, &seeded.ops.global_add).envelope["body"];
        let rows = outbox(&seeded.env);
        let after = &row(&rows, &seeded.ops.global_add).envelope["body"];
        let gids = |body: &Value| body["new"]["gids"].as_array().unwrap().len();
        assert_eq!(
            (
                before["carry_out"].as_array().unwrap().is_empty(),
                after["carry_out"].as_array().unwrap().is_empty(),
                after["effects"]["pending"].as_array().unwrap().is_empty(),
                gids(after) < gids(before),
            ),
            (false, true, true, true)
        );
    }

    #[test]
    fn then_the_friction_settlement_is_a_scrubbed_global_instruction_add_naming_no_workspace() {
        let seeded = setup();
        let after = outbox(&seeded.env);
        let settled = row(&after, &seeded.ops.settlement);
        assert_eq!(
            (
                settled.kind.as_str(),
                settled.workspace.clone(),
                settled.envelope["workspace"].clone(),
                settled.envelope["body"]["text"].as_str(),
                settled.envelope["body"]["key"].is_null(),
                settled.envelope["body"]["scrubbed"]["workspace"].as_str(),
            ),
            (
                "instructions.add",
                None,
                Value::Null,
                Some("Quote log text with single quotes"),
                true,
                Some(seeded.gid.as_str())
            )
        );
    }

    #[test]
    fn then_an_ordinary_write_has_no_scrubbed_field() {
        let seeded = setup();
        let after = outbox(&seeded.env);
        let outside = row(&after, &seeded.ops.outside);
        assert!(outside.envelope["body"].get("scrubbed").is_none());
    }

    #[test]
    fn then_the_delete_carries_each_scrubbed_operation() {
        let seeded = setup();
        let after = outbox(&seeded.env);
        let carried: Vec<String> = after.last().unwrap().envelope["body"]["scrubbed_operations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|envelope| envelope["op"].as_str().unwrap().to_owned())
            .collect();
        for op in [
            &seeded.ops.global_add,
            &seeded.ops.settlement,
            &seeded.ops.unsent,
        ] {
            assert!(carried.contains(op), "{op} not in {carried:?}");
        }
    }

    #[test]
    fn then_the_delete_carries_each_scrubbed_operation_as_the_outbox_holds_it() {
        let seeded = setup();
        let after = outbox(&seeded.env);
        for carried in after.last().unwrap().envelope["body"]["scrubbed_operations"]
            .as_array()
            .unwrap()
        {
            let op = carried["op"].as_str().unwrap();
            assert_eq!(carried, &row(&after, op).envelope);
        }
    }

    #[test]
    fn then_the_whole_stream_replays_into_an_empty_database() {
        let seeded = setup();
        let (_dir, result) = replayed(&outbox(&seeded.env));
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn then_the_replayed_global_instructions_are_the_writers() {
        let seeded = setup();
        let (dir, _) = replayed(&outbox(&seeded.env));
        assert_eq!(
            global_instructions(&seeded.env.data),
            global_instructions(dir.path())
        );
    }
}

mod given_operations_sent_in_parts {
    use super::*;

    struct Seeded {
        _service: SyncService,
        env: Env,
        before: Vec<Row>,
        gid: String,
    }

    /// A global instruction of about 300 KiB added in the session and then
    /// edited, whose edit is sent in parts too, since what it expected holds
    /// the old text, and a workspace instruction of about 300 KiB, all sent.
    fn setup() -> Seeded {
        let (service, env, _) = connected();
        env.ack_pending("s1");
        let big = "Keep it. ".repeat(300 * 1024 / 9);
        env.in_process(&[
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
        let id = env.json(&["instructions", "list", "--layer", "global"])["data"]["instructions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|instruction| {
                instruction["text"]
                    .as_str()
                    .is_some_and(|text| text.starts_with("Keep it."))
            })
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        env.write(&["instructions", "edit", &id, "--text", "Keep it short."]);
        let secret = "Secret plan ".repeat(300 * 1024 / 12);
        env.in_process(&[
            "--session",
            "s1",
            "instructions",
            "add",
            &secret,
            "--layer",
            "workspace",
            "--cadence",
            "start",
        ]);
        // A write through the CLI sends what the in-process ones recorded.
        env.write(&["log", "add", "Sent the rest."]);
        let gid = workspace_gid(&env);
        let before = outbox(&env);
        delete(&env);
        Seeded {
            _service: service,
            env,
            before,
            gid,
        }
    }

    /// The parts of `rows` naming no workspace, and those of the workspace.
    fn parts(rows: &[Row], workspace: Option<&str>) -> Vec<Row> {
        rows.iter()
            .filter(|row| row.workspace.as_deref() == workspace)
            .filter(|row| {
                row.kind == "operation.part"
                    || (row.kind == "operation.erased" && workspace.is_some())
            })
            .cloned()
            .collect()
    }

    #[test]
    fn then_both_were_sent_in_parts() {
        let seeded = setup();
        let machine = parts(&seeded.before, None).len();
        let workspace = parts(&seeded.before, Some(&seeded.gid))
            .iter()
            .filter(|row| row.kind == "operation.part")
            .count();
        assert_eq!((machine >= 2, workspace >= 2), (true, true));
    }

    #[test]
    fn then_the_instruction_adds_parts_keep_their_ids_and_sequence_numbers() {
        let seeded = setup();
        let ids = |rows: &[Row]| -> Vec<(String, i64)> {
            parts(rows, None)
                .iter()
                .map(|row| (row.op.clone(), row.machine_seq))
                .collect()
        };
        assert_eq!(ids(&outbox(&seeded.env)), ids(&seeded.before));
    }

    #[test]
    fn then_the_instruction_adds_parts_are_rewritten_to_its_scrubbed_form() {
        let seeded = setup();
        for part in parts(&outbox(&seeded.env), None) {
            assert_eq!(
                (
                    part.envelope["body"]["v"].clone(),
                    part.envelope["body"]["scrubbed"]["workspace"].as_str()
                ),
                (Value::from(2), Some(seeded.gid.as_str()))
            );
        }
    }

    #[test]
    fn then_the_rewritten_parts_join_into_its_scrubbed_add() {
        let seeded = setup();
        let all = parts(&outbox(&seeded.env), None);
        let of = all[0].envelope["body"]["of"].clone();
        let text: String = all
            .iter()
            .filter(|part| part.envelope["body"]["of"] == of)
            .map(|part| part.envelope["body"]["text"].as_str().unwrap().to_owned())
            .collect();
        let whole: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            (
                whole["kind"].as_str(),
                whole["body"]["scrubbed"]["workspace"].as_str()
            ),
            (Some("instructions.add"), Some(seeded.gid.as_str()))
        );
    }

    #[test]
    fn then_the_workspaces_parts_are_erased() {
        let seeded = setup();
        let kinds: Vec<String> = parts(&outbox(&seeded.env), Some(&seeded.gid))
            .iter()
            .map(|row| row.kind.clone())
            .collect();
        assert!(
            kinds.iter().all(|kind| kind == "operation.erased"),
            "{kinds:?}"
        );
    }

    #[test]
    fn then_the_delete_names_every_operation_sent_in_parts_in_parted() {
        // The edit is sent in parts too: what it expected holds the old text.
        let seeded = setup();
        let expected: std::collections::BTreeSet<String> = seeded
            .before
            .iter()
            .filter(|row| row.kind == "operation.part")
            .map(|row| row.envelope["body"]["of"].as_str().unwrap().to_owned())
            .collect();
        let after = outbox(&seeded.env);
        let parted: std::collections::BTreeSet<String> =
            after.last().unwrap().envelope["body"]["parted"]
                .as_array()
                .unwrap()
                .iter()
                .map(|of| of.as_str().unwrap().to_owned())
                .collect();
        assert_eq!(parted, expected);
    }

    #[test]
    fn then_the_stream_replays_with_the_add_before_its_edit() {
        let seeded = setup();
        let after = outbox(&seeded.env);
        // A receiver applies the whole once it holds every part: replay the
        // stream as one would, joining the parts.
        let mut joined: Vec<Row> = Vec::new();
        let mut held = String::new();
        for row in after {
            if row.kind == "operation.part" {
                held.push_str(row.envelope["body"]["text"].as_str().unwrap());
                if row.envelope["body"]["part"] == row.envelope["body"]["parts"] {
                    joined.push(Row {
                        kind: "joined".to_owned(),
                        envelope: serde_json::from_str(&std::mem::take(&mut held)).unwrap(),
                        ..row
                    });
                }
            } else {
                joined.push(row);
            }
        }
        let (dir, result) = replayed(&joined);
        assert_eq!(
            (
                result,
                global_instructions(dir.path())
                    .into_iter()
                    .any(|(_, text)| text == "Keep it short.")
            ),
            (Ok(()), true)
        );
    }
}

// Review of #184, L4: only this machine's outbox says what was copied
// from a workspace, so a copy of another machine's goes unseen.
mod given_a_workspace_linked_here_from_another_machine {
    use super::*;

    #[test]
    fn when_a_workspace_is_made_from_it_then_it_is_refused_as_another_machines() {
        let env = Env::new();
        env.sql(
            "INSERT INTO workspaces (name, repo_root, created_at, gid, received_at)
             VALUES ('linked', NULL, '2026-12-03T10:00:00.000Z',
                     '0193a1b2-0000-7000-8000-0000000000aa', '2026-12-03T10:00:00.000Z')",
        );
        let other = env.root.path().join("other");
        std::fs::create_dir_all(other.join(".git")).unwrap();
        let run = env.run_with(&other, &["--json", "init", "--from", "linked"], &[]);
        assert_eq!(
            run.json()["error"]["code"],
            "WORKSPACE_ON_OTHER_MACHINE",
            "{run:?}"
        );
    }
}

mod given_a_workspace_a_live_workspace_was_copied_from {
    use super::*;

    #[test]
    fn when_it_is_deleted_then_it_is_refused_naming_the_copy() {
        let (_service, env, _) = connected();
        let other = env.root.path().join("other");
        std::fs::create_dir_all(other.join(".git")).unwrap();
        let made = env
            .command(&other)
            .args(["init", "--from", "repo"])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let run = run_at_terminal(
            &env,
            &env.repo,
            &["workspace", "delete", "repo"],
            b"repo\n",
            Stdout::Terminal,
        );
        assert!(
            run.stderr.contains("is the copy source of 'other'"),
            "{run:?}"
        );
    }

    #[test]
    fn when_it_is_deleted_then_it_is_refused_before_the_name_is_asked_for() {
        let (_service, env, _) = connected();
        let other = env.root.path().join("other");
        std::fs::create_dir_all(other.join(".git")).unwrap();
        let made = env
            .command(&other)
            .args(["init", "--from", "repo"])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let run = run_at_terminal(
            &env,
            &env.repo,
            &["workspace", "delete", "repo"],
            b"\n",
            Stdout::Terminal,
        );
        assert!(
            !run.terminal.contains("Type the workspace's name"),
            "{run:?}"
        );
    }
}

mod given_a_shared_workspace_on_a_machine_beside_another {
    use super::*;

    /// The confirmation for `repo`, shared from the Mac with the service,
    /// where the machine `box` is too; the name mistyped, so nothing goes.
    fn prompt() -> (SyncService, TerminalRunText) {
        let service = SyncService::start();
        let (_, box_token) = service.add_machine("box");
        let (_, token) = service.add_machine("mac");
        let other = Env::new();
        other.ok(&["sync", "connect", &service.url(), "--token", &box_token]);
        let env = Env::new();
        env.ok(&["sync", "connect", &service.url(), "--token", &token]);
        env.ok(&["init"]);
        env.ok(&["sync", "now"]);
        let run = run_at_terminal(
            &env,
            &env.repo,
            &["workspace", "delete", "repo"],
            b"nope\n",
            Stdout::Terminal,
        );
        (service, run.terminal)
    }

    type TerminalRunText = String;

    // Pinned: FR-003's lines for a shared workspace, before the name is typed.
    #[test]
    fn when_its_delete_is_asked_then_the_prompt_names_the_service_and_the_other_machines() {
        let (service, terminal) = prompt();
        let expected = format!(
            "  Sync: shared with {url}. Deleting erases it there and on box, at once, or when this machine next reaches the service if it's offline or paused.\n  A service this machine left, by switching services or with `--abandon-deletes`, keeps the workspace, and the other machines on it keep their copies, for good.\nThis deletes it and everything in it.",
            url = service.url()
        );
        assert!(terminal.contains(&expected), "{terminal}");
    }
}

/// `box` holds the mac's workspace `repo` as a read-only copy and has none
/// of that name itself (agent-paper-cuts FR-022, AC-021; #197).
mod given_a_workspace_only_another_machine_has {
    use super::*;

    const DELETE: [&str; 3] = ["workspace", "delete", "repo"];

    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let (_, token) = service.add_machine("mac");
        let (_, box_token) = service.add_machine("box");
        let mac = Env::new();
        mac.ok(&["init"]);
        let share = "--share-workspaces";
        let url = service.url();
        mac.ok(&["sync", "connect", &url, "--token", &token, share]);
        mac.ok(&["sync", "now"]);
        let env = Env::new();
        env.ok(&["sync", "connect", &url, "--token", &box_token]);
        env.ok(&["sync", "now"]);
        (service, env)
    }

    /// The codes of the refusals `env` logged, oldest first.
    fn refused(env: &Env) -> Vec<String> {
        let store = Store::open(&env.data).unwrap();
        let mut stmt = store
            .connection()
            .prepare("SELECT code FROM refusals ORDER BY id")
            .unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    mod when_a_person_deletes_it_at_a_terminal {
        use super::*;

        fn act() -> (Env, TerminalRun) {
            let (_service, env) = setup();
            let run = run_at_terminal(&env, &env.repo, &DELETE, b"repo\n", Stdout::Terminal);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_another_machines() {
            assert_eq!(refused(&act().0), ["WORKSPACE_ON_OTHER_MACHINE"]);
        }

        // Pinned: it says where to delete it, and gives no command that does.
        #[test]
        fn then_the_refusal_says_the_user_deletes_it_on_that_machine() {
            assert_eq!(
                act().1.stderr.lines().next().unwrap(),
                "error: the workspace 'repo' belongs to mac; this machine holds only its read-only copy, so only the user can delete it, on mac: in their own terminal there, or in the Orc Notes app there under Settings › Workspaces"
            );
        }

        #[test]
        fn then_its_name_isnt_asked_for() {
            let run = act().1;
            assert!(
                !run.terminal.contains("Type the workspace's name"),
                "{run:?}"
            );
        }
    }

    #[test]
    fn when_an_agent_deletes_it_then_it_is_refused_as_human_only() {
        let (_service, env) = setup();
        env.run(&DELETE);
        assert_eq!(refused(&env), ["HUMAN_ONLY"]);
    }
}

/// Which machine a person is sent to when more than one could have the name
/// (review round 1 of #419, part B).
mod given_other_machines_that_have_or_had_a_workspace_named_repo {
    use super::*;

    /// What a person's `workspace delete repo` on `box` prints, with
    /// `others` the other machines by name, each with its `repo`'s name now
    /// when it was renamed.
    fn deleted_beside(others: &[(&str, Option<&str>)]) -> String {
        let service = SyncService::start();
        for (name, now) in others {
            let other = working(&service, name, None);
            if let Some(now) = now {
                rename(&other, now);
            }
        }
        let env = checkout(&service, "box", None);
        env.ok(&["sync", "now"]);
        deleted(&env)
    }

    #[test]
    fn when_the_first_by_name_only_had_it_then_the_refusal_names_the_one_that_has_it() {
        let refused = deleted_beside(&[("ana", Some("app")), ("mac", None)]);
        assert!(
            refused.starts_with("error: the workspace 'repo' belongs to mac; "),
            "{refused}"
        );
    }

    mod when_two_have_it {
        use super::*;

        fn act() -> String {
            deleted_beside(&[("ana", None), ("mac", None)])
        }

        #[test]
        fn then_the_refusal_names_both() {
            let refused = act();
            assert!(
                refused.starts_with("error: ana and mac each have a workspace named 'repo'; "),
                "{refused}"
            );
        }

        #[test]
        fn then_the_details_list_both() {
            let refused = act();
            assert!(
                refused.contains("\n  machine: ana\n  machines: ana, mac\n  workspace: repo\n"),
                "{refused}"
            );
        }
    }

    #[test]
    fn when_one_had_it_and_none_has_it_then_the_refusal_gives_its_name_now() {
        let refused = deleted_beside(&[("ana", Some("app"))]);
        assert!(
            refused
                .starts_with("error: the workspace 'repo' is now named 'app' and belongs to ana; "),
            "{refused}"
        );
    }

    #[test]
    fn when_two_had_it_and_none_has_it_then_the_refusal_gives_each_name_now() {
        let refused = deleted_beside(&[("ana", Some("app")), ("mac", Some("web"))]);
        assert!(
            refused.starts_with(
                "error: 'repo' is a former name of 'app' on ana and of 'web' on mac; "
            ),
            "{refused}"
        );
    }
}

/// `box` holds a copy of the mac, and one left from before the mac was
/// removed from the service and added again, which still has `repo`.
mod given_a_copy_left_from_a_machine_that_was_added_again {
    use super::*;

    const LEFT: &str = "0193a1b2-0000-7000-8000-0000000000ee";

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = working(&service, "mac", None);
        let env = checkout(&service, "box", None);
        env.ok(&["sync", "now"]);
        let left = orcnotes::copies::copy_dir(&env.data, LEFT);
        std::fs::create_dir_all(&left).unwrap();
        for file in std::fs::read_dir(copy_of(&env, "mac")).unwrap().flatten() {
            std::fs::copy(file.path(), left.join(file.file_name())).unwrap();
        }
        (service, mac, env)
    }

    #[test]
    fn when_a_person_deletes_a_workspace_both_copies_hold_then_the_refusal_names_the_listed_one() {
        let (_service, _mac, env) = setup();
        let refused = deleted(&env);
        assert!(
            refused.starts_with("error: the workspace 'repo' belongs to mac; "),
            "{refused}"
        );
    }

    #[test]
    fn when_the_machine_there_now_renamed_it_then_the_refusal_gives_its_name_there() {
        let (_service, mac, env) = setup();
        rename(&mac, "app");
        env.ok(&["sync", "now"]);
        assert!(copy_of(&env, LEFT).exists());

        let refused = deleted(&env);

        assert!(
            refused
                .starts_with("error: the workspace 'repo' is now named 'app' and belongs to mac; "),
            "{refused}"
        );
    }
}

/// `box` holds that left copy, and none yet of the mac that was added again
/// (review round 3 of #419).
mod given_a_left_copy_and_no_copy_yet_of_the_machine_there_now {
    use super::*;

    #[test]
    fn when_a_person_deletes_a_name_the_left_copy_holds_then_the_refusal_names_the_machine_there_now()
     {
        let service = SyncService::start();
        working(&service, "mac", None);
        let env = checkout(&service, "box", None);
        env.ok(&["sync", "now"]);
        let left = "0193a1b2-0000-7000-8000-0000000000ee";
        let left = orcnotes::copies::copy_dir(&env.data, left);
        std::fs::rename(copy_of(&env, "mac"), left).unwrap();

        let refused = deleted(&env);

        assert!(
            refused.contains(
                "; no copy of mac's work is here yet, and mac may have the workspace 'repo'\n"
            ),
            "{refused}"
        );
    }
}

/// `box` renamed its own `repo` to `app` (review round 2 of #419).
mod given_a_machine_whose_own_workspace_had_the_name {
    use super::*;

    #[test]
    fn when_a_person_deletes_the_name_another_machine_has_now_then_the_refusal_names_that_machine()
    {
        let service = SyncService::start();
        working(&service, "mac", None);
        let env = working(&service, "box", None);
        rename(&env, "app");

        let refused = deleted(&env);

        assert!(
            refused.starts_with("error: the workspace 'repo' belongs to mac; "),
            "{refused}"
        );
    }
}

/// `box` is rebuilding its copy of the mac, which may hold `repo`
/// (review round 1 of #419, part B).
mod given_another_machines_copy_being_rebuilt {
    use super::*;

    /// Also with ana, whose `repo` is named `app` now, when `ana` is set.
    fn setup(ana: bool) -> (SyncService, Env) {
        let service = SyncService::start();
        working(&service, "mac", None);
        if ana {
            rename(&working(&service, "ana", None), "app");
        }
        let env = checkout(&service, "box", None);
        env.ok(&["sync", "now"]);
        let marker = copy_of(&env, "mac").join(orcnotes::copies::REBUILDING);
        std::fs::write(marker, b"").unwrap();
        (service, env)
    }

    #[test]
    fn when_a_person_deletes_a_name_not_found_here_then_it_is_refused_as_busy() {
        let (_service, env) = setup(false);
        let refused = deleted(&env);
        assert!(refused.contains("\nREFUSED DATABASE_BUSY: "), "{refused}");
    }

    #[test]
    fn when_a_person_deletes_a_name_not_found_here_after_disconnecting_then_the_refusal_names_the_copy()
     {
        let (_service, env) = setup(false);
        env.ok(&["sync", "disconnect", "--reason", "Travelling."]);
        let refused = deleted(&env);
        assert!(
            refused.contains("; the copy of mac here is being rebuilt and may hold it"),
            "{refused}"
        );
    }

    #[test]
    fn when_a_person_deletes_a_name_a_third_machine_had_then_the_refusal_names_the_copy() {
        let (_service, env) = setup(true);
        let refused = deleted(&env);
        assert!(
            refused.starts_with("error: mac's copy here is being rebuilt; "),
            "{refused}"
        );
    }
}

/// A newer Orc Notes wrote `box`'s copy of the mac, which has `repo`, and
/// ana's `repo` is named `app` now (review round 2 of #419).
mod given_another_machines_copy_that_cant_be_opened {
    use super::*;

    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        working(&service, "mac", None);
        rename(&working(&service, "ana", None), "app");
        let env = checkout(&service, "box", None);
        env.ok(&["sync", "now"]);
        written_by_a_newer_version(&copy_of(&env, "mac"));
        (service, env)
    }

    #[test]
    fn when_a_person_deletes_a_name_a_third_machine_had_then_the_refusal_names_the_copy() {
        let (_service, env) = setup();
        let refused = deleted(&env);
        assert!(
            refused.contains(
                "; the copy of mac here couldn't be read and may hold the workspace 'repo': "
            ),
            "{refused}"
        );
    }

    #[test]
    fn when_a_person_deletes_a_name_a_third_machine_had_then_the_details_list_the_copys_machine() {
        let (_service, env) = setup();
        let dir = copy_of(&env, "mac");
        let refused = deleted(&env);
        let id = dir.file_name().unwrap().to_str().unwrap();
        assert!(
            refused.contains(&format!("\n  unread: {id}\n")),
            "{refused}"
        );
    }
}

/// Ana and the mac each have `repo`, and `box` is rebuilding its copy of
/// the mac (review round 3 of #419).
mod given_a_machine_that_has_the_name_beside_a_copy_being_rebuilt {
    use super::*;

    fn act() -> String {
        let service = SyncService::start();
        working(&service, "mac", None);
        working(&service, "ana", None);
        let env = checkout(&service, "box", None);
        env.ok(&["sync", "now"]);
        let marker = copy_of(&env, "mac").join(orcnotes::copies::REBUILDING);
        std::fs::write(marker, b"").unwrap();
        deleted(&env)
    }

    #[test]
    fn when_a_person_deletes_it_then_the_refusal_names_the_machine_that_has_it() {
        let refused = act();
        assert!(
            refused.starts_with("error: the workspace 'repo' belongs to ana; "),
            "{refused}"
        );
    }

    #[test]
    fn when_a_person_deletes_it_then_the_refusal_says_the_other_may_have_one_too() {
        let refused = act();
        assert!(
            refused.contains(
                "; the copy of mac here is being rebuilt and may hold a workspace 'repo' too\n"
            ),
            "{refused}"
        );
    }
}

/// `box` is rebuilding its copy of the mac, and a newer Orc Notes wrote its
/// copy of ana (review round 3 of #419).
mod given_a_copy_being_rebuilt_beside_one_that_cant_be_opened {
    use super::*;

    #[test]
    fn when_a_person_deletes_a_name_not_found_here_then_the_refusal_gives_that_name() {
        let service = SyncService::start();
        working(&service, "mac", None);
        working(&service, "ana", None);
        let env = checkout(&service, "box", None);
        env.ok(&["sync", "now"]);
        written_by_a_newer_version(&copy_of(&env, "ana"));
        let marker = copy_of(&env, "mac").join(orcnotes::copies::REBUILDING);
        std::fs::write(marker, b"").unwrap();

        let refused = deleted(&env);

        assert!(
            refused.contains(
                "; the copy of ana here couldn't be read and may hold the workspace 'repo': "
            ),
            "{refused}"
        );
    }
}

/// Makes the copy in `dir` one a newer Orc Notes wrote.
fn written_by_a_newer_version(dir: &std::path::Path) {
    rusqlite::Connection::open(dir.join("orcnotes.db"))
        .unwrap()
        .pragma_update(None, "user_version", 999)
        .unwrap();
}

/// What a person's `workspace delete repo` prints on `env`, outside any
/// checkout.
fn deleted(env: &Env) -> String {
    let delete = ["workspace", "delete", "repo"];
    run_at_terminal(env, &env.outside(), &delete, b"repo\n", Stdout::Terminal).stderr
}

/// Renames `env`'s `repo` to `now`, and sends it.
fn rename(env: &Env, now: &str) {
    env.write(&["workspace", "rename", now, "--reason", "Clearer."]);
    env.ok(&["sync", "now"]);
}

/// The folder of `env`'s copy of the machine `name`.
fn copy_of(env: &Env, name: &str) -> std::path::PathBuf {
    let held = orcnotes::holders::Holdings::read(&env.data).unwrap();
    let copy = held
        .copies
        .into_iter()
        .find(|copy| copy.machine.name == name);
    copy.unwrap().dir
}

mod given_a_machine_that_never_connected {
    use super::*;

    #[test]
    fn when_its_workspace_is_deleted_then_nothing_is_recorded_to_send() {
        let env = Env::with_session();
        delete(&env);
        assert!(outbox(&env).is_empty());
    }
}

mod given_a_machine_that_connects {
    use super::*;

    #[test]
    fn then_its_identity_is_recorded_under_the_service() {
        let (_service, env, _) = connected();
        let settings: Value =
            serde_json::from_str(&std::fs::read_to_string(env.data.join("sync.json")).unwrap())
                .unwrap();
        let machine = settings["connection"]["machine"]["id"].as_str().unwrap();
        let store = Store::open(&env.data).unwrap();
        let service: String = store
            .connection()
            .query_row(
                "SELECT value FROM sync_state WHERE key = 'identity:' || ?1",
                [machine],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            service,
            settings["connection"]["service"]["id"].as_str().unwrap()
        );
    }
}

mod given_a_friction_settlement_adding_a_large_global_instruction {
    use super::*;

    /// The settlement, with an instruction of about 300 KiB, is sent in
    /// parts, all naming the workspace; then the workspace is deleted.
    fn act() -> (SyncService, Env, String) {
        let (service, env, _) = connected();
        env.ack_pending("s1");
        env.write(&[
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
            env.write(&["friction", "add", "shell", "--key", KEY]);
        }
        let text = "Quote it. ".repeat(300 * 1024 / 10);
        env.in_process(&[
            "--session",
            "s1",
            "friction",
            "settle",
            KEY,
            "--outcome",
            "instruction",
            "--add-instruction",
            &text,
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        env.write(&["log", "add", "Sent the settlement."]);
        delete(&env);
        (service, env, text)
    }

    /// The parts naming no workspace now.
    fn parts(env: &Env) -> Vec<Row> {
        outbox(env)
            .into_iter()
            .filter(|row| row.kind == "operation.part" && row.workspace.is_none())
            .collect()
    }

    #[test]
    fn then_its_parts_are_rewritten_naming_no_workspace() {
        let (_service, env, _) = act();
        let parts = parts(&env);
        assert!(
            !parts.is_empty()
                && parts.iter().all(|part| part.envelope["workspace"].is_null()
                    && part.envelope["body"]["scrubbed"]["workspace"].is_string()),
            "{}",
            parts.len()
        );
    }

    #[test]
    fn then_its_parts_join_into_the_instructions_scrubbed_add() {
        let (_service, env, text) = act();
        let joined: String = parts(&env)
            .iter()
            .map(|part| part.envelope["body"]["text"].as_str().unwrap().to_owned())
            .collect();
        let whole: Value = serde_json::from_str(&joined).unwrap();
        assert_eq!(
            (
                whole["kind"].as_str(),
                whole["body"]["text"].as_str(),
                whole["workspace"].is_null()
            ),
            (Some("instructions.add"), Some(text.as_str()), true)
        );
    }
}

mod given_a_shared_workspace_on_a_machine_reaching_its_service {
    use super::*;

    #[test]
    fn when_it_is_deleted_then_the_delete_is_sent_and_says_so() {
        let (_service, env, _) = connected();
        let run = run_at_terminal(
            &env,
            &env.repo,
            &["workspace", "delete", "repo"],
            b"repo\n",
            Stdout::Terminal,
        );
        assert!(run.terminal.contains("Sync: sent."), "{run:?}");
    }
}

/// A connected machine whose identity has no record, as one connected
/// before identities were recorded.
fn without_identity() -> (SyncService, Env) {
    let (service, env, _) = connected();
    env.ack_pending("s1");
    env.sql("DELETE FROM sync_state WHERE key LIKE 'identity:%'");
    (service, env)
}

fn identities(env: &Env) -> i64 {
    let store = Store::open(&env.data).unwrap();
    store
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM sync_state WHERE key LIKE 'identity:%'",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

mod given_a_machine_whose_identity_has_no_record {
    use super::*;

    #[test]
    fn when_it_reads_then_it_records_none() {
        let (_service, env) = without_identity();
        env.ok(&["instructions", "list"]);
        assert_eq!(identities(&env), 0);
    }

    #[test]
    fn when_it_writes_without_sending_then_the_write_records_it() {
        let (_service, env) = without_identity();
        // A send failed just now, so the write skips the network.
        env.sql(&format!(
            "INSERT INTO sync_state (key, value) VALUES ('send_failed_at', '{}')",
            orcnotes_core::clock::now()
        ));
        env.write(&["log", "add", "Written without sending."]);
        assert_eq!(identities(&env), 1);
    }

    #[test]
    fn when_it_sends_without_writing_then_the_send_records_it() {
        let (_service, env) = without_identity();
        env.ok(&["sync", "now"]);
        assert_eq!(identities(&env), 1);
    }
}

mod given_a_machine_that_left_the_service_it_shared_its_workspace_with {
    use super::*;

    /// Connected and sharing `repo`; the admin removes it, a write learns
    /// so, and it disconnects, which leaves the service.
    fn left() -> (SyncService, Env) {
        let (service, env, _) = connected();
        env.ack_pending("s1");
        let settings: Value =
            serde_json::from_str(&std::fs::read_to_string(env.data.join("sync.json")).unwrap())
                .unwrap();
        service.remove(settings["connection"]["machine"]["id"].as_str().unwrap());
        env.run(&["--session", "s1", "log", "add", "Learns it was removed."]);
        env.ok(&["sync", "disconnect", "--reason", "Removed by the admin."]);
        (service, env)
    }

    #[test]
    fn when_its_workspace_is_deleted_then_it_says_that_service_keeps_it() {
        let (_service, env) = left();
        let run = run_at_terminal(
            &env,
            &env.repo,
            &["workspace", "delete", "repo"],
            b"repo\n",
            Stdout::Terminal,
        );
        assert!(
            run.terminal.contains(
                "This machine left the sync service it shared the workspace with, so that service and the machines still on it keep the workspace for good."
            ),
            "{run:?}"
        );
    }
}

mod given_a_large_global_instruction_the_service_stored_though_the_send_timed_out {
    use super::*;

    /// About 248 KiB, between what one delete can share and the limit,
    /// added in the session and sent; the machine then forgets it was sent,
    /// as after a send that timed out once the service had stored it.
    fn act() -> (SyncService, Env, String, orcnotes_core::Result<()>) {
        let (service, env, _) = connected();
        env.ack_pending("s1");
        let text = "a".repeat(247 * 1024);
        env.in_process(&[
            "--session",
            "s1",
            "instructions",
            "add",
            &text,
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        env.write(&["log", "add", "Sends the instruction."]);
        let op = outbox(&env)
            .into_iter()
            .find(|row| {
                row.kind == "instructions.add" && row.envelope["body"]["text"] == text.as_str()
            })
            .unwrap()
            .op;
        env.sql(&format!(
            "UPDATE sync_outbox SET sent_at = NULL, seq = NULL WHERE op = '{op}'"
        ));
        delete(&env);
        let run = env.run(&["--json", "sync", "now"]);
        let result = if run.code == 0 {
            Ok(())
        } else {
            Err(orcnotes_core::Error::new(
                orcnotes_core::ErrorCode::Storage,
                run.stdout.clone(),
            ))
        };
        (service, env, op, result)
    }

    #[test]
    fn when_the_workspace_is_deleted_then_the_next_send_succeeds() {
        let (_service, _env, _, result) = act();
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn when_the_workspace_is_deleted_then_the_service_holds_its_scrubbed_form() {
        let (service, env, op, _) = act();
        let _ = &service;
        let settings: Value =
            serde_json::from_str(&std::fs::read_to_string(env.data.join("sync.json")).unwrap())
                .unwrap();
        let url = orcnotes_sync_client::ServiceUrl::parse(
            settings["connection"]["service"]["url"].as_str().unwrap(),
        )
        .unwrap();
        let token = std::fs::read_to_string(env.data.join("sync-token")).unwrap();
        let client = orcnotes_sync_client::Client::new(&url, orcnotes_sync_client::INTERACTIVE);
        let relayed = client.catch_up(token.trim(), 0).unwrap().ops;
        let stored = relayed
            .iter()
            .find(|raw| raw["envelope"]["op"] == op.as_str())
            .unwrap();
        assert!(
            stored["envelope"]["body"]["scrubbed"].is_object(),
            "{}",
            stored["envelope"]["kind"]
        );
    }
}

mod given_a_workspace_shared_again_after_a_switch_of_service {
    use super::*;

    /// Connected to one service, a global instruction added in the session,
    /// then switched to a second service, sharing the workspace again; the
    /// workspace is deleted there and the delete sent (AC-010).
    fn act() -> (SyncService, SyncService, Env, String, support::Run) {
        let (first, env, _) = connected();
        env.ack_pending("s1");
        env.write(&[
            "instructions",
            "add",
            "Keep the build green",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        // It syncs before it pauses, so the service sends back what it
        // took, which a switch waits for (round 2 of #251's review, M-A).
        env.ok(&["sync", "now"]);
        env.ok(&[
            "sync",
            "disconnect",
            "--reason",
            "Moving to another service.",
        ]);
        let second = SyncService::start();
        let (_, token) = second.add_machine("mac");
        env.ok(&[
            "sync",
            "connect",
            &second.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        let gid = workspace_gid(&env);
        delete(&env);
        let run = env.run(&["--json", "sync", "now"]);
        (first, second, env, gid, run)
    }

    #[test]
    fn when_it_is_deleted_then_the_delete_reaches_the_new_service() {
        let (_first, _second, _env, _, run) = act();
        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn when_it_is_deleted_then_the_new_service_keeps_none_of_its_work() {
        let (_first, second, env, gid, _) = act();
        let token = std::fs::read_to_string(env.data.join("sync-token")).unwrap();
        let url = orcnotes_sync_client::ServiceUrl::parse(&second.url()).unwrap();
        let client = orcnotes_sync_client::Client::new(&url, orcnotes_sync_client::INTERACTIVE);
        let kinds: std::collections::BTreeSet<String> = client
            .catch_up(token.trim(), 0)
            .unwrap()
            .ops
            .into_iter()
            .filter(|raw| raw["envelope"]["workspace"] == gid.as_str())
            .map(|raw| raw["envelope"]["kind"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            kinds,
            ["operation.erased", "workspace.delete"]
                .into_iter()
                .map(str::to_owned)
                .collect()
        );
    }
}
