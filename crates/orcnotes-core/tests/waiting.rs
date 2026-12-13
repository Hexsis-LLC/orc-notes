mod support;

use orcnotes_core::next_step::NextStep;
use orcnotes_core::waiting::{self, Waiting, WaitingItem};
use orcnotes_core::{ErrorCode, entry, note_shape};
use support::{
    TestWorkspace, add_entry, add_entry_noted, set_status, set_status_noted, start_session,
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
