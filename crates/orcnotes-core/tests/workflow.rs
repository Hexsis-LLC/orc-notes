mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::session::Session;
use orcnotes_core::types::StatusGroup;
use orcnotes_core::workflow::{self, NewStatus, StatusChange};
use orcnotes_core::workspace::Workspace;
use support::{
    MOVE_REASON, TestWorkspace, delete_moving, entry_state, human_notes, insert_entry, reason,
    remove_status_moving, start_session,
};

fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    (test, workspace, session)
}

mod given_the_baseline_work_workflow {
    use super::*;

    #[test]
    fn when_a_status_is_added_after_doing_then_it_comes_right_after_doing() {
        let (mut test, workspace, session) = setup();

        let workflow = test.write(|tx| {
            workflow::add_status(
                tx,
                &workspace,
                &session,
                "work",
                NewStatus {
                    name: "review",
                    group: Some(StatusGroup::InProgress),
                    after: Some("doing"),
                    ..Default::default()
                },
            )
        });

        let names = workflow.status_names();
        let doing = names.iter().position(|name| name == "doing").unwrap();
        assert_eq!(names[doing + 1], "review");
    }

    #[test]
    fn when_a_status_is_added_then_its_any_status_transition_to_dropped_covers_it() {
        let (mut test, workspace, session) = setup();

        let workflow = test.write(|tx| {
            workflow::add_status(
                tx,
                &workspace,
                &session,
                "work",
                NewStatus {
                    name: "parked",
                    group: Some(StatusGroup::Waiting),
                    ..Default::default()
                },
            )
        });

        assert!(
            workflow
                .allowed_from("parked")
                .contains(&"dropped".to_owned())
        );
    }

    #[test]
    fn when_a_status_is_added_with_an_existing_name_then_it_is_refused() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| {
            workflow::add_status(
                tx,
                &workspace,
                &session,
                "work",
                NewStatus {
                    name: "Doing",
                    group: Some(StatusGroup::Todo),
                    ..Default::default()
                },
            )
        });

        assert_eq!(error.code, ErrorCode::StatusExists);
    }

    #[test]
    fn when_todo_is_asked_for_its_allowed_statuses_then_they_are_doing_and_dropped() {
        let (mut test, workspace, _) = setup();

        let workflow = test.read(|tx| workflow::get(tx, &workspace, "work"));

        assert_eq!(workflow.allowed_from("todo"), vec!["doing", "dropped"]);
    }

    #[test]
    fn when_a_workflow_with_its_name_is_created_then_it_is_refused() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| workflow::create(tx, &workspace, &session, "WORK"));

        assert_eq!(error.code, ErrorCode::WorkflowExists);
    }

    #[test]
    fn when_a_transition_is_added_then_the_workflow_history_records_it() {
        let (mut test, workspace, session) = setup();

        test.write(|tx| {
            workflow::add_transition(
                tx,
                &workspace,
                &session,
                "work",
                Some("todo"),
                "done",
                false,
            )
        });

        let changes: i64 = test
            .test
            .store
            .connection()
            .query_row(
                "SELECT COUNT(*) FROM workflow_changes WHERE change LIKE '%add_transition%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(changes, 1);
    }

    #[test]
    fn when_an_existing_transition_is_added_then_it_is_refused() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| {
            workflow::add_transition(
                tx,
                &workspace,
                &session,
                "work",
                Some("todo"),
                "doing",
                false,
            )
        });

        assert_eq!(error.code, ErrorCode::TransitionExists);
    }

    #[test]
    fn when_a_transition_is_removed_then_it_is_no_longer_allowed() {
        let (mut test, workspace, session) = setup();

        let workflow = test.write(|tx| {
            workflow::remove_transition(tx, &workspace, &session, "work", Some("todo"), "doing")
        });

        assert!(!workflow.allowed_from("todo").contains(&"doing".to_owned()));
    }
}

mod given_entries_in_the_waiting_status {
    use super::*;

    fn setup_entries() -> (TestWorkspace, Workspace, Session, Vec<i64>) {
        let (mut test, workspace, session) = setup();
        let rows = test.write(|tx| {
            Ok(vec![
                insert_entry(tx, &workspace, &session, "work", "waiting", "one")?,
                insert_entry(tx, &workspace, &session, "work", "waiting", "two")?,
            ])
        });
        (test, workspace, session, rows)
    }

    mod when_waiting_is_removed_moving_its_entries_to_doing {
        use super::*;

        fn act() -> (TestWorkspace, Vec<i64>) {
            let (mut test, workspace, session, rows) = setup_entries();
            test.write(|tx| {
                remove_status_moving(tx, &workspace, &session, "work", "waiting", "doing")
            });
            (test, rows)
        }

        #[test]
        fn then_every_entry_is_in_doing() {
            let (test, rows) = act();
            let conn = test.test.store.connection();
            assert!(rows.iter().all(|row| entry_state(conn, *row).0 == "doing"));
        }

        #[test]
        fn then_every_entry_has_a_new_version() {
            let (test, rows) = act();
            let conn = test.test.store.connection();
            assert!(rows.iter().all(|row| entry_state(conn, *row).1 == 2));
        }
    }

    mod when_waiting_is_removed_moving_to_a_missing_status {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Vec<i64>, orcnotes_core::Error) {
            let (mut test, workspace, session, rows) = setup_entries();
            let error = test.write_err(|tx| {
                remove_status_moving(tx, &workspace, &session, "work", "waiting", "nowhere")
            });
            (test, workspace, rows, error)
        }

        #[test]
        fn then_it_is_refused() {
            let (_, _, _, error) = act();
            assert_eq!(error.code, ErrorCode::StatusNotFound);
        }

        #[test]
        fn then_no_entry_changes() {
            let (test, _, rows, _) = act();
            let conn = test.test.store.connection();
            assert!(
                rows.iter()
                    .all(|row| entry_state(conn, *row) == ("waiting".to_owned(), 1))
            );
        }

        #[test]
        fn then_the_status_still_exists() {
            let (mut test, workspace, _, _) = act();
            let workflow = test.read(|tx| workflow::get(tx, &workspace, "work"));
            assert!(workflow.status("waiting").is_ok());
        }
    }

    #[test]
    fn when_waiting_is_removed_without_a_target_then_it_is_refused() {
        let (mut test, workspace, session, _) = setup_entries();

        let error = test.write_err(|tx| {
            workflow::remove_status(tx, &workspace, &session, "work", "waiting", None)
        });

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    mod when_waiting_is_merged_into_needs_human {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, Vec<i64>) {
            let (mut test, workspace, session, rows) = setup_entries();
            let notes = human_notes(r#"{"e1": "For a person.", "e2": "For a person."}"#);
            let why = reason(MOVE_REASON);
            let options = workflow::ChangeOptions {
                human_notes: Some(&notes),
                reason: Some(&why),
            };
            test.write(|tx| {
                workflow::merge_status_with(
                    tx,
                    &workspace,
                    &session,
                    "work",
                    "waiting",
                    "needs-human",
                    options,
                )
            });
            (test, workspace, rows)
        }

        #[test]
        fn then_its_entries_are_in_needs_human() {
            let (test, _, rows) = act();
            let conn = test.test.store.connection();
            assert!(
                rows.iter()
                    .all(|row| entry_state(conn, *row).0 == "needs-human")
            );
        }

        #[test]
        fn then_its_transitions_lead_from_needs_human() {
            let (mut test, workspace, _) = act();
            let workflow = test.read(|tx| workflow::get(tx, &workspace, "work"));
            assert!(
                workflow
                    .allowed_from("needs-human")
                    .contains(&"doing".to_owned())
            );
        }

        #[test]
        fn then_waiting_is_gone() {
            let (mut test, workspace, _) = act();
            let workflow = test.read(|tx| workflow::get(tx, &workspace, "work"));
            assert!(workflow.status("waiting").is_err());
        }
    }

    #[test]
    fn when_waiting_is_renamed_then_its_entries_get_a_version_naming_it() {
        let (mut test, workspace, session, rows) = setup_entries();

        test.write(|tx| {
            workflow::rename_status(tx, &workspace, &session, "work", "waiting", "blocked")
        });

        assert_eq!(
            entry_state(test.test.store.connection(), rows[0]),
            ("blocked".to_owned(), 2)
        );
    }

    #[test]
    fn when_waiting_is_regrouped_then_its_entries_get_a_new_version() {
        let (mut test, workspace, session, rows) = setup_entries();

        test.write(|tx| {
            workflow::set_status(
                tx,
                &workspace,
                &session,
                "work",
                "waiting",
                StatusChange {
                    group: Some(StatusGroup::InProgress),
                    ..Default::default()
                },
            )
        });

        assert_eq!(entry_state(test.test.store.connection(), rows[0]).1, 2);
    }

    #[test]
    fn when_they_move_to_the_check_workflow_then_they_are_in_its_status() {
        let (mut test, workspace, session, rows) = setup_entries();

        let moved = test.write(|tx| {
            workflow::move_entries(
                tx,
                &workspace,
                &session,
                ("work", "waiting"),
                ("check", "doing"),
                &reason(MOVE_REASON),
            )
        });

        assert_eq!(
            (moved, entry_state(test.test.store.connection(), rows[1]).0),
            (2, "doing".to_owned())
        );
    }

    #[test]
    fn when_the_workflow_is_deleted_without_a_target_then_it_is_refused() {
        let (mut test, workspace, session, _) = setup_entries();

        let error = test.write_err(|tx| workflow::delete(tx, &workspace, &session, "work", None));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_the_workflow_is_deleted_moving_entries_to_check_then_they_are_in_check() {
        let (mut test, workspace, session, rows) = setup_entries();

        test.write(|tx| delete_moving(tx, &workspace, &session, "work", ("check", "todo")));

        assert_eq!(entry_state(test.test.store.connection(), rows[0]).0, "todo");
    }
}
