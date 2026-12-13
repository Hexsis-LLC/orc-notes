//! A checkpoint with pending items holds its session's writes and close
//! with `CHECKPOINT_PENDING`, check 5 of ADR 0006, after pending
//! instructions and friction and before overdue entries; each pair of holds
//! refuses with the earlier code, and every exemption goes through in the
//! state it exists for (spec FR-037, FR-040, FR-042, FR-043, AC-034,
//! AC-040, AC-044).

mod support;

use orcnotes_core::checkpoint::{self, ItemId, Outcome, Settle};
use orcnotes_core::entry::{self, EntryEdit, NewEntry};
use orcnotes_core::friction::{FrictionKey, FrictionKind, Outcome as FrictionOutcome};
use orcnotes_core::session::Session;
use orcnotes_core::session_work::{self, WriteOptions};
use orcnotes_core::types::{Reason, StalenessRule};
use orcnotes_core::workflow::{self, StatusChange};
use orcnotes_core::{Error, ErrorCode, Result, clock, fog, instruction, log};
use support::{
    TestWorkspace, add_entry, close_session, log_write, next_step, record_friction,
    session_without_checkpoint, settle_checkpoints_by_sql, settle_friction,
};

use Hold::{Checkpoint, Friction, Instruction, Overdue};

const KEY: &str = "shell:quote-in-log-text";
const DAY: i64 = 86_400;

/// A state that holds a session's writes, in FR-042's order.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hold {
    Instruction,
    Friction,
    Checkpoint,
    Overdue,
}

mod given_each_hold_alone {
    use super::*;

    #[test]
    fn when_s1_adds_an_entry_then_each_refuses_with_its_own_code() {
        let codes: Vec<ErrorCode> = [Instruction, Friction, Checkpoint, Overdue]
            .into_iter()
            .map(|hold| {
                let (mut test, s1) = with(&[hold]);
                add_plain(&mut test, &s1).unwrap_err().code
            })
            .collect();

        assert_eq!(
            codes,
            vec![
                ErrorCode::InstructionsPending,
                ErrorCode::FrictionPending,
                ErrorCode::CheckpointPending,
                ErrorCode::EntriesOverdue,
            ]
        );
    }
}

mod given_each_pair_of_holds {
    use super::*;

    #[test]
    fn when_s1_adds_an_entry_then_each_pair_refuses_with_the_earlier_code() {
        let pairs = [
            (Instruction, Friction),
            (Instruction, Checkpoint),
            (Instruction, Overdue),
            (Friction, Checkpoint),
            (Friction, Overdue),
            (Checkpoint, Overdue),
        ];
        let refused: Vec<(Hold, Hold, ErrorCode)> = pairs
            .into_iter()
            .map(|(first, second)| {
                let (mut test, s1) = with(&[first, second]);
                (first, second, add_plain(&mut test, &s1).unwrap_err().code)
            })
            .collect();

        let expected: Vec<(Hold, Hold, ErrorCode)> = pairs
            .into_iter()
            .map(|(first, second)| (first, second, code_of(first)))
            .collect();
        assert_eq!(refused, expected);
    }
}

mod given_a_pending_checkpoint {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        with(&[Checkpoint])
    }

    mod when_s1_adds_an_entry {
        use super::*;

        fn act() -> (Error, (i64, i64), (i64, i64)) {
            let (mut test, s1) = setup();
            let before = counts(&mut test);
            let error = add_plain(&mut test, &s1).unwrap_err();
            (error, before, counts(&mut test))
        }

        #[test]
        fn then_it_is_refused_as_checkpoint_pending() {
            assert_eq!(act().0.code, ErrorCode::CheckpointPending);
        }

        #[test]
        fn then_the_details_list_each_pending_item_with_its_settle_command() {
            let details = act().0.details.unwrap();
            let friction = details["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["kind"] == "friction")
                .unwrap()
                .clone();
            assert_eq!(
                friction["settle"],
                format!(
                    "orcnotes checkpoint settle {} --outcome none --session s1",
                    friction["id"].as_str().unwrap()
                )
            );
        }

        #[test]
        fn then_nothing_is_written_or_counted() {
            let (_, before, after) = act();
            assert_eq!(after, before);
        }
    }

    #[test]
    fn when_s1_logs_a_line_naming_a_pending_items_entry_then_it_is_refused_as_checkpoint_pending() {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();

        let error = test.write_err(|tx| {
            session_work::session_write(tx, &workspace, &s1, &WriteOptions::default(), || {
                log::add(tx, &workspace, &s1, "e1 again", &["e1".to_owned()])
            })
        });

        assert_eq!(error.code, ErrorCode::CheckpointPending);
    }

    mod when_s1_edits_e1_the_subject_of_a_pending_item {
        use super::*;

        fn act() -> (i64, TestWorkspace) {
            let (mut test, s1) = setup();
            let version = edit(&mut test, &s1, "e1").unwrap();
            (version, test)
        }

        #[test]
        fn then_the_edit_succeeds() {
            assert!(act().0 > 1);
        }

        #[test]
        fn then_its_entry_not_updated_item_is_resolved_with_that_version() {
            let (version, mut test) = act();
            let item = item_about(&mut test, "e1");
            assert_eq!(
                (item.outcome, item.settled_by),
                (
                    Some(Outcome::Resolved),
                    Some(serde_json::json!({"entry": "e1", "version": version}))
                )
            );
        }
    }

    #[test]
    fn when_s1_edits_e2_which_no_item_is_about_then_it_is_refused_as_checkpoint_pending() {
        let (mut test, s1) = setup();

        assert_eq!(
            edit(&mut test, &s1, "e2").unwrap_err().code,
            ErrorCode::CheckpointPending
        );
    }

    #[test]
    fn when_s1_retitles_f1_the_subject_of_a_pending_item_then_it_succeeds() {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();

        let retitled = test.write(|tx| {
            session_work::session_write(tx, &workspace, &s1, &WriteOptions::on_fog("f1"), || {
                fog::edit(tx, &workspace, &s1, "Which database?", "f1")
            })
        });

        assert_eq!(retitled.value.title, "Which database?");
    }

    #[test]
    fn when_s1_records_friction_then_it_succeeds() {
        let (mut test, s1) = setup();

        let recorded = record_friction(&mut test, &s1, "shell", KEY);

        assert_eq!(recorded.key.count, 1);
    }

    #[test]
    fn when_checkpoint_run_runs_then_it_is_refused_as_checkpoint_pending() {
        let (mut test, s1) = setup();

        assert_eq!(
            run(&mut test, &s1).unwrap_err().code,
            ErrorCode::CheckpointPending
        );
    }

    #[test]
    fn when_s1_closes_then_it_is_refused_as_checkpoint_pending() {
        let (mut test, _) = setup();

        assert_eq!(
            close_session(&mut test, "s1").unwrap_err().code,
            ErrorCode::CheckpointPending
        );
    }
}

mod given_a_pending_checkpoint_and_an_overdue_entry {
    use super::*;

    #[test]
    fn when_s1_settles_the_friction_item_then_it_succeeds() {
        let (mut test, s1) = with(&[Checkpoint, Overdue]);

        assert_eq!(
            settle_question(&mut test, &s1),
            Ok(Some(Outcome::NoFriction))
        );
    }
}

mod given_a_pending_checkpoint_and_an_overdue_entry_no_item_is_about {
    use super::*;

    /// [`with`] no hold, then e2's next step cleared, as a migrated entry
    /// has none, a checkpoint opened, which raises a `next_step_missing`
    /// item for e2 that only a write settles, and e3 made overdue after it
    /// opened, so no item is about e3.
    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = with(&[]);
        let workspace = test.workspace.clone();
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET next_step = NULL, next_by = NULL WHERE number = 2",
                [],
            )?;
            Ok(())
        });
        test.write(|tx| checkpoint::run(tx, &workspace, &s1));
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET checked_at = ?1 WHERE number = 3",
                [clock::seconds_ago(2 * DAY)],
            )?;
            Ok(())
        });
        (test, s1)
    }

    #[test]
    fn when_s1_touches_the_overdue_entry_then_it_succeeds() {
        let (mut test, s1) = setup();

        let touched = touch(&mut test, &s1, "e3");

        assert_eq!(touched.map(|entry| entry.id), Ok("e3".to_owned()));
    }

    #[test]
    fn when_s1_gives_e2_a_next_step_after_touching_the_overdue_entry_then_it_succeeds() {
        let (mut test, s1) = setup();
        touch(&mut test, &s1, "e3").unwrap();
        let workspace = test.workspace.clone();

        let given = test.test.store.write(|tx| {
            session_work::session_write(tx, &workspace, &s1, &WriteOptions::resolving("e2"), || {
                entry::set_next_step(tx, &workspace, &s1, "e2", &next_step())
            })
            .map(|written| written.value.id)
        });

        assert_eq!(given.map_err(|error| error.code), Ok("e2".to_owned()));
    }

    #[test]
    fn when_s1_adds_an_entry_then_it_is_still_refused_as_checkpoint_pending() {
        let (mut test, s1) = setup();

        let refused = add_plain(&mut test, &s1).unwrap_err();

        assert_eq!(refused.code, ErrorCode::CheckpointPending);
    }
}

mod given_pending_friction_and_a_pending_checkpoint {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        with(&[Friction, Checkpoint])
    }

    #[test]
    fn when_s1_settles_the_friction_item_then_it_is_refused_as_friction_pending() {
        let (mut test, s1) = setup();

        assert_eq!(
            settle_question(&mut test, &s1).unwrap_err(),
            ErrorCode::FrictionPending
        );
    }

    #[test]
    fn when_s1_closes_then_it_is_refused_as_friction_pending() {
        let (mut test, _) = setup();

        assert_eq!(
            close_session(&mut test, "s1").unwrap_err().code,
            ErrorCode::FrictionPending
        );
    }
}

mod given_pending_friction {
    use super::*;

    #[test]
    fn when_s1_records_friction_then_it_is_refused_as_friction_pending() {
        let (mut test, s1) = with(&[Friction]);
        let workspace = test.workspace.clone();

        let error = test.write_err(|tx| {
            let key = FrictionKey::new("tool-gap:no-flag")?;
            session_work::session_write(
                tx,
                &workspace,
                &s1,
                &WriteOptions::skipping_checkpoint(),
                || {
                    orcnotes_core::friction::add(
                        tx,
                        &workspace,
                        &s1,
                        FrictionKind::ToolGap,
                        &key,
                        None,
                    )
                },
            )
        });

        assert_eq!(error.code, ErrorCode::FrictionPending);
    }

    #[test]
    fn when_checkpoint_run_runs_then_it_is_refused_as_friction_pending() {
        let (mut test, s1) = with(&[Friction]);

        assert_eq!(
            run(&mut test, &s1).unwrap_err().code,
            ErrorCode::FrictionPending
        );
    }
}

mod given_pending_friction_a_pending_checkpoint_and_an_overdue_entry {
    use super::*;

    #[test]
    fn when_s1_settles_the_friction_key_then_it_succeeds() {
        let (mut test, s1) = with(&[Friction, Checkpoint, Overdue]);
        let surfaced = FrictionOutcome::Surfaced {
            note: Reason::new("told the user", "note").unwrap(),
        };

        let settled = settle_friction(&mut test, &s1, KEY, &surfaced).unwrap();

        assert_eq!(settled.settlement.key, KEY);
    }
}

mod given_a_pending_instruction_and_a_pending_checkpoint {
    use super::*;

    #[test]
    fn when_s1_settles_the_friction_item_then_it_is_refused_as_instructions_pending() {
        let (mut test, s1) = with(&[Instruction, Checkpoint]);

        assert_eq!(
            settle_question(&mut test, &s1).unwrap_err(),
            ErrorCode::InstructionsPending
        );
    }

    #[test]
    fn when_checkpoint_run_runs_then_it_is_refused_as_instructions_pending() {
        let (mut test, s1) = with(&[Instruction]);

        assert_eq!(
            run(&mut test, &s1).unwrap_err().code,
            ErrorCode::InstructionsPending
        );
    }
}

mod given_every_hold_at_once {
    use super::*;

    #[test]
    fn when_s1_acknowledges_its_pending_instruction_then_it_succeeds() {
        let (mut test, s1) = with(&[Instruction, Friction, Checkpoint, Overdue]);
        let workspace = test.workspace.clone();

        let acknowledged = test.write(|tx| {
            let pending = instruction::pending(tx, &s1)?;
            instruction::ack(tx, &workspace, &s1, &pending[0].instruction.id, None)
        });

        assert_eq!(acknowledged.session, "s1");
    }
}

mod given_an_overdue_entry {
    use super::*;

    #[test]
    fn when_s1_gives_it_a_new_next_step_then_it_succeeds() {
        let (mut test, s1) = with(&[Overdue]);
        let workspace = test.workspace.clone();
        let step = orcnotes_core::next_step::NextStep::new("Finish it today.", "agent").unwrap();

        let written = test.write(|tx| {
            session_work::session_write(tx, &workspace, &s1, &WriteOptions::resolving("e3"), || {
                entry::set_next_step(tx, &workspace, &s1, "e3", &step)
            })
        });

        assert_eq!(written.value.id, "e3");
    }
}

/// s1, whose first checkpoint is settled, holds e1 and e2 in `todo` and e3
/// in `doing` (checked within a day), the open fog item f1, and a line
/// naming e1 written since e1 last changed; then each hold in `holds` is
/// made, in FR-042's order of making them possible: friction made pending,
/// a checkpoint opened (raising e1 as entry_not_updated, f1, the line, and
/// the friction question), e3 made overdue, and a start instruction made
/// pending by a resume.
fn with(holds: &[Hold]) -> (TestWorkspace, Session) {
    let (mut test, s1) = session_without_checkpoint("s1");
    let workspace = test.workspace.clone();
    test.write(|tx| {
        let change = StatusChange {
            check_within: Some(StalenessRule::from_secs(DAY)?),
            ..Default::default()
        };
        workflow::set_status(tx, &workspace, &s1, "work", "doing", change)
    });
    add_entry(&mut test, &s1, "first", "work", "todo");
    add_entry(&mut test, &s1, "second", "work", "todo");
    add_entry(&mut test, &s1, "third", "work", "doing");
    test.write(|tx| fog::add(tx, &workspace, &s1, "Which DB?", None));
    log_write(&mut test, &s1, "opens c1", &[]);
    settle_checkpoints_by_sql(&mut test, &s1, DAY);
    test.write(|tx| {
        tx.execute(
            "UPDATE entries SET checked_at = ?1, updated_at = ?1 WHERE number = 1",
            [clock::seconds_ago(60)],
        )?;
        Ok(())
    });
    log_write(&mut test, &s1, "Looked at e1", &["e1"]);
    if holds.contains(&Friction) {
        for _ in 0..3 {
            record_friction(&mut test, &s1, "shell", KEY);
        }
    }
    if holds.contains(&Checkpoint) {
        test.write(|tx| checkpoint::run(tx, &workspace, &s1));
    }
    if holds.contains(&Overdue) {
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET checked_at = ?1 WHERE number = 3",
                [clock::seconds_ago(2 * DAY)],
            )?;
            Ok(())
        });
    }
    if holds.contains(&Instruction) {
        test.write(|tx| orcnotes_core::session::resume(tx, &workspace, "s1", Some("claude-code")));
    }
    (test, s1)
}

fn code_of(hold: Hold) -> ErrorCode {
    match hold {
        Instruction => ErrorCode::InstructionsPending,
        Friction => ErrorCode::FrictionPending,
        Checkpoint => ErrorCode::CheckpointPending,
        Overdue => ErrorCode::EntriesOverdue,
    }
}

/// Adds an entry in `session` as `entry add` does, a session write with no
/// subject.
fn add_plain(test: &mut TestWorkspace, session: &Session) -> Result<()> {
    let workspace = test.workspace.clone();
    test.test.store.write(|tx| {
        session_work::session_write(tx, &workspace, session, &WriteOptions::default(), || {
            let new = NewEntry {
                title: "written".to_owned(),
                workflow: "work".to_owned(),
                status: "todo".to_owned(),
                next_step: Some(next_step()),
                ..Default::default()
            };
            entry::add(tx, &workspace, session, &new)
        })
        .map(|_| ())
    })
}

/// Appends to the body of `id` as `entry edit` does, returning its new
/// version.
fn edit(test: &mut TestWorkspace, session: &Session, id: &str) -> Result<i64> {
    let workspace = test.workspace.clone();
    test.test.store.write(|tx| {
        session_work::session_write(tx, &workspace, session, &WriteOptions::on_entry(id), || {
            entry::edit(
                tx,
                &workspace,
                session,
                id,
                &EntryEdit {
                    append: Some("an update".to_owned()),
                    ..Default::default()
                },
            )
        })
        .map(|written| written.value.version)
    })
}

/// Touches `id` in `session` as `entry touch` does, a write that resolves
/// it when it is overdue, returning the entry or the refusal's code.
fn touch(
    test: &mut TestWorkspace,
    session: &Session,
    id: &str,
) -> std::result::Result<entry::Entry, ErrorCode> {
    let workspace = test.workspace.clone();
    test.test
        .store
        .write(|tx| {
            session_work::session_write(
                tx,
                &workspace,
                session,
                &WriteOptions::resolving(id),
                || {
                    entry::touch(
                        tx,
                        &workspace,
                        session,
                        id,
                        &Reason::new("Still on it.", "note")?,
                    )
                },
            )
            .map(|written| written.value)
        })
        .map_err(|error| error.code)
}

/// Runs `checkpoint run` in `session`.
fn run(test: &mut TestWorkspace, session: &Session) -> Result<checkpoint::Checkpoint> {
    let workspace = test.workspace.clone();
    test.test
        .store
        .write(|tx| session_work::run_checkpoint(tx, &workspace, session))
}

/// Settles the open checkpoint's friction item as `none`, as `checkpoint
/// settle` does, returning its outcome or the refusal's code.
fn settle_question(
    test: &mut TestWorkspace,
    session: &Session,
) -> std::result::Result<Option<Outcome>, ErrorCode> {
    let workspace = test.workspace.clone();
    test.test
        .store
        .write(|tx| {
            let open = checkpoint::open_checkpoint(tx, session)?.unwrap();
            let question = open
                .items
                .iter()
                .find(|item| item.kind == checkpoint::ItemKind::Friction)
                .unwrap();
            let id = ItemId::parse(&question.id)?;
            session_work::settle_checkpoint(tx, &workspace, session, || {
                checkpoint::settle(
                    tx,
                    &workspace,
                    session,
                    &[id],
                    &Settle {
                        outcome: Outcome::NoFriction,
                        note: None,
                        follow_ups: None,
                    },
                )
            })
        })
        .map(|settled| settled.items[0].outcome)
        .map_err(|error| error.code)
}

/// The item of s1's open or latest checkpoint about `subject`.
fn item_about(test: &mut TestWorkspace, subject: &str) -> checkpoint::Item {
    let workspace = test.workspace.clone();
    test.read(|tx| {
        let s1 = orcnotes_core::session::find(tx, &workspace, "s1")?;
        let latest = checkpoint::list(tx, &s1)?.len() as i64;
        checkpoint::get(tx, &s1, latest)
    })
    .items
    .into_iter()
    .find(|item| item.subject.as_deref() == Some(subject))
    .unwrap()
}

/// The number of entries and s1's write count.
fn counts(test: &mut TestWorkspace) -> (i64, i64) {
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT (SELECT COUNT(*) FROM entries),
                    (SELECT write_count FROM sessions WHERE name = 's1')",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    })
}
