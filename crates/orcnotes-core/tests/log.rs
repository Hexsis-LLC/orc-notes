mod support;

use orcnotes_core::entry::{self, EntryEdit, Since};
use orcnotes_core::log::{self, LogFilter, LogLine, LogPage};
use orcnotes_core::session::{self, Session};
use orcnotes_core::session_work::{self, RECENT_LOG_LINES, SessionSummary};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode};
use std::time::Duration;
use support::{
    TestWorkspace, add_entry, reason, set_status_because, set_status_noted, start_session,
};

/// Session s1 with one entry, e1.
fn one_entry() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "Ship it", "work", "todo");
    (test, workspace, session)
}

mod given_a_session_with_an_entry {
    use super::*;

    mod when_a_line_naming_the_entry_is_added {
        use super::*;

        fn act() -> LogLine {
            let (mut test, workspace, session) = one_entry();
            let entries = ["e1".to_owned()];
            test.write(|tx| log::add(tx, &workspace, &session, "Approved e1", &entries))
        }

        #[test]
        fn then_it_names_the_entry() {
            assert_eq!(act().entries, ["e1"]);
        }

        #[test]
        fn then_it_belongs_to_the_acting_session() {
            assert_eq!(act().session, "s1");
        }

        #[test]
        fn then_it_keeps_its_text() {
            assert_eq!(act().text, "Approved e1");
        }
    }

    mod when_a_line_naming_the_entry_twice_is_added {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = one_entry();
            let entries = ["e1".to_owned(), "e1".to_owned()];
            let error = test.write_err(|tx| log::add(tx, &workspace, &session, "Note", &entries));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            let (_, _, error) = act();
            assert_eq!(error.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_no_line_is_written() {
            let (mut test, workspace, _) = act();
            assert!(no_lines(&mut test, &workspace));
        }
    }

    mod when_a_line_naming_a_missing_entry_is_added {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = one_entry();
            let entries = ["e9".to_owned()];
            let error = test.write_err(|tx| log::add(tx, &workspace, &session, "Note", &entries));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_not_found() {
            let (_, _, error) = act();
            assert_eq!(error.code, ErrorCode::EntryNotFound);
        }

        #[test]
        fn then_no_line_is_written() {
            let (mut test, workspace, _) = act();
            assert!(no_lines(&mut test, &workspace));
        }
    }

    #[test]
    fn when_a_line_with_blank_text_is_added_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = one_entry();

        let error = test.write_err(|tx| log::add(tx, &workspace, &session, "  \n", &[]));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}

/// Session s1 whose entry e1 is dropped and deleted.
fn deleted_entry() -> (TestWorkspace, Workspace, Session) {
    let (mut test, workspace, session) = one_entry();
    test.write(|tx| set_status_because(tx, &workspace, &session, "e1", "dropped", "not needed"));
    test.write(|tx| entry::delete(tx, &workspace, &session, "e1", &reason("not needed")));
    (test, workspace, session)
}

mod given_a_session_with_a_deleted_entry {
    use super::*;

    mod when_a_line_naming_the_entry_is_added {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = deleted_entry();
            let entries = ["e1".to_owned()];
            let error =
                test.write_err(|tx| log::add(tx, &workspace, &session, "Deleted e1", &entries));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_deleted() {
            let (_, _, error) = act();
            assert_eq!(error.code, ErrorCode::EntryDeleted);
        }

        #[test]
        fn then_no_line_is_written() {
            let (mut test, workspace, _) = act();
            assert!(no_lines(&mut test, &workspace));
        }
    }
}

/// Session s1 logs `first`, `second`, and `third`; session s2 logs `other`.
fn two_logs() -> (TestWorkspace, Workspace) {
    let mut test = TestWorkspace::new();
    let s1 = start_session(&mut test, "s1");
    let s2 = start_session(&mut test, "s2");
    let workspace = test.workspace.clone();
    for (session, text) in [
        (&s1, "first"),
        (&s1, "second"),
        (&s2, "other"),
        (&s1, "third"),
    ] {
        test.write(|tx| log::add(tx, &workspace, session, text, &[]));
    }
    (test, workspace)
}

mod given_two_sessions_with_log_lines {
    use super::*;

    mod when_the_whole_log_is_listed {
        use super::*;

        fn act() -> Vec<String> {
            let (mut test, workspace) = two_logs();
            texts(&test.read(|tx| log::list(tx, &workspace, &LogFilter::default())))
        }

        #[test]
        fn then_the_newest_line_comes_last() {
            assert_eq!(act().last().map(String::as_str), Some("third"));
        }

        #[test]
        fn then_it_holds_both_sessions_lines() {
            let texts = act();
            assert!(texts.contains(&"first".to_owned()) && texts.contains(&"other".to_owned()));
        }
    }

    #[test]
    fn when_one_sessions_log_is_listed_then_the_other_sessions_lines_are_left_out() {
        let (mut test, workspace) = two_logs();
        let filter = LogFilter {
            session: Some("s1".to_owned()),
            ..Default::default()
        };

        let page = test.read(|tx| log::list(tx, &workspace, &filter));

        assert!(!texts(&page).contains(&"other".to_owned()));
    }

    mod when_the_log_is_listed_with_a_limit_of_two {
        use super::*;

        fn act() -> LogPage {
            let (mut test, workspace) = two_logs();
            let filter = LogFilter {
                limit: Some(2),
                ..Default::default()
            };
            test.read(|tx| log::list(tx, &workspace, &filter))
        }

        #[test]
        fn then_it_lists_the_two_most_recent_lines() {
            assert_eq!(texts(&act()), ["other", "third"]);
        }

        #[test]
        fn then_it_counts_the_earlier_lines_it_left_out() {
            assert_eq!(act().omitted, 2);
        }
    }

    #[test]
    fn when_a_missing_sessions_log_is_listed_then_it_is_refused_as_session_not_found() {
        let (mut test, workspace) = two_logs();
        let filter = LogFilter {
            session: Some("missing".to_owned()),
            ..Default::default()
        };

        let error = test
            .test
            .store
            .read(|tx| log::list(tx, &workspace, &filter))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::SessionNotFound);
    }

    #[test]
    fn when_the_log_is_listed_after_one_session_is_deleted_then_its_lines_are_left_out() {
        let (mut test, workspace) = two_logs();
        support::ack_all(&mut test, "s2");
        support::close_session(&mut test, "s2").unwrap();
        test.write(|tx| {
            session::delete(
                tx,
                &workspace,
                "s2",
                &support::reason_of("tidying up"),
                Some(&support::words("Yes, delete it.")),
            )
        });

        let page = test.read(|tx| log::list(tx, &workspace, &LogFilter::default()));

        assert!(!texts(&page).contains(&"other".to_owned()));
    }
}

/// Session s1 logs `before`, then e1 gets version 2, then s1 logs `after`,
/// with a pause between each so their times differ.
fn lines_around_a_version() -> (TestWorkspace, Workspace) {
    let (mut test, workspace, session) = one_entry();
    test.write(|tx| log::add(tx, &workspace, &session, "before", &[]));
    std::thread::sleep(Duration::from_millis(5));
    let edit = EntryEdit {
        title: Some("Ship it now".to_owned()),
        ..Default::default()
    };
    test.write(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));
    std::thread::sleep(Duration::from_millis(5));
    test.write(|tx| log::add(tx, &workspace, &session, "after", &[]));
    (test, workspace)
}

mod given_log_lines_before_and_after_a_version {
    use super::*;

    mod when_the_log_is_listed_since_that_version {
        use super::*;

        fn act() -> Vec<String> {
            let (mut test, workspace) = lines_around_a_version();
            let filter = LogFilter {
                since: Some(Since::Version {
                    entry: "e1".to_owned(),
                    version: 2,
                }),
                ..Default::default()
            };
            texts(&test.read(|tx| log::list(tx, &workspace, &filter)))
        }

        #[test]
        fn then_it_lists_the_line_written_after_it() {
            assert!(act().contains(&"after".to_owned()));
        }

        #[test]
        fn then_it_leaves_out_the_line_written_before_it() {
            assert!(!act().contains(&"before".to_owned()));
        }
    }
}

/// Session s1 with the unfinished entries e1 (work, to do) and e2 (a
/// question asked of the user, waiting on the human), and more log lines than
/// a summary shows, numbered `line 1` onwards.
fn session_to_resume() -> (TestWorkspace, Workspace, Session) {
    let (mut test, workspace, session) = one_entry();
    add_entry(&mut test, &session, "Which colour?", "question", "open");
    test.write(|tx| set_status_noted(tx, &workspace, &session, "e2", "asked", "Pick a colour."));
    for number in 1..=RECENT_LOG_LINES + 2 {
        let text = format!("line {number}");
        test.write(|tx| log::add(tx, &workspace, &session, &text, &[]));
    }
    (test, workspace, session)
}

mod given_a_session_with_an_entry_waiting_on_the_human_and_a_long_log {
    use super::*;

    mod when_its_summary_is_read {
        use super::*;

        fn act() -> SessionSummary {
            let (mut test, workspace, session) = session_to_resume();
            test.read(|tx| session_work::summary(tx, &workspace, &session))
        }

        #[test]
        fn then_it_lists_the_entry_waiting_on_the_human() {
            let ids: Vec<String> = act().waiting_on_human.into_iter().map(|e| e.id).collect();
            assert!(ids.contains(&"e2".to_owned()));
        }

        #[test]
        fn then_it_leaves_entries_not_waiting_on_the_human_out_of_that_list() {
            let ids: Vec<String> = act().waiting_on_human.into_iter().map(|e| e.id).collect();
            assert!(!ids.contains(&"e1".to_owned()));
        }

        #[test]
        fn then_it_shows_only_the_most_recent_log_lines() {
            assert_eq!(act().log_lines.len(), RECENT_LOG_LINES);
        }

        #[test]
        fn then_its_newest_log_line_comes_last() {
            let newest = format!("line {}", RECENT_LOG_LINES + 2);
            assert_eq!(
                act().log_lines.last().map(|line| line.text.clone()),
                Some(newest)
            );
        }
    }
}

fn texts(page: &LogPage) -> Vec<String> {
    page.log_lines
        .iter()
        .map(|line| line.text.clone())
        .collect()
}

/// Whether the workspace's log holds no lines.
fn no_lines(test: &mut TestWorkspace, workspace: &Workspace) -> bool {
    let page = test.read(|tx| log::list(tx, workspace, &LogFilter::default()));
    page.log_lines.is_empty()
}
