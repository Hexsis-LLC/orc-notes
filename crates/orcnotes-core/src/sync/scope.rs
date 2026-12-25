//! The scope one write runs in (sync-service FR-014, ADR 0002's 2026-12-01
//! note): the one time every row it writes carries, which its caller gives;
//! the machine that writes, when it's connected; and where its new rows'
//! global IDs and short-ID numbers come from.
//!
//! A write on this machine makes each one fresh and records it, so its
//! operation can carry them; replaying an operation hands back the ones it
//! recorded, in the same order, so every machine names the rows it adds the
//! same way. A row two machines can make apart under one name, such as a
//! friction key, takes a global ID derived from that name instead
//! ([`derived_gid`], [`next_gid_as`]), still recorded, and a replay that
//! finds the row already held here under the next recorded global ID
//! passes over it without making it ([`pass_over_gid`]). The database
//! reaches the scope through the SQL functions
//! [`register`] adds: an insert trigger gives each synced row its global ID
//! with `orcnotes_gid()`, and each history row its operation, machine, and
//! time applied.
//!
//! The scope lives in a thread-local for the length of one transaction:
//! SQLite calls the functions on the thread that runs the statement.

use crate::error::{Error, ErrorCode, Result};
use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;
use std::cell::RefCell;
use std::collections::VecDeque;

/// A machine, as a write names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    /// Its global ID, which the sync service gave it.
    pub gid: String,
    pub name: String,
    /// Its slot, 1 to 9, which numbers its short IDs.
    pub slot: u8,
}

/// The connected machine that writes, and the machines it knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Writer {
    pub this: Machine,
    /// Every machine the service last listed, this one included.
    pub known: Vec<Machine>,
    /// The ID of the service this machine writes as `this` for, on its own
    /// connection, live or paused; `None` for another machine's write that
    /// a replay applies. A write records this identity's service
    /// ([`crate::sync::identity`]).
    pub service: Option<String>,
}

/// What a write recorded: its new rows' global IDs and short-ID numbers, in
/// the order it made them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recorded {
    pub gids: Vec<String>,
    pub numbers: Vec<i64>,
}

enum Source {
    Fresh(Recorded),
    Replay {
        gids: VecDeque<String>,
        numbers: VecDeque<i64>,
        /// Why the replay asked for more than was recorded, once it has:
        /// it diverged then, even if the write went on and succeeded.
        overrun: Option<&'static str>,
    },
}

struct Scope {
    time: String,
    writer: Option<Writer>,
    /// The operation's global ID, when the write records or replays one.
    op: Option<String>,
    /// When this machine applied the write: its time for its own write, the
    /// time it replayed one for another's.
    applied_at: String,
    source: Source,
}

thread_local! {
    static CURRENT: RefCell<Option<Scope>> = const { RefCell::new(None) };
    /// A `sync_state` key and value every write in [`with_cursor`] stores
    /// in its own transaction.
    static CURSOR: RefCell<Option<(String, i64)>> = const { RefCell::new(None) };
}

/// Runs `f`, storing `key` as `value` in `sync_state` in the transaction of
/// every write it makes, so a read-only copy's cursor moves with the
/// operation it applies (sync-service FR-018): an operation and its cursor
/// commit together, or neither does.
pub fn with_cursor<T>(key: &str, value: i64, f: impl FnOnce() -> T) -> T {
    let before = CURSOR.with(|cursor| cursor.replace(Some((key.to_owned(), value))));
    let result = f();
    CURSOR.with(|cursor| *cursor.borrow_mut() = before);
    result
}

/// Stores the [`with_cursor`] in effect, if one is, in `tx`.
pub(crate) fn store_cursor(tx: &rusqlite::Connection) -> Result<()> {
    if let Some((key, value)) = CURSOR.with(|cursor| cursor.borrow().clone()) {
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![key, value.to_string()],
        )?;
    }
    Ok(())
}

/// Runs a write of this machine's at `time` by `writer`, making each global
/// ID and number fresh, and returns what it recorded. When the writer is
/// connected, the write gets an operation ID, [`op`].
pub fn record<T>(
    time: String,
    writer: Option<Writer>,
    f: impl FnOnce() -> Result<T>,
) -> (Result<T>, Recorded) {
    let op = writer.as_ref().map(|_| new_gid());
    let scope = Scope {
        applied_at: time.clone(),
        time,
        writer,
        op,
        source: Source::Fresh(Recorded::default()),
    };
    let (result, scope) = within(scope, f);
    let recorded = match scope.source {
        Source::Fresh(recorded) => recorded,
        Source::Replay { .. } => Recorded::default(),
    };
    (result, recorded)
}

/// Replays operation `op`, written at `time` by `writer`, applied at
/// `applied_at`, handing back the global IDs and numbers it recorded. It
/// fails when the write asks for more than were recorded, even if it goes
/// on and succeeds, or leaves some unused, since the replay then didn't do
/// what the write did; its caller rolls back what it wrote (#227).
pub fn replay<T>(
    op: String,
    time: String,
    applied_at: String,
    writer: Option<Writer>,
    recorded: Recorded,
    f: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let scope = Scope {
        time,
        writer,
        op: Some(op),
        applied_at,
        source: Source::Replay {
            gids: recorded.gids.into(),
            numbers: recorded.numbers.into(),
            overrun: None,
        },
    };
    let (result, scope) = within(scope, f);
    // A write that asked for more than was recorded diverged, whatever it
    // did with the refusal (#227).
    if let Source::Replay {
        overrun: Some(why), ..
    } = &scope.source
    {
        return Err(diverged(why));
    }
    let value = result?;
    if let Source::Replay { gids, numbers, .. } = scope.source
        && (!gids.is_empty() || !numbers.is_empty())
    {
        return Err(diverged("it made fewer rows than the operation recorded"));
    }
    Ok(value)
}

fn within<T>(scope: Scope, f: impl FnOnce() -> Result<T>) -> (Result<T>, Scope) {
    let previous = CURRENT.with(|current| current.borrow_mut().replace(scope));
    let result = f();
    let scope = CURRENT
        .with(|current| std::mem::replace(&mut *current.borrow_mut(), previous))
        .expect("the scope set above");
    (result, scope)
}

/// The next of a replay's `recorded` global IDs or numbers, or, when none
/// is left, its divergence, kept in `overrun` as why.
fn pop_recorded<T>(
    recorded: &mut VecDeque<T>,
    overrun: &mut Option<&'static str>,
    why: &'static str,
) -> Result<T> {
    recorded.pop_front().ok_or_else(|| {
        overrun.get_or_insert(why);
        diverged(why)
    })
}

fn diverged(why: &str) -> Error {
    Error::new(
        ErrorCode::Storage,
        format!("replaying an operation didn't match what it recorded: {why}"),
    )
}

/// The time of the write in progress, if one is.
pub fn time() -> Option<String> {
    CURRENT.with(|current| current.borrow().as_ref().map(|scope| scope.time.clone()))
}

/// The connected machine that writes, if a write is in progress on one.
pub fn writer() -> Option<Writer> {
    CURRENT.with(|current| {
        current
            .borrow()
            .as_ref()
            .and_then(|scope| scope.writer.clone())
    })
}

/// The operation the write in progress records or replays, if any.
pub fn op() -> Option<String> {
    CURRENT.with(|current| current.borrow().as_ref().and_then(|scope| scope.op.clone()))
}

/// Starts the next operation of a write that records several, each with its
/// own ID and rows, in one transaction, as `entry delete` with several
/// entries does (prune-old-work FR-008): what follows is recorded under a
/// new operation ID. The caller has recorded the one before. A replay, which
/// runs one operation, is left as it is.
///
/// It doesn't support the `sharing` feature, which is off in every release:
/// [`super::undo::keep_own`] would log the undo of every operation of the
/// transaction as the last one's.
pub fn next_operation() {
    CURRENT.with(|current| {
        if let Some(scope) = current.borrow_mut().as_mut()
            && let Source::Fresh(recorded) = &mut scope.source
        {
            *recorded = Recorded::default();
            scope.op = scope.op.as_ref().map(|_| new_gid());
        }
    });
}

/// What the write in progress has recorded so far, when it's this
/// machine's own write: what its operation carries.
pub fn recorded_so_far() -> Option<Recorded> {
    CURRENT.with(
        |current| match current.borrow().as_ref().map(|scope| &scope.source) {
            Some(Source::Fresh(recorded)) => Some(recorded.clone()),
            _ => None,
        },
    )
}

/// Whether the write in progress replays another write's operation, whose
/// rows were named by global ID and checked before it ran.
pub fn replaying() -> bool {
    CURRENT.with(|current| {
        matches!(
            current.borrow().as_ref().map(|scope| &scope.source),
            Some(Source::Replay { .. })
        )
    })
}

/// Runs `check`, unless the write in progress is a replay: a rule that asks
/// about the machine it runs on is judged once, by the machine that wrote
/// (ADR 0019). Whether an instruction applies here or was removed by now, or
/// a workspace is this machine's own, has another answer in a copy, and a
/// refusal there would stop the copy at work its writer has.
///
/// A rule on work the copy holds, such as a workflow's transitions, isn't
/// one of these and keeps running in a replay.
pub fn judged_by_its_writer(check: impl FnOnce() -> Result<()>) -> Result<()> {
    if replaying() { Ok(()) } else { check() }
}

/// When the write in progress is applied here, if one is in progress.
pub fn applied_at() -> Option<String> {
    CURRENT.with(|current| {
        current
            .borrow()
            .as_ref()
            .map(|scope| scope.applied_at.clone())
    })
}

/// A new UUID version 7, as text.
pub fn new_gid() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// The next global ID: made fresh and recorded, or the next recorded one
/// when replaying. Outside a write it's made fresh.
pub fn next_gid() -> Result<String> {
    CURRENT.with(|current| {
        let mut current = current.borrow_mut();
        match current.as_mut().map(|scope| &mut scope.source) {
            None => Ok(new_gid()),
            Some(Source::Fresh(recorded)) => {
                let gid = new_gid();
                recorded.gids.push(gid.clone());
                Ok(gid)
            }
            Some(Source::Replay { gids, overrun, .. }) => pop_recorded(
                gids,
                overrun,
                "it made more rows than the operation recorded",
            ),
        }
    })
}

/// A UUID version 5 named `name` within `namespace`, itself a UUID, as
/// text: the same on every machine, so two machines that make the same row
/// apart name it alike. `None` when `namespace` isn't a UUID.
pub fn derived_gid(namespace: &str, name: &str) -> Option<String> {
    let namespace = uuid::Uuid::parse_str(namespace).ok()?;
    Some(uuid::Uuid::new_v5(&namespace, name.as_bytes()).to_string())
}

/// The next global ID for a row any machine could make apart under one
/// name, whose global ID `derived` is derived from that name: `derived`,
/// recorded, or the next recorded one when replaying. Outside a write it's
/// `derived`.
pub fn next_gid_as(derived: String) -> Result<String> {
    CURRENT.with(|current| {
        let mut current = current.borrow_mut();
        match current.as_mut().map(|scope| &mut scope.source) {
            None => Ok(derived),
            Some(Source::Fresh(recorded)) => {
                recorded.gids.push(derived.clone());
                Ok(derived)
            }
            Some(Source::Replay { gids, overrun, .. }) => pop_recorded(
                gids,
                overrun,
                "it made more rows than the operation recorded",
            ),
        }
    })
}

/// Passes over the row named `gid` that this machine already holds, where
/// the write being replayed made it: when the next recorded global ID is
/// `gid`, the replay uses it up and makes no row for it. Whether it did.
pub fn pass_over_gid(gid: &str) -> bool {
    CURRENT.with(|current| {
        let mut current = current.borrow_mut();
        match current.as_mut().map(|scope| &mut scope.source) {
            Some(Source::Replay { gids, .. }) if gids.front().map(String::as_str) == Some(gid) => {
                gids.pop_front();
                true
            }
            _ => false,
        }
    })
}

/// The next short-ID number: `compute` picks it from this machine's slot,
/// if it's connected, and it's recorded; when replaying it's the next
/// recorded one.
pub fn next_number(compute: impl FnOnce(Option<u8>) -> Result<i64>) -> Result<i64> {
    let replayed = CURRENT.with(|current| {
        let mut current = current.borrow_mut();
        match current.as_mut().map(|scope| &mut scope.source) {
            Some(Source::Replay {
                numbers, overrun, ..
            }) => Some(pop_recorded(
                numbers,
                overrun,
                "it numbered more rows than the operation recorded",
            )),
            _ => None,
        }
    });
    if let Some(number) = replayed {
        return number;
    }
    let slot = writer().map(|writer| writer.this.slot);
    let number = compute(slot)?;
    CURRENT.with(|current| {
        if let Some(Scope {
            source: Source::Fresh(recorded),
            ..
        }) = current.borrow_mut().as_mut()
        {
            recorded.numbers.push(number);
        }
    });
    Ok(number)
}

/// The largest short-ID number this machine hands out or accepts from a
/// snapshot, far above any real count, so numbering never overflows.
pub const NUMBER_CEILING: i64 = 1_000_000_000_000;

fn out_of_numbers() -> Error {
    Error::new(
        ErrorCode::Storage,
        format!("no short ID is left: every number up to {NUMBER_CEILING} is taken"),
    )
}

/// The smallest number above `highest` that ends in `slot`, or the next one
/// after `highest` when there's no slot: how a connected machine numbers a
/// new entry, fog item, or instruction so no other machine takes it
/// (ADR 0015). A number above [`NUMBER_CEILING`] is refused, never wrapped.
/// The next number above `highest` for a global, harness, or machine
/// instruction of the machine in `slot`: one whose last two digits are the
/// slot and 0, such as 20, 120, 220 for slot 2, so no two machines'
/// instructions share a number, nor do they share one with a workspace's,
/// which end in 1 to 9 (sync-service phase 5, FR-035; the owner's "Number by
/// machine slot").
pub fn machine_number_after(highest: i64, slot: u8) -> Result<i64> {
    let ending = i64::from(slot) * 10;
    let base = (highest - highest.rem_euclid(100)).checked_add(ending);
    base.and_then(|base| {
        if base > highest {
            Some(base)
        } else {
            base.checked_add(100)
        }
    })
    .filter(|next| *next <= NUMBER_CEILING)
    .ok_or_else(out_of_numbers)
}

/// Whether `number` is one the machine in `slot` numbers its global,
/// harness, and machine instructions with ([`machine_number_after`]).
pub fn in_machine_numbers(number: i64, slot: u8) -> bool {
    number.rem_euclid(100) == i64::from(slot) * 10
}

pub fn number_after(highest: i64, slot: Option<u8>) -> Result<i64> {
    let next = match slot {
        None => highest.checked_add(1),
        Some(slot) => {
            let slot = i64::from(slot);
            let base = (highest - highest.rem_euclid(10)).checked_add(slot);
            base.and_then(|base| {
                if base > highest {
                    Some(base)
                } else {
                    base.checked_add(10)
                }
            })
        }
    };
    next.filter(|next| *next <= NUMBER_CEILING)
        .ok_or_else(out_of_numbers)
}

/// A new instruction's number. Unconnected, the next above `everywhere`,
/// every instruction's highest. Connected, a global or harness instruction
/// takes the next above `everywhere` that ends in 0, which no slot is, so it
/// never meets a synced number; a workspace instruction takes the next above
/// `around`, the highest in its workspace and among this machine's global
/// and harness ones, that ends in the machine's slot.
pub fn instruction_number(
    everywhere: i64,
    around: i64,
    machine_level: bool,
    slot: Option<u8>,
) -> Result<i64> {
    match (slot, machine_level) {
        (None, _) => number_after(everywhere, None),
        (Some(slot), true) => machine_number_after(everywhere, slot),
        (Some(slot), false) => number_after(around, Some(slot)),
    }
}

/// Adds the functions the schema's triggers call to `conn`:
/// `orcnotes_gid()`, `orcnotes_fact_gid()`, `orcnotes_number(everywhere,
/// around, machine_level)`,
/// `orcnotes_op()`,
/// `orcnotes_machine()`, and `orcnotes_applied_at()`. A fact's global ID,
/// for a checkpoint and its items, which the writing machine judged, is
/// always made fresh: the operation's `effects` carry it.
pub fn register(conn: &Connection) -> Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8;
    conn.create_scalar_function("orcnotes_gid", 0, flags, |_| {
        next_gid().map_err(|error| rusqlite::Error::UserFunctionError(Box::new(error)))
    })?;
    conn.create_scalar_function("orcnotes_fact_gid", 0, flags, |_| Ok(new_gid()))?;
    conn.create_scalar_function("orcnotes_number", 3, flags, |ctx| {
        let everywhere: Option<i64> = ctx.get(0)?;
        let around: Option<i64> = ctx.get(1)?;
        let machine_level: bool = ctx.get(2)?;
        next_number(|slot| {
            instruction_number(
                everywhere.unwrap_or(0),
                around.unwrap_or(0),
                machine_level,
                slot,
            )
        })
        .map_err(|error| rusqlite::Error::UserFunctionError(Box::new(error)))
    })?;
    conn.create_scalar_function("orcnotes_op", 0, flags, |_| Ok(op()))?;
    conn.create_scalar_function("orcnotes_machine", 0, flags, |_| {
        Ok(writer().map(|writer| writer.this.gid))
    })?;
    conn.create_scalar_function("orcnotes_applied_at", 0, flags, |_| Ok(applied_at()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    mod given_a_machine_level_instruction_in_slot_2 {
        use super::*;

        #[test]
        fn when_the_highest_number_ends_below_20_then_the_next_ends_in_20_in_the_same_hundred() {
            assert_eq!(machine_number_after(14, 2).unwrap(), 20);
        }

        #[test]
        fn when_the_highest_number_ends_above_20_then_the_next_is_in_the_next_hundred() {
            assert_eq!(machine_number_after(57, 2).unwrap(), 120);
        }

        #[test]
        fn when_the_highest_number_ends_in_20_then_the_next_is_a_hundred_more() {
            assert_eq!(machine_number_after(120, 2).unwrap(), 220);
        }

        #[test]
        fn then_220_is_one_of_its_numbers_and_210_isnt() {
            assert_eq!(
                (in_machine_numbers(220, 2), in_machine_numbers(210, 2)),
                (true, false)
            );
        }
    }

    mod given_a_slot {
        use super::*;

        #[test]
        fn when_the_highest_number_ends_below_it_then_the_next_ends_in_it_in_the_same_ten() {
            assert_eq!(number_after(42, Some(7)).unwrap(), 47);
        }

        #[test]
        fn when_the_highest_number_ends_above_it_then_the_next_is_in_the_next_ten() {
            assert_eq!(number_after(48, Some(7)).unwrap(), 57);
        }

        #[test]
        fn when_the_highest_number_ends_in_it_then_the_next_is_ten_more() {
            assert_eq!(number_after(47, Some(7)).unwrap(), 57);
        }

        #[test]
        fn when_nothing_is_numbered_yet_then_the_first_is_the_slot() {
            assert_eq!(number_after(0, Some(3)).unwrap(), 3);
        }
    }

    #[test]
    fn given_no_slot_when_numbering_then_it_is_one_more() {
        assert_eq!(number_after(41, None).unwrap(), 42);
    }

    mod given_a_recorded_write {
        use super::*;

        fn recorded() -> Recorded {
            record("2026-12-01T10:00:00.000Z".to_owned(), None, || {
                next_gid()?;
                next_number(|_| Ok(5))?;
                next_gid()
            })
            .1
        }

        #[test]
        fn then_it_recorded_each_global_id() {
            assert_eq!(recorded().gids.len(), 2);
        }

        #[test]
        fn then_it_recorded_each_number() {
            assert_eq!(recorded().numbers, [5]);
        }

        #[test]
        fn when_it_is_replayed_then_it_hands_back_the_same_ids() {
            let recorded = recorded();
            let expected = recorded.gids.clone();
            let replayed = replay(
                "op".to_owned(),
                "2026-12-01T10:00:00.000Z".to_owned(),
                "2026-12-01T10:00:01.000Z".to_owned(),
                None,
                recorded,
                || {
                    let first = next_gid()?;
                    next_number(|_| Ok(99))?;
                    Ok(vec![first, next_gid()?])
                },
            )
            .unwrap();
            assert_eq!(replayed, expected);
        }

        #[test]
        fn when_a_replay_makes_more_rows_then_it_fails() {
            let result = replay(
                "op".to_owned(),
                "t".to_owned(),
                "t".to_owned(),
                None,
                Recorded::default(),
                next_gid,
            );
            assert!(result.is_err());
        }

        /// A command that commits one write and then reports a refusal
        /// replays as succeeding; a refusal for asking more than was
        /// recorded still fails the replay (#227).
        #[test]
        fn when_a_replay_makes_more_rows_and_sets_the_refusal_aside_then_it_fails() {
            let result = replay(
                "op".to_owned(),
                "t".to_owned(),
                "t".to_owned(),
                None,
                Recorded::default(),
                || {
                    let _ = next_gid();
                    Ok(())
                },
            );
            assert!(result.is_err());
        }

        #[test]
        fn when_a_replay_numbers_more_rows_and_sets_the_refusal_aside_then_it_fails() {
            let result = replay(
                "op".to_owned(),
                "t".to_owned(),
                "t".to_owned(),
                None,
                Recorded::default(),
                || {
                    let _ = next_number(|_| Ok(1));
                    Ok(())
                },
            );
            assert!(result.is_err());
        }

        #[test]
        fn when_a_replay_makes_fewer_rows_then_it_fails() {
            let result = replay(
                "op".to_owned(),
                "t".to_owned(),
                "t".to_owned(),
                None,
                recorded(),
                || Ok(()),
            );
            assert!(result.is_err());
        }
    }

    mod given_a_write_that_records_a_derived_global_id_then_a_fresh_one {
        use super::*;

        const DERIVED: &str = "6f2c0b8e-2d3a-5e7f-9a1b-0c4d5e6f7a8b";

        fn recorded() -> Recorded {
            record("t".to_owned(), None, || {
                next_gid_as(DERIVED.to_owned())?;
                next_gid()
            })
            .1
        }

        fn replay_with(f: impl FnOnce() -> Result<()>) -> Result<()> {
            replay(
                "op".to_owned(),
                "t".to_owned(),
                "t".to_owned(),
                None,
                recorded(),
                f,
            )
        }

        #[test]
        fn then_it_recorded_the_derived_one_first() {
            assert_eq!(recorded().gids[0], DERIVED);
        }

        #[test]
        fn when_a_replay_passes_over_a_row_it_holds_under_that_global_id_then_it_succeeds() {
            let result = replay_with(|| {
                pass_over_gid(DERIVED);
                next_gid().map(drop)
            });
            assert!(result.is_ok());
        }

        #[test]
        fn when_a_replay_holds_the_row_under_another_global_id_then_it_doesnt_pass_over() {
            let mut passed = true;
            let _ = replay_with(|| {
                passed = pass_over_gid("01900000-0000-7000-8000-000000000224");
                Ok(())
            });
            assert!(!passed);
        }

        #[test]
        fn when_a_replay_holds_the_row_under_another_global_id_then_it_fails() {
            let result = replay_with(|| {
                pass_over_gid("01900000-0000-7000-8000-000000000224");
                next_gid().map(drop)
            });
            assert!(result.is_err());
        }
    }

    #[test]
    fn given_one_namespace_and_name_when_derived_twice_then_the_global_ids_match() {
        let namespace = "01900000-0000-7000-8000-000000000001";
        assert_eq!(
            derived_gid(namespace, "friction-key:shell:quote"),
            derived_gid(namespace, "friction-key:shell:quote")
        );
    }

    #[test]
    fn given_two_namespaces_when_one_name_is_derived_in_each_then_the_global_ids_differ() {
        assert_ne!(
            derived_gid("01900000-0000-7000-8000-000000000001", "friction-key:k"),
            derived_gid("01900000-0000-7000-8000-000000000002", "friction-key:k")
        );
    }

    #[test]
    fn given_a_write_when_the_clock_is_read_then_it_is_the_writes_time() {
        let (time, _) = record("2026-12-01T10:00:00.000Z".to_owned(), None, || {
            Ok(crate::clock::now())
        });
        assert_eq!(time.unwrap(), "2026-12-01T10:00:00.000Z");
    }

    #[test]
    fn given_a_highest_number_at_the_ceiling_when_numbering_then_it_is_refused() {
        assert!(number_after(NUMBER_CEILING, Some(3)).is_err());
    }

    #[test]
    fn given_the_largest_number_when_numbering_then_it_is_refused_not_wrapped() {
        assert!(number_after(i64::MAX, None).is_err());
    }
}
