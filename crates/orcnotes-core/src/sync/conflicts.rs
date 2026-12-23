//! Sync conflicts (sync-service FR-020,
//! [ADR 0028](../../../../docs/adr/0028-two-way-replay.md)): an operation of
//! a linked workspace that no longer fits where the service ordered it.
//!
//! Each is logged in `sync_conflicts` as `sc<N>`, N the service's sequence
//! number of the conflicting operation, so every machine that replays the
//! same order, its copies included, gives it the same ID. It holds its
//! session: the session's later operations aren't applied but kept with it,
//! in `held_with`, after the conflicting one, until a `sync.settle`
//! operation applies them again in order (`redo`) or lets them go (`drop`).
//!
//! This machine's own operation that conflicts while it's applied again
//! ahead of the service's number is logged at once with a provisional
//! number, below zero, and given its number when the service relays it
//! back. The log is this machine's own: never sent, nor rewound.
//!
//! A switch to another sync service makes every conflict here one from the
//! earlier service ([`from_earlier_service`]): its number and `seq` move
//! below zero, out of the new service's numbers, with `seq` below zero
//! marking it, so it has no `sc<N>`, holds nothing, and nothing settles it
//! (the owner's "Settle first", 2026-12-16). Back on the service that
//! numbered it, it's from that service again once the catch-up there
//! reaches the operation it holds ([`numbered_again`]).

use crate::error::{Error, ErrorCode, Result};
use crate::sync::operation::{Envelope, Operation};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One operation a conflict holds, the conflicting one first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub op: String,
    pub kind: String,
    /// The service's sequence number, once it's known.
    pub seq: Option<i64>,
    /// The operation's envelope, as JSON, to apply again.
    pub envelope: String,
}

/// A sync conflict as this database logs it.
#[derive(Debug, Clone, PartialEq)]
pub struct Conflict {
    /// Its row.
    pub row: i64,
    /// `N` of `sc<N>`; below zero until this machine's own conflicting
    /// operation is numbered by the service.
    pub number: i64,
    /// The conflicting operation.
    pub op: String,
    /// The workspace, by global ID and name.
    pub workspace: String,
    pub workspace_name: String,
    /// The session it holds, by global ID, and its name here when the
    /// session is here.
    pub session: Option<String>,
    pub session_name: Option<String>,
    /// Whether the session is here.
    pub session_here: bool,
    /// The machine the session runs on, by global ID, when it's here and
    /// a resume moved it to one (`sessions.machine_id`).
    pub session_machine: Option<String>,
    /// The machine that wrote the conflicting operation, by global ID.
    pub machine: String,
    /// That machine's name as this database last knew it, for one the
    /// service no longer lists, as after a switch to another service (the
    /// final round of #251's review, L1).
    pub machine_name: Option<String>,
    /// That machine as this database resolves it now, through the
    /// identities its fresh connects took (issue #235), and the session's
    /// machine likewise: every verdict on whose a write is compares these.
    pub machine_now: String,
    pub session_machine_now: Option<String>,
    /// Whether the machine that wrote it is an earlier identity of this
    /// machine that doesn't resolve to it, as one the service still listed
    /// when this machine connected afresh: the conflict holds none of this
    /// machine's writes, and nothing here can settle it (round 3 of #245's
    /// review, L1).
    pub earlier_identity: bool,
    /// Whether it was raised on a sync service this machine has since
    /// switched from: it has no ID, holds nothing, and nothing settles it
    /// (the owner's "Settle first", 2026-12-16).
    pub earlier_service: bool,
    pub kind: String,
    pub code: String,
    pub message: String,
    /// The operations it holds, the conflicting one first.
    pub held: Vec<Held>,
    /// While it's unsettled, the workflow or status one of those operations
    /// names that was deleted, removed or merged since, and what took it
    /// away: "the status 'held' of the workflow 'side', which was merged
    /// into 'open'". A removed row never comes back, so a redo would be
    /// refused at that operation every time (issue #277). None while the
    /// removal isn't final, as this machine's own isn't until the service
    /// numbers it, and in what a catch-up reads, which never asks.
    pub removed: Option<String>,
    pub raised_at: String,
    pub settled_at: Option<String>,
    pub settled_by_op: Option<String>,
    pub settlement: Option<String>,
}

impl Conflict {
    /// Its short ID, `sc<N>`, or none until it's numbered.
    pub fn id(&self) -> Option<String> {
        (self.number > 0 && !self.earlier_service).then(|| format!("sc{}", self.number))
    }

    /// The `sc<N>` it had on the earlier service, for one from there that
    /// was numbered: its conflicting operation's number there.
    pub fn earlier_id(&self) -> Option<String> {
        self.earlier_service
            .then(|| self.held.first().and_then(|held| held.seq))
            .flatten()
            .map(|seq| format!("sc{seq}"))
    }

    /// Whether it's a session's start refused because another machine's
    /// session holds its name. A deleted session keeps its name, so the
    /// start never applies again: it can only be dropped, and the session
    /// started under another name (review round 3 of PR #212, L).
    pub fn is_taken_name(&self) -> bool {
        self.kind == "session.start" && self.code == "SESSION_EXISTS"
    }

    /// Whether it's a write the old machine queued in a session that moved
    /// to another machine before the write was numbered (sync-service
    /// FR-021). It never applies while the session runs elsewhere, so it can
    /// only be dropped.
    pub fn is_moved_session(&self) -> bool {
        self.code == "SESSION_ON_OTHER_MACHINE"
    }

    /// Whether its session runs on a machine other than the one that wrote
    /// the conflicting operation: it moved there after the write, and only
    /// that machine writes in it now (review round 3 of #234, L1).
    pub fn session_moved_away(&self) -> bool {
        self.session_machine_now
            .as_deref()
            .is_some_and(|machine| machine != self.machine_now)
    }

    /// What it holds, for a message: its session, or, with none, a later
    /// share of a switch (round 5 of #268's review, L1).
    pub fn holds(&self) -> String {
        match &self.session {
            Some(_) => format!("session '{}'", self.session_name.as_deref().unwrap_or("?")),
            None => "a later share of the workspace".to_owned(),
        }
    }

    /// Whether it can only be dropped: a taken name's start; a write in a
    /// session that moved to another machine, before the write was numbered
    /// or after, which never applies while the session runs elsewhere
    /// (review round 1 of #234, L2, and round 3, L1); or one holding an
    /// operation that names a workflow or status removed since.
    pub fn drop_only(&self) -> bool {
        self.is_taken_name()
            || self.is_moved_session()
            || self.session_moved_away()
            || self.removed.is_some()
    }

    /// [`Conflict::removed`] when [`Conflict::refusal`] doesn't say it
    /// already, as when the conflict is over something else and a later
    /// operation it holds names the removed row.
    pub fn removed_unsaid(&self) -> Option<&str> {
        self.removed
            .as_deref()
            .filter(|removed| !self.refusal().contains(removed))
    }

    /// The commands that settle it: `--drop` only for one that can only be
    /// dropped, and none for one with no ID.
    pub fn settle_commands(&self) -> Vec<String> {
        let Some(id) = self.id() else {
            return Vec::new();
        };
        let drop = format!("orcnotes sync settle {id} --drop --reason <why>");
        if self.drop_only() {
            vec![drop]
        } else {
            vec![
                format!("orcnotes sync settle {id} --redo --reason <why>"),
                drop,
            ]
        }
    }

    /// Whether it holds the session's later operations from `machine`, by
    /// global ID: those of its own machine, whose agent wrote them knowing
    /// what the refused one did. A session runs on one machine at a time,
    /// so in a session that never moved that's every later operation; in
    /// one that moved, the other machine never saw the refused write, and
    /// its writes apply (ADR 0028, review round 2 of #234, H1). A machine
    /// removed and added again is the same machine under its new identity
    /// (issue #235): `machine` is the writer as [`identity::current_of`]
    /// resolves it.
    ///
    /// [`identity::current_of`]: crate::sync::identity::current_of
    pub fn holds_writes_of(&self, machine: &str) -> bool {
        self.machine_now == machine
    }

    /// Its refusal as shown and in the refusals of writes it holds. A taken
    /// name's says only what happened: the start's own advice is for a name
    /// taken on one machine, and here leads back to the conflict.
    pub fn refusal(&self) -> String {
        if self.is_taken_name() {
            format!(
                "another machine's session holds the name '{}', and names are unique regardless of case, deleted sessions included, so this start never applies",
                self.session_name.as_deref().unwrap_or("?")
            )
        } else {
            self.message.clone()
        }
    }
}

/// The session an operation acts in, by global ID: its acting session, or
/// the session a `session.start` makes.
pub fn session_of(envelope: &Envelope) -> Option<String> {
    if let Operation::SessionStart(body) = &envelope.operation {
        return body.new.gids.first().cloned();
    }
    envelope
        .operation
        .common(|common| common.session.as_ref().map(|session| session.gid.clone()))
}

/// The session name an operation names: a `session.start`'s, or its
/// acting session's as the writer named it.
fn session_name_of(envelope: &Envelope) -> Option<String> {
    if let Operation::SessionStart(body) = &envelope.operation {
        return Some(body.args.name.clone());
    }
    envelope
        .operation
        .common(|common| common.session.as_ref().map(|session| session.was.clone()))
}

/// The unsettled conflict in the workspace `workspace` holding the session
/// `session`'s writes from a machine `holds` accepts, all by global ID, if
/// any.
fn holding(
    conn: &Connection,
    workspace: &str,
    session: &str,
    holds: impl Fn(&Conflict) -> Result<bool>,
) -> Result<Option<Conflict>> {
    for conflict in unsettled_rows(conn)? {
        if !conflict.earlier_service
            && conflict.workspace == workspace
            && conflict.session.as_deref() == Some(session)
            && holds(&conflict)?
        {
            return Ok(Some(conflict));
        }
    }
    Ok(None)
}

/// Whether `envelope` is held: an operation, other than a settle, of a
/// session an unsettled conflict holds. A held one is kept with the
/// conflict, at `seq` when it's known, and the conflict returned.
pub fn hold_if_held(
    conn: &Connection,
    envelope: &Envelope,
    seq: Option<i64>,
) -> Result<Option<Conflict>> {
    if matches!(envelope.operation, Operation::SyncSettle(_)) {
        return Ok(None);
    }
    let (Some(workspace), Some(session)) = (&envelope.workspace, session_of(envelope)) else {
        return Ok(None);
    };
    let writer = crate::sync::identity::current_of(conn, &envelope.machine)?;
    let Some(conflict) = holding(conn, workspace, &session, |conflict| {
        Ok(conflict.holds_writes_of(&writer))
    })?
    else {
        return Ok(None);
    };
    let mut held = conflict.held.clone();
    match held.iter_mut().find(|held| held.op == envelope.op) {
        Some(already) => already.seq = already.seq.or(seq),
        None => held.push(Held {
            op: envelope.op.clone(),
            kind: envelope.operation.kind(),
            seq,
            envelope: serde_json::to_string(envelope)?,
        }),
    }
    conn.execute(
        "UPDATE sync_conflicts SET held_with = ?2 WHERE id = ?1",
        params![conflict.row, serde_json::to_string(&held)?],
    )?;
    Ok(Some(conflict))
}

/// Logs `envelope`, which failed with `error`, as a conflict: numbered
/// `seq` when the service's number is known, and otherwise provisionally.
/// Logging one already logged changes nothing.
pub fn raise(
    conn: &Connection,
    envelope: &Envelope,
    seq: Option<i64>,
    error: &Error,
    raised_at: &str,
) -> Result<()> {
    let Some(workspace) = &envelope.workspace else {
        return Ok(());
    };
    let Some(workspace_id): Option<i64> = conn
        .query_row(
            "SELECT id FROM workspaces WHERE gid = ?1",
            [workspace],
            |row| row.get(0),
        )
        .optional()?
    else {
        return Ok(());
    };
    let session_id: Option<i64> = match session_of(envelope) {
        Some(session) => conn
            .query_row(
                "SELECT id FROM sessions WHERE gid = ?1",
                [&session],
                |row| row.get(0),
            )
            .optional()?,
        None => None,
    };
    let number = match seq {
        Some(seq) => seq,
        None => {
            let lowest: i64 = conn.query_row(
                "SELECT MIN(0, COALESCE(MIN(number), 0)) FROM sync_conflicts",
                [],
                |row| row.get(0),
            )?;
            lowest - 1
        }
    };
    let held = vec![Held {
        op: envelope.op.clone(),
        kind: envelope.operation.kind(),
        seq,
        envelope: serde_json::to_string(envelope)?,
    }];
    // A refusal of the database itself says what clashed in words, never
    // quoting the database (round 5 of #268's review, H5).
    let message = if error.code == ErrorCode::Storage && error.message.starts_with("database error")
    {
        "it clashes with a row this database already holds where the sync service ordered it, so it didn't apply here".to_owned()
    } else {
        error.message.clone()
    };
    conn.execute(
        "INSERT INTO sync_conflicts
             (number, seq, op, workspace_id, session_id, code, message, held_with, raised_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(op) DO NOTHING",
        params![
            number,
            seq.unwrap_or(0),
            envelope.op,
            workspace_id,
            session_id,
            error.code.as_str(),
            message,
            serde_json::to_string(&held)?,
            raised_at
        ],
    )?;
    Ok(())
}

/// Gives this machine's operation `op`, relayed back with the service's
/// `seq`, its number: the conflict it raised provisionally takes `seq` as
/// its number, and a conflict holding it learns its `seq`.
pub fn numbered(conn: &Connection, op: &str, seq: i64) -> Result<()> {
    conn.execute(
        "UPDATE sync_conflicts SET number = ?2, seq = ?2 WHERE op = ?1 AND number < 0 AND seq >= 0",
        params![op, seq],
    )?;
    for conflict in unsettled_rows(conn)? {
        if !conflict.earlier_service
            && conflict
                .held
                .iter()
                .any(|held| held.op == op && held.seq.is_none())
        {
            let held: Vec<Held> = conflict
                .held
                .into_iter()
                .map(|mut held| {
                    if held.op == op {
                        held.seq = Some(seq);
                    }
                    held
                })
                .collect();
            conn.execute(
                "UPDATE sync_conflicts SET held_with = ?2 WHERE id = ?1",
                params![conflict.row, serde_json::to_string(&held)?],
            )?;
        }
    }
    Ok(())
}

/// Makes the conflict from an earlier service that `op` raised current
/// again when the service this machine returns to numbers `op` again at
/// `seq`, the place the conflict holds it at: that service is the one that
/// numbered it, so it's no longer from an earlier service there, and the
/// settle another machine sends there settles it here too, as on every
/// machine that stayed (round 13 of #268's review, H2). One settled before
/// this machine left, here or by the settle another machine sent, is that
/// service's again too, so every machine there holds the same row of it
/// (round 14, the model's move generator). Whether it made one current.
pub fn numbered_again(conn: &Connection, op: &str, seq: i64) -> Result<bool> {
    for conflict in read(conn, "WHERE c.seq < 0", [])? {
        if conflict.earlier_service
            && conflict.op == op
            && conflict
                .held
                .first()
                .is_some_and(|held| held.op == op && held.seq == Some(seq))
        {
            conn.execute(
                "UPDATE sync_conflicts SET number = ?2, seq = ?2 WHERE id = ?1",
                params![conflict.row, seq],
            )?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// Takes back what this machine's operation `op`, judged ahead of the
/// service's number, did to the conflicts, as a rewind of it does: the
/// conflict it raised provisionally goes, and a conflict holding it no
/// longer does, so it's judged again where the service orders it (review
/// of PR #212, H1).
pub fn release(conn: &Connection, op: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_conflicts WHERE op = ?1 AND number < 0 AND seq >= 0",
        [op],
    )?;
    for conflict in unsettled_rows(conn)? {
        if !conflict.earlier_service
            && conflict
                .held
                .iter()
                .any(|held| held.op == op && held.seq.is_none())
        {
            let held: Vec<Held> = conflict
                .held
                .into_iter()
                .filter(|held| !(held.op == op && held.seq.is_none()))
                .collect();
            conn.execute(
                "UPDATE sync_conflicts SET held_with = ?2 WHERE id = ?1",
                params![conflict.row, serde_json::to_string(&held)?],
            )?;
        }
    }
    Ok(())
}

const SELECT: &str = "SELECT c.id, c.number, c.op, w.gid, w.name, s.gid, s.name, c.code,
                             c.message, c.held_with, c.raised_at, c.settled_at,
                             c.settled_by_op, c.settlement,
                             (SELECT m.gid FROM machines m WHERE m.id = s.machine_id),
                             c.seq
                        FROM sync_conflicts c
                        JOIN workspaces w ON w.id = c.workspace_id
                        LEFT JOIN sessions s ON s.id = c.session_id";

fn read(conn: &Connection, filter: &str, args: impl rusqlite::Params) -> Result<Vec<Conflict>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT} {filter} ORDER BY c.number < 0, abs(c.number)"
    ))?;
    let rows = stmt
        .query_map(args, |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, String>(10)?,
                row.get::<_, Option<String>>(11)?,
                row.get::<_, Option<String>>(12)?,
                row.get::<_, Option<String>>(13)?,
                row.get::<_, Option<String>>(14)?,
                row.get::<_, i64>(15)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|row| {
            let held: Vec<Held> = match &row.9 {
                Some(text) => serde_json::from_str(text)?,
                None => Vec::new(),
            };
            let first = held
                .first()
                .map(|held| Envelope::from_json(&held.envelope))
                .transpose()?;
            // The session by its row, or, once a rewind of its start took
            // that row, by its global ID, which its start applied again
            // gives a new row (review of PR #212, L).
            let (session, session_name) = match row.5 {
                Some(session) => (Some(session), row.6),
                None => {
                    let session = first.as_ref().and_then(session_of);
                    let name: Option<String> = match &session {
                        Some(session) => conn
                            .query_row(
                                "SELECT name FROM sessions WHERE gid = ?1",
                                [session],
                                |row| row.get(0),
                            )
                            .optional()?,
                        None => None,
                    };
                    (session, name)
                }
            };
            let session_here = session_name.is_some();
            let machine = first
                .as_ref()
                .map(|envelope| envelope.machine.clone())
                .unwrap_or_default();
            let machine_name: Option<String> = conn
                .query_row(
                    "SELECT name FROM machines WHERE gid = ?1 ORDER BY id DESC LIMIT 1",
                    [&machine],
                    |row| row.get(0),
                )
                .optional()?;
            let machine_now = crate::sync::identity::current_of(conn, &machine)?;
            let earlier_identity = crate::sync::identity::service_of(conn, &machine)?.is_some()
                && !crate::sync::identity::is_this_machine(conn, &machine)?;
            let session_machine_now = row
                .14
                .as_deref()
                .map(|machine| crate::sync::identity::current_of(conn, machine))
                .transpose()?;
            Ok(Conflict {
                row: row.0,
                number: row.1,
                op: row.2,
                workspace: row.3,
                workspace_name: row.4,
                session_here,
                session_machine: row.14,
                session,
                session_name: session_name.or_else(|| first.as_ref().and_then(session_name_of)),
                machine,
                machine_name,
                machine_now,
                session_machine_now,
                earlier_identity,
                earlier_service: row.15 < 0,
                kind: held
                    .first()
                    .map(|held| held.kind.clone())
                    .unwrap_or_default(),
                code: row.7,
                message: row.8,
                held,
                removed: None,
                raised_at: row.10,
                settled_at: row.11,
                settled_by_op: row.12,
                settlement: row.13,
            })
        })
        .collect()
}

/// Every unsettled conflict, numbered ones first, in the service's order.
pub fn unsettled(conn: &Connection) -> Result<Vec<Conflict>> {
    if !super::SHARING {
        return Ok(Vec::new());
    }
    unsettled_rows(conn)?
        .into_iter()
        .map(|conflict| with_removed(conn, conflict))
        .collect()
}

/// [`unsettled`] without what each names that was removed, for a catch-up,
/// which reads them at every operation and never asks.
fn unsettled_rows(conn: &Connection) -> Result<Vec<Conflict>> {
    read(conn, "WHERE c.settled_at IS NULL", [])
}

/// The conflict `sc<number>`, settled or not.
pub fn find(conn: &Connection, number: i64) -> Result<Option<Conflict>> {
    read(conn, "WHERE c.number = ?1", [number])?
        .into_iter()
        .next()
        .map(|conflict| with_removed(conn, conflict))
        .transpose()
}

/// `conflict` with [`Conflict::removed`], when it's one a settle on this
/// service could settle: the first operation it holds that names a removed
/// row decides, and in it a workflow before a status. A later share of the
/// workspace is left out, since its redo merges what it holds row by row.
fn with_removed(conn: &Connection, mut conflict: Conflict) -> Result<Conflict> {
    if conflict.settled_at.is_some() || conflict.earlier_service {
        return Ok(conflict);
    }
    for held in &conflict.held {
        // One this build can't read says so when it's redone, not here.
        let Ok(envelope) = Envelope::from_json(&held.envelope) else {
            continue;
        };
        if matches!(envelope.operation, Operation::WorkspaceSnapshot(_)) {
            continue;
        }
        let mut gids = Vec::new();
        named(&arguments(&envelope)?, &mut gids);
        let mut removals = Vec::new();
        for gid in gids {
            removals.extend(crate::workflow::final_removal_of(conn, &gid)?);
        }
        removals.sort_by_key(|removal| removal.code != ErrorCode::WorkflowNotFound);
        if let Some(first) = removals.into_iter().next() {
            conflict.removed = Some(first.what);
            break;
        }
    }
    Ok(conflict)
}

/// Whether `refusal`, met applying `envelope` again, is over a removed row it
/// names whose removal isn't final here ([`crate::workflow::final_removal_of`]):
/// the service may order that removal where it conflicts, and the row is
/// then back.
pub fn refused_by_unconfirmed_removal(
    conn: &Connection,
    envelope: &Envelope,
    refusal: &Error,
) -> Result<bool> {
    let mut gids = Vec::new();
    named(&arguments(envelope)?, &mut gids);
    for gid in gids {
        let refused = crate::workflow::removal_of(conn, &gid)?.is_some_and(|removal| {
            removal.code == refusal.code && refusal.message.contains(&removal.what)
        });
        if refused {
            return Ok(crate::workflow::final_removal_of(conn, &gid)?.is_none());
        }
    }
    Ok(false)
}

/// The arguments of the command `envelope` records: its body without the
/// fields every body shares ([`Body`](crate::sync::operation::Body)), which
/// name what the write saw rather than what it asks for.
fn arguments(envelope: &Envelope) -> Result<Value> {
    let mut body = serde_json::to_value(envelope)?["body"].take();
    if let Some(fields) = body.as_object_mut() {
        for shared in ["session", "carry_out", "new", "writer", "expect", "effects"] {
            fields.remove(shared);
        }
    }
    Ok(body)
}

/// Adds the global ID of every row `value` names to `gids`.
fn named(value: &Value, gids: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            if let Some(gid) = fields.get("gid").and_then(Value::as_str) {
                gids.push(gid.to_owned());
            }
            fields.values().for_each(|value| named(value, gids));
        }
        Value::Array(values) => values.iter().for_each(|value| named(value, gids)),
        _ => {}
    }
}

/// The conflict an ID such as `sc12` names, refused when it isn't one or
/// no conflict has it.
pub fn find_by_id(conn: &Connection, id: &str) -> Result<Conflict> {
    let number = parse_id(id)?;
    find(conn, number)?.ok_or_else(|| not_found(id))
}

/// The number of a conflict ID such as `sc12`.
pub fn parse_id(id: &str) -> Result<i64> {
    id.strip_prefix("sc")
        .and_then(|number| number.parse::<i64>().ok())
        .filter(|number| *number > 0)
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidInput,
                format!("'{id}' isn't a sync conflict's ID, which is sc and a number, such as sc12; `orcnotes sync show` lists them"),
            )
        })
}

/// The refusal for a conflict ID no conflict here has.
pub fn not_found(id: &str) -> Error {
    Error::new(
        ErrorCode::SyncConflictNotFound,
        format!(
            "no sync conflict here is {id}; `orcnotes sync show` lists the conflicts this machine holds"
        ),
    )
}

/// The unsettled conflicts this machine could settle: numbered ones of its
/// own writes, as `sync settle` judges them, raised neither under an
/// earlier identity nor on an earlier service.
pub fn settleable(conn: &Connection) -> Result<Vec<Conflict>> {
    let mut found = Vec::new();
    for conflict in unsettled(conn)? {
        if conflict.id().is_some()
            && !conflict.earlier_identity
            && crate::sync::identity::is_this_machine(conn, &conflict.machine)?
        {
            found.push(conflict);
        }
    }
    Ok(found)
}

/// What holds a switch from the sync service this machine is paused on to
/// another (the owner's "Settle first", 2026-12-16): the conflicts it
/// could settle there, and its own writes that service hasn't sent back
/// yet, so this machine doesn't know yet whether they conflict there
/// (round 2 of #251's review, M-A).
#[derive(Debug, Default)]
pub struct BeforeSwitch {
    pub conflicts: Vec<Conflict>,
    pub unreturned: Unreturned,
}

impl BeforeSwitch {
    pub fn is_empty(&self) -> bool {
        self.conflicts.is_empty() && self.unreturned.count == 0
    }
}

/// [`BeforeSwitch`] here.
pub fn before_switch(conn: &Connection) -> Result<BeforeSwitch> {
    Ok(BeforeSwitch {
        conflicts: settleable(conn)?,
        unreturned: unreturned(conn)?,
    })
}

/// This machine's own operations that the service it's on hasn't sent back
/// or numbered yet: sent and not back, or conflicting ahead of their
/// number, its own share of a workspace that another machine's replaced
/// first included, whose conflict only its echo raises here. Until they're
/// back, this machine doesn't know whether they conflict there. A stop here keeps some from coming back until it's
/// lifted (round 3 of #251's review, L-2).
#[derive(Debug, Default)]
pub struct Unreturned {
    pub count: i64,
    /// The workspaces, by name, whose sync stopped here with some of them:
    /// they come back once `sync rebuild` goes on from the stop.
    pub stopped: Vec<String>,
    /// Whether this machine stopped at an operation this build can't read,
    /// so none after it comes back until Orc Notes is updated.
    pub update_required: bool,
}

impl Unreturned {
    /// What has to happen on the service, connected, before they come
    /// back, when a stop keeps them: empty otherwise.
    pub fn first(&self) -> String {
        let mut steps = Vec::new();
        if self.update_required {
            steps.push(format!(
                "this machine stopped at an operation this build of Orc Notes can't read, so nothing after it comes back until it's updated: {}",
                crate::updates::newest_release_advice(crate::updates::DELIVERY)
            ));
        }
        if !self.stopped.is_empty() {
            steps.push(format!(
                "the sync of {} stopped here, so its writes come back only once it goes on: run {}",
                self.stopped
                    .iter()
                    .map(|name| format!("'{name}'"))
                    .collect::<Vec<_>>()
                    .join(", "),
                self.stopped
                    .iter()
                    .map(|name| format!("`{}`", crate::sync::stopped::command(name)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        steps.join("; and ")
    }
}

/// The key `sync_state` keeps a stop at an operation this build can't read
/// under (the CLI's `copies::UPDATE_REQUIRED`).
const UPDATE_REQUIRED: &str = "update_required";

/// [`Unreturned`] here.
pub fn unreturned(conn: &Connection) -> Result<Unreturned> {
    if !super::SHARING {
        return Ok(Unreturned::default());
    }
    let mut stmt = conn.prepare(
        "SELECT workspace, COUNT(*) FROM (
             SELECT a.op, a.workspace FROM sync_applied a
               JOIN sync_outbox o ON o.op = a.op
              WHERE a.seq IS NULL AND o.sent_at IS NOT NULL
                AND a.state IN ('unconfirmed', 'noop', 'moot', 'conflict')
             UNION
             SELECT c.op, w.gid FROM sync_conflicts c
               JOIN workspaces w ON w.id = c.workspace_id
              WHERE c.number < 0 AND c.seq = 0 AND c.settled_at IS NULL
             UNION
             SELECT o.op, o.workspace FROM sync_outbox o
               JOIN sync_state s ON s.key = ?1 || o.op
              WHERE o.sent_at IS NOT NULL)
          GROUP BY workspace",
    )?;
    let counts = stmt
        .query_map([crate::sync::awaiting::LOST_PREFIX], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut found = Unreturned::default();
    for (workspace, count) in counts {
        found.count += count;
        if crate::sync::stopped::of(conn, &workspace)?.is_some() {
            let name: Option<String> = conn
                .query_row(
                    "SELECT name FROM workspaces WHERE gid = ?1",
                    [&workspace],
                    |row| row.get(0),
                )
                .optional()?;
            found.stopped.push(name.unwrap_or(workspace));
        }
    }
    found.update_required = found.count > 0
        && conn
            .query_row(
                "SELECT 1 FROM sync_state WHERE key = ?1",
                [UPDATE_REQUIRED],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
    Ok(found)
}

/// What `holding` holds, in words: each conflict with the commands that
/// settle it, and the writes not sent back.
fn held(holding: &BeforeSwitch, from: &str) -> String {
    let mut parts = Vec::new();
    if !holding.conflicts.is_empty() {
        let listed: Vec<String> = holding
            .conflicts
            .iter()
            .filter_map(|conflict| {
                conflict.id().map(|id| {
                    format!(
                        "{id} ({}, workspace '{}': {})",
                        conflict.holds(),
                        conflict.workspace_name,
                        conflict
                            .settle_commands()
                            .iter()
                            .map(|command| format!("`{command}`"))
                            .collect::<Vec<_>>()
                            .join(" or ")
                    )
                })
            })
            .collect();
        parts.push(format!(
            "sync conflicts that only it can settle: {}",
            listed.join(", ")
        ));
    }
    if holding.unreturned.count > 0 {
        parts.push(format!(
            "{} of its own writes that {from} hasn't sent back or numbered yet, so it doesn't know yet whether they conflict there",
            holding.unreturned.count
        ));
    }
    parts.join(", and ")
}

/// Its details: the conflicts' IDs, the writes not sent back and what
/// stops them, the service this machine was on, and whether the connect
/// used its token.
fn details(holding: &BeforeSwitch, from: &str, token_used: bool) -> serde_json::Value {
    let ids: Vec<String> = holding.conflicts.iter().filter_map(Conflict::id).collect();
    serde_json::json!({
        "conflicts": ids,
        "unreturned": holding.unreturned.count,
        "stopped": holding.unreturned.stopped,
        "update_required": holding.unreturned.update_required,
        "service": from,
        "token_used": token_used,
    })
}

/// The refusal of a connect to `to`, at another address than `from`, the
/// service this machine is paused on, while it holds `holding`, before the
/// token is used. `to` may be another service, where nothing could settle
/// a conflict of `from`'s, or `from` moved: this machine can't tell until
/// it uses the token, so it words both (round 2 of #251's review, L2).
pub fn settle_first(holding: &BeforeSwitch, from: &str, to: &str) -> Error {
    let (settle, settle_paused) = if holding.conflicts.is_empty() {
        ("", "")
    } else {
        (
            "settle each conflict it holds then, ",
            "settle each conflict while paused, then ",
        )
    };
    let first = holding.unreturned.first();
    let first = if first.is_empty() {
        String::new()
    } else {
        format!(" Before they come back there, {first}.")
    };
    Error::new(
        ErrorCode::SyncConflictPending,
        format!(
            "this machine is paused on the sync service at {from}, and it holds {}; {to} is another address, so it may be another sync service, where nothing could settle them. Connect to {from} again, with a new connect token from its Machines page ({from}/machines), and run `orcnotes sync now`, so {from} sends back what it took and any conflict that raises shows here; {settle}run `orcnotes sync now` again to send each settle, and then connect here; `orcnotes sync show` gives each conflict.{first} If {from} is gone, or moved to {to}, {settle_paused}ask the user to connect here at their terminal with `--abandon-unsent`: on another service it goes ahead without what {from} never sent back, and if {to} is {from} moved, it drops nothing, and this machine sends its settles there and gets its writes back. Nothing was changed and the connect token is unused",
            held(holding, from)
        ),
    )
    .with_details(details(holding, from, false))
}

/// The refusal of a connect to `url`, which this machine was paused on, now
/// another sync service, while it holds `holding`: the service it was on is
/// gone from this address, and the connect used its token (round 2 of
/// #251's review, M-B).
pub fn service_replaced(holding: &BeforeSwitch, url: &str) -> Error {
    let settle = if holding.conflicts.is_empty() {
        ""
    } else {
        "Settle each conflict while paused, then "
    };
    let ask = if settle.is_empty() { "Ask" } else { "ask" };
    Error::new(
        ErrorCode::SyncConflictPending,
        format!(
            "the sync service at {url} is another one now, and the one this machine was paused on is gone from this address, so nothing can settle its conflicts or send back its writes: it holds {}. {settle}{ask} the user to connect at their terminal with a new connect token from this machine's row on the Machines page ({url}/machines) and `--abandon-unsent`, which goes ahead without what the old service never sent back. This connect used its token, and this machine is still not connected, with nothing shared or renumbered",
            held(holding, "the old service")
        ),
    )
    .with_details(details(holding, url, true))
}

/// Makes every conflict here one from the earlier sync service, as a
/// switch to another service does: each number and `seq` move below every
/// number here, out of the way of the numbers the new service gives, and a
/// `seq` below zero marks it, so it has no ID, holds no session and no
/// operation, and nothing settles it (the owner's "Settle first",
/// 2026-12-16; round 1 of #251's review, M1).
pub fn from_earlier_service(conn: &Connection) -> Result<()> {
    // A later share's conflict a machine takes along unsettled is the
    // sharing machine's to redo or drop, which this one no longer hears of
    // once it reads another service: the share's own operations are passed
    // by here, as either would log them, so a catch-up on a service that
    // numbered them never applies them over the workspace (round 12 of
    // #268's review, seed 742238 of its later-share model).
    let mut stmt = conn.prepare(
        "SELECT held_with FROM sync_conflicts
          WHERE code = 'WORKSPACE_SHARED_FIRST' AND seq >= 0 AND settled_at IS NULL",
    )?;
    let open = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for text in open {
        let Ok(held) = serde_json::from_str::<Vec<Held>>(&text) else {
            continue;
        };
        for held in held {
            if let Ok(envelope) = serde_json::from_str::<Envelope>(&held.envelope)
                && let Operation::WorkspaceSnapshot(body) = &envelope.operation
            {
                crate::sync::later::log_ops(conn, &body.args, &envelope.machine, "noop")?;
            }
        }
    }
    let floor: i64 = conn.query_row(
        "SELECT MIN(0, COALESCE(MIN(number), 0)) FROM sync_conflicts",
        [],
        |row| row.get(0),
    )?;
    conn.execute(
        "UPDATE sync_conflicts SET number = ?1 - id WHERE number > 0",
        [floor],
    )?;
    conn.execute("UPDATE sync_conflicts SET seq = number WHERE seq >= 0", [])?;
    Ok(())
}

/// The unsettled conflict holding this machine's writes in the session with
/// row `session`, if any: a conflict holds only its own machine's
/// ([`Conflict::holds_writes_of`]).
pub fn pending_in(conn: &Connection, session: i64) -> Result<Option<Conflict>> {
    if !super::SHARING {
        return Ok(None);
    }
    let found: Option<(String, String)> = conn
        .query_row(
            "SELECT s.gid, w.gid FROM sessions s JOIN workspaces w ON w.id = s.workspace_id
              WHERE s.id = ?1",
            [session],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    match found {
        // This machine's own, by the rule `sync settle` judges it by, so a
        // conflict that holds a session here can be settled here (round 2
        // of #245's review, M1).
        Some((session, workspace)) => holding(conn, &workspace, &session, |conflict| {
            crate::sync::identity::is_this_machine(conn, &conflict.machine)
        })?
        .map(|conflict| with_removed(conn, conflict))
        .transpose(),
        None => Ok(None),
    }
}

/// Settles the conflict `sc<number>` by the operation `by_op`, at `at`:
/// with `drop`, its held operations are logged dropped. A conflict already
/// settled by `by_op` is left as it is; one settled otherwise refuses with
/// `NO_CHANGE`.
pub fn settle(
    conn: &Connection,
    number: i64,
    settlement: &str,
    by_op: Option<&str>,
    at: &str,
) -> Result<Conflict> {
    let id = format!("sc{number}");
    let conflict = find(conn, number)?.ok_or_else(|| not_found(&id))?;
    if conflict.settled_at.is_some() {
        if by_op.is_some() && conflict.settled_by_op.as_deref() == by_op {
            return Ok(conflict);
        }
        return Err(Error::new(
            ErrorCode::NoChange,
            format!(
                "{id} was already settled ({}) at {}",
                conflict.settlement.as_deref().unwrap_or("?"),
                conflict.settled_at.as_deref().unwrap_or("?")
            ),
        ));
    }
    conn.execute(
        "UPDATE sync_conflicts SET settled_at = ?2, settled_by_op = ?3, settlement = ?4
          WHERE id = ?1",
        params![conflict.row, at, by_op, settlement],
    )?;
    if settlement == "drop" {
        for held in &conflict.held {
            conn.execute(
                "UPDATE sync_applied SET state = 'dropped' WHERE op = ?1",
                [&held.op],
            )?;
            // A later share's own operations are let go with it (round 10
            // of #268's review, R10-H1).
            if let Ok(envelope) = serde_json::from_str::<Envelope>(&held.envelope)
                && let Operation::WorkspaceSnapshot(body) = &envelope.operation
            {
                crate::sync::later::log_ops(conn, &body.args, &envelope.machine, "dropped")?;
            }
        }
    }
    Ok(conflict)
}

/// Names `by_op` as the operation that settled `sc<number>`, once this
/// machine's own settle has its ID.
pub fn settled_by(conn: &Connection, number: i64, by_op: &str) -> Result<()> {
    conn.execute(
        "UPDATE sync_conflicts SET settled_by_op = ?2 WHERE number = ?1",
        params![number, by_op],
    )?;
    Ok(())
}

/// Takes back the settle `by_op` did, as rewinding it does: the conflict
/// is unsettled again, and its held operations held again.
pub fn unsettle(conn: &Connection, by_op: &str) -> Result<()> {
    let settled = read(conn, "WHERE c.settled_by_op = ?1", [by_op])?;
    for conflict in settled {
        conn.execute(
            "UPDATE sync_conflicts SET settled_at = NULL, settled_by_op = NULL, settlement = NULL
              WHERE id = ?1",
            [conflict.row],
        )?;
        for held in &conflict.held {
            conn.execute(
                "UPDATE sync_applied SET state = 'conflict' WHERE op = ?1",
                [&held.op],
            )?;
        }
    }
    Ok(())
}
