//! The app's reads carry what schema 7 added to an entry, its checklist and
//! revisit time, so the app keeps reading entries the CLI parked or gave a
//! checklist; showing them waits for issue #40 (retro-findings FR-067).

mod support;

use orcnotes_core::Store;
use orcnotes_core::next_step::NextStep;
use orcnotes_core::{checklist, entry, session, workspace};
use orcnotes_desktop::commands;
use serde_json::Value;
use support::{Seeded, seeded};

/// The seeded workspace, with e2 given a checklist item and parked for
/// three days through the core, as the CLI would.
fn with_checklist_and_revisit() -> Seeded {
    let seeded = seeded();
    let mut store = Store::open(seeded.dir.path()).unwrap();
    store
        .write(|tx| {
            let ws = workspace::find(tx, &orcnotes_core::detect::Locator::Named("ws".to_owned()))?;
            let s1 = session::acting(tx, &ws, "s1")?;
            checklist::add(tx, &ws, &s1, "e2", &["Run the tests".to_owned()])?;
            entry::set_next_step_with(
                tx,
                &ws,
                &s1,
                "e2",
                &NextStep::new("Wait for review.", "agent")?,
                orcnotes_core::park::ParkGiven::revisit(Some("3d"), Some("Waits on review.")),
            )
        })
        .unwrap();
    seeded
}

mod given_an_entry_with_a_checklist_and_a_revisit_time {
    use super::*;

    fn act() -> Value {
        let seeded = with_checklist_and_revisit();
        commands::entry(&seeded.state, None, "ws", "e2").unwrap()
    }

    #[test]
    fn when_the_app_reads_it_then_it_carries_its_checklist_item() {
        assert_eq!(act()["entry"]["checklist"][0]["text"], "Run the tests");
    }

    #[test]
    fn when_the_app_reads_it_then_it_carries_its_revisit_time() {
        assert!(act()["entry"]["revisit_at"].is_string());
    }
}
