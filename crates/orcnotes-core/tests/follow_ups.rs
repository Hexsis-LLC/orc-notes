//! A log line that defers, promises, or hands off something creates its
//! follow-ups as entries in the same command, each related to the entries
//! the line names, and records them on the line; any refusal writes neither
//! the line nor any entry; and a follow-up never counts the line that
//! created it toward its own drift (spec FR-014, FR-018 to FR-020, AC-019 to
//! AC-021, NFR-003).

mod support;

use orcnotes_core::entry::{self, Entry, ListFilter};
use orcnotes_core::log::{self, FollowUp, FollowUps, LogFilter, LogLine, Logged};
use orcnotes_core::next_step::{NextBy, NextStep};
use orcnotes_core::session::Session;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode, session_work};
use support::{TestWorkspace, add_entry, start_session};

/// Session s1 holding e1 "Ship it" in `work`/`doing`, with a next step.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "Ship it", "work", "doing");
    (test, workspace, session)
}

mod given_a_session_with_an_entry {
    use super::*;

    mod when_a_line_naming_it_creates_one_follow_up {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Logged) {
            let (mut test, workspace, session) = setup();
            let follow_ups = check_ci(&[("Check CI", "Read the CI run")]);
            let logged = test.write(|tx| {
                log::add_with_follow_ups(
                    tx,
                    &workspace,
                    &session,
                    "Will check CI later",
                    &ids(&["e1"]),
                    Some(&follow_ups),
                )
            });
            (test, workspace, logged)
        }

        fn follow_up() -> Entry {
            let (mut test, workspace, _) = act();
            test.read(|tx| entry::get(tx, &workspace, "e2"))
        }

        #[test]
        fn then_the_line_names_the_follow_up() {
            let (_, _, logged) = act();
            assert_eq!(logged.line.follow_ups, ["e2"]);
        }

        #[test]
        fn then_it_returns_the_follow_up_entry() {
            let (_, _, logged) = act();
            let created: Vec<&str> = logged.follow_ups.iter().map(|e| e.id.as_str()).collect();
            assert_eq!(created, ["e2"]);
        }

        #[test]
        fn then_the_follow_up_has_its_title() {
            assert_eq!(follow_up().title, "Check CI");
        }

        #[test]
        fn then_the_follow_up_is_in_the_acting_session() {
            assert_eq!(follow_up().session, "s1");
        }

        #[test]
        fn then_the_follow_up_has_the_lines_text_as_its_body() {
            assert_eq!(follow_up().body, "Will check CI later");
        }

        #[test]
        fn then_the_follow_up_is_related_to_the_named_entry() {
            assert_eq!(follow_up().related_to, ["e1"]);
        }

        #[test]
        fn then_the_follow_up_is_not_part_of_the_named_entry() {
            assert_eq!(follow_up().parent, None);
        }

        #[test]
        fn then_the_follow_up_has_its_own_next_step() {
            let created = follow_up();
            assert_eq!(
                (created.next_step.as_deref(), created.next_by),
                (Some("Read the CI run"), Some(NextBy::Agent))
            );
        }

        #[test]
        fn then_the_follow_up_is_in_the_given_workflow_and_status() {
            let created = follow_up();
            assert_eq!(
                (created.workflow.as_str(), created.status.as_str()),
                ("check", "todo")
            );
        }

        #[test]
        fn then_the_listed_log_shows_the_lines_follow_up() {
            let (mut test, workspace, _) = act();

            let page = test.read(|tx| log::list(tx, &workspace, &LogFilter::default()));

            assert_eq!(page.log_lines[0].follow_ups, ["e2"]);
        }

        #[test]
        fn then_the_session_summary_shows_the_lines_follow_up() {
            let (mut test, workspace, _) = act();

            let summary = test.read(|tx| {
                let session = orcnotes_core::session::find(tx, &workspace, "s1")?;
                session_work::summary(tx, &workspace, &session)
            });

            assert_eq!(summary.log_lines[0].follow_ups, ["e2"]);
        }
    }

    #[test]
    fn when_a_line_creates_two_follow_ups_then_it_names_both() {
        let (mut test, workspace, session) = setup();
        let follow_ups = check_ci(&[("Check CI", "Read the CI run"), ("Tell the user", "Say")]);

        let logged = test.write(|tx| {
            log::add_with_follow_ups(
                tx,
                &workspace,
                &session,
                "Will check CI and report",
                &ids(&["e1"]),
                Some(&follow_ups),
            )
        });

        assert_eq!(logged.line.follow_ups, ["e2", "e3"]);
    }

    #[test]
    fn when_a_line_creates_no_follow_up_then_its_follow_ups_are_empty() {
        let (mut test, workspace, session) = setup();

        let line = test.write(|tx| log::add(tx, &workspace, &session, "Noted", &ids(&["e1"])));

        assert!(line.follow_ups.is_empty());
    }

    mod when_a_follow_up_has_an_invalid_title {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            refused_with(check_ci(&[("Check CI", "Read it"), (" padded ", "Say")]))
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().2.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_no_line_is_written() {
            let (mut test, workspace, _) = act();
            assert!(no_lines(&mut test, &workspace));
        }

        #[test]
        fn then_no_entry_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(entry_count(&mut test, &workspace), 1);
        }
    }

    mod when_the_follow_up_status_is_in_the_done_group {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let mut follow_ups = check_ci(&[("Check CI", "Read it")]);
            follow_ups.status = "done".to_owned();
            refused_with(follow_ups)
        }

        #[test]
        fn then_it_is_refused_as_status_done_not_allowed() {
            assert_eq!(act().2.code, ErrorCode::StatusDoneNotAllowed);
        }

        #[test]
        fn then_the_refusal_names_the_unfinished_statuses() {
            let (_, _, error) = act();
            let unfinished = error.details.unwrap()["unfinished"].clone();
            assert!(unfinished.as_array().unwrap().contains(&"todo".into()));
        }

        #[test]
        fn then_no_line_is_written() {
            let (mut test, workspace, _) = act();
            assert!(no_lines(&mut test, &workspace));
        }

        #[test]
        fn then_no_entry_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(entry_count(&mut test, &workspace), 1);
        }
    }

    mod when_the_follow_up_workflow_is_unknown {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let mut follow_ups = check_ci(&[("Check CI", "Read it")]);
            follow_ups.workflow = "missing".to_owned();
            refused_with(follow_ups)
        }

        #[test]
        fn then_it_is_refused_as_workflow_not_found() {
            assert_eq!(act().2.code, ErrorCode::WorkflowNotFound);
        }

        #[test]
        fn then_no_line_is_written() {
            let (mut test, workspace, _) = act();
            assert!(no_lines(&mut test, &workspace));
        }
    }

    mod when_the_follow_up_status_needs_the_human {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let mut follow_ups = check_ci(&[("Ask about X", "Ask the user")]);
            follow_ups.workflow = "work".to_owned();
            follow_ups.status = "needs-human".to_owned();
            refused_with(follow_ups)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().2.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_refusal_names_the_unfinished_status_without_the_human_that_leads_there() {
            let details = act().2.details.unwrap();
            assert_eq!(details["statuses"], serde_json::json!(["doing"]));
        }

        #[test]
        fn then_the_advice_moves_the_follow_up_with_a_human_note() {
            let message = act().2.message;
            assert!(
                message.contains(
                    "`orcnotes entry status <id> needs-human --human-note-file <path> --next-step <text> --next-by <owner> --session s1`"
                ),
                "{message}"
            );
        }

        #[test]
        fn then_no_line_is_written() {
            let (mut test, workspace, _) = act();
            assert!(no_lines(&mut test, &workspace));
        }

        #[test]
        fn then_no_entry_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(entry_count(&mut test, &workspace), 1);
        }
    }

    #[test]
    fn when_the_follow_up_status_is_asked_then_the_refusal_names_open() {
        let mut follow_ups = check_ci(&[("Ask about X", "Ask the user")]);
        follow_ups.workflow = "question".to_owned();
        follow_ups.status = "asked".to_owned();

        let (_, _, error) = refused_with(follow_ups);

        assert_eq!(
            error.details.unwrap()["statuses"],
            serde_json::json!(["open"])
        );
    }

    mod when_the_follow_up_status_is_unknown {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let mut follow_ups = check_ci(&[("Check CI", "Read it")]);
            follow_ups.status = "missing".to_owned();
            refused_with(follow_ups)
        }

        #[test]
        fn then_it_is_refused_as_status_not_found() {
            assert_eq!(act().2.code, ErrorCode::StatusNotFound);
        }

        #[test]
        fn then_no_line_is_written() {
            let (mut test, workspace, _) = act();
            assert!(no_lines(&mut test, &workspace));
        }
    }
}

/// [`setup`] with three lines naming e1, so it is drifting.
fn setup_drifting() -> (TestWorkspace, Workspace, Session) {
    let (mut test, workspace, session) = setup();
    for number in 1..=3 {
        let text = format!("About e1, {number}.");
        test.write(|tx| log::add(tx, &workspace, &session, &text, &ids(&["e1"])));
    }
    (test, workspace, session)
}

mod given_a_drifting_entry {
    use super::*;

    mod when_a_line_naming_it_creates_a_follow_up {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_drifting();
            let follow_ups = check_ci(&[("Check CI", "Read it")]);
            let error = test.write_err(|tx| {
                log::add_with_follow_ups(
                    tx,
                    &workspace,
                    &session,
                    "Will check CI later",
                    &ids(&["e1"]),
                    Some(&follow_ups),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(act().2.code, ErrorCode::EntryDrifting);
        }

        #[test]
        fn then_no_line_is_written() {
            let (mut test, workspace, _) = act();
            let page = test.read(|tx| log::list(tx, &workspace, &LogFilter::default()));
            assert_eq!(page.log_lines.len(), 3);
        }

        #[test]
        fn then_no_entry_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(entry_count(&mut test, &workspace), 1);
        }
    }
}

/// [`setup`] with the line "Will check CI later" naming e1 and creating the
/// follow-up e2.
fn setup_follow_up() -> (TestWorkspace, Workspace, Session) {
    let (mut test, workspace, session) = setup();
    let follow_ups = check_ci(&[("Check CI", "Read the CI run")]);
    test.write(|tx| {
        log::add_with_follow_ups(
            tx,
            &workspace,
            &session,
            "Will check CI later",
            &ids(&["e1"]),
            Some(&follow_ups),
        )
    });
    (test, workspace, session)
}

mod given_a_follow_up_created_by_a_line {
    use super::*;

    mod when_two_later_lines_name_the_follow_up {
        use super::*;

        fn act() -> Entry {
            let (mut test, workspace, session) = setup_follow_up();
            for text in ["CI is slow.", "CI still running."] {
                test.write(|tx| log::add(tx, &workspace, &session, text, &ids(&["e2"])));
            }
            test.read(|tx| entry::get(tx, &workspace, "e2"))
        }

        #[test]
        fn then_only_the_later_lines_count_toward_its_drift() {
            assert_eq!(act().drift_count, 2);
        }

        #[test]
        fn then_it_is_not_drifting() {
            assert!(!act().drifting);
        }
    }
}

/// [`setup_follow_up`] where the creating line also names its follow-up e2
/// and e2's log mark sits below that line, as rows written outside the
/// command could hold them.
fn setup_line_naming_its_own_follow_up() -> (TestWorkspace, Workspace, Session) {
    let (mut test, workspace, session) = setup_follow_up();
    test.write(|tx| {
        tx.execute_batch(
            "INSERT INTO log_line_entries (log_line_id, entry_id)
               SELECT f.log_line_id, f.entry_id FROM log_line_follow_ups f;
             UPDATE entries SET next_step_log_mark = NULL WHERE number = 2;",
        )?;
        Ok(())
    });
    (test, workspace, session)
}

mod given_a_line_that_also_names_the_follow_up_it_created {
    use super::*;

    #[test]
    fn then_that_line_doesnt_count_toward_the_follow_ups_drift() {
        let (mut test, workspace, _) = setup_line_naming_its_own_follow_up();

        let follow_up = test.read(|tx| entry::get(tx, &workspace, "e2"));

        assert_eq!(follow_up.drift_count, 0);
    }
}

/// [`setup`] with the line "Will check CI later" naming e1 and creating no
/// follow-up, then another line, so the first is no longer the newest.
fn setup_line_without_follow_up() -> (TestWorkspace, Workspace, Session, LogLine) {
    let (mut test, workspace, session) = setup();
    let line = test.write(|tx| {
        log::add(
            tx,
            &workspace,
            &session,
            "Will check CI later",
            &ids(&["e1"]),
        )
    });
    test.write(|tx| log::add(tx, &workspace, &session, "Later.", &[]));
    (test, workspace, session, line)
}

mod given_a_written_line_without_a_follow_up {
    use super::*;

    mod when_a_follow_up_is_created_for_it {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Vec<Entry>) {
            let (mut test, workspace, session, line) = setup_line_without_follow_up();
            let follow_ups = check_ci(&[("Check CI", "Read the CI run")]);
            let created =
                test.write(|tx| log::follow_up(tx, &workspace, &session, line.row, &follow_ups));
            (test, workspace, created)
        }

        #[test]
        fn then_it_returns_the_follow_up_entry() {
            let (_, _, created) = act();
            let created: Vec<&str> = created.iter().map(|e| e.id.as_str()).collect();
            assert_eq!(created, ["e2"]);
        }

        #[test]
        fn then_the_line_names_the_follow_up() {
            let (mut test, workspace, _) = act();

            let page = test.read(|tx| log::list(tx, &workspace, &LogFilter::default()));

            assert_eq!(page.log_lines[0].follow_ups, ["e2"]);
        }

        #[test]
        fn then_the_follow_up_has_the_lines_text_as_its_body() {
            let (_, _, created) = act();
            assert_eq!(created[0].body, "Will check CI later");
        }

        #[test]
        fn then_the_follow_up_is_related_to_the_entry_the_line_names() {
            let (_, _, created) = act();
            assert_eq!(created[0].related_to, ["e1"]);
        }
    }

    mod when_a_follow_up_that_needs_the_human_is_created_for_it {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session, line) = setup_line_without_follow_up();
            let mut follow_ups = check_ci(&[("Ask about X", "Ask the user")]);
            follow_ups.workflow = "work".to_owned();
            follow_ups.status = "needs-human".to_owned();
            let error = test
                .write_err(|tx| log::follow_up(tx, &workspace, &session, line.row, &follow_ups));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().2.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_no_entry_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(entry_count(&mut test, &workspace), 1);
        }
    }

    mod when_another_session_creates_a_follow_up_for_it {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, _, line) = setup_line_without_follow_up();
            let other = start_session(&mut test, "s2");
            let follow_ups = check_ci(&[("Check CI", "Read the CI run")]);
            let error =
                test.write_err(|tx| log::follow_up(tx, &workspace, &other, line.row, &follow_ups));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_not_in_acting_session() {
            assert_eq!(act().2.code, ErrorCode::NotInActingSession);
        }

        #[test]
        fn then_no_entry_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(entry_count(&mut test, &workspace), 1);
        }
    }
}

/// Follow-ups in `check`/`todo`, one per `(title, next step)`, each next
/// step taken by the agent.
fn check_ci(items: &[(&str, &str)]) -> FollowUps {
    FollowUps {
        workflow: "check".to_owned(),
        status: "todo".to_owned(),
        items: items
            .iter()
            .map(|(title, next)| FollowUp {
                title: (*title).to_owned(),
                next_step: NextStep::new(next, "agent").unwrap(),
            })
            .collect(),
    }
}

/// [`setup`], then a line naming e1 with `follow_ups`, which must be refused.
fn refused_with(follow_ups: FollowUps) -> (TestWorkspace, Workspace, Error) {
    let (mut test, workspace, session) = setup();
    let error = test.write_err(|tx| {
        log::add_with_follow_ups(
            tx,
            &workspace,
            &session,
            "Will check CI later",
            &ids(&["e1"]),
            Some(&follow_ups),
        )
    });
    (test, workspace, error)
}

fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Whether the workspace's log holds no lines.
fn no_lines(test: &mut TestWorkspace, workspace: &Workspace) -> bool {
    let page = test.read(|tx| log::list(tx, workspace, &LogFilter::default()));
    page.log_lines.is_empty()
}

/// How many entries the workspace holds, finished ones included.
fn entry_count(test: &mut TestWorkspace, workspace: &Workspace) -> usize {
    let filter = ListFilter {
        all: true,
        ..Default::default()
    };
    test.read(|tx| entry::list(tx, workspace, &filter)).len()
}
