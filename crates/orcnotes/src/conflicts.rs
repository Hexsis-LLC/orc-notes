//! Applying an operation of a linked workspace with its sync conflicts
//! (sync-service FR-020, [ADR 0028](../../../docs/adr/0028-two-way-replay.md)):
//! in this machine's own database, during a catch-up, and in a read-only
//! copy holding a workspace other machines link, which records a conflict
//! rather than stop.
//!
//! An operation of a session a conflict holds is held with it, not
//! applied. One that no longer fits is logged as a conflict, `sc<N>` after
//! its place in the service's order, holding its session. A `sync.settle`
//! with `redo` applies the operations its conflict held again, in order,
//! after it; when one of them still doesn't fit, the settle applies as
//! nothing here and the conflict stays, as it does on every machine that
//! replays the same order.

use crate::operations::{self, Verdict};
use orcnotes_core::sync::conflicts::{self, Conflict};
use orcnotes_core::sync::operation::{Envelope, Operation};
use orcnotes_core::{Error, Result, Store};

/// What applying an operation came to.
#[derive(Debug)]
pub(crate) enum Applied {
    /// A conflict holds its session: it's kept with the conflict.
    Held,
    /// It was applied, as written, as nothing, or as a conflict now logged.
    Verdict(Verdict),
}

impl Applied {
    /// The state `sync_applied` logs it in.
    pub(crate) fn state(&self) -> &'static str {
        match self {
            Applied::Held => "conflict",
            Applied::Verdict(verdict) => verdict.state(),
        }
    }
}

/// Whether an operation of `kind` is applied with its conflicts: one that
/// goes through its command, so it can be held, conflict, and be applied
/// again.
pub(crate) fn applies_with_conflicts(kind: &str) -> bool {
    orcnotes_core::sync::undo::rewindable(kind)
}

/// Applies `envelope`, at its place `seq` in the service's order when
/// that's known, into `store` at `applied_at`, keeping the holds it
/// recorded as facts. It's held when a conflict holds its session; when it
/// no longer fits, it's logged as a conflict; a settle with `redo` applies
/// its conflict's held operations again after it. Everything it changes
/// commits or rolls back as one.
pub(crate) fn apply(
    mut store: Store,
    envelope: &Envelope,
    seq: Option<i64>,
    applied_at: &str,
) -> (Store, Result<Applied>) {
    let own_transaction = !store.catching_up();
    if own_transaction && let Err(error) = store.begin_catch_up() {
        return (store, Err(error));
    }
    let (mut store, applied) = apply_in_catch_up(store, envelope, seq, applied_at);
    if own_transaction {
        let ended = store.end_catch_up(applied.is_ok());
        if let (Ok(_), Err(error)) = (&applied, ended) {
            return (store, Err(error));
        }
    }
    (store, applied)
}

fn apply_in_catch_up(
    mut store: Store,
    envelope: &Envelope,
    seq: Option<i64>,
    applied_at: &str,
) -> (Store, Result<Applied>) {
    match store.write_unscoped(|tx| conflicts::hold_if_held(tx, envelope, seq)) {
        Ok(Some(_)) => return (store, Ok(Applied::Held)),
        Ok(None) => {}
        Err(error) => return (store, Err(error)),
    }
    if let Err(error) = store.connection().execute_batch("SAVEPOINT orcnotes_apply") {
        return (store, Err(error.into()));
    }
    let kind = envelope.operation.kind();
    let (store, result) = operations::replay_into_copy(store, envelope, applied_at);
    let mut verdict = operations::verdict(&kind, result);
    let mut store = store;
    if let (Verdict::Applied, Operation::SyncSettle(body)) = (&verdict, &envelope.operation)
        && body.args.settlement == "redo"
    {
        let found = store
            .read(|tx| conflicts::find(tx, body.args.number))
            .and_then(|found| {
                found.ok_or_else(|| conflicts::not_found(&format!("sc{}", body.args.number)))
            });
        let redone = match found {
            Ok(conflict) => {
                let (back, redone) = redo(store, &conflict, applied_at, &envelope.written_at);
                store = back;
                redone.map(|_| ())
            }
            Err(error) => Err(error),
        };
        if let Err(error) = redone {
            // Applied as nothing here, and on every machine that replays
            // the same order: the conflict stays, holding its session.
            if let Err(error) = store
                .connection()
                .execute_batch("ROLLBACK TO orcnotes_apply; RELEASE orcnotes_apply")
            {
                return (store, Err(error.into()));
            }
            return (store, Ok(Applied::Verdict(Verdict::Conflict(error))));
        }
    }
    if let Verdict::Conflict(error) = &verdict
        && !matches!(envelope.operation, Operation::SyncSettle(_))
    {
        let raised =
            store.write_unscoped(|tx| conflicts::raise(tx, envelope, seq, error, applied_at));
        if let Err(error) = raised {
            verdict = Verdict::Conflict(error);
        }
    }
    if let Err(error) = store.connection().execute_batch("RELEASE orcnotes_apply") {
        return (store, Err(error.into()));
    }
    (store, Ok(Applied::Verdict(verdict)))
}

/// Applies again, in order, the operations `conflict` held, the
/// conflicting one first, at `applied_at`, each logged in `sync_applied` as
/// it turned out, for the settle written at `settled_at`. The first that
/// still doesn't fit fails it with its refusal; the caller rolls back.
/// What a later share's merge left, in words: while anything is left, the
/// conflict stays open, on every machine that replays the settle alike, and
/// its share stays held, so a redo writes the rest once what it names
/// arrives (round 7 of #268's review, H-C).
pub(crate) fn redo(
    mut store: Store,
    conflict: &Conflict,
    applied_at: &str,
    settled_at: &str,
) -> (Store, Result<Vec<String>>) {
    let mut left = Vec::new();
    for held in &conflict.held {
        let envelope = match Envelope::from_json(&held.envelope) {
            Ok(envelope) => envelope,
            Err(error) => return (store, Err(error)),
        };
        // A later share of a switch merges what it holds beyond the
        // workspace (the owner's decision of 2026-12-17).
        let (back, result) = if matches!(envelope.operation, Operation::WorkspaceSnapshot(_)) {
            let (back, merged) = operations::merge_later_share(
                store,
                &envelope,
                applied_at,
                settled_at,
                conflict.number,
            );
            match merged {
                Ok(merged) => {
                    left.extend(merged);
                    (back, Ok(()))
                }
                Err(error) => (back, Err(refused_again(conflict, error))),
            }
        } else {
            operations::replay_into_copy(store, &envelope, applied_at)
        };
        store = back;
        if matches!(envelope.operation, Operation::WorkspaceSnapshot(_)) {
            if let Err(error) = result {
                return (store, Err(error));
            }
            let open = !left.is_empty();
            let logged = store.write_unscoped(|tx| {
                if open {
                    tx.execute(
                        "UPDATE sync_conflicts SET settled_at = NULL, settlement = NULL
                          WHERE id = ?1",
                        [conflict.row],
                    )?;
                } else {
                    tx.execute(
                        "UPDATE sync_applied SET state = 'applied' WHERE op = ?1",
                        [&held.op],
                    )?;
                }
                Ok(())
            });
            if let Err(error) = logged {
                return (store, Err(error));
            }
            continue;
        }
        match operations::verdict(&held.kind, result) {
            Verdict::Conflict(error) => {
                // A check that fails leaves the refusal its usual words.
                let unconfirmed = conflicts::refused_by_unconfirmed_removal(
                    store.connection(),
                    &envelope,
                    &error,
                )
                .unwrap_or(false);
                let refused = if unconfirmed {
                    refused_for_now(conflict, error)
                } else {
                    refused_again(conflict, error)
                };
                return (store, Err(refused));
            }
            verdict => {
                let state = verdict.state();
                let logged = store.write_unscoped(|tx| {
                    tx.execute(
                        "UPDATE sync_applied SET state = ?2 WHERE op = ?1",
                        rusqlite::params![held.op, state],
                    )?;
                    Ok(())
                });
                if let Err(error) = logged {
                    return (store, Err(error));
                }
            }
        }
    }
    (store, Ok(left))
}

/// A held operation's refusal when it's applied again, saying the conflict
/// stays.
fn refused_again(conflict: &Conflict, error: Error) -> Error {
    let id = conflict.id().unwrap_or_else(|| "the conflict".to_owned());
    Error {
        message: format!(
            "applying again what {id} holds was refused: {}; {id} stays, so put right what refused it and redo it again, or let the operations go with `orcnotes sync settle {id} --drop --reason <why>`",
            error.message
        ),
        ..error
    }
}

/// [`refused_again`] over a row this machine removed itself, while the
/// service hasn't confirmed that: nothing here can put the row back, but
/// syncing may, so it doesn't advise a drop (review round 2 of PR #290, L).
fn refused_for_now(conflict: &Conflict, error: Error) -> Error {
    let id = conflict.id().unwrap_or_else(|| "the conflict".to_owned());
    Error {
        message: format!(
            "applying again what {id} holds was refused: {}; {id} stays, and this machine's own removal isn't confirmed yet, so run `orcnotes sync now`, then `orcnotes sync show {id}`, before settling it",
            error.message
        ),
        ..error
    }
}
