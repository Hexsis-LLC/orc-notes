mod support;

use orcnotes_core::deadline::{self, DeadlineState};
use orcnotes_core::next_step::NextStep;
use orcnotes_core::park::{ParkGiven, WakeOn};
use orcnotes_core::session::{self, Session};
use orcnotes_core::waiting::{self, ParkedItem, Waiting, WaitingItem};
use orcnotes_core::{ErrorCode, entry, note_shape};
use support::{
    TestWorkspace, ack_all, add_entry, add_entry_noted, next_step, set_status, set_status_noted,
    start_session,
};

/// Sets when version `version` of entry `number` was written.
fn written_at(test: &mut TestWorkspace, number: i64, version: i64, at: &str) {
    test.write(|tx| {
        tx.execute(
            "UPDATE entry_versions SET written_at = ?1
              WHERE version = ?2 AND entry_id = (SELECT id FROM entries WHERE number = ?3)",
            rusqlite::params![at, version, number],
        )?;
        Ok(())
    });
}

/// The item of entry `id`.
fn item(waiting: Waiting, id: &str) -> WaitingItem {
    waiting
        .waiting_on_human
        .into_iter()
        .find(|item| item.entry == id)
        .unwrap()
}

fn ids(waiting: &Waiting) -> Vec<&str> {
    waiting
        .waiting_on_human
        .iter()
        .map(|item| item.entry.as_str())
        .collect()
}

mod given_entries_waiting_on_the_human_since_different_times {
    use super::*;

    // e1 has asked the human since its first version. e2 went to
    // needs-human, back to doing, and to needs-human again, so it has
    // waited only since its fifth version; its sixth, a new next step,
    // keeps it there. e3 is being worked on.
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let s1 = start_session(&mut test, "s1");
        add_entry_noted(&mut test, &s1, "Pick a name", "question", "asked", "Names.");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &s1, "Ship it", "work", "todo");
        test.write(|tx| set_status(tx, &workspace, &s1, "e2", "doing"));
        test.write(|tx| set_status_noted(tx, &workspace, &s1, "e2", "needs-human", "Ship?"));
        test.write(|tx| set_status(tx, &workspace, &s1, "e2", "doing"));
        test.write(|tx| set_status_noted(tx, &workspace, &s1, "e2", "needs-human", "Now?"));
        let wait = NextStep::new("Wait for the answer.", "human").unwrap();
        test.write(|tx| entry::set_next_step(tx, &workspace, &s1, "e2", &wait));
        add_entry(&mut test, &s1, "Busy", "work", "todo");
        written_at(&mut test, 1, 1, "2026-12-10T09:00:00.000Z");
        for (version, at) in [
            (1, "2026-12-01T09:00:00.000Z"),
            (2, "2026-12-02T09:00:00.000Z"),
            (3, "2026-12-03T09:00:00.000Z"),
            (4, "2026-12-04T09:00:00.000Z"),
            (5, "2026-12-12T09:00:00.000Z"),
            (6, "2026-12-13T09:00:00.000Z"),
        ] {
            written_at(&mut test, 2, version, at);
        }
        test
    }

    mod when_what_waits_is_read {
        use super::*;

        fn act() -> Waiting {
            let mut test = setup();
            let workspace = test.workspace.clone();
            test.read(|tx| waiting::read(tx, &workspace, None))
        }

        #[test]
        fn then_it_leaves_out_an_entry_that_doesnt_need_the_human() {
            assert!(!ids(&act()).contains(&"e3"));
        }

        #[test]
        fn then_the_longest_waiting_comes_first() {
            let read = act();
            let listed = ids(&read);
            let at = |id| listed.iter().position(|listed| *listed == id).unwrap();
            assert!(at("e1") < at("e2"), "{listed:?}");
        }

        #[test]
        fn then_an_entry_waits_since_its_versions_last_entered_a_status_that_needs_the_human() {
            assert_eq!(item(act(), "e2").waiting_since, "2026-12-12T09:00:00.000Z");
        }

        #[test]
        fn then_an_entry_asked_from_its_first_version_waits_since_it() {
            assert_eq!(item(act(), "e1").waiting_since, "2026-12-10T09:00:00.000Z");
        }

        #[test]
        fn then_it_counts_the_seconds_waited_from_that_time() {
            let since = time::OffsetDateTime::parse(
                "2026-12-10T09:00:00.000Z",
                &time::format_description::well_known::Rfc3339,
            )
            .unwrap();
            let least = (time::OffsetDateTime::now_utc() - since).whole_seconds() - 60;
            assert!(item(act(), "e1").waiting_secs >= least);
        }

        #[test]
        fn then_it_gives_the_text_of_the_notes_what_i_need_from_you_section() {
            assert_eq!(item(act(), "e1").need.as_deref(), Some("An answer."));
        }
    }
}

mod given_an_entry_whose_note_predates_the_shape_rule {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let s1 = start_session(&mut test, "s1");
        add_entry_noted(&mut test, &s1, "Old ask", "question", "asked", "Old.");
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET human_note = 'Please decide the name.' WHERE number = 1",
                [],
            )?;
            Ok(())
        });
        test
    }

    #[test]
    fn when_what_waits_is_read_then_its_need_is_none() {
        let mut test = setup();
        let workspace = test.workspace.clone();
        let read = test.read(|tx| waiting::read(tx, &workspace, None));
        assert_eq!(item(read, "e1").need, None);
    }
}

mod given_entries_waiting_in_two_sessions {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let s1 = start_session(&mut test, "s1");
        add_entry_noted(&mut test, &s1, "First", "question", "asked", "One.");
        let s2 = start_session(&mut test, "s2");
        add_entry_noted(&mut test, &s2, "Second", "question", "asked", "Two.");
        test
    }

    #[test]
    fn when_one_session_is_read_then_only_its_entries_are_listed() {
        let mut test = setup();
        let workspace = test.workspace.clone();
        let read = test.read(|tx| waiting::read(tx, &workspace, Some("s2")));
        assert_eq!(ids(&read), ["e2"]);
    }

    #[test]
    fn when_a_session_that_doesnt_exist_is_read_then_it_is_refused_as_not_found() {
        let mut test = setup();
        let workspace = test.workspace.clone();
        // A read run in a write transaction, so its error comes back.
        let error = test.write_err(|tx| waiting::read(tx, &workspace, Some("nobody")));
        assert_eq!(error.code, ErrorCode::SessionNotFound);
    }
}

mod given_a_note_with_a_what_i_need_from_you_section {
    use super::*;

    const NOTE: &str = "## What this is\n\nContext.\n\n```\n## What I need from you\nnot this\n```\n\n> ## What I need from you\n\n## What I need from you\n\nPick **one**.\n\n### Detail\n\nEither works.\n\n## Why it needs you\n\nOnly you can.\n";

    #[test]
    fn then_its_text_runs_to_the_next_top_level_heading() {
        assert_eq!(
            note_shape::section(NOTE, "What I need from you").as_deref(),
            Some("Pick **one**.\n\n### Detail\n\nEither works.")
        );
    }

    #[test]
    fn then_a_heading_it_doesnt_have_gives_none() {
        assert_eq!(note_shape::section(NOTE, "Options"), None);
    }

    #[test]
    fn then_an_empty_section_gives_none() {
        assert_eq!(
            note_shape::section(
                "## What I need from you\n\n## Options\n\nOne.",
                "What I need from you"
            ),
            None
        );
    }
}

/// Moves entry `number`'s deadline to the SQLite offset `offset` from now,
/// such as `+1 day`.
fn deadline_in(test: &mut TestWorkspace, number: i64, offset: &str) {
    test.write(|tx| {
        tx.execute(
            &format!(
                "UPDATE entries SET deadline_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{offset}')
                  WHERE number = ?1"
            ),
            [number],
        )?;
        Ok(())
    });
}

/// `entry next` on `id` with the next step [`next_step`] and `park`.
fn park(test: &mut TestWorkspace, s1: &Session, id: &str, park: ParkGiven<'_>) {
    let workspace = test.workspace.clone();
    test.write(|tx| entry::set_next_step_with(tx, &workspace, s1, id, &next_step(), park));
}

fn parked_ids(waiting: &Waiting) -> Vec<&str> {
    waiting
        .parked
        .iter()
        .map(|item| item.entry.as_str())
        .collect()
}

fn deadline_ids(waiting: &Waiting) -> Vec<&str> {
    waiting
        .deadlines
        .iter()
        .map(|item| item.entry.as_str())
        .collect()
}

fn parked_item(waiting: Waiting, id: &str) -> ParkedItem {
    waiting
        .parked
        .into_iter()
        .find(|item| item.entry == id)
        .unwrap()
}

mod given_entries_waiting_parked_and_with_deadlines {
    use super::*;

    // e1 waits on the human, with a deadline a day away. e2 is parked until
    // e3 finishes or three days pass, with a reason, and has a deadline 12
    // hours away. e3, its trigger, has a deadline a day away. e4 is parked
    // for a day, by a park from before parks had reasons. e5's deadline
    // passed three hours ago. e6's deadline is ten days away. e7 is parked
    // until e3 finishes, with no revisit time.
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        let s1 = test.write(|tx| session::start(tx, &workspace, "s1", "claude-code"));
        ack_all(&mut test, "s1");
        add_entry_noted(&mut test, &s1, "Pick a name", "question", "asked", "Names.");
        for title in [
            "Ship the parser",
            "Review the parser",
            "Write the notes",
            "Tell the users",
            "Plan the next one",
            "Tidy the docs",
        ] {
            add_entry(&mut test, &s1, title, "work", "doing");
        }
        park(
            &mut test,
            &s1,
            "e2",
            ParkGiven {
                wake_on: Some("e3"),
                revisit: Some("3d"),
                reason: Some("Waits on the review."),
                ..ParkGiven::default()
            },
        );
        park(
            &mut test,
            &s1,
            "e4",
            ParkGiven {
                revisit: Some("1d"),
                reason: Some("Waits on the account."),
                ..ParkGiven::default()
            },
        );
        test.write(|tx| {
            tx.execute("UPDATE entries SET park_reason = NULL WHERE number = 4", [])?;
            Ok(())
        });
        park(
            &mut test,
            &s1,
            "e7",
            ParkGiven {
                wake_on: Some("e3"),
                reason: Some("Waits on the review too."),
                ..ParkGiven::default()
            },
        );
        for (number, offset) in [
            (1, "+1 day"),
            (2, "+12 hours"),
            (3, "+1 day"),
            (5, "-3 hours"),
            (6, "+10 days"),
        ] {
            deadline_in(&mut test, number, offset);
        }
        test
    }

    fn act() -> Waiting {
        let mut test = setup();
        let workspace = test.workspace.clone();
        test.read(|tx| waiting::read(tx, &workspace, None))
    }

    #[test]
    fn when_what_waits_is_read_then_an_entry_waiting_on_the_human_gives_its_deadline() {
        let read = act();
        let waiting = item(read, "e1");
        assert_eq!(
            (waiting.deadline_at.is_some(), waiting.deadline_state),
            (true, Some(DeadlineState::Near))
        );
    }

    #[test]
    fn when_what_waits_is_read_then_the_parked_entries_are_listed_soonest_park_end_first() {
        assert_eq!(parked_ids(&act()), ["e4", "e2", "e7"]);
    }

    #[test]
    fn when_what_waits_is_read_then_a_parked_entry_gives_its_reason() {
        assert_eq!(
            parked_item(act(), "e2").park_reason.as_deref(),
            Some("Waits on the review.")
        );
    }

    #[test]
    fn when_what_waits_is_read_then_a_park_from_before_reasons_gives_none() {
        assert_eq!(parked_item(act(), "e4").park_reason, None);
    }

    #[test]
    fn when_what_waits_is_read_then_a_parked_entry_gives_its_trigger_and_whether_it_finished() {
        assert_eq!(
            parked_item(act(), "e2").wake_on,
            Some(WakeOn {
                entry: "e3".to_owned(),
                title: "Review the parser".to_owned(),
                finished: false,
            })
        );
    }

    #[test]
    fn when_what_waits_is_read_then_a_parked_entry_gives_its_revisit_time() {
        assert!(parked_item(act(), "e2").revisit_at.is_some());
    }

    #[test]
    fn when_what_waits_is_read_then_a_parked_entry_gives_its_deadline() {
        let parked = parked_item(act(), "e2");
        assert_eq!(
            (parked.deadline_at.is_some(), parked.deadline_state),
            (true, Some(DeadlineState::Near))
        );
    }

    #[test]
    fn when_what_waits_is_read_then_a_parked_entry_gives_its_next_step_and_owner() {
        let parked = parked_item(act(), "e2");
        assert_eq!(
            (parked.next_step, parked.next_by),
            (Some(next_step().text().to_owned()), Some(next_step().by()))
        );
    }

    #[test]
    fn when_what_waits_is_read_then_the_near_and_passed_deadlines_of_other_entries_are_listed_soonest_first()
     {
        assert_eq!(deadline_ids(&act()), ["e5", "e3"]);
    }

    #[test]
    fn when_what_waits_is_read_then_a_deadline_item_gives_its_state() {
        let read = act();
        assert_eq!(
            read.deadlines
                .iter()
                .map(|item| item.deadline_state)
                .collect::<Vec<_>>(),
            [DeadlineState::Passed, DeadlineState::Near]
        );
    }

    #[test]
    fn when_what_waits_is_read_then_a_deadline_item_gives_its_next_step() {
        let read = act();
        assert_eq!(
            read.deadlines[0].next_step.as_deref(),
            Some(next_step().text())
        );
    }

    #[test]
    fn when_what_waits_is_read_then_an_entry_waiting_on_the_human_isnt_listed_as_parked_or_by_deadline()
     {
        let read = act();
        assert!(
            !parked_ids(&read).contains(&"e1") && !deadline_ids(&read).contains(&"e1"),
            "{read:?}"
        );
    }

    #[test]
    fn when_what_waits_is_read_then_a_parked_entry_isnt_listed_by_deadline() {
        assert!(!deadline_ids(&act()).contains(&"e2"));
    }

    #[test]
    fn when_what_waits_is_read_then_a_deadline_further_than_the_warning_isnt_listed() {
        assert!(!deadline_ids(&act()).contains(&"e6"));
    }
}

mod given_an_entry_parked_since_a_known_time {
    use super::*;

    // e1 was added on 1 December, parked on 5 December, and its deadline
    // was set on 6 December, which keeps the park; e2 is its trigger.
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        let s1 = test.write(|tx| session::start(tx, &workspace, "s1", "claude-code"));
        ack_all(&mut test, "s1");
        add_entry(&mut test, &s1, "Ship the parser", "work", "doing");
        add_entry(&mut test, &s1, "Review the parser", "work", "doing");
        park(
            &mut test,
            &s1,
            "e1",
            ParkGiven {
                wake_on: Some("e2"),
                reason: Some("Waits on the review."),
                ..ParkGiven::default()
            },
        );
        test.write(|tx| {
            deadline::set(
                tx,
                &workspace,
                &s1,
                "e1",
                "3d",
                deadline::Given {
                    reason: None,
                    replaying: false,
                },
            )
        });
        for (version, at) in [
            (1, "2026-12-01T09:00:00.000Z"),
            (2, "2026-12-05T09:00:00.000Z"),
            (3, "2026-12-06T09:00:00.000Z"),
        ] {
            written_at(&mut test, 1, version, at);
        }
        test
    }

    #[test]
    fn when_what_waits_is_read_then_it_is_parked_since_the_version_that_parked_it() {
        let mut test = setup();
        let workspace = test.workspace.clone();
        let read = test.read(|tx| waiting::read(tx, &workspace, None));
        assert_eq!(
            parked_item(read, "e1").parked_since,
            "2026-12-05T09:00:00.000Z"
        );
    }
}

mod given_parked_entries_and_deadlines_in_two_sessions {
    use super::*;

    // s1 holds e1, parked for a day, and e2, with a deadline a day away;
    // s2 holds e3, parked for a day, and e4, with a deadline a day away.
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        let s1 = test.write(|tx| session::start(tx, &workspace, "s1", "claude-code"));
        ack_all(&mut test, "s1");
        let s2 = test.write(|tx| session::start(tx, &workspace, "s2", "claude-code"));
        ack_all(&mut test, "s2");
        for (session, title) in [(&s1, "One"), (&s1, "Two"), (&s2, "Three"), (&s2, "Four")] {
            add_entry(&mut test, session, title, "work", "doing");
        }
        for (session, id) in [(&s1, "e1"), (&s2, "e3")] {
            park(
                &mut test,
                session,
                id,
                ParkGiven {
                    revisit: Some("1d"),
                    reason: Some("Waits."),
                    ..ParkGiven::default()
                },
            );
        }
        for number in [2, 4] {
            deadline_in(&mut test, number, "+1 day");
        }
        test
    }

    #[test]
    fn when_one_session_is_read_then_only_its_parked_entries_and_deadlines_are_listed() {
        let mut test = setup();
        let workspace = test.workspace.clone();
        let read = test.read(|tx| waiting::read(tx, &workspace, Some("s2")));
        assert_eq!(
            (parked_ids(&read), deadline_ids(&read)),
            (vec!["e3"], vec!["e4"])
        );
    }
}

mod given_nothing_parked_or_near_a_deadline {
    use super::*;

    #[test]
    fn when_what_waits_is_read_then_both_sections_are_empty() {
        let mut test = TestWorkspace::new();
        let s1 = start_session(&mut test, "s1");
        add_entry(&mut test, &s1, "Busy", "work", "doing");
        let workspace = test.workspace.clone();
        let read = test.read(|tx| waiting::read(tx, &workspace, None));
        assert_eq!((read.parked.len(), read.deadlines.len()), (0, 0));
    }
}
