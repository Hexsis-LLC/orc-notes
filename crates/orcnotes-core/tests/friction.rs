//! Friction is recorded by kind and stable key: the kinds are a closed set,
//! a key keeps the kind it was first recorded with, its count runs from its
//! last settlement across the workspace's sessions, and the occurrence that
//! brings it to the workspace's friction after makes it pending in the
//! acting session, once (spec FR-022, FR-023, AC-022, AC-029; ADR 0010).

mod support;

use orcnotes_core::friction::{self, FrictionKey, FrictionKind, Recorded};
use orcnotes_core::session::Session;
use orcnotes_core::types::Reason;
use orcnotes_core::{Error, ErrorCode, session_work};
use support::{TestWorkspace, ack_all, start_session};

const KEY: &str = "shell:quote-in-log-text";

mod given_a_workspace_with_the_session_s1 {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        ack_all(&mut test, "s1");
        (test, session)
    }

    mod when_a_shell_key_is_recorded_twice {
        use super::*;

        fn act() -> (TestWorkspace, Vec<Recorded>) {
            let (mut test, s1) = setup();
            let recorded = vec![
                record(&mut test, &s1, "shell", KEY, None),
                record(&mut test, &s1, "shell", KEY, None),
            ];
            (test, recorded)
        }

        #[test]
        fn then_neither_occurrence_makes_it_due() {
            let (_, recorded) = act();
            assert!(recorded.iter().all(|recorded| recorded.due.is_none()));
        }

        #[test]
        fn then_its_count_is_2() {
            let (_, recorded) = act();
            assert_eq!(recorded[1].key.count, 2);
        }

        #[test]
        fn then_it_isnt_pending_in_any_session() {
            let (_, recorded) = act();
            assert_eq!(recorded[1].key.pending_session, None);
        }
    }

    mod when_a_shell_key_is_recorded_three_times_with_notes {
        use super::*;

        fn act() -> (TestWorkspace, Recorded) {
            let (mut test, s1) = setup();
            record(&mut test, &s1, "shell", KEY, Some("quote broke"));
            record(&mut test, &s1, "shell", KEY, None);
            let third = record(&mut test, &s1, "shell", KEY, Some("again"));
            (test, third)
        }

        #[test]
        fn then_the_third_makes_it_due() {
            assert!(act().1.due.is_some());
        }

        #[test]
        fn then_the_due_key_has_its_count_and_threshold() {
            let due = act().1.due.unwrap();
            assert_eq!((due.count, due.threshold), (3, 3));
        }

        #[test]
        fn then_the_due_key_lists_each_occurrences_note() {
            let due = act().1.due.unwrap();
            assert_eq!(due.notes, ["quote broke", "again"]);
        }

        #[test]
        fn then_the_due_key_is_settled_under_the_default_surface_policy() {
            let due = act().1.due.unwrap();
            assert_eq!(due.policy.mode.as_str(), "surface");
        }

        #[test]
        fn then_the_due_key_gives_the_settle_command_the_policy_allows() {
            let due = act().1.due.unwrap();
            assert_eq!(
                due.settle,
                format!(
                    "orcnotes friction settle {KEY} --outcome surfaced --note <text> --session s1"
                )
            );
        }

        #[test]
        fn then_it_is_pending_in_s1() {
            let recorded = act().1;
            assert_eq!(recorded.key.pending_session.as_deref(), Some("s1"));
        }
    }

    mod when_a_fourth_occurrence_is_recorded_while_it_is_pending {
        use super::*;

        fn act() -> Recorded {
            let (mut test, s1) = setup();
            for _ in 0..3 {
                record(&mut test, &s1, "shell", KEY, None);
            }
            // The key holds s1's writes now, so the fourth comes from a
            // session it doesn't hold.
            let s2 = start_session(&mut test, "s2");
            ack_all(&mut test, "s2");
            record(&mut test, &s2, "shell", KEY, None)
        }

        #[test]
        fn then_it_raises_no_second_due() {
            assert!(act().due.is_none());
        }

        #[test]
        fn then_it_adds_to_the_count() {
            assert_eq!(act().key.count, 4);
        }

        #[test]
        fn then_it_stays_pending_in_s1() {
            assert_eq!(act().key.pending_session.as_deref(), Some("s1"));
        }
    }

    mod when_an_occurrence_is_recorded {
        use super::*;

        #[test]
        fn then_it_is_counted_as_a_write_of_s1() {
            let (mut test, s1) = setup();
            let before = write_count(&mut test, &s1);

            record(&mut test, &s1, "error", "error:cargo-lock", None);

            assert_eq!(write_count(&mut test, &s1), before + 1);
        }
    }

    mod when_an_unknown_kind_is_recorded {
        use super::*;

        fn act() -> (Error, (i64, i64)) {
            let (mut test, s1) = setup();
            let error = record_err(&mut test, &s1, "teleport", "x", None);
            (error, friction_rows(&mut test))
        }

        #[test]
        fn then_it_is_refused_as_friction_kind_unknown() {
            assert_eq!(act().0.code, ErrorCode::FrictionKindUnknown);
        }

        #[test]
        fn then_the_refusal_lists_the_six_kinds() {
            let details = act().0.details.unwrap();
            assert_eq!(
                details["kinds"],
                serde_json::json!([
                    "error",
                    "slow-command",
                    "ignored-warning",
                    "shell",
                    "process-gap",
                    "tool-gap"
                ])
            );
        }

        #[test]
        fn then_no_key_or_occurrence_is_written() {
            assert_eq!(act().1, (0, 0));
        }
    }

    mod when_an_existing_key_is_recorded_with_another_kind {
        use super::*;

        fn act() -> (Error, (i64, i64)) {
            let (mut test, s1) = setup();
            record(&mut test, &s1, "shell", KEY, None);
            let error = record_err(&mut test, &s1, "error", KEY, None);
            (error, friction_rows(&mut test))
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().0.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_refusal_names_the_stored_kind() {
            assert!(act().0.message.contains("'shell'"), "{}", act().0.message);
        }

        #[test]
        fn then_no_occurrence_is_added() {
            assert_eq!(act().1, (1, 1));
        }
    }
}

mod given_a_shell_key_recorded_twice_in_s1_and_the_session_s2 {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let mut test = TestWorkspace::new();
        let s1 = start_session(&mut test, "s1");
        ack_all(&mut test, "s1");
        record(&mut test, &s1, "shell", KEY, None);
        record(&mut test, &s1, "shell", KEY, None);
        let s2 = start_session(&mut test, "s2");
        ack_all(&mut test, "s2");
        (test, s2)
    }

    mod when_s2_records_it_once {
        use super::*;

        fn act() -> Recorded {
            let (mut test, s2) = setup();
            record(&mut test, &s2, "shell", KEY, None)
        }

        #[test]
        fn then_the_count_runs_across_both_sessions() {
            assert_eq!(act().key.count, 3);
        }

        #[test]
        fn then_it_becomes_pending_in_s2_the_acting_session() {
            assert_eq!(act().key.pending_session.as_deref(), Some("s2"));
        }
    }
}

mod given_a_friction_key {
    use super::*;

    #[test]
    fn when_it_has_lowercase_letters_digits_and_punctuation_then_it_is_accepted() {
        assert!(FrictionKey::new("shell:quote-in/log.text2").is_ok());
    }

    #[test]
    fn when_it_is_empty_then_it_is_refused_as_invalid_input() {
        assert_eq!(code(FrictionKey::new("")), ErrorCode::InvalidInput);
    }

    #[test]
    fn when_it_is_121_characters_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            code(FrictionKey::new(&"a".repeat(121))),
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_it_is_120_characters_then_it_is_accepted() {
        assert!(FrictionKey::new(&"a".repeat(120)).is_ok());
    }

    #[test]
    fn when_it_holds_an_uppercase_letter_then_it_is_refused_as_invalid_input() {
        assert_eq!(code(FrictionKey::new("Shell")), ErrorCode::InvalidInput);
    }

    #[test]
    fn when_it_holds_a_space_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            code(FrictionKey::new("shell quote")),
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_it_starts_with_punctuation_then_it_is_refused_as_invalid_input() {
        assert_eq!(code(FrictionKey::new("-shell")), ErrorCode::InvalidInput);
    }

    #[test]
    fn when_it_starts_with_a_digit_then_it_is_accepted() {
        assert!(FrictionKey::new("2fa:prompt").is_ok());
    }
}

mod given_a_friction_kind_name {
    use super::*;

    #[test]
    fn when_it_is_slow_command_then_it_parses_as_that_kind() {
        assert_eq!(
            "slow-command".parse::<FrictionKind>().unwrap(),
            FrictionKind::SlowCommand
        );
    }

    #[test]
    fn when_it_is_unknown_then_it_is_refused_as_friction_kind_unknown() {
        assert_eq!(
            code("teleport".parse::<FrictionKind>()),
            ErrorCode::FrictionKindUnknown
        );
    }
}

/// Records one occurrence of `kind` under `key` in `session` as a session
/// write, as `friction add` does, requiring success.
fn record(
    test: &mut TestWorkspace,
    session: &Session,
    kind: &str,
    key: &str,
    note: Option<&str>,
) -> Recorded {
    let workspace = test.workspace.clone();
    test.write(|tx| {
        let recorded = session_work::session_write(
            tx,
            &workspace,
            session,
            &orcnotes_core::session_work::WriteOptions::default(),
            || add(tx, &workspace, session, kind, key, note),
        )?
        .value;
        Ok(recorded)
    })
}

/// [`record`] for an occurrence that must be refused.
fn record_err(
    test: &mut TestWorkspace,
    session: &Session,
    kind: &str,
    key: &str,
    note: Option<&str>,
) -> Error {
    let workspace = test.workspace.clone();
    test.write_err(|tx| {
        session_work::session_write(
            tx,
            &workspace,
            session,
            &orcnotes_core::session_work::WriteOptions::default(),
            || add(tx, &workspace, session, kind, key, note),
        )
    })
}

fn add(
    tx: &rusqlite::Transaction<'_>,
    workspace: &orcnotes_core::workspace::Workspace,
    session: &Session,
    kind: &str,
    key: &str,
    note: Option<&str>,
) -> orcnotes_core::Result<Recorded> {
    let kind: FrictionKind = kind.parse()?;
    let key = FrictionKey::new(key)?;
    let note = note.map(|note| Reason::new(note, "note")).transpose()?;
    friction::add(tx, workspace, session, kind, &key, note.as_ref())
}

/// The number of friction keys and occurrences in the database.
fn friction_rows(test: &mut TestWorkspace) -> (i64, i64) {
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT (SELECT COUNT(*) FROM friction_keys), (SELECT COUNT(*) FROM friction_occurrences)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    })
}

fn write_count(test: &mut TestWorkspace, session: &Session) -> i64 {
    test.read(|tx| Ok(orcnotes_core::session::get(tx, session.id)?.write_count))
}

fn code<T: std::fmt::Debug>(result: orcnotes_core::Result<T>) -> ErrorCode {
    result.unwrap_err().code
}
