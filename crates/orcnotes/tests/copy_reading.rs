//! Reading another machine's operations once its service has dropped the
//! ones a newer full copy replaces (prune-old-work FR-004): an operation may
//! name an instruction the copy meets only later, a full copy keeps when
//! each change arrived, and parts of a copy that never finished go.

mod support;

use orcnotes::copies::{self, Applied, Relayed};
use orcnotes_core::sync::operation::Envelope;
use serde_json::Value;
use std::path::PathBuf;
use support::sync_service::SyncService;
use support::{Env, full_copy};

const B: &str = "0193a1b2-0000-7000-8000-00000000000b";
const EARLY: &str = "2026-12-03T10:00:00.000Z";
const LATE: &str = "2026-12-20T10:00:00.000Z";
const RULE: &str = "Say what broke.";
const REWORDED: &str = "Say what broke, and why.";

/// Mac's sessions act under a global instruction whose own operation the
/// service dropped, since Mac's newer share holds it: each names an
/// instruction B's copy doesn't hold until the share comes.
mod given_operations_naming_an_instruction_the_copy_holds_only_later {
    use super::*;

    /// Mac, with its instruction added, and what a session does under it,
    /// read as it was written: without the workspace's full copy after it,
    /// which would take the place of what the operations left.
    fn act(under_it: fn(&Env, &str)) -> Reading {
        read(under_it, false)
    }

    /// The same, with the full copy.
    fn act_with_its_full_copy(under_it: fn(&Env, &str)) -> Reading {
        read(under_it, true)
    }

    fn read(under_it: fn(&Env, &str), full_copy: bool) -> Reading {
        let mac = Mac::connected();
        let id = mac.add_rule();
        mac.env
            .ok(&["session", "start", "s2", "--harness", "claude-code"]);
        under_it(&mac.env, &id);
        mac.env
            .ok(&["--session", "s2", "log", "add", "Then went on."]);
        full_copy::record(&mac.env);
        let b = Reader::new();
        let mut ops = mac.ops(EARLY);
        ops.retain(|op| op.envelope.operation.kind() != "instructions.add");
        if !full_copy {
            ops.retain(|op| op.envelope.operation.kind() != "workspace.snapshot" || op.seq < 3);
        }
        let applied = b.apply(&ops);
        Reading { mac, b, applied }
    }

    struct Reading {
        mac: Mac,
        b: Reader,
        applied: Applied,
    }

    fn acknowledge(env: &Env, id: &str) {
        env.ack_pending("s2");
        assert!(!id.is_empty());
    }

    fn carry_out(env: &Env, id: &str) {
        let others = env.json(&["--session", "s2", "instructions", "pending"]);
        for other in others["data"]["pending_instructions"].as_array().unwrap() {
            let other = other["id"].as_str().unwrap();
            if other != id {
                env.ok(&["--session", "s2", "instructions", "ack", other]);
            }
        }
        env.ok(&["--session", "s2", "log", "add", "Under it.", "--for", id]);
    }

    fn answer_a_context_check(env: &Env, id: &str) {
        env.ack_pending("s2");
        env.ok(&["--session", "s2", "session", "check", "--missing", id]);
    }

    /// The first is the workspace's own, which the copy holds.
    fn answer_a_context_check_with_another(env: &Env, id: &str) {
        env.ack_pending("s2");
        let missing = format!("i1,{id}");
        env.ok(&["--session", "s2", "session", "check", "--missing", &missing]);
    }

    fn assert_it_holds_the_answers(reading: &Reading) {
        let answers = "SELECT at || (details ->> 'answer') || (details -> 'missing')
                              || (details ->> 'write_count')
                         FROM session_events WHERE kind = 'context_checked'";
        let written = texts_in(&reading.mac.env.data, answers);
        assert_eq!(written.len(), 1, "{written:?}");
        assert_eq!(reading.b.texts(&reading.mac, answers), written);
    }

    fn record_a_retro(env: &Env, id: &str) {
        env.ack_pending("s2");
        env.ok(&[
            "--session",
            "s2",
            "retro",
            "record",
            "--summary",
            "It held.",
            "--instruction",
            id,
        ]);
    }

    fn edit_it(env: &Env, id: &str) {
        env.ack_pending("s2");
        env.ok(&[
            "--session",
            "s2",
            "instructions",
            "edit",
            id,
            "--text",
            REWORDED,
        ]);
    }

    fn remove_it(env: &Env, id: &str) {
        env.ack_pending("s2");
        env.ok(&[
            "--session",
            "s2",
            "instructions",
            "remove",
            id,
            "--reason",
            "Old.",
        ]);
    }

    /// The copy goes on, and holds the last line under Mac's own ID for it.
    fn assert_it_goes_on(reading: &Reading) {
        assert!(
            reading.applied.stopped.is_empty(),
            "{:?}",
            reading.applied.stopped
        );
        let line = "SELECT gid FROM log_lines WHERE text = 'Then went on.'";
        assert_eq!(
            reading.b.texts(&reading.mac, line),
            texts_in(&reading.mac.env.data, line)
        );
    }

    #[test]
    fn when_one_acknowledges_it_then_the_copy_goes_on() {
        assert_it_goes_on(&act(acknowledge));
    }

    #[test]
    fn when_one_carries_it_out_then_the_copy_goes_on() {
        assert_it_goes_on(&act(carry_out));
    }

    #[test]
    fn when_one_carries_it_out_then_the_copy_holds_what_that_write_did() {
        let reading = act(carry_out);
        let line = "SELECT gid FROM log_lines WHERE text = 'Under it.'";
        assert_eq!(
            reading.b.texts(&reading.mac, line),
            texts_in(&reading.mac.env.data, line)
        );
    }

    #[test]
    fn when_one_answers_a_context_check_with_it_then_the_copy_goes_on() {
        assert_it_goes_on(&act(answer_a_context_check));
    }

    #[test]
    fn when_one_answers_a_context_check_with_only_it_then_the_copy_holds_the_answer() {
        assert_it_holds_the_answers(&act(answer_a_context_check));
    }

    #[test]
    fn when_one_answers_a_context_check_with_it_and_another_then_the_copy_holds_the_answer() {
        assert_it_holds_the_answers(&act(answer_a_context_check_with_another));
    }

    #[test]
    fn when_a_retro_names_it_then_the_copy_goes_on() {
        assert_it_goes_on(&act(record_a_retro));
    }

    #[test]
    fn when_a_retro_names_it_then_the_copy_holds_the_retro() {
        let reading = act(record_a_retro);
        let summaries = "SELECT summary FROM retros";
        assert_eq!(reading.b.texts(&reading.mac, summaries), ["It held."]);
    }

    #[test]
    fn when_a_full_copy_carries_a_retro_that_names_it_then_the_copy_goes_on() {
        assert_it_goes_on(&act_with_its_full_copy(record_a_retro));
    }

    #[test]
    fn when_a_full_copy_carries_a_retro_that_names_it_then_the_copy_holds_the_retro() {
        let reading = act_with_its_full_copy(record_a_retro);
        let summaries = "SELECT summary FROM retros";
        assert_eq!(reading.b.texts(&reading.mac, summaries), ["It held."]);
    }

    #[test]
    fn when_one_edits_it_then_the_copy_goes_on() {
        assert_it_goes_on(&act(edit_it));
    }

    #[test]
    fn when_one_edits_it_then_the_copy_holds_its_new_text_from_the_share() {
        let reading = act(edit_it);
        let texts = format!("SELECT text FROM instructions WHERE text IN ('{RULE}', '{REWORDED}')");
        assert_eq!(reading.b.texts(&reading.mac, &texts), [REWORDED]);
    }

    #[test]
    fn when_one_removes_it_then_the_copy_goes_on() {
        assert_it_goes_on(&act(remove_it));
    }

    #[test]
    fn when_the_share_comes_then_the_copy_holds_the_instruction() {
        let reading = act(acknowledge);
        let rule = format!("SELECT text FROM instructions WHERE text = '{RULE}'");
        assert_eq!(reading.b.texts(&reading.mac, &rule), [RULE]);
    }
}

/// The service drops nothing a workspace's copy needs before the copy, so
/// an instruction of the workspace's own that its copy lacks is a fault.
mod given_a_copy_without_an_instruction_of_the_workspace {
    use super::*;

    /// What a session under the instruction recorded, without its making.
    fn setup() -> Vec<Relayed> {
        let mac = Mac::connected();
        let scope = ["--layer", "workspace", "--cadence", "start"];
        mac.env
            .write(&[&["instructions", "add", RULE][..], &scope].concat());
        mac.env
            .ok(&["session", "start", "s2", "--harness", "claude-code"]);
        mac.env.ack_pending("s2");
        let mut ops = mac.ops(EARLY);
        ops.retain(|op| op.envelope.operation.kind() != "instructions.add");
        ops
    }

    /// Where the copy stops, and where the last operation of `kind` is.
    fn stop_and_last(ops: &[Relayed], kind: &str) -> (Vec<i64>, Vec<i64>) {
        let stopped = Reader::new().apply(ops).stopped;
        let last = ops
            .iter()
            .rfind(|op| op.envelope.operation.kind() == kind)
            .map(|op| op.seq);
        let stopped = stopped.iter().map(|stop| stop.seq).collect();
        (stopped, last.into_iter().collect())
    }

    #[test]
    fn when_a_session_starts_under_it_then_the_copy_stops_there() {
        let (stopped, start) = stop_and_last(&setup(), "session.start");
        assert_eq!(stopped, start);
    }

    #[test]
    fn when_a_session_acknowledges_it_then_the_copy_stops_there() {
        let mut ops = setup();
        // Without the hold, so the acknowledgement is the first to name it.
        for op in &mut ops {
            let mut envelope = serde_json::to_value(&op.envelope).unwrap();
            if envelope["kind"] == "session.start" {
                envelope["body"]["effects"]["pending"] = serde_json::json!([]);
                op.envelope = serde_json::from_value(envelope).unwrap();
            }
        }
        let own = |op: &Relayed| {
            let body = serde_json::to_value(&op.envelope).unwrap()["body"].clone();
            let named = body["instructions"].as_array().cloned();
            named.is_some_and(|named| named.iter().any(|it| it["was"] == "i21"))
        };
        ops.retain(|op| op.envelope.operation.kind() != "instructions.ack" || own(op));
        let (stopped, ack) = stop_and_last(&ops, "instructions.ack");
        assert_eq!(stopped, ack);
    }
}

/// A workspace's full copy carries no pending global instruction, so a
/// write that carries one out names one that isn't pending in the copy.
mod given_a_full_copy_taken_while_a_global_instruction_was_pending {
    use super::*;

    fn act() -> (Mac, Reader, Applied) {
        let mac = Mac::connected();
        let id = mac.add_rule();
        mac.env
            .ok(&["session", "start", "s2", "--harness", "claude-code"]);
        for other in pending(&mac.env).into_iter().filter(|other| *other != id) {
            mac.env
                .ok(&["--session", "s2", "instructions", "ack", &other]);
        }
        full_copy::record(&mac.env);
        mac.env
            .ok(&["--session", "s2", "log", "add", "Under it.", "--for", &id]);
        let b = Reader::new();
        let applied = b.apply(&mac.ops(EARLY));
        (mac, b, applied)
    }

    fn pending(env: &Env) -> Vec<String> {
        env.json(&["--session", "s2", "instructions", "pending"])["data"]["pending_instructions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pending| pending["id"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn when_a_write_carries_it_out_after_then_no_copy_stops() {
        let (_, _, applied) = act();
        assert!(applied.stopped.is_empty(), "{:?}", applied.stopped);
    }

    #[test]
    fn when_a_write_carries_it_out_after_then_the_copy_holds_the_write() {
        let (mac, b, _) = act();
        let line = "SELECT gid FROM log_lines WHERE text = 'Under it.'";
        assert_eq!(b.texts(&mac, line), texts_in(&mac.env.data, line));
    }
}

/// The same, with a harness's and the machine's own pending as well, each
/// between two that the copy does carry, the workspace's own (#316).
mod given_a_full_copy_taken_while_instructions_of_every_layer_were_pending {
    use super::*;

    /// A write that carries them all out, in that order.
    fn act() -> (Mac, Reader, Applied) {
        let mac = Mac::connected();
        for scope in [
            &["global"][..],
            &["harness", "--harness", "claude-code"],
            &["machine", "--machine", "mac"],
            &["workspace"],
        ] {
            let add = ["instructions", "add", RULE, "--cadence", "start"];
            mac.env.ack_pending("s1");
            mac.env.write(&[&add[..], &["--layer"], scope].concat());
        }
        mac.env
            .ok(&["session", "start", "s2", "--harness", "claude-code"]);
        full_copy::record(&mac.env);
        let listed = mac
            .env
            .json(&["--session", "s2", "instructions", "pending"]);
        let listed = listed["data"]["pending_instructions"].as_array().unwrap();
        let ids = listed.iter().map(|it| it["id"].as_str().unwrap());
        let (left_out, own): (Vec<&str>, Vec<&str>) = ids.partition(|id| id.ends_with('0'));
        assert_eq!((left_out.len(), own.len()), (3, 2));
        let mut log = vec!["--session", "s2", "log", "add", "Under them."];
        for id in [left_out[0], own[0], left_out[1], own[1], left_out[2]] {
            log.extend(["--for", id]);
        }
        mac.env.ok(&log);
        let b = Reader::new();
        let applied = b.apply(&mac.ops(EARLY));
        (mac, b, applied)
    }

    #[test]
    fn when_a_write_carries_them_all_out_after_then_no_copy_stops() {
        let (_, _, applied) = act();
        assert!(applied.stopped.is_empty(), "{:?}", applied.stopped);
    }

    #[test]
    fn when_a_write_carries_them_all_out_after_then_each_row_has_the_id_the_mac_gave_it() {
        let (mac, b, _) = act();
        let rows = "SELECT i.gid || ' ' || a.gid FROM instruction_acks a
                      JOIN instructions i ON i.id = a.instruction_id
                      JOIN sessions s ON s.id = a.session_id
                     WHERE s.name = 's2' AND i.workspace_id IS NOT NULL
                     UNION SELECT gid FROM log_lines ORDER BY 1";
        let written = texts_in(&mac.env.data, rows);
        assert_eq!(written.len(), 3, "{written:?}");
        assert_eq!(b.texts(&mac, rows), written);
    }
}

mod given_a_workspace_a_copy_holds_since_early {
    use super::*;

    /// Mac's writes of every kind of history, all but its last line applied
    /// early, and that line with a full copy late.
    fn setup() -> (Mac, Reader, Vec<Relayed>) {
        let mac = Mac::connected();
        write_history(&mac.env);
        let b = Reader::new();
        b.apply(&mac.ops(EARLY));
        let sent = mac.ops(EARLY).len();
        mac.env.write(&["log", "add", "Never sent before."]);
        full_copy::record(&mac.env);
        let late = mac.ops(LATE).split_off(sent + 1);
        (mac, b, late)
    }

    #[test]
    fn when_a_full_copy_replaces_it_late_then_each_change_keeps_when_it_arrived() {
        let (mac, b, late) = setup();
        let before = arrivals(&b, &mac);

        b.apply(&late);

        let mut after = arrivals(&b, &mac);
        after.retain(|(_, _, at)| at == EARLY);
        assert_eq!(after, before);
    }

    #[test]
    fn when_a_full_copy_replaces_it_late_then_what_it_brings_first_arrived_late() {
        let (mac, b, late) = setup();

        b.apply(&late);

        let line = "SELECT applied_at FROM log_lines WHERE text = 'Never sent before.'";
        assert_eq!(b.texts(&mac, line), [LATE]);
    }

    #[test]
    fn when_a_full_copy_replaces_it_late_then_only_what_it_brings_first_arrived_late() {
        let (mac, b, late) = setup();

        b.apply(&late);

        let arrived_late = arrivals(&b, &mac)
            .into_iter()
            .filter(|(_, _, at)| at == LATE)
            .map(|(table, _, _)| table)
            .collect::<Vec<_>>();
        assert_eq!(arrived_late, ["log_lines"]);
    }

    /// A copy from before 0.7.0 kept no arrival times.
    #[test]
    fn when_a_full_copy_replaces_what_it_held_with_no_arrival_time_then_only_the_rest_arrived_late()
    {
        let (mac, b, late) = setup();
        let mut copy = orcnotes_core::Store::open(&b.copy_of(&mac)).unwrap();
        copy.write_unscoped(|tx| {
            for (table, _, column) in ARRIVALS {
                tx.execute(&format!("UPDATE {table} SET {column} = NULL"), [])?;
            }
            Ok(())
        })
        .unwrap();
        drop(copy);

        b.apply(&late);

        let arrived_late: Vec<String> = arrivals(&b, &mac)
            .into_iter()
            .map(|(table, _, _)| table)
            .collect();
        assert_eq!(arrived_late, ["log_lines"]);
    }

    #[test]
    fn when_a_full_copy_brings_an_item_settled_since_then_its_settlement_arrived_late() {
        let mac = Mac::connected();
        mac.env.ok(&["--session", "s1", "checkpoint", "run"]);
        let b = Reader::new();
        b.apply(&mac.ops(EARLY));
        let sent = mac.ops(EARLY).len();
        let settle = ["checkpoint", "settle", "c2.1", "--outcome", "none"];
        mac.env.ok(&[&["--session", "s1"][..], &settle].concat());
        let settled = mac.ops(EARLY).len();
        full_copy::record(&mac.env);

        b.apply(&mac.ops(LATE).split_off(settled));

        assert!(settled > sent);
        let item = "SELECT i.settled_applied_at FROM checkpoint_items i
                      JOIN checkpoints c ON c.id = i.checkpoint_id WHERE c.number = 2";
        assert_eq!(b.texts(&mac, item), [LATE]);
    }

    /// Each kind of history a copy keeps an arrival time for, so the tests
    /// above check them all.
    #[test]
    fn then_it_holds_a_change_of_every_table_that_keeps_when_a_change_arrived() {
        let (mac, b, _) = setup();
        let held = arrivals(&b, &mac);
        let missing: Vec<&str> = ARRIVALS
            .iter()
            .map(|(table, _, _)| *table)
            .filter(|table| !held.iter().any(|(held, _, _)| held == table))
            .collect();
        assert_eq!(missing, Vec::<&str>::new());
    }
}

/// B stopped reading halfway through a full copy in parts, whose rest the
/// service then dropped for a newer one. With sharing, such
/// parts may be another machine's, so they stay.
#[cfg(not(feature = "sharing"))]
#[test]
fn given_parts_of_a_copy_that_never_finished_when_a_newer_copy_applies_then_none_stay() {
    let mac = Mac::connected();
    let ops = mac.ops(EARLY);
    let b = Reader::new();
    b.apply(&ops);
    let last = ops.last().unwrap();
    let mut part = serde_json::to_value(&last.envelope).unwrap();
    part["op"] = "0193a1b2-0000-7000-8000-0000000000aa".into();
    part["kind"] = "operation.part".into();
    part["body"]["of"] = "0193a1b2-0000-7000-8000-0000000000ab".into();
    part["body"]["part"] = 1.into();
    part["body"]["parts"] = 3.into();
    part["body"]["workspace_name"] = Value::Null;
    part["body"]["text"] = "half a copy".into();
    b.apply(&[Relayed {
        seq: last.seq + 1,
        received_at: EARLY.to_owned(),
        envelope: serde_json::from_value(part).unwrap(),
    }]);
    full_copy::record(&mac.env);
    let mut newer = mac.ops(LATE).split_off(ops.len());
    for op in &mut newer {
        op.seq += 1;
    }

    b.apply(&newer);

    let parts = "SELECT key FROM sync_state WHERE key LIKE 'part:%'";
    assert_eq!(b.texts(&mac, parts), Vec::<String>::new());
}

/// B stopped halfway through a copy in parts whose rest the service then
/// dropped, and the newer copy's own parts come in two pages.
#[cfg(not(feature = "sharing"))]
mod given_a_copy_cut_off_halfway_and_a_newer_one_in_parts_on_two_pages {
    use super::*;

    fn act() -> (Mac, Reader, Applied) {
        let mac = Mac::connected();
        mac.env.relax_context_check();
        // Each entry goes whole, and a copy of them all in parts.
        let plan = mac.env.root.path().join("plan.md");
        std::fs::write(&plan, "Parse it. ".repeat(15_000)).unwrap();
        let add = ["entry", "add", "Ship it", "--workflow", "work"];
        let body = ["--status", "todo", "--body-file", plan.to_str().unwrap()];
        for _ in 0..4 {
            mac.env.write(&[&add[..], &body].concat());
        }
        let b = Reader::new();
        full_copy::record(&mac.env);
        let mut first = mac.ops(EARLY);
        let cut = first.iter().position(|op| part_of(op) == Some(2)).unwrap();
        mac.env.write(&["log", "add", "Since the first copy."]);
        let start = mac.ops(LATE).len();
        full_copy::record(&mac.env);
        let mut newer = mac.ops(LATE).split_off(start);
        first.truncate(cut);
        b.apply(&first);
        let page = newer.iter().position(|op| part_of(op) == Some(3)).unwrap();
        let rest = newer.split_off(page);
        b.apply(&newer);
        let applied = b.apply(&rest);
        (mac, b, applied)
    }

    /// The number of the part `op` is, if it's one.
    fn part_of(op: &Relayed) -> Option<u32> {
        match &op.envelope.operation {
            orcnotes_core::sync::operation::Operation::OperationPart(body) => Some(body.args.part),
            _ => None,
        }
    }

    #[test]
    fn when_both_pages_apply_then_no_copy_stops() {
        let (_, _, applied) = act();
        assert!(applied.stopped.is_empty(), "{:?}", applied.stopped);
    }

    #[test]
    fn when_both_pages_apply_then_the_copy_holds_what_came_since_the_first() {
        let (mac, b, _) = act();
        let line = "SELECT gid FROM log_lines WHERE text = 'Since the first copy.'";
        assert_eq!(b.texts(&mac, line), texts_in(&mac.env.data, line));
    }

    #[test]
    fn when_both_pages_apply_then_no_part_stays() {
        let (mac, b, _) = act();
        let parts = "SELECT key FROM sync_state WHERE key LIKE 'part:%'";
        assert_eq!(b.texts(&mac, parts), Vec::<String>::new());
    }
}

/// Each table with a time a change arrived here: its name, the SQL that
/// names a row the same in any database, and the time's column.
const ARRIVALS: [(&str, &str, &str); 14] = [
    (
        "entry_versions",
        "(SELECT gid FROM entries WHERE id = t.entry_id) || ' v' || t.version",
        "applied_at",
    ),
    ("workflow_changes", "t.changed_at || t.change", "applied_at"),
    (
        "session_events",
        "(SELECT gid FROM sessions WHERE id = t.session_id) || t.kind || t.at",
        "applied_at",
    ),
    (
        "fog_events",
        "(SELECT gid FROM fog_items WHERE id = t.fog_id) || t.kind || t.at",
        "applied_at",
    ),
    (
        "instruction_events",
        "(SELECT gid FROM instructions WHERE id = t.instruction_id) || t.kind || t.at",
        "applied_at",
    ),
    (
        "friction_policy_events",
        "t.scope || t.kind || t.at",
        "applied_at",
    ),
    (
        "workspace_setting_events",
        "t.setting || t.at",
        "applied_at",
    ),
    (
        "workspace_renames",
        "t.to_name || t.renamed_at",
        "applied_at",
    ),
    ("log_lines", "t.gid", "applied_at"),
    ("friction_occurrences", "t.gid", "applied_at"),
    ("friction_settlements", "t.gid", "applied_at"),
    ("checkpoints", "t.gid", "applied_at"),
    ("retros", "t.gid", "applied_at"),
    ("checkpoint_items", "t.gid", "settled_applied_at"),
];

/// Every change B's copy of Mac holds: its table, the row, and when it
/// arrived.
fn arrivals(b: &Reader, mac: &Mac) -> Vec<(String, String, String)> {
    let store = orcnotes_core::Store::open(&b.copy_of(mac)).unwrap();
    let mut all = Vec::new();
    for (table, row, column) in ARRIVALS {
        let sql = format!(
            "SELECT {row}, t.{column} FROM {table} t WHERE t.{column} IS NOT NULL ORDER BY 1"
        );
        let mut stmt = store.connection().prepare(&sql).unwrap();
        let rows = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<(String, String)>>>()
            .unwrap();
        all.extend(
            rows.into_iter()
                .map(|(row, at)| (table.to_owned(), row, at)),
        );
    }
    all
}

/// Writes at least one change to every table [`ARRIVALS`] names.
fn write_history(env: &Env) {
    env.relax_context_check();
    let add = [
        "entry",
        "add",
        "Ship it",
        "--workflow",
        "work",
        "--status",
        "todo",
    ];
    env.write(&add);
    env.write(&["entry", "edit", "e1", "--title", "Ship the parser"]);
    env.write(&["log", "add", "Began."]);
    env.write(&["fog", "add", "Which parser?"]);
    env.write(&["fog", "edit", "f1", "--title", "Which of the parsers?"]);
    env.write(&["workflow", "create", "chores"]);
    let workspace = ["--layer", "workspace", "--cadence", "close"];
    env.write(&[&["instructions", "add", "Read the plan."][..], &workspace].concat());
    let set = [
        "workspace",
        "set",
        "--idle-after",
        "3h",
        "--friction-after",
        "1",
    ];
    env.write(&[&set[..], &["--user-said", "Three hours."]].concat());
    env.write(&["friction", "add", "shell", "--key", "shell:quote"]);
    env.write(&[
        "friction",
        "settle",
        "shell:quote",
        "--outcome",
        "dismissed",
        "--reason",
        "Once.",
    ]);
    let policy = [
        "friction",
        "policy",
        "set",
        "shell",
        "fix",
        "--user-said",
        "Fix it.",
    ];
    env.write(&[&policy[..], &["--scope", "workspace"]].concat());
    env.write(&["workspace", "rename", "parser", "--reason", "Clearer."]);
    env.write(&["retro", "record", "--summary", "It went well."]);
}

fn texts_in(dir: &std::path::Path, sql: &str) -> Vec<String> {
    let store = orcnotes_core::Store::open(dir).unwrap();
    let mut stmt = store.connection().prepare(sql).unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// A connected machine that writes.
struct Mac {
    _service: SyncService,
    env: Env,
    uid: String,
}

impl Mac {
    fn connected() -> Mac {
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
        Mac {
            _service: service,
            env,
            uid,
        }
    }

    /// Adds a global start instruction, outside any session, and returns its
    /// ID.
    fn add_rule(&self) -> String {
        let scope = ["--layer", "global", "--cadence", "start"];
        let add = [
            &["--session", "s1", "instructions", "add", RULE][..],
            &scope,
        ]
        .concat();
        let added = self.env.json(&add);
        added["data"]["instruction"]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("no ID: {added}"))
            .to_owned()
    }

    /// Everything it has recorded, as its service numbers it when it's
    /// alone, received at `at`.
    fn ops(&self, at: &str) -> Vec<Relayed> {
        let mut store = orcnotes_core::Store::open(&self.env.data).unwrap();
        let envelopes: Vec<Envelope> = store.read(orcnotes_core::sync::outbox::all).unwrap();
        envelopes
            .into_iter()
            .zip(1..)
            .map(|(envelope, seq)| Relayed {
                seq,
                received_at: at.to_owned(),
                envelope,
            })
            .collect()
    }
}

/// A machine that reads the others' operations.
struct Reader {
    env: Env,
}

impl Reader {
    fn new() -> Reader {
        let env = Env::new();
        env.ok(&["init"]);
        Reader { env }
    }

    fn apply(&self, ops: &[Relayed]) -> Applied {
        copies::apply(&self.env.data, B, ops).unwrap()
    }

    fn copy_of(&self, mac: &Mac) -> PathBuf {
        copies::copy_dir(&self.env.data, &mac.uid)
    }

    fn texts(&self, mac: &Mac, sql: &str) -> Vec<String> {
        texts_in(&self.copy_of(mac), sql)
    }
}
