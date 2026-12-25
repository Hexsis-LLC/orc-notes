//! A machine that reads only full copies ends with what one that read every
//! operation holds, table by table, for every kind of write (prune-old-work
//! AC-001), but for what ADR 0017 names, which [`Lost`] lists.

use super::pages::{id_of, make};
use crate::support::machines::Machine;
use orcnotes_core::sync::group;
use orcnotes_core::workspace;
use rusqlite::types::Value as Column;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::OnceLock;

/// Every row of every table of a database: its table, then what it holds.
type Rows = BTreeSet<(String, String)>;

/// What a full copy leaves out, by ADR 0017.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Lost {
    /// That a session has an instruction from outside its workspace pending,
    /// or acknowledged it.
    AcknowledgementOfAnOutsideInstruction,
    /// Another machine's instruction, which only such a row named.
    AnotherMachinesInstruction,
    /// A retro's link to an instruction from outside its workspace.
    RetroLinkToAnOutsideInstruction,
    /// Which session changed an instruction or a friction policy that is
    /// no workspace's. What it changed, when, and why stay.
    SessionOfAnOutsideChange,
}

/// One writer's work in its own database and in two readers' copies.
struct Read {
    writer: &'static str,
    own: Rows,
    every_operation: Rows,
    only_the_copy: Rows,
    /// What was left out of the rows of the one that read every operation.
    lost: BTreeSet<Lost>,
}

/// The mac, the pc and omarchy, as read by a machine that read every
/// operation, and by one that connected once each of the three had sent full
/// copies and the service had dropped what they replace.
fn read() -> &'static [Read] {
    static READ: OnceLock<Vec<Read>> = OnceLock::new();
    READ.get_or_init(|| {
        let made = make(false);
        let service = &made.service;
        let writers = [
            ("mac", made.mac),
            ("pc", made.pc),
            ("omarchy", made.omarchy),
        ];
        let writers = writers.map(|(name, env)| {
            let uid = id_of(&env);
            (name, Machine { env, uid })
        });
        let early = Machine::reading(service, "early");
        early.sync();
        let mut read: Vec<Read> = Vec::new();
        for (name, writer) in &writers {
            let (every_operation, lost) = rows_in(&early.copy_of(writer));
            read.push(Read {
                writer: name,
                own: Rows::new(),
                every_operation,
                only_the_copy: Rows::new(),
                lost,
            });
        }
        for (_, writer) in &writers {
            writer.env.ok(&["sync", "now"]);
            writer.have_a_round_due(service);
            service.execute("UPDATE machines SET version = '0.10.0'");
            let synced = writer.sync();
            assert!(synced["data"]["dropped"].as_i64() > Some(2_000), "{synced}");
        }
        let late = Machine::reading(service, "late");
        late.sync();
        for (read, (_, writer)) in read.iter_mut().zip(&writers) {
            read.own = rows_in(&writer.env.data).0;
            read.only_the_copy = rows_in(&late.copy_of(writer)).0;
        }
        read
    })
}

/// The rows of `one` that `other` lacks, by their writer.
fn lacking(of: impl Fn(&Read) -> (Rows, &Rows)) -> Vec<(&'static str, (String, String))> {
    let lacking = read().iter().flat_map(|read| {
        let (one, other) = of(read);
        let lacking: Vec<_> = one.difference(other).cloned().collect();
        lacking.into_iter().map(|row| (read.writer, row))
    });
    lacking.collect()
}

mod given_every_kind_of_write_replaced_by_full_copies {
    use super::*;

    /// A row that a replay made otherwise than its writer did is no row of
    /// the writer's.
    #[test]
    fn when_a_new_machine_reads_the_copies_then_it_lacks_no_row_a_reader_of_every_operation_holds()
    {
        let lost = lacking(|read| {
            let told = read.every_operation.intersection(&read.own);
            (told.cloned().collect(), &read.only_the_copy)
        });
        assert_eq!(lost, []);
    }

    #[test]
    fn when_a_new_machine_reads_the_copies_then_it_holds_no_row_its_writer_doesnt() {
        let made_up = lacking(|read| (read.only_the_copy.clone(), &read.own));
        assert_eq!(made_up, []);
    }

    /// The history sets the time omarchy's session `s2` was last active in
    /// its database, which no operation tells, so only that row differs.
    #[test]
    fn then_a_reader_of_every_operation_holds_what_its_writer_does_but_for_one_session() {
        let otherwise = lacking(|read| (read.every_operation.clone(), &read.own));
        let otherwise: Vec<_> = otherwise.iter().map(|(of, row)| (*of, &*row.0)).collect();
        assert_eq!(otherwise, [("omarchy", "sessions")]);
    }

    #[test]
    fn then_the_writes_hold_each_thing_a_full_copy_leaves_out() {
        let lost: BTreeSet<Lost> = read().iter().flat_map(|read| read.lost.clone()).collect();
        let every = [
            Lost::AcknowledgementOfAnOutsideInstruction,
            Lost::AnotherMachinesInstruction,
            Lost::RetroLinkToAnOutsideInstruction,
            Lost::SessionOfAnOutsideChange,
        ];
        assert_eq!(lost, BTreeSet::from(every));
    }
}

/// The tables each database keeps for itself: what it sent, how far it read,
/// and what its own agent saw. A copy of a machine's work holds none of them.
const ITS_OWN: [&str; 9] = [
    "instruction_renumbers",
    "received_machine_shares",
    "refusals",
    "session_check_prints",
    "skill_acks",
    "sync_applied",
    "sync_outbox",
    "sync_state",
    "sync_undo",
];

/// Every row of the work in the database in `dir`, each naming the rows it
/// refers to by what they hold, since two databases number the same rows
/// differently, without what a full copy leaves out, and which of that there
/// was.
fn rows_in(dir: &Path) -> (Rows, BTreeSet<Lost>) {
    let store = orcnotes_core::Store::open(dir).unwrap();
    let conn = store.connection();
    let all = "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'";
    let tables: Vec<String> = column(conn, all);
    let (mut rows, mut lost) = (Rows::new(), BTreeSet::new());
    for table in tables
        .iter()
        .filter(|table| !ITS_OWN.contains(&table.as_str()))
    {
        let left_out: BTreeSet<i64> = left_out(table)
            .into_iter()
            .flat_map(|(which, sql)| {
                let ids = column::<i64>(conn, sql);
                lost.extend((!ids.is_empty()).then_some(which));
                ids
            })
            .collect();
        for id in column::<i64>(conn, &format!("SELECT rowid FROM \"{table}\"")) {
            if !left_out.contains(&id) {
                rows.insert((table.clone(), describe(conn, table, id)));
            }
        }
    }
    // Where each workspace is and what it's linked to, which come after a copy.
    for name in column::<String>(conn, "SELECT name FROM workspaces") {
        let workspace = workspace::find_by_name(conn, &name).unwrap();
        let place = workspace::location(conn, &workspace).unwrap();
        rows.insert(("location".to_owned(), format!("{name}: {place:?}")));
        let gid = format!("SELECT gid FROM workspaces WHERE id = {}", workspace.id);
        let group = group::read(conn, &column::<String>(conn, &gid)[0]).unwrap();
        rows.insert(("group".to_owned(), format!("{name}: {group:?}")));
    }
    let by_a_session = "SELECT 1 FROM instruction_events e JOIN instructions i
                            ON i.id = e.instruction_id
                         WHERE i.workspace_id IS NULL AND e.session_id IS NOT NULL";
    if !column::<i64>(conn, by_a_session).is_empty() {
        lost.insert(Lost::SessionOfAnOutsideChange);
    }
    (rows, lost)
}

/// The rows of `table` that a full copy leaves out whole.
fn left_out(table: &str) -> Option<(Lost, &'static str)> {
    let (which, sql) = match table {
        "pending_instructions" => (
            Lost::AcknowledgementOfAnOutsideInstruction,
            "SELECT p.rowid FROM pending_instructions p JOIN instructions i
                 ON i.id = p.instruction_id WHERE i.workspace_id IS NULL",
        ),
        "instruction_acks" => (
            Lost::AcknowledgementOfAnOutsideInstruction,
            "SELECT a.rowid FROM instruction_acks a JOIN instructions i
                 ON i.id = a.instruction_id WHERE i.workspace_id IS NULL",
        ),
        "retro_links" => (
            Lost::RetroLinkToAnOutsideInstruction,
            "SELECT l.rowid FROM retro_links l JOIN instructions i
                 ON i.id = l.instruction_id WHERE i.workspace_id IS NULL",
        ),
        "instructions" => (
            Lost::AnotherMachinesInstruction,
            "SELECT rowid FROM instructions WHERE owner_machine IS NOT NULL",
        ),
        "instruction_events" => (
            Lost::AnotherMachinesInstruction,
            "SELECT e.rowid FROM instruction_events e JOIN instructions i
                 ON i.id = e.instruction_id WHERE i.owner_machine IS NOT NULL",
        ),
        _ => return None,
    };
    Some((which, sql))
}

fn column<T: rusqlite::types::FromSql>(conn: &rusqlite::Connection, sql: &str) -> Vec<T> {
    let mut rows = conn.prepare(sql).unwrap();
    let rows = rows.query_map([], |row| row.get(0)).unwrap();
    rows.collect::<rusqlite::Result<_>>().unwrap()
}

/// The columns of a change to what is no workspace's that name its session.
const OF_ITS_SESSION: [&str; 4] = ["session_id", "removed_session_id", "op", "written_on"];

/// The references SQLite doesn't know of.
const LOG_MARKS: [&str; 2] = ["next_step_log_mark", "opened_log_mark"];

/// Whether the row holds a change to, or itself is, an instruction or a
/// friction policy that is no workspace's.
fn is_outside(conn: &rusqlite::Connection, table: &str, id: i64) -> bool {
    let outside = match table {
        "instructions" | "friction_policies" | "friction_policy_events" => {
            format!("SELECT workspace_id IS NULL FROM {table} WHERE rowid = {id}")
        }
        "instruction_events" => format!(
            "SELECT i.workspace_id IS NULL FROM instruction_events e
               JOIN instructions i ON i.id = e.instruction_id WHERE e.rowid = {id}"
        ),
        _ => return false,
    };
    column::<bool>(conn, &outside) == [true]
}

/// What only the database that holds a row knows of it.
const ONLY_HERE: [(&str, &str); 3] = [
    ("workspaces", "repo_root"),
    ("workspaces", "received_at"),
    ("machines", "added_at"),
];

fn describe(conn: &rusqlite::Connection, table: &str, id: i64) -> String {
    let refers: BTreeMap<String, String> = conn
        .prepare_cached("SELECT \"from\", \"table\" FROM pragma_foreign_key_list(?1)")
        .unwrap()
        .query_map([table], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let mut row = conn
        .prepare_cached(&format!("SELECT * FROM \"{table}\" WHERE rowid = ?1"))
        .unwrap();
    let columns: Vec<String> = row.column_names().map(str::to_owned).collect();
    let values: Vec<Column> = row
        .query_row([id], |row| {
            (0..columns.len()).map(|at| row.get(at)).collect()
        })
        .unwrap();
    let outside = is_outside(conn, table, id);
    let named = columns.iter().zip(values).filter(|(column, _)| {
        *column != "id"
            && !column.ends_with("applied_at")
            && !ONLY_HERE.contains(&(table, column))
            && !(outside && OF_ITS_SESSION.contains(&column.as_str()))
    });
    let named = named.map(|(column, value)| {
        let target = match refers.get(column) {
            Some(target) => Some(target.as_str()),
            None => LOG_MARKS.contains(&column.as_str()).then_some("log_lines"),
        };
        let value = match (target, value) {
            (Some(target), Column::Integer(id)) => name(conn, target, id),
            (_, Column::Null) => "none".to_owned(),
            (_, Column::Integer(number)) => number.to_string(),
            (_, Column::Real(number)) => number.to_string(),
            (_, Column::Text(text)) => format!("{:?}", without_rows(&text)),
            (_, Column::Blob(_)) => "bytes".to_owned(),
        };
        format!("{column}={value}")
    });
    named.collect::<Vec<_>>().join(" ")
}

/// The row `id` of `table` by its global ID, or by what it holds.
fn name(conn: &rusqlite::Connection, table: &str, id: i64) -> String {
    let gid = conn
        .prepare_cached(&format!("SELECT gid FROM \"{table}\" WHERE id = ?1"))
        .and_then(|mut row| row.query_row([id], |row| row.get::<_, Option<String>>(0)));
    match gid {
        Ok(Some(gid)) => gid,
        Err(rusqlite::Error::QueryReturnedNoRows) => format!("missing {table}"),
        _ => format!("({})", describe(conn, table, id)),
    }
}

/// `text` without what names rows by their numbers in the writer's own
/// database, as `machines::without_rows` does.
fn without_rows(text: &str) -> String {
    let Ok(Value::Object(mut details)) = serde_json::from_str::<Value>(text) else {
        return text.to_owned();
    };
    details.remove("session_write_counts");
    if let Some(Value::Array(lines)) = details.get_mut("log_lines") {
        for line in lines {
            line["row"].take();
        }
    }
    Value::Object(details).to_string()
}
