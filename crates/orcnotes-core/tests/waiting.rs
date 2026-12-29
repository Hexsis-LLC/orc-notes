mod support;

use orcnotes_core::deadline::{self, DeadlineState};
use orcnotes_core::entry::ChangeNotes;
use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::next_step::NextStep;
use orcnotes_core::park::{ParkGiven, WakeOn};
use orcnotes_core::session::{self, Session};
use orcnotes_core::waiting::{self, ParkedItem, Waiting, WaitingItem};
use orcnotes_core::{ErrorCode, entry, note_shape};
use support::{
    TestWorkspace, ack_all, add_entry, add_entry_noted, human_note, next_step, reason, set_status,
    set_status_because, set_status_noted, set_status_with, start_session,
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

// A person sees no comment, so none is part of the ask (review round 1 of
// #425, B-M1).
mod given_a_note_whose_ask_has_html_comments {
    use super::*;

    fn ask(under: &str) -> Option<String> {
        let note = format!("## What I need from you\n\n{under}\n\n## Options\n\nOne.\n");
        note_shape::section(&note, "What I need from you")
    }

    #[test]
    fn when_the_text_is_under_the_templates_guidance_then_only_the_text_is_given() {
        let note = note_shape::TEMPLATE.replace("-->\n", "-->\n\nPick a channel.\n");
        assert_eq!(
            note_shape::section(&note, "What I need from you").as_deref(),
            Some("Pick a channel.")
        );
    }

    #[test]
    fn when_a_comment_is_beside_the_text_then_only_the_text_is_given() {
        for (under, text) in [
            ("<!-- The ask,\n\nin full. -->\n\nPick one.", "Pick one."),
            ("<!-- The ask. --> Pick one.", "Pick one."),
            ("<!-- The\nask. --> Pick one.", "Pick one."),
            ("<!-- One. --><!-- Two. -->Pick one.", "Pick one."),
            ("Pick<!-- The ask. --> one.", "Pick one."),
            ("Pick one. <!-- The ask. -->", "Pick one."),
            ("- <!-- The ask. -->Pick one.", "- Pick one."),
            ("Pick one.\n<!-- The ask. -->\nSoon.", "Pick one.\n\nSoon."),
            ("<!--> Pick one.", "Pick one."),
        ] {
            assert_eq!(ask(under).as_deref(), Some(text), "{under:?}");
        }
    }

    #[test]
    fn when_code_holds_a_comment_then_the_code_is_given_as_it_is() {
        for under in [
            "```html\n<!-- kept -->\n```",
            "    <!-- kept -->\n\nIs it right?",
            "Is `<!-- kept -->` right?",
            "Is \\<!-- kept --> right?",
        ] {
            assert_eq!(ask(under).as_deref(), Some(under.trim()), "{under:?}");
        }
    }

    #[test]
    fn when_it_has_nothing_else_then_there_is_none() {
        assert_eq!(ask("<!-- The ask. -->"), None);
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

    // e1 waits on the human, parked for two days, with a deadline a day
    // away. e2 is parked until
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
        add_entry(&mut test, &s1, "Pick a name", "question", "open");
        let because = reason("Waits on the user's answer.");
        let note = human_note("Names.");
        test.write(|tx| {
            set_status_with(
                tx,
                &workspace,
                &s1,
                "e1",
                "asked",
                ChangeNotes {
                    reason: Some(&because),
                    human_note: Some(&note),
                    next_step: None,
                    park: ParkGiven {
                        revisit: Some("2d"),
                        ..ParkGiven::default()
                    },
                },
            )
        });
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

/// Sets when version `version` of entry `number` was written to the SQLite
/// offset `offset` from now, such as `-2 days`, and returns that time.
fn written_ago(test: &mut TestWorkspace, number: i64, version: i64, offset: &str) -> String {
    test.write(|tx| {
        tx.execute(
            &format!(
                "UPDATE entry_versions SET written_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{offset}')
                  WHERE version = ?1 AND entry_id = (SELECT id FROM entries WHERE number = ?2)"
            ),
            [version, number],
        )?;
        Ok(tx.query_row(
            "SELECT written_at FROM entry_versions
              WHERE version = ?1 AND entry_id = (SELECT id FROM entries WHERE number = ?2)",
            [version, number],
            |row| row.get(0),
        )?)
    })
}

/// When version `version` of entry `number` was written.
fn version_written(test: &mut TestWorkspace, number: i64, version: i64) -> String {
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT written_at FROM entry_versions
              WHERE version = ?1 AND entry_id = (SELECT id FROM entries WHERE number = ?2)",
            [version, number],
            |row| row.get(0),
        )?)
    })
}

/// When entry `id` has been parked since, as [`waiting::read`] gives it.
fn read_parked_since(test: &mut TestWorkspace, id: &str) -> String {
    let workspace = test.workspace.clone();
    let read = test.read(|tx| waiting::read(tx, &workspace, None));
    parked_item(read, id).parked_since
}

/// A workspace with session s1 and the work entries e1 and e2.
fn two_entries() -> (TestWorkspace, Session) {
    let mut test = TestWorkspace::new();
    let s1 = start_session(&mut test, "s1");
    add_entry(&mut test, &s1, "Ship the parser", "work", "doing");
    add_entry(&mut test, &s1, "Review the parser", "work", "doing");
    (test, s1)
}

/// A park of three days with the reason `Waits on the account.`.
fn three_days() -> ParkGiven<'static> {
    ParkGiven {
        revisit: Some("3d"),
        reason: Some("Waits on the account."),
        ..ParkGiven::default()
    }
}

/// `entry next` on `id` with the next step `text` and `park`.
fn park_with_step(
    test: &mut TestWorkspace,
    s1: &Session,
    id: &str,
    text: &str,
    park: ParkGiven<'_>,
) {
    let workspace = test.workspace.clone();
    let next = NextStep::new(text, "agent").unwrap();
    test.write(|tx| entry::set_next_step_with(tx, &workspace, s1, id, &next, park));
}

mod given_a_park_whose_trigger_was_unlinked_while_its_revisit_time_still_parks {
    use super::*;

    // e1 was parked two days ago until e2 finishes or three days pass, and
    // its trigger was unlinked since, which leaves the revisit time.
    fn setup() -> (TestWorkspace, String) {
        let (mut test, s1) = two_entries();
        park(
            &mut test,
            &s1,
            "e1",
            ParkGiven {
                wake_on: Some("e2"),
                ..three_days()
            },
        );
        let workspace = test.workspace.clone();
        let because = reason("The review moved.");
        test.write(|tx| {
            link::unlink(
                tx,
                &workspace,
                &s1,
                "e1",
                LinkKind::BlockedBy,
                Some("e2"),
                &because,
            )
        });
        written_ago(&mut test, 1, 1, "-3 days");
        let parked = written_ago(&mut test, 1, 2, "-2 days");
        (test, parked)
    }

    #[test]
    fn when_what_waits_is_read_then_it_is_parked_since_the_version_that_parked_it() {
        let (mut test, parked) = setup();
        assert_eq!(read_parked_since(&mut test, "e1"), parked);
    }
}

mod given_an_entry_parked_again_with_a_new_next_step {
    use super::*;

    // e1 was parked for three days two days ago, and parked again for three
    // days from now with a new next step, which recomputes its revisit time.
    fn setup() -> (TestWorkspace, String) {
        let (mut test, s1) = two_entries();
        park(&mut test, &s1, "e1", three_days());
        park_with_step(&mut test, &s1, "e1", "Check the account.", three_days());
        written_ago(&mut test, 1, 1, "-3 days");
        let parked = written_ago(&mut test, 1, 2, "-2 days");
        (test, parked)
    }

    #[test]
    fn when_what_waits_is_read_then_it_is_parked_since_the_first_park() {
        let (mut test, parked) = setup();
        assert_eq!(read_parked_since(&mut test, "e1"), parked);
    }
}

mod given_an_entry_unparked_and_parked_again {
    use super::*;

    // e1 was parked three days ago, unparked by a new next step two days
    // ago, and parked again now.
    fn setup() -> TestWorkspace {
        let (mut test, s1) = two_entries();
        park(&mut test, &s1, "e1", three_days());
        park_with_step(
            &mut test,
            &s1,
            "e1",
            "Check the account.",
            ParkGiven::default(),
        );
        park(&mut test, &s1, "e1", three_days());
        written_ago(&mut test, 1, 1, "-4 days");
        written_ago(&mut test, 1, 2, "-3 days");
        written_ago(&mut test, 1, 3, "-2 days");
        test
    }

    #[test]
    fn when_what_waits_is_read_then_it_is_parked_since_it_was_parked_again() {
        let mut test = setup();
        let parked_again = version_written(&mut test, 1, 4);
        assert_eq!(read_parked_since(&mut test, "e1"), parked_again);
    }
}

mod given_a_park_whose_revisit_time_passed_before_the_next_write {
    use super::*;

    // e1 was parked five days ago until four days ago, and parked again
    // now with a new next step: the first park had ended by then.
    fn setup() -> TestWorkspace {
        let (mut test, s1) = two_entries();
        park(&mut test, &s1, "e1", three_days());
        park_with_step(&mut test, &s1, "e1", "Check the account.", three_days());
        written_ago(&mut test, 1, 1, "-6 days");
        written_ago(&mut test, 1, 2, "-5 days");
        test.write(|tx| {
            tx.execute(
                "UPDATE entry_versions
                    SET snapshot = json_set(snapshot, '$.revisit_at',
                                            strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-4 days'))
                  WHERE version = 2 AND entry_id = (SELECT id FROM entries WHERE number = 1)",
                [],
            )?;
            Ok(())
        });
        test
    }

    #[test]
    fn when_what_waits_is_read_then_it_is_parked_since_it_was_parked_again() {
        let mut test = setup();
        let parked_again = version_written(&mut test, 1, 3);
        assert_eq!(read_parked_since(&mut test, "e1"), parked_again);
    }
}

mod given_a_park_its_latest_version_doesnt_hold {
    use super::*;

    // e1 is parked, but the version that parked it, its latest, holds no
    // park, as for a park written before versions recorded one.
    fn setup() -> TestWorkspace {
        let (mut test, s1) = two_entries();
        park(&mut test, &s1, "e1", three_days());
        test.write(|tx| {
            tx.execute(
                "UPDATE entry_versions
                    SET snapshot = json_remove(snapshot, '$.revisit_at', '$.wake_on', '$.park_reason')
                  WHERE version = 2 AND entry_id = (SELECT id FROM entries WHERE number = 1)",
                [],
            )?;
            tx.execute(
                "UPDATE entries SET updated_at = '2026-12-05T09:00:00.000Z' WHERE number = 1",
                [],
            )?;
            Ok(())
        });
        test
    }

    #[test]
    fn when_what_waits_is_read_then_it_is_parked_since_it_was_last_updated() {
        let mut test = setup();
        assert_eq!(
            read_parked_since(&mut test, "e1"),
            "2026-12-05T09:00:00.000Z"
        );
    }
}

/// Appends `text` to the body of `id`, a write that keeps its park.
fn append(test: &mut TestWorkspace, s1: &Session, id: &str, text: &str) {
    let workspace = test.workspace.clone();
    let edit = entry::EntryEdit {
        append: Some(text.to_owned()),
        ..Default::default()
    };
    test.write(|tx| entry::edit(tx, &workspace, s1, id, &edit));
}

/// Sets `field` of the snapshot of version `version` of entry `number` to
/// the SQL value `value`.
fn snapshot_set(test: &mut TestWorkspace, number: i64, version: i64, field: &str, value: &str) {
    test.write(|tx| {
        tx.execute(
            &format!(
                "UPDATE entry_versions SET snapshot = json_set(snapshot, '$.{field}', {value})
                  WHERE version = ?1 AND entry_id = (SELECT id FROM entries WHERE number = ?2)"
            ),
            [version, number],
        )?;
        Ok(())
    });
}

mod given_a_park_whose_trigger_finished_before_a_revisit_time_parked_it_again {
    use super::*;

    // e1 was parked until e2 finishes three days ago; e2 finished two days
    // ago, ending that park; e1 was parked again for three days now.
    fn setup() -> TestWorkspace {
        let (mut test, s1) = two_entries();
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
        let workspace = test.workspace.clone();
        test.write(|tx| set_status(tx, &workspace, &s1, "e2", "done"));
        park_with_step(&mut test, &s1, "e1", "Check the account.", three_days());
        written_ago(&mut test, 1, 1, "-4 days");
        written_ago(&mut test, 1, 2, "-3 days");
        written_ago(&mut test, 2, 2, "-2 days");
        test
    }

    #[test]
    fn when_what_waits_is_read_then_it_is_parked_since_it_was_parked_again() {
        let mut test = setup();
        let parked_again = version_written(&mut test, 1, 3);
        assert_eq!(read_parked_since(&mut test, "e1"), parked_again);
    }
}

mod given_a_park_with_a_trigger_whose_revisit_time_passed_before_it_was_parked_again {
    use super::*;

    // e1 was parked three days ago until e2 finishes or a day passes; the
    // day passed with e2 unfinished, ending that park; e1 was parked again
    // for three days now.
    fn setup() -> TestWorkspace {
        let (mut test, s1) = two_entries();
        park(
            &mut test,
            &s1,
            "e1",
            ParkGiven {
                wake_on: Some("e2"),
                ..three_days()
            },
        );
        park_with_step(&mut test, &s1, "e1", "Check the account.", three_days());
        written_ago(&mut test, 1, 1, "-4 days");
        written_ago(&mut test, 1, 2, "-3 days");
        snapshot_set(
            &mut test,
            1,
            2,
            "revisit_at",
            "strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-2 days')",
        );
        test
    }

    #[test]
    fn when_what_waits_is_read_then_it_is_parked_since_it_was_parked_again() {
        let mut test = setup();
        let parked_again = version_written(&mut test, 1, 3);
        assert_eq!(read_parked_since(&mut test, "e1"), parked_again);
    }
}

mod given_a_park_whose_trigger_is_still_unfinished_across_body_edits {
    use super::*;

    // e1 was parked until e2 finishes three days ago; since then e2's body
    // and then e1's were edited, and e2 is still unfinished.
    fn setup() -> (TestWorkspace, String) {
        let (mut test, s1) = two_entries();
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
        append(&mut test, &s1, "e2", "Half reviewed.");
        append(&mut test, &s1, "e1", "Still waiting.");
        written_ago(&mut test, 1, 1, "-4 days");
        let parked = written_ago(&mut test, 1, 2, "-3 days");
        written_ago(&mut test, 2, 2, "-2 days");
        written_ago(&mut test, 1, 3, "-1 days");
        (test, parked)
    }

    #[test]
    fn when_what_waits_is_read_then_it_is_parked_since_the_version_that_parked_it() {
        let (mut test, parked) = setup();
        assert_eq!(read_parked_since(&mut test, "e1"), parked);
    }
}

mod given_a_park_on_a_trigger_that_finished_and_reopened_before_it_was_parked {
    use super::*;

    // e2 finished five days ago and was reopened four days ago; e1 was
    // parked until e2 finishes three days ago, and e1's body was edited a
    // day ago. e2's finish came before the park, so it doesn't end it.
    fn setup() -> (TestWorkspace, String) {
        let (mut test, s1) = two_entries();
        let workspace = test.workspace.clone();
        test.write(|tx| set_status(tx, &workspace, &s1, "e2", "done"));
        test.write(|tx| {
            set_status_because(tx, &workspace, &s1, "e2", "doing", "The review needs more.")
        });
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
        append(&mut test, &s1, "e1", "Still waiting.");
        written_ago(&mut test, 2, 1, "-6 days");
        written_ago(&mut test, 2, 2, "-5 days");
        written_ago(&mut test, 2, 3, "-4 days");
        written_ago(&mut test, 1, 1, "-6 days");
        let parked = written_ago(&mut test, 1, 2, "-3 days");
        written_ago(&mut test, 1, 3, "-1 days");
        (test, parked)
    }

    #[test]
    fn when_what_waits_is_read_then_it_is_parked_since_the_version_that_parked_it() {
        let (mut test, parked) = setup();
        assert_eq!(read_parked_since(&mut test, "e1"), parked);
    }
}

mod given_a_park_across_a_deletion_and_restore {
    use super::*;

    // e1 was parked for three days three days ago, then deleted and
    // restored with the park kept: its versions record it parked
    // throughout, the second of them deleted. A park can't hold across a
    // deletion, so the age counts from the restore.
    fn setup() -> TestWorkspace {
        let (mut test, s1) = two_entries();
        park(&mut test, &s1, "e1", three_days());
        append(&mut test, &s1, "e1", "Deleted.");
        append(&mut test, &s1, "e1", "Restored.");
        written_ago(&mut test, 1, 1, "-4 days");
        written_ago(&mut test, 1, 2, "-3 days");
        written_ago(&mut test, 1, 3, "-2 days");
        written_ago(&mut test, 1, 4, "-1 days");
        snapshot_set(&mut test, 1, 3, "deleted", "json('true')");
        test
    }

    #[test]
    fn when_what_waits_is_read_then_it_is_parked_since_the_restore() {
        let mut test = setup();
        let restored = version_written(&mut test, 1, 4);
        assert_eq!(read_parked_since(&mut test, "e1"), restored);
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
