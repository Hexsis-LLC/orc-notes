//! The outbox across connects (sync-service FR-015, AC-015): what a fresh
//! connect does with what this machine recorded and what it sent.

mod support;

use orcnotes_core::detect::Locator;
use orcnotes_core::sync::outbox::Backlog;
use orcnotes_core::sync::scope::{Machine, Writer};
use orcnotes_core::sync::snapshot;
use orcnotes_core::workspace::InitSource;
use support::TestWorkspace;

fn writer() -> Writer {
    let this = Machine {
        gid: "0193a1b2-0000-7000-8000-000000000001".to_owned(),
        name: "mac".to_owned(),
        slot: 1,
    };
    Writer {
        known: vec![this.clone()],
        service: None,
        this,
    }
}

fn add_workspace(test: &mut TestWorkspace, name: &str) {
    test.write(|tx| {
        orcnotes_core::workspace::init(
            tx,
            &Locator::Named(name.to_owned()),
            None,
            &InitSource::Empty,
        )
    });
}

/// The `machine_seq` of every unsent operation, in order.
fn unsent(test: &mut TestWorkspace) -> Vec<i64> {
    test.read(|tx| {
        let mut stmt = tx.prepare(
            "SELECT machine_seq FROM sync_outbox WHERE sent_at IS NULL ORDER BY machine_seq",
        )?;
        let seqs = stmt
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(seqs)
    })
}

/// Issue #84: a machine shared a workspace with S1, which received its
/// first operation; a second operation was still unsent when the machine
/// left S1 for S2.
mod given_a_machine_whose_first_operation_s1_received_and_second_it_didnt {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::with_source(InitSource::Empty);
        snapshot::share_all(&mut test.test.store, "s1", writer(), None, &Backlog::Keep).unwrap();
        test.write(|tx| {
            tx.execute("UPDATE sync_outbox SET sent_at = 't'", [])?;
            Ok(())
        });
        add_workspace(&mut test, "later");
        snapshot::share_all(&mut test.test.store, "s1", writer(), None, &Backlog::Keep).unwrap();
        test
    }

    mod when_it_connects_afresh_to_s2 {
        use super::*;

        fn act() -> TestWorkspace {
            let mut test = setup();
            snapshot::share_all(&mut test.test.store, "s2", writer(), None, &Backlog::Fresh)
                .unwrap();
            test
        }

        #[test]
        fn then_its_operations_there_follow_the_last_one_it_sent() {
            let mut test = act();
            let last_sent: i64 = test.read(|tx| {
                Ok(tx.query_row(
                    "SELECT MAX(machine_seq) FROM sync_outbox WHERE sent_at IS NOT NULL",
                    [],
                    |row| row.get(0),
                )?)
            });
            let seqs = unsent(&mut test);
            let first = last_sent + 1;
            assert_eq!(seqs, (first..first + seqs.len() as i64).collect::<Vec<_>>());
        }

        #[test]
        fn then_it_shares_every_workspace_there() {
            let mut test = act();
            let shared = test.read(|tx| snapshot::unshared(tx, Some("s2")));
            assert!(shared.is_empty(), "{shared:?}");
        }

        #[test]
        fn then_it_no_longer_counts_s1_as_shared_with() {
            let mut test = act();
            let unshared = test.read(|tx| snapshot::unshared(tx, Some("s1")));
            assert_eq!(unshared.len(), 2, "{unshared:?}");
        }
    }
}
