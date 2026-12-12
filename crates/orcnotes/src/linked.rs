//! Replaying the workspaces linked here, and this machine's own, in the
//! service's order (sync-service FR-019,
//! [ADR 0028](../../../docs/adr/0028-two-way-replay.md)).
//!
//! This machine applies its own write at once, as an unconfirmed operation
//! with an undo log ([`orcnotes_core::sync::undo`]). A catch-up of this
//! machine's own database runs in one transaction, its cursor included
//! ([`Own`]): when another machine's operation of a workspace held here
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
/// operation, it holds the `apply.lock` of the workspaces linked here and
/// one transaction, which [`Own::finish`] commits with the cursor. Dropped
/// unfinished, as when applying fails, it rolls everything back.
pub(crate) struct Own<'a> {
    data: &'a Path,
    lock: Option<std::fs::File>,
    store: Option<Store>,
    /// Per workspace, by global ID, this machine's unconfirmed operations
    /// rewound in this catch-up, oldest first, still to apply again.
    rewound: BTreeMap<String, Vec<undo::Unconfirmed>>,
}

impl<'a> Own<'a> {
    pub(crate) fn new(data: &'a Path) -> Own<'a> {
        Own {
            data,
            lock: None,
            store: None,
            rewound: BTreeMap::new(),
        }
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
    pub(crate) fn echo(&mut self, op: &Relayed) -> Result<()> {
        let Some(gid) = op.envelope.workspace.clone() else {
            return Ok(());
        };
        let id = op.envelope.op.clone();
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
            Some((state, None, applied_at)) if state == "unconfirmed" => {
                let rewound = self.rewound.get_mut(&gid).and_then(|ops| {
                    ops.iter()
                        .position(|unconfirmed| unconfirmed.op == id)
                        .map(|at| ops.remove(at))
                });
                match rewound {
                    None => "applied".to_owned(),
                    // Applied again at the time this machine first applied
                    // it, which `--since` selects by (FR-019).
                    Some(_) => self
                        .apply(&op.envelope, Some(op.seq), &applied_at)?
                        .state()
                        .to_owned(),
                }
            }
            // Applied again earlier in another catch-up as nothing, moot, or
            // a conflict: the service's number is all it lacks.
            Some((state, None, _)) => state,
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
        // (sync-service FR-019).
        let applied_at = orcnotes_core::clock::system_now();
        let store = self.store()?;
        if copies::read_key(store.connection(), &key)?.is_some_and(|seq| op.seq <= seq) {
            return Ok(Outcome::Skipped);
        }
        if undo::state_of(store.connection(), &envelope.op)?.is_some() {
            store.write_unscoped(|tx| copies::advance(tx, &key, op.seq))?;
            return Ok(Outcome::Skipped);
        }
        if !self.rewound.contains_key(&gid) {
            let rewound = self.store()?.write_unscoped(|tx| undo::rewind(tx, &gid))?;
            self.rewound.insert(gid.clone(), rewound);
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
        let kind = applying.as_ref().map_or_else(
            || envelope.operation.kind(),
            |applying| applying.operation.kind(),
        );
        let applied = match (&applying, &whole) {
            (Some(applying), _) if conflicts::applies_with_conflicts(&kind) => {
                orcnotes_core::sync::scope::with_cursor(&key, op.seq, || {
                    self.apply(applying, Some(op.seq), &applied_at)
                })?
            }
            (Some(applying), _) => Applied::Verdict(operations::verdict(
                &kind,
                orcnotes_core::sync::scope::with_cursor(&key, op.seq, || {
                    self.replay(applying, &applied_at)
                })?,
            )),
            (None, Some(Err(why))) => Applied::Verdict(Verdict::Conflict(Error::new(
                ErrorCode::Storage,
                why.clone(),
            ))),
            (None, _) => Applied::Verdict(Verdict::Applied),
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
        committed
    }

    /// Applies again this machine's rewound operation `unconfirmed` of the
    /// workspace `gid`, from its outbox, still unconfirmed, with a new undo
    /// log: one that no longer applies as it did is logged as nothing,
    /// moot, or a conflict, and keeps no undo log.
    fn apply_again(&mut self, gid: &str, unconfirmed: &undo::Unconfirmed) -> Result<()> {
        let (text, machine, applied_at): (String, String, String) =
            self.store()?.connection().query_row(
                "SELECT o.envelope, a.machine, a.applied_at
                   FROM sync_outbox o JOIN sync_applied a ON a.op = o.op
                  WHERE o.op = ?1",
                [&unconfirmed.op],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
        let envelope = Envelope::from_json(&text)?;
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

impl Drop for Own<'_> {
    fn drop(&mut self) {
        if let Some(store) = self.store.as_mut() {
            let _ = store.end_catch_up(false);
        }
    }
}
