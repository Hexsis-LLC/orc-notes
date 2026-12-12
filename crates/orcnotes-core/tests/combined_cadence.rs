mod support;

use orcnotes_core::carry_out::{self, CarryOut};
use orcnotes_core::clock;
use orcnotes_core::instruction::{self, Cadence, DurationUnit, Instruction, Layer};
use orcnotes_core::log;
use orcnotes_core::session::{self, Session};
use orcnotes_core::session_work::WriteOptions;
use orcnotes_core::types::StalenessRule;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode};
use support::{TestWorkspace, ack_all, reason_of, start_session};

/// Eleven minutes, past the ten an `every:3/10m` instruction waits.
const ELEVEN_MINUTES: i64 = 660;

mod given_cadence_text {
    use super::*;

    #[test]
    fn when_every_10_per_30m_is_parsed_then_it_is_ten_writes_and_thirty_minutes() {
        assert_eq!(
            "every:10/30m".parse::<Cadence>().unwrap(),
            Cadence::EveryWithin {
                writes: 10,
                within: StalenessRule::from_secs(1_800).unwrap(),
                unit: DurationUnit::Minutes,
            }
        );
    }

    #[test]
    fn when_every_10_per_30m_is_written_out_then_it_reads_as_written() {
        let cadence: Cadence = "every:10/30m".parse().unwrap();

        assert_eq!(cadence.to_string(), "every:10/30m");
    }

    #[test]
    fn when_every_2_per_60m_is_written_out_then_it_keeps_60m() {
        let cadence: Cadence = "every:2/60m".parse().unwrap();

        assert_eq!(cadence.to_string(), "every:2/60m");
    }

    #[test]
    fn when_every_010_per_60m_is_written_out_then_it_reads_every_10_per_60m() {
        let cadence: Cadence = "every:010/60m".parse().unwrap();

        assert_eq!(cadence.to_string(), "every:10/60m");
    }

    #[test]
    fn when_every_2_per_60m_is_parsed_then_it_is_a_different_cadence_from_every_2_per_1h() {
        let minutes: Cadence = "every:2/60m".parse().unwrap();
        let hour: Cadence = "every:2/1h".parse().unwrap();

        assert_ne!(minutes, hour);
    }

    #[test]
    fn when_every_10_is_written_out_then_it_reads_every_10() {
        let cadence: Cadence = "every:010".parse().unwrap();

        assert_eq!(cadence.to_string(), "every:10");
    }

    #[test]
    fn when_every_0_per_30m_is_parsed_then_it_is_refused() {
        let error = "every:0/30m".parse::<Cadence>().unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_every_3_per_0m_is_parsed_then_it_is_refused() {
        let error = "every:3/0m".parse::<Cadence>().unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_every_3_per_a_word_is_parsed_then_it_is_refused() {
        let error = "every:3/soon".parse::<Cadence>().unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_an_unknown_cadence_is_parsed_then_the_error_names_the_combined_cadence() {
        let error: Error = "weekly".parse::<Cadence>().unwrap_err();

        assert!(error.message.contains("every:<N>/<duration>"));
    }
}

mod given_a_session_and_an_every_3_per_10m_instruction {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session, Instruction) {
        let mut test = TestWorkspace::new();
        let combined = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Global,
                None,
                None,
                "every:3/10m".parse().unwrap(),
                "Take stock.",
                None,
            )
        });
        let started = start_session(&mut test, "s1");
        ack_all(&mut test, "s1");
        let workspace = test.workspace.clone();
        (test, workspace, started, combined)
    }

    #[test]
    fn when_three_writes_are_counted_within_10_minutes_of_the_start_then_it_is_not_pending() {
        let (mut test, workspace, started, combined) = setup();

        count_writes(&mut test, &workspace, &started, 3);

        assert!(!pending_ids(&mut test, &started).contains(&combined.id));
    }

    #[test]
    fn when_two_writes_are_counted_11_minutes_after_the_start_then_it_is_not_pending() {
        let (mut test, workspace, started, combined) = setup();
        age_start(&mut test, &started, ELEVEN_MINUTES);

        count_writes(&mut test, &workspace, &started, 2);

        assert!(!pending_ids(&mut test, &started).contains(&combined.id));
    }

    mod when_three_writes_are_counted_11_minutes_after_the_start {
        use super::*;

        fn act() -> (TestWorkspace, Session, Instruction, Vec<Instruction>) {
            let (mut test, workspace, started, combined) = setup();
            age_start(&mut test, &started, ELEVEN_MINUTES);
            count_writes(&mut test, &workspace, &started, 2);
            let due = test.write(|tx| instruction::count_write(tx, &workspace, &started));
            (test, started, combined, due)
        }

        #[test]
        fn then_the_third_write_returns_it_as_due() {
            let (_, _, combined, due) = act();
            assert!(due.iter().any(|due| due.id == combined.id));
        }

        #[test]
        fn then_it_is_pending_at_write_3() {
            let (mut test, started, combined, _) = act();
            assert_eq!(pending_write_count(&mut test, &started, &combined), Some(3));
        }
    }

    #[test]
    fn when_three_writes_are_counted_and_a_fourth_once_10_minutes_have_passed_then_it_is_pending_at_write_4()
     {
        let (mut test, workspace, started, combined) = setup();
        count_writes(&mut test, &workspace, &started, 3);
        age_start(&mut test, &started, ELEVEN_MINUTES);

        count_writes(&mut test, &workspace, &started, 1);

        assert_eq!(pending_write_count(&mut test, &started, &combined), Some(4));
    }
}

mod given_an_every_3_per_10m_instruction_that_came_due_at_write_3_and_was_acknowledged {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session, Instruction) {
        let mut test = TestWorkspace::new();
        let combined = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Global,
                None,
                None,
                "every:3/10m".parse().unwrap(),
                "Take stock.",
                None,
            )
        });
        let started = start_session(&mut test, "s1");
        ack_all(&mut test, "s1");
        let workspace = test.workspace.clone();
        age_start(&mut test, &started, ELEVEN_MINUTES);
        count_writes(&mut test, &workspace, &started, 3);
        ack_all(&mut test, "s1");
        (test, workspace, started, combined)
    }

    #[test]
    fn then_its_acknowledgement_keeps_the_write_count_it_came_due_at() {
        let (mut test, _, started, combined) = setup();

        let write_count: Option<i64> = test.read(|tx| {
            Ok(tx.query_row(
                "SELECT write_count FROM instruction_acks
                  WHERE session_id = ?1 AND instruction_id = ?2",
                [started.id, combined.row_id],
                |row| row.get(0),
            )?)
        });

        assert_eq!(write_count, Some(3));
    }

    #[test]
    fn when_three_more_writes_are_counted_within_10_minutes_of_it_coming_due_then_it_is_not_pending()
     {
        let (mut test, workspace, started, combined) = setup();

        count_writes(&mut test, &workspace, &started, 3);

        assert!(!pending_ids(&mut test, &started).contains(&combined.id));
    }

    #[test]
    fn when_two_more_writes_are_counted_11_minutes_after_its_acknowledgement_then_it_is_not_pending()
     {
        let (mut test, workspace, started, combined) = setup();
        age_acks(&mut test, &started, ELEVEN_MINUTES);

        count_writes(&mut test, &workspace, &started, 2);

        assert!(!pending_ids(&mut test, &started).contains(&combined.id));
    }

    #[test]
    fn when_three_more_writes_are_counted_11_minutes_after_its_acknowledgement_then_it_is_pending_at_write_6()
     {
        let (mut test, workspace, started, combined) = setup();
        age_acks(&mut test, &started, ELEVEN_MINUTES);

        count_writes(&mut test, &workspace, &started, 3);

        assert_eq!(pending_write_count(&mut test, &started, &combined), Some(6));
    }
}

mod given_an_every_2_per_10m_instruction_pending_since_write_2 {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session, Instruction) {
        let mut test = TestWorkspace::new();
        let combined = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Global,
                None,
                None,
                "every:2/10m".parse().unwrap(),
                "Say hi.",
                None,
            )
        });
        let started = start_session(&mut test, "s1");
        ack_all(&mut test, "s1");
        let workspace = test.workspace.clone();
        age_start(&mut test, &started, ELEVEN_MINUTES);
        count_writes(&mut test, &workspace, &started, 2);
        (test, workspace, started, combined)
    }

    /// Writes a log line at write 3 that carries the instruction out with
    /// `--for`.
    fn carry_out_at_write_3() -> (TestWorkspace, Workspace, Session, Instruction) {
        let (mut test, workspace, started, combined) = setup();
        test.write(|tx| {
            carry_out::session_write_for(
                tx,
                &workspace,
                &started,
                &WriteOptions::default(),
                &CarryOut::new("log add", &[combined.id.as_str()]),
                || log::add(tx, &workspace, &started, "hi", &[]),
            )
        });
        (test, workspace, started, combined)
    }

    #[test]
    fn when_a_log_line_carries_it_out_then_it_is_not_pending() {
        let (mut test, _, started, combined) = carry_out_at_write_3();

        assert!(!pending_ids(&mut test, &started).contains(&combined.id));
    }

    #[test]
    fn when_a_log_line_carries_it_out_and_two_more_writes_are_counted_within_10_minutes_then_it_is_not_pending()
     {
        let (mut test, workspace, started, combined) = carry_out_at_write_3();

        count_writes(&mut test, &workspace, &started, 2);

        assert!(!pending_ids(&mut test, &started).contains(&combined.id));
    }

    #[test]
    fn when_a_log_line_carries_it_out_and_one_more_write_is_counted_11_minutes_later_then_it_is_not_pending()
     {
        let (mut test, workspace, started, combined) = carry_out_at_write_3();
        age_acks(&mut test, &started, ELEVEN_MINUTES);

        count_writes(&mut test, &workspace, &started, 1);

        assert!(!pending_ids(&mut test, &started).contains(&combined.id));
    }

    #[test]
    fn when_a_log_line_carries_it_out_and_two_more_writes_are_counted_11_minutes_later_then_it_is_pending_at_write_5()
     {
        let (mut test, workspace, started, combined) = carry_out_at_write_3();
        age_acks(&mut test, &started, ELEVEN_MINUTES);

        count_writes(&mut test, &workspace, &started, 2);

        assert_eq!(pending_write_count(&mut test, &started, &combined), Some(5));
    }
}

mod given_a_session_with_5_writes_and_an_every_3_per_10m_instruction_never_due {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session, Instruction) {
        let mut test = TestWorkspace::new();
        let started = start_session(&mut test, "s1");
        ack_all(&mut test, "s1");
        let workspace = test.workspace.clone();
        count_writes(&mut test, &workspace, &started, 5);
        let combined = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Global,
                None,
                None,
                "every:3/10m".parse().unwrap(),
                "Take stock.",
                None,
            )
        });
        (test, workspace, started, combined)
    }

    mod when_it_resumes_and_two_writes_are_counted_11_minutes_later {
        use super::*;

        fn act() -> (TestWorkspace, Session, Instruction) {
            let (mut test, workspace, started, combined) = setup();
            test.write(|tx| session::resume(tx, &workspace, "s1", Some("claude-code")));
            ack_all(&mut test, "s1");
            age_start(&mut test, &started, ELEVEN_MINUTES);
            // The session started before the instruction was added, which a
            // resume doesn't change: the count runs from the addition
            // (retro-findings FR-044).
            test.write(|tx| {
                tx.execute(
                    "UPDATE session_events SET at = ?2 WHERE session_id = ?1 AND kind = 'started'",
                    rusqlite::params![started.id, clock::seconds_ago(ELEVEN_MINUTES + 600)],
                )?;
                Ok(())
            });
            count_writes(&mut test, &workspace, &started, 2);
            (test, started, combined)
        }

        #[test]
        fn then_it_is_not_pending() {
            let (mut test, started, combined) = act();
            assert!(!pending_ids(&mut test, &started).contains(&combined.id));
        }

        #[test]
        fn then_a_third_write_makes_it_pending_at_write_8() {
            let (mut test, started, combined) = act();
            let workspace = test.workspace.clone();
            count_writes(&mut test, &workspace, &started, 1);
            assert_eq!(pending_write_count(&mut test, &started, &combined), Some(8));
        }
    }

    #[test]
    fn when_it_is_closed_reopened_and_three_writes_are_counted_within_10_minutes_then_it_is_not_pending()
     {
        let (mut test, workspace, started, combined) = setup();
        test.write(|tx| {
            tx.execute(
                "UPDATE sessions SET closed_at = ?2 WHERE id = ?1",
                rusqlite::params![started.id, clock::seconds_ago(ELEVEN_MINUTES * 2)],
            )?;
            tx.execute(
                "UPDATE session_events SET at = ?2 WHERE session_id = ?1",
                rusqlite::params![started.id, clock::seconds_ago(ELEVEN_MINUTES * 2)],
            )?;
            Ok(())
        });
        test.write(|tx| session::reopen(tx, &workspace, "s1", &reason_of("More to do")));
        ack_all(&mut test, "s1");

        count_writes(&mut test, &workspace, &started, 3);

        assert!(!pending_ids(&mut test, &started).contains(&combined.id));
    }
}

/// s1 with five writes, started 22 minutes ago, so writes and time
/// counted from its start would already bring an `every:3/10m` instruction
/// due (spec FR-053, AC-056).
mod given_a_session_with_5_writes_started_11_minutes_ago {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let started = start_session(&mut test, "s1");
        ack_all(&mut test, "s1");
        let workspace = test.workspace.clone();
        count_writes(&mut test, &workspace, &started, 5);
        age_start(&mut test, &started, ELEVEN_MINUTES * 2);
        (test, workspace, started)
    }

    #[test]
    fn when_an_every_3_per_10m_instruction_is_added_and_three_writes_are_counted_then_it_is_not_pending()
     {
        let (mut test, workspace, started) = setup();
        let combined = add_global(&mut test, "every:3/10m");

        count_writes(&mut test, &workspace, &started, 3);

        assert!(!pending_ids(&mut test, &started).contains(&combined.id));
    }

    mod when_an_every_3_per_10m_instruction_was_added_11_minutes_ago {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Session, Instruction) {
            let (mut test, workspace, started) = setup();
            let combined = add_global(&mut test, "every:3/10m");
            age_instruction_events(&mut test, &combined, ELEVEN_MINUTES);
            (test, workspace, started, combined)
        }

        #[test]
        fn then_two_writes_dont_make_it_pending() {
            let (mut test, workspace, started, combined) = act();

            count_writes(&mut test, &workspace, &started, 2);

            assert!(!pending_ids(&mut test, &started).contains(&combined.id));
        }

        #[test]
        fn then_three_writes_make_it_pending_at_write_8() {
            let (mut test, workspace, started, combined) = act();

            count_writes(&mut test, &workspace, &started, 3);

            assert_eq!(pending_write_count(&mut test, &started, &combined), Some(8));
        }
    }

    mod when_an_instruction_added_11_minutes_ago_has_its_cadence_edited_to_every_3_per_10m {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Session, Instruction) {
            let (mut test, workspace, started) = setup();
            let added = add_global(&mut test, "every:3/20m");
            age_instruction_events(&mut test, &added, ELEVEN_MINUTES);
            let edited = test.write(|tx| {
                instruction::edit(
                    tx,
                    &added.id,
                    None,
                    None,
                    Some("every:3/10m".parse().unwrap()),
                    None,
                )
            });
            (test, workspace, started, edited)
        }

        #[test]
        fn then_three_writes_dont_make_it_pending() {
            let (mut test, workspace, started, edited) = act();

            count_writes(&mut test, &workspace, &started, 3);

            assert!(!pending_ids(&mut test, &started).contains(&edited.id));
        }

        #[test]
        fn then_three_writes_11_minutes_after_the_edit_make_it_pending_at_write_8() {
            let (mut test, workspace, started, edited) = act();
            age_instruction_events(&mut test, &edited, ELEVEN_MINUTES);

            count_writes(&mut test, &workspace, &started, 3);

            assert_eq!(pending_write_count(&mut test, &started, &edited), Some(8));
        }
    }
}

/// An `every:3/10m` instruction that came due at write 3 eleven minutes
/// ago and was acknowledged with `instructions ack` just now (spec FR-053,
/// AC-057).
mod given_an_every_3_per_10m_instruction_acknowledged_11_minutes_after_it_came_due {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session, Instruction) {
        let mut test = TestWorkspace::new();
        let combined = add_global(&mut test, "every:3/10m");
        let started = start_session(&mut test, "s1");
        ack_all(&mut test, "s1");
        let workspace = test.workspace.clone();
        age_start(&mut test, &started, ELEVEN_MINUTES * 2);
        count_writes(&mut test, &workspace, &started, 3);
        test.write(|tx| {
            tx.execute(
                "UPDATE pending_instructions SET due_at = ?2 WHERE session_id = ?1",
                rusqlite::params![started.id, clock::seconds_ago(ELEVEN_MINUTES)],
            )?;
            Ok(())
        });
        ack_all(&mut test, "s1");
        (test, workspace, started, combined)
    }

    #[test]
    fn when_three_more_writes_are_counted_then_it_is_not_pending() {
        let (mut test, workspace, started, combined) = setup();

        count_writes(&mut test, &workspace, &started, 3);

        assert!(!pending_ids(&mut test, &started).contains(&combined.id));
    }

    #[test]
    fn when_three_more_writes_are_counted_11_minutes_after_the_acknowledgement_then_it_is_pending_at_write_6()
     {
        let (mut test, workspace, started, combined) = setup();
        age_acks(&mut test, &started, ELEVEN_MINUTES);

        count_writes(&mut test, &workspace, &started, 3);

        assert_eq!(pending_write_count(&mut test, &started, &combined), Some(6));
    }
}

// A session started before schema version 3 has no session events.
mod given_a_session_with_no_start_event_and_an_every_2_per_10m_instruction {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session, Instruction) {
        let mut test = TestWorkspace::new();
        let combined = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Global,
                None,
                None,
                "every:2/10m".parse().unwrap(),
                "Say hi.",
                None,
            )
        });
        let started = start_session(&mut test, "s1");
        ack_all(&mut test, "s1");
        test.write(|tx| {
            tx.execute(
                "DELETE FROM session_events WHERE session_id = ?1",
                [started.id],
            )?;
            Ok(())
        });
        let workspace = test.workspace.clone();
        (test, workspace, started, combined)
    }

    #[test]
    fn when_two_writes_are_counted_within_10_minutes_of_its_creation_then_it_is_not_pending() {
        let (mut test, workspace, started, combined) = setup();

        count_writes(&mut test, &workspace, &started, 2);

        assert!(!pending_ids(&mut test, &started).contains(&combined.id));
    }

    #[test]
    fn when_two_writes_are_counted_11_minutes_after_its_creation_then_it_is_pending_at_write_2() {
        let (mut test, workspace, started, combined) = setup();
        test.write(|tx| {
            tx.execute(
                "UPDATE sessions SET created_at = ?2 WHERE id = ?1",
                rusqlite::params![started.id, clock::seconds_ago(ELEVEN_MINUTES)],
            )?;
            age_instruction_events_before(tx, ELEVEN_MINUTES + 60)?;
            Ok(())
        });
        let aged = test.read(|tx| session::get(tx, started.id));

        count_writes(&mut test, &workspace, &aged, 2);

        assert_eq!(pending_write_count(&mut test, &aged, &combined), Some(2));
    }
}

mod given_a_session_with_5_writes {
    use super::*;

    // The write count a resume keeps for the combined cadence is
    // bookkeeping, so reads of the event leave it out.
    #[test]
    fn when_it_resumes_then_the_resumed_event_reads_with_no_details() {
        let mut test = TestWorkspace::new();
        let started = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        count_writes(&mut test, &workspace, &started, 5);

        test.write(|tx| session::resume(tx, &workspace, "s1", Some("claude-code")));

        let events = test.read(|tx| session::recent_events(tx, &started, 1));
        assert_eq!(events[0].details, None);
    }
}

/// Adds a global instruction with `cadence`, made by no session.
fn add_global(test: &mut TestWorkspace, cadence: &str) -> Instruction {
    test.write(|tx| {
        instruction::add(
            tx,
            Layer::Global,
            None,
            None,
            cadence.parse().unwrap(),
            "Take stock.",
            None,
        )
    })
}

/// Moves every event of `instruction`, its addition and edits, `seconds`
/// into the past.
fn age_instruction_events(test: &mut TestWorkspace, instruction: &Instruction, seconds: i64) {
    test.write(|tx| {
        tx.execute(
            "UPDATE instruction_events SET at = ?2 WHERE instruction_id = ?1",
            rusqlite::params![instruction.row_id, clock::seconds_ago(seconds)],
        )?;
        Ok(())
    });
}

fn count_writes(test: &mut TestWorkspace, workspace: &Workspace, session: &Session, n: usize) {
    for _ in 0..n {
        test.write(|tx| instruction::count_write(tx, workspace, session));
    }
}

/// Moves the session's events `seconds` into the past, so its latest start
/// is that long ago, and every instruction event that would then be later
/// than the start a minute before it, so an instruction added before the
/// start stays older than it.
fn age_start(test: &mut TestWorkspace, session: &Session, seconds: i64) {
    test.write(|tx| {
        tx.execute(
            "UPDATE session_events SET at = ?2 WHERE session_id = ?1",
            rusqlite::params![session.id, clock::seconds_ago(seconds)],
        )?;
        age_instruction_events_before(tx, seconds + 60)?;
        Ok(())
    });
}

/// Moves every instruction event later than `seconds` ago to that time.
fn age_instruction_events_before(
    tx: &rusqlite::Transaction<'_>,
    seconds: i64,
) -> orcnotes_core::Result<()> {
    let at = clock::seconds_ago(seconds);
    tx.execute("UPDATE instruction_events SET at = ?1 WHERE at > ?1", [&at])?;
    Ok(())
}

/// Moves the time each acknowledged instruction of the session came due,
/// and the time it was acknowledged, `seconds` into the past.
fn age_acks(test: &mut TestWorkspace, session: &Session, seconds: i64) {
    test.write(|tx| {
        tx.execute(
            "UPDATE instruction_acks SET due_at = ?2, acked_at = ?2 WHERE session_id = ?1",
            rusqlite::params![session.id, clock::seconds_ago(seconds)],
        )?;
        Ok(())
    });
}

fn pending_ids(test: &mut TestWorkspace, session: &Session) -> Vec<String> {
    test.read(|tx| instruction::pending(tx, session))
        .into_iter()
        .map(|pending| pending.instruction.id)
        .collect()
}

fn pending_write_count(
    test: &mut TestWorkspace,
    session: &Session,
    instruction: &Instruction,
) -> Option<i64> {
    test.read(|tx| instruction::pending(tx, session))
        .into_iter()
        .find(|pending| pending.instruction.id == instruction.id)
        .map(|pending| pending.write_count)
}
