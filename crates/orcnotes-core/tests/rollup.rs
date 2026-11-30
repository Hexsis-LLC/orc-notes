//! What's inside an entry, rolled up onto it (desktop-app spec FR-040):
//! descendants at any depth, leaving out deleted entries and entries of
//! deleted sessions.

mod support;

use orcnotes_core::entry::{self, NewEntry};
use orcnotes_core::fog;
use orcnotes_core::rollup::{self, Named, Rollup};
use orcnotes_core::session::Session;
use support::{TestWorkspace, add_done_entry, human_note, start_session};

fn add(
    test: &mut TestWorkspace,
    session: &Session,
    title: &str,
    status: &str,
    parent: Option<&str>,
    blocked_by: &[&str],
) -> String {
    let workspace = test.workspace.clone();
    let asked = status == "asked";
    let new = NewEntry {
        title: title.to_owned(),
        workflow: if asked { "question" } else { "work" }.to_owned(),
        status: status.to_owned(),
        parent: parent.map(str::to_owned),
        blocked_by: blocked_by.iter().map(|id| (*id).to_owned()).collect(),
        human_note: asked.then(|| human_note(title)),
        next_step: Some(support::next_step()),
        ..Default::default()
    };
    test.write(|tx| entry::add(tx, &workspace, session, &new))
        .id
}

/// In session s1:
/// - e1 Root, doing;
/// - e2 Middle inside e1, holding open fog;
/// - e3 Pick a design inside e2, asked, so waiting on the human;
/// - e4 Shipped inside e1, done;
/// - e5 Gone inside e1, asked, then deleted;
/// - e6 Wire it inside e2, to do, blocked by e3.
///
/// In session s2, deleted: e7 Elsewhere inside e1, asked.
fn nested() -> TestWorkspace {
    let mut test = TestWorkspace::new();
    let s1 = start_session(&mut test, "s1");
    add(&mut test, &s1, "Root", "doing", None, &[]);
    add(&mut test, &s1, "Middle", "doing", Some("e1"), &[]);
    add(&mut test, &s1, "Pick a design", "asked", Some("e2"), &[]);
    let done = add_done_entry(&mut test, &s1, "Shipped", "work");
    add(&mut test, &s1, "Gone", "asked", Some("e1"), &[]);
    add(&mut test, &s1, "Wire it", "todo", Some("e2"), &["e3"]);
    let workspace = test.workspace.clone();
    test.write(|tx| fog::add(tx, &workspace, &s1, "Which colour?", Some("e2")));
    let s2 = start_session(&mut test, "s2");
    add(&mut test, &s2, "Elsewhere", "asked", None, &[]);
    test.write(|tx| {
        // e4 joins e1, e5 is deleted, e7 moves under e1 in s2, and s2 is deleted.
        tx.execute(
            "UPDATE entries SET parent_id = (SELECT id FROM entries WHERE number = 1)
              WHERE number IN (?1, 7)",
            [done.id.trim_start_matches('e').parse::<i64>().unwrap()],
        )?;
        tx.execute("UPDATE entries SET deleted_at = 'now' WHERE number = 5", [])?;
        tx.execute(
            "UPDATE sessions SET deleted_at = 'now' WHERE name = 's2'",
            [],
        )?;
        Ok(())
    });
    test
}

fn rollups(test: &mut TestWorkspace) -> std::collections::BTreeMap<String, Rollup> {
    let workspace = test.workspace.clone();
    test.read(|tx| rollup::rollups(tx, &workspace))
}

mod given_e3_waiting_two_levels_inside_e1 {
    use super::*;

    mod when_the_roll_ups_are_read {
        use super::*;

        #[test]
        fn then_e1_names_e3_as_waiting_on_the_human() {
            let mut test = nested();
            assert_eq!(
                rollups(&mut test)["e1"].waiting,
                [Named {
                    id: "e3".to_owned(),
                    title: "Pick a design".to_owned(),
                    parent: Some("e2".to_owned())
                }]
            );
        }

        #[test]
        fn then_e1_counts_its_live_descendants_leaving_out_the_deleted_entry_and_session() {
            let mut test = nested();
            let e1 = &rollups(&mut test)["e1"];
            assert_eq!((e1.done, e1.total, e1.open_fog, e1.blocked), (1, 4, 1, 1));
        }

        #[test]
        fn then_e2_rolls_up_only_what_is_inside_it() {
            let mut test = nested();
            let e2 = &rollups(&mut test)["e2"];
            assert_eq!(
                (
                    e2.waiting.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(),
                    e2.total,
                    e2.open_fog,
                    e2.blocked
                ),
                (vec!["e3"], 2, 0, 1)
            );
        }

        #[test]
        fn then_an_entry_with_nothing_inside_has_no_roll_up() {
            let mut test = nested();
            assert!(!rollups(&mut test).contains_key("e3"));
        }
    }
}
