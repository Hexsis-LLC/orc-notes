//! A status or a transition can require a reason: a move into the status, or
//! along the transition, is refused without one, and a reason given is kept
//! on the version the move writes (spec FR-021, FR-024).

mod support;

use ornotes_core::entry::{self, ChangeNotes};
use ornotes_core::session::Session;
use ornotes_core::workflow::{self, NewStatus, StatusChange};
use ornotes_core::workspace::{InitSource, Workspace};
use ornotes_core::{Error, ErrorCode};
use support::{TestWorkspace, add_entry, reason, start_session};

/// An empty workspace with the workflow `flow`: `todo` and `doing` (to do and
/// in progress), `done` (done), and the transitions todo -> doing,
/// doing -> done, and done -> doing; session s1 holds e1 in `todo`.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::with_source(InitSource::Empty);
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    test.write(|tx| {
        workflow::create(tx, &workspace, &session, "flow")?;
        for (name, group) in [
            ("todo", ornotes_core::types::StatusGroup::Todo),
            ("doing", ornotes_core::types::StatusGroup::InProgress),
            ("done", ornotes_core::types::StatusGroup::Done),
        ] {
            workflow::add_status(
                tx,
                &workspace,
                &session,
                "flow",
                NewStatus {
                    name,
                    group: Some(group),
                    ..Default::default()
                },
            )?;
        }
        for (from, to) in [("todo", "doing"), ("doing", "done"), ("done", "doing")] {
            workflow::add_transition(tx, &workspace, &session, "flow", Some(from), to, false)?;
        }
        Ok(())
    });
    add_entry(&mut test, &session, "ship", "flow", "todo");
    (test, workspace, session)
}

/// Marks the status `name` of `flow` as requiring a reason.
fn require_status_reason(test: &mut TestWorkspace, session: &Session, name: &str) {
    let workspace = test.workspace.clone();
    test.write(|tx| {
        workflow::set_status(
            tx,
            &workspace,
            session,
            "flow",
            name,
            StatusChange {
                requires_reason: Some(true),
                ..Default::default()
            },
        )
    });
}

/// An entry's status and latest version.
fn state(test: &mut TestWorkspace, workspace: &Workspace, id: &str) -> (String, i64) {
    let found = test.read(|tx| entry::get(tx, workspace, id));
    (found.status, found.version)
}

/// The reason stored on an entry's latest version.
fn latest_reason(test: &mut TestWorkspace) -> Option<String> {
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT reason FROM entry_versions ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )?)
    })
}

mod given_a_status_that_requires_a_reason {
    use super::*;

    fn setup_marked() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        require_status_reason(&mut test, &session, "doing");
        (test, workspace, session)
    }

    mod when_an_entry_moves_into_it_without_a_reason {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_marked();
            let error =
                test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e1", "doing"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_reason_required() {
            assert_eq!(act().2.code, ErrorCode::ReasonRequired);
        }

        #[test]
        fn then_the_refusal_says_to_pass_a_reason() {
            assert!(act().2.message.contains("--reason <text>"));
        }

        #[test]
        fn then_the_entry_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1"), ("todo".to_owned(), 1));
        }
    }

    mod when_an_entry_moves_into_it_with_a_reason {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace, session) = setup_marked();
            let why = reason("starting now");
            test.write(|tx| {
                entry::set_status_with(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    "doing",
                    ChangeNotes::reason(&why),
                )
            });
            (test, workspace)
        }

        #[test]
        fn then_it_moves() {
            let (mut test, workspace) = act();
            assert_eq!(state(&mut test, &workspace, "e1").0, "doing");
        }

        #[test]
        fn then_its_new_version_keeps_the_reason() {
            let (mut test, _) = act();
            assert_eq!(latest_reason(&mut test).as_deref(), Some("starting now"));
        }
    }

    #[test]
    fn when_the_mark_is_set_then_the_workflow_shows_it() {
        let (mut test, workspace, _) = setup_marked();

        let found = test.read(|tx| workflow::get(tx, &workspace, "flow"));

        assert!(found.status("doing").unwrap().requires_reason);
    }

    #[test]
    fn when_the_entry_lists_its_moves_then_the_move_into_it_requires_a_reason() {
        let (mut test, workspace, _) = setup_marked();

        let moves = test.read(|tx| entry::allowed_moves(tx, &workspace, "e1"));

        assert!(
            moves
                .iter()
                .any(|allowed| allowed.status == "doing" && allowed.requires_reason)
        );
    }
}

mod given_a_status_that_doesnt_require_a_reason {
    use super::*;

    #[test]
    fn when_an_entry_moves_into_it_with_a_reason_then_its_new_version_keeps_the_reason() {
        let (mut test, workspace, session) = setup();
        let why = reason("picked up");

        test.write(|tx| {
            entry::set_status_with(
                tx,
                &workspace,
                &session,
                "e1",
                "doing",
                ChangeNotes::reason(&why),
            )
        });

        assert_eq!(latest_reason(&mut test).as_deref(), Some("picked up"));
    }

    #[test]
    fn when_an_entry_moves_into_it_without_a_reason_then_it_moves() {
        let (mut test, workspace, session) = setup();

        let moved = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "doing"));

        assert_eq!(moved.status, "doing");
    }
}

mod given_a_transition_that_requires_a_reason {
    use super::*;

    fn setup_marked() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            workflow::set_transition(
                tx,
                &workspace,
                &session,
                "flow",
                Some("todo"),
                "doing",
                true,
            )
        });
        (test, workspace, session)
    }

    mod when_an_entry_moves_along_it_without_a_reason {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_marked();
            let error =
                test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e1", "doing"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_reason_required() {
            assert_eq!(act().2.code, ErrorCode::ReasonRequired);
        }

        #[test]
        fn then_the_entry_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1"), ("todo".to_owned(), 1));
        }
    }

    #[test]
    fn when_the_same_mark_is_set_again_then_it_is_refused_as_no_change() {
        let (mut test, workspace, session) = setup_marked();

        let error = test.write_err(|tx| {
            workflow::set_transition(
                tx,
                &workspace,
                &session,
                "flow",
                Some("todo"),
                "doing",
                true,
            )
        });

        assert_eq!(error.code, ErrorCode::NoChange);
    }

    #[test]
    fn when_the_mark_is_cleared_then_a_move_along_it_needs_no_reason() {
        let (mut test, workspace, session) = setup_marked();
        test.write(|tx| {
            workflow::set_transition(
                tx,
                &workspace,
                &session,
                "flow",
                Some("todo"),
                "doing",
                false,
            )
        });

        let moved = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "doing"));

        assert_eq!(moved.status, "doing");
    }
}

mod given_a_transition_added_as_requiring_a_reason {
    use super::*;

    #[test]
    fn when_the_workflow_is_read_then_the_transition_requires_a_reason() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            workflow::add_transition(tx, &workspace, &session, "flow", Some("todo"), "done", true)
        });

        let found = test.read(|tx| workflow::get(tx, &workspace, "flow"));

        assert!(
            found
                .transitions
                .iter()
                .any(|t| t.from.as_deref() == Some("todo") && t.to == "done" && t.requires_reason)
        );
    }
}

mod given_a_specific_and_an_any_transition_to_the_same_status {
    use super::*;

    /// todo -> doing exists; an any -> doing transition is added.
    fn setup_both(
        any_requires: bool,
        specific_requires: bool,
    ) -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            workflow::add_transition(
                tx,
                &workspace,
                &session,
                "flow",
                None,
                "doing",
                any_requires,
            )?;
            if specific_requires {
                workflow::set_transition(
                    tx,
                    &workspace,
                    &session,
                    "flow",
                    Some("todo"),
                    "doing",
                    true,
                )?;
            }
            Ok(())
        });
        (test, workspace, session)
    }

    #[test]
    fn when_only_the_any_transition_requires_a_reason_then_the_move_uses_the_specific_one_and_needs_none()
     {
        let (mut test, workspace, session) = setup_both(true, false);

        let moved = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "doing"));

        assert_eq!(moved.status, "doing");
    }

    #[test]
    fn when_only_the_specific_transition_requires_a_reason_then_the_move_is_refused_without_one() {
        let (mut test, workspace, session) = setup_both(false, true);

        let error = test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e1", "doing"));

        assert_eq!(error.code, ErrorCode::ReasonRequired);
    }
}

mod given_a_workflow_without_a_transition {
    use super::*;

    #[test]
    fn when_its_mark_is_set_then_it_is_refused_as_transition_not_found() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| {
            workflow::set_transition(tx, &workspace, &session, "flow", Some("todo"), "done", true)
        });

        assert_eq!(error.code, ErrorCode::TransitionNotFound);
    }
}

mod given_a_finished_entry {
    use super::*;

    /// e1 moved todo -> doing -> done, so it is at version 3; the workflow
    /// `other` has the status `open`.
    fn setup_finished() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            entry::set_status(tx, &workspace, &session, "e1", "doing")?;
            entry::set_status(tx, &workspace, &session, "e1", "done")?;
            workflow::create(tx, &workspace, &session, "other")?;
            workflow::add_status(
                tx,
                &workspace,
                &session,
                "other",
                NewStatus {
                    name: "open",
                    group: Some(ornotes_core::types::StatusGroup::Todo),
                    ..Default::default()
                },
            )
        });
        (test, workspace, session)
    }

    mod when_it_moves_to_another_workflow_without_a_reason {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_finished();
            let error = test.write_err(|tx| {
                entry::set_workflow(tx, &workspace, &session, "e1", "other", "open")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_reason_required() {
            assert_eq!(act().2.code, ErrorCode::ReasonRequired);
        }

        #[test]
        fn then_the_entry_keeps_its_status_and_version() {
            let (mut test, workspace, _) = act();
            assert_eq!(state(&mut test, &workspace, "e1"), ("done".to_owned(), 3));
        }
    }

    mod when_it_moves_to_another_workflow_with_a_reason {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace, session) = setup_finished();
            let why = reason("came back as a question");
            test.write(|tx| {
                entry::set_workflow_with(
                    tx,
                    &workspace,
                    &session,
                    "e1",
                    "other",
                    "open",
                    ChangeNotes::reason(&why),
                )
            });
            (test, workspace)
        }

        #[test]
        fn then_it_moves() {
            let (mut test, workspace) = act();
            assert_eq!(state(&mut test, &workspace, "e1").0, "open");
        }

        #[test]
        fn then_its_new_version_keeps_the_reason() {
            let (mut test, _) = act();
            assert_eq!(
                latest_reason(&mut test).as_deref(),
                Some("came back as a question")
            );
        }
    }
}

mod given_an_unfinished_entry {
    use super::*;

    #[test]
    fn when_it_moves_to_another_workflow_without_a_reason_then_it_moves() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            workflow::create(tx, &workspace, &session, "other")?;
            workflow::add_status(
                tx,
                &workspace,
                &session,
                "other",
                NewStatus {
                    name: "open",
                    group: Some(ornotes_core::types::StatusGroup::Todo),
                    ..Default::default()
                },
            )
        });

        let moved =
            test.write(|tx| entry::set_workflow(tx, &workspace, &session, "e1", "other", "open"));

        assert_eq!(moved.workflow, "other");
    }
}

mod given_a_new_baseline_workspace {
    use super::*;

    /// Session s1 holding e1 in `work`/`doing`.
    fn setup_baseline() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        add_entry(&mut test, &session, "ship", "work", "doing");
        (test, workspace, session)
    }

    #[test]
    fn when_an_entry_is_dropped_without_a_reason_then_it_is_refused_as_reason_required() {
        let (mut test, workspace, session) = setup_baseline();

        let error =
            test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e1", "dropped"));

        assert_eq!(error.code, ErrorCode::ReasonRequired);
    }

    #[test]
    fn when_a_question_is_dropped_without_a_reason_then_it_is_refused_as_reason_required() {
        let (mut test, workspace, session) = setup_baseline();
        add_entry(&mut test, &session, "ask", "question", "open");

        let error =
            test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e2", "dropped"));

        assert_eq!(error.code, ErrorCode::ReasonRequired);
    }

    #[test]
    fn when_a_done_entry_is_reopened_without_a_reason_then_it_is_refused_as_reason_required() {
        let (mut test, workspace, session) = setup_baseline();
        test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));

        let error = test.write_err(|tx| entry::set_status(tx, &workspace, &session, "e1", "doing"));

        assert_eq!(error.code, ErrorCode::ReasonRequired);
    }

    #[test]
    fn when_an_entry_is_finished_without_a_reason_then_it_moves() {
        let (mut test, workspace, session) = setup_baseline();

        let moved = test.write(|tx| entry::set_status(tx, &workspace, &session, "e1", "done"));

        assert_eq!(moved.status, "done");
    }
}
