//! A session holding 200 or more entries that finished more than 7 days ago
//! when a checkpoint opens has its writes held until fewer are left or the
//! agent keeps them, and then only 100 more bring the hold back; it comes
//! after every other hold, and holds none of their ways out (prune-old-work
//! FR-009, AC-009).

mod support;

use orcnotes_core::checkpoint;
use orcnotes_core::entry::{self, ChangeNotes, EntryEdit};
use orcnotes_core::finished::{self, LIMIT, MORE};
use orcnotes_core::session::Session;
use orcnotes_core::session_work::{self, WriteOptions};
use orcnotes_core::types::StalenessRule;
use orcnotes_core::workflow::{self, StatusChange};
use orcnotes_core::{Error, ErrorCode, Result, clock, log};
use support::{
    TestWorkspace, ack_all, add_entry, close_session, insert_entry, reason, record_friction,
    settle_checkpoints_by_sql, start_session,
};

const DAY: i64 = 86_400;
const MINUTE: i64 = 60;

/// Long enough ago to count, whatever the test's own time.
const OLD: i64 = 8 * DAY;

mod given_old_finished_entries_when_a_checkpoint_opens {
    use super::*;

    /// The code the next write of s1 is refused with, if any, once a
    /// checkpoint opened and settled over entries finished `ages` ago.
    fn next_write(ages: &[(i64, i64)]) -> Option<ErrorCode> {
        let (mut test, s1) = session();
        for (count, age) in ages {
            finished(&mut test, &s1, *count, *age);
        }
        pass_checkpoint(&mut test, &s1);
        write(&mut test, &s1).err().map(|error| error.code)
    }

    #[test]
    fn when_the_session_holds_199_then_it_writes() {
        assert_eq!(next_write(&[(199, OLD)]), None);
    }

    #[test]
    fn when_the_session_holds_200_then_its_writes_are_held() {
        assert_eq!(
            next_write(&[(200, OLD)]),
            Some(ErrorCode::FinishedEntriesPending)
        );
    }

    #[test]
    fn when_the_200th_finished_just_under_7_days_ago_then_it_writes() {
        assert_eq!(next_write(&[(199, OLD), (1, 7 * DAY - MINUTE)]), None);
    }

    #[test]
    fn when_the_200th_finished_just_over_7_days_ago_then_its_writes_are_held() {
        assert_eq!(
            next_write(&[(199, OLD), (1, 7 * DAY + MINUTE)]),
            Some(ErrorCode::FinishedEntriesPending)
        );
    }
}

#[test]
fn given_200_old_finished_entries_when_no_checkpoint_opened_then_the_session_writes() {
    let (mut test, s1) = session();
    finished(&mut test, &s1, LIMIT, OLD);

    assert!(write(&mut test, &s1).is_ok());
}

mod given_a_held_session {
    use super::*;

    #[test]
    fn when_a_write_is_refused_then_nothing_is_written() {
        let (mut test, s1) = held(LIMIT);
        let before = log_lines(&mut test);

        write(&mut test, &s1).unwrap_err();

        assert_eq!(log_lines(&mut test), before);
    }

    #[test]
    fn when_a_write_is_refused_then_the_details_give_the_count_and_the_limit() {
        let (mut test, s1) = held(LIMIT + 12);

        let details = write(&mut test, &s1).unwrap_err().details.unwrap();

        assert_eq!(
            (details["count"].as_i64(), details["limit"].as_i64()),
            (Some(212), Some(200))
        );
    }

    #[test]
    fn when_one_is_deleted_leaving_199_then_it_writes() {
        let (mut test, s1) = held(LIMIT);

        delete(&mut test, &s1, "e1").unwrap();

        assert!(write(&mut test, &s1).is_ok());
    }

    #[test]
    fn when_one_is_deleted_leaving_200_then_its_writes_are_still_held() {
        let (mut test, s1) = held(LIMIT + 1);

        delete(&mut test, &s1, "e1").unwrap();

        assert_eq!(
            code(write(&mut test, &s1)),
            ErrorCode::FinishedEntriesPending
        );
    }

    #[test]
    fn when_it_was_cleared_and_another_grows_old_then_it_writes_until_a_checkpoint_opens() {
        let (mut test, s1) = held(LIMIT);
        delete(&mut test, &s1, "e1").unwrap();
        finished(&mut test, &s1, 1, OLD);

        assert!(write(&mut test, &s1).is_ok());
    }

    #[test]
    fn when_it_closes_then_the_hold_isnt_in_the_way() {
        let (mut test, s1) = held(LIMIT);
        ack_all(&mut test, &s1.name);

        assert!(close_session(&mut test, &s1.name).is_ok());
    }

    #[test]
    fn when_a_checkpoint_runs_then_the_hold_isnt_in_the_way() {
        let (mut test, s1) = held(LIMIT);
        let workspace = test.workspace.clone();

        let run = test
            .test
            .store
            .write(|tx| session_work::run_checkpoint(tx, &workspace, &s1));

        assert!(run.is_ok());
    }
}

mod given_a_session_whose_old_entries_were_kept {
    use super::*;

    /// The next write of s1, once it kept 200, `more` more grew old, and a
    /// checkpoint opened.
    fn next_write(more: i64) -> Result<()> {
        let (mut test, s1) = held(LIMIT);
        keep(&mut test, &s1).unwrap();
        // The kept ones finished before what the keep covered; these after.
        age_all(&mut test, DAY);
        finished(&mut test, &s1, more, 7 * DAY + MINUTE);
        age_kept(&mut test, DAY);
        pass_checkpoint(&mut test, &s1);
        write(&mut test, &s1)
    }

    #[test]
    fn when_nothing_more_grows_old_then_the_session_writes() {
        assert!(next_write(0).is_ok());
    }

    #[test]
    fn when_99_more_grow_old_then_the_session_writes() {
        assert!(next_write(MORE - 1).is_ok());
    }

    #[test]
    fn when_100_more_grow_old_then_its_writes_are_held() {
        assert_eq!(code(next_write(MORE)), ErrorCode::FinishedEntriesPending);
    }
}

mod given_a_session_that_keeps_them {
    use super::*;

    fn act() -> TestWorkspace {
        let (mut test, s1) = held(LIMIT + 12);
        keep(&mut test, &s1).unwrap();
        test
    }

    #[test]
    fn then_the_log_says_how_many_and_why() {
        let text: String = act().read(|tx| {
            Ok(tx.query_row(
                "SELECT text FROM log_lines ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )?)
        });
        assert_eq!(
            text,
            "Kept 212 entries that finished more than 7 days ago: The audit reads them."
        );
    }

    #[test]
    fn then_every_entry_stays() {
        let left: i64 = act().read(|tx| {
            Ok(tx.query_row(
                "SELECT COUNT(*) FROM entries WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )?)
        });
        assert_eq!(left, 212);
    }
}

#[test]
fn given_a_session_with_no_hold_when_it_keeps_them_then_it_is_refused_as_no_change() {
    let (mut test, s1) = session();
    finished(&mut test, &s1, 3, OLD);

    assert_eq!(code(keep(&mut test, &s1)), ErrorCode::NoChange);
}

mod given_another_hold_beside_it {
    use super::*;

    #[test]
    fn when_an_instruction_is_pending_then_the_write_is_refused_over_it_first() {
        let (mut test, s1) = held(LIMIT);
        let workspace = test.workspace.clone();
        test.write(|tx| orcnotes_core::session::resume(tx, &workspace, "s1", Some("claude-code")));

        assert_eq!(code(write(&mut test, &s1)), ErrorCode::InstructionsPending);
    }

    #[test]
    fn when_friction_is_pending_then_the_write_is_refused_over_it_first() {
        let (mut test, s1) = session();
        finished(&mut test, &s1, LIMIT, OLD);
        for _ in 0..3 {
            record_friction(&mut test, &s1, "shell", "shell:quote");
        }
        pass_checkpoint(&mut test, &s1);

        assert_eq!(code(write(&mut test, &s1)), ErrorCode::FrictionPending);
    }

    #[test]
    fn when_a_checkpoint_is_open_then_the_write_is_refused_over_it_first() {
        let (mut test, s1) = held(LIMIT);
        open_checkpoint(&mut test, &s1);

        assert_eq!(code(write(&mut test, &s1)), ErrorCode::CheckpointPending);
    }

    #[test]
    fn when_an_open_checkpoints_item_is_about_an_entry_then_that_entry_is_written() {
        let (mut test, s1) = session();
        let open = add_entry(&mut test, &s1, "open", "work", "todo");
        finished(&mut test, &s1, LIMIT, OLD);
        pass_checkpoint(&mut test, &s1);
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET checked_at = ?1, updated_at = ?1 WHERE number = 1",
                [clock::seconds_ago(MINUTE)],
            )?;
            let workspace = test_workspace(tx)?;
            log::add(
                tx,
                &workspace,
                &s1,
                "Looked at it",
                std::slice::from_ref(&open.id),
            )
        });
        open_checkpoint(&mut test, &s1);
        let workspace = test.workspace.clone();

        let edited = test.test.store.write(|tx| {
            session_work::session_write(
                tx,
                &workspace,
                &s1,
                &WriteOptions::on_entry(&open.id),
                || {
                    let edit = EntryEdit {
                        title: Some("still open".to_owned()),
                        ..Default::default()
                    };
                    entry::edit(tx, &workspace, &s1, &open.id, &edit)
                },
            )
            .map(drop)
        });

        assert!(edited.is_ok(), "{edited:?}");
    }

    #[test]
    fn when_an_entry_is_overdue_then_the_write_that_finishes_it_goes_through() {
        let (mut test, s1) = session();
        let workspace = test.workspace.clone();
        test.write(|tx| {
            let change = StatusChange {
                check_within: Some(StalenessRule::from_secs(DAY)?),
                ..Default::default()
            };
            workflow::set_status(tx, &workspace, &s1, "work", "doing", change)
        });
        let late = add_entry(&mut test, &s1, "late", "work", "doing");
        finished(&mut test, &s1, LIMIT, OLD);
        pass_checkpoint(&mut test, &s1);
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET checked_at = ?1 WHERE number = 1",
                [clock::seconds_ago(2 * DAY)],
            )?;
            Ok(())
        });

        let resolved = test.test.store.write(|tx| {
            session_work::session_write(
                tx,
                &workspace,
                &s1,
                &WriteOptions::resolving(&late.id),
                || {
                    entry::set_status_with(
                        tx,
                        &workspace,
                        &s1,
                        &late.id,
                        "done",
                        ChangeNotes::default(),
                    )
                },
            )
            .map(drop)
        });

        assert!(resolved.is_ok(), "{resolved:?}");
    }
}

/// A workspace and its session s1, its first checkpoint settled.
fn session() -> (TestWorkspace, Session) {
    let mut test = TestWorkspace::new();
    let s1 = start_session(&mut test, "s1");
    ack_all_pending(&mut test);
    (test, s1)
}

/// [`session`] holding `count` old finished entries, with a checkpoint
/// opened over them and settled, so its writes are held.
fn held(count: i64) -> (TestWorkspace, Session) {
    let (mut test, s1) = session();
    finished(&mut test, &s1, count, OLD);
    pass_checkpoint(&mut test, &s1);
    (test, s1)
}

/// Acknowledges s1's start instructions.
fn ack_all_pending(test: &mut TestWorkspace) {
    let workspace = test.workspace.clone();
    test.write(|tx| {
        let s1 = orcnotes_core::session::find(tx, &workspace, "s1")?;
        for pending in orcnotes_core::instruction::pending(tx, &s1)? {
            orcnotes_core::instruction::ack(tx, &workspace, &s1, &pending.instruction.id, None)?;
        }
        Ok(())
    });
}

/// Adds `count` entries of `session` that finished `age` seconds ago.
fn finished(test: &mut TestWorkspace, session: &Session, count: i64, age: i64) {
    let workspace = test.workspace.clone();
    test.write(|tx| {
        for index in 0..count {
            let row = insert_entry(
                tx,
                &workspace,
                session,
                "work",
                "done",
                &format!("finished {index}"),
            )?;
            tx.execute(
                "UPDATE entry_versions SET written_at = ?2 WHERE entry_id = ?1",
                rusqlite::params![row, clock::seconds_ago(age)],
            )?;
        }
        Ok(())
    });
}

/// Makes what a keep covered `seconds` older, as time passing does.
fn age_kept(test: &mut TestWorkspace, seconds: i64) {
    test.write(|tx| {
        tx.execute(
            "UPDATE sync_state
                SET value = strftime('%Y-%m-%dT%H:%M:%fZ', value, ?1 || ' seconds')
              WHERE key LIKE 'finished_kept:%'",
            [format!("-{seconds}")],
        )?;
        Ok(())
    });
}

/// Makes every version `seconds` older.
fn age_all(test: &mut TestWorkspace, seconds: i64) {
    test.write(|tx| {
        tx.execute(
            "UPDATE entry_versions
                SET written_at = strftime('%Y-%m-%dT%H:%M:%fZ', written_at, ?1 || ' seconds')",
            [format!("-{seconds}")],
        )?;
        Ok(())
    });
}

fn open_checkpoint(test: &mut TestWorkspace, session: &Session) {
    let workspace = test.workspace.clone();
    test.write(|tx| checkpoint::run(tx, &workspace, session));
}

/// Opens a checkpoint and settles it.
fn pass_checkpoint(test: &mut TestWorkspace, session: &Session) {
    open_checkpoint(test, session);
    settle_checkpoints_by_sql(test, session, 0);
}

fn test_workspace(tx: &rusqlite::Connection) -> Result<orcnotes_core::workspace::Workspace> {
    Ok(orcnotes_core::workspace::list(tx)?.remove(0))
}

/// A plain write of `session`: a log line.
fn write(test: &mut TestWorkspace, session: &Session) -> Result<()> {
    let workspace = test.workspace.clone();
    test.test.store.write(|tx| {
        session_work::session_write(tx, &workspace, session, &WriteOptions::default(), || {
            log::add(tx, &workspace, session, "Carried on.", &[])
        })
        .map(drop)
    })
}

fn delete(test: &mut TestWorkspace, session: &Session, id: &str) -> Result<()> {
    let workspace = test.workspace.clone();
    test.test.store.write(|tx| {
        session_work::session_write(tx, &workspace, session, &WriteOptions::deleting(id), || {
            entry::delete(tx, &workspace, session, id, &reason("no longer needed"))
        })
        .map(drop)
    })
}

fn keep(test: &mut TestWorkspace, session: &Session) -> Result<()> {
    let workspace = test.workspace.clone();
    test.test.store.write(|tx| {
        session_work::session_write(
            tx,
            &workspace,
            session,
            &WriteOptions::keeping_finished(),
            || finished::keep(tx, &workspace, session, &reason("The audit reads them.")),
        )
        .map(drop)
    })
}

fn log_lines(test: &mut TestWorkspace) -> i64 {
    test.read(|tx| Ok(tx.query_row("SELECT COUNT(*) FROM log_lines", [], |r| r.get(0))?))
}

fn code<T: std::fmt::Debug>(result: std::result::Result<T, Error>) -> ErrorCode {
    result.unwrap_err().code
}
