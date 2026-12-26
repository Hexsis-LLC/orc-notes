//! The outbox: the operations this machine recorded and hasn't sent yet
//! (ADR 0015). Every write on a connected machine records its operation
//! here in its own transaction; the CLI and the app send it (phase 3 of the
//! `sync-service` track), and mark each operation sent with the `seq` the
//! service gave it.

use crate::error::Result;
use rusqlite::{Connection, OptionalExtension};

/// How many operations wait in the outbox, unsent.
pub fn queued(tx: &Connection) -> Result<u64> {
    let exists: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sync_outbox')",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(0);
    }
    let count: i64 = tx.query_row(
        "SELECT COUNT(*) FROM sync_outbox WHERE sent_at IS NULL",
        [],
        |row| row.get(0),
    )?;
    Ok(count as u64)
}

/// Records `operation`, a write that has just run in `tx` on a connected
/// machine, in the outbox, not yet sent, in the write's own transaction:
/// it gives the operation its envelope, with the write scope's operation ID,
/// machine, and time, and the machine's next `machine_seq`. Outside a
/// connected machine's write it records nothing and returns `None`.
pub fn record(
    tx: &Connection,
    workspace: Option<String>,
    operation: crate::sync::operation::Operation,
) -> Result<Option<crate::sync::operation::Envelope>> {
    match crate::sync::scope::op() {
        Some(op) => record_with_op(tx, workspace, operation, op),
        None => Ok(None),
    }
}

/// [`record`] with the operation ID `op`, for a write that records several
/// operations, as connecting records one snapshot per workspace.
pub fn record_with_op(
    tx: &Connection,
    workspace: Option<String>,
    operation: crate::sync::operation::Operation,
    op: String,
) -> Result<Option<crate::sync::operation::Envelope>> {
    use crate::sync::{operation, scope};
    use rusqlite::OptionalExtension;
    let (Some(writer), Some(written_at)) = (scope::writer(), scope::time()) else {
        return Ok(None);
    };
    // A write on this machine's own connection, live or paused, records
    // which service its identity belongs to (workspace-rename FR-004).
    if let Some(service) = &writer.service {
        crate::sync::identity::record(tx, &writer.this.gid, service)?;
    }
    let read = |key: &str| -> Result<i64> {
        Ok(tx
            .query_row(
                "SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = ?1",
                [key],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(0))
    };
    let machine_seq = next_seq(tx, &writer.this.gid)?;
    let envelope = operation::Envelope {
        v: operation::ENVELOPE_VERSION,
        op,
        machine: writer.this.gid.clone(),
        machine_seq,
        workspace,
        schema: crate::schema::SCHEMA_VERSION,
        written_by: crate::VERSION.to_owned(),
        written_at: written_at.clone(),
        base_seq: read("cursor")?,
        operation,
    };
    tx.execute(
        "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            envelope.op,
            envelope.machine,
            envelope.machine_seq,
            envelope.workspace,
            envelope.operation.kind(),
            serde_json::to_string(&envelope)?,
            written_at
        ],
    )?;
    Ok(Some(envelope))
}

/// The next `machine_seq` of the machine `machine`, counted per machine, so
/// a machine with a new identity, as one removed and added again, starts
/// at 1 with no gap.
fn next_seq(tx: &Connection, machine: &str) -> Result<i64> {
    use rusqlite::OptionalExtension;
    let key = format!("machine_seq:{machine}");
    let next = tx
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM sync_state WHERE key = ?1",
            [&key],
            |row| row.get::<_, i64>(0),
        )
        .optional()?
        .unwrap_or(0)
        + 1;
    tx.execute(
        "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key, next.to_string()],
    )?;
    Ok(next)
}

/// What the unsent operations of a machine that connects again become.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backlog {
    /// They wait to be sent, as written: the same machine on the same
    /// service, which keeps its identity, or a first connect.
    Keep,
    /// A fresh first connect: another service, or the same one after the
    /// admin removed this machine (issues #83 and #84). Every unsent
    /// operation is dropped, since the connect's snapshots carry what they
    /// did, and what this machine shared with every service is forgotten, so
    /// it shares everything again, with full snapshots, and a later return to
    /// a service it left is fresh too. Each identity's count goes back to the
    /// last operation it sent, so the next follows it with no gap or repeat,
    /// and a new identity counts from 1.
    Fresh,
}

/// Applies `backlog` to the outbox's unsent operations, in `tx`.
pub fn settle_backlog(tx: &Connection, backlog: &Backlog) -> Result<()> {
    match backlog {
        Backlog::Keep => Ok(()),
        Backlog::Fresh => {
            tx.execute("DELETE FROM sync_outbox WHERE sent_at IS NULL", [])?;
            forget_shares(tx)?;
            tx.execute(
                "DELETE FROM sync_state WHERE key LIKE 'machine_seq:%'
                   AND NOT EXISTS (SELECT 1 FROM sync_outbox
                                    WHERE machine = substr(key, length('machine_seq:') + 1))",
                [],
            )?;
            tx.execute(
                "UPDATE sync_state
                    SET value = (SELECT CAST(MAX(machine_seq) AS TEXT) FROM sync_outbox
                                  WHERE machine = substr(key, length('machine_seq:') + 1))
                  WHERE key LIKE 'machine_seq:%'",
                [],
            )?;
            crate::sync::full_copy::count_afresh(tx)
        }
    }
}

/// Forgets what this machine shared with every service, so its next connect
/// shares everything again.
pub(crate) fn forget_shares(tx: &Connection) -> Result<()> {
    for shared in ["shared:%", "located:%", "grouped:%"] {
        tx.execute("DELETE FROM sync_state WHERE key LIKE ?1", [shared])?;
    }
    Ok(())
}

/// When the newest operation still to be sent was recorded.
pub(crate) fn newest_unsent_at(tx: &Connection) -> Result<Option<String>> {
    let newest = "SELECT MAX(recorded_at) FROM sync_outbox WHERE sent_at IS NULL";
    Ok(tx.query_row(newest, [], |row| row.get(0))?)
}

/// Every operation in the outbox, oldest first.
pub fn all(tx: &Connection) -> Result<Vec<crate::sync::operation::Envelope>> {
    let mut stmt = tx.prepare("SELECT envelope FROM sync_outbox ORDER BY id")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    rows.map(|row| crate::sync::operation::Envelope::from_json(&row?))
        .collect()
}

/// This machine's own operation `op`, whole, from its outbox: one split into
/// parts to send is put back together from them, since its row under `op`
/// then holds only its first part (review of PR #210, H).
pub fn whole(conn: &Connection, op: &str) -> Result<crate::sync::operation::Envelope> {
    crate::sync::operation::Envelope::from_json(&whole_text(conn, op)?)
}

/// [`whole`] as the JSON recorded, whichever release wrote its body.
pub(crate) fn whole_text(conn: &Connection, op: &str) -> Result<String> {
    let (kind, text): (String, String) = conn.query_row(
        "SELECT kind, envelope FROM sync_outbox WHERE op = ?1",
        [op],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if kind != "operation.part" {
        return Ok(text);
    }
    let mut stmt = conn.prepare(
        "SELECT json_extract(envelope, '$.body.text') FROM sync_outbox
          WHERE kind = 'operation.part' AND json_extract(envelope, '$.body.of') = ?1
          ORDER BY machine_seq",
    )?;
    let parts = stmt
        .query_map([op], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(parts.concat())
}

/// An operation waiting to be sent: its ID and its envelope as recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsent {
    pub op: String,
    pub envelope: String,
}

/// Up to `limit` of the machine `machine`'s unsent operations, oldest first.
pub fn unsent(conn: &Connection, machine: &str, limit: usize) -> Result<Vec<Unsent>> {
    let mut stmt = conn.prepare(
        "SELECT op, envelope FROM sync_outbox
          WHERE sent_at IS NULL AND machine = ?1 ORDER BY machine_seq LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(rusqlite::params![machine, limit as i64], |row| {
            Ok(Unsent {
                op: row.get(0)?,
                envelope: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

/// Whether the operation `op` is marked sent.
pub fn is_sent(conn: &Connection, op: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sync_outbox WHERE op = ?1 AND sent_at IS NOT NULL)",
        [op],
        |row| row.get(0),
    )?)
}

/// How many operations wait to be sent, read outside a write.
pub fn waiting(conn: &Connection) -> Result<u64> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sync_outbox')",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(0);
    }
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sync_outbox WHERE sent_at IS NULL",
        [],
        |row| row.get(0),
    )?;
    Ok(count as u64)
}

/// Marks each `(op, seq)` sent at `at`, with the `seq` the service gave it.
pub fn mark_sent(tx: &Connection, sent: &[(String, i64)], at: &str) -> Result<()> {
    for (op, seq) in sent {
        tx.execute(
            "UPDATE sync_outbox SET sent_at = ?2, seq = ?3 WHERE op = ?1 AND sent_at IS NULL",
            rusqlite::params![op, at, seq],
        )?;
    }
    Ok(())
}

/// The `sync_state` key holding when a send last failed, so the CLI skips
/// the network for a while after (spec FR-017). It's this machine's own and
/// never sent (FR-022).
pub const SEND_FAILED_KEY: &str = "send_failed_at";

/// When a send last failed, if one has since none succeeded.
pub fn send_failed_at(conn: &Connection) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [SEND_FAILED_KEY],
            |row| row.get(0),
        )
        .optional()?)
}

/// Records that a send failed at `at`, or, with `None`, that one succeeded.
pub fn set_send_failed_at(tx: &Connection, at: Option<&str>) -> Result<()> {
    match at {
        Some(at) => tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![SEND_FAILED_KEY, at],
        )?,
        None => tx.execute("DELETE FROM sync_state WHERE key = ?1", [SEND_FAILED_KEY])?,
    };
    Ok(())
}

/// The most an operation may be, in bytes of JSON, as the service measures
/// it: one over this is sent in parts. The service never stored one this
/// large, so splitting it never renumbers an operation the service holds
/// (review round 2 of PR #101).
pub const SPLIT_OVER: usize = 256 * 1024;

/// The most of the whole's text one part carries, as its JSON string with
/// escapes counted.
pub const PART_TEXT: usize = 192 * 1024;

/// Splits each of the machine `machine`'s unsent operations over
/// [`SPLIT_OVER`] into `operation.part` operations under it, in its place in
/// the machine's order (review B H1 of PR #101). That includes a snapshot
/// 0.4.0 recorded on connecting, which it never sent. The parts take the
/// operation's `machine_seq` and the next ones, every later unsent operation
/// moves up past them, and the machine's count with them; nothing sent ever
/// moves. A receiver applies the whole once it holds every part. Returns how
/// many operations it split.
pub fn split_oversized(tx: &Connection, machine: &str) -> Result<usize> {
    split_over(tx, machine, SPLIT_OVER, None)
}

/// [`split_oversized`] for the machine `machine`'s unsent operations over
/// `over` bytes, or, with `only`, those of them whose op IDs it lists. A
/// deleted workspace's delete keeps the operations it carries within what
/// one `workspace.delete` holds this way (workspace-delete FR-010). A
/// `workspace.delete` is never split: the service reads its lists. Nor is
/// an operation a recorded `workspace.delete` carries, as when a restored
/// service asks for it again ([`resend_from`]): it goes again whole, under
/// its own op ID, which the service accepts for an operation marked
/// scrubbed (workspace-delete revision 10).
pub fn split_over(
    tx: &Connection,
    machine: &str,
    over: usize,
    only: Option<&[String]>,
) -> Result<usize> {
    use crate::sync::operation::{BODY_VERSION, Body, Envelope, Operation, OperationPart, Writer};
    let only = only.map(|ops| serde_json::Value::from(ops.to_vec()).to_string());
    let mut split = 0;
    loop {
        let found: Option<(i64, i64, String, String)> = tx
            .query_row(
                "SELECT id, machine_seq, envelope, recorded_at FROM sync_outbox
                  WHERE sent_at IS NULL AND machine = ?1 AND kind <> 'workspace.delete'
                    AND length(CAST(envelope AS BLOB)) > ?2
                    AND (?3 IS NULL OR op IN (SELECT value FROM json_each(?3)))
                    AND op NOT IN (
                        SELECT json_extract(carried.value, '$.op')
                          FROM sync_outbox deleting,
                               json_each(deleting.envelope, '$.body.scrubbed_operations') carried
                         WHERE deleting.kind = 'workspace.delete')
                  ORDER BY machine_seq LIMIT 1",
                rusqlite::params![machine, over as i64, only],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        let Some((id, machine_seq, text, recorded_at)) = found else {
            return Ok(split);
        };
        // Read as plain JSON, so a body an earlier release wrote splits too.
        let whole: serde_json::Value = serde_json::from_str(&text)?;
        let chunks = chunks(&text, PART_TEXT);
        let count = chunks.len() as i64;
        // Every later unsent operation moves up past the parts, last first,
        // so no two meet on the unique (machine, machine_seq).
        let later: Vec<(i64, i64, String)> = {
            let mut stmt = tx.prepare(
                "SELECT id, machine_seq, envelope FROM sync_outbox
                  WHERE sent_at IS NULL AND machine = ?1 AND machine_seq > ?2
                  ORDER BY machine_seq DESC",
            )?;
            stmt.query_map(rusqlite::params![machine, machine_seq], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?
        };
        tx.execute("DELETE FROM sync_outbox WHERE id = ?1", [id])?;
        for (later_id, later_seq, later_text) in later {
            let mut envelope: serde_json::Value = serde_json::from_str(&later_text)?;
            let moved = later_seq + count - 1;
            envelope["machine_seq"] = serde_json::Value::from(moved);
            tx.execute(
                "UPDATE sync_outbox SET machine_seq = ?2, envelope = ?3 WHERE id = ?1",
                rusqlite::params![later_id, moved, envelope.to_string()],
            )?;
        }
        let writer: Writer =
            serde_json::from_value(whole["body"]["writer"].clone()).unwrap_or(Writer {
                name: String::new(),
                slot: 0,
                known: Vec::new(),
            });
        let workspace = whole["workspace"].as_str().map(str::to_owned);
        let workspace_name = (whole["kind"] == "workspace.snapshot")
            .then(|| whole["body"]["name"].as_str().map(str::to_owned))
            .flatten();
        let of = whole["op"].as_str().unwrap_or_default().to_owned();
        for (index, chunk) in chunks.into_iter().enumerate() {
            let envelope = Envelope {
                v: crate::sync::operation::ENVELOPE_VERSION,
                // The first part keeps the whole's op ID: a service that
                // stored the whole after a send that timed out takes it as a
                // repeat rather than a conflict (workspace-delete revision 11).
                op: if index == 0 && !of.is_empty() {
                    of.clone()
                } else {
                    crate::sync::scope::new_gid()
                },
                machine: machine.to_owned(),
                machine_seq: machine_seq + index as i64,
                workspace: workspace.clone(),
                schema: whole["schema"]
                    .as_i64()
                    .unwrap_or(crate::schema::SCHEMA_VERSION),
                written_by: whole["written_by"].as_str().unwrap_or_default().to_owned(),
                written_at: whole["written_at"].as_str().unwrap_or_default().to_owned(),
                base_seq: whole["base_seq"].as_i64().unwrap_or(0),
                operation: Operation::OperationPart(Body {
                    scrubbed: None,
                    v: BODY_VERSION,
                    session: None,
                    carry_out: Vec::new(),
                    args: OperationPart {
                        of: of.clone(),
                        part: index as u32 + 1,
                        parts: count as u32,
                        workspace_name: workspace_name.clone(),
                        text: chunk,
                    },
                    new: Default::default(),
                    writer: writer.clone(),
                    expect: Default::default(),
                    effects: Default::default(),
                }),
            };
            tx.execute(
                "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![
                    envelope.op,
                    envelope.machine,
                    envelope.machine_seq,
                    envelope.workspace,
                    "operation.part",
                    serde_json::to_string(&envelope)?,
                    recorded_at
                ],
            )?;
        }
        tx.execute(
            "UPDATE sync_state SET value = CAST(CAST(value AS INTEGER) + ?2 AS TEXT)
              WHERE key = ?1",
            rusqlite::params![format!("machine_seq:{machine}"), count - 1],
        )?;
        split += 1;
    }
}

/// `text` in pieces whose JSON strings, escapes counted, are at most `limit`
/// bytes each, cut only between characters.
pub(crate) fn chunks(text: &str, limit: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut piece = String::new();
    let mut size = 2;
    for c in text.chars() {
        let escaped = match c {
            '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
            c if (c as u32) < 0x20 => 6,
            c => c.len_utf8(),
        };
        if size + escaped > limit && !piece.is_empty() {
            pieces.push(std::mem::take(&mut piece));
            size = 2;
        }
        piece.push(c);
        size += escaped;
    }
    if !piece.is_empty() || pieces.is_empty() {
        pieces.push(piece);
    }
    pieces
}

/// The highest `machine_seq` of the machine `machine`'s sent operations, 0
/// when none is.
pub fn highest_sent(conn: &Connection, machine: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT IFNULL(MAX(machine_seq), 0) FROM sync_outbox
          WHERE machine = ?1 AND sent_at IS NOT NULL",
        [machine],
        |row| row.get(0),
    )?)
}

/// Marks the machine `machine`'s operations from `machine_seq` `from` on
/// unsent again, so they're sent again: the service lost them, as when it
/// was restored from an earlier backup, and answered that it expects `from`
/// next (review B M2 of PR #101). Returns how many it marked.
pub fn resend_from(tx: &Connection, machine: &str, from: i64) -> Result<usize> {
    resend_between(tx, machine, from, i64::MAX)
}

/// [`resend_from`], up to the `machine_seq` `last`.
pub fn resend_between(tx: &Connection, machine: &str, from: i64, last: i64) -> Result<usize> {
    let marked = tx.execute(
        "UPDATE sync_outbox SET sent_at = NULL, seq = NULL
          WHERE machine = ?1 AND machine_seq BETWEEN ?2 AND ?3 AND sent_at IS NOT NULL",
        rusqlite::params![machine, from, last],
    )?;
    if marked > 0 {
        crate::sync::full_copy::unconfirm(tx, machine)?;
    }
    Ok(marked)
}
