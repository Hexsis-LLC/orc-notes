//! Instruction numbers across machines (sync-service FR-014, ADR 0003): a
//! connected machine numbers a workspace instruction in its slot within that
//! workspace, keeps its global and harness instructions in numbers ending in
//! 0, which no slot takes, and moves the instructions it had before it
//! connected into those spaces. Each test's workspace starts empty, so the
//! numbers it shows are the ones the test makes.

mod support;

use orcnotes_core::instruction::{self, Instruction, Layer, Renumbered};
use orcnotes_core::instruction_read;
use orcnotes_core::sync::scope::{Machine, Writer};
use orcnotes_core::sync::snapshot;
use orcnotes_core::workspace::{InitSource, Workspace};
use rusqlite::Connection;
use support::TestWorkspace;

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

/// Adds an instruction with a text no other here has.
fn add(
    tx: &Connection,
    layer: Layer,
    workspace: Option<&Workspace>,
) -> orcnotes_core::Result<Instruction> {
    let harness = matches!(layer, Layer::Harness).then_some("claude-code");
    let before: i64 = tx.query_row("SELECT COUNT(*) FROM instructions", [], |row| row.get(0))?;
    instruction::add(
        tx,
        layer,
        harness,
        workspace,
        "start".parse().unwrap(),
        &format!("Check the board, {before} others first."),
        None,
    )
}

/// Stores an instruction in `workspace` numbered `number`, as one received
/// from another machine is.
fn receive(test: &mut TestWorkspace, number: i64) -> i64 {
    let workspace = test.workspace.id;
    test.write(|tx| {
        tx.execute(
            "INSERT INTO instructions (layer, workspace_id, cadence, text, number, created_at, updated_at)
             VALUES ('workspace', ?1, 'start', 'From the other machine.', ?2, 't', 't')",
            rusqlite::params![workspace, number],
        )?;
        Ok(tx.last_insert_rowid())
    })
}

/// A workspace this machine received from another, as applying its
/// snapshot leaves it, holding an instruction numbered `number`: the
/// workspace, and the instruction's row.
fn in_received_workspace(test: &mut TestWorkspace, number: i64) -> (Workspace, i64) {
    use orcnotes_core::detect::Locator;
    let received = test.write(|tx| {
        orcnotes_core::workspace::init(
            tx,
            &Locator::Named("received".to_owned()),
            None,
            &InitSource::Empty,
        )
    });
    let id = received.id;
    let row = test.write(|tx| {
        tx.execute(
            "UPDATE workspaces SET received_at = 't' WHERE id = ?1",
            [id],
        )?;
        tx.execute(
            "INSERT INTO instructions (layer, workspace_id, cadence, text, number, created_at, updated_at)
             VALUES ('workspace', ?1, 'start', 'Theirs.', ?2, 't', 't')",
            rusqlite::params![id, number],
        )?;
        Ok(tx.last_insert_rowid())
    });
    (received, row)
}

fn number_of(test: &mut TestWorkspace, row: i64) -> String {
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT 'i' || number FROM instructions WHERE id = ?1",
            [row],
            |r| r.get(0),
        )?)
    })
}

mod given_a_machine_connected_in_slot_3 {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::with_source(InitSource::Empty);
        test.test.store.set_writer(Some(writer(3)));
        test
    }

    #[test]
    fn when_a_workspace_instruction_is_added_then_its_number_ends_in_3() {
        let mut test = setup();
        let workspace = test.workspace.clone();

        let added = test.write(|tx| add(tx, Layer::Workspace, Some(&workspace)));

        assert_eq!(added.id, "i3");
    }

    // From schema 9 a global or harness instruction ends in the slot and
    // 0, so no other machine's shares its number (sync-service phase 5,
    // FR-035).
    #[test]
    fn when_a_global_instruction_is_added_then_its_number_ends_in_30() {
        let mut test = setup();

        let added = test.write(|tx| add(tx, Layer::Global, None));

        assert_eq!(added.id, "i30");
    }

    #[test]
    fn when_a_harness_instruction_is_added_then_its_number_ends_in_30() {
        let mut test = setup();

        let added = test.write(|tx| add(tx, Layer::Harness, None));

        assert_eq!(added.id, "i30");
    }
}

mod given_another_machines_workspace_instruction_i2_on_a_machine_in_slot_1 {
    use super::*;

    fn setup() -> (TestWorkspace, i64) {
        let mut test = TestWorkspace::with_source(InitSource::Empty);
        test.test.store.set_writer(Some(writer(1)));
        let received = receive(&mut test, 2);
        (test, received)
    }

    #[test]
    fn when_this_machine_adds_one_in_the_workspace_then_it_takes_the_next_number_ending_in_1() {
        let (mut test, _) = setup();
        let workspace = test.workspace.clone();

        let added = test.write(|tx| add(tx, Layer::Workspace, Some(&workspace)));

        assert_eq!(added.id, "i11");
    }

    #[test]
    fn when_i2_is_looked_up_in_the_workspace_then_it_names_the_received_one() {
        let (mut test, received) = setup();
        let workspace = test.workspace.clone();

        let found = test.read(|tx| instruction::get(tx, "i2", Some(&workspace)));

        assert_eq!(found.row_id, received);
    }
}

mod given_a_global_and_a_workspace_instruction_both_numbered_i3 {
    use super::*;

    fn setup() -> (TestWorkspace, i64, i64) {
        let mut test = TestWorkspace::with_source(InitSource::Empty);
        let global = test.write(|tx| add(tx, Layer::Global, None)).row_id;
        test.write(|tx| {
            tx.execute("UPDATE instructions SET number = 3 WHERE id = ?1", [global])?;
            Ok(())
        });
        let in_workspace = receive(&mut test, 3);
        (test, global, in_workspace)
    }

    #[test]
    fn when_i3_is_looked_up_in_the_workspace_then_it_names_the_workspace_one() {
        let (mut test, _, in_workspace) = setup();
        let workspace = test.workspace.clone();

        let found = test.read(|tx| instruction::get(tx, "i3", Some(&workspace)));

        assert_eq!(found.row_id, in_workspace);
    }

    #[test]
    fn when_i3_is_looked_up_outside_any_workspace_then_it_names_the_global_one() {
        let (mut test, global, _) = setup();

        let found = test.read(|tx| instruction::get(tx, "i3", None));

        assert_eq!(found.row_id, global);
    }
}

mod given_two_workspaces_each_with_an_instruction_i3 {
    use super::*;
    use orcnotes_core::detect::Locator;
    use orcnotes_core::workspace;

    fn setup() -> (TestWorkspace, Workspace) {
        let mut test = TestWorkspace::with_source(InitSource::Empty);
        receive(&mut test, 3);
        let other = test.write(|tx| {
            workspace::init(
                tx,
                &Locator::Repository("/repos/other".into()),
                None,
                &InitSource::Baseline,
            )
        });
        let other_id = other.id;
        test.write(|tx| {
            tx.execute(
                "INSERT INTO instructions (layer, workspace_id, cadence, text, number, created_at, updated_at)
                 VALUES ('workspace', ?1, 'start', 'Other.', 3, 't', 't')",
                [other_id],
            )?;
            Ok(())
        });
        (test, other)
    }

    #[test]
    fn when_i3_is_linked_from_the_second_workspace_then_its_reference_names_that_workspace() {
        let (mut test, other) = setup();

        let reference = test.read(|tx| instruction_read::reference_of_in(tx, "i3", Some(other.id)));

        assert_eq!(reference.workspace, other.name);
    }

    #[test]
    fn when_i3_is_linked_from_outside_any_workspace_then_it_is_refused() {
        let (mut test, _) = setup();

        let refused = test
            .test
            .store
            .read(|tx| instruction_read::reference_of(tx, "i3"))
            .unwrap_err();

        assert_eq!(refused.code.as_str(), "INSTRUCTION_NOT_FOUND");
    }
}

mod given_instructions_made_before_the_machine_connected {
    use super::*;

    struct Before {
        test: TestWorkspace,
        global: i64,
        harness: i64,
        workspace_ending_in_0: i64,
        workspace_kept: i64,
    }

    /// Unconnected, the machine numbers i1 (global), i2 (harness), and i3
    /// (workspace), then a workspace instruction moved to i10.
    fn setup() -> Before {
        let mut test = TestWorkspace::with_source(InitSource::Empty);
        let workspace = test.workspace.clone();
        let global = test.write(|tx| add(tx, Layer::Global, None)).row_id;
        let harness = test.write(|tx| add(tx, Layer::Harness, None)).row_id;
        let workspace_kept = test
            .write(|tx| add(tx, Layer::Workspace, Some(&workspace)))
            .row_id;
        let workspace_ending_in_0 = test
            .write(|tx| add(tx, Layer::Workspace, Some(&workspace)))
            .row_id;
        test.write(|tx| {
            tx.execute(
                "UPDATE instructions SET number = 10 WHERE id = ?1",
                [workspace_ending_in_0],
            )?;
            Ok(())
        });
        Before {
            test,
            global,
            harness,
            workspace_ending_in_0,
            workspace_kept,
        }
    }

    fn connect(before: &mut Before) -> snapshot::Shared {
        snapshot::share_all(
            &mut before.test.test.store,
            "svc",
            writer(3),
            None,
            &orcnotes_core::sync::outbox::Backlog::Keep,
        )
        .unwrap()
    }

    #[test]
    fn when_it_connects_in_slot_3_then_its_global_instruction_ends_in_0() {
        let mut before = setup();

        connect(&mut before);

        let global = before.global;
        assert_eq!(number_of(&mut before.test, global), "i20");
    }

    #[test]
    fn when_it_connects_in_slot_3_then_its_harness_instruction_ends_in_0() {
        let mut before = setup();

        connect(&mut before);

        let harness = before.harness;
        assert_eq!(number_of(&mut before.test, harness), "i30");
    }

    #[test]
    fn when_it_connects_in_slot_3_then_a_workspace_instruction_ending_in_0_takes_the_next_number_not_ending_in_0()
     {
        let mut before = setup();

        connect(&mut before);

        let moved = before.workspace_ending_in_0;
        assert_eq!(number_of(&mut before.test, moved), "i31");
    }

    #[test]
    fn when_it_connects_in_slot_3_then_a_workspace_instruction_not_ending_in_0_keeps_its_number() {
        let mut before = setup();

        connect(&mut before);

        let kept = before.workspace_kept;
        assert_eq!(number_of(&mut before.test, kept), "i3");
    }

    #[test]
    fn when_it_connects_in_slot_3_then_it_reports_each_renumbering() {
        let mut before = setup();

        let shared = connect(&mut before);

        let moved = |from: &str, to: &str| Renumbered {
            from: from.to_owned(),
            to: to.to_owned(),
        };
        assert_eq!(
            shared.renumbered,
            vec![moved("i1", "i20"), moved("i2", "i30"), moved("i10", "i31")]
        );
    }

    #[test]
    fn when_it_connects_again_then_nothing_is_renumbered() {
        let mut before = setup();
        connect(&mut before);

        let again = snapshot::share_all(
            &mut before.test.test.store,
            "svc",
            writer(3),
            None,
            &orcnotes_core::sync::outbox::Backlog::Keep,
        )
        .unwrap();

        assert!(again.renumbered.is_empty(), "{:?}", again.renumbered);
    }

    #[test]
    fn when_it_connects_then_it_renumbers_what_the_preview_showed() {
        let mut before = setup();
        let shown = before
            .test
            .read(|tx| snapshot::preview(tx, None))
            .renumbered;

        let shared = connect(&mut before);

        assert_eq!(shared.renumbered, shown);
    }

    #[test]
    fn when_it_connects_then_it_backs_the_database_up_first() {
        let mut before = setup();

        let shared = connect(&mut before);

        assert!(shared.backup.is_some_and(|backup| backup.exists()));
    }

    #[test]
    fn when_an_old_number_is_used_after_connecting_then_it_is_refused_naming_the_new_one() {
        let mut before = setup();
        connect(&mut before);
        let workspace = before.test.workspace.clone();

        let refused = before
            .test
            .write_err(|tx| instruction::get(tx, "i1", Some(&workspace)));

        assert_eq!(
            (
                refused.code.as_str(),
                refused.details.unwrap()["now"].clone()
            ),
            ("INSTRUCTION_RENUMBERED", serde_json::json!("i20"))
        );
    }

    #[test]
    fn when_an_old_global_number_is_used_outside_any_workspace_then_it_is_refused() {
        let mut before = setup();
        connect(&mut before);

        let refused = before.test.write_err(|tx| instruction::get(tx, "i1", None));

        assert_eq!(refused.code.as_str(), "INSTRUCTION_RENUMBERED");
    }

    #[test]
    fn when_it_connects_then_the_workspaces_floor_is_its_highest_old_global_number() {
        let mut before = setup();
        connect(&mut before);
        let workspace = before.test.workspace.id;

        let floor: i64 = before.test.read(|tx| {
            Ok(tx.query_row(
                "SELECT instruction_floor FROM workspaces WHERE id = ?1",
                [workspace],
                |row| row.get(0),
            )?)
        });

        assert_eq!(floor, 2);
    }

    #[test]
    fn when_an_old_global_number_is_used_in_a_workspace_received_since_then_it_is_found_there() {
        let mut before = setup();
        connect(&mut before);
        let received = in_received_workspace(&mut before.test, 1);

        let found = before
            .test
            .read(|tx| instruction::get(tx, "i1", Some(&received.0)));

        assert_eq!(found.row_id, received.1);
    }

    #[test]
    fn when_an_old_global_number_is_used_in_a_received_workspace_without_it_then_it_isnt_refused() {
        let mut before = setup();
        connect(&mut before);
        let (received, _) = in_received_workspace(&mut before.test, 7);

        let missing = before
            .test
            .write_err(|tx| instruction::get(tx, "i1", Some(&received)));

        assert_eq!(missing.code.as_str(), "INSTRUCTION_NOT_FOUND");
    }

    #[test]
    fn when_a_replay_names_an_old_number_then_it_isnt_refused() {
        let mut before = setup();
        connect(&mut before);
        let workspace = before.test.workspace.id;

        let replayed = before.test.test.store.read(|tx| {
            orcnotes_core::sync::scope::replay(
                "op".to_owned(),
                "t".to_owned(),
                "t".to_owned(),
                Some(writer(2)),
                orcnotes_core::sync::scope::Recorded::default(),
                || instruction::ensure_current(tx, 1, Some(workspace)),
            )
        });

        assert!(replayed.is_ok(), "{replayed:?}");
    }

    #[test]
    fn when_what_was_shown_left_out_a_renumbering_then_connecting_is_refused() {
        let mut before = setup();
        let mut shown = before.test.read(|tx| snapshot::preview(tx, None));
        shown.renumbered.pop();

        let refused = snapshot::share_all(
            &mut before.test.test.store,
            "svc",
            writer(3),
            Some(&shown),
            &orcnotes_core::sync::outbox::Backlog::Keep,
        )
        .unwrap_err();

        assert_eq!(refused.code.as_str(), "SYNC_SHARE_UNCONFIRMED");
    }
}

/// The review's case: before connecting, machine A has workspace W with i1
/// and i2, then global instructions i3 to i13, and connects in slot 1.
mod given_a_workspace_shared_by_a_machine_whose_globals_had_higher_numbers {
    use super::*;

    fn machine_a() -> TestWorkspace {
        let mut a = TestWorkspace::with_source(InitSource::Empty);
        let workspace = a.workspace.clone();
        a.write(|tx| add(tx, Layer::Workspace, Some(&workspace)));
        a.write(|tx| add(tx, Layer::Workspace, Some(&workspace)));
        for _ in 3..=13 {
            a.write(|tx| add(tx, Layer::Global, None));
        }
        snapshot::share_all(
            &mut a.test.store,
            "svc",
            writer(1),
            None,
            &orcnotes_core::sync::outbox::Backlog::Keep,
        )
        .unwrap();
        a
    }

    /// Machine B, in slot 2 with no instructions of its own, after receiving
    /// A's snapshot of W: B's store, and W there.
    fn machine_b() -> (support::TestStore, Workspace) {
        let mut a = machine_a();
        let id = a.workspace.id;
        let shared = a.read(|tx| snapshot::take(tx, id));
        let mut b = support::TestStore::new();
        b.store.write(|tx| snapshot::apply(tx, &shared)).unwrap();
        b.store.set_writer(Some(Writer {
            this: Machine {
                gid: "0193a1b2-0000-7000-8000-000000000002".to_owned(),
                name: "omarchy".to_owned(),
                slot: 2,
            },
            known: Vec::new(),
            service: None,
        }));
        let workspace = b
            .store
            .read(|tx| {
                Ok(orcnotes_core::workspace::list(tx)?
                    .into_iter()
                    .next()
                    .unwrap())
            })
            .unwrap();
        (b, workspace)
    }

    #[test]
    fn when_machine_b_adds_an_instruction_to_it_then_it_takes_a_number_above_every_old_global_number()
     {
        let (mut b, workspace) = machine_b();

        let added = b
            .store
            .write(|tx| add(tx, Layer::Workspace, Some(&workspace)))
            .unwrap();

        assert_eq!(added.id, "i22");
    }

    #[test]
    fn when_machine_a_uses_an_old_global_number_in_it_then_it_is_refused() {
        let mut a = machine_a();
        let workspace = a.workspace.clone();

        let refused = a.write_err(|tx| instruction::get(tx, "i12", Some(&workspace)));

        assert_eq!(refused.code.as_str(), "INSTRUCTION_RENUMBERED");
    }

    /// Issue #82: machine A creates workspace W2 after it connected, so W2's
    /// sessions only ever knew the new global numbers, and machine B, whose
    /// numbering W2's floor of 0 doesn't hold back, adds `i12` there.
    mod when_machine_a_creates_a_workspace_after_connecting {
        use super::*;

        /// Machine A, W2, and the row of B's `i12` in W2 as A holds it.
        fn act() -> (TestWorkspace, Workspace, i64) {
            use orcnotes_core::detect::Locator;
            let mut a = machine_a();
            // Stored times have millisecond precision; W2 is made after the
            // renumbering, not in the same millisecond.
            std::thread::sleep(std::time::Duration::from_millis(5));
            let w2 = a.write(|tx| {
                orcnotes_core::workspace::init(
                    tx,
                    &Locator::Named("w2".to_owned()),
                    None,
                    &InitSource::Empty,
                )
            });
            let id = w2.id;
            let theirs = a.write(|tx| {
                tx.execute(
                    "INSERT INTO instructions (layer, workspace_id, cadence, text, number, created_at, updated_at)
                     VALUES ('workspace', ?1, 'start', 'From machine B.', 12, 't', 't')",
                    [id],
                )?;
                Ok(tx.last_insert_rowid())
            });
            (a, w2, theirs)
        }

        #[test]
        fn then_its_old_global_number_names_the_other_machines_instruction_there() {
            let (mut a, w2, theirs) = act();

            let found = a.read(|tx| instruction::get(tx, "i12", Some(&w2)));

            assert_eq!(found.row_id, theirs);
        }
    }
}
