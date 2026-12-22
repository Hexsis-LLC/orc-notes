//! The undo log of this machine's unconfirmed operations (sync-service
//! FR-019, [ADR 0028](../../../../docs/adr/0028-two-way-replay.md)).
//!
//! A connected machine applies its own write to a workspace held here at
//! once, as an **Unconfirmed operation**, and logs it in `sync_applied` with
//! no `seq`. Beside it, `sync_undo` keeps the statements that take back
//! every row the write changed, its triggers' changes included, as a JSON
//! array in the order they run. They're recorded by temporary triggers this
//! machine's connection adds to every table, which log the inverse of each
//! insert, update, and delete while a recording is on, SQLite's own undo
//! technique; the database's schema doesn't change. When an operation
//! arrives that the service ordered before own operations already applied,
//! the machine rewinds them through their undo logs, newest first, applies
//! the arrival, and applies them again on top. An own operation is
//! confirmed once the service has numbered it and every operation before it
//! is applied, and its undo log is then dropped.
//!
//! The undo log is local and never sent (FR-022), and leaves out the tables
//! that are this machine's alone: the sync bookkeeping, the skill's
//! acknowledgements, the refusal log, and `session check`'s prints.

use crate::error::{Error, Result};
use crate::sync::scope;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The tables an undo log never records: what stays on this machine, so
/// rewinding an operation never takes back this machine's own bookkeeping.
pub const LOCAL_TABLES: [&str; 8] = [
    "sync_outbox",
    "sync_state",
    "sync_applied",
    "sync_undo",
    "sync_conflicts",
    "skill_acks",
    "refusals",
    "session_check_prints",
];

/// The kinds of operation that change a workspace through no command, so
/// they're never rewound: a workspace's creation, snapshot, location, link,
/// and delete, a part of an operation sent in parts, and an erased one.
const NEVER_REWOUND: [&str; 9] = [
    "workspace.create",
    "workspace.snapshot",
    "machine.snapshot",
    "workspace.locate",
    "workspace.link",
    "workspace.delete",
    "operation.part",
    "operation.erased",
    "scrubbed_operations",
];

/// Whether an operation of `kind` is applied through its command, so it can
/// be rewound and applied again.
pub fn rewindable(kind: &str) -> bool {
    !NEVER_REWOUND.contains(&kind)
}

/// The temporary table the recording triggers log into, on this
/// connection only.
const LOG: &str = "temp.orcnotes_undo";
/// The temporary one-row table whose flag turns the recording triggers on.
const ON: &str = "temp.orcnotes_undo_on";
/// The temporary table of the rows the rewind in progress restored under
/// another row ID, a row outside it having taken theirs: each one's table,
/// the row ID the undo logs name it by, and the one it has now.
const MOVED: &str = "temp.orcnotes_moved";
/// What an undo log's statement ends in before the row ID of its row.
const BY_ROW: &str = " WHERE rowid = ";
/// And before the primary key of a row whose table's key isn't its row ID.
const BY_KEY: &str = " WHERE TRUE AND ";

/// Records every change on `conn` from now, outside [`LOCAL_TABLES`], until
/// [`Recording::changes`] or the recording is dropped. The connection's
/// recording triggers are added the first time.
pub fn record(conn: &Connection) -> Result<Recording<'_>> {
    install(conn)?;
    conn.execute_batch(&format!(
        "DELETE FROM {LOG}; UPDATE {ON} SET recording = 1;"
    ))?;
    Ok(Recording { conn, done: false })
}

/// A recording of changes on a connection.
pub struct Recording<'conn> {
    conn: &'conn Connection,
    done: bool,
}

impl Recording<'_> {
    /// The statements that take back what was recorded, in the order the
    /// changes were made; the recording ends.
    pub fn changes(&mut self) -> Result<Vec<String>> {
        let statements = {
            let mut stmt = self
                .conn
                .prepare(&format!("SELECT statement FROM {LOG} ORDER BY id"))?;
            stmt.query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<Vec<String>>>()?
        };
        self.stop()?;
        Ok(statements)
    }

    fn stop(&mut self) -> Result<()> {
        if !self.done {
            self.done = true;
            self.conn.execute_batch(&format!(
                "UPDATE {ON} SET recording = 0; DELETE FROM {LOG};"
            ))?;
        }
        Ok(())
    }
}

impl Drop for Recording<'_> {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

/// Adds the recording triggers to `conn`, once per connection: on every
/// table but [`LOCAL_TABLES`], an insert logs the delete that takes it back,
/// an update the update that puts back the columns it changed, and only
/// those, so a rewind leaves alone a column a write it doesn't rewind
/// changed since (review of PR #210, L), and a delete the insert that puts
/// the row back, with an update of every column after it in case one of
/// the database's own triggers changes the row it inserts.
///
/// A delete is logged after it, once its foreign keys have acted: the rows
/// it cascades to, and those it clears a reference in, are logged before
/// it, so the undo, newest first, puts the row back before the rows that
/// name it (issue #271).
///
/// The database gives a deleted row's ID to the next row it adds, so what
/// restores a row, and what puts back a reference to one, looks each row ID
/// up in [`MOVED`] as it runs; and a row of a table whose primary key isn't
/// its row ID is named by that key (issue #292).
fn install(conn: &Connection) -> Result<()> {
    let installed: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM temp.sqlite_master WHERE name = 'orcnotes_undo_on')",
        [],
        |row| row.get(0),
    )?;
    if installed {
        return Ok(());
    }
    let tables: Vec<String> = {
        let mut stmt = conn.prepare(
            "SELECT name FROM main.sqlite_master
              WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
        )?;
        stmt.query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut sql = format!(
        "CREATE TEMP TABLE orcnotes_undo (id INTEGER PRIMARY KEY, statement TEXT NOT NULL);
         CREATE TEMP TABLE orcnotes_undo_on (recording INTEGER NOT NULL);
         CREATE TEMP TABLE orcnotes_set_aside (id INTEGER PRIMARY KEY, tbl TEXT NOT NULL, row INTEGER NOT NULL, whole TEXT, refs TEXT NOT NULL, after TEXT);
         CREATE TEMP TABLE orcnotes_moved (tbl TEXT NOT NULL, was INTEGER NOT NULL, now INTEGER NOT NULL, PRIMARY KEY (tbl, was));
         INSERT INTO {ON} (recording) VALUES (0);"
    );
    for table in tables
        .iter()
        .filter(|table| !LOCAL_TABLES.contains(&table.as_str()))
    {
        let columns = columns_of(conn, table)?;
        let alias = rowid_alias(conn, table)?;
        // The columns that hold a row ID, and the table each is of.
        let mut row_ids = references(conn, table)?;
        row_ids.extend(alias.clone().map(|alias| (alias, table.clone())));
        let value = |row: &str, column: &str| match row_ids.get(column) {
            Some(of) => format!(
                "replace('IFNULL((SELECT now FROM {MOVED} WHERE tbl = ''{of}'' AND was = @), @)', '@', quote({row}.\"{column}\"))"
            ),
            None => format!("quote({row}.\"{column}\")"),
        };
        let equal = |row: &str, columns: &[String], between: &str| {
            columns
                .iter()
                .map(|column| format!("'\"{column}\" = ' || {}", value(row, column)))
                .collect::<Vec<_>>()
                .join(&format!(" || '{between}' || "))
        };
        let key: Vec<String> = {
            let mut stmt = conn.prepare("SELECT name FROM pragma_table_info(?1) WHERE pk > 0")?;
            stmt.query_map([table], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        let at = |row: &str| match &alias {
            Some(_) => format!("'{BY_ROW}' || {row}.rowid"),
            None => format!("'{BY_KEY}' || {}", equal(row, &key, " AND ")),
        };
        let names = columns
            .iter()
            .map(|column| format!("\"{column}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let values = columns
            .iter()
            .map(|column| value("OLD", column))
            .collect::<Vec<_>>()
            .join(" || ', ' || ");
        let changed = columns
            .iter()
            .map(|column| {
                format!(
                    "CASE WHEN OLD.\"{column}\" IS NOT NEW.\"{column}\" \
                     THEN ', \"{column}\" = ' || {} ELSE '' END",
                    value("OLD", column)
                )
            })
            .collect::<Vec<_>>()
            .join(" || ");
        let any_changed = columns
            .iter()
            .map(|column| format!("OLD.\"{column}\" IS NOT NEW.\"{column}\""))
            .collect::<Vec<_>>()
            .join(" OR ");
        let when = format!("WHEN (SELECT recording FROM {ON})");
        sql.push_str(&format!(
            "CREATE TEMP TRIGGER \"orcnotes_undo_insert_{table}\" AFTER INSERT ON main.\"{table}\" {when}
             BEGIN INSERT INTO {LOG} (statement)
                 VALUES ('DELETE FROM main.\"{table}\"' || {new}); END;
             CREATE TEMP TRIGGER \"orcnotes_undo_update_{table}\" AFTER UPDATE ON main.\"{table}\" {when} AND ({any_changed})
             BEGIN INSERT INTO {LOG} (statement)
                 VALUES ('UPDATE main.\"{table}\" SET ' || substr({changed}, 3) || {new}); END;
             CREATE TEMP TRIGGER \"orcnotes_undo_delete_{table}\" AFTER DELETE ON main.\"{table}\" {when}
             BEGIN INSERT INTO {LOG} (statement)
                 VALUES ('INSERT INTO main.\"{table}\" ({names}) VALUES (' || {values} || '); '
                         || 'UPDATE main.\"{table}\" SET ' || {all} || {old}); END;",
            new = at("NEW"),
            old = at("OLD"),
            all = equal("OLD", &columns, ", "),
        ));
    }
    conn.execute_batch(&sql)?;
    Ok(())
}

/// What takes back `writes`, each the statements of one write in the order
/// it made its changes: one undo log, newest change first, as JSON.
pub fn undo_of(writes: &[Vec<String>]) -> Result<String> {
    let statements: Vec<&String> = writes.iter().flatten().rev().collect();
    Ok(serde_json::to_string(&statements)?)
}

/// After this machine's own write in progress, recorded by `recording`: when
/// it recorded an operation of a workspace held here that can be rewound,
/// logs it unconfirmed, with no `seq`, beside its undo log.
pub fn keep_own(conn: &Connection, recording: &mut Recording<'_>) -> Result<()> {
    let Some(op) = scope::op() else {
        return Ok(());
    };
    let recorded: Option<(Option<String>, String, String)> = conn
        .query_row(
            "SELECT workspace, kind, machine FROM sync_outbox WHERE op = ?1",
            [&op],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((Some(workspace), kind, machine)) = recorded else {
        return Ok(());
    };
    if !rewindable(&kind) || !held_here(conn, &workspace)? {
        return Ok(());
    }
    let undo = undo_of(&[recording.changes()?])?;
    let applied_at = scope::applied_at().unwrap_or_else(crate::clock::now);
    log_unconfirmed(conn, &op, &workspace, &machine, &kind, &applied_at, &undo)
}

/// Whether the workspace with global ID `gid` is this database's own or
/// linked here, which keeps the machines that link it: not one received
/// before copies existed.
pub fn held_here(conn: &Connection, gid: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT w.received_at IS NULL
                    OR EXISTS (SELECT 1 FROM workspace_links l WHERE l.workspace_id = w.id)
               FROM workspaces w WHERE w.gid = ?1",
            [gid],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(false))
}

/// Logs this machine's operation `op` of `workspace` as unconfirmed, with
/// `undo`, the changeset that takes it back.
pub fn log_unconfirmed(
    conn: &Connection,
    op: &str,
    workspace: &str,
    machine: &str,
    kind: &str,
    applied_at: &str,
    undo: &str,
) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_applied (seq, op, workspace, machine, kind, state, applied_at)
         VALUES (NULL, ?1, ?2, ?3, ?4, 'unconfirmed', ?5)
         ON CONFLICT(op) DO UPDATE SET seq = NULL, state = 'unconfirmed',
                                       applied_at = excluded.applied_at",
        params![op, workspace, machine, kind, applied_at],
    )?;
    conn.execute("DELETE FROM sync_undo WHERE op = ?1", [op])?;
    conn.execute(
        "INSERT INTO sync_undo (op, undo) VALUES (?1, ?2)",
        params![op, undo],
    )?;
    Ok(())
}

/// One of this machine's operations of a workspace the service hasn't
/// numbered yet: unconfirmed, with an undo log, or applied again ahead of
/// the service's number as nothing, moot, or a conflict, or held by one,
/// with none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unconfirmed {
    pub op: String,
    pub kind: String,
    /// How it's logged: `unconfirmed`, `noop`, `moot`, or `conflict`.
    pub state: String,
}

/// This machine's operations of the workspace `gid` the service hasn't
/// numbered yet, in the order it applied them: what a rewind takes back,
/// so each is judged again where the service orders it. One judged a
/// conflict ahead of its number is judged again too (review of PR #212,
/// H1); one a settle dropped isn't.
pub fn unconfirmed(conn: &Connection, gid: &str) -> Result<Vec<Unconfirmed>> {
    let mut stmt = conn.prepare(
        "SELECT op, kind, state FROM sync_applied
          WHERE workspace = ?1 AND seq IS NULL
            AND state IN ('unconfirmed', 'noop', 'moot', 'conflict')
          ORDER BY id",
    )?;
    let ops = stmt
        .query_map([gid], |row| {
            Ok(Unconfirmed {
                op: row.get(0)?,
                kind: row.get(1)?,
                state: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ops)
}

/// Takes back this machine's operations of the workspace `gid` the service
/// hasn't numbered ([`unconfirmed`]) through their undo logs, newest first,
/// dropping each log once applied:
/// the operations it rewound, oldest first, to apply again. A row outside
/// them that names a row it takes back is set aside ([`set_aside`]), and
/// [`put_back`] once the operation that makes that row is applied again. A
/// log that's missing, can't be read, or would break a constraint, or a row
/// that can't be set aside, takes nothing back: the rewind gives why
/// instead (review of PR #210, M1), and the caller stops the workspace's
/// sync here ([`crate::sync::stopped`]). Any other failure fails the
/// rewind.
pub fn rewind(
    conn: &Connection,
    gid: &str,
) -> Result<std::result::Result<Vec<Unconfirmed>, String>> {
    let ops = unconfirmed(conn, gid)?;
    install(conn)?;
    conn.execute_batch("SAVEPOINT orcnotes_rewind")?;
    match or_why(take_back(conn, &ops)) {
        Ok(None) => {
            conn.execute_batch("RELEASE orcnotes_rewind")?;
            Ok(Ok(ops))
        }
        Ok(Some(why)) => {
            conn.execute_batch("ROLLBACK TO orcnotes_rewind; RELEASE orcnotes_rewind")?;
            Ok(Err(why))
        }
        Err(error) => {
            conn.execute_batch("ROLLBACK TO orcnotes_rewind; RELEASE orcnotes_rewind")?;
            Err(error)
        }
    }
}

/// Takes back, through their undo logs, this machine's operations of the
/// workspace `gid` that wait unsent, which a fresh connect abandons
/// (sync-service FR-041, round 1 of #245's review, M3): no other machine
/// ever gets them, so this one drops what they did too, and holds the
/// workspace as the service does. They are the newest of its unconfirmed
/// operations, since this machine sends its own in order. A row that names
/// one they made goes with it. An `operation.part` stands for the whole it's
/// part of. A kind no rewind takes back has no undo log and changed nothing
/// a rewind could: a `workspace.link`'s link row stays, and the connect
/// records the link again from it; a `workspace.locate` changed only keys
/// the fresh connect clears (round 2 of #245's review, M2). Why they can't
/// be taken back, if a rewindable one has no undo log or one doesn't fit,
/// and then nothing is.
pub fn abandon(conn: &Connection, gid: &str) -> Result<std::result::Result<Vec<String>, String>> {
    let rows: Vec<(String, String, Option<String>)> = {
        let mut stmt = conn.prepare(
            "SELECT op, kind, json_extract(envelope, '$.body.of') FROM sync_outbox
              WHERE sent_at IS NULL AND workspace = ?1 ORDER BY id",
        )?;
        stmt.query_map([gid], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    // Each unsent operation, a part as its whole, and whether it must have
    // an undo log.
    let mut unsent: Vec<(String, bool)> = Vec::new();
    for (op, kind, of) in rows {
        let (op, logged) = match (kind.as_str(), of) {
            ("operation.part", Some(of)) => (of, false),
            _ => (op, rewindable(&kind)),
        };
        match unsent.iter_mut().find(|(seen, _)| *seen == op) {
            Some(seen) => seen.1 |= logged,
            None => unsent.push((op, logged)),
        }
    }
    let ops = unconfirmed(conn, gid)?;
    let first = ops
        .iter()
        .position(|op| unsent.iter().any(|(unsent, _)| *unsent == op.op))
        .unwrap_or(ops.len());
    let taken = &ops[first..];
    if let Some(op) = taken
        .iter()
        .find(|op| !unsent.iter().any(|(unsent, _)| *unsent == op.op))
    {
        return Ok(Err(format!(
            "this machine's operation {} reached the service after one that waits unsent",
            op.op
        )));
    }
    if let Some((op, _)) = unsent
        .iter()
        .find(|(op, logged)| *logged && !taken.iter().any(|taken| taken.op == *op))
    {
        return Ok(Err(format!(
            "this machine's operation {op} has no undo log, so it can't be taken back"
        )));
    }
    install(conn)?;
    conn.execute_batch("SAVEPOINT orcnotes_abandon")?;
    let outcome = take_back(conn, taken).and_then(|why| {
        if why.is_none() {
            forget_set_aside(conn)?;
            keep_moved(conn, &ops[..first])?;
            for op in taken {
                conn.execute("DELETE FROM sync_applied WHERE op = ?1", [&op.op])?;
                conn.execute("DELETE FROM sync_undo WHERE op = ?1", [&op.op])?;
            }
        }
        Ok(why)
    });
    match or_why(outcome) {
        Ok(None) => {
            conn.execute_batch("RELEASE orcnotes_abandon")?;
            Ok(Ok(unsent.into_iter().map(|(op, _)| op).collect()))
        }
        Ok(Some(why)) => {
            conn.execute_batch("ROLLBACK TO orcnotes_abandon; RELEASE orcnotes_abandon")?;
            Ok(Err(why))
        }
        Err(error) => {
            conn.execute_batch("ROLLBACK TO orcnotes_abandon; RELEASE orcnotes_abandon")?;
            Err(error)
        }
    }
}

/// Why operations couldn't be taken back, a constraint of the database met
/// anywhere on the way included (issue #301).
fn or_why(taken: Result<Option<String>>) -> Result<Option<String>> {
    match taken {
        Err(error) if error.constraint => Ok(Some(error.message)),
        taken => taken,
    }
}

/// Forgets this machine's unsent operations of the workspace `gid`, leaving
/// what they wrote here.
pub fn forget_unsent(conn: &Connection, gid: &str) -> Result<()> {
    for table in ["sync_undo", "sync_applied"] {
        conn.execute(
            &format!(
                "DELETE FROM {table} WHERE op IN (
                     SELECT IFNULL(json_extract(envelope, '$.body.of'), op) FROM sync_outbox
                      WHERE sent_at IS NULL AND workspace = ?1)"
            ),
            [gid],
        )?;
    }
    Ok(())
}

/// How the statement [`keep_moved`] puts first in an undo log starts.
const KEPT_MOVED: &str = "INSERT OR REPLACE INTO temp.orcnotes_moved ";

/// Keeps where [`abandon`] moved rows ([`MOVED`]) for the undo logs of
/// `kept`, the older operations it leaves, which name those rows by the IDs
/// they had: the newest log starts by saying it again, so a rewind that
/// comes to it follows them there. A row the rewind moved once more by then
/// is followed to where it is now.
fn keep_moved(conn: &Connection, kept: &[Unconfirmed]) -> Result<()> {
    let moved: String = conn.query_row(
        &format!("SELECT json_group_array(json_array(tbl, was, now)) FROM {MOVED}"),
        [],
        |row| row.get(0),
    )?;
    let newest = kept.iter().rev().find(|op| op.state == "unconfirmed");
    let (Some(newest), true) = (newest, moved != "[]") else {
        return Ok(());
    };
    let first = format!(
        "{KEPT_MOVED}(tbl, was, now)
         SELECT value ->> 0, value ->> 1,
                IFNULL((SELECT now FROM {MOVED} WHERE tbl = value ->> 0 AND was = value ->> 2), value ->> 2)
           FROM json_each('{moved}')"
    );
    // A log that can't be read stops the rewind that comes to it.
    conn.execute(
        "UPDATE sync_undo
            SET undo = '[' || json_quote(?2) || iif(json_array_length(undo) = 0, '', ',')
                       || substr(json(undo), 2)
          WHERE op = ?1 AND json_valid(undo)",
        params![newest.op, first],
    )?;
    Ok(())
}

/// Applies the undo logs of `ops`, newest first: why one doesn't fit, if
/// one doesn't. A row whose ID another row took since is restored under a
/// free one, which the rest of the logs then name it by ([`MOVED`]).
fn take_back(conn: &Connection, ops: &[Unconfirmed]) -> Result<Option<String>> {
    conn.execute(&format!("DELETE FROM {MOVED}"), [])?;
    let mut logs: Vec<(&Unconfirmed, Vec<String>)> = Vec::new();
    for op in ops.iter().rev() {
        // Applied as nothing, or held or logged as a conflict ahead of its
        // number, it changed no row.
        if op.state != "unconfirmed" {
            logs.push((op, Vec::new()));
            continue;
        }
        let undo: Option<String> = conn
            .query_row(
                "SELECT undo FROM sync_undo WHERE op = ?1",
                [&op.op],
                |row| row.get(0),
            )
            .optional()?;
        let Some(undo) = undo else {
            return Ok(Some(format!(
                "this machine's operation {} has no undo log, so it can't be rewound",
                op.op
            )));
        };
        match serde_json::from_str(&undo) {
            Ok(statements) => logs.push((op, statements)),
            Err(error) => {
                return Ok(Some(format!(
                    "this machine's operation {} has an undo log that can't be read: {error}",
                    op.op
                )));
            }
        }
    }
    let all: Vec<&str> = logs
        .iter()
        .flat_map(|(_, statements)| statements.iter().map(String::as_str))
        .collect();
    let shifts = shifts(conn, &all)?;
    let mut rest = all.as_slice();
    for (op, statements) in &logs {
        // Only the conflict it raised, or the place a conflict held it in,
        // is taken back.
        if op.state != "unconfirmed" {
            crate::sync::conflicts::release(conn, &op.op)?;
            continue;
        }
        let (moved, statements) = statements.split_at(
            statements
                .iter()
                .take_while(|text| text.starts_with(KEPT_MOVED))
                .count(),
        );
        for statement in moved {
            rest = &rest[1..];
            conn.execute_batch(statement)?;
        }
        // The global ID of each row the log deletes, read before any of its
        // statements runs: the log empties a row's global ID, which a trigger
        // filled in after the insert, before it deletes the row.
        let mut gids = BTreeMap::new();
        for (does, table, row) in statements.iter().filter_map(|text| addressed(text)) {
            if does == Does::Delete
                && !LOCAL_TABLES.contains(&table)
                && has_column(conn, table, "gid")?
            {
                let gid: Option<String> = conn
                    .query_row(
                        &format!("SELECT gid FROM main.\"{table}\" WHERE rowid = ?1"),
                        [now_at(conn, table, row)?],
                        |found| found.get(0),
                    )
                    .optional()?
                    .flatten();
                if let Some(gid) = gid {
                    gids.insert((table, row), gid);
                }
            }
        }
        for statement in statements {
            rest = &rest[1..];
            let mut run = statement.clone();
            if let Some((does, table, row)) = addressed(statement) {
                if does == Does::Restore {
                    // Whatever row had the ID until now is gone, so where it
                    // had moved says nothing of this one.
                    conn.execute(
                        &format!("DELETE FROM {MOVED} WHERE tbl = ?1 AND was = ?2"),
                        params![table, row],
                    )?;
                    if let Some((from, by)) = shifts.get(table)
                        && row >= *from
                    {
                        conn.execute(
                            &format!("INSERT INTO {MOVED} (tbl, was, now) VALUES (?1, ?2, ?3)"),
                            params![table, row, row + by],
                        )?;
                    }
                }
                let now = now_at(conn, table, row)?;
                if does == Does::Delete
                    && let Some(why) = set_aside(conn, table, now, gids.get(&(table, row)), rest)?
                {
                    return Ok(Some(format!(
                        "this machine's operation {} couldn't be rewound: {why}",
                        op.op
                    )));
                }
                run.truncate(run.len() - row.to_string().len());
                run.push_str(&now.to_string());
            } else {
                displace(conn, statement, &op.op)?;
            }
            match run_undo(conn, &run) {
                Ok(()) => {}
                Err(rusqlite::Error::SqliteFailure(failure, message))
                    if failure.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    return Ok(Some(format!(
                        "this machine's operation {} couldn't be rewound through its undo log: {}",
                        op.op,
                        message.unwrap_or_else(|| failure.to_string())
                    )));
                }
                Err(error) => return Err(error.into()),
            }
        }
        conn.execute("DELETE FROM sync_undo WHERE op = ?1", [&op.op])?;
        // A settle's conflict is in this machine's own log, which no undo
        // log records, so rewinding it unsettles the conflict here.
        if op.kind == "sync.settle" {
            crate::sync::conflicts::unsettle(conn, &op.op)?;
        }
    }
    Ok(None)
}

/// What an undo log's statement does to the row it names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Does {
    /// Takes back an insert.
    Delete,
    /// Takes back a delete.
    Restore,
    /// Takes back an update.
    Update,
}

/// What an undo log's statement does, and the table and row ID of its row,
/// when it names the row by its ID.
fn addressed(statement: &str) -> Option<(Does, &str, i64)> {
    let (does, rest) = [
        (Does::Delete, "DELETE FROM main.\""),
        (Does::Restore, "INSERT INTO main.\""),
        (Does::Update, "UPDATE main.\""),
    ]
    .into_iter()
    .find_map(|(does, start)| Some((does, statement.strip_prefix(start)?)))?;
    let row = statement.rsplit_once(BY_ROW)?.1.parse().ok()?;
    Some((does, rest.split_once('"')?.0, row))
}

/// The row ID the row the undo logs name `row` of `table` has now.
fn now_at(conn: &Connection, table: &str, row: i64) -> Result<i64> {
    Ok(conn.query_row(
        &format!("SELECT IFNULL((SELECT now FROM {MOVED} WHERE tbl = ?1 AND was = ?2), ?2)"),
        params![table, row],
        |found| found.get(0),
    )?)
}

/// For each table a row ID that `statements` restore a row under is taken
/// in: the lowest such ID, and how far above it and every later one the
/// rows go back, past every row there, so they keep their order.
fn shifts(conn: &Connection, statements: &[&str]) -> Result<BTreeMap<String, (i64, i64)>> {
    let mut shifts = BTreeMap::new();
    for (does, table, row) in statements.iter().filter_map(|text| addressed(text)) {
        if does != Does::Restore || shifts.get(table).is_some_and(|(from, _)| *from <= row) {
            continue;
        }
        let highest: Option<i64> = conn.query_row(
            &format!(
                "SELECT MAX(rowid) FROM main.\"{table}\"
                  WHERE EXISTS (SELECT 1 FROM main.\"{table}\" WHERE rowid = ?1)"
            ),
            [row],
            |found| found.get(0),
        )?;
        if let Some(highest) = highest {
            shifts.insert(table.to_owned(), (row, highest + 1 - row));
        }
    }
    Ok(shifts)
}

/// Whether `rest`, the undo statements a rewind has still to run, deletes
/// the row that has the row ID `row` of `table` now.
fn goes(conn: &Connection, rest: &[&str], table: &str, row: i64) -> Result<bool> {
    for (does, of, was) in rest.iter().filter_map(|text| addressed(text)) {
        if of == table && does != Does::Update && now_at(conn, table, was)? == row {
            return Ok(does == Does::Delete);
        }
    }
    Ok(false)
}

/// Sets aside whole the row holding the primary key that `statement`, of
/// the undo log of `op`, restores a row under, if a write outside the
/// rewind made one since, as a global instruction's change makes a pending
/// row an acknowledgement removed again: [`put_back`] puts it back once
/// `op` is applied again (issue #292).
fn displace(conn: &Connection, statement: &str, op: &str) -> Result<()> {
    let Some((table, rest)) = statement
        .strip_prefix("INSERT INTO main.\"")
        .and_then(|rest| rest.split_once('"'))
    else {
        return Ok(());
    };
    let Some((_, key)) = rest.rsplit_once(BY_KEY) else {
        return Ok(());
    };
    let held: Option<i64> = conn
        .query_row(
            &format!("SELECT rowid FROM main.\"{table}\" WHERE {key}"),
            [],
            |found| found.get(0),
        )
        .optional()?;
    if let Some(held) = held {
        keep_whole(conn, table, held, None, Some(op))?;
        conn.execute(
            &format!("DELETE FROM main.\"{table}\" WHERE rowid = ?1"),
            [held],
        )?;
    }
    Ok(())
}

/// One column of a row set aside, and the row it named: its table and
/// global ID.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Named {
    column: String,
    table: String,
    /// The column of `table` the row names, `rowid` when it names none.
    to: String,
    gid: String,
}

/// Sets aside the rows outside the operations a rewind takes back that name
/// the row `row` of `table`, which the rewind is about to delete, as a
/// global instruction's pending row names a session this machine started
/// ahead of the service's order (sync-service FR-019; review of PR #210,
/// M1). A row naming it in a column that may be empty keeps its place with
/// the column emptied; one that must name it, by a `NOT NULL` or a `CHECK`,
/// is taken out whole. Each is put back by [`put_back`], naming the row by
/// its global ID, so a row ID the arrival takes meanwhile never receives it.
/// Why it can't be done, if it can't: a row it must find again has no global
/// ID, or a name spans several columns. A row taken out whole that others
/// name, as a checkpoint's items name it, has them set aside in turn. `gid` is the
/// row's global ID, read before its undo log began. A row that `rest`, what
/// the rewind has still to run, deletes itself isn't kept: another row may
/// hold its ID by the time it would be put back (issue #295).
fn set_aside(
    conn: &Connection,
    table: &str,
    row: i64,
    gid: Option<&String>,
    rest: &[&str],
) -> Result<Option<String>> {
    if LOCAL_TABLES.contains(&table) {
        return Ok(None);
    }
    set_aside_naming(conn, table, row, gid, rest, 0)
}

/// How deep [`set_aside_naming`] follows rows taken out whole that other
/// rows name in turn, as a checkpoint's items name it, before it gives up.
const SET_ASIDE_DEPTH: usize = 8;

/// Sets aside each row naming the row `row` of `table`, whose global ID is
/// `gid`: [`set_aside`], `depth` rows below the row the rewind deletes. A
/// row taken out whole has the rows naming it set aside first, put back
/// after it.
fn set_aside_naming(
    conn: &Connection,
    table: &str,
    row: i64,
    gid: Option<&String>,
    rest: &[&str],
    depth: usize,
) -> Result<Option<String>> {
    for (child, from, to, columns) in naming(conn, table)? {
        let rows = named_by(conn, &child, &from, table, &to, row)?;
        if rows.is_empty() {
            continue;
        }
        if columns > 1 {
            return Ok(Some(format!(
                "a row of {child} names the {table} row it takes back through several columns"
            )));
        }
        let mut kept = Vec::new();
        for child_row in rows {
            kept.push((child_row, !goes(conn, rest, &child, child_row)?));
        }
        if gid.is_none() && kept.iter().any(|(_, kept)| *kept) {
            return Ok(Some(format!(
                "a row of {child} names the {table} row it takes back, which has no global ID to name it by again"
            )));
        }
        let named = serde_json::to_string(&[Named {
            column: from.clone(),
            table: table.to_owned(),
            to: to.clone(),
            gid: gid.cloned().unwrap_or_default(),
        }])?;
        for (child_row, kept) in kept {
            if empty(conn, &child, &from, child_row)? {
                if kept {
                    conn.execute(
                        "INSERT INTO temp.orcnotes_set_aside (tbl, row, whole, refs) VALUES (?1, ?2, NULL, ?3)",
                        params![child, child_row, named],
                    )?;
                }
                continue;
            }
            if depth + 1 >= SET_ASIDE_DEPTH {
                return Ok(Some(format!(
                    "a row of {child} names the {table} row it takes back, through more rows naming each other than it follows"
                )));
            }
            if kept {
                let gone = gid.map(|gid| (table, row, gid));
                keep_whole(conn, &child, child_row, gone, None)?;
            }
            let child_gid: Option<String> = if has_column(conn, &child, "gid")? {
                conn.query_row(
                    &format!("SELECT gid FROM main.\"{child}\" WHERE rowid = ?1"),
                    [child_row],
                    |found| found.get(0),
                )?
            } else {
                None
            };
            if let Some(why) =
                set_aside_naming(conn, &child, child_row, child_gid.as_ref(), rest, depth + 1)?
            {
                return Ok(Some(why));
            }
            conn.execute(
                &format!("DELETE FROM main.\"{child}\" WHERE rowid = ?1"),
                [child_row],
            )?;
        }
    }
    Ok(None)
}

/// Keeps the row `row` of `table` whole, to put back once every row it names
/// is there, and once the operation `after` is applied again, if one is
/// given. It names each by its global ID, since the same rewind may take
/// back any of them (round 1 of PR #299's review). `gone` is the row the
/// rewind is deleting, if it names it: its table, row ID, and global ID,
/// which its undo log has emptied by now. A row without a global ID stays
/// named by its row ID.
fn keep_whole(
    conn: &Connection,
    table: &str,
    row: i64,
    gone: Option<(&str, i64, &String)>,
    after: Option<&str>,
) -> Result<()> {
    let keys: Vec<(String, String, String)> = {
        let mut stmt = conn.prepare(
            "SELECT \"from\", \"table\", COALESCE(\"to\", 'rowid') FROM pragma_foreign_key_list(?1)",
        )?;
        stmt.query_map([table], |key| Ok((key.get(0)?, key.get(1)?, key.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut refs = Vec::new();
    for (column, of, to) in keys {
        if !has_column(conn, &of, "gid")? {
            continue;
        }
        let named: Option<(i64, Option<String>)> = conn
            .query_row(
                &format!(
                    "SELECT t.rowid, t.gid FROM main.\"{table}\" c
                       JOIN main.\"{of}\" t ON t.\"{to}\" = c.\"{column}\" WHERE c.rowid = ?1"
                ),
                [row],
                |found| Ok((found.get(0)?, found.get(1)?)),
            )
            .optional()?;
        let gid = named.and_then(|(at, gid)| match gone {
            Some((table, row, gone)) if table == of && row == at => Some(gone.clone()),
            _ => gid,
        });
        if let Some(gid) = gid {
            refs.push(Named {
                column,
                table: of,
                to,
                gid,
            });
        }
    }
    let values = columns_of(conn, table)?
        .iter()
        .map(|column| format!("'{column}', \"{column}\""))
        .collect::<Vec<_>>()
        .join(", ");
    conn.execute(
        &format!(
            "INSERT INTO temp.orcnotes_set_aside (tbl, row, whole, refs, after)
             SELECT ?1, rowid, json_object({values}), ?3, ?4 FROM main.\"{table}\" WHERE rowid = ?2"
        ),
        params![table, row, serde_json::to_string(&refs)?, after],
    )?;
    Ok(())
}

/// Puts back each row [`set_aside`] set aside whose named rows are back,
/// naming each by its global ID, and each [`displace`] did for `op`: called
/// after each operation `op` a rewind took back is applied again. A row
/// taken out whole goes back in its old row ID when that's free, and
/// otherwise in a new one, never replacing a row that's there (review round
/// 2 of PR #210, L); one that no longer fits, as one whose global ID another
/// row holds, is left out, as no machine then holds what it named.
pub fn put_back(conn: &Connection, op: &str) -> Result<()> {
    install(conn)?;
    let aside: Vec<(i64, String, i64, Option<String>, String)> = {
        let mut stmt = conn.prepare(
            "SELECT id, tbl, row, whole, refs FROM temp.orcnotes_set_aside
              WHERE IFNULL(after, ?1) = ?1 ORDER BY id",
        )?;
        stmt.query_map([op], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    'rows: for (id, table, row, whole, refs) in aside {
        let named: Vec<Named> = serde_json::from_str(&refs)?;
        let mut found = Vec::new();
        for named in &named {
            let back: Option<i64> = conn
                .query_row(
                    &format!(
                        "SELECT \"{}\" FROM main.\"{}\" WHERE gid = ?1",
                        named.to, named.table
                    ),
                    [&named.gid],
                    |found| found.get(0),
                )
                .optional()?;
            match back {
                Some(back) => found.push((named.column.clone(), back)),
                None => continue 'rows,
            }
        }
        let put = match &whole {
            None => found.iter().try_for_each(|(column, back)| {
                conn.execute(
                    &format!("UPDATE main.\"{table}\" SET \"{column}\" = ?1 WHERE rowid = ?2"),
                    params![back, row],
                )
                .map(|_| ())
            }),
            Some(whole) => {
                let mut values: serde_json::Map<String, serde_json::Value> =
                    serde_json::from_str(whole)?;
                for (column, back) in &found {
                    values.insert(column.clone(), (*back).into());
                }
                let free: bool = conn.query_row(
                    &format!("SELECT NOT EXISTS (SELECT 1 FROM main.\"{table}\" WHERE rowid = ?1)"),
                    [row],
                    |found| found.get(0),
                )?;
                if !free && let Some(alias) = rowid_alias(conn, &table)? {
                    values.remove(&alias);
                }
                let mut names: Vec<String> =
                    values.keys().map(|name| format!("\"{name}\"")).collect();
                let mut slots: Vec<String> =
                    (1..=values.len()).map(|at| format!("?{at}")).collect();
                let mut bound: Vec<rusqlite::types::Value> =
                    values.values().map(json_value).collect();
                if free {
                    names.push("rowid".to_owned());
                    slots.push(format!("?{}", bound.len() + 1));
                    bound.push(rusqlite::types::Value::Integer(row));
                }
                conn.execute(
                    &format!(
                        "INSERT INTO main.\"{table}\" ({}) VALUES ({})",
                        names.join(", "),
                        slots.join(", ")
                    ),
                    rusqlite::params_from_iter(bound),
                )
                .map(|_| ())
            }
        };
        match put {
            Ok(()) => {}
            Err(rusqlite::Error::SqliteFailure(failure, _))
                if failure.code == rusqlite::ErrorCode::ConstraintViolation => {}
            Err(error) => return Err(error.into()),
        }
        conn.execute("DELETE FROM temp.orcnotes_set_aside WHERE id = ?1", [id])?;
    }
    Ok(())
}

/// The column of `table` that is its row ID's alias, its one `INTEGER
/// PRIMARY KEY`, if it has one.
fn rowid_alias(conn: &Connection, table: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT name FROM pragma_table_info(?1)
              WHERE pk = 1 AND upper(type) = 'INTEGER'
                AND (SELECT COUNT(*) FROM pragma_table_info(?1) WHERE pk > 0) = 1",
            [table],
            |row| row.get(0),
        )
        .optional()?)
}

/// Forgets the rows set aside whose named rows never came back, once every
/// operation a rewind took back is applied again: no machine holds what
/// they named, so they go with it. A checkpoint whose log mark goes is
/// marked at its session's last line before it opened, so the next one
/// doesn't ask again about every line of the session (issue #301).
pub fn forget_set_aside(conn: &Connection) -> Result<()> {
    install(conn)?;
    conn.execute(
        "UPDATE main.checkpoints SET opened_log_mark =
                (SELECT MAX(l.id) FROM main.log_lines l
                  WHERE l.session_id = checkpoints.session_id AND l.written_at <= opened_at)
          WHERE opened_log_mark IS NULL
            AND id IN (SELECT row FROM temp.orcnotes_set_aside
                        WHERE tbl = 'checkpoints' AND whole IS NULL)",
        [],
    )?;
    conn.execute("DELETE FROM temp.orcnotes_set_aside", [])?;
    Ok(())
}

/// A JSON value as SQLite stores it.
fn json_value(value: &serde_json::Value) -> rusqlite::types::Value {
    use rusqlite::types::Value;
    match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(flag) => Value::Integer(i64::from(*flag)),
        serde_json::Value::Number(number) => match number.as_i64() {
            Some(integer) => Value::Integer(integer),
            None => Value::Real(number.as_f64().unwrap_or_default()),
        },
        serde_json::Value::String(text) => Value::Text(text.clone()),
        other => Value::Text(other.to_string()),
    }
}

/// Each foreign key naming `table`, outside [`LOCAL_TABLES`]: the table it's
/// in, its column, the column of `table` it names (its row ID when none),
/// and how many columns the key spans.
fn naming(conn: &Connection, table: &str) -> Result<Vec<(String, String, String, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT m.name, f.\"from\", COALESCE(f.\"to\", 'rowid'),
                (SELECT COUNT(*) FROM pragma_foreign_key_list(m.name) g WHERE g.id = f.id)
           FROM main.sqlite_master m, pragma_foreign_key_list(m.name) f
          WHERE m.type = 'table' AND f.\"table\" = ?1 AND f.seq = 0
          ORDER BY m.name, f.id",
    )?;
    let keys = stmt
        .query_map([table], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<rusqlite::Result<Vec<(String, String, String, i64)>>>()?;
    Ok(keys
        .into_iter()
        .filter(|(child, ..)| !LOCAL_TABLES.contains(&child.as_str()))
        .collect())
}

/// The row IDs of `child` whose `from` names the row `row` of `table`
/// through its column `to`.
fn named_by(
    conn: &Connection,
    child: &str,
    from: &str,
    table: &str,
    to: &str,
    row: i64,
) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT c.rowid FROM main.\"{child}\" c
          WHERE c.\"{from}\" = (SELECT t.\"{to}\" FROM main.\"{table}\" t WHERE t.rowid = ?1)"
    ))?;
    let rows = stmt
        .query_map([row], |found| found.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

fn columns_of(conn: &Connection, table: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid")?;
    let columns = stmt
        .query_map([table], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(columns)
}

/// The columns of `table` that name another row by its row ID, and the
/// table each names.
fn references(conn: &Connection, table: &str) -> Result<BTreeMap<String, String>> {
    let mut stmt =
        conn.prepare("SELECT \"from\", \"table\", \"to\" FROM pragma_foreign_key_list(?1)")?;
    let keys = stmt
        .query_map([table], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<Vec<(String, String, Option<String>)>>>()?;
    let mut references = BTreeMap::new();
    for (from, of, to) in keys {
        let alias = rowid_alias(conn, &of)?;
        if alias.is_some() && (to.is_none() || to == alias) {
            references.insert(from, of);
        }
    }
    Ok(references)
}

fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
        params![table, column],
        |row| row.get(0),
    )?)
}

/// Empties the column `from` of the row `row` of `table`, if the row may do
/// without it: not one a `NOT NULL` or a `CHECK` requires, as a checkpoint's
/// `log_line` item must name its line (issue #301).
fn empty(conn: &Connection, table: &str, from: &str, row: i64) -> Result<bool> {
    let emptied = conn.execute(
        &format!("UPDATE main.\"{table}\" SET \"{from}\" = NULL WHERE rowid = ?1"),
        [row],
    );
    match emptied.map_err(Error::from) {
        Ok(_) => Ok(true),
        Err(error) if error.constraint => Ok(false),
        Err(error) => Err(error),
    }
}

/// Applies an undo log: its statements, in order. A row changed since is
/// put back as the log has it, and one already gone is passed by; a
/// statement that would break a constraint or a foreign key fails it.
pub fn apply_undo(conn: &Connection, undo: &str) -> Result<()> {
    let statements: Vec<String> = serde_json::from_str(undo)?;
    for statement in statements {
        run_undo(conn, &statement).map_err(|error| {
            let error = Error::from(error);
            let shown: String = statement.chars().take(120).collect();
            Error::new(error.code, format!("{} (at `{shown}`)", error.message))
        })?;
    }
    Ok(())
}

/// Runs one statement of an undo log. A session taken back takes this
/// machine's own records of it with it, which no undo log records: the
/// context check's prints, and the conflicts naming its row, which still
/// name it by global ID.
fn run_undo(conn: &Connection, statement: &str) -> rusqlite::Result<()> {
    if let Some((Does::Delete, "sessions", session)) = addressed(statement) {
        conn.execute(
            "DELETE FROM session_check_prints WHERE session_id = ?1",
            [session],
        )?;
        conn.execute(
            "UPDATE sync_conflicts SET session_id = NULL WHERE session_id = ?1",
            [session],
        )?;
    }
    conn.execute_batch(statement)
}

/// Whether a rewind here would take back the insert of the row `rowid` of
/// `table`: an operation of this machine the service hasn't numbered made
/// it, itself or as a settle that applied again what its conflict held. Its
/// undo log goes once it's confirmed, and the row is then final. A log that
/// can't be read takes nothing back.
pub fn takes_back(conn: &Connection, table: &str, rowid: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (
             SELECT 1 FROM sync_undo u,
                    json_each(CASE WHEN json_valid(u.undo) THEN u.undo ELSE '[]' END) s
              WHERE s.value = ?1)",
        [format!("DELETE FROM main.\"{table}\"{BY_ROW}{rowid}")],
        |row| row.get(0),
    )?)
}

/// Confirms this machine's operation `op`: the service numbered it `seq`,
/// and every operation before it is applied. It's logged in `state`, and
/// its undo log goes.
pub fn confirm(conn: &Connection, op: &str, seq: i64, state: &str) -> Result<()> {
    conn.execute(
        "UPDATE sync_applied SET seq = ?2, state = ?3 WHERE op = ?1",
        params![op, seq, state],
    )?;
    conn.execute("DELETE FROM sync_undo WHERE op = ?1", [op])?;
    Ok(())
}

/// The state this machine logs its operation `op` in, if it logs it.
pub fn state_of(conn: &Connection, op: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT state FROM sync_applied WHERE op = ?1",
            [op],
            |row| row.get(0),
        )
        .optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A database whose `child` rows name `parent` rows, both with a row ID
    /// alias, holding the parent `p1` back under row ID 2 and the child
    /// `c2` in row ID 5; and the child `c1`, set aside whole from row ID 5,
    /// naming `p1`.
    fn aside() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE parent (id INTEGER PRIMARY KEY, gid TEXT NOT NULL UNIQUE);
             CREATE TABLE child (id INTEGER PRIMARY KEY, gid TEXT NOT NULL UNIQUE,
                                 parent_id INTEGER NOT NULL REFERENCES parent(id), note TEXT);
             INSERT INTO parent (id, gid) VALUES (2, 'p1');
             INSERT INTO child (id, gid, parent_id, note) VALUES (5, 'c2', 2, 'made in its place');",
        )
        .unwrap();
        install(&conn).unwrap();
        let named = serde_json::json!([{"column": "parent_id", "table": "parent", "to": "id", "gid": "p1"}]);
        let whole = serde_json::json!({"id": 5, "gid": "c1", "parent_id": 1, "note": "set aside"});
        conn.execute(
            "INSERT INTO temp.orcnotes_set_aside (tbl, row, whole, refs) VALUES ('child', 5, ?1, ?2)",
            params![whole.to_string(), named.to_string()],
        )
        .unwrap();
        conn
    }

    fn notes(conn: &Connection) -> Vec<(String, String)> {
        let mut stmt = conn
            .prepare("SELECT gid, note FROM child ORDER BY gid")
            .unwrap();
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// Review round 2 of PR #210, L: the row ID a row set aside whole had
    /// is taken.
    mod given_a_row_set_aside_whole_whose_row_id_is_taken {
        use super::*;

        #[test]
        fn when_it_is_put_back_then_the_row_holding_that_id_stays() {
            let conn = aside();

            put_back(&conn, "op").unwrap();

            let held: String = conn
                .query_row("SELECT gid FROM child WHERE id = 5", [], |row| row.get(0))
                .unwrap();
            assert_eq!(held, "c2");
        }

        #[test]
        fn when_it_is_put_back_then_it_goes_back_under_another_id_naming_its_row() {
            let conn = aside();

            put_back(&conn, "op").unwrap();

            assert_eq!(
                notes(&conn),
                vec![
                    ("c1".to_owned(), "set aside".to_owned()),
                    ("c2".to_owned(), "made in its place".to_owned()),
                ]
            );
        }
    }

    /// Review round 2 of PR #210, L: another row holds the global ID of a
    /// row set aside whole.
    mod given_a_row_set_aside_whole_whose_global_id_another_row_holds {
        use super::*;

        #[test]
        fn when_it_is_put_back_then_the_other_row_stays() {
            let conn = aside();
            conn.execute(
                "INSERT INTO child (id, gid, parent_id, note) VALUES (9, 'c1', 2, 'already here')",
                [],
            )
            .unwrap();

            put_back(&conn, "op").unwrap();

            assert_eq!(
                notes(&conn),
                vec![
                    ("c1".to_owned(), "already here".to_owned()),
                    ("c2".to_owned(), "made in its place".to_owned()),
                ]
            );
        }
    }
}
