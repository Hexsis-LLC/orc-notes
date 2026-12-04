//! Schema 7: checklists, revisit times, retros, the refusal log, the context
//! check, and harness-session bindings (retro-findings FR-005, AC-003; ADR
//! 0021). The migration backs up first, keeps every row of the tables it
//! rebuilds, and invents nothing.

use orcnotes_core::Store;
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use rusqlite::Connection;

/// A database as schema 6 (Orc Notes 0.3.x with sync) left it: a workspace
/// with a workflow, the session s1 with a resume event, the entry e1, a
/// threshold change, and a checkpoint with one settled item.
fn schema_6() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    orcnotes_core::sync::scope::register(&conn).unwrap();
    create_at_version(&conn, 6).unwrap();
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, created_at) VALUES (1, 'kept', 't');
         INSERT INTO sessions (id, workspace_id, name, harness, write_count, created_at, last_activity_at)
             VALUES (1, 1, 's1', 'claude-code', 7, 't', 't');
         INSERT INTO session_events (id, session_id, kind, at) VALUES (3, 1, 'resumed', 'kept-time');
         INSERT INTO workflows (id, workspace_id, name, created_at) VALUES (1, 1, 'work', 't');
         INSERT INTO statuses (id, workflow_id, name, status_group, position)
             VALUES (1, 1, 'doing', 'in_progress', 1);
         INSERT INTO entries (id, workspace_id, number, session_id, workflow_id, status_id,
                              title, version, created_at, updated_at, checked_at)
             VALUES (1, 1, 1, 1, 1, 1, 'Kept entry', 1, 't', 't', 't');
         INSERT INTO workspace_setting_events (workspace_id, setting, old_value, new_value, user_said, session_id, at)
             VALUES (1, 'drift_after', NULL, 5, 'Five, please.', 1, 't');
         INSERT INTO checkpoints (id, session_id, number, opened_at, opened_by, opened_write_count)
             VALUES (1, 1, 1, 't', 'cadence', 1);
         INSERT INTO checkpoint_items (checkpoint_id, number, kind, entry_id, outcome, note, settled_at)
             VALUES (1, 1, 'next_step_stale', 1, 'still-current', 'kept note', 't');",
    )
    .unwrap();
    dir
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn user_version(conn: &Connection) -> i64 {
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap()
}

mod given_a_schema_6_database_holding_work {
    use super::*;

    mod when_the_store_opens {
        use super::*;

        fn act() -> (tempfile::TempDir, Store) {
            let dir = schema_6();
            let store = Store::open(dir.path()).unwrap();
            (dir, store)
        }

        #[test]
        fn then_it_reaches_the_current_schema() {
            let (_dir, store) = act();
            assert_eq!(user_version(store.connection()), SCHEMA_VERSION);
        }

        #[test]
        fn then_checkpoint_items_are_indexed_by_entry_and_kind() {
            let (_dir, store) = act();
            assert_eq!(
                count(
                    store.connection(),
                    "SELECT COUNT(*) FROM pragma_index_info('checkpoint_items_entry')
                      WHERE name IN ('entry_id', 'kind')"
                ),
                2
            );
        }

        #[test]
        fn then_it_backs_the_schema_6_database_up_first() {
            let (dir, _store) = act();
            let backups = std::fs::read_dir(dir.path())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(&format!("{DATABASE_FILE}.backup-v6-"))
                })
                .count();
            assert_eq!(backups, 1);
        }

        #[test]
        fn then_the_session_event_is_kept() {
            let (_dir, store) = act();
            let at: String = store
                .connection()
                .query_row("SELECT at FROM session_events WHERE id = 3", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(at, "kept-time");
        }

        #[test]
        fn then_the_threshold_change_is_kept_with_its_words() {
            let (_dir, store) = act();
            let said: String = store
                .connection()
                .query_row(
                    "SELECT user_said FROM workspace_setting_events WHERE setting = 'drift_after'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(said, "Five, please.");
        }

        #[test]
        fn then_the_checkpoint_item_is_kept_with_its_global_id() {
            let (_dir, store) = act();
            assert_eq!(
                count(
                    store.connection(),
                    "SELECT COUNT(*) FROM checkpoint_items WHERE note = 'kept note' AND gid IS NOT NULL"
                ),
                1
            );
        }

        #[test]
        fn then_no_entry_gains_a_revisit_time() {
            let (_dir, store) = act();
            assert_eq!(
                count(
                    store.connection(),
                    "SELECT COUNT(*) FROM entries WHERE revisit_at IS NOT NULL"
                ),
                0
            );
        }

        #[test]
        fn then_no_checklist_item_retro_or_refusal_is_invented() {
            let (_dir, store) = act();
            let rows: i64 = ["entry_checklist_items", "retros", "retro_links", "refusals"]
                .iter()
                .map(|table| count(store.connection(), &format!("SELECT COUNT(*) FROM {table}")))
                .sum();
            assert_eq!(rows, 0);
        }

        #[test]
        fn then_no_context_check_threshold_is_set() {
            let (_dir, store) = act();
            assert_eq!(
                count(
                    store.connection(),
                    "SELECT COUNT(*) FROM workspaces
                      WHERE context_check_every IS NOT NULL OR context_check_after_secs IS NOT NULL"
                ),
                0
            );
        }
    }

    mod when_rows_are_added_after_it_migrated {
        use super::*;

        fn act() -> (tempfile::TempDir, Store) {
            let dir = schema_6();
            let store = Store::open(dir.path()).unwrap();
            store
                .connection()
                .execute_batch(
                    "INSERT INTO entry_checklist_items (entry_id, number, text, state, added_at, added_session_id)
                         VALUES (1, 1, 'Run the tests', 'open', 't', 1);
                     INSERT INTO retros (session_id, number, summary, since, recorded_at)
                         VALUES (1, 1, 'First retro', 't', 't');
                     INSERT INTO checkpoint_items (checkpoint_id, number, kind, entry_id)
                         VALUES (1, 2, 'checklist_open', 1);
                     INSERT INTO session_events (session_id, kind, at) VALUES (1, 'context_checked', 't');",
                )
                .unwrap();
            (dir, store)
        }

        #[test]
        fn then_the_checklist_item_gets_a_global_id() {
            assert_eq!(
                count(
                    act().1.connection(),
                    "SELECT COUNT(*) FROM entry_checklist_items WHERE gid IS NOT NULL"
                ),
                1
            );
        }

        #[test]
        fn then_the_retro_gets_a_global_id() {
            assert_eq!(
                count(
                    act().1.connection(),
                    "SELECT COUNT(*) FROM retros WHERE gid IS NOT NULL"
                ),
                1
            );
        }

        #[test]
        fn then_the_checkpoint_item_of_a_new_kind_gets_a_global_id() {
            assert_eq!(
                count(
                    act().1.connection(),
                    "SELECT COUNT(*) FROM checkpoint_items WHERE kind = 'checklist_open' AND gid IS NOT NULL"
                ),
                1
            );
        }

        #[test]
        fn then_the_context_check_is_a_session_event() {
            assert_eq!(
                count(
                    act().1.connection(),
                    "SELECT COUNT(*) FROM session_events WHERE kind = 'context_checked'"
                ),
                1
            );
        }
    }
}

mod given_no_database {
    use super::*;

    #[test]
    fn when_the_store_opens_then_it_creates_the_newest_schema() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(user_version(store.connection()), SCHEMA_VERSION);
    }
}

mod given_the_rebuilt_history_tables {
    use super::*;

    #[test]
    fn then_each_keeps_its_sync_trigger() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(
            count(
                store.connection(),
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger'
                  AND name IN ('session_events_sync', 'workspace_setting_events_sync')"
            ),
            2
        );
    }
}

/// A schema 6 database with the workspace `kept` holding the baseline's
/// `check` workflow as it was before schema 7, and `changed` holding one
/// with an extra status.
fn schema_6_with_check_workflows() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    orcnotes_core::sync::scope::register(&conn).unwrap();
    create_at_version(&conn, 6).unwrap();
    let check = orcnotes_core::baseline::WORKFLOWS
        .iter()
        .find(|workflow| workflow.name == "check")
        .unwrap();
    for (workspace, name, extra) in [(1, "kept", false), (2, "changed", true)] {
        conn.execute(
            "INSERT INTO workspaces (id, name, created_at) VALUES (?1, ?2, 't')",
            rusqlite::params![workspace, name],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO workflows (id, workspace_id, name, created_at) VALUES (?1, ?1, 'check', 't')",
            [workspace],
        )
        .unwrap();
        for (position, status) in check.statuses.iter().enumerate() {
            conn.execute(
                "INSERT INTO statuses (workflow_id, name, status_group, needs_human, requires_reason, position)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![
                    workspace,
                    status.name,
                    status.group.as_str(),
                    status.needs_human,
                    status.requires_reason,
                    position as i64
                ],
            )
            .unwrap();
        }
        if extra {
            conn.execute(
                "INSERT INTO statuses (workflow_id, name, status_group, position)
                 VALUES (?1, 'review', 'in_progress', 9)",
                [workspace],
            )
            .unwrap();
        }
        for transition in check.transitions.iter().filter(|t| !t.reopen) {
            conn.execute(
                "INSERT INTO transitions (workflow_id, from_status_id, to_status_id, requires_reason)
                 VALUES (?1,
                         (SELECT id FROM statuses WHERE workflow_id = ?1 AND name = ?2),
                         (SELECT id FROM statuses WHERE workflow_id = ?1 AND name = ?3), ?4)",
                rusqlite::params![workspace, transition.from, transition.to, transition.requires_reason],
            )
            .unwrap();
        }
    }
    dir
}

/// Whether workspace `workspace`'s `check` workflow has a transition from
/// `done` to `todo`.
fn reopens(conn: &Connection, workspace: i64) -> bool {
    count(
        conn,
        &format!(
            "SELECT COUNT(*) FROM transitions t
               JOIN statuses f ON f.id = t.from_status_id JOIN statuses o ON o.id = t.to_status_id
              WHERE t.workflow_id = {workspace} AND f.name = 'done' AND o.name = 'todo'"
        ),
    ) == 1
}

mod given_schema_6_check_workflows_one_unchanged_and_one_changed {
    use super::*;

    mod when_the_store_opens {
        use super::*;

        fn act() -> (tempfile::TempDir, Store) {
            let dir = schema_6_with_check_workflows();
            let store = Store::open(dir.path()).unwrap();
            (dir, store)
        }

        #[test]
        fn then_the_unchanged_one_gains_the_reopen_transition() {
            assert!(reopens(act().1.connection(), 1));
        }

        #[test]
        fn then_the_changed_one_doesnt() {
            assert!(!reopens(act().1.connection(), 2));
        }

        #[test]
        fn then_each_addition_is_a_workflow_change_with_the_migrations_reason() {
            let (_dir, store) = act();
            assert_eq!(
                count(
                    store.connection(),
                    "SELECT COUNT(*) FROM workflow_changes
                      WHERE workflow_id = 1 AND session_id IS NULL
                        AND reason = 'Orc Notes 0.4.0 adds the baseline''s reopen transitions'"
                ),
                2
            );
        }
    }

    #[test]
    fn when_one_differs_only_in_a_check_within_rule_then_it_gains_the_reopen_transition() {
        let dir = schema_6_with_check_workflows();
        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        conn.execute(
            "UPDATE statuses SET check_within_secs = 3600 WHERE workflow_id = 1 AND name = 'doing'",
            [],
        )
        .unwrap();
        drop(conn);
        let store = Store::open(dir.path()).unwrap();
        assert!(reopens(store.connection(), 1));
    }
}
