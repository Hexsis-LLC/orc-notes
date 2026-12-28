//! A session idle longer than the workspace's idle-after rule, or 14 days
//! without one, is stale: marked in the session list, holding starting and
//! resuming other sessions until it is settled. An open one is closed or
//! kept with a reason; a closed one is kept or deleted (spec FR-029, FR-041,
//! AC-047; prune-old-work FR-010, FR-011, AC-009).

mod support;

use orcnotes_core::session;
use orcnotes_core::staleness::{self, StaleSession};
use orcnotes_core::sync::scope;
use orcnotes_core::types::StalenessRule;
use orcnotes_core::workspace::{self, Workspace};
use orcnotes_core::{ErrorCode, clock};
use support::{TestWorkspace, ack_all, reason, start_session};

const DAY: i64 = 86_400;

/// The baseline with the sessions `old` and `fresh`, an idle-after rule of
/// 3d, and `old` last active four days ago.
fn setup() -> (TestWorkspace, Workspace) {
    let mut test = TestWorkspace::new();
    start_session(&mut test, "old");
    start_session(&mut test, "fresh");
    let workspace = test.workspace.clone();
    test.write(|tx| workspace::set_idle_after(tx, &workspace, Some(three_days())));
    age_session(&mut test, "old", 4 * DAY);
    (test, workspace)
}

mod given_a_workspace_without_an_idle_after_rule {
    use super::*;

    #[test]
    fn when_a_rule_is_set_then_the_workspace_has_it() {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();

        let changed =
            test.write(|tx| workspace::set_idle_after(tx, &workspace, Some(three_days())));

        assert_eq!(changed.idle_after, Some(three_days()));
    }

    #[test]
    fn when_the_rule_is_cleared_then_it_is_refused_as_no_change() {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();

        let error = test.write_err(|tx| workspace::set_idle_after(tx, &workspace, None));

        assert_eq!(error.code, ErrorCode::NoChange);
    }

    /// Which sessions are stale when one, closed or not, was last active
    /// `idle` seconds ago.
    fn stale_after(idle: i64, closed: bool) -> Vec<String> {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "old");
        if closed {
            ack_all(&mut test, "old");
            support::close_session(&mut test, "old").unwrap();
        }
        age_session(&mut test, "old", idle);
        let workspace = test.workspace.clone();
        names(&test.read(|tx| staleness::stale_sessions(tx, &workspace, None)))
    }

    #[test]
    fn when_an_open_session_is_idle_just_under_14_days_then_it_isnt_stale() {
        assert!(stale_after(14 * DAY - 60, false).is_empty());
    }

    #[test]
    fn when_an_open_session_is_idle_just_over_14_days_then_it_is_stale() {
        assert_eq!(stale_after(14 * DAY + 60, false), ["old"]);
    }

    #[test]
    fn when_a_closed_session_is_idle_just_under_14_days_then_it_isnt_stale() {
        assert!(stale_after(14 * DAY - 60, true).is_empty());
    }

    #[test]
    fn when_a_closed_session_is_idle_just_over_14_days_then_it_is_stale() {
        assert_eq!(stale_after(14 * DAY + 60, true), ["old"]);
    }
}

mod given_a_rule_longer_than_the_default {
    use super::*;

    #[test]
    fn when_a_session_is_idle_past_the_default_only_then_it_isnt_stale() {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "old");
        let workspace = test.workspace.clone();
        let rule = StalenessRule::from_secs(30 * DAY).unwrap();
        test.write(|tx| workspace::set_idle_after(tx, &workspace, Some(rule)));
        age_session(&mut test, "old", 20 * DAY);

        let stale = test.read(|tx| staleness::stale_sessions(tx, &workspace, None));

        assert!(stale.is_empty());
    }
}

mod given_old_idle_past_a_three_day_rule {
    use super::*;

    #[test]
    fn when_the_same_rule_is_set_then_it_is_refused_as_no_change() {
        let (mut test, workspace) = setup();

        let error =
            test.write_err(|tx| workspace::set_idle_after(tx, &workspace, Some(three_days())));

        assert_eq!(error.code, ErrorCode::NoChange);
    }

    #[test]
    fn when_the_rule_is_cleared_then_the_workspace_has_no_rule() {
        let (mut test, workspace) = setup();

        let changed = test.write(|tx| workspace::set_idle_after(tx, &workspace, None));

        assert_eq!(changed.idle_after, None);
    }

    mod when_the_stale_sessions_are_listed {
        use super::*;

        fn act() -> Vec<StaleSession> {
            let (mut test, workspace) = setup();
            test.read(|tx| staleness::stale_sessions(tx, &workspace, None))
        }

        #[test]
        fn then_old_is_listed() {
            assert!(names(&act()).contains(&"old".to_owned()));
        }

        #[test]
        fn then_fresh_is_left_out() {
            assert!(!names(&act()).contains(&"fresh".to_owned()));
        }

        #[test]
        fn then_old_has_been_idle_for_about_four_days() {
            let idle_for = act()[0].idle_for;

            assert!((4 * DAY..4 * DAY + 600).contains(&idle_for), "{idle_for}");
        }
    }

    #[test]
    fn when_the_sessions_are_listed_then_only_old_is_marked_stale() {
        let (mut test, workspace) = setup();

        let listed = test.read(|tx| staleness::list_sessions(tx, &workspace, false));

        let stale: Vec<&str> = listed
            .iter()
            .filter(|item| item.stale)
            .map(|item| item.session.name.as_str())
            .collect();
        assert_eq!(stale, ["old"]);
    }

    mod when_a_new_session_starts {
        use super::*;

        fn act() -> (orcnotes_core::Error, TestWorkspace, Workspace) {
            let (mut test, workspace) = setup();
            let error = test.write_err(|tx| session::start(tx, &workspace, "new", "claude-code"));
            (error, test, workspace)
        }

        #[test]
        fn then_it_is_refused_as_stale_sessions() {
            assert_eq!(act().0.code, ErrorCode::StaleSessions);
        }

        #[test]
        fn then_the_refusal_lists_old() {
            let details = act().0.details.unwrap();

            assert_eq!(details["sessions"][0]["name"], "old");
        }

        #[test]
        fn then_the_session_isnt_created() {
            let (_, mut test, workspace) = act();

            let found = test.read(|tx| Ok(session::find(tx, &workspace, "new").is_ok()));

            assert!(!found);
        }
    }

    mod when_fresh_is_resumed {
        use super::*;

        fn act() -> (orcnotes_core::Error, i64, i64) {
            let (mut test, workspace) = setup();
            let before = event_count(&mut test, "fresh");
            let error =
                test.write_err(|tx| session::resume(tx, &workspace, "fresh", Some("claude-code")));
            (error, before, event_count(&mut test, "fresh"))
        }

        #[test]
        fn then_it_is_refused_as_stale_sessions() {
            assert_eq!(act().0.code, ErrorCode::StaleSessions);
        }

        #[test]
        fn then_fresh_records_no_event() {
            let (_, before, after) = act();

            assert_eq!(after, before);
        }
    }

    #[test]
    fn when_old_itself_is_resumed_then_it_resumes() {
        let (mut test, workspace) = setup();

        let (resumed, _) =
            test.write(|tx| session::resume(tx, &workspace, "old", Some("claude-code")));

        assert_eq!(resumed.name, "old");
    }

    mod when_old_is_kept_with_a_reason {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace) = setup();
            test.write(|tx| session::keep(tx, &workspace, "old", &reason("parked for review")));
            (test, workspace)
        }

        #[test]
        fn then_old_is_no_longer_stale() {
            let (mut test, workspace) = act();

            let stale = test.read(|tx| staleness::stale_sessions(tx, &workspace, None));

            assert!(stale.is_empty());
        }

        #[test]
        fn then_old_records_a_kept_event_with_the_reason() {
            let (mut test, workspace) = act();

            let events = test.read(|tx| {
                let old = session::find(tx, &workspace, "old")?;
                session::recent_events(tx, &old, 1)
            });

            assert_eq!(
                (events[0].kind, events[0].reason.as_deref()),
                (session::EventKind::Kept, Some("parked for review"))
            );
        }

        #[test]
        fn then_a_new_session_starts() {
            let (mut test, workspace) = act();

            let started = test.write(|tx| session::start(tx, &workspace, "new", "claude-code"));

            assert_eq!(started.name, "new");
        }

        #[test]
        fn then_olds_write_count_is_unchanged() {
            let (mut test, workspace) = act();

            let old = test.read(|tx| session::find(tx, &workspace, "old"));

            assert_eq!(old.write_count, 0);
        }
    }

    #[test]
    fn when_old_was_kept_four_days_ago_then_it_is_still_stale() {
        let (mut test, workspace) = setup();
        test.write(|tx| session::keep(tx, &workspace, "old", &reason("parked")));
        test.write(|tx| {
            tx.execute(
                "UPDATE session_events SET at = ?1 WHERE kind = 'kept'",
                [clock::seconds_ago(4 * DAY)],
            )?;
            Ok(())
        });

        let stale = test.read(|tx| staleness::stale_sessions(tx, &workspace, None));

        assert!(names(&stale).contains(&"old".to_owned()));
    }

    #[test]
    fn when_the_rule_is_cleared_after_a_keep_then_the_keep_still_counts() {
        let (mut test, workspace) = setup();
        age_session(&mut test, "old", 20 * DAY);
        test.write(|tx| session::keep(tx, &workspace, "old", &reason("parked")));
        test.write(|tx| workspace::set_idle_after(tx, &workspace, None));

        let stale = test.read(|tx| staleness::stale_sessions(tx, &workspace, None));

        assert!(stale.is_empty());
    }

    #[test]
    fn when_fresh_is_kept_then_it_is_refused_as_no_change() {
        let (mut test, workspace) = setup();

        let error = test.write_err(|tx| session::keep(tx, &workspace, "fresh", &reason("why")));

        assert_eq!(error.code, ErrorCode::NoChange);
    }
}

mod given_a_closed_session_idle_past_the_rule {
    use super::*;

    /// `finished`, closed four days ago under a rule of 3d.
    fn setup() -> (TestWorkspace, Workspace) {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "finished");
        ack_all(&mut test, "finished");
        let workspace = test.workspace.clone();
        support::close_session(&mut test, "finished").unwrap();
        test.write(|tx| workspace::set_idle_after(tx, &workspace, Some(three_days())));
        age_session(&mut test, "finished", 4 * DAY);
        (test, workspace)
    }

    fn stale(test: &mut TestWorkspace, workspace: &Workspace) -> Vec<String> {
        names(&test.read(|tx| staleness::stale_sessions(tx, workspace, None)))
    }

    #[test]
    fn when_a_new_session_starts_then_it_is_refused_as_stale_sessions() {
        let (mut test, workspace) = setup();

        let error = test.write_err(|tx| session::start(tx, &workspace, "new", "claude-code"));

        assert_eq!(error.code, ErrorCode::StaleSessions);
    }

    #[test]
    fn when_it_is_deleted_then_it_isnt_stale() {
        let (mut test, workspace) = setup();

        test.write(|tx| {
            session::delete(
                tx,
                &workspace,
                "finished",
                &reason("obsolete"),
                Some(&support::words("Yes, delete it.")),
            )
        });

        assert!(stale(&mut test, &workspace).is_empty());
    }

    /// Its last activity is as old as before, so without the restore it
    /// would be stale at once.
    #[test]
    fn when_it_was_just_restored_then_it_isnt_stale() {
        let (mut test, workspace) = setup();
        test.write(|tx| {
            session::delete(
                tx,
                &workspace,
                "finished",
                &reason("obsolete"),
                Some(&support::words("Yes, delete it.")),
            )
        });

        test.write(|tx| session::restore(tx, &workspace, "finished", None, &reason("needed")));

        assert!(stale(&mut test, &workspace).is_empty());
    }

    mod when_it_is_kept {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace) = setup();
            test.write(|tx| session::keep(tx, &workspace, "finished", &reason("for the audit")));
            (test, workspace)
        }

        #[test]
        fn then_it_isnt_stale() {
            let (mut test, workspace) = act();
            assert!(stale(&mut test, &workspace).is_empty());
        }

        #[test]
        fn then_it_stays_closed() {
            let (mut test, workspace) = act();
            let kept = test.read(|tx| session::find(tx, &workspace, "finished"));
            assert_eq!(kept.state, session::SessionState::Closed);
        }

        #[test]
        fn then_it_isnt_stale_a_year_later() {
            let (mut test, workspace) = act();
            age_session(&mut test, "finished", 365 * DAY);
            assert!(stale(&mut test, &workspace).is_empty());
        }

        #[test]
        fn then_the_session_list_gives_the_reason() {
            let (mut test, workspace) = act();
            let listed = test.read(|tx| staleness::list_sessions(tx, &workspace, true));
            assert_eq!(listed[0].kept.as_deref(), Some("for the audit"));
        }

        /// Kept only here: another machine would refuse an event about a
        /// closed session, so none is recorded for it to meet.
        #[test]
        fn then_no_event_is_recorded() {
            let (mut test, workspace) = act();
            let events = test.read(|tx| {
                let session = session::find(tx, &workspace, "finished")?;
                session::recent_events(tx, &session, 1)
            });
            assert_eq!(events[0].kind, session::EventKind::Closed);
        }

        #[test]
        fn then_keeping_it_again_is_refused_as_no_change() {
            let (mut test, workspace) = act();
            let error = test
                .write_err(|tx| session::keep(tx, &workspace, "finished", &reason("once more")));
            assert_eq!(error.code, ErrorCode::NoChange);
        }

        #[test]
        fn then_deleted_and_restored_it_isnt_stale_past_the_rule() {
            let (mut test, workspace) = act();
            days_ago(5, || {
                test.write(|tx| {
                    let words = support::words("Yes, delete it.");
                    session::delete(tx, &workspace, "finished", &reason("old"), Some(&words))
                });
                test.write(|tx| {
                    session::restore(tx, &workspace, "finished", None, &reason("needed"))
                });
            });
            assert!(stale(&mut test, &workspace).is_empty());
        }

        #[test]
        fn then_reopened_and_closed_it_is_stale_past_the_rule_again() {
            let (mut test, workspace) = act();
            test.write(|tx| session::reopen(tx, &workspace, "finished", &reason("more to do")));
            ack_all(&mut test, "finished");
            support::close_session(&mut test, "finished").unwrap();
            age_session(&mut test, "finished", 4 * DAY);
            assert_eq!(stale(&mut test, &workspace), ["finished"]);
        }
    }
}

/// Without a rule, a keep is recorded nowhere but on this machine: an older
/// machine has no default, so it would find nothing to keep and stop its
/// copy (review round 1 of #373, H1).
mod given_an_open_session_idle_past_the_default {
    use super::*;

    /// `old`, last active 60 days ago, with no rule.
    fn setup() -> (TestWorkspace, Workspace) {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "old");
        ack_all(&mut test, "old");
        age_session(&mut test, "old", 60 * DAY);
        let workspace = test.workspace.clone();
        (test, workspace)
    }

    /// Keeps `old` as someone did `days` ago.
    fn keep(test: &mut TestWorkspace, workspace: &Workspace, days: i64) {
        days_ago(days, || {
            test.write(|tx| session::keep(tx, workspace, "old", &reason("in use")));
        });
    }

    fn set_rule(test: &mut TestWorkspace, workspace: &Workspace) {
        test.write(|tx| workspace::set_idle_after(tx, workspace, Some(three_days())));
    }

    fn stale(test: &mut TestWorkspace, workspace: &Workspace) -> Vec<String> {
        names(&test.read(|tx| staleness::stale_sessions(tx, workspace, None)))
    }

    fn listed_reason(test: &mut TestWorkspace, workspace: &Workspace) -> Option<String> {
        let mut listed = test.read(|tx| staleness::list_sessions(tx, workspace, true));
        listed.remove(0).kept
    }

    fn last_event(test: &mut TestWorkspace, workspace: &Workspace) -> session::EventKind {
        let events = test.read(|tx| {
            let old = session::find(tx, workspace, "old")?;
            session::recent_events(tx, &old, 1)
        });
        events[0].kind
    }

    mod when_it_is_kept {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace) = setup();
            keep(&mut test, &workspace, 0);
            (test, workspace)
        }

        #[test]
        fn then_a_new_session_starts() {
            let (mut test, workspace) = act();
            let started = test.write(|tx| session::start(tx, &workspace, "new", "claude-code"));
            assert_eq!(started.name, "new");
        }

        #[test]
        fn then_no_event_is_recorded() {
            let (mut test, workspace) = act();
            assert_eq!(
                last_event(&mut test, &workspace),
                session::EventKind::Started
            );
        }

        #[test]
        fn then_the_session_list_gives_the_reason() {
            let (mut test, workspace) = act();
            assert_eq!(
                listed_reason(&mut test, &workspace).as_deref(),
                Some("in use")
            );
        }
    }

    #[test]
    fn when_it_is_written_to_after_a_keep_then_the_session_list_gives_no_reason() {
        let (mut test, workspace) = setup();
        keep(&mut test, &workspace, 1);
        test.write(|tx| {
            let old = session::find(tx, &workspace, "old")?;
            session::record_write(tx, old.id)
        });
        assert_eq!(listed_reason(&mut test, &workspace), None);
    }

    #[test]
    fn when_it_was_kept_13_days_ago_then_it_isnt_stale() {
        let (mut test, workspace) = setup();
        keep(&mut test, &workspace, 13);
        assert!(stale(&mut test, &workspace).is_empty());
    }

    #[test]
    fn when_it_was_kept_15_days_ago_then_it_is_stale_again() {
        let (mut test, workspace) = setup();
        keep(&mut test, &workspace, 15);
        assert_eq!(stale(&mut test, &workspace), ["old"]);
    }

    /// The keep was of the open session, so it doesn't keep the closed one
    /// for good.
    #[test]
    fn when_it_was_kept_and_then_closed_15_days_ago_then_it_is_stale_again() {
        let (mut test, workspace) = setup();
        keep(&mut test, &workspace, 30);
        days_ago(15, || support::close_session(&mut test, "old").unwrap());
        assert_eq!(stale(&mut test, &workspace), ["old"]);
    }

    /// Release 0.6.0 judges a session's start again as it replays it. It
    /// doesn't know of the keep, so it would refuse the start and stop its
    /// copy, unless the start waits here for a keep that is recorded.
    #[test]
    fn when_a_3d_rule_is_set_after_the_keep_then_it_is_stale_under_the_rule() {
        let (mut test, workspace) = setup();
        keep(&mut test, &workspace, 0);
        set_rule(&mut test, &workspace);
        assert_eq!(stale(&mut test, &workspace), ["old"]);
    }

    mod when_it_is_kept_again_under_a_rule_set_since {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace) = setup();
            keep(&mut test, &workspace, 4);
            set_rule(&mut test, &workspace);
            keep(&mut test, &workspace, 0);
            (test, workspace)
        }

        #[test]
        fn then_a_kept_event_is_recorded() {
            let (mut test, workspace) = act();
            assert_eq!(last_event(&mut test, &workspace), session::EventKind::Kept);
        }

        #[test]
        fn then_the_earlier_reason_isnt_listed_once_the_rule_is_cleared() {
            let (mut test, workspace) = act();
            test.write(|tx| workspace::set_idle_after(tx, &workspace, None));
            assert_eq!(listed_reason(&mut test, &workspace), None);
        }
    }
}

mod given_a_closed_session_that_isnt_stale {
    use super::*;

    #[test]
    fn when_it_is_kept_then_it_is_refused_as_no_change() {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "finished");
        ack_all(&mut test, "finished");
        support::close_session(&mut test, "finished").unwrap();
        let workspace = test.workspace.clone();

        let error = test.write_err(|tx| session::keep(tx, &workspace, "finished", &reason("why")));

        assert_eq!(error.code, ErrorCode::NoChange);
    }
}

mod given_one_session_named_twice {
    use super::*;

    fn named() -> orcnotes_core::Result<()> {
        session::ensure_each_named_once(&["old".to_owned(), "old".to_owned()])
    }

    #[test]
    fn when_the_names_are_checked_then_it_is_refused_as_invalid_input() {
        assert_eq!(named().unwrap_err().code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_the_names_are_checked_in_a_replay_then_it_is_accepted() {
        let time = clock::now();
        let recorded = scope::Recorded::default();

        let checked = scope::replay("op".to_owned(), time.clone(), time, None, recorded, named);

        assert!(checked.is_ok(), "{checked:?}");
    }
}

/// Three days as a rule.
fn three_days() -> StalenessRule {
    StalenessRule::from_secs(3 * DAY).unwrap()
}

/// Runs `f` with the clock `days` ago.
fn days_ago<T>(days: i64, f: impl FnOnce() -> T) -> T {
    let (value, _) = scope::record(clock::seconds_ago(days * DAY), None, || Ok(f()));
    value.unwrap()
}

/// Sets the session `name`'s last activity to `seconds` ago.
fn age_session(test: &mut TestWorkspace, name: &str, seconds: i64) {
    test.write(|tx| {
        tx.execute(
            "UPDATE sessions SET last_activity_at = ?2 WHERE name = ?1",
            rusqlite::params![name, clock::seconds_ago(seconds)],
        )?;
        Ok(())
    });
}

/// The number of events about the session `name`.
fn event_count(test: &mut TestWorkspace, name: &str) -> i64 {
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT COUNT(*) FROM session_events ev JOIN sessions s ON s.id = ev.session_id
              WHERE s.name = ?1",
            [name],
            |row| row.get(0),
        )?)
    })
}

/// The names of stale sessions.
fn names(stale: &[StaleSession]) -> Vec<String> {
    stale.iter().map(|item| item.name.clone()).collect()
}
