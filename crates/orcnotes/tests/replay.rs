//! Replaying a recorded stream (sync-service FR-015, AC-014, NFR-005): the
//! operations a connected machine records, replayed into an empty database
//! in order, reproduce its rows, versions, and events, apart from what only
//! the writing machine keeps: its checkout's path, when each row was
//! applied here, its skill acknowledgements, and its sync bookkeeping.

mod support;

// Deleting a workspace, which the history has, needs a terminal; and links
// are refused where workspaces are shared.
#[cfg(all(unix, not(feature = "sharing")))]
#[path = "replay/full_copy.rs"]
mod full_copy;
#[cfg(all(unix, not(feature = "sharing")))]
#[path = "replay/pages.rs"]
mod pages;

use orcnotes_core::Store;
use serde_json::Value;
use support::sync_service::SyncService;
use support::{Env, noted, noted_json};

/// The tables a replay must reproduce: every table but the machine's own.
fn replayed_tables(conn: &rusqlite::Connection) -> Vec<String> {
    let mut stmt = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table'
              AND name NOT IN ('sync_outbox', 'sync_state', 'skill_acks', 'sqlite_sequence',
                               'instruction_renumbers', 'received_machine_shares',
                               'refusals', 'session_check_prints', 'sync_applied',
                               'sync_undo')
              ORDER BY name",
        )
        .unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// The columns only the machine that applied a row keeps: its checkout,
/// when it applied each row or settled a checkpoint item, and when it
/// received a workspace.
const LOCAL_COLUMNS: &[&str] = &[
    "repo_root",
    "applied_at",
    "settled_applied_at",
    "received_at",
];

/// Every row of every replayed table, as text, without the local columns.
fn rows(conn: &rusqlite::Connection) -> Vec<(String, Vec<String>)> {
    let mut all = Vec::new();
    for table in replayed_tables(conn) {
        let columns: Vec<String> = conn
            .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<String>>>()
            .unwrap()
            .into_iter()
            .filter(|column| !LOCAL_COLUMNS.contains(&column.as_str()))
            .collect();
        let select = columns
            .iter()
            .map(|column| format!("quote(\"{column}\")"))
            .collect::<Vec<_>>()
            .join(" || '|' || ");
        let mut stmt = conn
            .prepare(&format!("SELECT {select} FROM \"{table}\" ORDER BY rowid"))
            .unwrap();
        let values: Vec<String> = stmt
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        all.push((table, values));
    }
    all
}

thread_local! {
    /// How many writes this thread's scenario committed.
    static WRITES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn wrote() {
    WRITES.with(|writes| writes.set(writes.get() + 1));
}

/// Runs a command with `--json`, requiring success, and counts it when it
/// writes: every command here but `sync`.
fn ok(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(
        run.code, 0,
        "orcnotes {all:?} failed: {}{}",
        run.stdout, run.stderr
    );
    if args.first() != Some(&"sync") {
        wrote();
    }
    run.json()
}

/// A connected machine's day of work, touching every kind of write. It
/// names entries, fog, and instructions by the IDs each command gives,
/// since a connected machine numbers them in its slot.
fn work(env: &Env) {
    let s1 = |args: &[&str]| {
        let mut all = vec!["--session", "s1"];
        all.extend_from_slice(args);
        ok(env, &all)
    };
    let id = |value: Value, key: &str| value["data"][key]["id"].as_str().unwrap().to_owned();
    ok(env, &["init"]);
    ok(
        env,
        &["machine", "add", "buildbox", "--reason", "The build box."],
    );
    let started = ok(env, &["session", "start", "s1", "--harness", "claude-code"]);
    let start_instruction = started["instructions"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    s1(&[
        "instructions",
        "ack",
        &start_instruction,
        "--note",
        "Read it.",
    ]);
    s1(&["checkpoint", "run"]);
    s1(&["checkpoint", "settle", "c1.1", "--outcome", "none"]);
    s1(&["session", "check", "--missing", &start_instruction]);
    s1(&[
        "workspace",
        "set",
        "--idle-after",
        "3d",
        "--drift-after",
        "5",
        // The day makes more writes than the default context check allows
        // without a resume, so it raises the thresholds, as a user would.
        "--context-check-every",
        "500",
        "--context-check-after",
        "1d",
        "--user-said",
        "Five, and check every 500 writes or each day.",
    ]);
    // `workspace.set` body version 3, with the deadline warning
    // (wake-triggers-deadlines FR-032).
    s1(&[
        "workspace",
        "set",
        "--deadline-warning",
        "1d",
        "--user-said",
        "Warn me a day before a deadline.",
    ]);
    let added = id(
        s1(&[
            "instructions",
            "add",
            "Say what you did.",
            "--layer",
            "workspace",
            "--cadence",
            "every:100",
        ]),
        "instruction",
    );
    s1(&[
        "instructions",
        "edit",
        &added,
        "--text",
        "Say what you did, briefly.",
    ]);
    // A global instruction, changed from inside the checkout: its
    // operations name no workspace, and replay finds the session's.
    let global = id(
        s1(&[
            "instructions",
            "add",
            "Tidy up.",
            "--layer",
            "global",
            "--cadence",
            "every:50",
        ]),
        "instruction",
    );
    s1(&["instructions", "edit", &global, "--text", "Tidy up after."]);
    s1(&["instructions", "remove", &global, "--reason", "Not needed."]);
    s1(&["workflow", "create", "review"]);
    s1(&[
        "workflow", "status", "add", "review", "shipped", "--group", "done",
    ]);
    s1(&[
        "workflow",
        "transition",
        "add",
        "review",
        "--from",
        "any",
        "--to",
        "shipped",
    ]);
    s1(&[
        "workflow", "status", "add", "review", "open", "--group", "todo",
    ]);
    s1(&[
        "workflow", "status", "add", "review", "parked", "--group", "waiting",
    ]);
    s1(&[
        "workflow",
        "transition",
        "add",
        "review",
        "--from",
        "open",
        "--to",
        "parked",
    ]);
    s1(&[
        "workflow",
        "transition",
        "set",
        "review",
        "--from",
        "open",
        "--to",
        "parked",
        "--requires-reason",
    ]);
    s1(&["workflow", "status", "rename", "review", "parked", "held"]);
    s1(&[
        "workflow",
        "status",
        "set",
        "review",
        "held",
        "--position",
        "1",
    ]);
    s1(&["workflow", "rename", "review", "reviews"]);
    let build = id(
        s1(&[
            "entry",
            "add",
            "Build it",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--body",
            "First.\n",
            "--next-step",
            "Start.",
            "--next-by",
            "agent",
        ]),
        "entry",
    );
    let child = id(
        s1(&[
            "entry",
            "add",
            "Child",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--part-of",
            &build,
            "--next-step",
            "Wait.",
            "--next-by",
            "subagent",
            "--runs-on",
            "buildbox",
            // `entry.add` body version 2 (wake-triggers-deadlines FR-032).
            "--deadline",
            "5d",
        ]),
        "entry",
    );
    let ask = id(
        s1(&[
            "entry",
            "add",
            "Ask",
            "--workflow",
            "question",
            "--status",
            "open",
            "--next-step",
            "Ask it.",
            "--next-by",
            "agent",
        ]),
        "entry",
    );
    s1(&[
        "entry",
        "edit",
        &build,
        "--title",
        "Build it well",
        "--append",
        "More.\n",
    ]);
    s1(&["entry", "edit", &build, "--body", "All of it, rewritten.\n"]);
    s1(&[
        "entry",
        "status",
        &build,
        "doing",
        "--next-step",
        "Keep going.",
        "--next-by",
        "agent",
    ]);
    s1(&[
        "entry",
        "next",
        &child,
        "--next-step",
        "Build on Linux.",
        "--next-by",
        "subagent",
        "--runs-on",
        "buildbox",
        "--revisit",
        "3d",
        "--reason",
        "Waits on the account.",
    ]);
    s1(&["entry", "touch", &child, "--note", "Still waiting."]);
    s1(&[
        "entry",
        "checklist",
        "add",
        &child,
        "Build it",
        "Test it",
        "Ship it",
    ]);
    s1(&[
        "entry",
        "checklist",
        "tick",
        &child,
        "1",
        "--evidence",
        "Built on Linux.",
    ]);
    s1(&[
        "entry",
        "checklist",
        "waive",
        &child,
        "2",
        "3",
        "--reason",
        "Covered by CI.",
    ]);
    // `entry.deadline`: a move with its reason, then a clear
    // (wake-triggers-deadlines FR-032).
    s1(&[
        "entry",
        "deadline",
        "set",
        &child,
        "7d",
        "--reason",
        "The launch moved.",
    ]);
    s1(&[
        "entry",
        "deadline",
        "clear",
        &child,
        "--reason",
        "No date any more.",
    ]);
    s1(&[
        "entry",
        "link",
        &child,
        "--blocked-by",
        &ask,
        "--reason",
        "Needs the answer.",
    ]);
    s1(&[
        "entry",
        "unlink",
        &child,
        "--blocked-by",
        &ask,
        "--reason",
        "Not needed.",
    ]);
    s1(&[
        "entry",
        "human-note",
        "set",
        &ask,
        "--text",
        &noted("Pick one."),
    ]);
    s1(&[
        "entry",
        "status",
        &ask,
        "asked",
        "--human-note",
        &noted("Pick one, A or B."),
        "--next-step",
        "Wait for the user.",
        "--next-by",
        "human",
    ]);
    s1(&[
        "entry",
        "status",
        &ask,
        "answered",
        "--reason",
        "They picked A.",
    ]);
    let unclear = id(
        s1(&["fog", "add", "Unclear scope", "--entry", &build]),
        "fog_item",
    );
    let another = id(s1(&["fog", "add", "Another"]), "fog_item");
    s1(&[
        "fog",
        "edit",
        &unclear,
        "--title",
        "Unclear scope of the build",
    ]);
    s1(&["fog", "dismiss", &another, "--reason", "Not real."]);
    let promoted = id(
        s1(&[
            "fog",
            "promote",
            &unclear,
            "--workflow",
            "check",
            "--status",
            "todo",
            "--next-step",
            "Check it.",
            "--next-by",
            "agent",
        ]),
        "entry",
    );
    s1(&["log", "add", "Decided to build it.", "--entry", &build]);
    // A line that gives its entry a new next step: `log.add` body version 2
    // (agent-friction FR-006, AC-011).
    s1(&[
        "log",
        "add",
        "Building it now.",
        "--entry",
        &build,
        "--next-step",
        "Build it today.",
        "--next-by",
        "agent",
        "--runs-on",
        "buildbox",
    ]);
    s1(&[
        "log",
        "add",
        "Will check later.",
        "--follow-up",
        "Check later",
        "--follow-up-next",
        "Check.",
        "--follow-up-by",
        "agent",
        "--follow-up-workflow",
        "check",
        "--follow-up-status",
        "todo",
    ]);
    s1(&[
        "friction",
        "add",
        "error",
        "--key",
        "flaky-test",
        "--note",
        "Failed once.",
    ]);
    s1(&[
        "friction",
        "policy",
        "set",
        "error",
        "surface",
        "--scope",
        "workspace",
        "--user-said",
        "Tell me.",
    ]);
    s1(&[
        "friction",
        "policy",
        "clear",
        "error",
        "--scope",
        "workspace",
        "--user-said",
        "Never mind.",
    ]);
    s1(&[
        "entry",
        "workflow",
        &promoted,
        "work",
        "--status",
        "todo",
        "--next-step",
        "Do it.",
        "--next-by",
        "agent",
    ]);
    let announce = id(
        s1(&[
            "entry",
            "add",
            "Announce it",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Write it.",
            "--next-by",
            "agent",
        ]),
        "entry",
    );
    // Parked until the build finishes, which it doesn't that day.
    s1(&[
        "entry",
        "next",
        &announce,
        "--next-step",
        "Send it once it's built.",
        "--next-by",
        "agent",
        "--wake-on",
        &build,
        "--reason",
        "Waits on the build.",
    ]);
    let s2_started = ok(env, &["session", "start", "s2", "--harness", "codex"]);
    let s2 = |args: &[&str]| {
        let mut all = vec!["--session", "s2"];
        all.extend_from_slice(args);
        ok(env, &all)
    };
    for pending in s2_started["instructions"].as_array().unwrap() {
        s2(&["instructions", "ack", pending["id"].as_str().unwrap()]);
    }
    s2(&["checkpoint", "run"]);
    s2(&[
        "checkpoint",
        "settle",
        "c1.1",
        "--outcome",
        "none",
        "--note",
        "Nothing got in the way.",
    ]);
    let handed = id(s1(&["fog", "add", "Which machine builds it?"]), "fog_item");
    s1(&[
        "fog",
        "move",
        &handed,
        "--to-session",
        "s2",
        "--reason",
        "It goes on in s2.",
    ]);
    s2(&["fog", "dismiss", &handed, "--reason", "The build box."]);
    // A friction item settled recording its friction in the same command:
    // `checkpoint.settle` body version 2 (agent-friction FR-002, AC-011).
    s2(&["checkpoint", "run"]);
    s2(&[
        "checkpoint",
        "settle",
        "c2.1",
        "--outcome",
        "recorded",
        "--friction-kind",
        "shell",
        "--friction-key",
        "shell:quote",
        "--friction-note",
        "Quoted a backtick.",
    ]);
    s2(&[
        "entry",
        "move",
        &child,
        "--to-session",
        "s2",
        "--reason",
        "Taking it over.",
    ]);
    s2(&[
        "entry",
        "status",
        &child,
        "dropped",
        "--reason",
        "Not needed now.",
    ]);
    s2(&["entry", "delete", &child, "--reason", "Tidy."]);
    s2(&["entry", "restore", &child, "--reason", "Needed after all."]);
    s2(&[
        "entry",
        "reopen",
        &child,
        "--reason",
        "Needed again.",
        "--next-step",
        "Pick it up.",
        "--next-by",
        "agent",
    ]);
    s2(&[
        "entry",
        "status",
        &child,
        "dropped",
        "--reason",
        "Not needed after all.",
    ]);
    s1(&[
        "workflow",
        "move-entries",
        "--from",
        "check:todo",
        "--to",
        "work:todo",
        "--reason",
        "One workflow.",
    ]);
    s1(&[
        "workflow", "status", "merge", "reviews", "held", "--into", "open", "--reason", "Simpler.",
    ]);
    s1(&[
        "workflow",
        "transition",
        "add",
        "reviews",
        "--from",
        "open",
        "--to",
        "shipped",
    ]);
    s1(&[
        "workflow",
        "transition",
        "remove",
        "reviews",
        "--from",
        "open",
        "--to",
        "shipped",
    ]);
    s1(&[
        "entry",
        "status",
        &build,
        "waiting",
        "--next-step",
        "Wait for the build.",
        "--next-by",
        "agent",
    ]);
    s1(&[
        "workflow",
        "status",
        "set",
        "work",
        "waiting",
        "--needs-human",
        "--human-notes",
        &write_notes(
            env,
            &noted_json(&format!("{{\"{build}\": \"Look at the build.\"}}")),
        ),
    ]);
    s1(&[
        "workflow",
        "status",
        "set",
        "work",
        "doing",
        "--check-within",
        "2d",
    ]);
    s1(&["workflow", "delete", "reviews"]);
    s1(&[
        "instructions",
        "remove",
        &added,
        "--reason",
        "Done with it.",
    ]);
    s1(&[
        "retro",
        "record",
        "--summary",
        "The checklist caught a skipped test.",
        "--entry",
        &build,
        "--issue",
        "https://github.com/o/r/issues/1",
    ]);
    close(env, "s2");
    ok(
        env,
        &["session", "reopen", "s2", "--reason", "One more thing."],
    );
    // The reopen makes the start instruction pending again; the next write
    // carries it out with --for.
    let last = id(
        s2(&[
            "--for",
            &start_instruction,
            "entry",
            "add",
            "Last",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Do.",
            "--next-by",
            "agent",
        ]),
        "entry",
    );
    s2(&[
        "entry",
        "status",
        &last,
        "dropped",
        "--reason",
        "Not needed.",
    ]);
    close(env, "s2");
    ok(
        env,
        &[
            "session",
            "delete",
            "s2",
            "--user-said",
            "Yes, delete it.",
            "--reason",
            "Done.",
        ],
    );
    ok(env, &["session", "restore", "s2", "--reason", "Keep it."]);
    ok(
        env,
        &["session", "resume", "s1", "--harness", "claude-code"],
    );
}

/// Closes `session` as an agent does: the first close, refused over its
/// close instructions, stores them pending; acknowledging each lets the
/// second close through.
fn close(env: &Env, session: &str) {
    let refused = env.json(&["session", "close", session]);
    if refused["ok"] == true {
        return;
    }
    assert_eq!(
        refused["error"]["code"], "INSTRUCTIONS_PENDING",
        "{refused}"
    );
    // The refused close commits the close instructions it found pending.
    wrote();
    for instruction in refused["error"]["details"]["instructions"]
        .as_array()
        .unwrap()
    {
        ok(
            env,
            &[
                "--session",
                session,
                "instructions",
                "ack",
                instruction["id"].as_str().unwrap(),
            ],
        );
    }
    ok(env, &["session", "close", session]);
}

/// Writes `notes` to a file in the environment and returns its path.
fn write_notes(env: &Env, notes: &str) -> String {
    let path = env.root.path().join("notes.json");
    std::fs::write(&path, notes).unwrap();
    path.display().to_string()
}

/// A connected machine that did a day of work, and the operations it
/// recorded.
fn recorded() -> (
    SyncService,
    Env,
    Vec<orcnotes_core::sync::operation::Envelope>,
    usize,
) {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let mut env = Env::new();
    env.settle_first_checkpoints = false;
    env.fill_next_steps = false;
    ok(
        &env,
        &["sync", "connect", &service.url(), "--token", &token],
    );
    work(&env);
    let mut store = Store::open(&env.data).unwrap();
    let operations = store.read(orcnotes::operations::outbox).unwrap();
    let writes = WRITES.with(std::cell::Cell::get);
    (service, env, operations, writes)
}

/// Replays `operations` into an empty database, in order.
fn replayed(
    operations: &[orcnotes_core::sync::operation::Envelope],
) -> (tempfile::TempDir, Result<(), String>) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    for (index, operation) in operations.iter().enumerate() {
        let (back, result) =
            orcnotes::operations::replay(store, operation, "2026-12-01T12:00:00.000Z");
        store = back;
        if let Err(error) = result {
            return (
                dir,
                Err(format!(
                    "operation {index} ({}): {error}",
                    operation.operation.kind()
                )),
            );
        }
    }
    (dir, Ok(()))
}

mod given_a_stream_a_connected_machine_recorded {
    use super::*;

    mod when_it_is_replayed_into_an_empty_database {
        use super::*;

        fn act() -> (Env, tempfile::TempDir, Result<(), String>) {
            let (_service, env, operations, _) = recorded();
            let (dir, result) = replayed(&operations);
            (env, dir, result)
        }

        #[test]
        fn then_every_operation_applies() {
            let (_env, _dir, result) = act();
            assert_eq!(result, Ok(()));
        }

        #[test]
        fn then_its_rows_versions_and_events_are_the_writers() {
            let (env, dir, _) = act();
            let writer = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
            let replay = rusqlite::Connection::open(dir.path().join("orcnotes.db")).unwrap();
            let (writer, replay) = (rows(&writer), rows(&replay));
            let differing: Vec<&String> = writer
                .iter()
                .zip(&replay)
                .filter(|(a, b)| a != b)
                .map(|((table, _), _)| table)
                .collect();
            assert!(differing.is_empty(), "differing tables: {differing:?}");
        }
    }

    #[test]
    fn then_it_records_exactly_one_operation_per_write() {
        let (_service, _env, operations, writes) = recorded();
        // A write that sets a workspace's location also records its
        // `workspace.locate` (workspace-locations FR-003), which isn't the
        // write's own operation.
        let own = operations
            .iter()
            .filter(|operation| operation.operation.kind() != "workspace.locate")
            .count();
        assert_eq!(own, writes);
    }

    #[test]
    fn then_it_records_at_least_40_kinds_of_write() {
        let (_service, _env, operations, _) = recorded();
        let kinds: std::collections::BTreeSet<String> = operations
            .iter()
            .map(|operation| operation.operation.kind())
            .collect();
        assert!(kinds.len() >= 40, "{kinds:?}");
    }
}

/// A machine offline for a day catches up in seconds (sync-service AC-015,
/// NFR-004): a second machine, connected to the service the first sent its
/// day of work to, fetches and applies all of it into its copy of the first.
mod given_a_day_of_work_a_machine_sent {
    use super::*;

    /// The writer, the second machine, the time its catch-up took, and what
    /// the catch-up did.
    fn act() -> (
        Env,
        Env,
        String,
        std::time::Duration,
        orcnotes::copies::CaughtUp,
    ) {
        let (service, writer, _, _) = recorded();
        let writer_id: String = serde_json::from_str::<Value>(
            &std::fs::read_to_string(writer.data.join("sync.json")).unwrap(),
        )
        .unwrap()["connection"]["machine"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let (_, token) = service.add_machine("box");
        let other = Env::new();
        ok(&other, &["init"]);
        ok(
            &other,
            &[
                "sync",
                "connect",
                &service.url(),
                "--token",
                &token,
                "--share-workspaces",
            ],
        );
        let files = orcnotes_core::sync::settings::Files::in_dir(&other.data);
        let start = std::time::Instant::now();
        let caught = orcnotes::copies::catch_up(&files, orcnotes_sync_client::INTERACTIVE).unwrap();
        (writer, other, writer_id, start.elapsed(), caught)
    }

    #[test]
    fn when_another_machine_catches_up_then_it_takes_seconds() {
        let (_, _, _, took, _) = act();
        assert!(took < std::time::Duration::from_secs(10), "{took:?}");
    }

    #[test]
    fn when_another_machine_catches_up_then_no_copy_stops() {
        let (_, _, _, _, caught) = act();
        assert_eq!(caught.stopped, Vec::new());
    }

    #[test]
    fn when_another_machine_catches_up_then_its_copy_is_the_writers() {
        let (writer, other, writer_id, _, _) = act();
        let copy = orcnotes::copies::copy_dir(&other.data, &writer_id);
        let writer = rusqlite::Connection::open(writer.data.join("orcnotes.db")).unwrap();
        let copy = rusqlite::Connection::open(copy.join("orcnotes.db")).unwrap();
        let (writer, copy) = (rows(&writer), rows(&copy));
        let differing: Vec<&String> = writer
            .iter()
            .zip(&copy)
            .filter(|(a, b)| a != b)
            .map(|((table, _), _)| table)
            .collect();
        assert!(differing.is_empty(), "differing tables: {differing:?}");
    }
}

/// A machine that did part of its work before it connected: its workspace,
/// a session, and an entry with its versions, log line, and checklist.
fn recorded_after_sharing() -> (
    SyncService,
    Env,
    Vec<orcnotes_core::sync::operation::Envelope>,
) {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let mut env = Env::new();
    env.settle_first_checkpoints = false;
    env.fill_next_steps = false;
    ok(&env, &["init"]);
    let started = ok(
        &env,
        &["session", "start", "s1", "--harness", "claude-code"],
    );
    let start = started["instructions"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(&env, &["--session", "s1", "instructions", "ack", &start]);
    ok(&env, &["--session", "s1", "checkpoint", "run"]);
    ok(
        &env,
        &[
            "--session",
            "s1",
            "checkpoint",
            "settle",
            "c1.1",
            "--outcome",
            "none",
        ],
    );
    ok(
        &env,
        &[
            "--session",
            "s1",
            "entry",
            "add",
            "Before",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Start.",
            "--next-by",
            "agent",
        ],
    );
    ok(
        &env,
        &[
            "--session",
            "s1",
            "log",
            "add",
            "Started before connecting.",
            "--entry",
            "e1",
        ],
    );
    ok(
        &env,
        &[
            "--session",
            "s1",
            "entry",
            "checklist",
            "add",
            "e1",
            "Checked before connecting",
        ],
    );
    ok(
        &env,
        &[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ],
    );
    ok(
        &env,
        &[
            "--session",
            "s1",
            "entry",
            "status",
            "e1",
            "doing",
            "--next-step",
            "Go on.",
            "--next-by",
            "agent",
        ],
    );
    ok(
        &env,
        &[
            "--session",
            "s1",
            "entry",
            "add",
            "After",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Start.",
            "--next-by",
            "agent",
        ],
    );
    let mut store = Store::open(&env.data).unwrap();
    let operations = store.read(orcnotes::operations::outbox).unwrap();
    (service, env, operations)
}

mod given_a_workspace_with_work_from_before_its_machine_connected {
    use super::*;

    mod when_its_stream_is_replayed_into_an_empty_database {
        use super::*;

        fn act() -> (Env, tempfile::TempDir, Result<(), String>) {
            let (_service, env, operations) = recorded_after_sharing();
            let (dir, result) = replayed(&operations);
            (env, dir, result)
        }

        #[test]
        fn then_every_operation_applies() {
            assert_eq!(act().2, Ok(()));
        }

        #[test]
        fn then_its_rows_versions_and_events_are_the_writers() {
            let (env, dir, _) = act();
            let writer = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
            let replay = rusqlite::Connection::open(dir.path().join("orcnotes.db")).unwrap();
            let (writer, replay) = (rows(&writer), rows(&replay));
            let differing: Vec<&String> = writer
                .iter()
                .zip(&replay)
                .filter(|(a, b)| a != b)
                .map(|((table, _), _)| table)
                .collect();
            assert!(differing.is_empty(), "differing tables: {differing:?}");
        }
    }

    #[test]
    fn when_its_snapshot_is_from_a_newer_schema_then_replaying_it_is_refused() {
        let (_service, _env, mut operations) = recorded_after_sharing();
        operations[0].schema += 1;

        let (_dir, replayed) = replayed(&operations[..1]);

        assert!(
            replayed
                .as_ref()
                .is_err_and(|why| why.contains("can't be applied at schema")),
            "{replayed:?}"
        );
    }

    #[test]
    fn when_its_snapshot_is_from_a_schema_with_no_step_then_replaying_it_is_refused() {
        let (_service, _env, mut operations) = recorded_after_sharing();
        operations[0].schema = 6;

        let (_dir, replayed) = replayed(&operations[..1]);

        assert!(
            replayed
                .as_ref()
                .is_err_and(|why| why.contains("can't be applied at schema")),
            "{replayed:?}"
        );
    }

    #[test]
    fn when_it_connects_then_its_first_operation_is_the_workspaces_snapshot() {
        let (_service, _env, operations) = recorded_after_sharing();
        assert_eq!(operations[0].operation.kind(), "workspace.snapshot");
    }
}

mod given_an_operation_naming_a_status_renamed_since {
    use super::*;

    #[test]
    fn when_it_is_turned_back_into_a_command_then_it_names_the_status_as_it_is_called_now() {
        let (_service, _env, operations, _) = recorded();
        let (dir, _) = replayed(&operations);
        let store = Store::open(dir.path()).unwrap();
        let moved = operations
            .iter()
            .find(|operation| operation.operation.kind() == "entry.status")
            .unwrap();
        let orcnotes_core::sync::operation::Operation::EntryStatus(body) = &moved.operation else {
            unreachable!("found by its kind");
        };
        store
            .connection()
            .execute(
                "UPDATE statuses SET name = 'renamed-elsewhere' WHERE gid = ?1",
                [&body.args.status.gid],
            )
            .unwrap();

        let workspace: i64 = store
            .connection()
            .query_row(
                "SELECT id FROM workspaces WHERE gid = ?1",
                [moved.workspace.as_deref().unwrap()],
                |row| row.get(0),
            )
            .unwrap();

        let replayed = orcnotes::operations::map::command_of(
            store.connection(),
            &moved.operation,
            Some(workspace),
        )
        .unwrap()
        .unwrap();

        let orcnotes::cli::Command::Entry(orcnotes::cli::EntryCommand::Status { status, .. }) =
            replayed.command
        else {
            unreachable!("an entry.status operation is an entry status command");
        };
        assert_eq!(status, "renamed-elsewhere");
    }
}

mod given_an_operation_naming_an_entry_of_its_workspace {
    use super::*;

    /// The replayed database, an `entry.edit` operation, and a second
    /// workspace there, `elsewhere`, with entries of the same numbers.
    fn setup() -> (
        tempfile::TempDir,
        orcnotes_core::sync::operation::Envelope,
        i64,
    ) {
        let (_service, _env, operations, _) = recorded();
        let (dir, _) = replayed(&operations);
        let edit = operations
            .iter()
            .find(|operation| operation.operation.kind() == "entry.edit")
            .unwrap()
            .clone();
        let mut store = Store::open(dir.path()).unwrap();
        let elsewhere = store
            .write(|tx| {
                orcnotes_core::workspace::init(
                    tx,
                    &orcnotes_core::detect::Locator::Named("elsewhere".to_owned()),
                    None,
                    &orcnotes_core::workspace::InitSource::Empty,
                )
            })
            .unwrap();
        (dir, edit, elsewhere.id)
    }

    #[test]
    fn when_it_is_turned_back_into_a_command_in_another_workspace_then_it_is_refused() {
        let (dir, edit, elsewhere) = setup();
        let store = Store::open(dir.path()).unwrap();

        let refused = orcnotes::operations::map::command_of(
            store.connection(),
            &edit.operation,
            Some(elsewhere),
        )
        .err()
        .unwrap();

        assert!(
            refused
                .message
                .contains("isn't in the operation's workspace"),
            "{}",
            refused.message
        );
    }
}

/// The schema 7 `workspace.snapshot` committed before schema 8
/// (workspace-rename FR-016; `tests/fixtures/README.md`).
fn schema_7_snapshot() -> orcnotes_core::sync::operation::Envelope {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/workspace-snapshot-schema-7.json"),
    )
    .unwrap();
    orcnotes_core::sync::operation::Envelope::from_json(&text).unwrap()
}

mod given_a_snapshot_a_schema_7_build_recorded {
    use super::*;

    mod when_it_is_replayed_into_an_empty_database_at_this_schema {
        use super::*;

        fn act() -> (tempfile::TempDir, Result<(), String>) {
            let snapshot = schema_7_snapshot();
            assert_eq!(snapshot.schema, 7);
            replayed(&[snapshot])
        }

        #[test]
        fn then_it_applies() {
            assert_eq!(act().1, Ok(()));
        }

        #[test]
        fn then_its_workspace_is_there_with_its_name() {
            let (dir, _) = act();
            let conn = rusqlite::Connection::open(dir.path().join("orcnotes.db")).unwrap();
            let name: String = conn
                .query_row("SELECT name FROM workspaces", [], |row| row.get(0))
                .unwrap();
            assert_eq!(name, "repo");
        }

        #[test]
        fn then_it_has_no_renames() {
            let (dir, _) = act();
            let conn = rusqlite::Connection::open(dir.path().join("orcnotes.db")).unwrap();
            let renames: i64 = conn
                .query_row("SELECT COUNT(*) FROM workspace_renames", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(renames, 0);
        }

        #[test]
        fn then_its_entries_are_there() {
            let (dir, _) = act();
            let conn = rusqlite::Connection::open(dir.path().join("orcnotes.db")).unwrap();
            let entries: i64 = conn
                .query_row("SELECT COUNT(*) FROM entries", [], |row| row.get(0))
                .unwrap();
            assert!(entries > 0);
        }
    }
}

fn schema_8_fixture(name: &str) -> orcnotes_core::sync::operation::Envelope {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap();
    orcnotes_core::sync::operation::Envelope::from_json(&text).unwrap()
}

/// A schema 8 build's snapshot on a schema 9 machine (sync-service phase 5,
/// FR-033, AC-030).
mod given_a_snapshot_a_schema_8_build_recorded {
    use super::*;

    fn act() -> (tempfile::TempDir, Result<(), String>) {
        let snapshot = schema_8_fixture("workspace-snapshot-schema-8.json");
        assert_eq!(snapshot.schema, 8);
        replayed(&[snapshot])
    }

    #[test]
    fn when_it_is_replayed_into_an_empty_database_at_this_schema_then_it_applies() {
        assert_eq!(act().1, Ok(()));
    }

    #[test]
    fn when_it_is_replayed_then_its_workspace_instructions_have_no_machine_scope() {
        let (dir, _) = act();
        let conn = rusqlite::Connection::open(dir.path().join("orcnotes.db")).unwrap();
        let scoped: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM instructions WHERE scope_machine IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(scoped, 0);
    }
}

/// A schema 8 build's machine share, applied into its copy on a schema 9
/// machine (sync-service phase 5, FR-033, AC-030).
mod given_a_machine_share_a_schema_8_build_recorded {
    use super::*;

    const MAC: &str = "0193a1b2-0000-7000-8000-0000000000a8";

    fn act() -> (Env, orcnotes::copies::Applied) {
        let env = Env::new();
        let mut share = schema_8_fixture("machine-snapshot-schema-8.json");
        assert_eq!(share.schema, 8);
        share.machine = MAC.to_owned();
        let applied = orcnotes::copies::apply(
            &env.data,
            "0193a1b2-0000-7000-8000-0000000000b9",
            &[orcnotes::copies::Relayed {
                seq: 1,
                received_at: "2026-12-04T12:00:00.000Z".to_owned(),
                envelope: share,
            }],
        )
        .unwrap();
        (env, applied)
    }

    #[test]
    fn when_its_copy_applies_it_then_nothing_stops() {
        let (_env, applied) = act();
        assert_eq!(applied.stopped, Vec::new());
    }

    #[test]
    fn when_its_copy_applies_it_then_its_instructions_are_there() {
        let (env, _) = act();
        let conn = rusqlite::Connection::open(
            orcnotes::copies::copy_dir(&env.data, MAC).join("orcnotes.db"),
        )
        .unwrap();
        let mut stmt = conn
            .prepare("SELECT text FROM instructions WHERE layer != 'workspace' ORDER BY text")
            .unwrap();
        let texts: Vec<String> = stmt
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            texts,
            ["Read the plan first.", "Run the linter before pushing."]
        );
    }
}
