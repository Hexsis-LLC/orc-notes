//! Schema 15: each workflow change records the global IDs of the rows it
//! touches as `ids`, and the migration gives each history row from before
//! the IDs it can resolve unambiguously, walking each standing workflow's
//! changes back from its statuses now (ADR 0030, round 11 of #268's
//! review). It adds no column, backs up first, and leaves a row it can't
//! resolve to be matched by name.

use orcnotes_core::Store;
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use rusqlite::Connection;
use serde_json::Value;

/// Each history row schema 14 left, by `id`: the workflow `work`, whose
/// status `review` was added, set, then renamed `doing`; whose status
/// `parked` was added and removed into `todo`; with a transition added from
/// any status to `doing`; and the change of a workflow `gone` since deleted.
const CHANGES: &[(i64, Option<i64>, &str, &str)] = &[
    (1, Some(1), "work", r#"{"action":"create","name":"work"}"#),
    (
        2,
        Some(1),
        "work",
        r#"{"action":"add_status","group":"in_progress","status":"review"}"#,
    ),
    (
        3,
        Some(1),
        "work",
        r#"{"action":"set_status","needs_human":true,"status":"review"}"#,
    ),
    (
        4,
        Some(1),
        "work",
        r#"{"action":"rename_status","from":"review","to":"doing"}"#,
    ),
    (
        5,
        Some(1),
        "work",
        r#"{"action":"add_status","group":"waiting","status":"parked"}"#,
    ),
    (
        6,
        Some(1),
        "work",
        r#"{"action":"remove_status","move_to":"todo","status":"parked"}"#,
    ),
    (
        7,
        Some(1),
        "work",
        r#"{"action":"add_transition","from":"any","requires_reason":false,"to":"doing"}"#,
    ),
    (8, None, "gone", r#"{"action":"delete","name":"gone"}"#),
];

/// A database as schema 14 left it: the workspace `kept`, the session s1,
/// the workflow `work` with the statuses `todo`, `doing` and `done`, and
/// [`CHANGES`].
fn schema_14() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    orcnotes_core::sync::scope::register(&conn).unwrap();
    create_at_version(&conn, 14).unwrap();
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, created_at) VALUES (1, 'kept', 't');
         INSERT INTO sessions (id, workspace_id, name, harness, write_count, created_at, last_activity_at)
             VALUES (1, 1, 's1', 'claude-code', 7, 't', 't');
         INSERT INTO workflows (id, workspace_id, name, created_at) VALUES (1, 1, 'work', 't');
         INSERT INTO statuses (id, workflow_id, name, status_group, position)
             VALUES (1, 1, 'todo', 'todo', 0), (2, 1, 'doing', 'in_progress', 1),
                    (3, 1, 'done', 'done', 2);",
    )
    .unwrap();
    for (id, workflow, name, change) in CHANGES {
        conn.execute(
            "INSERT INTO workflow_changes (id, workspace_id, workflow_id, workflow_name, session_id, change, changed_at)
             VALUES (?1, 1, ?2, ?3, 1, ?4, 't')",
            rusqlite::params![id, workflow, name, change],
        )
        .unwrap();
    }
    dir
}

fn act() -> (tempfile::TempDir, Store) {
    let dir = schema_14();
    let store = Store::open(dir.path()).unwrap();
    (dir, store)
}

/// The change of the history row `id`.
fn change(store: &Store, id: i64) -> Value {
    let text: String = store
        .connection()
        .query_row(
            "SELECT change FROM workflow_changes WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The `ids` field `field` of the history rows `ids`, null where absent.
fn ids_of(store: &Store, ids: &[i64], field: &str) -> Vec<Value> {
    ids.iter()
        .map(|id| change(store, *id)["ids"][field].clone())
        .collect()
}

fn gid(store: &Store, table: &str, id: i64) -> Value {
    store
        .connection()
        .query_row(
            &format!("SELECT gid FROM {table} WHERE id = ?1"),
            [id],
            |row| row.get::<_, String>(0),
        )
        .map(Value::from)
        .unwrap()
}

mod given_a_schema_14_database_with_workflow_history {
    use super::*;

    mod when_the_store_opens {
        use super::*;

        #[test]
        fn then_it_reaches_this_builds_schema() {
            let (_dir, store) = act();

            let version: i64 = store
                .connection()
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap();
            assert_eq!(version, SCHEMA_VERSION);
        }

        #[test]
        fn then_every_change_of_the_standing_workflow_names_it_by_its_global_id() {
            let (_dir, store) = act();

            let workflow = gid(&store, "workflows", 1);
            assert_eq!(
                ids_of(&store, &[1, 2, 3, 4, 5, 6, 7], "workflow"),
                vec![workflow; 7]
            );
        }

        #[test]
        fn then_each_change_of_a_status_renamed_since_names_it_by_its_global_id() {
            let (_dir, store) = act();

            let doing = gid(&store, "statuses", 2);
            assert_eq!(ids_of(&store, &[2, 3, 4], "status"), vec![doing; 3]);
        }

        #[test]
        fn then_each_change_of_a_status_removed_since_names_it_by_its_name_alone() {
            let (_dir, store) = act();

            assert_eq!(ids_of(&store, &[5, 6], "status"), vec![Value::Null; 2]);
        }

        #[test]
        fn then_a_removals_move_to_names_its_status_by_its_global_id() {
            let (_dir, store) = act();

            assert_eq!(
                ids_of(&store, &[6], "move_to"),
                vec![gid(&store, "statuses", 1)]
            );
        }

        #[test]
        fn then_a_transitions_change_names_the_status_it_goes_to_by_its_global_id() {
            let (_dir, store) = act();

            assert_eq!(ids_of(&store, &[7], "to"), vec![gid(&store, "statuses", 2)]);
        }

        #[test]
        fn then_a_deleted_workflows_change_records_no_ids() {
            let (_dir, store) = act();

            assert_eq!(change(&store, 8).get("ids"), None);
        }

        #[test]
        fn then_each_change_without_its_ids_is_as_schema_14_held_it() {
            let (_dir, store) = act();

            let held: Vec<String> = CHANGES
                .iter()
                .map(|(id, ..)| {
                    let mut change = change(&store, *id);
                    change.as_object_mut().unwrap().remove("ids");
                    change.to_string()
                })
                .collect();
            let before: Vec<String> = CHANGES
                .iter()
                .map(|(.., text)| serde_json::from_str::<Value>(text).unwrap().to_string())
                .collect();
            assert_eq!(held, before);
        }

        #[test]
        fn then_a_backup_of_schema_14_is_written_beside_it() {
            let (dir, _store) = act();

            let backups = std::fs::read_dir(dir.path())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("orcnotes.db.backup-v14-")
                })
                .count();
            assert_eq!(backups, 1);
        }
    }
}
