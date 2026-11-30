//! A fog item ends by promotion or dismissal and keeps its row: only open fog
//! blocks finishing an entry or closing a session, dismissed fog stays
//! visible with its reason, a resolved fog item can't change, and every
//! change is a fog event (spec FR-028).

mod support;

use orcnotes_core::entry::{self, Since};
use orcnotes_core::fog::{self, Resolution};
use orcnotes_core::map::{self, MapScope};
use orcnotes_core::session::{self, Session};
use orcnotes_core::session_work;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode};
use support::{TestWorkspace, ack_all, add_entry, reason, start_session};

/// Session s1 holding e1 in `work`/`doing` with the fog item f1 on it, and
/// the top-level fog item f2.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "ship", "work", "doing");
    test.write(|tx| fog::add(tx, &workspace, &session, "who reviews?", Some("e1")));
    test.write(|tx| fog::add(tx, &workspace, &session, "which host?", None));
    (test, workspace, session)
}

/// [`setup`] with f1 dismissed because "answered".
fn setup_dismissed() -> (TestWorkspace, Workspace, Session) {
    let (mut test, workspace, session) = setup();
    test.write(|tx| fog::dismiss(tx, &workspace, &session, "f1", &reason("answered")));
    (test, workspace, session)
}

/// The number of fog events recorded for every fog item.
fn event_count(test: &mut TestWorkspace) -> i64 {
    test.read(|tx| Ok(tx.query_row("SELECT COUNT(*) FROM fog_events", [], |r| r.get(0))?))
}

mod given_an_open_fog_item_on_an_entry {
    use super::*;

    mod when_it_is_dismissed {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, fog::FogItem) {
            let (mut test, workspace, session) = setup();
            let dismissed =
                test.write(|tx| fog::dismiss(tx, &workspace, &session, "f1", &reason("answered")));
            (test, workspace, dismissed)
        }

        #[test]
        fn then_it_is_resolved_as_dismissed() {
            assert_eq!(act().2.resolution, Some(Resolution::Dismissed));
        }

        #[test]
        fn then_it_keeps_the_reason() {
            assert_eq!(act().2.reason.as_deref(), Some("answered"));
        }

        #[test]
        fn then_it_is_left_out_of_the_open_fog() {
            let (mut test, workspace, _) = act();
            let open = test.read(|tx| fog::list_open(tx, &workspace, None, None));
            assert!(open.iter().all(|item| item.id != "f1"));
        }

        #[test]
        fn then_the_fog_list_shows_it_after_the_open_fog() {
            let (mut test, workspace, _) = act();
            let listed = test.read(|tx| fog::list(tx, &workspace, None, None));
            let ids: Vec<&str> = listed.iter().map(|item| item.id.as_str()).collect();
            assert_eq!(ids, ["f2", "f1"]);
        }

        #[test]
        fn then_the_entry_map_shows_it_as_dismissed_with_its_reason() {
            let (mut test, workspace, _) = act();
            let built = test.read(|tx| map::map(tx, &workspace, MapScope::Entry("e1")));
            let fog = &built.entry.unwrap().fog[0];
            assert_eq!(
                (fog.resolution, fog.reason.as_deref()),
                (Some(Resolution::Dismissed), Some("answered"))
            );
        }

        #[test]
        fn then_the_session_summary_lists_it_as_dismissed() {
            let (mut test, workspace, _) = act();
            let session = test.read(|tx| session::find(tx, &workspace, "s1"));
            let summary = test.read(|tx| session_work::summary(tx, &workspace, &session));
            assert!(
                summary
                    .fog
                    .iter()
                    .any(|item| item.id == "f1" && item.resolution == Some(Resolution::Dismissed))
            );
        }

        #[test]
        fn then_the_session_counts_only_its_open_fog() {
            let (mut test, workspace, _) = act();
            let found = test.read(|tx| session::find(tx, &workspace, "s1"));
            assert_eq!(found.fog_count, 1);
        }

        #[test]
        fn then_the_entry_can_be_finished() {
            let (mut test, workspace, _) = act();
            let session = test.read(|tx| session::find(tx, &workspace, "s1"));
            let moved =
                test.write(|tx| crate::support::set_status(tx, &workspace, &session, "e1", "done"));
            assert_eq!(moved.status, "done");
        }
    }

    mod when_it_is_promoted {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace, session) = setup();
            test.write(|tx| {
                fog::promote(
                    tx,
                    &workspace,
                    &session,
                    "f1",
                    "check",
                    "todo",
                    &crate::support::next_step(),
                )
            });
            (test, workspace)
        }

        #[test]
        fn then_it_is_kept_as_promoted() {
            let (mut test, workspace) = act();
            let f1 = test.read(|tx| fog::get(tx, &workspace, "f1"));
            assert_eq!(f1.resolution, Some(Resolution::Promoted));
        }

        #[test]
        fn then_its_last_event_names_the_new_entry() {
            let (mut test, workspace) = act();
            let events = test.read(|tx| fog::history(tx, &workspace, "f1"));
            let last = events.last().unwrap();
            assert_eq!(
                (last.kind.as_str(), last.details["entry"].as_str()),
                ("promoted", Some("e2"))
            );
        }

        #[test]
        fn then_retitling_it_is_refused_naming_the_new_entry() {
            let (mut test, workspace) = act();
            let session = test.read(|tx| session::find(tx, &workspace, "s1"));
            let error = test.write_err(|tx| fog::edit(tx, &workspace, &session, "new", "f1"));
            assert!(error.message.contains("promoted to e2"));
        }
    }
}

mod given_a_dismissed_fog_item {
    use super::*;

    mod when_it_is_dismissed_again {
        use super::*;

        fn act() -> (TestWorkspace, Error) {
            let (mut test, workspace, session) = setup_dismissed();
            let error =
                test.write_err(|tx| fog::dismiss(tx, &workspace, &session, "f1", &reason("again")));
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().1.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_refusal_says_it_was_dismissed() {
            assert!(act().1.message.contains("f1 was dismissed (answered)"));
        }

        #[test]
        fn then_no_event_is_recorded() {
            let (mut test, _) = act();
            // f1 added and dismissed, f2 added.
            assert_eq!(event_count(&mut test), 3);
        }
    }

    #[test]
    fn when_it_is_retitled_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup_dismissed();

        let error = test.write_err(|tx| fog::edit(tx, &workspace, &session, "new", "f1"));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_it_is_moved_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup_dismissed();

        let error = test.write_err(|tx| {
            fog::move_to(tx, &workspace, &session, "f1", "s1", None, &reason("move"))
        });

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_it_is_promoted_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup_dismissed();

        let error = test.write_err(|tx| {
            fog::promote(
                tx,
                &workspace,
                &session,
                "f1",
                "check",
                "todo",
                &crate::support::next_step(),
            )
        });

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_its_history_is_read_then_it_still_has_its_events() {
        let (mut test, workspace, _) = setup_dismissed();

        let events = test.read(|tx| fog::history(tx, &workspace, "f1"));

        assert_eq!(events.len(), 2);
    }
}

mod given_a_session_whose_only_fog_is_dismissed {
    use super::*;

    #[test]
    fn when_its_entry_is_finished_and_it_is_closed_then_it_closes() {
        let (mut test, workspace, session) = setup_dismissed();
        test.write(|tx| fog::dismiss(tx, &workspace, &session, "f2", &reason("not needed")));
        test.write(|tx| crate::support::set_status(tx, &workspace, &session, "e1", "done"));
        ack_all(&mut test, "s1");

        let closed = support::close_session(&mut test, "s1").unwrap();

        assert_eq!(closed.state, session::SessionState::Closed);
    }
}

mod given_a_fog_item_added_retitled_moved_and_dismissed {
    use super::*;

    /// f2 retitled, moved to e1 because "belongs to e1", and dismissed
    /// because "answered".
    fn setup_events() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            fog::edit(tx, &workspace, &session, "which region?", "f2")?;
            fog::move_to(
                tx,
                &workspace,
                &session,
                "f2",
                "s1",
                Some("e1"),
                &reason("belongs to e1"),
            )?;
            fog::dismiss(tx, &workspace, &session, "f2", &reason("answered"))
        });
        (test, workspace, session)
    }

    #[test]
    fn when_its_history_is_read_then_it_lists_the_four_events_in_order() {
        let (mut test, workspace, _) = setup_events();

        let events = test.read(|tx| fog::history(tx, &workspace, "f2"));

        let kinds: Vec<&str> = events.iter().map(|event| event.kind.as_str()).collect();
        assert_eq!(kinds, ["added", "retitled", "moved", "dismissed"]);
    }

    #[test]
    fn when_its_history_is_read_then_the_move_and_dismissal_keep_their_reasons() {
        let (mut test, workspace, _) = setup_events();

        let events = test.read(|tx| fog::history(tx, &workspace, "f2"));

        let reasons: Vec<Option<&str>> = events.iter().map(|e| e.reason.as_deref()).collect();
        assert_eq!(
            reasons,
            [None, None, Some("belongs to e1"), Some("answered")]
        );
    }

    #[test]
    fn when_its_history_is_read_then_the_retitle_names_the_old_title() {
        let (mut test, workspace, _) = setup_events();

        let events = test.read(|tx| fog::history(tx, &workspace, "f2"));

        assert_eq!(events[1].details["from"], "which host?");
    }

    #[test]
    fn when_the_events_of_the_last_hour_are_listed_then_they_include_its_four_events() {
        let (mut test, workspace, _) = setup_events();
        let since = entry::parse_since("1h").unwrap();

        let events = test.read(|tx| fog::events_since(tx, &workspace, &since, None));

        assert_eq!(events.iter().filter(|event| event.fog == "f2").count(), 4);
    }
}

mod given_fog_in_two_sessions {
    use super::*;

    #[test]
    fn when_one_sessions_fog_events_are_listed_then_the_others_are_left_out() {
        let (mut test, workspace, _) = setup();
        let other = start_session(&mut test, "s2");
        test.write(|tx| fog::add(tx, &workspace, &other, "elsewhere?", None));
        let since = entry::parse_since("1h").unwrap();

        let events = test.read(|tx| fog::events_since(tx, &workspace, &since, Some("s1")));

        assert!(events.iter().all(|event| event.fog != "f3"));
    }

    #[test]
    fn when_the_events_since_a_version_are_listed_then_they_are_listed() {
        let (mut test, workspace, _) = setup();
        let since = Since::Version {
            entry: "e1".into(),
            version: 1,
        };

        let events = test.read(|tx| fog::events_since(tx, &workspace, &since, None));

        assert!(events.iter().all(|event| event.kind == "added"));
    }
}

mod given_an_entry_holding_open_and_dismissed_fog {
    use super::*;

    /// f1 on e1 dismissed, and f3 on e1 open; session s2 started.
    fn setup_held() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup_dismissed();
        test.write(|tx| fog::add(tx, &workspace, &session, "which date?", Some("e1")));
        start_session(&mut test, "s2");
        (test, workspace, session)
    }

    mod when_the_entry_moves_to_another_session {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace, session) = setup_held();
            test.write(|tx| {
                entry::move_to_session(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    "s2",
                    &reason("handing over"),
                )
            });
            (test, workspace)
        }

        #[test]
        fn then_its_open_fog_moves_with_it() {
            let (mut test, workspace) = act();
            assert_eq!(test.read(|tx| fog::get(tx, &workspace, "f3")).session, "s2");
        }

        #[test]
        fn then_its_open_fog_records_the_move() {
            let (mut test, workspace) = act();
            let events = test.read(|tx| fog::history(tx, &workspace, "f3"));
            assert_eq!(events.last().unwrap().kind, "moved");
        }

        #[test]
        fn then_the_fog_move_keeps_the_entry_moves_reason() {
            let (mut test, workspace) = act();
            let events = test.read(|tx| fog::history(tx, &workspace, "f3"));
            assert_eq!(
                events.last().unwrap().reason.as_deref(),
                Some("handing over")
            );
        }

        #[test]
        fn then_its_dismissed_fog_stays_where_it_was() {
            let (mut test, workspace) = act();
            assert_eq!(test.read(|tx| fog::get(tx, &workspace, "f1")).session, "s1");
        }
    }
}
