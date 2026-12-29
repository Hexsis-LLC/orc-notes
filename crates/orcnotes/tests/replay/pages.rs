//! Catching up a page at a time leaves what applying one operation at a
//! time leaves (sync-service FR-018, NFR-004): the same rows, in the same
//! order, in this machine's own database and in every copy, and the same
//! notices, on a history of every kind of operation the CLI records from
//! five machines, wherever a page ends and wherever the process is killed.

use super::{ok, work};
use crate::support::linked::{SAID, connect, go_offline, go_online, link, working};
use crate::support::sync_service::SyncService;
use crate::support::terminal::{Stdout, run_at_terminal};
use crate::support::{Env, full_copy, noted};
use orcnotes::copies::{self, ENDED_IN_A_TEST, Page};
use orcnotes_core::sync::settings::Files;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

/// What five machines did, as the service relays it, and the machine `box`
/// as it was before any of it reached it.
struct History {
    /// Kept running, for the runs that sync with it.
    service: SyncService,
    receiver: Env,
    receiver_id: String,
    relayed: Vec<Value>,
}

/// The one history the tests here read, made once, since none changes it: a
/// receiver works on a copy of `receiver`'s data folder.
fn history() -> &'static History {
    static HISTORY: OnceLock<History> = OnceLock::new();
    HISTORY.get_or_init(record)
}

/// What the machines of the history hold once each has done its part, still
/// connected.
pub struct Made {
    pub service: SyncService,
    receiver: Env,
    pub mac: Env,
    pub pc: Env,
    pub omarchy: Env,
}

pub fn id_of(env: &Env) -> String {
    let files = Files::in_dir(&env.data);
    files.connection().unwrap().unwrap().machine.id
}

/// `box` has a workspace of its own. Then `mac` does a day of work with
/// every kind of write, `pc` links its workspace to the mac's and adopts an
/// entry from it, each of them reads the other's global instructions, the
/// mac does what no machine but it would be let do and goes on after a full
/// copy of its work,
/// `spare` sends an instruction in parts and deletes the workspace it shared,
/// `gone` deletes one before `box` can hold it, and `omarchy` sends a line
/// no copy can apply, with work before and after it.
fn record() -> History {
    let made = make(true);
    // The service gives omarchy's second line under a session it never had.
    made.service.execute(
        "UPDATE operations
            SET envelope = json_set(envelope, '$.body.session.gid',
                                    '0193a1b2-0000-7000-8000-0000000000ee')
          WHERE kind = 'log.add' AND envelope LIKE '%\"Broken.\"%'",
    );
    let relayed = relayed(&made.service);
    let receiver_id = id_of(&made.receiver);
    History {
        service: made.service,
        receiver: made.receiver,
        receiver_id,
        relayed,
    }
}

/// Every write of the history, each as its machine made it, with the mac's
/// full copy partway or without.
pub fn make(copy_partway: bool) -> Made {
    let service = SyncService::start();
    let receiver = working(&service, "box", None);

    let mut mac = Env::new();
    mac.settle_first_checkpoints = false;
    mac.fill_next_steps = false;
    connect(&mac, &service, "mac");
    work(&mac);
    mac.ack_pending("s1");
    let adopted = ok(
        &mac,
        &[
            "--session",
            "s1",
            "entry",
            "add",
            "Write the guide",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Outline it.",
            "--next-by",
            "agent",
        ],
    );
    let adopted = adopted["data"]["entry"]["id"].as_str().unwrap().to_owned();
    let rule = global_instruction(&mac, "Mac's rule.");
    mac.ok(&["sync", "now"]);

    let pc = working(&service, "pc", None);
    global_instruction(&pc, "The pc's rule.");
    let done = link(&pc, &["repo", "--machine", "mac"], &SAID);
    assert_eq!(done["ok"], true, "{done}");
    pc.write(&[
        "entry",
        "adopt",
        &format!("orcnotes://mac@repo/entry/{adopted}"),
        "--reason",
        "The pc goes on with it.",
    ]);
    pc.ok(&["sync", "now"]);
    mac.ok(&["sync", "now"]);
    for env in [&mac, &pc] {
        env.ok(&["session", "start", "after", "--harness", "claude-code"]);
        env.ack_pending("after");
        env.ok(&["sync", "now"]);
    }
    // The pc's copy holds the rule as it was when the pc acknowledged it.
    ok(
        &mac,
        &[
            "--session",
            "after",
            "instructions",
            "edit",
            &rule,
            "--text",
            "Mac's rule, reworded.",
        ],
    );
    mac.ok(&["sync", "now"]);
    what_only_the_mac_may_do(&mac, &pc);
    what_two_machines_add_at_once(&mac, &pc);
    what_0_11_0_settled(&mac);
    what_0_11_0_counted_apart(&mac);
    what_0_11_0_left_in_a_note(&mac);
    what_a_full_copy_left_pending(&mac, copy_partway);

    let spare = working(&service, "spare", None);
    let long = "A long rule. ".repeat(600 * 1024 / 13);
    spare.in_process(&[
        "--session",
        "s1",
        "instructions",
        "add",
        &long,
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    spare.write(&["log", "add", "After the long rule."]);
    delete_repo(&spare);
    spare.ok(&["sync", "now"]);

    let omarchy = Env::with_session();
    let rule = global_instruction(&omarchy, "Omarchy's rule.");
    omarchy.ack_pending("s1");
    // In its full copy, which can't carry the rule (#376).
    let retro = ["retro", "record", "--summary", "It held."];
    omarchy.write(&[&retro[..], &["--instruction", &rule]].concat());
    connect(&omarchy, &service, "omarchy");
    the_rest_of_the_kinds(&omarchy);
    for line in ["Before.", "Broken.", "After."] {
        omarchy.write(&["log", "add", line]);
    }
    omarchy.ok(&["sync", "now"]);
    ok(
        &mac,
        &[
            "--session",
            "after",
            "log",
            "add",
            "The last line.",
            "--no-promise",
        ],
    );
    mac.ok(&["sync", "now"]);
    Made {
        service,
        receiver,
        mac,
        pc,
        omarchy,
    }
}

/// What the mac's own checks accept, and the same checks would refuse on any
/// other machine, or later: a copy takes each as the mac did it (ADR 0019).
/// Whatever asks about the machine it runs on belongs here.
fn what_only_the_mac_may_do(mac: &Env, pc: &Env) {
    let after = |args: &[&str]| ok(mac, &[&["--session", "after"], args].concat());
    let add = |env: &Env, scope: &[&str]| {
        let add = ["--session", "after", "instructions", "add", "Say where."];
        let added = ok(env, &[&add[..], &["--cadence", "start"], scope].concat());
        let id = added["data"]["instruction"]["id"].as_str().unwrap();
        id.to_owned()
    };
    let act_on = |id: &str| {
        after(&["session", "check", "--missing", id]);
        mac.ack_pending("after");
        let retro = ["retro", "record", "--summary", "It held."];
        after(&[&retro[..], &["--instruction", id]].concat());
    };
    after(&["checkpoint", "settle", "c1.1", "--outcome", "none"]);
    // The proof it needs here is in no operation, so a copy asks for none
    // (agent-paper-cuts FR-056).
    mac.have_all("after");
    act_on(&add(mac, &["--layer", "machine", "--machine", "mac"]));
    let claude = ["--layer", "harness", "--harness", "claude-code"];
    act_on(&add(mac, &[&claude[..], &["--machine", "mac"]].concat()));

    // The pc removes its instruction before the mac has heard.
    let theirs = add(pc, &["--layer", "global"]);
    pc.ok(&["sync", "now"]);
    mac.ok(&["sync", "now"]);
    go_offline(mac);
    let why = ["--reason", "Old."];
    let remove = ["--session", "after", "instructions", "remove", &theirs];
    ok(pc, &[&remove[..], &why].concat());
    pc.ok(&["sync", "now"]);
    act_on(&theirs);
    go_online(mac);

    // In a copy, each workspace is another machine's.
    let folder = mac.root.path().join("second");
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    let made = mac.run_with(&folder, &["init", "--from", "repo"], &[]);
    assert_eq!(made.code, 0, "{made:?}");
    mac.ok(&["sync", "now"]);
}

/// The same global instruction, which each machine adds before it hears of
/// the other's: both stand, and the next to add it is refused
/// (agent-paper-cuts FR-030). Then two copies that only a replay meets: one
/// of the pc's that the pc has removed, which the mac's copy still holds as
/// the mac acknowledged it, and one the mac adds twice, as a release to
/// 0.11.0 let it.
fn what_two_machines_add_at_once(mac: &Env, pc: &Env) {
    let both = "Both say so.";
    for env in [mac, pc] {
        go_offline(env);
        global_instruction(env, both);
        go_online(env);
        env.ok(&["sync", "now"]);
    }
    mac.ok(&["sync", "now"]);
    let again = ["instructions", "add", both, "--layer", "global"];
    let refused = mac.json(&[&again[..], &["--cadence", "start"]].concat());
    assert_eq!(refused["error"]["code"], "INSTRUCTION_EXISTS", "{refused}");

    let taken_over = "The pc said so first.";
    let theirs = global_instruction(pc, taken_over);
    pc.ok(&["sync", "now"]);
    mac.ok(&["sync", "now"]);
    ok(
        mac,
        &["session", "start", "hears", "--harness", "claude-code"],
    );
    mac.ack_pending("hears");
    pc.ack_pending("after");
    let remove = [
        "instructions",
        "remove",
        &theirs,
        "--reason",
        "The mac's now.",
    ];
    ok(pc, &remove);
    pc.ok(&["sync", "now"]);
    mac.ok(&["sync", "now"]);
    global_instruction(mac, taken_over);

    let twice = "Said twice.";
    global_instruction(mac, twice);
    mac.sql("UPDATE instructions SET text = text || ' ' WHERE text = 'Said twice.'");
    global_instruction(mac, twice);
    mac.sql("UPDATE instructions SET text = trim(text)");
    mac.ok(&["sync", "now"]);
    mac.ack_pending("after");
    pc.ack_pending("after");
}

/// A settle of a `next_step_stale` item and a `blocker_finished` one as
/// `still-current` with no note, as releases to 0.11.0 recorded it: this
/// build refuses both to its own agents, and a copy takes them
/// (agent-paper-cuts FR-005, FR-006).
fn what_0_11_0_settled(mac: &Env) {
    ok(
        mac,
        &["session", "start", "older", "--harness", "claude-code"],
    );
    mac.ack_pending("older");
    let older = |args: &[&str]| ok(mac, &[&["--session", "older"], args].concat());
    let add = |title: &str| {
        let place = ["--workflow", "check", "--status", "doing"];
        let step = ["--next-step", "Do it.", "--next-by", "agent"];
        let added = older(&[&["entry", "add", title], &place[..], &step[..]].concat());
        added["data"]["entry"]["id"].as_str().unwrap().to_owned()
    };
    let blocked = add("Waits for another.");
    older(&["checkpoint", "settle", "c1.1", "--outcome", "none"]);
    let (blocker, edited) = (add("Holds another."), add("Changes after its step."));
    older(&["entry", "link", &blocked, "--blocked-by", &blocker]);
    older(&["entry", "status", &blocker, "done"]);
    older(&["entry", "edit", &edited, "--append", "More."]);
    let opened = older(&["checkpoint", "run"]);
    let item = |kind: &str| {
        let items = opened["data"]["checkpoint"]["items"].as_array().unwrap();
        let found = items.iter().find(|item| item["kind"] == kind);
        found.unwrap()["id"].as_str().unwrap().to_owned()
    };
    let (finished, stale) = (item("blocker_finished"), item("next_step_stale"));

    go_offline(mac);
    let settle = ["checkpoint", "settle", &finished, "--outcome"];
    older(&[&settle[..], &["still-current", "--note", "Held."]].concat());
    mac.sql(&format!(
        "UPDATE sync_outbox
            SET envelope = json_set(envelope, '$.body.items', json('[\"{finished}\",\"{stale}\"]'),
                                    '$.body.note', NULL)
          WHERE kind = 'checkpoint.settle' AND id = (SELECT MAX(id) FROM sync_outbox);
         UPDATE checkpoint_items
            SET outcome = 'still-current', note = NULL,
                settled_at = (SELECT MAX(settled_at) FROM checkpoint_items)
          WHERE kind = 'blocker_finished' OR kind = 'next_step_stale';"
    ));
    go_online(mac);
    let friction = item("friction");
    older(&["checkpoint", "settle", &friction, "--outcome", "none"]);
    mac.ok(&["sync", "now"]);
}

/// One cause under two friction keys, a bare one and one with an `area:`
/// prefix, recorded by `friction add` and by `checkpoint settle`, as releases
/// to 0.11.0 let it: this build refuses the second to its own agents, and a
/// copy takes it (agent-paper-cuts FR-045).
fn what_0_11_0_counted_apart(mac: &Env) {
    let older = ["--session", "older"];
    let run = |args: &[&str]| ok(mac, &[&older[..], args].concat());
    let add = ["friction", "add", "shell", "--key"];
    run(&[&add[..], &["shell:apart"]].concat());
    let refused = mac.json(&[&older[..], &add[..], &["apart"]].concat());
    assert_eq!(refused["error"]["code"], "FRICTION_KEY_EXISTS", "{refused}");

    // Under another name, the first is no longer in the second's way.
    go_offline(mac);
    let rename = |from: &str, to: &str| {
        mac.sql(&format!(
            "UPDATE friction_keys SET key = '{to}' WHERE key = '{from}'"
        ));
    };
    rename("shell:apart", "renamed");
    run(&[&add[..], &["apart"]].concat());
    rename("apart", "renamed-too");
    let opened = run(&["checkpoint", "run"]);
    let items = opened["data"]["checkpoint"]["items"].as_array().unwrap();
    let friction = items.iter().find(|item| item["kind"] == "friction");
    let item = friction.unwrap()["id"].as_str().unwrap();
    let settle = ["checkpoint", "settle", item, "--outcome", "recorded"];
    let key = ["--friction-kind", "shell", "--friction-key", "cli:apart"];
    run(&[&settle[..], &key].concat());
    rename("renamed", "shell:apart");
    rename("renamed-too", "apart");
    go_online(mac);
    mac.ok(&["sync", "now"]);
}

/// A human note that holds a comment of the template, as releases to 0.11.0
/// let it: this build refuses it to its own agents, and a copy takes it
/// (#429).
fn what_0_11_0_left_in_a_note(mac: &Env) {
    let comment = "<!-- The option you recommend, and why. -->";
    ok(
        mac,
        &["session", "start", "asks", "--harness", "claude-code"],
    );
    mac.ack_pending("asks");
    let place = ["--workflow", "work", "--status", "needs-human"];
    let step = ["--next-step", "Pick one.", "--next-by", "human"];
    let add = |note: &str| {
        let add = ["--session", "asks", "entry", "add", "Asks with a comment."];
        mac.json(&[&add[..], &place, &step, &["--human-note", note]].concat())
    };
    let refused = add(&noted(&format!("It ships. {comment}")));
    assert_eq!(refused["error"]["code"], "HUMAN_NOTE_INVALID", "{refused}");

    go_offline(mac);
    let added = add(&noted("It ships. A stand-in."));
    assert_eq!(added["ok"], true, "{added}");
    mac.sql(&format!(
        "UPDATE sync_outbox SET envelope = replace(envelope, 'A stand-in.', '{comment}');
         UPDATE entries SET human_note = replace(human_note, 'A stand-in.', '{comment}');
         UPDATE entry_versions SET human_note = replace(human_note, 'A stand-in.', '{comment}');"
    ));
    go_online(mac);
    mac.ok(&["sync", "now"]);
}

/// A full copy carries no pending instruction but the workspace's own, so
/// the copy skips the acknowledgement of each other one that a later write
/// names (#316). Whatever records an ID for a row that a copy may skip
/// belongs here.
fn what_a_full_copy_left_pending(mac: &Env, copy: bool) {
    let start = |name: &str| {
        ok(mac, &["session", "start", name, "--harness", "claude-code"]);
    };
    let pending = |name: &str| -> Vec<String> {
        let listed = mac.json(&["--session", name, "instructions", "pending"]);
        let listed = listed["data"]["pending_instructions"].as_array().unwrap();
        let ids = listed.iter().map(|it| it["id"].as_str().unwrap());
        ids.map(str::to_owned).collect()
    };
    for name in ["carries", "acknowledges"] {
        start(name);
    }
    // The global one, the one for claude-code and the one for the mac, from
    // [`what_only_the_mac_may_do`] and before, and the workspace's own.
    let ids = pending("carries");
    let left_out = ids.iter().filter(|id| id.ends_with('0')).count();
    assert!(left_out >= 3 && left_out < ids.len(), "{ids:?}");
    if copy {
        full_copy::record(mac);
    }

    let line = ["log", "add", "Under them.", "--no-promise"];
    let carried = ids.iter().flat_map(|id| ["--for", id.as_str()]);
    let line = ["--session", "carries"].into_iter().chain(line);
    ok(mac, &line.chain(carried).collect::<Vec<_>>());
    let ids = pending("acknowledges");
    let ack = ["--session", "acknowledges", "instructions", "ack"];
    let ids = ids.iter().map(String::as_str);
    ok(mac, &ack.into_iter().chain(ids).collect::<Vec<_>>());
    mac.ok(&["sync", "now"]);
}

/// The writes [`work`] leaves out.
fn the_rest_of_the_kinds(env: &Env) {
    for change in [
        &["add", "work", "parked", "--group", "in_progress"][..],
        &[
            "remove",
            "work",
            "parked",
            "--reason",
            "Never used.",
            "--move-to",
            "todo",
        ],
    ] {
        env.write(&[&["workflow", "status"], change].concat());
    }
    env.write(&["workspace", "rename", "renamed", "--reason", "Clearer."]);
    env.ok(&["harness", "add", "pi", "--name", "Pi"]);
    // Pending at its third.
    for _ in 0..3 {
        env.write(&[
            "friction",
            "add",
            "error",
            "--key",
            "slow-test",
            "--note",
            "It took a minute.",
        ]);
    }
    env.write(&[
        "friction",
        "settle",
        "slow-test",
        "--outcome",
        "dismissed",
        "--reason",
        "It's fast now.",
    ]);
    env.ok(&["session", "start", "s2", "--harness", "codex"]);
    env.write(&["workspace", "set", "--idle-after", "3d"]);
    // Kept twice, which a page may hold together: only one command that names
    // it twice is refused, by the machine that runs it (agent-paper-cuts
    // FR-023).
    for reason in ["In use.", "Still in use."] {
        let idle = orcnotes_core::clock::seconds_ago(4 * 86_400);
        env.sql(&format!(
            "UPDATE sessions SET last_activity_at = '{idle}' WHERE name = 's2';
             UPDATE session_events SET at = '{idle}' WHERE kind = 'kept';"
        ));
        env.ok(&["session", "keep", "s2", "--reason", reason]);
    }
}

/// Every kind of operation this build reads, as reading one it doesn't
/// lists them.
fn kinds() -> Vec<String> {
    let unknown = serde_json::json!({"kind": "no.such.kind", "body": {}});
    let error = serde_json::from_value::<orcnotes_core::sync::operation::Operation>(unknown)
        .unwrap_err()
        .to_string();
    let (_, expected) = error.split_once("expected one of ").unwrap();
    expected
        .split(", ")
        .map(|kind| kind.trim_matches('`').to_owned())
        .collect()
}

/// Adds a global start instruction in `s1`, and gives its ID.
fn global_instruction(env: &Env, text: &str) -> String {
    let added = ok(
        env,
        &[
            "--session",
            "s1",
            "instructions",
            "add",
            text,
            "--layer",
            "global",
            "--cadence",
            "start",
        ],
    );
    added["data"]["instruction"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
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

/// Every operation the service holds, as a catch-up's pages hand them over.
fn relayed(service: &SyncService) -> Vec<Value> {
    let conn = rusqlite::Connection::open(service.database()).unwrap();
    let mut stmt = conn
        .prepare("SELECT seq, received_at, envelope FROM operations ORDER BY seq")
        .unwrap();
    stmt.query_map([], |row| {
        let envelope: String = row.get(2)?;
        Ok(serde_json::json!({
            "seq": row.get::<_, i64>(0)?,
            "received_at": row.get::<_, String>(1)?,
            "envelope": serde_json::from_str::<Value>(&envelope).unwrap(),
        }))
    })
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap()
}

/// The machine `box` before any of the history reached it, in a folder of
/// its own.
fn receiver() -> Env {
    let env = Env::without_skill();
    copy_folder(&history().receiver.data, &env.data);
    env
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// What a machine that caught up holds and said.
#[derive(Debug, PartialEq)]
struct Held {
    /// Every row of every table of its own database and of each copy, in
    /// order, by the database's folder and the table.
    rows: BTreeMap<String, Vec<String>>,
    /// The copies that stopped, and why.
    stopped: Vec<copies::Stopped>,
    retrying: Vec<copies::Retrying>,
}

/// The columns holding when this machine applied a row, which no two runs
/// share.
const WHEN_APPLIED: &[&str] = &["applied_at", "settled_applied_at", "received_at"];

/// The `sync_state` keys holding when this machine last did something, or
/// made the database.
const WHEN_DONE: &str = "'last_catch_up_at', 'last_sent_at', 'synced_at', 'database_made_at'";

/// The `sync_state` key that says a database owes the clearing of its space.
/// Its value is a new ID each time, so no two runs share it.
const SPACE_OWED: &str = "space_owed";

fn held(data: &Path) -> Held {
    let mut rows = BTreeMap::new();
    let mut folders = vec![("own".to_owned(), data.to_owned())];
    for entry in std::fs::read_dir(copies::copies_dir(data)).unwrap() {
        let entry = entry.unwrap();
        if entry.path().join("orcnotes.db").exists() {
            folders.push((entry.file_name().into_string().unwrap(), entry.path()));
        }
    }
    for (name, folder) in folders {
        let conn = rusqlite::Connection::open(folder.join("orcnotes.db")).unwrap();
        for table in names_from(
            &conn,
            "SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name",
        ) {
            rows.insert(format!("{name} {table}"), rows_of(&conn, &table));
        }
    }
    Held {
        rows,
        stopped: copies::stopped(data).unwrap(),
        retrying: copies::retrying(data).unwrap(),
    }
}

fn names_from(conn: &rusqlite::Connection, sql: &str) -> Vec<String> {
    conn.prepare(sql)
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn rows_of(conn: &rusqlite::Connection, table: &str) -> Vec<String> {
    let columns: Vec<String> = names_from(
        conn,
        &format!("SELECT name FROM pragma_table_info('{table}')"),
    )
    .into_iter()
    .filter(|column| !WHEN_APPLIED.contains(&column.as_str()))
    .map(|column| match (table, column.as_str()) {
        ("sync_state", "value") => {
            format!("CASE key WHEN '{SPACE_OWED}' THEN 'owed' ELSE quote(value) END")
        }
        _ => format!("quote(\"{column}\")"),
    })
    .collect();
    let filter = if table == "sync_state" {
        format!("WHERE key NOT IN ({WHEN_DONE})")
    } else {
        String::new()
    };
    names_from(
        conn,
        &format!(
            "SELECT {} FROM \"{table}\" {filter} ORDER BY rowid",
            columns.join(" || '|' || ")
        ),
    )
}

/// The tables that differ, each with its first row that does, so a failure
/// says where to look.
fn differing(one: &Held, other: &Held) -> Vec<String> {
    let mut differing: Vec<String> = one
        .rows
        .keys()
        .chain(other.rows.keys())
        .filter(|table| one.rows.get(*table) != other.rows.get(*table))
        .map(|table| {
            let empty = Vec::new();
            let left = one.rows.get(table).unwrap_or(&empty);
            let right = other.rows.get(table).unwrap_or(&empty);
            let at = left.iter().zip(right).take_while(|(a, b)| a == b).count();
            format!("{table} row {at}: {:?} / {:?}", left.get(at), right.get(at))
        })
        .collect();
    differing.dedup();
    if one.stopped != other.stopped {
        differing.push(format!("stops: {:?} / {:?}", one.stopped, other.stopped));
    }
    if one.retrying != other.retrying {
        differing.push(format!(
            "retrying: {:?} / {:?}",
            one.retrying, other.retrying
        ));
    }
    differing
}

fn assert_same(one: &Held, other: &Held, how: &str) {
    let differing = differing(one, other);
    assert!(differing.is_empty(), "{how}: {differing:#?}");
}

/// `env` applying the history `size` operations a page, and what its pages
/// said, joined.
fn apply_in_pages(env: &Env, size: usize) -> Page {
    let history = history();
    let mut said = Page::default();
    for page in history.relayed.chunks(size) {
        let page = copies::apply_relayed(&env.data, &history.receiver_id, page, 0).unwrap();
        said.received += page.received;
        said.applied += page.applied;
        said.stopped.extend(page.stopped);
        said.ignored.extend(page.ignored);
        said.retrying.extend(page.retrying);
        assert_eq!(page.update_required, None);
    }
    said
}

/// `env` runs `sync now`, killed at `point`; whether it got there.
fn killed(env: &Env, point: &str) -> bool {
    let run = env.run_with(
        &env.repo,
        &["sync", "now"],
        &[("ORCNOTES_TEST_END_AT", point)],
    );
    assert!([0, ENDED_IN_A_TEST].contains(&run.code), "{run:?}");
    run.code == ENDED_IN_A_TEST
}

/// What a `sync now` that's let finish leaves, and says of stopped
/// copies.
fn finished(env: &Env) -> (Held, Value) {
    let synced = env.json(&["sync", "now"]);
    assert_eq!(synced["ok"], true, "{synced}");
    (held(&env.data), synced["data"]["stopped"].clone())
}

mod given_a_history_of_every_kind_of_operation {
    use super::*;

    #[test]
    fn then_it_holds_every_kind_a_release_records() {
        let held: std::collections::BTreeSet<&str> = history()
            .relayed
            .iter()
            .map(|raw| raw["envelope"]["kind"].as_str().unwrap())
            .collect();
        let missing: Vec<String> = kinds()
            .into_iter()
            .filter(|kind| !held.contains(kind.as_str()))
            .collect();
        assert_eq!(missing, Vec::<String>::new());
    }

    fn act(size: usize) -> (Env, Page) {
        let env = receiver();
        let said = apply_in_pages(&env, size);
        (env, said)
    }

    #[test]
    fn when_it_applies_in_one_page_then_every_database_is_as_one_at_a_time() {
        let ((one, _), (page, _)) = (act(1), act(usize::MAX));
        assert_same(&held(&page.data), &held(&one.data), "one page");
    }

    #[test]
    fn when_it_applies_in_pages_of_seven_then_every_database_is_as_one_at_a_time() {
        let ((one, _), (pages, _)) = (act(1), act(7));
        assert_same(&held(&pages.data), &held(&one.data), "pages of seven");
    }

    #[test]
    fn when_it_applies_in_one_page_then_it_says_what_one_at_a_time_says() {
        let ((_, one), (_, page)) = (act(1), act(usize::MAX));
        assert_eq!(page, one);
    }

    /// omarchy's broken line stops its copy, and a delete `box` never held
    /// the workspace of is ignored, so what's compared has both.
    #[test]
    fn when_it_applies_in_one_page_then_one_copy_stops_and_one_delete_is_ignored() {
        let (_, said) = act(usize::MAX);
        assert_eq!((said.stopped.len(), said.ignored.len()), (1, 1), "{said:?}");
    }

    #[test]
    fn when_it_applies_in_one_page_then_the_copy_that_stops_keeps_what_came_before_it() {
        let (env, said) = act(usize::MAX);
        let copy = copies::copy_dir(&env.data, &said.stopped[0].machine);
        let conn = rusqlite::Connection::open(copy.join("orcnotes.db")).unwrap();
        assert_eq!(
            names_from(&conn, "SELECT text FROM log_lines ORDER BY id"),
            ["Before."]
        );
    }
}

/// The history, but for omarchy's broken line: in its place omarchy shares
/// its global instructions again, without the one its session `s2` has.
/// SQLite finds what that leaves naming nothing only as it commits.
mod given_a_share_without_an_instruction_its_copy_still_names {
    use super::*;

    fn relayed() -> Vec<Value> {
        let mut relayed = history().relayed.clone();
        let broken = relayed
            .iter()
            .position(|raw| raw["envelope"].to_string().contains("\"Broken.\""))
            .unwrap();
        let machine = relayed[broken]["envelope"]["machine"].clone();
        let shared = relayed
            .iter()
            .find(|raw| {
                raw["envelope"]["machine"] == machine
                    && raw["envelope"]["kind"] == "machine.snapshot"
            })
            .unwrap();
        let mut again = shared["envelope"].clone();
        for table in again["body"]["tables"].as_array_mut().unwrap() {
            table["rows"] = serde_json::json!([]);
        }
        for own in ["op", "machine_seq"] {
            again[own] = relayed[broken]["envelope"][own].clone();
        }
        relayed[broken]["envelope"] = again;
        relayed
    }

    fn act(size: usize) -> (Env, Vec<copies::Stopped>) {
        let env = receiver();
        let mut stopped = Vec::new();
        for page in relayed().chunks(size) {
            let id = &history().receiver_id;
            let page = copies::apply_relayed(&env.data, id, page, 0).unwrap();
            stopped.extend(page.stopped);
        }
        (env, stopped)
    }

    #[test]
    fn when_it_applies_in_one_page_then_that_copy_stops_over_it() {
        let (_, stopped) = act(usize::MAX);
        assert!(
            stopped.len() == 1 && stopped[0].why.contains("FOREIGN KEY constraint failed"),
            "{stopped:?}"
        );
    }

    #[test]
    fn when_it_applies_in_one_page_then_the_cursor_passes_the_page() {
        let (env, _) = act(usize::MAX);
        assert_eq!(
            copies::cursor(&env.data).unwrap(),
            relayed().last().unwrap()["seq"].as_i64().unwrap()
        );
    }

    #[test]
    fn when_it_applies_in_one_page_then_every_database_is_as_one_at_a_time() {
        let ((one, _), (page, _)) = (act(1), act(usize::MAX));
        assert_same(&held(&page.data), &held(&one.data), "one page");
    }
}

/// `sync now` catches up with the whole history in one page, its copies
/// committing one after another and its cursor moving last. The process ends
/// as a kill ends it, with nothing closed.
mod given_a_sync_now_killed_in_its_page {
    use super::*;

    /// One operation at a time, then a `sync now` with nothing left to
    /// bring: what every test here compares with, made once.
    fn one_at_a_time() -> &'static (Held, Value) {
        static HELD: OnceLock<(Held, Value)> = OnceLock::new();
        HELD.get_or_init(|| {
            let env = receiver();
            apply_in_pages(&env, 1);
            finished(&env)
        })
    }

    /// Asserts that a `sync now` killed at `point`, then run again, leaves
    /// and says what one operation at a time does; returns whether it was
    /// killed.
    fn goes_on(point: &str) -> bool {
        let expected = one_at_a_time();
        let env = receiver();
        let before = copies::cursor(&env.data).unwrap();
        if !killed(&env, point) {
            return false;
        }
        assert_eq!(copies::cursor(&env.data).unwrap(), before, "{point}");
        let (left, said) = finished(&env);
        assert_same(&left, &expected.0, point);
        assert_eq!(said, expected.1, "{point}");
        true
    }

    #[test]
    fn when_it_ends_after_any_commit_of_a_copy_then_the_next_leaves_what_one_at_a_time_does() {
        let commits = (1..)
            .take_while(|commit| goes_on(&format!("committed:{commit}")))
            .count();
        // Four copies at least: more than one commits before the cursor.
        assert!(commits >= 4, "{commits}");
    }

    #[test]
    fn when_it_ends_with_every_copy_saved_then_the_next_leaves_what_one_at_a_time_does() {
        assert!(goes_on("saved"));
    }

    #[test]
    fn when_it_ends_between_two_operations_then_the_next_leaves_what_one_at_a_time_does() {
        for raw in history().relayed.iter().skip(20).step_by(30) {
            let seq = raw["seq"].as_i64().unwrap();
            assert!(goes_on(&format!("applied:{seq}")), "{seq}");
        }
    }
}

/// The copies of the mac and the pc, which name each other's instructions,
/// stopped by an earlier version, so `sync now` rebuilds both from the
/// service's first operation.
mod given_a_rebuild_of_two_copies_killed_in_its_page {
    use super::*;

    fn stopped() -> Env {
        let env = receiver();
        let said = apply_in_pages(&env, usize::MAX);
        for name in ["mac", "pc"] {
            let id = machine_named(name);
            let stop = serde_json::json!({
                "machine": id, "seq": 1, "why": "it couldn't be applied", "version": "0.1.0",
            });
            let conn =
                rusqlite::Connection::open(copies::copy_dir(&env.data, &id).join("orcnotes.db"))
                    .unwrap();
            conn.execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                [copies::STOPPED, &stop.to_string()],
            )
            .unwrap();
        }
        assert_eq!(said.stopped.len(), 1);
        env
    }

    fn machine_named(name: &str) -> String {
        let conn = rusqlite::Connection::open(history().service.database()).unwrap();
        conn.query_row("SELECT uid FROM machines WHERE name = ?1", [name], |row| {
            row.get(0)
        })
        .unwrap()
    }

    /// Kills the rebuild at `point`, then lets the next `sync now` finish it.
    fn act(point: &str) -> Held {
        let env = stopped();
        assert!(killed(&env, point), "{point}");
        finished(&env).0
    }

    fn unkilled() -> Held {
        finished(&stopped()).0
    }

    #[test]
    fn when_it_ends_between_two_operations_then_the_next_leaves_what_an_unkilled_one_does() {
        let last = history().relayed.last().unwrap()["seq"].as_i64().unwrap();
        let point = format!("rebuilt:{}", last - 10);
        assert_same(&act(&point), &unkilled(), &point);
    }

    #[test]
    fn when_it_ends_after_one_copy_commits_then_the_next_leaves_what_an_unkilled_one_does() {
        assert_same(&act("committed:1"), &unkilled(), "committed:1");
    }
}

/// A page whose copy of the mac takes its last operation but one and then
/// can't be written, as on a full disk, where SQLite takes back the whole
/// transaction.
mod given_a_copy_that_cant_be_saved_in_a_page {
    use super::*;

    /// The receiver, with half of the history applied and the mac's copy
    /// refusing the history's last line, and the other half.
    fn setup() -> (Env, Vec<Value>, std::path::PathBuf) {
        let env = receiver();
        let history = history();
        let (first, rest) = history.relayed.split_at(history.relayed.len() / 2);
        copies::apply_relayed(&env.data, &history.receiver_id, first, 0).unwrap();
        let mac = rest.last().unwrap()["envelope"]["machine"]
            .as_str()
            .unwrap();
        let copy = copies::copy_dir(&env.data, mac).join("orcnotes.db");
        rusqlite::Connection::open(&copy)
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER full BEFORE INSERT ON log_lines
                 WHEN NEW.text = 'The last line.'
                 BEGIN SELECT RAISE(ROLLBACK, 'database or disk is full'); END",
            )
            .unwrap();
        (env, rest.to_vec(), copy)
    }

    fn apply(env: &Env, page: &[Value]) -> orcnotes_core::Result<Page> {
        copies::apply_relayed(&env.data, &history().receiver_id, page, 0)
    }

    #[test]
    fn when_the_page_applies_then_it_fails_and_the_cursor_stays() {
        let (env, page, _) = setup();
        let before = copies::cursor(&env.data).unwrap();
        let applied = apply(&env, &page);
        assert!(applied.is_err(), "{applied:?}");
        assert_eq!(copies::cursor(&env.data).unwrap(), before);
    }

    #[test]
    fn when_the_page_applies_then_the_copy_doesnt_stop() {
        let (env, page, copy) = setup();
        let _ = apply(&env, &page);
        let mac = copy
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap();
        let stopped = copies::stopped(&env.data).unwrap();
        assert!(
            stopped.iter().all(|stop| stop.machine != mac),
            "{stopped:?}"
        );
    }

    #[test]
    fn when_it_can_be_saved_again_then_the_same_page_leaves_what_one_at_a_time_does() {
        let (env, page, copy) = setup();
        let _ = apply(&env, &page);
        rusqlite::Connection::open(&copy)
            .unwrap()
            .execute_batch("DROP TRIGGER full")
            .unwrap();
        apply(&env, &page).unwrap();
        let one = receiver();
        apply_in_pages(&one, 1);
        assert_same(&held(&env.data), &held(&one.data), "saved again");
    }
}

/// A page part-way through, its copies' locks and transactions held.
#[test]
fn given_a_page_being_applied_when_this_machine_writes_then_the_write_goes_through() {
    let env = receiver();
    let waiting = env.root.path().join("waiting");
    let seq = history().relayed.last().unwrap()["seq"].as_i64().unwrap() - 2;
    let sync = std::process::Command::new(crate::support::built_binary())
        .args(["sync", "now"])
        .env("ORCNOTES_DATA_DIR", &env.data)
        .env("CLAUDE_CONFIG_DIR", &env.claude)
        .env("HOME", env.home())
        .env("USERPROFILE", env.home())
        .env_remove("CODEX_HOME")
        .env_remove("GROK_HOME")
        .env("ORCNOTES_TEST_WAIT_AT", format!("applied:{seq}"))
        .env("ORCNOTES_TEST_WAIT_FILE", &waiting)
        .stdout(std::process::Stdio::null())
        .spawn();
    let mut sync = sync.unwrap();
    while !waiting.exists() {
        assert_eq!(sync.try_wait().unwrap(), None);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    let mut store = orcnotes_core::Store::open(&env.data).unwrap();
    let wrote = store.write_unscoped(|tx| {
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES ('test', 'written')",
            [],
        )?;
        Ok(())
    });

    let still_waiting = sync.try_wait().unwrap().is_none();
    std::fs::remove_file(&waiting).unwrap();
    sync.wait().unwrap();
    assert!(wrote.is_ok() && still_waiting, "{wrote:?}");
}
