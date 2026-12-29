//! A machine's own share (decision 4 of "Build sync to the approved plan"):
//! connecting records, once, this machine's own instructions and global
//! friction policies. A machine that receives one keeps it as sent, labelled
//! with its writer. Its instructions apply there as each one's scope says
//! (the owner's change of 2026-12-04); its policies don't.

mod support;

use orcnotes_core::instruction::{self, Layer};
use orcnotes_core::sync::operation::{Envelope, Operation};
use orcnotes_core::sync::outbox::Backlog;
use orcnotes_core::sync::scope::{Machine, Writer};
use orcnotes_core::sync::snapshot;
use orcnotes_core::workspace::InitSource;
use support::{TestStore, TestWorkspace};

fn writer(slot: u8) -> Writer {
    let this = Machine {
        gid: "0193a1b2-0000-7000-8000-000000000001".to_owned(),
        name: "mac".to_owned(),
        slot,
    };
    Writer {
        known: vec![this.clone()],
        service: None,
        this,
    }
}

/// A machine with a global instruction, i1, and a harness one, i2, made
/// before it connected.
fn machine() -> TestWorkspace {
    let mut test = TestWorkspace::with_source(InitSource::Empty);
    for layer in [Layer::Global, Layer::Harness] {
        let harness = matches!(layer, Layer::Harness).then_some("claude-code");
        test.write(|tx| {
            instruction::add(
                tx,
                layer,
                harness,
                None,
                "start".parse().unwrap(),
                "Check the board.",
                None,
            )
        });
    }
    test
}

fn connect(test: &mut TestWorkspace) -> snapshot::Shared {
    snapshot::share_all(&mut test.test.store, "svc", writer(1), None, &Backlog::Keep).unwrap()
}

fn machine_snapshots(test: &mut TestWorkspace) -> Vec<Envelope> {
    test.read(orcnotes_core::sync::outbox::all)
        .into_iter()
        .filter(|envelope| matches!(envelope.operation, Operation::MachineSnapshot(_)))
        .collect()
}

mod given_a_machine_with_global_and_harness_instructions {
    use super::*;

    #[test]
    fn when_it_connects_then_it_records_one_share_of_its_own() {
        let mut test = machine();

        connect(&mut test);

        assert_eq!(machine_snapshots(&mut test).len(), 1);
    }

    #[test]
    fn when_it_connects_then_the_share_names_no_workspace() {
        let mut test = machine();

        connect(&mut test);

        assert_eq!(machine_snapshots(&mut test)[0].workspace, None);
    }

    #[test]
    fn when_it_connects_then_it_lists_them_as_renumbered() {
        let mut test = machine();

        let shared = connect(&mut test);

        assert_eq!(shared.machine.instructions, ["i10", "i20"]);
    }

    #[test]
    fn when_it_is_previewed_then_it_shows_what_connecting_shares() {
        let mut test = machine();
        let shown = test.read(|tx| snapshot::preview(tx, None)).machine;

        let shared = connect(&mut test);

        assert_eq!(shared.machine, shown);
    }

    #[test]
    fn when_it_connects_again_then_it_shares_them_once() {
        let mut test = machine();
        connect(&mut test);

        connect(&mut test);

        assert_eq!(machine_snapshots(&mut test).len(), 1);
    }

    #[test]
    fn when_what_was_shown_left_them_out_then_connecting_is_refused() {
        let mut test = machine();
        let mut shown = test.read(|tx| snapshot::preview(tx, None));
        shown.machine = snapshot::MachineShare::default();

        let refused = snapshot::share_all(
            &mut test.test.store,
            "svc",
            writer(1),
            Some(&shown),
            &Backlog::Keep,
        )
        .unwrap_err();

        assert_eq!(refused.code.as_str(), "SYNC_SHARE_UNCONFIRMED");
    }
}

mod given_another_machines_share {
    use super::*;

    /// A machine that received the share, and the share.
    fn received() -> TestStore {
        let mut other = machine();
        let share = other.read(snapshot::take_machine);
        let mut test = TestStore::new();
        test.store
            .write(|tx| {
                snapshot::keep_machine_share(tx, "0193a1b2-0000-7000-8000-000000000009", &share)
            })
            .unwrap();
        test
    }

    #[test]
    fn when_it_is_kept_then_none_of_its_instructions_apply_here() {
        let mut test = received();

        let instructions: i64 = test
            .store
            .read(|tx| Ok(tx.query_row("SELECT COUNT(*) FROM instructions", [], |r| r.get(0))?))
            .unwrap();

        assert_eq!(instructions, 0);
    }

    #[test]
    fn when_it_is_kept_then_it_is_labelled_with_its_machine() {
        let mut test = received();

        let machine: String = test
            .store
            .read(|tx| {
                Ok(
                    tx.query_row("SELECT machine FROM received_machine_shares", [], |r| {
                        r.get(0)
                    })?,
                )
            })
            .unwrap();

        assert_eq!(machine, "0193a1b2-0000-7000-8000-000000000009");
    }
}

#[test]
fn given_a_removed_global_instruction_when_connecting_is_previewed_then_it_isnt_listed() {
    let mut test = machine();
    let reason = orcnotes_core::types::Reason::new("Not needed.", "reason").unwrap();
    test.write(|tx| instruction::remove(tx, "i1", None, &reason, None));

    let shown = test.read(|tx| snapshot::preview(tx, None)).machine;

    assert_eq!(shown.instructions, ["i20"]);
}

/// Phase 3's read-only copies: a copy of another machine holds that
/// machine's own instructions as rows, so its later changes to them apply.
mod given_another_machines_share_for_a_copy {
    use super::*;

    fn share() -> orcnotes_core::sync::operation::MachineSnapshot {
        let mut theirs = machine();
        connect(&mut theirs);
        match &machine_snapshots(&mut theirs)[0].operation {
            Operation::MachineSnapshot(body) => body.args.clone(),
            _ => unreachable!(),
        }
    }

    fn global_texts(store: &mut TestStore) -> Vec<String> {
        store
            .store
            .read(|tx| {
                let mut stmt = tx.prepare(
                    "SELECT layer || ' i' || number FROM instructions WHERE workspace_id IS NULL ORDER BY number",
                )?;
                let rows = stmt
                    .query_map([], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                Ok(rows)
            })
            .unwrap()
    }

    #[test]
    fn when_a_copy_mirrors_it_then_the_copy_holds_its_instructions_as_numbered() {
        let share = share();
        let mut copy = TestStore::new();

        copy.store
            .write(|tx| snapshot::mirror_machine(tx, &share))
            .unwrap();

        assert_eq!(global_texts(&mut copy), ["global i10", "harness i20"]);
    }

    #[test]
    fn when_a_copy_mirrors_it_twice_then_it_holds_each_instruction_once() {
        let share = share();
        let mut copy = TestStore::new();
        copy.store
            .write(|tx| snapshot::mirror_machine(tx, &share))
            .unwrap();

        copy.store
            .write(|tx| snapshot::mirror_machine(tx, &share))
            .unwrap();

        assert_eq!(global_texts(&mut copy).len(), 2);
    }
}

/// A machine's own registered harnesses travel in its share; those it keeps
/// from other machines stay with their own machine's (ADR 0026, FR-014).
mod given_a_machine_with_registered_harnesses {
    use super::*;

    /// A machine with no instructions that registered `pi` and keeps `kept`
    /// from another machine.
    fn registered() -> TestWorkspace {
        let mut test = TestWorkspace::with_source(InitSource::Empty);
        test.write(|tx| orcnotes_core::harness::add(tx, "pi", "Pi"));
        test.write(|tx| {
            tx.execute(
                "INSERT INTO harnesses (gid, slug, name, added_at, owner_machine)
                     VALUES ('0193a1b2-0000-7000-8000-0000000000aa', 'kept', 'Kept', 't',
                             '0193a1b2-0000-7000-8000-000000000002')",
                [],
            )?;
            Ok(())
        });
        test
    }

    fn share() -> orcnotes_core::sync::operation::MachineSnapshot {
        let mut theirs = registered();
        connect(&mut theirs);
        match &machine_snapshots(&mut theirs)[0].operation {
            Operation::MachineSnapshot(body) => body.args.clone(),
            _ => unreachable!(),
        }
    }

    fn slugs(store: &mut TestStore) -> Vec<String> {
        store
            .store
            .read(|tx| {
                let mut stmt = tx.prepare("SELECT slug FROM harnesses ORDER BY slug")?;
                let rows = stmt
                    .query_map([], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                Ok(rows)
            })
            .unwrap()
    }

    #[test]
    fn when_it_connects_then_it_shares_though_it_has_no_instructions() {
        let mut test = registered();

        connect(&mut test);

        assert_eq!(machine_snapshots(&mut test).len(), 1);
    }

    #[test]
    fn when_a_copy_mirrors_its_share_then_the_copy_holds_only_its_own_registration() {
        let share = share();
        let mut copy = TestStore::new();

        copy.store
            .write(|tx| snapshot::mirror_machine(tx, &share))
            .unwrap();

        assert_eq!(slugs(&mut copy), ["pi"]);
    }

    #[test]
    fn when_a_share_carries_a_registration_another_machine_owns_then_mirroring_it_is_refused() {
        let mut share = share();
        let table = share
            .tables
            .iter_mut()
            .find(|table| table.table == "harnesses")
            .unwrap();
        let owner = table
            .columns
            .iter()
            .position(|column| column == "owner_machine")
            .unwrap();
        table.rows[0][owner] = serde_json::json!("0193a1b2-0000-7000-8000-000000000002");
        let mut copy = TestStore::new();

        let mirrored = copy.store.write(|tx| snapshot::mirror_machine(tx, &share));

        assert!(mirrored.is_err());
    }
}

/// Keeping registrations from another machine's copy (ADR 0026, FR-013).
mod given_registrations_from_another_machines_copy {
    use super::*;
    use orcnotes_core::harness::{self, Registration};

    const OWNER: &str = "0193a1b2-0000-7000-8000-000000000002";

    fn pi() -> Registration {
        Registration {
            gid: "0193a1b2-0000-7000-8000-0000000000bb".to_owned(),
            id: "pi".to_owned(),
            name: "Pi".to_owned(),
            added_at: "t".to_owned(),
        }
    }

    #[test]
    fn when_they_are_kept_then_this_machine_accepts_them() {
        let mut test = TestWorkspace::with_source(InitSource::Empty);

        test.write(|tx| harness::keep_from(tx, OWNER, &[pi()]));

        let accepted = test.read(harness::accepted_ids);
        assert!(accepted.contains(&"pi".to_owned()), "{accepted:?}");
    }

    #[test]
    fn when_they_are_kept_twice_then_each_is_held_once() {
        let mut test = TestWorkspace::with_source(InitSource::Empty);
        test.write(|tx| harness::keep_from(tx, OWNER, &[pi()]));

        let added = test.write(|tx| harness::keep_from(tx, OWNER, &[pi()]));

        assert_eq!(added, 0);
    }

    #[test]
    fn when_they_are_kept_then_they_are_not_shared_as_this_machines_own() {
        let mut test = TestWorkspace::with_source(InitSource::Empty);

        test.write(|tx| harness::keep_from(tx, OWNER, &[pi()]));

        assert!(test.read(harness::own_for_others).is_empty());
    }
}
