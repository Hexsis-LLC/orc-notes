//! Workflow changes that move entries require a reason, kept on the
//! workflow change and on each moved entry's version, and a workflow change
//! that would change nothing is refused with `NO_CHANGE` (spec FR-029,
//! FR-037).

mod support;

use orcnotes_core::session::Session;
use orcnotes_core::types::{Reason, StatusGroup};
use orcnotes_core::workflow::{self, ChangeOptions, StatusChange};
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode, entry};
use support::{TestWorkspace, add_entry, mark_deleted, reason, start_session};

/// Session s1 holding e1 and e2 in `work`/`waiting`.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "one", "work", "waiting");
    add_entry(&mut test, &session, "two", "work", "waiting");
    (test, workspace, session)
}

/// The reason on the latest version of entry `id`.
fn version_reason(test: &mut TestWorkspace, id: &str) -> Option<String> {
    let number: i64 = id[1..].parse().unwrap();
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT v.reason FROM entry_versions v JOIN entries e ON e.id = v.entry_id
              WHERE e.number = ?1 ORDER BY v.version DESC LIMIT 1",
            [number],
            |row| row.get(0),
        )?)
    })
}

/// The reason on the latest change recorded for the workflow named `name`.
fn change_reason(test: &mut TestWorkspace, name: &str) -> Option<String> {
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT reason FROM workflow_changes WHERE workflow_name = ?1 ORDER BY id DESC LIMIT 1",
            [name],
            |row| row.get(0),
        )?)
    })
}

/// How many workflow changes are recorded.
fn change_count(test: &mut TestWorkspace) -> i64 {
    test.read(|tx| Ok(tx.query_row("SELECT COUNT(*) FROM workflow_changes", [], |r| r.get(0))?))
}

/// An entry's status and latest version.
fn state(test: &mut TestWorkspace, workspace: &Workspace, id: &str) -> (String, i64) {
    let found = test.read(|tx| entry::get(tx, workspace, id));
    (found.status, found.version)
}

mod given_entries_in_waiting {
    use super::*;

    mod when_waiting_is_merged_into_doing_with_a_reason {
        use super::*;

        fn act() -> TestWorkspace {
            let (mut test, workspace, session) = setup();
            let fold = reason("fold");
            test.write(|tx| {
                workflow::merge_status(tx, &workspace, &session, "work", "waiting", "doing", &fold)
            });
            test
        }

        #[test]
        fn then_the_workflow_change_carries_the_reason() {
            assert_eq!(change_reason(&mut act(), "work").as_deref(), Some("fold"));
        }

        #[test]
        fn then_each_moved_entrys_version_carries_the_reason() {
            let mut test = act();
            let reasons = [
                version_reason(&mut test, "e1"),
                version_reason(&mut test, "e2"),
            ];
            assert_eq!(reasons, [Some("fold".to_owned()), Some("fold".to_owned())]);
        }
    }

    mod when_waiting_is_merged_into_doing_without_a_reason {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                workflow::merge_status_with(
                    tx,
                    &workspace,
                    &session,
                    "work",
                    "waiting",
                    "doing",
                    ChangeOptions::default(),
                )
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
            assert_eq!(
                state(&mut test, &workspace, "e1"),
                ("waiting".to_owned(), 1)
            );
        }
    }

    #[test]
    fn when_waiting_is_removed_moving_entries_to_doing_with_a_reason_then_each_version_carries_it()
    {
        let (mut test, workspace, session) = setup();
        let why = reason("not used");

        test.write(|tx| {
            workflow::remove_status_with(
                tx,
                &workspace,
                &session,
                "work",
                "waiting",
                Some("doing"),
                ChangeOptions::reason(&why),
            )
        });

        assert_eq!(version_reason(&mut test, "e2").as_deref(), Some("not used"));
    }

    #[test]
    fn when_waiting_is_removed_moving_entries_without_a_reason_then_it_is_refused() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| {
            workflow::remove_status(tx, &workspace, &session, "work", "waiting", Some("doing"))
        });

        assert_eq!(error.code, ErrorCode::ReasonRequired);
    }

    #[test]
    fn when_work_is_deleted_moving_entries_to_check_with_a_reason_then_each_version_carries_it() {
        let (mut test, workspace, session) = setup();
        let why = reason("check covers it");

        test.write(|tx| {
            workflow::delete_with(
                tx,
                &workspace,
                &session,
                "work",
                Some(("check", "todo")),
                ChangeOptions::reason(&why),
            )
        });

        assert_eq!(
            version_reason(&mut test, "e1").as_deref(),
            Some("check covers it")
        );
    }

    #[test]
    fn when_work_is_deleted_moving_entries_with_a_reason_then_its_change_carries_it() {
        let (mut test, workspace, session) = setup();
        let why = reason("check covers it");

        test.write(|tx| {
            workflow::delete_with(
                tx,
                &workspace,
                &session,
                "work",
                Some(("check", "todo")),
                ChangeOptions::reason(&why),
            )
        });

        assert_eq!(
            change_reason(&mut test, "work").as_deref(),
            Some("check covers it")
        );
    }

    #[test]
    fn when_work_is_deleted_moving_entries_without_a_reason_then_it_is_refused() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| {
            workflow::delete(tx, &workspace, &session, "work", Some(("check", "todo")))
        });

        assert_eq!(error.code, ErrorCode::ReasonRequired);
    }

    mod when_they_move_to_check_with_a_reason {
        use super::*;

        fn act() -> TestWorkspace {
            let (mut test, workspace, session) = setup();
            let why = reason("belongs in check");
            test.write(|tx| {
                workflow::move_entries(
                    tx,
                    &workspace,
                    &session,
                    ("work", "waiting"),
                    ("check", "doing"),
                    &why,
                )
            });
            test
        }

        #[test]
        fn then_each_moved_entrys_version_carries_the_reason() {
            assert_eq!(
                version_reason(&mut act(), "e2").as_deref(),
                Some("belongs in check")
            );
        }

        #[test]
        fn then_the_change_in_each_workflow_carries_the_reason() {
            let mut test = act();
            let reasons = [
                change_reason(&mut test, "work"),
                change_reason(&mut test, "check"),
            ];
            assert_eq!(
                reasons,
                [
                    Some("belongs in check".to_owned()),
                    Some("belongs in check".to_owned())
                ]
            );
        }
    }

    #[test]
    fn when_they_move_without_a_reason_then_it_is_refused() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| {
            workflow::move_entries_with(
                tx,
                &workspace,
                &session,
                ("work", "waiting"),
                ("check", "doing"),
                ChangeOptions::default(),
            )
        });

        assert_eq!(error.code, ErrorCode::ReasonRequired);
    }

    mod when_they_move_to_their_own_status {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                workflow::move_entries(
                    tx,
                    &workspace,
                    &session,
                    ("work", "waiting"),
                    ("work", "waiting"),
                    &moved(),
                )
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().2.code, ErrorCode::NoChange);
        }

        #[test]
        fn then_no_workflow_change_is_recorded() {
            let (mut test, _, _) = act();
            assert_eq!(change_count(&mut test), 0);
        }
    }

    #[test]
    fn when_waiting_is_set_to_its_own_group_then_it_is_refused_with_no_change() {
        let (mut test, workspace, session) = setup();
        let change = StatusChange {
            group: Some(StatusGroup::Waiting),
            ..Default::default()
        };

        let error = test.write_err(|tx| {
            workflow::set_status(tx, &workspace, &session, "work", "waiting", change)
        });

        assert_eq!(error.code, ErrorCode::NoChange);
    }

    #[test]
    fn when_waiting_is_set_to_its_own_values_then_no_version_is_written() {
        let (mut test, workspace, session) = setup();
        let change = StatusChange {
            group: Some(StatusGroup::Waiting),
            needs_human: Some(false),
            requires_reason: Some(false),
            position: Some(3),
            ..Default::default()
        };

        test.write_err(|tx| {
            workflow::set_status(tx, &workspace, &session, "work", "waiting", change)
        });

        assert_eq!(state(&mut test, &workspace, "e1").1, 1);
    }

    #[test]
    fn when_waiting_is_set_with_nothing_to_change_then_it_is_refused_with_no_change() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| {
            workflow::set_status(
                tx,
                &workspace,
                &session,
                "work",
                "waiting",
                StatusChange::default(),
            )
        });

        assert_eq!(error.code, ErrorCode::NoChange);
    }

    #[test]
    fn when_waiting_is_set_to_its_own_group_and_a_new_position_then_it_moves() {
        let (mut test, workspace, session) = setup();
        let change = StatusChange {
            group: Some(StatusGroup::Waiting),
            position: Some(1),
            ..Default::default()
        };

        let changed = test
            .write(|tx| workflow::set_status(tx, &workspace, &session, "work", "waiting", change));

        assert_eq!(changed.status_names()[0], "waiting");
    }
}

mod given_a_status_with_only_a_deleted_entry {
    use super::*;

    #[test]
    fn when_its_entries_move_then_it_is_refused_with_no_change() {
        let (mut test, workspace, session) = setup();
        add_entry(&mut test, &session, "gone", "work", "todo");
        mark_deleted(&mut test, 3);

        let error = test.write_err(|tx| {
            workflow::move_entries(
                tx,
                &workspace,
                &session,
                ("work", "todo"),
                ("work", "doing"),
                &moved(),
            )
        });

        assert_eq!(error.code, ErrorCode::NoChange);
    }
}

mod given_an_empty_status {
    use super::*;

    mod when_its_entries_move_with_a_reason {
        use super::*;

        fn act() -> (TestWorkspace, Error) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                workflow::move_entries(
                    tx,
                    &workspace,
                    &session,
                    ("work", "doing"),
                    ("check", "doing"),
                    &moved(),
                )
            });
            (test, error)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().1.code, ErrorCode::NoChange);
        }

        #[test]
        fn then_no_workflow_change_is_recorded() {
            let (mut test, _) = act();
            assert_eq!(change_count(&mut test), 0);
        }
    }

    #[test]
    fn when_it_is_removed_without_a_target_or_a_reason_then_it_is_gone() {
        let (mut test, workspace, session) = setup();

        let changed = test
            .write(|tx| workflow::remove_status(tx, &workspace, &session, "work", "doing", None));

        assert!(changed.status("doing").is_err());
    }
}

mod given_the_baseline_workflows {
    use super::*;

    mod when_work_is_renamed_to_its_own_name {
        use super::*;

        fn act() -> (TestWorkspace, Error) {
            let (mut test, workspace, session) = setup();
            let error =
                test.write_err(|tx| workflow::rename(tx, &workspace, &session, "work", "work"));
            (test, error)
        }

        #[test]
        fn then_it_is_refused_with_no_change() {
            assert_eq!(act().1.code, ErrorCode::NoChange);
        }

        #[test]
        fn then_no_workflow_change_is_recorded() {
            let (mut test, _) = act();
            assert_eq!(change_count(&mut test), 0);
        }
    }

    #[test]
    fn when_work_is_renamed_to_its_name_in_another_case_then_it_is_renamed() {
        let (mut test, workspace, session) = setup();

        let renamed = test.write(|tx| workflow::rename(tx, &workspace, &session, "work", "Work"));

        assert_eq!(renamed.name, "Work");
    }

    #[test]
    fn when_a_status_is_renamed_to_its_own_name_then_it_is_refused_with_no_change() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| {
            workflow::rename_status(tx, &workspace, &session, "work", "doing", "doing")
        });

        assert_eq!(error.code, ErrorCode::NoChange);
    }
}

/// A reason for a move, for the tests where it isn't the point.
fn moved() -> Reason {
    reason("reshaping the workflow")
}

mod given_doing_to_waiting_requires_a_reason_and_doing_to_needs_human_does_not {
    use super::*;

    /// Session s1 in the baseline, with `doing -> waiting` marked as
    /// requiring a reason; `doing -> needs-human` isn't marked.
    fn setup_marked() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        test.write(|tx| {
            workflow::set_transition(
                tx,
                &workspace,
                &session,
                "work",
                Some("doing"),
                "waiting",
                true,
            )
        });
        (test, workspace, session)
    }

    mod when_waiting_is_merged_into_needs_human {
        use super::*;

        fn act() -> (TestWorkspace, workflow::Workflow) {
            let (mut test, workspace, session) = setup_marked();
            let fold = reason("fold");
            let merged = test.write(|tx| {
                workflow::merge_status(
                    tx,
                    &workspace,
                    &session,
                    "work",
                    "waiting",
                    "needs-human",
                    &fold,
                )
            });
            (test, merged)
        }

        #[test]
        fn then_doing_to_needs_human_requires_a_reason() {
            let (_, merged) = act();
            let marked = merged
                .transitions
                .iter()
                .find(|transition| {
                    transition.from.as_deref() == Some("doing") && transition.to == "needs-human"
                })
                .map(|transition| transition.requires_reason);
            assert_eq!(marked, Some(true));
        }

        #[test]
        fn then_the_workflow_change_records_the_kept_mark() {
            let (mut test, _) = act();
            let change: String = test.read(|tx| {
                Ok(tx.query_row(
                    "SELECT change FROM workflow_changes ORDER BY id DESC LIMIT 1",
                    [],
                    |row| row.get(0),
                )?)
            });
            let change: serde_json::Value = serde_json::from_str(&change).unwrap();
            assert_eq!(
                change["kept_requires_reason"],
                serde_json::json!(["doing -> needs-human"])
            );
        }
    }
}

mod given_the_baseline_where_dropped_requires_a_reason_and_done_does_not {
    use super::*;

    mod when_dropped_is_merged_into_done {
        use super::*;

        /// Merges `dropped` into `done` of `work`, which redirects
        /// `any -> dropped` into `any -> done`.
        fn act() -> (TestWorkspace, Workspace, Session, workflow::Workflow) {
            let (mut test, workspace, session) = setup();
            let fold = reason("fold");
            let merged = test.write(|tx| {
                workflow::merge_status(tx, &workspace, &session, "work", "dropped", "done", &fold)
            });
            (test, workspace, session, merged)
        }

        #[test]
        fn then_any_to_done_requires_a_reason() {
            let (_, _, _, merged) = act();
            let marked = merged
                .transitions
                .iter()
                .find(|transition| transition.from.is_none() && transition.to == "done")
                .map(|transition| transition.requires_reason);
            assert_eq!(marked, Some(true));
        }

        #[test]
        fn then_the_workflow_change_records_the_kept_mark() {
            let (mut test, _, _, _) = act();
            let change: String = test.read(|tx| {
                Ok(tx.query_row(
                    "SELECT change FROM workflow_changes ORDER BY id DESC LIMIT 1",
                    [],
                    |row| row.get(0),
                )?)
            });
            let change: serde_json::Value = serde_json::from_str(&change).unwrap();
            assert!(
                change["kept_requires_reason"]
                    .as_array()
                    .unwrap()
                    .contains(&serde_json::json!("any -> done")),
                "{change}"
            );
        }

        #[test]
        fn then_moving_an_entry_from_todo_to_done_without_a_reason_is_refused_as_reason_required() {
            let (mut test, workspace, session, _) = act();
            add_entry(&mut test, &session, "three", "work", "todo");
            let error = test
                .write_err(|tx| crate::support::set_status(tx, &workspace, &session, "e3", "done"));
            assert_eq!(error.code, ErrorCode::ReasonRequired);
        }
    }
}
