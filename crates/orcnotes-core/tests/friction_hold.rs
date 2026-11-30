//! A friction key pending in a session holds that session's writes and its
//! close with `FRICTION_PENDING`, after `INSTRUCTIONS_PENDING` and before
//! `ENTRIES_OVERDUE`; `friction settle` and `instructions ack` pass it, and
//! another session isn't held (spec FR-024, FR-040, FR-042, FR-043, AC-023,
//! AC-040; ADR 0006).

mod support;

use orcnotes_core::entry::{self, NewEntry};
use orcnotes_core::friction::Outcome;
use orcnotes_core::instruction::{self, Moment};
use orcnotes_core::session::Session;
use orcnotes_core::types::{Reason, StalenessRule};
use orcnotes_core::workflow::{self, StatusChange};
use orcnotes_core::{Error, ErrorCode, clock, session_work};
use support::{
    TestWorkspace, ack_all, add_entry, close_session, friction_tables, record_friction,
    settle_friction, start_session,
};

const KEY: &str = "shell:quote-in-log-text";
const DAY: i64 = 86_400;

mod given_a_shell_key_pending_in_s1 {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = with_s1();
        make_pending(&mut test, &s1);
        (test, s1)
    }

    mod when_s1_adds_an_entry {
        use super::*;

        fn act() -> (Error, i64, (i64, i64)) {
            let (mut test, s1) = setup();
            let count_before = write_count(&mut test, &s1);
            let error = add_entry_err(&mut test, &s1);
            let entries = entry_count(&mut test);
            (error, entries, (count_before, write_count(&mut test, &s1)))
        }

        #[test]
        fn then_it_is_refused_as_friction_pending() {
            assert_eq!(act().0.code, ErrorCode::FrictionPending);
        }

        #[test]
        fn then_the_details_list_the_key_with_its_policy() {
            let details = act().0.details.unwrap();
            assert_eq!(
                (
                    details["friction"][0]["key"].as_str(),
                    details["friction"][0]["policy"]["mode"].as_str()
                ),
                (Some(KEY), Some("surface"))
            );
        }

        #[test]
        fn then_the_message_gives_the_settle_command_the_policy_allows() {
            let message = act().0.message;
            assert!(
                message.contains(&format!(
                    "`orcnotes friction settle {KEY} --outcome surfaced --note <text> --session s1`"
                )),
                "{message}"
            );
        }

        #[test]
        fn then_no_entry_is_written() {
            assert_eq!(act().1, 0);
        }

        #[test]
        fn then_the_write_isnt_counted() {
            let (_, _, (before, after)) = act();
            assert_eq!(after, before);
        }
    }

    #[test]
    fn when_s2_adds_an_entry_then_it_succeeds() {
        let (mut test, _) = setup();
        let s2 = start_session(&mut test, "s2");
        ack_all(&mut test, "s2");

        assert_eq!(add_entry_written(&mut test, &s2), Ok(()));
    }

    mod when_s1_records_another_occurrence {
        use super::*;

        fn act() -> (Error, [i64; 6], [i64; 6]) {
            let (mut test, s1) = setup();
            let before = friction_tables(&mut test);
            let workspace = test.workspace.clone();
            let error = test.write_err(|tx| {
                let key = orcnotes_core::friction::FrictionKey::new("tool-gap:no-flag")?;
                session_work::session_write(
                    tx,
                    &workspace,
                    &s1,
                    &orcnotes_core::session_work::WriteOptions::default(),
                    || {
                        orcnotes_core::friction::add(
                            tx,
                            &workspace,
                            &s1,
                            orcnotes_core::friction::FrictionKind::ToolGap,
                            &key,
                            None,
                        )
                    },
                )
            });
            (error, before, friction_tables(&mut test))
        }

        #[test]
        fn then_it_is_refused_as_friction_pending_as_adr_0006_holds_it() {
            assert_eq!(act().0.code, ErrorCode::FrictionPending);
        }

        #[test]
        fn then_no_occurrence_is_recorded() {
            let (_, before, after) = act();
            assert_eq!(after, before);
        }
    }

    #[test]
    fn when_s1_settles_it_then_s1_can_add_an_entry_again() {
        let (mut test, s1) = setup();
        settle_friction(&mut test, &s1, KEY, &surfaced()).unwrap();

        assert_eq!(add_entry_written(&mut test, &s1), Ok(()));
    }

    #[test]
    fn when_s1_closes_then_it_is_refused_as_friction_pending() {
        let (mut test, _) = setup();

        let error = close_session(&mut test, "s1").unwrap_err();

        assert_eq!(error.code, ErrorCode::FrictionPending);
    }
}

mod given_a_shell_key_pending_in_s1_which_holds_an_unfinished_entry {
    use super::*;

    fn setup() -> TestWorkspace {
        let (mut test, s1) = with_s1();
        add_entry(&mut test, &s1, "unfinished", "work", "todo");
        make_pending(&mut test, &s1);
        test
    }

    #[test]
    fn when_s1_closes_then_it_is_refused_as_friction_pending_before_session_not_empty() {
        let mut test = setup();

        let error = close_session(&mut test, "s1").unwrap_err();

        assert_eq!(error.code, ErrorCode::FrictionPending);
    }
}

mod given_a_shell_key_and_a_start_instruction_pending_in_s1 {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = with_s1();
        make_pending(&mut test, &s1);
        let workspace = test.workspace.clone();
        test.write(|tx| instruction::make_pending(tx, &workspace, &s1, Moment::Start));
        (test, s1)
    }

    #[test]
    fn when_s1_adds_an_entry_then_it_is_refused_as_instructions_pending_first() {
        let (mut test, s1) = setup();

        assert_eq!(
            add_entry_err(&mut test, &s1).code,
            ErrorCode::InstructionsPending
        );
    }

    #[test]
    fn when_s1_settles_the_key_then_it_is_refused_as_instructions_pending() {
        let (mut test, s1) = setup();

        let error = settle_friction(&mut test, &s1, KEY, &surfaced()).unwrap_err();

        assert_eq!(error.code, ErrorCode::InstructionsPending);
    }

    #[test]
    fn when_s1_acknowledges_the_instruction_then_it_succeeds() {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();

        let acknowledged = test.write(|tx| {
            let pending = instruction::pending(tx, &s1)?;
            instruction::ack(tx, &workspace, &s1, &pending[0].instruction.id, None)
        });

        assert_eq!(acknowledged.session, "s1");
    }
}

mod given_a_shell_key_pending_in_s1_which_holds_an_overdue_entry {
    use super::*;

    /// `doing` checked within 1d; s1 holds e1 in `doing`, last changed two
    /// days ago, and the pending key.
    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = with_s1();
        let workspace = test.workspace.clone();
        test.write(|tx| {
            let change = StatusChange {
                check_within: Some(StalenessRule::from_secs(DAY)?),
                ..Default::default()
            };
            session_work::session_write(
                tx,
                &workspace,
                &s1,
                &orcnotes_core::session_work::WriteOptions::default(),
                || workflow::set_status(tx, &workspace, &s1, "work", "doing", change),
            )
        });
        add_entry(&mut test, &s1, "ship", "work", "doing");
        make_pending(&mut test, &s1);
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET updated_at = ?1, checked_at = ?1 WHERE number = 1",
                [clock::seconds_ago(2 * DAY)],
            )?;
            Ok(())
        });
        (test, s1)
    }

    #[test]
    fn when_s1_adds_an_entry_then_it_is_refused_as_friction_pending_before_entries_overdue() {
        let (mut test, s1) = setup();

        assert_eq!(
            add_entry_err(&mut test, &s1).code,
            ErrorCode::FrictionPending
        );
    }

    #[test]
    fn when_s1_settles_the_key_then_the_overdue_entry_doesnt_hold_it() {
        let (mut test, s1) = setup();

        let settled = settle_friction(&mut test, &s1, KEY, &surfaced()).unwrap();

        assert_eq!(settled.settlement.key, KEY);
    }
}

/// The baseline with the session s1, its start instructions acknowledged.
fn with_s1() -> (TestWorkspace, Session) {
    let mut test = TestWorkspace::new();
    let s1 = start_session(&mut test, "s1");
    ack_all(&mut test, "s1");
    (test, s1)
}

/// Records [`KEY`] three times in `session`, making it pending there.
fn make_pending(test: &mut TestWorkspace, session: &Session) {
    for _ in 0..3 {
        record_friction(test, session, "shell", KEY);
    }
}

/// Adds an entry in `session` as `entry add` does, a session write,
/// returning the refusal if any.
fn add_entry_written(test: &mut TestWorkspace, session: &Session) -> Result<(), Error> {
    let workspace = test.workspace.clone();
    test.test.store.write(|tx| {
        session_work::session_write(
            tx,
            &workspace,
            session,
            &orcnotes_core::session_work::WriteOptions::default(),
            || {
                let new = NewEntry {
                    title: "written".to_owned(),
                    workflow: "work".to_owned(),
                    status: "todo".to_owned(),
                    next_step: Some(support::next_step()),
                    ..Default::default()
                };
                entry::add(tx, &workspace, session, &new)
            },
        )
        .map(|_| ())
    })
}

/// [`add_entry_written`] for a write that must be refused.
fn add_entry_err(test: &mut TestWorkspace, session: &Session) -> Error {
    add_entry_written(test, session).unwrap_err()
}

fn surfaced() -> Outcome {
    Outcome::Surfaced {
        note: Reason::new("told the user", "note").unwrap(),
    }
}

fn entry_count(test: &mut TestWorkspace) -> i64 {
    test.read(|tx| Ok(tx.query_row("SELECT COUNT(*) FROM entries", [], |row| row.get(0))?))
}

fn write_count(test: &mut TestWorkspace, session: &Session) -> i64 {
    test.read(|tx| Ok(orcnotes_core::session::get(tx, session.id)?.write_count))
}
