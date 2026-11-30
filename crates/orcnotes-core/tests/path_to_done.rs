//! A workflow change can't leave an unfinished status with no path, along
//! transitions, to a done-group status (spec FR-036).

mod support;

use orcnotes_core::session::Session;
use orcnotes_core::types::{Reason, StatusGroup};
use orcnotes_core::workflow::{self, ChangeOptions, NewStatus, StatusChange, Workflow};
use orcnotes_core::workspace::{InitSource, Workspace};
use orcnotes_core::{Error, ErrorCode};
use std::sync::LazyLock;
use support::{MOVE_REASON, TestWorkspace, add_done_entry, build_workflow, reason, start_session};

/// Session s1 in a workspace created from the Baseline.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    (test, workspace, session)
}

/// The Baseline's `work` without its transition from any status to
/// `dropped`, so every unfinished status reaches done only through
/// doing -> done.
fn setup_without_any() -> (TestWorkspace, Workspace, Session) {
    let (mut test, workspace, session) = setup();
    test.write(|tx| workflow::remove_transition(tx, &workspace, &session, "work", None, "dropped"));
    (test, workspace, session)
}

/// The statuses a refusal names in `details.statuses`.
fn stranded(error: &Error) -> Vec<String> {
    error.details.as_ref().unwrap()["statuses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|status| status.as_str().unwrap().to_owned())
        .collect()
}

fn work(test: &mut TestWorkspace, workspace: &Workspace) -> Workflow {
    test.read(|tx| workflow::get(tx, workspace, "work"))
}

fn new_status(name: &str, group: StatusGroup) -> NewStatus<'_> {
    NewStatus {
        name,
        group: Some(group),
        ..Default::default()
    }
}

mod given_the_baseline {
    use super::*;

    #[test]
    fn then_no_workflow_has_a_status_without_a_path_to_done() {
        let (mut test, workspace, _) = setup();

        let workflows = test.read(|tx| workflow::list(tx, &workspace));

        assert!(workflows.iter().all(|found| found.stranded().is_empty()));
    }

    #[test]
    fn when_its_transition_from_any_status_to_dropped_is_removed_then_it_is_allowed() {
        let (mut test, workspace, session) = setup();

        let changed = test.write(|tx| {
            workflow::remove_transition(tx, &workspace, &session, "work", None, "dropped")
        });

        assert!(changed.stranded().is_empty());
    }
}

mod given_work_whose_only_way_to_done_is_from_doing {
    use super::*;

    mod when_doing_to_done_is_removed {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_without_any();
            let error = test.write_err(|tx| {
                workflow::remove_transition(tx, &workspace, &session, "work", Some("doing"), "done")
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_no_path_to_done() {
            assert_eq!(act().2.code, ErrorCode::NoPathToDone);
        }

        #[test]
        fn then_the_details_name_waiting() {
            assert!(stranded(&act().2).contains(&"waiting".to_owned()));
        }

        #[test]
        fn then_the_refusal_names_waiting() {
            assert!(act().2.message.contains("'waiting'"));
        }

        #[test]
        fn then_the_transition_stays() {
            let (mut test, workspace, _) = act();
            assert!(
                work(&mut test, &workspace)
                    .allowed_from("doing")
                    .contains(&"done".to_owned())
            );
        }
    }

    mod when_a_status_is_added {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_without_any();
            let error = test.write_err(|tx| {
                workflow::add_status(
                    tx,
                    &workspace,
                    &session,
                    "work",
                    new_status("parked", StatusGroup::Waiting),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_naming_only_the_new_status() {
            assert_eq!(stranded(&act().2), ["parked"]);
        }

        #[test]
        fn then_the_status_is_not_added() {
            let (mut test, workspace, _) = act();
            assert!(work(&mut test, &workspace).status("parked").is_err());
        }
    }

    #[test]
    fn when_a_done_status_is_added_then_it_is_allowed() {
        let (mut test, workspace, session) = setup_without_any();

        let changed = test.write(|tx| {
            workflow::add_status(
                tx,
                &workspace,
                &session,
                "work",
                new_status("shipped", StatusGroup::Done),
            )
        });

        assert!(changed.status("shipped").is_ok());
    }

    mod when_done_is_regrouped_as_in_progress {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_without_any();
            let change = StatusChange {
                group: Some(StatusGroup::InProgress),
                ..Default::default()
            };
            let error = test.write_err(|tx| {
                workflow::set_status(tx, &workspace, &session, "work", "done", change)
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_naming_done() {
            assert!(stranded(&act().2).contains(&"done".to_owned()));
        }

        #[test]
        fn then_done_stays_in_the_done_group() {
            let (mut test, workspace, _) = act();
            assert_eq!(
                work(&mut test, &workspace).status("done").unwrap().group,
                StatusGroup::Done
            );
        }
    }

    mod when_done_holding_a_finished_entry_is_merged_into_doing {
        use super::*;

        /// The refusal, the workflow after it, and the finished entry's
        /// version before and after.
        fn act() -> (Error, Workflow, i64, i64) {
            let (mut test, workspace, session) = setup_without_any();
            let done = add_done_entry(&mut test, &session, "shipped", "work");
            let error = test.write_err(|tx| {
                workflow::merge_status_with(
                    tx,
                    &workspace,
                    &session,
                    "work",
                    "done",
                    "doing",
                    moving(),
                )
            });
            let after = test.read(|tx| orcnotes_core::entry::get(tx, &workspace, &done.id));
            (
                error,
                work(&mut test, &workspace),
                done.version,
                after.version,
            )
        }

        #[test]
        fn then_it_is_refused_as_no_path_to_done() {
            assert_eq!(act().0.code, ErrorCode::NoPathToDone);
        }

        #[test]
        fn then_done_stays() {
            assert!(act().1.status("done").is_ok());
        }

        #[test]
        fn then_the_finished_entry_keeps_its_version() {
            let (_, _, before, after) = act();
            assert_eq!(after, before);
        }
    }

    mod when_done_is_removed {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup_without_any();
            let error = test.write_err(|tx| {
                workflow::remove_status(tx, &workspace, &session, "work", "done", None)
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_no_path_to_done() {
            assert_eq!(act().2.code, ErrorCode::NoPathToDone);
        }

        #[test]
        fn then_done_stays() {
            let (mut test, workspace, _) = act();
            assert!(work(&mut test, &workspace).status("done").is_ok());
        }
    }
}

mod given_an_empty_workflow {
    use super::*;

    /// Session s1 in an empty workspace holding the empty workflow `flow`.
    fn setup_empty() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::with_source(InitSource::Empty);
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        test.write(|tx| workflow::create(tx, &workspace, &session, "flow"));
        (test, workspace, session)
    }

    mod when_an_unfinished_status_is_added_first {
        use super::*;

        fn act() -> Error {
            let (mut test, workspace, session) = setup_empty();
            test.write_err(|tx| {
                workflow::add_status(
                    tx,
                    &workspace,
                    &session,
                    "flow",
                    new_status("todo", StatusGroup::Todo),
                )
            })
        }

        #[test]
        fn then_it_is_refused_as_no_path_to_done() {
            assert_eq!(act().code, ErrorCode::NoPathToDone);
        }

        #[test]
        fn then_the_refusal_says_to_add_the_done_status_first() {
            assert!(act().message.contains("add its done status first"));
        }
    }

    #[test]
    fn when_it_is_built_done_status_first_then_no_status_lacks_a_path_to_done() {
        let (mut test, workspace, session) = setup_empty();

        let built = test.write(|tx| {
            let done = new_status("done", StatusGroup::Done);
            workflow::add_status(tx, &workspace, &session, "flow", done)?;
            workflow::add_transition(tx, &workspace, &session, "flow", None, "done", false)?;
            for (name, group) in [
                ("todo", StatusGroup::Todo),
                ("doing", StatusGroup::InProgress),
            ] {
                workflow::add_status(tx, &workspace, &session, "flow", new_status(name, group))?;
            }
            for (from, to) in [("todo", "doing"), ("doing", "done")] {
                workflow::add_transition(tx, &workspace, &session, "flow", Some(from), to, false)?;
            }
            workflow::remove_transition(tx, &workspace, &session, "flow", None, "done")
        });

        assert!(built.stranded().is_empty());
    }
}

mod given_a_workflow_already_without_a_path_to_done {
    use super::*;

    /// `flow` with `todo`, `doing`, and `done` and only todo -> doing, as a
    /// workflow written before the rule may be: both unfinished statuses
    /// lack a path to done.
    fn setup_stranded() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::with_source(InitSource::Empty);
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        test.write(|tx| {
            build_workflow(
                tx,
                &workspace,
                &session,
                "flow",
                &[
                    ("todo", StatusGroup::Todo),
                    ("doing", StatusGroup::InProgress),
                    ("done", StatusGroup::Done),
                ],
                &[(Some("todo"), "doing"), (Some("doing"), "done")],
            )
        });
        test.write(|tx| {
            tx.execute(
                "DELETE FROM transitions WHERE to_status_id =
                   (SELECT id FROM statuses WHERE name = 'done')",
                [],
            )?;
            Ok(())
        });
        (test, workspace, session)
    }

    #[test]
    fn when_a_transition_toward_done_is_added_then_it_is_allowed() {
        let (mut test, workspace, session) = setup_stranded();

        let changed = test.write(|tx| {
            workflow::add_transition(
                tx,
                &workspace,
                &session,
                "flow",
                Some("doing"),
                "done",
                false,
            )
        });

        assert!(changed.stranded().is_empty());
    }

    #[test]
    fn when_a_status_is_renamed_then_it_is_allowed() {
        let (mut test, workspace, session) = setup_stranded();

        let changed = test
            .write(|tx| workflow::rename_status(tx, &workspace, &session, "flow", "doing", "busy"));

        assert!(changed.status("busy").is_ok());
    }
}

/// The reason the workflow changes here give, for those that move entries.
static WHY: LazyLock<Reason> = LazyLock::new(|| reason(MOVE_REASON));

/// Options carrying a reason, for a change that moves entries.
fn moving() -> ChangeOptions<'static> {
    ChangeOptions::reason(&WHY)
}
