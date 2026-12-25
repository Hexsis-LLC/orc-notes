mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::session::{self, EventKind, HarnessChange, Session, SessionEvent};
use orcnotes_core::workspace::Workspace;
use support::{TestWorkspace, ack_all, reason_of, start_session};

fn events(test: &mut TestWorkspace, name: &str) -> Vec<SessionEvent> {
    let workspace = test.workspace.clone();
    test.read(|tx| {
        let found = session::find(tx, &workspace, name)?;
        session::recent_events(tx, &found, 100)
    })
}

fn kinds(events: &[SessionEvent]) -> Vec<EventKind> {
    events.iter().map(|event| event.kind).collect()
}

/// A workspace with the open session s1 in `claude-code`.
fn setup() -> (TestWorkspace, Workspace) {
    let mut test = TestWorkspace::new();
    start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    (test, workspace)
}

/// A workspace with s1 closed.
fn setup_closed() -> (TestWorkspace, Workspace) {
    let (mut test, workspace) = setup();
    ack_all(&mut test, "s1");
    support::close_session(&mut test, "s1").unwrap();
    (test, workspace)
}

mod given_a_workspace {
    use super::*;

    mod when_a_session_starts {
        use super::*;

        fn act() -> Vec<SessionEvent> {
            let mut test = TestWorkspace::new();
            start_session(&mut test, "s1");
            events(&mut test, "s1")
        }

        #[test]
        fn then_its_only_event_is_started() {
            assert_eq!(kinds(&act()), [EventKind::Started]);
        }

        #[test]
        fn then_the_event_names_it_as_the_acting_session() {
            assert_eq!(act()[0].acting_session.as_deref(), Some("s1"));
        }
    }
}

mod given_an_open_session_in_claude_code {
    use super::*;

    mod when_resumed_in_t3_code {
        use super::*;

        fn act() -> (TestWorkspace, Option<HarnessChange>) {
            let (mut test, workspace) = setup();
            let (_, change) =
                test.write(|tx| session::resume(tx, &workspace, "s1", Some("t3-code")));
            (test, change)
        }

        #[test]
        fn then_it_reports_the_harness_change() {
            let (_, change) = act();
            assert_eq!(
                change,
                Some(HarnessChange {
                    from: "claude-code".into(),
                    to: "t3-code".into()
                })
            );
        }

        #[test]
        fn then_it_records_a_harness_changed_event_with_both_harnesses() {
            let (mut test, _) = act();
            let recorded = events(&mut test, "s1");
            let changed = recorded
                .iter()
                .find(|event| event.kind == EventKind::HarnessChanged)
                .unwrap();
            assert_eq!(
                changed.details,
                Some(serde_json::json!({"from": "claude-code", "to": "t3-code"}))
            );
        }

        #[test]
        fn then_its_newest_event_is_resumed() {
            let (mut test, _) = act();
            assert_eq!(events(&mut test, "s1")[0].kind, EventKind::Resumed);
        }
    }

    mod when_resumed_in_the_same_harness {
        use super::*;

        fn act() -> (TestWorkspace, Option<HarnessChange>) {
            let (mut test, workspace) = setup();
            let (_, change) =
                test.write(|tx| session::resume(tx, &workspace, "s1", Some("claude-code")));
            (test, change)
        }

        #[test]
        fn then_it_reports_no_harness_change() {
            assert_eq!(act().1, None);
        }

        #[test]
        fn then_it_records_no_harness_changed_event() {
            let (mut test, _) = act();
            assert!(!kinds(&events(&mut test, "s1")).contains(&EventKind::HarnessChanged));
        }
    }

    #[test]
    fn when_closed_then_its_newest_event_is_closed() {
        let (mut test, _) = setup_closed();

        let recorded = events(&mut test, "s1");

        assert_eq!(recorded[0].kind, EventKind::Closed);
    }

    mod when_deleted_while_open {
        use super::*;

        fn act() -> (TestWorkspace, orcnotes_core::Error) {
            let (mut test, workspace) = setup();
            let error = test.write_err(|tx| {
                session::delete(
                    tx,
                    &workspace,
                    "s1",
                    &reason_of("finished with it"),
                    Some(&support::words("Yes, delete it.")),
                )
            });
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_open() {
            assert_eq!(act().1.code, ErrorCode::SessionOpen);
        }

        #[test]
        fn then_no_event_is_recorded() {
            let (mut test, _) = act();
            assert_eq!(kinds(&events(&mut test, "s1")), [EventKind::Started]);
        }
    }

    mod when_reopened_while_open {
        use super::*;

        fn act() -> (TestWorkspace, orcnotes_core::Error) {
            let (mut test, workspace) = setup();
            let error =
                test.write_err(|tx| session::reopen(tx, &workspace, "s1", &reason_of("more work")));
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_open() {
            assert_eq!(act().1.code, ErrorCode::SessionOpen);
        }

        #[test]
        fn then_no_event_is_recorded() {
            let (mut test, _) = act();
            assert_eq!(kinds(&events(&mut test, "s1")), [EventKind::Started]);
        }
    }

    #[test]
    fn when_resumed_twelve_times_then_its_recent_events_are_the_ten_newest() {
        let (mut test, workspace) = setup();
        for _ in 0..12 {
            test.write(|tx| session::resume(tx, &workspace, "s1", Some("claude-code")));
        }

        let recent = test.read(|tx| {
            let found = session::find(tx, &workspace, "s1")?;
            session::recent_events(tx, &found, session::RECENT_EVENTS)
        });

        assert!(recent.len() == 10 && !kinds(&recent).contains(&EventKind::Started));
    }
}

mod given_a_closed_session {
    use super::*;

    #[test]
    fn when_reopened_then_its_newest_event_is_reopened_with_the_reason() {
        let (mut test, workspace) = setup_closed();
        test.write(|tx| session::reopen(tx, &workspace, "s1", &reason_of("more work")));

        let newest = events(&mut test, "s1").remove(0);

        assert_eq!(
            (newest.kind, newest.reason.as_deref()),
            (EventKind::Reopened, Some("more work"))
        );
    }

    mod when_deleted_without_the_users_words {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, orcnotes_core::Error) {
            let (mut test, workspace) = setup_closed();
            let error = test.write_err(|tx| {
                session::delete(tx, &workspace, "s1", &reason_of("finished"), None)
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().2.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_refusal_says_to_ask_the_user_first() {
            let error = act().2;
            assert!(
                error.message.contains("ask them first"),
                "{}",
                error.message
            );
        }

        #[test]
        fn then_the_session_isnt_deleted() {
            let (mut test, workspace, _) = act();
            let found = test.read(|tx| session::find(tx, &workspace, "s1"));
            assert_eq!(found.state, session::SessionState::Closed);
        }
    }

    mod when_deleted_and_restored {
        use super::*;

        fn act() -> (TestWorkspace, Vec<SessionEvent>) {
            let (mut test, workspace) = setup_closed();
            test.write(|tx| {
                session::delete(
                    tx,
                    &workspace,
                    "s1",
                    &reason_of("finished"),
                    Some(&support::words("Yes, delete it.")),
                )
            });
            test.write(|tx| {
                session::restore(tx, &workspace, "s1", None, &reason_of("needed again"))
            });
            let recorded = events(&mut test, "s1");
            (test, recorded)
        }

        #[test]
        fn then_the_deleted_event_keeps_its_reason_and_the_users_words() {
            let (_, recorded) = act();
            let deleted = recorded
                .iter()
                .find(|event| event.kind == EventKind::Deleted)
                .unwrap();
            assert_eq!(
                deleted.reason.as_deref(),
                Some("finished (the user said: \"Yes, delete it.\")")
            );
        }

        #[test]
        fn then_the_newest_event_is_restored_with_its_reason() {
            let (_, recorded) = act();
            assert_eq!(
                (recorded[0].kind, recorded[0].reason.as_deref()),
                (EventKind::Restored, Some("needed again"))
            );
        }
    }
}

mod given_two_sessions_with_events {
    use super::*;

    fn setup_two() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace) = setup();
        let s2 = start_session(&mut test, "s2");
        (test, workspace, s2)
    }

    #[test]
    fn when_events_are_listed_for_one_session_then_the_other_sessions_are_left_out() {
        let (mut test, workspace, _) = setup_two();

        let listed = test.read(|tx| session::events_after(tx, &workspace, "", Some("s1")));

        assert!(listed.iter().all(|event| event.session == "s1"));
    }

    #[test]
    fn when_events_are_listed_after_a_later_time_then_none_are_listed() {
        let (mut test, workspace, _) = setup_two();

        let listed = test.read(|tx| session::events_after(tx, &workspace, "9999", None));

        assert!(listed.is_empty());
    }

    #[test]
    fn when_events_are_listed_for_the_workspace_then_the_newest_comes_first() {
        let (mut test, workspace, _) = setup_two();

        let listed = test.read(|tx| session::events_after(tx, &workspace, "", None));

        assert_eq!(listed[0].session, "s2");
    }
}
