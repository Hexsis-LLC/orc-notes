//! Replaying the workspaces linked here, and this machine's own, in the
//! service's order (sync-service FR-019,
//! [ADR 0028](../../../docs/adr/0028-two-way-replay.md)).
//!
//! This machine applies its own write at once, as an unconfirmed operation
//! with an undo log ([`orcnotes_core::sync::undo`]). A catch-up of this
//! machine's own database commits as it goes, at most [`PER_TRANSACTION`]
//! operations a transaction, or as many as it rewound, its cursor moved at
//! the end ([`Own`]): when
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
//!
//! On another service, a share another machine made of a workspace linked
//! here replaces it (`Own::replace`). What this machine holds beyond that
//! share, its writes the share's machine hadn't fetched, is kept as a later
//! share of the switch, a `WORKSPACE_SHARED_FIRST` conflict on every
//! machine, on a first move to that service as on a return (the owner's
//! decisions of 2026-12-17 and 2026-12-21).

use crate::conflicts::{self, Applied};
use crate::copies::{self, Outcome, Relayed};
use crate::operations::{self, Verdict};
use orcnotes_core::sync::operation::{Envelope, Operation};
use orcnotes_core::sync::{stopped, undo};
use orcnotes_core::{Error, ErrorCode, Result, Store};
use rusqlite::OptionalExtension;
use std::collections::BTreeMap;
use std::path::Path;

/// Records, before a catch-up applies anything, the share of each workspace
/// this machine wrote to after it left sync, now that it has joined the same
/// service again, and puts the workspace back as it was when it left
/// ([`orcnotes_core::sync::left`]): how many shares it recorded.
pub fn rejoin(data: &Path) -> Result<usize> {
    let mut own = Own::new(data);
    let recorded = own.rejoin()?;
    own.finish(None)?;
    Ok(recorded)
}

/// Records the shares due once this machine has caught up on a service
/// it was on before, and shares again each workspace whose share the
/// service numbered after another machine's operation of it
/// ([`orcnotes_core::sync::snapshot::share_due`]), after a whole
/// catch-up, so each holds everything the service numbered before it
/// (the owner's decision of 2026-12-17): what `sync now` and the app's live
/// worker both do once caught up. How many shares it recorded.
pub fn share_due(data: &Path) -> Result<usize> {
    let files = orcnotes_core::sync::settings::Files::in_dir(data);
    let Some(writer) = orcnotes_core::sync::settings::writer(&files)? else {
        return Ok(0);
    };
    let _lock = copies::lock_copy(&copies::linked_dir(data))?;
    let mut store = Store::open(data)?;
    let pending = store.read(|tx| {
        Ok(!orcnotes_core::sync::switch::all_due(tx)?.is_empty()
            || !orcnotes_core::sync::switch::behind(tx)?.is_empty())
    })?;
    if !pending {
        return Ok(0);
    }
    store.set_writer(Some(writer.clone()));
    let recorded = store.write(|tx| orcnotes_core::sync::snapshot::share_due(tx, &writer));
    store.set_writer(None);
    recorded
}

/// A catch-up of this machine's own database: opened at its first
/// operation, it holds the `apply.lock` of the workspaces linked here and a
/// transaction, which commits after [`PER_TRANSACTION`] operations, or as
/// many as it rewound when that's more ([`Own::count`]), operations applied
/// into copies meanwhile counted too ([`Own::alongside`]); before an
/// operation applied into a copy another applier holds
/// ([`Own::commit_so_far`]); and at [`Own::finish`] with the cursor. Dropped unfinished, as when applying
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
    /// The time this machine last stamped an arrival received, so the next
    /// is stamped strictly later: this catch-up's last, or before its first
    /// the latest stored, so a clock that stepped back between two catch-ups
    /// doesn't stamp an arrival before one it received earlier.
    stamped: Option<String>,
    /// The workspace, by global ID, that `sync rebuild` takes up: its stop
    /// is kept until the rebuild has caught it up, and cleared in its last
    /// transaction, so no other applier applies it meanwhile (review round
    /// 2 of PR #210, H).
    rebuilding: Option<String>,
    /// Whether this catch-up stopped the workspace it rebuilds again.
    stopped_again: bool,
    /// How many times it has let go of the `apply.lock`.
    released: usize,
    /// How many of this machine's own operations the open transaction
    /// rewound, which it applies again before it commits.
    taken: usize,
    /// How many operations this catch-up applied or took back here, each
    /// arrival, rewind and operation applied again counted once.
    replays: usize,
}

/// The most operations one transaction of a catch-up applies or confirms
/// here, those applied into copies meanwhile included, unless it rewound
/// more of this machine's own: it commits after them, and before an
/// operation applied into a copy another applier holds, so an agent's write
/// in another process never waits on a whole page of them (sync-service
/// FR-019, NFR-004; review of PR #210, M2, and round 3, M). One that rewound more takes as
/// many arrivals as it rewound ([`Own::count`]).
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
            rebuilding: None,
            stopped_again: false,
            released: 0,
            taken: 0,
            replays: 0,
        }
    }

    /// A catch-up of the workspace `gid` alone, for `sync rebuild`, which
    /// applies it past its stop.
    fn rebuilding(data: &'a Path, gid: &str) -> Own<'a> {
        let mut own = Own::new(data);
        own.rebuilding = Some(gid.to_owned());
        own
    }

    /// [`rejoin`], as part of this catch-up.
    pub(crate) fn rejoin(&mut self) -> Result<usize> {
        let due = |data| match copies::open_read_only(data) {
            Some(conn) => orcnotes_core::sync::left::due(&conn),
            None => Ok(Vec::new()),
        };
        if due(self.data)?.is_empty() {
            return Ok(0);
        }
        let files = orcnotes_core::sync::settings::Files::in_dir(self.data);
        let Some(writer) = orcnotes_core::sync::settings::writer(&files)? else {
            return Ok(0);
        };
        // Read again under the lock: another applier may have done it. The
        // backup is taken outside any transaction.
        self.commit_so_far()?;
        self.hold()?;
        let kept = due(self.data)?;
        if !kept.is_empty() {
            Store::open(self.data)?.back_up("replace")?;
        }
        for left in &kept {
            let store = self.store()?;
            store.set_writer(Some(writer.clone()));
            let recorded = store.write(|tx| {
                orcnotes_core::sync::snapshot::record_left_share(tx, &writer, left)?;
                orcnotes_core::sync::left::restore(tx, left)
            });
            store.set_writer(None);
            let rewound = recorded?;
            self.taken += rewound.len();
            self.replays += rewound.len();
            self.rewound.insert(left.workspace.clone(), rewound);
        }
        self.commit_so_far()?;
        Ok(kept.len())
    }

    /// Whether the workspace `gid`'s sync stopped here, so its operations
    /// wait: not the one this catch-up rebuilds, until it stops again.
    fn waits(&mut self, gid: &str) -> Result<bool> {
        if self.rebuilding.as_deref() == Some(gid) && !self.stopped_again {
            return Ok(false);
        }
        Ok(stopped::of(self.store()?.connection(), gid)?.is_some())
    }

    /// Takes the `apply.lock` of the workspaces linked here, if this
    /// catch-up doesn't hold it already, opening no transaction.
    fn hold(&mut self) -> Result<()> {
        if self.lock.is_none() {
            self.lock = Some(copies::lock_copy(&copies::linked_dir(self.data))?);
        }
        Ok(())
    }

    /// Commits what the catch-up applied so far, as
    /// [`Own::commit_so_far`] does, keeping the `apply.lock`: so it holds no
    /// transaction while it waits on the network.
    fn settle(&mut self) -> Result<()> {
        if self.store.is_none() {
            return Ok(());
        }
        self.apply_rewound()?;
        let mut store = self.store.take().expect("checked above");
        self.ops = 0;
        self.taken = 0;
        store.end_catch_up(true)
    }

    /// Counts one more operation into the open transaction, committing
    /// what it applied first when it already holds [`PER_TRANSACTION`], or
    /// as many as the operations it rewound when that's more: each
    /// transaction applies those again, so it takes at least as many
    /// arrivals, and a catch-up's work stays in proportion to what it
    /// receives and this machine's unconfirmed backlog (review round 2 of
    /// PR #210, M; ADR 0028).
    fn count(&mut self) -> Result<()> {
        if self.ops >= PER_TRANSACTION.max(self.taken) {
            self.commit_so_far()?;
        }
        self.ops += 1;
        Ok(())
    }

    fn store(&mut self) -> Result<&mut Store> {
        if self.store.is_none() {
            self.hold()?;
            let mut store = Store::open(self.data)?;
            store.begin_catch_up()?;
            self.store = Some(store);
        }
        Ok(self.store.as_mut().expect("opened above"))
    }

    /// Replays `envelope` into this machine's own database, keeping the
    /// holds it recorded as facts, applied here at `applied_at`.
    fn replay(&mut self, envelope: &Envelope, applied_at: &str) -> Result<Result<()>> {
        self.store()?;
        self.replays += 1;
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
        // Confirmed when the workspace's sync goes on (`sync rebuild`).
        if self.waits(&gid)? {
            return Ok(());
        }
        let (id, whole) = match &op.envelope.operation {
            Operation::OperationPart(body) if body.args.part < body.args.parts => {
                return Ok(());
            }
            Operation::OperationPart(body) => (body.args.of.clone(), None),
            _ => (op.envelope.op.clone(), Some(op.envelope.clone())),
        };
        self.count()?;
        // This machine's own later share is judged against the workspace
        // without its unconfirmed operations, which the service orders
        // after the share, as every other machine judges it (round 5 of
        // #268's review, L4).
        let share = match &op.envelope.operation {
            // Every part of a snapshot names its workspace, and no other
            // operation's does.
            Operation::OperationPart(body) => body.args.workspace_name.is_some(),
            operation => matches!(operation, Operation::WorkspaceSnapshot(_)),
        };
        let conn = self.store()?.connection();
        // The share of what it wrote after it left sync is one too, though
        // it left again before its catch-up reached it, which forgot that
        // (issue #285).
        let lost = orcnotes_core::sync::awaiting::is_lost(conn, &id)?
            || share
                && undo::state_of(conn, &id)?.is_none()
                && own_whole(conn, &id).is_ok_and(|whole| {
                    matches!(whole.operation, Operation::WorkspaceSnapshot(body) if body.args.left.is_some())
                });
        if lost && let Some(why) = self.rewind_once(&gid)? {
            return self.stop(&gid, op, why).map(drop);
        }
        // This machine's own snapshot of a linked workspace on another
        // service: the first the service numbered makes it the owning
        // machine there; one another machine's snapshot replaced first
        // applies as nothing, logged (sync-service FR-041, AC-036).
        let key = crate::link::linked_cursor_key(&gid);
        let machine = op.envelope.machine.clone();
        let settled = self.store()?.write_unscoped(|tx| {
            if orcnotes_core::sync::switch::sent(tx, &gid)?.as_deref() == Some(id.as_str()) {
                orcnotes_core::sync::switch::forget_sent(tx, &gid)?;
            }
            // This machine's share, numbered before any other machine's
            // replaced the workspace here, decides where every machine
            // holds it, on a return too, when the catch-up reaches it again;
            // a share another machine's replaced first is lost, or logged
            // `noop` once it was (round 15 of #268's review, M2).
            // This reads nothing from the outbox, which lacks the operation
            // in a database restored from a backup taken before it was
            // written (issue #280).
            if share && !lost && undo::state_of(tx, &id)?.is_none() {
                orcnotes_core::sync::switch::record_numbered(tx, &id)?;
            }
            let first = orcnotes_core::sync::awaiting::of(tx, &gid)?
                .is_some_and(|awaiting| awaiting.snapshot.as_deref() == Some(id.as_str()));
            if first {
                orcnotes_core::sync::awaiting::clear(tx, &gid, false)?;
            } else if lost {
                orcnotes_core::sync::awaiting::take_lost(tx, &id)?;
                // What it holds beyond the share that decided the workspace
                // is a sync conflict, as on every machine (round 4 of #268's
                // review, N2).
                let share = match &whole {
                    Some(whole) => whole.clone(),
                    None => own_whole(tx, &id)?,
                };
                let now = orcnotes_core::clock::now();
                orcnotes_core::sync::later::raise_if_beyond(tx, &share, op.seq, &now)?;
                tx.execute(
                    "INSERT INTO sync_applied (seq, op, workspace, machine, kind, state, applied_at)
                     VALUES (?1, ?2, ?3, ?4, 'workspace.snapshot', 'noop', ?5)
                     ON CONFLICT DO NOTHING",
                    rusqlite::params![op.seq, id, gid, machine, now],
                )?;
            } else {
                return Ok(None);
            }
            copies::advance(tx, &key, op.seq)?;
            Ok(Some(first))
        })?;
        if let Some(first) = settled {
            if first {
                self.link_moved(&gid)?;
            }
            return Ok(());
        }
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
                        let applied = self.apply(&whole, Some(op.seq), &applied_at)?;
                        self.store()?.write_unscoped(undo::put_back)?;
                        applied.state().to_owned()
                    }
                    None if state == "unconfirmed" => "applied".to_owned(),
                    // Applied again since the last arrival as nothing, moot,
                    // or a conflict: the service's number is all it lacks.
                    None => state,
                }
            }
            // Numbered before a switch away from this service, which numbers
            // it again now this machine is back: a conflict it raised, from
            // the earlier service since, settled or not, is from this one
            // again, as for another machine's operation ([`Own::arrive`];
            // round 14 of #268's review, the model's move generator).
            Some((_, Some(seq), _)) if seq < 0 => {
                return self.store()?.write_unscoped(|tx| {
                    orcnotes_core::sync::conflicts::numbered_again(tx, &id, op.seq).map(drop)
                });
            }
            _ => return Ok(()),
        };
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
        // than the one before, even within one millisecond or across a
        // clock that stepped back since the last catch-up (review of PR
        // #211).
        if self.stamped.is_none() {
            self.stamped = self.store()?.connection().query_row(
                "SELECT MAX(applied_at) FROM sync_applied",
                [],
                |row| row.get(0),
            )?;
        }
        let applied_at = orcnotes_core::clock::stamp_after(self.stamped.as_deref());
        self.stamped = Some(applied_at.clone());
        self.count()?;
        if copies::read_key(self.store()?.connection(), &key)?.is_some_and(|seq| op.seq <= seq) {
            return Ok(Outcome::Skipped);
        }
        // A workspace whose sync stopped here waits, its own cursor where it
        // stopped, for `sync rebuild` (sync-service FR-019).
        if self.waits(&gid)? {
            return Ok(Outcome::Skipped);
        }
        let store = self.store()?;
        if undo::state_of(store.connection(), &envelope.op)?.is_some() {
            // Logged here before a switch away from this service: a conflict
            // it raised, from the earlier service since, is from this one
            // again (round 13 of #268's review, H2).
            store.write_unscoped(|tx| {
                orcnotes_core::sync::conflicts::numbered_again(tx, &envelope.op, op.seq)?;
                copies::advance(tx, &key, op.seq)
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
                // Read as a catch-up reads a relayed envelope, so a whole
                // this build can't read stops this machine at its last
                // part, before anything of it applies (review round 1 of PR
                // #240, M2).
                let joined = match missing {
                    Some(number) => Err(copies::Unjoined::Malformed(format!(
                        "part {number} of the operation {} never arrived",
                        part.of
                    ))),
                    None => copies::read_joined(op, &text),
                };
                match joined {
                    Ok(whole) if whole.machine == envelope.machine => Some(Ok(whole)),
                    Ok(whole) => Some(Err(format!(
                        "the operation {} sent in parts names the machine {}, not the one that sent its parts",
                        part.of, whole.machine
                    ))),
                    Err(copies::Unjoined::UpdateRequired(stop)) => {
                        return Ok(Outcome::UpdateRequired(*stop));
                    }
                    Err(copies::Unjoined::Malformed(why)) => Some(Err(why)),
                }
            }
            _ => None,
        };
        let applying = match &whole {
            Some(Ok(whole)) => Some(whole.clone()),
            Some(Err(_)) => None,
            None => Some(envelope.clone()),
        };
        // A snapshot never replaces a workspace linked here: what this
        // machine wrote to it, its sessions, and its checkout would go
        // (review of PR #209, H1; sync-service FR-041). It applies as
        // nothing, logged, as does one that arrives in parts, once the last
        // joins them (review round 2 of PR #209, H1).
        if let Some(snapshot) = applying
            .as_ref()
            .filter(|applying| matches!(applying.operation, Operation::WorkspaceSnapshot(_)))
        {
            // On another service, the first snapshot of the workspace the
            // service numbered, whichever machine sent it, decides its owning
            // machine there: one this machine waits for replaces it here
            // (sync-service FR-041, AC-036). Any later one applies as
            // nothing, as below, and so does one of an earlier switch, as
            // the service this machine returns to numbered before (issue
            // #266). A machine that stayed on a service another machine
            // returns to takes the returning machine's share too, when it's
            // made from the switch this machine holds the workspace by, so
            // every machine there holds it alike (the extra round of #268's
            // review, F3).
            let Operation::WorkspaceSnapshot(body) = &snapshot.operation else {
                unreachable!("filtered to snapshots above");
            };
            let conn = self.store()?.connection();
            let awaiting = orcnotes_core::sync::awaiting::of(conn, &gid)?;
            let pending =
                awaiting.is_some() || orcnotes_core::sync::switch::due(conn, &gid)?.is_some();
            let takes = match awaiting {
                Some(awaiting) => awaiting.takes(&body.args),
                None => {
                    !body.args.prior.is_empty()
                        && orcnotes_core::sync::switch::follows(
                            &body.args.prior,
                            &orcnotes_core::sync::switch::last(conn, &gid)?,
                        )
                }
            };
            // Two machines that moved apart, each holding the workspace by a
            // switch of its own since, can come back to one service: there
            // the first of their shares the service numbers decides it, as
            // FR-041 has it, so one that waits for a share, or whose own is
            // still due, takes the other's, its own kept as a later share
            // (round 14 of #268's review, the model's move generator).
            // One made from a switch this machine went on from by a share
            // the service numbered first is a later share of that one
            // (round 15, M2).
            let held = orcnotes_core::sync::switch::held(conn, &gid)?;
            let takes = takes
                || pending
                    && orcnotes_core::sync::switch::diverged(&body.args.prior, &snapshot.op, &held)
                    && !orcnotes_core::sync::switch::went_on_here(conn, &body.args.prior, &held)?;
            if takes {
                let snapshot = snapshot.clone();
                return self.replace(&gid, op, &snapshot, &applied_at);
            }
            // A later share of the switch the workspace is held by here:
            // what it holds beyond the share that decided it is a sync
            // conflict, which every machine raises alike and agents settle
            // (the owner's decision of 2026-12-17; round 4 of #268's review,
            // N2). It's judged against the workspace without this machine's
            // unconfirmed operations, which the service orders after it
            // (round 5, L4).
            if let Some(why) = self.rewind_once(&gid)? {
                return self.stop(&gid, op, why);
            }
            self.store()?.write_unscoped(|tx| {
                orcnotes_core::sync::later::raise_if_beyond(tx, snapshot, op.seq, &applied_at)
                    .map(drop)
            })?;
            return self.as_nothing(&gid, op, &snapshot.operation.kind());
        }
        // While this machine waits for another machine's share of a switch,
        // every other operation of the workspace, numbered before the share
        // on a service this machine returns to, applies as nothing: the
        // share replaces the workspace here and holds it (the extra round of
        // #268's review, F2). Before this machine's own share is numbered,
        // one applies here as any does, and the share, which lacks it, is
        // sent again once the catch-up reaches it, so every machine holds
        // it (the owner's decision of 2026-12-17).
        let mut behind = false;
        if applying.is_some() {
            let conn = self.store()?.connection();
            if orcnotes_core::sync::awaiting::of(conn, &gid)?
                .is_some_and(|awaiting| awaiting.snapshot.is_none())
            {
                let kind = applying.as_ref().map_or_else(
                    || envelope.operation.kind(),
                    |applying| applying.operation.kind(),
                );
                return self.as_nothing(&gid, op, &kind);
            }
            behind = orcnotes_core::sync::switch::sent(conn, &gid)?.is_some();
        }
        // This machine's unconfirmed operations of the workspace, which the
        // service orders after it, are rewound first, once per transaction.
        // When that can't be done, nothing is taken back, and the arrival is
        // neither dropped nor applied on top: the workspace's sync stops
        // here, at the arrival, and every other workspace goes on (review of
        // PR #210, M1; sync-service FR-019).
        if applying.is_some()
            && let Some(why) = self.rewind_once(&gid)?
        {
            return self.stop(&gid, op, why);
        }
        let kind = applying.as_ref().map_or_else(
            || envelope.operation.kind(),
            |applying| applying.operation.kind(),
        );
        // What the arrival may touch of this machine's sessions, read just
        // before it applies, for their notices (sync-service FR-021).
        let watch = match &applying {
            Some(applying) => {
                crate::sync_notices::before(self.store()?.connection(), &gid, applying)?
            }
            None => None,
        };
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
            if state == "applied"
                && let Some(watch) = &watch
            {
                watch.after(tx, op.seq)?;
            }
            copies::advance(tx, &key, op.seq)?;
            if behind {
                orcnotes_core::sync::switch::mark_behind(tx, &gid)?;
            }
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

    /// Replaces the workspace `gid`, linked here and waiting on another
    /// service, with `snapshot`, the first of it the service numbered, at
    /// `op`'s place in its order (sync-service FR-041, AC-036). It backs the
    /// database up first, to `orcnotes.db.backup-replace-<time>`, keeps the
    /// checkout, logs what this machine held that the snapshot lacks, and
    /// records this machine's link of it on the service, as the snapshot's
    /// machine's from now on. Writes the service numbered after it apply on
    /// top as they arrive; this machine's own snapshot of it, if it sent
    /// one, applies as nothing when it comes.
    ///
    /// This machine's unconfirmed operations of it, which the service
    /// numbers after the snapshot, are rewound first, through their undo
    /// logs, while the rows they name by row ID are still theirs: each is
    /// applied again on top of the snapshot where the service ordered it,
    /// as its echo comes, or at the end of the transaction, as after any
    /// arrival. So a write a machine that stayed made just before it took a
    /// returning machine's share isn't lost, and no undo log runs over the
    /// snapshot's rows, which may take the row IDs it names (round 4 of
    /// #268's review, N1).
    fn replace(
        &mut self,
        gid: &str,
        op: &Relayed,
        snapshot: &Envelope,
        applied_at: &str,
    ) -> Result<Outcome> {
        let Operation::WorkspaceSnapshot(body) = &snapshot.operation else {
            return Ok(Outcome::Skipped);
        };
        let key = crate::link::linked_cursor_key(gid);
        // The backup is taken outside any transaction.
        self.commit_so_far()?;
        let backup = Store::open(self.data)?.back_up("replace")?;
        match self.store()?.write_unscoped(|tx| undo::rewind(tx, gid))? {
            Ok(rewound) => {
                self.taken += rewound.len();
                self.replays += rewound.len();
                self.rewound.insert(gid.to_owned(), rewound);
            }
            Err(why) => return self.stop(gid, op, why),
        }
        let files = orcnotes_core::sync::settings::Files::in_dir(self.data);
        let writer = orcnotes_core::sync::settings::writer(&files)?;
        // This machine's own share of the switch, due once it caught up,
        // is recorded now, from the workspace as it holds it, as lost: the
        // service numbers it after the share that decided it, and what it
        // holds beyond that is a sync conflict on every machine, rather than
        // only in the backup (the owner's decision of 2026-12-17; round 4
        // of #268's review, N2).
        //
        // A machine that waited on a service for another machine's share,
        // on a first move there or back on a service it was on before,
        // owes none of its own, but what it holds beyond the share, written
        // on the service it left after that machine's last fetch there, is
        // kept the same way (the owner's decision of 2026-12-21): its share
        // is recorded now, of the switches it holds the workspace by, so
        // it's a later share of that switch on every machine (round 14 of
        // #268's review, H-B).
        let conn = self.store()?.connection();
        let due = match orcnotes_core::sync::switch::due(conn, gid)? {
            Some(due) => Some(due),
            None if orcnotes_core::sync::awaiting::of(conn, gid)?
                .is_some_and(|awaiting| awaiting.snapshot.is_none()) =>
            {
                let mut theirs = body.args.clone();
                let lacks = orcnotes_core::sync::snapshot::migrate(&mut theirs, snapshot.schema)
                    .is_ok()
                    && orcnotes_core::sync::snapshot::lacks(conn, &theirs)?;
                lacks
                    .then(|| -> Result<_> {
                        Ok(orcnotes_core::sync::switch::Due {
                            workspace: gid.to_owned(),
                            linked: true,
                            prior: orcnotes_core::sync::switch::held(conn, gid)?,
                        })
                    })
                    .transpose()?
            }
            None => None,
        };
        if let (Some(due), Some(writer)) = (due, &writer) {
            let store = self.store()?;
            store.set_writer(Some(writer.clone()));
            let recorded = store
                .write(|tx| orcnotes_core::sync::snapshot::record_late_share(tx, writer, &due));
            store.set_writer(None);
            recorded?;
        }
        let this = writer.as_ref().map(|writer| writer.this.gid.clone());
        let awaiting = orcnotes_core::sync::awaiting::of(self.store()?.connection(), gid)?;
        // The machine that owned the workspace here before, by name, kept
        // as a former owner, so a reference qualified with it still
        // resolves here (sync-service FR-041), as a share's connect keeps
        // it on a waiting machine.
        // Never this machine itself, which keeps a row for the identity it
        // first shared the workspace as (issue #275).
        let former_owner: Option<String> = self
            .store()?
            .connection()
            .query_row(
                "SELECT m.name FROM workspace_links l
                   JOIN workspaces w ON w.id = l.workspace_id
                   JOIN machines m ON m.gid = l.machine
                  WHERE w.gid = ?1 AND l.first = 1 AND l.machine <> ?2
                    AND 'identity:' || l.machine NOT IN (SELECT key FROM sync_state)",
                rusqlite::params![gid, snapshot.machine],
                |row| row.get(0),
            )
            .optional()?;
        let reason: Option<String> = match &this {
            Some(this) => {
                let own = orcnotes_core::sync::identity::own(self.store()?.connection(), this)?;
                self.store()?
                    .connection()
                    .query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
                        row.get::<_, i64>(0)
                    })
                    .optional()?
                    .map(|id| orcnotes_core::sync::links::of(self.store()?.connection(), id))
                    .transpose()?
                    .into_iter()
                    .flatten()
                    .rev()
                    .find(|link| own.contains(&link.machine))
                    .and_then(|link| link.reason)
            }
            None => None,
        };
        self.replays += 1;
        let store = self.store.take().expect("opened above");
        let (store, replaced) = orcnotes_core::sync::scope::with_cursor(&key, op.seq, || {
            operations::replace_linked(store, snapshot, applied_at)
        });
        self.store = Some(store);
        let lacked = match replaced {
            Ok(lacked) => lacked,
            Err(error) => return self.stop(gid, op, error.message),
        };
        let lost = awaiting.is_some_and(|awaiting| awaiting.snapshot.is_some());
        let name: String = self.store()?.connection().query_row(
            "SELECT name FROM workspaces WHERE gid = ?1",
            [gid],
            |row| row.get(0),
        )?;
        let logged = orcnotes_core::sync::awaiting::Replaced {
            workspace: name.clone(),
            machine: body.writer.name.clone(),
            backup: backup.display().to_string(),
            rows: lacked.rows,
            operations: lacked.operations,
            settled_items: lacked.settled_items,
            seq: op.seq,
            at: orcnotes_core::clock::now(),
            lacked_rows: lacked.row_gids.into_iter().collect(),
            lacked_operations: lacked.operation_ids.into_iter().collect(),
            unsettled_items: lacked.settled_item_gids.into_iter().collect(),
        };
        let machine = snapshot.machine.clone();
        let written_at = snapshot.written_at.clone();
        let kind = snapshot.operation.kind();
        let envelope_op = op.envelope.op.clone();
        let applied_at = applied_at.to_owned();
        self.store()?.write_unscoped(|tx| {
            copies::advance(tx, &key, op.seq)?;
            tx.execute(
                "INSERT INTO sync_applied (seq, op, workspace, machine, kind, state, applied_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'applied', ?6)
                 ON CONFLICT DO NOTHING",
                rusqlite::params![op.seq, envelope_op, gid, machine, kind, applied_at],
            )?;
            if let Operation::OperationPart(part) = &op.envelope.operation {
                tx.execute(
                    "DELETE FROM sync_state WHERE key LIKE ?1",
                    [format!("part:{}:%", part.args.of)],
                )?;
            }
            orcnotes_core::sync::awaiting::clear(tx, gid, lost)?;
            // Another machine's share of the switch decides the workspace:
            // this machine's own, sent or due, is moot.
            orcnotes_core::sync::switch::forget_sent(tx, gid)?;
            orcnotes_core::sync::switch::forget_due(tx, gid)?;
            orcnotes_core::sync::switch::forget_behind(tx, gid)?;
            if let Some(former_owner) = &former_owner {
                orcnotes_core::sync::awaiting::record_former_owner(tx, gid, former_owner)?;
            }
            // What an earlier replacement lacked may be back now.
            orcnotes_core::sync::awaiting::recount_replaced(tx, gid)?;
            orcnotes_core::sync::awaiting::log_replaced(tx, gid, &logged)?;
            let id: i64 =
                tx.query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
                    row.get(0)
                })?;
            // A session the snapshot's machine ran names no machine there,
            // since it ran on that machine: here it's that machine's, not
            // this one's, as a link's copy has it (#251's review, H1).
            let writer_row = orcnotes_core::machine::remember(
                tx,
                &orcnotes_core::sync::scope::Machine {
                    gid: machine.clone(),
                    name: body.writer.name.clone(),
                    slot: body.writer.slot,
                },
            )?;
            tx.execute(
                "UPDATE sessions SET machine_id = ?2 WHERE workspace_id = ?1 AND machine_id IS NULL",
                rusqlite::params![id, writer_row],
            )?;
            orcnotes_core::sync::links::add(tx, id, &machine, true, None, &written_at, None)?;
            Ok(())
        })?;
        // This machine links it on the service, as every other machine
        // learns from its `workspace.link`.
        if let (Some(writer), Some(this)) = (writer, this) {
            let reason = reason.unwrap_or_else(|| {
                "Linked here before this sync service; it holds the workspace as the service's first snapshot of it has it.".to_owned()
            });
            let store = self.store()?;
            store.set_writer(Some(writer));
            let recorded = store.write(|tx| {
                let id: i64 =
                    tx.query_row("SELECT id FROM workspaces WHERE gid = ?1", [gid], |row| {
                        row.get(0)
                    })?;
                let link = orcnotes_core::sync::scope::new_gid();
                let now =
                    orcnotes_core::sync::scope::time().unwrap_or_else(orcnotes_core::clock::now);
                orcnotes_core::sync::links::add(
                    tx,
                    id,
                    &this,
                    false,
                    Some(&reason),
                    &now,
                    Some(&link),
                )?;
                // A session that ran on this machine under its identity on
                // the service it was on, started there or moved there by a
                // resume, stays this machine's here: the link names that
                // identity, so every database takes it as this machine
                // (issue #248).
                let former =
                    orcnotes_core::sync::identity::moved_onto_other_services(tx, id, &this)?;
                orcnotes_core::sync::links::record_with(
                    tx,
                    orcnotes_core::sync::operation::Ref {
                        gid: gid.to_owned(),
                        was: name.clone(),
                    },
                    &reason,
                    former,
                    link,
                )
            });
            store.set_writer(None);
            recorded?;
        }
        Ok(Outcome::Applied)
    }

    /// Logs the arrival `op` of the workspace `gid`, of the kind `kind`, as
    /// applied as nothing, moving the workspace's cursor past it and
    /// letting its parts go.
    fn as_nothing(&mut self, gid: &str, op: &Relayed, kind: &str) -> Result<Outcome> {
        let key = crate::link::linked_cursor_key(gid);
        let envelope = &op.envelope;
        self.store()?.write_unscoped(|tx| {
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
                    kind,
                    orcnotes_core::clock::now()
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
        Ok(Outcome::Skipped)
    }

    /// Records this machine's link of the workspace `gid`, linked on
    /// another service, once its own snapshot of it is the first the
    /// service numbered, naming its identities on other services that a
    /// session in it ran on (issue #248). Sent only then, so a machine
    /// whose snapshot lost sends just the link it records on taking the
    /// first one, and every database holds the same row of it (round 1 of
    /// #265's review, L1).
    fn link_moved(&mut self, gid: &str) -> Result<()> {
        let files = orcnotes_core::sync::settings::Files::in_dir(self.data);
        // A catch-up runs only while this machine is connected.
        let writer = orcnotes_core::sync::settings::writer(&files)?.ok_or_else(|| {
            Error::new(
                ErrorCode::SyncNotConnected,
                "this machine isn't connected to a sync service, so it can't link the workspace its own snapshot shared there; run `orcnotes sync status`",
            )
        })?;
        let this = writer.this.gid.clone();
        let store = self.store()?;
        store.set_writer(Some(writer));
        let recorded = store.write(|tx| {
            let (id, name): (i64, String) = tx.query_row(
                "SELECT id, name FROM workspaces WHERE gid = ?1",
                [gid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            orcnotes_core::sync::links::record_moved(
                tx,
                orcnotes_core::sync::operation::Ref {
                    gid: gid.to_owned(),
                    was: name,
                },
                id,
                &this,
            )
        });
        store.set_writer(None);
        recorded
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

    /// Counts an operation applied into a copy while the open transaction
    /// stays open, committing that first when it holds as many as
    /// [`Own::count`] lets it: so a transaction holds this database's write
    /// lock for at most that many operations, those applied into copies
    /// meanwhile included (round 3 of PR #210's review, M).
    pub(crate) fn alongside(&mut self) -> Result<()> {
        if self.store.is_none() {
            return Ok(());
        }
        if self.ops >= PER_TRANSACTION.max(self.taken) {
            return self.commit_so_far();
        }
        self.ops += 1;
        Ok(())
    }

    /// How many operations this catch-up has applied or taken back here.
    pub(crate) fn replays(&self) -> usize {
        self.replays
    }

    fn apply_rewound(&mut self) -> Result<()> {
        let rewound = std::mem::take(&mut self.rewound);
        let any = !rewound.is_empty();
        for (gid, ops) in rewound {
            for unconfirmed in ops {
                self.apply_again(&gid, &unconfirmed)?;
            }
        }
        if any {
            self.store()?.write_unscoped(undo::forget_set_aside)?;
        }
        Ok(())
    }

    /// Rewinds this machine's unconfirmed operations of the workspace
    /// `gid`, which the service orders after what arrives now, once per
    /// transaction: why it couldn't, when it couldn't.
    fn rewind_once(&mut self, gid: &str) -> Result<Option<String>> {
        if self.rewound.contains_key(gid) {
            return Ok(None);
        }
        match self.store()?.write_unscoped(|tx| undo::rewind(tx, gid))? {
            Ok(rewound) => {
                self.taken += rewound.len();
                self.replays += rewound.len();
                self.rewound.insert(gid.to_owned(), rewound);
                Ok(None)
            }
            Err(why) => Ok(Some(why)),
        }
    }

    /// Stops the sync of the workspace `gid` here at `op`, which the rewind
    /// beneath it couldn't be made for, `why`: the arrival isn't applied or
    /// logged, and the workspace's own cursor stays before it, so `sync
    /// rebuild` takes it up from there (sync-service FR-019).
    fn stop(&mut self, gid: &str, op: &Relayed, why: String) -> Result<Outcome> {
        let stop = stopped::Stop {
            workspace: gid.to_owned(),
            seq: op.seq,
            op: op.envelope.op.clone(),
            why: format!(
                "this machine's own operations of it, which the service ordered after the operation, couldn't be rewound beneath it: {why}"
            ),
            at: orcnotes_core::clock::now(),
        };
        self.record_stop(&stop)?;
        let refusal = stopped::refusal(self.store()?.connection(), gid)?
            .map(|refusal| refusal.message)
            .unwrap_or_default();
        Ok(Outcome::Ignored(refusal))
    }

    /// Records `stop` in the open transaction.
    fn record_stop(&mut self, stop: &stopped::Stop) -> Result<()> {
        if self.rebuilding.as_deref() == Some(stop.workspace.as_str()) {
            self.stopped_again = true;
        }
        self.store()?.write_unscoped(|tx| stopped::record(tx, stop))
    }

    fn commit(&mut self) -> Result<()> {
        let Some(mut store) = self.store.take() else {
            return Ok(());
        };
        let committed = store.end_catch_up(true);
        self.lock = None;
        self.released += 1;
        self.ops = 0;
        self.taken = 0;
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
        // What the rewind set aside, naming a row this applied again, goes
        // back, outside its new undo log.
        self.store()?.write_unscoped(undo::put_back)?;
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

/// What `orcnotes sync rebuild` did: the workspace, the service's `seq` it
/// took the workspace up from, and how many operations it applied there.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Rebuilt {
    pub workspace: String,
    pub from: i64,
    pub applied: usize,
}

/// Syncs the workspace named `name`, whose sync stopped here, again from
/// where it stopped (sync-service FR-019): every operation of it the
/// service holds past its own cursor is applied in order, as a catch-up
/// applies them, this machine's own confirmed, and once it has caught up,
/// its stop is cleared, kept with `reason`, in the same transaction as the
/// last of them. Until then the workspace stays stopped, so no write and no
/// other catch-up touches it; a rebuild that fails partway leaves it so,
/// what it applied kept, and the next one goes on from there (review round
/// 2 of PR #210, H). Until a later build rebuilds the workspace from the
/// service (T6.10), this is what recovers it once what stopped it is gone,
/// as after an update. One that stops again is refused with
/// `SYNC_WORKSPACE_STOPPED`, saying why; one whose sync hasn't stopped with
/// `NO_CHANGE`.
pub(crate) fn rebuild(
    files: &orcnotes_core::sync::settings::Files,
    timeouts: orcnotes_sync_client::Timeouts,
    name: &str,
    reason: &str,
) -> Result<Rebuilt> {
    use orcnotes_sync_client::{Client, ServiceUrl};
    let data = files.dir();
    let connection = files.connection()?.ok_or_else(|| {
        Error::new(
            ErrorCode::SyncNotConnected,
            "this machine isn't connected to a sync service, so it has no workspace whose sync stopped; connect it with `orcnotes sync connect <url> --token <connect-token>`",
        )
    })?;
    let token = files.token()?.ok_or_else(|| {
        Error::new(
            ErrorCode::SyncNotConnected,
            "this machine has no token for its sync service; run `orcnotes sync status`",
        )
    })?;
    let url = ServiceUrl::parse(&connection.service.url)
        .map_err(|why| Error::new(ErrorCode::Storage, why))?;
    let (gid, from) = {
        let mut store = Store::open(data)?;
        let found = store.read(|tx| {
            let workspace = orcnotes_core::workspace::find_by_name(tx, name)?;
            let gid = orcnotes_core::workspace::gid(tx, &workspace)?.ok_or_else(|| {
                Error::new(
                    ErrorCode::NoChange,
                    format!("the workspace '{name}' isn't synced, so its sync hasn't stopped; nothing was changed"),
                )
            })?;
            let stop = stopped::of(tx, &gid)?;
            let from = copies::read_key(tx, &crate::link::linked_cursor_key(&gid))?.unwrap_or(0);
            Ok((gid, stop, from))
        })?;
        let (gid, stop, from) = found;
        if stop.is_none() {
            return Err(Error::new(
                ErrorCode::NoChange,
                format!(
                    "the workspace '{name}' is syncing here, so there's nothing to rebuild; nothing was changed. `orcnotes sync status` lists each workspace whose sync stopped"
                ),
            )
            .with_details(serde_json::json!({"workspace": name})));
        }
        (gid, from)
    };
    let client = Client::new(&url, timeouts);
    let failed = |failure| crate::sync_now::refusal(files, url.as_str(), failure, None);
    let mine = copies::own_identities(data, &connection.machine.id)?;
    let mut own = Own::rebuilding(data, &gid);
    let mut applied = 0;
    let mut after = from;
    'pages: loop {
        // The rebuild has caught up once a page that ends the service's
        // operations was fetched and applied holding the `apply.lock`
        // throughout, so no other catch-up passed an operation of the
        // workspace by, stopped, after this one fetched past it. It holds
        // no transaction while it waits on the network.
        own.settle()?;
        let held = (own.lock.is_some(), own.released);
        let answer = client.catch_up(&token, after).map_err(failed)?;
        let count = answer.ops.len();
        for raw in &answer.ops {
            after = raw["seq"].as_i64().unwrap_or(after);
            if raw["envelope"]["workspace"].as_str() != Some(gid.as_str()) {
                continue;
            }
            // Read as a catch-up reads it, so a newer body version stops
            // the rebuild too (sync-service FR-021).
            let envelope = match copies::readable(&raw["envelope"]) {
                Ok(envelope) => envelope,
                Err(why) => {
                    own.record_stop(&stopped::Stop {
                        workspace: gid.clone(),
                        seq: after,
                        op: raw["envelope"]["op"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                        why,
                        at: orcnotes_core::clock::now(),
                    })?;
                    break 'pages;
                }
            };
            let op = Relayed {
                seq: after,
                received_at: raw["received_at"].as_str().unwrap_or_default().to_owned(),
                envelope,
            };
            if mine.contains(&op.envelope.machine) {
                own.echo(&op)?;
                continue;
            }
            match own.arrive(&op)? {
                Outcome::Applied => applied += 1,
                Outcome::Ignored(_) if own.stopped_again => break 'pages,
                // A whole sent in parts that this build can't read stops
                // the rebuild at its last part, as one relayed whole does.
                Outcome::UpdateRequired(stop) => {
                    own.record_stop(&stopped::Stop {
                        workspace: gid.clone(),
                        seq: after,
                        op: stop.op,
                        why: stop.why,
                        at: orcnotes_core::clock::now(),
                    })?;
                    break 'pages;
                }
                _ => {}
            }
        }
        if count < orcnotes_sync_client::send::CATCH_UP_PAGE {
            if held == (true, own.released) && own.lock.is_some() {
                break;
            }
            own.hold()?;
        }
    }
    if !own.stopped_again {
        own.store()?.write_unscoped(|tx| {
            stopped::clear(tx, &gid)?;
            tx.execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                rusqlite::params![
                    format!("workspace_rebuilt:{gid}"),
                    serde_json::json!({
                        "at": orcnotes_core::clock::now(),
                        "reason": reason,
                        "from": from,
                    })
                    .to_string()
                ],
            )?;
            Ok(())
        })?;
    }
    own.finish(None)?;
    let store = Store::open(data)?;
    if let Some(refusal) = stopped::refusal(store.connection(), &gid)? {
        return Err(refusal);
    }
    Ok(Rebuilt {
        workspace: name.to_owned(),
        from,
        applied,
    })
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

    mod given_a_transaction_that_rewound_nothing_holding_as_many_operations_as_one_applies {
        use super::*;

        #[test]
        fn when_one_more_is_counted_then_the_transaction_commits_first() {
            let data = tempfile::tempdir().unwrap();
            let mut own = open_with(data.path(), PER_TRANSACTION);

            own.count().unwrap();

            assert!(own.store.is_none());
        }
    }

    mod given_a_transaction_that_rewound_more_operations_than_one_applies {
        use super::*;

        /// The operations of this machine's own it rewound.
        const TAKEN: usize = 6 * PER_TRANSACTION;

        #[test]
        fn when_fewer_than_it_rewound_are_counted_then_the_transaction_stays_open() {
            let data = tempfile::tempdir().unwrap();
            let mut own = open_with(data.path(), TAKEN - 1);
            own.taken = TAKEN;

            own.count().unwrap();

            assert!(own.store.is_some());
        }

        #[test]
        fn when_as_many_as_it_rewound_are_counted_then_the_transaction_commits_first() {
            let data = tempfile::tempdir().unwrap();
            let mut own = open_with(data.path(), TAKEN);
            own.taken = TAKEN;

            own.count().unwrap();

            assert!(own.store.is_none());
        }
    }

    mod given_a_transaction_that_rewound_nothing_holding_fewer_operations_than_one_applies {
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
