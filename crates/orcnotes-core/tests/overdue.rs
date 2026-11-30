//! An entry left in a status longer than its check-within rule is overdue:
//! listed by `entry list --overdue`, holding its session's writes until it is
//! moved or touched, and touched with a note that restarts its clock (spec
//! FR-039, FR-040, AC-046).

mod support;

use orcnotes_core::entry::{self, ListFilter};
use orcnotes_core::session::Session;
use orcnotes_core::staleness::{self, OverdueEntry};
use orcnotes_core::types::StalenessRule;
use orcnotes_core::workflow::{self, StatusChange};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{ErrorCode, clock};
use support::{TestWorkspace, add_done_entry, add_entry, reason, start_session};

const DAY: i64 = 86_400;

/// The baseline with `doing` of `work` checked within 1d; session s1 holds
/// e1 "ship" in `doing`, last changed two days ago, and e2 "other" in `todo`,
/// which has no rule; session s2 holds nothing.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    start_session(&mut test, "s2");
    let workspace = test.workspace.clone();
    test.write(|tx| {
        let change = StatusChange {
            check_within: Some(StalenessRule::from_secs(DAY)?),
            ..Default::default()
        };
        workflow::set_status(tx, &workspace, &session, "work", "doing", change)
    });
    add_entry(&mut test, &session, "ship", "work", "doing");
    add_entry(&mut test, &session, "other", "work", "todo");
    age(&mut test, 1, 2 * DAY);
    (test, workspace, session)
}

mod given_e1_in_doing_two_days_past_its_latest_version {
    use super::*;

    mod when_the_overdue_entries_are_listed {
        use super::*;

        fn act() -> Vec<OverdueEntry> {
            let (mut test, workspace, _) = setup();
            test.read(|tx| staleness::list_overdue(tx, &workspace, &ListFilter::default()))
        }

        #[test]
        fn then_e1_is_listed() {
            assert!(ids(&act()).contains(&"e1".to_owned()));
        }

        #[test]
        fn then_e2_in_a_status_without_a_rule_is_left_out() {
            assert!(!ids(&act()).contains(&"e2".to_owned()));
        }

        #[test]
        fn then_e1_is_overdue_by_about_a_day() {
            let overdue_by = act()[0].overdue_by;

            assert!((DAY..DAY + 600).contains(&overdue_by), "{overdue_by}");
        }

        #[test]
        fn then_e1_carries_the_rule_of_doing() {
            assert_eq!(act()[0].check_within.to_string(), "1d");
        }
    }

    #[test]
    fn when_the_overdue_entries_of_s2_are_listed_then_e1_is_left_out() {
        let (mut test, workspace, _) = setup();
        let filter = ListFilter {
            session: Some("s2".to_owned()),
            ..Default::default()
        };

        let listed = test.read(|tx| staleness::list_overdue(tx, &workspace, &filter));

        assert!(!ids(&listed).contains(&"e1".to_owned()));
    }

    mod when_a_write_in_s1_is_checked {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let (mut test, workspace, session) = setup();
            test.write_err(|tx| staleness::ensure_none_overdue(tx, &workspace, &session, None))
        }

        #[test]
        fn then_it_is_refused_as_entries_overdue() {
            assert_eq!(act().code, ErrorCode::EntriesOverdue);
        }

        #[test]
        fn then_the_refusal_lists_e1() {
            assert_eq!(act().details.unwrap()["entries"][0]["id"], "e1");
        }
    }

    #[test]
    fn when_a_write_that_resolves_e1_is_checked_then_it_isnt_held() {
        let (mut test, workspace, session) = setup();

        let checked = test.read(|tx| {
            Ok(staleness::ensure_none_overdue(
                tx,
                &workspace,
                &session,
                Some("e1"),
            ))
        });

        assert!(checked.is_ok());
    }

    #[test]
    fn when_a_write_to_e2_is_checked_then_it_is_refused_as_entries_overdue() {
        let (mut test, workspace, session) = setup();

        let error = test
            .write_err(|tx| staleness::ensure_none_overdue(tx, &workspace, &session, Some("e2")));

        assert_eq!(error.code, ErrorCode::EntriesOverdue);
    }

    #[test]
    fn when_a_write_in_s2_is_checked_then_it_isnt_held() {
        let (mut test, workspace, _) = setup();

        let checked = test.read(|tx| {
            let s2 = orcnotes_core::session::find(tx, &workspace, "s2")?;
            Ok(staleness::ensure_none_overdue(tx, &workspace, &s2, None))
        });

        assert!(checked.is_ok());
    }

    #[test]
    fn when_e1_is_moved_to_waiting_then_it_is_no_longer_overdue() {
        let (mut test, workspace, session) = setup();

        test.write(|tx| crate::support::set_status(tx, &workspace, &session, "e1", "waiting"));

        assert!(overdue_ids(&mut test, &workspace).is_empty());
    }

    #[test]
    fn when_e1_moves_to_a_status_that_also_has_a_rule_then_it_is_no_longer_overdue() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            let change = StatusChange {
                check_within: Some(StalenessRule::from_secs(DAY)?),
                ..Default::default()
            };
            workflow::set_status(tx, &workspace, &session, "work", "waiting", change)
        });

        test.write(|tx| crate::support::set_status(tx, &workspace, &session, "e1", "waiting"));

        assert!(overdue_ids(&mut test, &workspace).is_empty());
    }

    #[test]
    fn when_s2_renames_the_workflow_and_back_then_e1_is_still_overdue() {
        let (mut test, workspace, _) = setup();

        test.write(|tx| {
            let s2 = orcnotes_core::session::find(tx, &workspace, "s2")?;
            workflow::rename(tx, &workspace, &s2, "work", "work2")?;
            workflow::rename(tx, &workspace, &s2, "work2", "work")
        });

        assert!(overdue_ids(&mut test, &workspace).contains(&"e1".to_owned()));
    }

    #[test]
    fn when_s2_renames_the_status_and_back_then_e1_is_still_overdue() {
        let (mut test, workspace, _) = setup();

        test.write(|tx| {
            let s2 = orcnotes_core::session::find(tx, &workspace, "s2")?;
            workflow::rename_status(tx, &workspace, &s2, "work", "doing", "doing2")?;
            workflow::rename_status(tx, &workspace, &s2, "work", "doing2", "doing")
        });

        assert!(overdue_ids(&mut test, &workspace).contains(&"e1".to_owned()));
    }

    #[test]
    fn when_an_entry_of_s2_is_linked_as_related_to_e1_then_e1_is_still_overdue() {
        let (mut test, workspace, _) = setup();
        let s2 = test.read(|tx| orcnotes_core::session::find(tx, &workspace, "s2"));
        add_entry(&mut test, &s2, "theirs", "work", "todo");

        test.write(|tx| {
            orcnotes_core::link::link(
                tx,
                &workspace,
                &s2,
                "e3",
                orcnotes_core::link::LinkKind::RelatedTo,
                "e1",
            )
        });

        assert!(overdue_ids(&mut test, &workspace).contains(&"e1".to_owned()));
    }

    mod when_e1_is_touched_with_a_note {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace, session) = setup();
            test.write(|tx| entry::touch(tx, &workspace, &session, "e1", &reason("still going")));
            (test, workspace)
        }

        #[test]
        fn then_it_is_no_longer_overdue() {
            let (mut test, workspace) = act();

            assert!(overdue_ids(&mut test, &workspace).is_empty());
        }

        #[test]
        fn then_its_latest_version_names_the_changed_field_touched() {
            let (mut test, workspace) = act();

            let history = test.read(|tx| entry::history(tx, &workspace, "e1"));

            assert_eq!(history.last().unwrap().changed, ["touched"]);
        }

        #[test]
        fn then_its_latest_version_keeps_the_note_as_its_reason() {
            let (mut test, workspace) = act();

            let history = test.read(|tx| entry::history(tx, &workspace, "e1"));

            assert_eq!(
                history.last().unwrap().reason.as_deref(),
                Some("still going")
            );
        }
    }

    mod when_e1_is_touched_by_s2 {
        use super::*;

        /// The refusal, and e1's version before and after.
        fn act() -> (orcnotes_core::Error, i64, i64) {
            let (mut test, workspace, _) = setup();
            let before = test.read(|tx| entry::get(tx, &workspace, "e1")).version;
            let error = test.write_err(|tx| {
                let s2 = orcnotes_core::session::find(tx, &workspace, "s2")?;
                entry::touch(tx, &workspace, &s2, "e1", &reason("mine now"))
            });
            let after = test.read(|tx| entry::get(tx, &workspace, "e1")).version;
            (error, before, after)
        }

        #[test]
        fn then_it_is_refused_as_not_in_acting_session() {
            assert_eq!(act().0.code, ErrorCode::NotInActingSession);
        }

        #[test]
        fn then_no_version_is_written() {
            let (_, before, after) = act();

            assert_eq!(after, before);
        }
    }
}

mod given_e1_in_doing_twelve_hours_past_its_latest_version {
    use super::*;

    #[test]
    fn when_the_overdue_entries_are_listed_then_e1_is_left_out() {
        let (mut test, workspace, _) = setup();
        age(&mut test, 1, DAY / 2);

        assert!(!overdue_ids(&mut test, &workspace).contains(&"e1".to_owned()));
    }
}

mod given_a_finished_entry {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session, entry::Entry) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        let done = add_done_entry(&mut test, &session, "shipped", "work");
        (test, workspace, session, done)
    }

    mod when_it_is_touched {
        use super::*;

        fn act() -> (orcnotes_core::Error, i64, i64) {
            let (mut test, workspace, session, done) = setup();
            let error = test.write_err(|tx| {
                entry::touch(tx, &workspace, &session, &done.id, &reason("still done"))
            });
            let after = test.read(|tx| entry::get(tx, &workspace, &done.id));
            (error, done.version, after.version)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().0.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_no_version_is_written() {
            let (_, before, after) = act();

            assert_eq!(after, before);
        }
    }
}

/// Sets entry `number`'s latest change, and when it was last checked, to
/// `seconds` ago.
fn age(test: &mut TestWorkspace, number: i64, seconds: i64) {
    test.write(|tx| {
        tx.execute(
            "UPDATE entries SET updated_at = ?2, checked_at = ?2 WHERE number = ?1",
            rusqlite::params![number, clock::seconds_ago(seconds)],
        )?;
        Ok(())
    });
}

/// The IDs of the listed overdue entries.
fn ids(listed: &[OverdueEntry]) -> Vec<String> {
    listed.iter().map(|item| item.entry.id.clone()).collect()
}

/// The IDs of the workspace's overdue entries.
fn overdue_ids(test: &mut TestWorkspace, workspace: &Workspace) -> Vec<String> {
    let listed = test.read(|tx| staleness::list_overdue(tx, workspace, &ListFilter::default()));
    ids(&listed)
}
