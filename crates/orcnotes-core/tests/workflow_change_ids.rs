//! What a workflow change records of the rows it touches: their global
//! IDs, as `ids` beside the names, so a later share's redo matches them by
//! ID (ADR 0030, round 11 of #268's review).

mod support;

use orcnotes_core::session::Session;
use orcnotes_core::workflow;
use orcnotes_core::workspace::Workspace;
use serde_json::Value;
use support::{MOVE_REASON, TestWorkspace, reason, start_session};

fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    (test, workspace, session)
}

/// The `ids` of the workflow change written last.
fn last_ids(test: &TestWorkspace) -> Value {
    let text: String = test
        .test
        .store
        .connection()
        .query_row(
            "SELECT change FROM workflow_changes ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    serde_json::from_str::<Value>(&text).unwrap()["ids"].clone()
}

/// The global ID of the status `name` of the workflow `work`.
fn status_gid(test: &TestWorkspace, name: &str) -> String {
    test.test
        .store
        .connection()
        .query_row(
            "SELECT s.gid FROM statuses s JOIN workflows w ON w.id = s.workflow_id
              WHERE w.name = 'work' AND s.name = ?1",
            [name],
            |row| row.get(0),
        )
        .unwrap()
}

/// The global IDs of the statuses of `work`, sorted.
fn sorted_status_gids(test: &TestWorkspace) -> Vec<String> {
    let conn = test.test.store.connection();
    let mut stmt = conn
        .prepare(
            "SELECT s.gid FROM statuses s JOIN workflows w ON w.id = s.workflow_id
              WHERE w.name = 'work' ORDER BY s.gid",
        )
        .unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// The global IDs of the transitions of `work` from or to the status
/// `name`, sorted.
fn transition_gids(test: &TestWorkspace, name: &str) -> Vec<String> {
    let conn = test.test.store.connection();
    let mut stmt = conn
        .prepare(
            "SELECT t.gid FROM transitions t
               JOIN workflows w ON w.id = t.workflow_id
               JOIN statuses s ON s.id IN (t.from_status_id, t.to_status_id)
              WHERE w.name = 'work' AND s.name = ?1
              ORDER BY t.gid",
        )
        .unwrap();
    stmt.query_map([name], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn sorted(ids: &Value) -> Vec<String> {
    let mut gids: Vec<String> = ids
        .as_array()
        .unwrap()
        .iter()
        .map(|gid| gid.as_str().unwrap().to_owned())
        .collect();
    gids.sort();
    gids
}

mod given_the_baseline_work_workflow {
    use super::*;

    #[test]
    fn when_a_status_is_renamed_then_its_change_names_it_by_its_global_id() {
        let (mut test, workspace, session) = setup();
        let waiting = status_gid(&test, "waiting");

        test.write(|tx| {
            workflow::rename_status(tx, &workspace, &session, "work", "waiting", "parked")
        });

        assert_eq!(last_ids(&test)["status"], Value::from(waiting));
    }

    #[test]
    fn when_a_status_is_removed_then_its_change_names_each_transition_it_took_away() {
        let (mut test, workspace, session) = setup();
        let transitions = transition_gids(&test, "waiting");

        test.write(|tx| workflow::remove_status(tx, &workspace, &session, "work", "waiting", None));

        assert_eq!(sorted(&last_ids(&test)["transitions"]), transitions);
    }

    #[test]
    fn when_a_status_is_merged_then_its_change_names_each_transition_it_redirected() {
        let (mut test, workspace, session) = setup();
        let transitions = transition_gids(&test, "waiting");
        let why = reason(MOVE_REASON);

        test.write(|tx| {
            workflow::merge_status_with(
                tx,
                &workspace,
                &session,
                "work",
                "waiting",
                "needs-human",
                workflow::ChangeOptions {
                    human_notes: None,
                    reason: Some(&why),
                },
            )
        });

        assert_eq!(sorted(&last_ids(&test)["transitions"]), transitions);
    }

    /// Round 13 of #268's review, H1: `any -> dropped` redirected into
    /// `done` keeps its reason mark on `any -> done`.
    #[test]
    fn when_dropped_is_merged_into_done_then_its_change_names_the_transition_whose_mark_it_kept() {
        let (mut test, workspace, session) = setup();
        let fold = reason(MOVE_REASON);

        test.write(|tx| {
            workflow::merge_status(tx, &workspace, &session, "work", "dropped", "done", &fold)
        });

        let any_to_done: String = test
            .test
            .store
            .connection()
            .query_row(
                "SELECT t.gid FROM transitions t
                   JOIN workflows w ON w.id = t.workflow_id
                   JOIN statuses s ON s.id = t.to_status_id
                  WHERE w.name = 'work' AND s.name = 'done' AND t.from_status_id IS NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            sorted(&last_ids(&test)["kept_requires_reason"]),
            vec![any_to_done]
        );
    }

    /// Round 13 of #268's review, H1: `waiting` merged into `doing` keeps
    /// no mark, though `done -> doing` is marked.
    #[test]
    fn when_waiting_is_merged_into_doing_then_its_change_names_no_transition_whose_mark_it_kept() {
        let (mut test, workspace, session) = setup();
        let fold = reason(MOVE_REASON);

        test.write(|tx| {
            workflow::merge_status(tx, &workspace, &session, "work", "waiting", "doing", &fold)
        });

        assert_eq!(
            last_ids(&test)["kept_requires_reason"],
            serde_json::json!([])
        );
    }

    #[test]
    fn when_the_workflow_is_deleted_then_its_change_names_each_status_it_took_away() {
        let (mut test, workspace, session) = setup();
        let statuses = sorted_status_gids(&test);

        test.write(|tx| workflow::delete(tx, &workspace, &session, "work", None));

        assert_eq!(sorted(&last_ids(&test)["statuses"]), statuses);
    }

    #[test]
    fn when_a_status_is_removed_then_its_change_names_the_removed_status_by_its_global_id() {
        let (mut test, workspace, session) = setup();
        let waiting = status_gid(&test, "waiting");

        test.write(|tx| workflow::remove_status(tx, &workspace, &session, "work", "waiting", None));

        assert_eq!(last_ids(&test)["status"], Value::from(waiting));
    }
}

mod given_a_workflow_deleted_by_no_operation {
    use super::*;

    /// The global ID of a status of the deleted workflow.
    fn act() -> (TestWorkspace, String) {
        let (mut test, workspace, session) = setup();
        let waiting = status_gid(&test, "waiting");
        test.write(|tx| workflow::delete(tx, &workspace, &session, "work", None));
        (test, waiting)
    }

    /// Logs an unconfirmed operation whose undo log is `undo`.
    fn log_undo(test: &TestWorkspace, undo: &str) {
        orcnotes_core::sync::undo::log_unconfirmed(
            test.test.store.connection(),
            "op",
            "workspace",
            "machine",
            "workflow.delete",
            "2026-12-22T00:00:00Z",
            undo,
        )
        .unwrap();
    }

    fn is_final(test: &TestWorkspace, gid: &str) -> bool {
        workflow::final_removal_of(test.test.store.connection(), gid)
            .unwrap()
            .is_some()
    }

    #[test]
    fn then_its_removal_is_final() {
        let (test, waiting) = act();

        assert!(is_final(&test, &waiting));
    }

    #[test]
    fn when_an_undo_log_takes_its_history_row_back_then_its_removal_is_not_final() {
        let (test, waiting) = act();
        let row: i64 = test
            .test
            .store
            .connection()
            .query_row("SELECT MAX(id) FROM workflow_changes", [], |row| row.get(0))
            .unwrap();

        log_undo(
            &test,
            &serde_json::json!([format!(
                "DELETE FROM main.\"workflow_changes\" WHERE rowid = {row}"
            )])
            .to_string(),
        );

        assert!(!is_final(&test, &waiting));
    }

    #[test]
    fn when_an_undo_log_cannot_be_read_then_its_removal_is_final() {
        let (test, waiting) = act();

        log_undo(&test, "not JSON");

        assert!(is_final(&test, &waiting));
    }
}

mod given_a_change_with_ids {
    use super::*;

    #[test]
    fn when_its_text_is_read_without_them_then_it_is_the_change_as_before() {
        let text = r#"{"action":"rename_status","from":"waiting","ids":{"status":"g1","workflow":"g0"},"to":"parked"}"#;

        let read = workflow::without_ids(text.to_owned());

        assert_eq!(
            read,
            r#"{"action":"rename_status","from":"waiting","to":"parked"}"#
        );
    }
}
