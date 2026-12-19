//! Session writes that carry out pending instructions: a write given
//! `--for <instruction>` acknowledges each instruction it names in its own
//! transaction, recording what it wrote as the acknowledgement's evidence
//! (spec FR-052, ADR 0006, ADR 0010).

use crate::error::Result;
use crate::instruction;
use crate::session::Session;
use crate::session_work::{self, WriteOptions, Written};
use crate::workspace::Workspace;
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};

/// What a session write says it carries out: the command, as the evidence
/// names it (such as `log add`), and the pending instructions it names with
/// `--for`, none for a write that names none.
#[derive(Debug, Clone, Copy)]
pub struct CarryOut<'a> {
    pub command: &'a str,
    pub instructions: &'a [&'a str],
}

impl<'a> CarryOut<'a> {
    pub fn new(command: &'a str, instructions: &'a [&'a str]) -> CarryOut<'a> {
        CarryOut {
            command,
            instructions,
        }
    }
}

/// Runs one session write through [`session_work::session_write`], carrying
/// out the instructions `carry_out` names. With none named, it is exactly
/// `session_write`. Otherwise it first refuses while the session's context
/// check is due, then takes the named instructions off the
/// session's pending instructions, refusing an ID that isn't pending with
/// `INSTRUCTION_NOT_PENDING`, and, with `INSTRUCTIONS_PENDING`, a write that
/// leaves any pending start or write instruction unnamed, and acknowledges
/// each named instruction as last due at this write, so the write's count
/// doesn't bring an `every:<N>/<duration>` one due again at once; then it
/// runs the write, and records the command and the rows the write added as
/// each acknowledgement's evidence. Any refusal or error returns before the
/// transaction commits, so a refused write acknowledges nothing.
pub fn session_write_for<T>(
    conn: &Connection,
    workspace: &Workspace,
    acting: &Session,
    options: &WriteOptions<'_>,
    carry_out: &CarryOut<'_>,
    work: impl FnOnce() -> Result<T>,
) -> Result<Written<T>> {
    if carry_out.instructions.is_empty() {
        return session_work::session_write(conn, workspace, acting, options, work);
    }
    // The context check comes first in the order of refusals, before what
    // `--for` refuses (retro-findings FR-120, AC-042).
    crate::context_check::ensure_not_due(conn, workspace, acting)?;
    let carried = instruction::take_carried_out(conn, workspace, acting, carry_out.instructions)?;
    let mark = Mark::read(conn)?;
    let options = options.carrying_out(carry_out.instructions);
    let written = session_work::session_write(conn, workspace, acting, &options, work)?;
    let evidence = mark.evidence(conn, acting, carry_out.command)?;
    instruction::record_carried_out(conn, carried, &evidence)?;
    Ok(written)
}

/// The highest row of each table a session write adds to, read before the
/// write, so the rows above it are the ones the write added: the command's
/// transaction holds the database's write lock, so no other writer adds
/// any.
struct Mark {
    log_line: i64,
    version: i64,
    fog_event: i64,
    workflow_change: i64,
    instruction_event: i64,
    setting_event: i64,
    friction_occurrence: i64,
    friction_policy_event: i64,
    retro: i64,
}

impl Mark {
    fn read(conn: &Connection) -> Result<Mark> {
        let max = |table: &str| -> Result<i64> {
            Ok(conn.query_row(
                &format!("SELECT COALESCE(MAX(id), 0) FROM {table}"),
                [],
                |row| row.get(0),
            )?)
        };
        Ok(Mark {
            log_line: max("log_lines")?,
            version: max("entry_versions")?,
            fog_event: max("fog_events")?,
            workflow_change: max("workflow_changes")?,
            instruction_event: max("instruction_events")?,
            setting_event: max("workspace_setting_events")?,
            friction_occurrence: max("friction_occurrences")?,
            friction_policy_event: max("friction_policy_events")?,
            retro: max("retros")?,
        })
    }

    /// The evidence of a write: `command`, and, for each kind of row the
    /// write added, the rows: `log_lines` (`{row, text}`), `versions`
    /// (`{entry, version}`), `fog` (`{fog, event}`), `workflow_changes`
    /// (`{workflow, change}`), `instruction_events` (`{instruction, event}`),
    /// `workspace_settings` (`{setting, value}`), `friction` (`{key,
    /// occurrence}`, the occurrence's number among the key's, oldest first,
    /// as `friction show` lists them), and `friction_policies` (`{scope,
    /// kind, mode}`, with null `kind` for every kind and null `mode` for a
    /// clear), and `retros` (`{retro}`, such as `r2`). A kind the write added
    /// none of is left out.
    fn evidence(&self, conn: &Connection, acting: &Session, command: &str) -> Result<Value> {
        let mut evidence = Map::new();
        evidence.insert("command".to_owned(), json!(command));
        let mut add = |key: &str, rows: Vec<Value>| {
            if !rows.is_empty() {
                evidence.insert(key.to_owned(), Value::Array(rows));
            }
        };
        add(
            "log_lines",
            rows(
                conn,
                "SELECT id, text FROM log_lines WHERE id > ?1 AND session_id = ?2 ORDER BY id",
                params![self.log_line, acting.id],
                |row| Ok(json!({"row": row.get::<_, i64>(0)?, "text": row.get::<_, String>(1)?})),
            )?,
        );
        add(
            "versions",
            rows(
                conn,
                "SELECT e.number, v.version FROM entry_versions v JOIN entries e ON e.id = v.entry_id
                  WHERE v.id > ?1 ORDER BY v.id",
                params![self.version],
                |row| {
                    Ok(json!({
                        "entry": crate::version::entry_id(row.get(0)?),
                        "version": row.get::<_, i64>(1)?,
                    }))
                },
            )?,
        );
        add(
            "fog",
            rows(
                conn,
                "SELECT f.number, ev.kind FROM fog_events ev JOIN fog_items f ON f.id = ev.fog_id
                  WHERE ev.id > ?1 ORDER BY ev.id",
                params![self.fog_event],
                |row| {
                    Ok(json!({
                        "fog": format!("f{}", row.get::<_, i64>(0)?),
                        "event": row.get::<_, String>(1)?,
                    }))
                },
            )?,
        );
        add(
            "workflow_changes",
            rows(
                conn,
                "SELECT workflow_name, change FROM workflow_changes WHERE id > ?1 ORDER BY id",
                params![self.workflow_change],
                |row| {
                    Ok(json!({
                        "workflow": row.get::<_, String>(0)?,
                        "change": crate::workflow::without_ids(row.get::<_, String>(1)?),
                    }))
                },
            )?,
        );
        add(
            "instruction_events",
            rows(
                conn,
                "SELECT (SELECT i.number FROM instructions i WHERE i.id = e.instruction_id), e.kind
                 FROM instruction_events e WHERE e.id > ?1 ORDER BY e.id",
                params![self.instruction_event],
                |row| {
                    Ok(json!({
                        "instruction": format!("i{}", row.get::<_, i64>(0)?),
                        "event": row.get::<_, String>(1)?,
                    }))
                },
            )?,
        );
        add(
            "workspace_settings",
            rows(
                conn,
                "SELECT setting, new_value FROM workspace_setting_events WHERE id > ?1 ORDER BY id",
                params![self.setting_event],
                |row| {
                    Ok(json!({
                        "setting": row.get::<_, String>(0)?,
                        "value": row.get::<_, Option<i64>>(1)?,
                    }))
                },
            )?,
        );
        add(
            "friction",
            rows(
                conn,
                "SELECT k.key, (SELECT COUNT(*) FROM friction_occurrences n
                                 WHERE n.key_id = o.key_id AND n.id <= o.id)
                   FROM friction_occurrences o JOIN friction_keys k ON k.id = o.key_id
                  WHERE o.id > ?1 ORDER BY o.id",
                params![self.friction_occurrence],
                |row| {
                    Ok(json!({
                        "key": row.get::<_, String>(0)?,
                        "occurrence": row.get::<_, i64>(1)?,
                    }))
                },
            )?,
        );
        add(
            "friction_policies",
            rows(
                conn,
                "SELECT scope, kind, new_mode FROM friction_policy_events WHERE id > ?1 ORDER BY id",
                params![self.friction_policy_event],
                |row| {
                    Ok(json!({
                        "scope": row.get::<_, String>(0)?,
                        "kind": row.get::<_, Option<String>>(1)?,
                        "mode": row.get::<_, Option<String>>(2)?,
                    }))
                },
            )?,
        );
        add(
            "retros",
            rows(
                conn,
                "SELECT number FROM retros WHERE id > ?1 AND session_id = ?2 ORDER BY id",
                params![self.retro, acting.id],
                |row| Ok(json!({"retro": format!("r{}", row.get::<_, i64>(0)?)})),
            )?,
        );
        Ok(Value::Object(evidence))
    }
}

fn rows(
    conn: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
    map: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<Value>,
) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params, map)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
