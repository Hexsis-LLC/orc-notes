//! Replaying the workspaces linked here, and this machine's own, in the
//! service's order (sync-service FR-019,
//! [ADR 0028](../../../docs/adr/0028-two-way-replay.md)).
//!
//! This machine applies its own write at once, as an unconfirmed operation
//! with an undo log ([`orcnotes_core::sync::undo`]). A catch-up of this
//! machine's own database commits as it goes, at most [`PER_TRANSACTION`]
//! operations a transaction, its cursor moved at the end ([`Own`]): when
//! another machine's operation of a workspace held here
//! arrives, this machine rewinds its unconfirmed operations of that
//! workspace, applies the arrival, and applies them again on top, each
//! where the service ordered it. Its own operation, relayed back, is
//! confirmed with the service's `seq`, its undo log dropped.
//!
//! Replay keeps the holds an operation recorded as facts and never judges
//! them again: only what keeps the data whole is checked again. An
//! operation whose change is already so applies as nothing, and one that
//! clears a hold that's gone is moot; one that no longer fits is logged as
//! a conflict.

use crate::conflicts::{self, Applied};
use crate::copies::{self, Outcome, Relayed};
use crate::operations::{self, Verdict};
use orcnotes_core::sync::operation::{Envelope, Operation};
use orcnotes_core::sync::undo;
use orcnotes_core::{Error, ErrorCode, Result, Store};
use rusqlite::OptionalExtension;
use std::collections::BTreeMap;
use std::path::Path;

/// A catch-up of this machine's own database: opened at its first
/// operation, it holds the `apply.lock` of the workspaces linked here and a
/// transaction, which commits after [`PER_TRANSACTION`] operations, before
/// an operation applied into a copy ([`Own::commit_so_far`]), and at
/// [`Own::finish`] with the cursor. Dropped unfinished, as when applying
/// fails, it rolls back the open transaction.
pub(crate) struct Own<'a> {
    data: &'a Path,
    lock: Option<std::fs::File>,
    store: Option<Store>,
    /// Per workspace, by global ID, this machine's unconfirmed operations
    /// rewound in this catch-up, oldest first, still to apply again.
    rewound: BTreeMap<String, Vec<undo::Unconfirmed>>,
    /// How many operations the open transaction has applied or confirmed.
    ops: usize,
    /// The time this catch-up stamped its last arrival received, so the
    /// next is stamped strictly later.
    stamped: Option<String>,
}

/// The most operations one transaction of a catch-up applies or confirms
/// here: it commits after them, and before an operation applied into a
/// copy, so an agent's write in another process never waits on a whole
/// page of them (sync-service FR-019, NFR-004; review of PR #210, M2).
pub(crate) const PER_TRANSACTION: usize = 50;

impl<'a> Own<'a> {
    pub(crate) fn new(data: &'a Path) -> Own<'a> {
        Own {
            data,
            lock: None,
            store: None,
            rewound: BTreeMap::new(),
            ops: 0,
            stamped: None,
        }
    }

    /// Counts one more operation into the open transaction, committing
    /// what it applied first when it already holds [`PER_TRANSACTION`].
    fn count(&mut self) -> Result<()> {
        if self.ops >= PER_TRANSACTION {
            self.commit_so_far()?;
        }
        self.ops += 1;
        Ok(())
    }

    fn store(&mut self) -> Result<&mut Store> {
        if self.store.is_none() {
            let lock = copies::lock_copy(&copies::linked_dir(self.data))?;
            let mut store = Store::open(self.data)?;
            store.begin_catch_up()?;
            self.lock = Some(lock);
            self.store = Some(store);
        }
        Ok(self.store.as_mut().expect("opened above"))
    }

    /// Replays `envelope` into this machine's own database, keeping the
    /// holds it recorded as facts, applied here at `applied_at`.
    fn replay(&mut self, envelope: &Envelope, applied_at: &str) -> Result<Result<()>> {
        self.store()?;
        let store = self.store.take().expect("opened above");
        let (store, result) = operations::replay_into_copy(store, envelope, applied_at);
        self.store = Some(store);
        Ok(result)
    }

    /// Applies `envelope`, at its place `seq` in the service's order when
    /// that's known, with its sync conflicts ([`conflicts::apply`]): held
    /// when a conflict holds its session, and logged as a conflict when it
    /// no longer fits.
    fn apply(
        &mut self,
        envelope: &Envelope,
        seq: Option<i64>,
        applied_at: &str,
    ) -> Result<Applied> {
        self.store()?;
        let store = self.store.take().expect("opened above");
        let (store, applied) = conflicts::apply(store, envelope, seq, applied_at);
        self.store = Some(store);
        applied
    }

    /// This machine's own operation, relayed back with the `seq` the service
    /// gave it: confirmed, once every operation before it is applied, and
    /// applied again first when this catch-up rewound it.
    ///
    /// One sent in parts is confirmed at its last part's `seq`, where every
    /// other machine applies it, and applied again whole (review of PR
    /// #210, H).
    pub(crate) fn echo(&mut self, op: &Relayed) -> Result<()> {
        let Some(gid) = op.envelope.workspace.clone() else {
            return Ok(());
        };
        let (id, whole) = match &op.envelope.operation {
            Operation::OperationPart(body) if body.args.part < body.args.parts => {
                return Ok(());
            }
            Operation::OperationPart(body) => (body.args.of.clone(), None),
            _ => (op.envelope.op.clone(), Some(op.envelope.clone())),
        };
        self.count()?;
        let logged: Option<(String, Option<i64>, String)> = self
            .store()?
            .connection()
            .query_row(
                "SELECT state, seq, applied_at FROM sync_applied WHERE op = ?1",
                [&id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let state = match logged {
            Some((state, None, applied_at)) => {
                let rewound = self.rewound.get_mut(&gid).and_then(|ops| {
                    ops.iter()
                        .position(|unconfirmed| unconfirmed.op == id)
                        .map(|at| ops.remove(at))
                });
                match rewound {
                    // Judged again where the service ordered it, at the
                    // time this machine first applied it, which `--since`
                    // selects by (FR-019): a conflict judged ahead of its
                    // number may now fit, and one that applied may not
                    // (review of PR #212, H1).
                    Some(_) => {
                        let whole = match whole {
                            Some(whole) => whole,
                            None => own_whole(self.store()?.connection(), &id)?,
                        };
                        self.apply(&whole, Some(op.seq), &applied_at)?
                            .state()
                            .to_owned()
                    }
                    None if state == "unconfirmed" => "applied".to_owned(),
                    // Applied again since the last arrival as nothing, moot,
                    // or a conflict: the service's number is all it lacks.
                    None => state,
                }
            }
            _ => return Ok(()),
        };
        let key = crate::link::linked_cursor_key(&gid);
        self.store()?.write_unscoped(|tx| {
            undo::confirm(tx, &id, op.seq, &state)?;
            orcnotes_core::sync::conflicts::numbered(tx, &id, op.seq)?;
            copies::advance(tx, &key, op.seq)
        })
    }

    /// Another machine's operation of a workspace held here, linked here
    /// (sync-service FR-040): this machine's unconfirmed operations of it,
    /// which the service orders after it, are rewound first, once per
    /// catch-up. The holds it recorded are kept as facts, as a copy does.
    pub(crate) fn arrive(&mut self, op: &Relayed) -> Result<Outcome> {
        let envelope = &op.envelope;
        let Some(gid) = envelope.workspace.clone() else {
            return Ok(Outcome::Skipped);
        };
        let key = crate::link::linked_cursor_key(&gid);
        // This machine receives it now, whenever it was written or reached
        // the service: `changes --since` and `log --since` select by this
        // (sync-service FR-019), so each arrival is stamped strictly later
        // than the one before, even within one millisecond.
        let applied_at = orcnotes_core::clock::stamp_after(self.stamped.as_deref());
        self.stamped = Some(applied_at.clone());
        self.count()?;
        let store = self.store()?;
        if copies::read_key(store.connection(), &key)?.is_some_and(|seq| op.seq <= seq) {
            return Ok(Outcome::Skipped);
        }
        if undo::state_of(store.connection(), &envelope.op)?.is_some() {
            store.write_unscoped(|tx| copies::advance(tx, &key, op.seq))?;
            return Ok(Outcome::Skipped);
        }
        // A snapshot never replaces a workspace linked here: what this
        // machine wrote to it, its sessions, and its checkout would go
        // (review of PR #209, H1; sync-service FR-041). It applies as
        // nothing, logged.
        if matches!(envelope.operation, Operation::WorkspaceSnapshot(_)) {
            store.write_unscoped(|tx| {
                copies::advance(tx, &key, op.seq)?;
                tx.execute(
                    "INSERT INTO sync_applied (seq, op, workspace, machine, kind, state, applied_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'noop', ?6)
                     ON CONFLICT DO NOTHING",
                    rusqlite::params![
                        op.seq,
                        envelope.op,
                        gid,
                        envelope.machine,
                        envelope.operation.kind(),
                        orcnotes_core::clock::now()
                    ],
                )?;
                Ok(())
            })?;
            return Ok(Outcome::Skipped);
        }
        // A part is kept until the last arrives, which applies the whole.
        let whole = match &envelope.operation {
            Operation::OperationPart(body) => {
                let part = &body.args;
                if part.part < part.parts {
                    let held = format!("part:{}:{}", part.of, part.part);
                    let value = serde_json::json!({"seq": op.seq, "v": body.v, "text": part.text});
                    self.store()?.write_unscoped(|tx| {
                        tx.execute(
                            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                            rusqlite::params![held, value.to_string()],
                        )?;
                        copies::advance(tx, &key, op.seq)
                    })?;
                    return Ok(Outcome::Skipped);
                }
                let held = copies::held_parts(self.store()?.connection(), &part.of)?;
                let mut text = String::new();
                let mut missing = None;
                for number in 1..part.parts {
                    match held.iter().find(|held| held.number == number) {
                        Some(held) => text.push_str(&held.text),
                        None => {
                            missing = Some(number);
                            break;
                        }
                    }
                }
                text.push_str(&part.text);
                match (missing, Envelope::from_json(&text)) {
                    (None, Ok(whole)) if whole.machine == envelope.machine => Some(Ok(whole)),
                    (Some(number), _) => Some(Err(format!(
                        "part {number} of the operation {} never arrived",
                        part.of
                    ))),
                    (None, Ok(whole)) => Some(Err(format!(
                        "the operation {} sent in parts names the machine {}, not the one that sent its parts",
                        part.of, whole.machine
                    ))),
                    (None, Err(error)) => Some(Err(error.message)),
                }
            }
            _ => None,
        };
        let applying = match &whole {
            Some(Ok(whole)) => Some(whole.clone()),
            Some(Err(_)) => None,
            None => Some(envelope.clone()),
        };
        // This machine's unconfirmed operations of the workspace, which the
        // service orders after it, are rewound first, once per transaction.
        // When one can't be, nothing is: the arrival is a conflict here, and
        // the catch-up goes on (review of PR #210, M1).
        let mut unrewound = None;
        if applying.is_some() && !self.rewound.contains_key(&gid) {
            match self.store()?.write_unscoped(|tx| undo::rewind(tx, &gid))? {
                Ok(rewound) => {
                    self.rewound.insert(gid.clone(), rewound);
                }
                Err(why) => unrewound = Some(why),
            }
        }
        let kind = applying.as_ref().map_or_else(
            || envelope.operation.kind(),
            |applying| applying.operation.kind(),
        );
        let applied = match (&applying, &whole, unrewound) {
            (Some(_), _, Some(why)) => Applied::Verdict(Verdict::Conflict(Error::new(
                ErrorCode::Storage,
                format!(
                    "this machine's own operations of the workspace, which the service ordered after it, couldn't be rewound: {why}"
                ),
            ))),
            (Some(applying), _, None) if conflicts::applies_with_conflicts(&kind) => {
                orcnotes_core::sync::scope::with_cursor(&key, op.seq, || {
                    self.apply(applying, Some(op.seq), &applied_at)
                })?
            }
            (Some(applying), _, None) => Applied::Verdict(operations::verdict(
                &kind,
                orcnotes_core::sync::scope::with_cursor(&key, op.seq, || {
                    self.replay(applying, &applied_at)
                })?,
            )),
            (None, Some(Err(why)), _) => Applied::Verdict(Verdict::Conflict(Error::new(
                ErrorCode::Storage,
                why.clone(),
            ))),
            (None, _, _) => Applied::Verdict(Verdict::Applied),
        };
        let state = applied.state();
        self.store()?.write_unscoped(|tx| {
            copies::advance(tx, &key, op.seq)?;
            tx.execute(
                "INSERT INTO sync_applied (seq, op, workspace, machine, kind, state, applied_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT DO NOTHING",
                rusqlite::params![
                    op.seq,
                    envelope.op,
                    gid,
                    envelope.machine,
                    kind,
                    state,
                    applied_at
                ],
            )?;
            if let Operation::OperationPart(body) = &envelope.operation {
                tx.execute(
                    "DELETE FROM sync_state WHERE key LIKE ?1",
                    [format!("part:{}:%", body.args.of)],
                )?;
            }
            Ok(())
        })?;
        match applied {
            Applied::Verdict(Verdict::Conflict(error)) => Ok(Outcome::Ignored(format!(
                "the operation {} from {} in the workspace {gid}, linked here, didn't apply here: {}",
                envelope.op, envelope.machine, error.message
            ))),
            _ => Ok(Outcome::Applied),
        }
    }

    /// Applies again, in order, this machine's operations this catch-up
    /// rewound and the service hasn't relayed back yet, each keeping a new
    /// undo log; moves this machine's cursor to `last`; and commits.
    pub(crate) fn finish(mut self, last: Option<&Relayed>) -> Result<()> {
        if self.store.is_none() && last.is_none() {
            return Ok(());
        }
        self.apply_rewound()?;
        if let Some(last) = last {
            self.store()?
                .write_unscoped(|tx| copies::move_cursor(tx, last))?;
        }
        self.commit()
    }

    /// Commits what the catch-up applied so far, its rewound operations
    /// applied again, before another machine's operation that writes this
    /// machine's own database through a connection of its own, as a
    /// workspace's delete does; a later operation opens a new transaction.
    /// What was committed is skipped if it comes again, so the cursor still
    /// moves only at the end.
    pub(crate) fn commit_so_far(&mut self) -> Result<()> {
        if self.store.is_none() {
            return Ok(());
        }
        self.apply_rewound()?;
        self.commit()
    }

    fn apply_rewound(&mut self) -> Result<()> {
        let rewound = std::mem::take(&mut self.rewound);
        for (gid, ops) in rewound {
            for unconfirmed in ops {
                self.apply_again(&gid, &unconfirmed)?;
            }
        }
        Ok(())
    }

    fn commit(&mut self) -> Result<()> {
        let Some(mut store) = self.store.take() else {
            return Ok(());
        };
        let committed = store.end_catch_up(true);
        self.lock = None;
        self.ops = 0;
        committed
    }

    /// Applies again this machine's rewound operation `unconfirmed` of the
    /// workspace `gid`, from its outbox, still unconfirmed, with a new undo
    /// log: one that no longer applies as it did is logged as nothing,
    /// moot, or a conflict, and keeps no undo log.
    fn apply_again(&mut self, gid: &str, unconfirmed: &undo::Unconfirmed) -> Result<()> {
        let (machine, applied_at): (String, String) = self.store()?.connection().query_row(
            "SELECT machine, applied_at FROM sync_applied WHERE op = ?1",
            [&unconfirmed.op],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let envelope = own_whole(self.store()?.connection(), &unconfirmed.op)?;
        self.store()?.capture_undo();
        let applied = self.apply(&envelope, None, &applied_at);
        let undo = self.store()?.take_undo()?;
        let applied = applied?;
        self.store()?.write_unscoped(|tx| match applied {
            Applied::Verdict(Verdict::Applied) => undo::log_unconfirmed(
                tx,
                &unconfirmed.op,
                gid,
                &machine,
                &unconfirmed.kind,
                &applied_at,
                &undo,
            ),
            other => {
                tx.execute(
                    "UPDATE sync_applied SET state = ?2 WHERE op = ?1",
                    rusqlite::params![unconfirmed.op, other.state()],
                )?;
                Ok(())
            }
        })
    }
}

/// This machine's own operation `op`, whole, from its outbox: one split into
/// parts to send is put back together from them, since its row under `op`
/// then holds only its first part (review of PR #210, H).
fn own_whole(conn: &rusqlite::Connection, op: &str) -> Result<Envelope> {
    let text: String = conn.query_row(
        "SELECT envelope FROM sync_outbox WHERE op = ?1",
        [op],
        |row| row.get(0),
    )?;
    let envelope = Envelope::from_json(&text)?;
    if !matches!(envelope.operation, Operation::OperationPart(_)) {
        return Ok(envelope);
    }
    let mut stmt = conn.prepare(
        "SELECT envelope FROM sync_outbox
          WHERE kind = 'operation.part' AND json_extract(envelope, '$.body.of') = ?1
          ORDER BY machine_seq",
    )?;
    let parts = stmt
        .query_map([op], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut whole = String::new();
    for text in parts {
        if let Operation::OperationPart(body) = Envelope::from_json(&text)?.operation {
            whole.push_str(&body.args.text);
        }
    }
    Envelope::from_json(&whole)
}

impl Drop for Own<'_> {
    fn drop(&mut self) {
        if let Some(store) = self.store.as_mut() {
            let _ = store.end_catch_up(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A catch-up whose transaction is open, holding `ops` operations.
    fn open_with(data: &Path, ops: usize) -> Own<'_> {
        let mut own = Own::new(data);
        own.store().unwrap();
        own.ops = ops;
        own
    }

    mod given_a_transaction_holding_as_many_operations_as_one_applies {
        use super::*;

        #[test]
        fn when_one_more_is_counted_then_the_transaction_commits_first() {
            let data = tempfile::tempdir().unwrap();
            let mut own = open_with(data.path(), PER_TRANSACTION);

            own.count().unwrap();

            assert!(own.store.is_none());
        }
    }

    mod given_a_transaction_holding_fewer_operations_than_one_applies {
        use super::*;

        #[test]
        fn when_one_more_is_counted_then_the_transaction_stays_open() {
            let data = tempfile::tempdir().unwrap();
            let mut own = open_with(data.path(), PER_TRANSACTION - 1);

            own.count().unwrap();

            assert!(own.store.is_some());
        }
    }
}
