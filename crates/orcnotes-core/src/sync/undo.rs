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
         INSERT INTO {ON} (recording) VALUES (0);"
    );
    for table in tables
        .iter()
        .filter(|table| !LOCAL_TABLES.contains(&table.as_str()))
    {
        let columns: Vec<String> = {
            let mut stmt = conn.prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid")?;
            stmt.query_map([table], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        let set = |row: &str| {
            columns
                .iter()
                .map(|column| format!("'\"{column}\" = ' || quote({row}.\"{column}\")"))
                .collect::<Vec<_>>()
                .join(" || ', ' || ")
        };
        let names = columns
            .iter()
            .map(|column| format!("\"{column}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let values = columns
            .iter()
            .map(|column| format!("quote(OLD.\"{column}\")"))
            .collect::<Vec<_>>()
            .join(" || ', ' || ");
        let changed = columns
            .iter()
            .map(|column| {
                format!(
                    "CASE WHEN OLD.\"{column}\" IS NOT NEW.\"{column}\" \
                     THEN ', \"{column}\" = ' || quote(OLD.\"{column}\") ELSE '' END"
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
                 VALUES ('DELETE FROM main.\"{table}\" WHERE rowid = ' || NEW.rowid); END;
             CREATE TEMP TRIGGER \"orcnotes_undo_update_{table}\" AFTER UPDATE ON main.\"{table}\" {when} AND ({any_changed})
             BEGIN INSERT INTO {LOG} (statement)
                 VALUES ('UPDATE main.\"{table}\" SET ' || substr({changed}, 3) || ' WHERE rowid = ' || NEW.rowid); END;
             CREATE TEMP TRIGGER \"orcnotes_undo_delete_{table}\" BEFORE DELETE ON main.\"{table}\" {when}
             BEGIN INSERT INTO {LOG} (statement)
                 VALUES ('INSERT INTO main.\"{table}\" (rowid, {names}) VALUES (' || OLD.rowid || ', ' || {values} || '); '
                         || 'UPDATE main.\"{table}\" SET ' || {old} || ' WHERE rowid = ' || OLD.rowid); END;",
            old = set("OLD"),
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
/// the operations it rewound, oldest first, to apply again. A log that's
/// missing, can't be read, or would break a constraint or a foreign key, as
/// when a write that's never rewound, such as a global instruction's
/// pending row, still names a row the log deletes, takes nothing back: the
/// rewind gives why instead (review of PR #210, M1), and the caller logs
/// the arrival as a conflict. Any other failure fails the rewind.
pub fn rewind(
    conn: &Connection,
    gid: &str,
) -> Result<std::result::Result<Vec<Unconfirmed>, String>> {
    let ops = unconfirmed(conn, gid)?;
    conn.execute_batch("SAVEPOINT orcnotes_rewind")?;
    match take_back(conn, &ops) {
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

/// Applies the undo logs of `ops`, newest first: why one doesn't fit, if
/// one doesn't.
fn take_back(conn: &Connection, ops: &[Unconfirmed]) -> Result<Option<String>> {
    for op in ops.iter().rev() {
        // Applied as nothing, or held or logged as a conflict ahead of its
        // number, it changed no row: only the conflict it raised, or the
        // place a conflict held it in, is taken back.
        if op.state != "unconfirmed" {
            crate::sync::conflicts::release(conn, &op.op)?;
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
        let statements: Vec<String> = match serde_json::from_str(&undo) {
            Ok(statements) => statements,
            Err(error) => {
                return Ok(Some(format!(
                    "this machine's operation {} has an undo log that can't be read: {error}",
                    op.op
                )));
            }
        };
        for statement in statements {
            match run_undo(conn, &statement) {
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
    if let Some(session) = statement
        .strip_prefix("DELETE FROM main.\"sessions\" WHERE rowid = ")
        .and_then(|rowid| rowid.trim().parse::<i64>().ok())
    {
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
