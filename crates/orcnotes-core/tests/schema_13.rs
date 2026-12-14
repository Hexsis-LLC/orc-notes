//! Schema 13 (wake-triggers-deadlines FR-030, FR-031; ADR 0029): an
//! entry's wake trigger, park reason, and deadline, a workspace's deadline
//! warning, and the checkpoint items `deadline_near` and `deadline_passed`.
//! The migration backs up first and invents no park, trigger, or deadline;
//! the two tables it rebuilds to widen a `CHECK` keep every trigger and
//! index they had.

use orcnotes_core::Store;
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use rusqlite::Connection;

/// The time the writes of these tests are applied at.
const APPLIED: &str = "2026-12-14T10:00:00Z";

/// The tables schema 13 rebuilds.
const REBUILT: [&str; 2] = ["checkpoint_items", "workspace_setting_events"];

/// A database as schema 12 left it: the workspace `kept` with the session
/// s1, the workflow `work` with `todo` and `done`, the entry e1 with one
/// version, a checkpoint with an item about e1 settled, and one setting
/// change.
fn schema_12() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    orcnotes_core::sync::scope::register(&conn).unwrap();
    create_at_version(&conn, 12).unwrap();
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, created_at) VALUES (1, 'kept', 't');
         INSERT INTO sessions (id, workspace_id, name, harness, write_count, created_at, last_activity_at)
             VALUES (1, 1, 's1', 'claude-code', 7, 't', 't');
         INSERT INTO workflows (id, workspace_id, name, created_at) VALUES (1, 1, 'work', 't');
         INSERT INTO statuses (id, workflow_id, name, status_group, position)
             VALUES (1, 1, 'todo', 'todo', 1), (2, 1, 'done', 'done', 2);
         INSERT INTO entries (id, workspace_id, number, session_id, workflow_id, status_id, title,
                              version, created_at, updated_at, revisit_at)
             VALUES (1, 1, 1, 1, 1, 1, 'Ship it', 1, 't', 't', '2026-12-20T00:00:00Z');
         INSERT INTO entry_versions (entry_id, version, session_id, written_at, changed, snapshot)
             VALUES (1, 1, 1, 't', '[]', '{}');
         INSERT INTO checkpoints (id, session_id, number, opened_at, opened_by, opened_write_count)
             VALUES (1, 1, 1, 't', 'run', 7);
         INSERT INTO checkpoint_items (id, checkpoint_id, number, kind, entry_id, outcome, settled_at)
             VALUES (1, 1, 1, 'revisit_due', 1, 'still-current', 't');
         INSERT INTO workspace_setting_events (workspace_id, setting, old_value, new_value,
                                               user_said, session_id, at)
             VALUES (1, 'drift_after', 3, 5, 'Five.', 1, 't');",
    )
    .unwrap();
    dir
}

fn act() -> (tempfile::TempDir, Store) {
    let dir = schema_12();
    let store = Store::open(dir.path()).unwrap();
    (dir, store)
}

/// Runs `sql` as a write applied at [`APPLIED`].
fn write(conn: &Connection, sql: &str) {
    let (result, _) = orcnotes_core::sync::scope::record(APPLIED.to_owned(), None, || {
        Ok(conn.execute_batch(sql)?)
    });
    result.unwrap();
}

/// The triggers and indexes on `table`, by type and name, sorted.
fn schema_objects(conn: &Connection, table: &str) -> Vec<(String, String)> {
    let mut stmt = conn
        .prepare(
            "SELECT type, name FROM sqlite_master
              WHERE tbl_name = ?1 AND type IN ('trigger', 'index') AND sql IS NOT NULL
              ORDER BY type, name",
        )
        .unwrap();
    stmt.query_map([table], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// The triggers and indexes each rebuilt table had at schema 12.
fn objects_at_schema_12() -> Vec<Vec<(String, String)>> {
    let dir = schema_12();
    let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    REBUILT
        .iter()
        .map(|table| schema_objects(&conn, table))
        .collect()
}

mod given_a_schema_12_database {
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
        fn then_a_backup_of_schema_12_is_written_beside_it() {
            let (dir, _store) = act();
            let backups = std::fs::read_dir(dir.path())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("orcnotes.db.backup-v12-")
                })
                .count();
            assert_eq!(backups, 1);
        }

        #[test]
        fn then_no_entry_has_a_wake_trigger_park_reason_or_deadline() {
            let (_dir, store) = act();
            let row: (Option<i64>, Option<i64>, Option<String>, Option<String>) = store
                .connection()
                .query_row(
                    "SELECT wake_on_id, wake_on_version, park_reason, deadline_at
                       FROM entries WHERE id = 1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .unwrap();
            assert_eq!(row, (None, None, None, None));
        }

        #[test]
        fn then_no_version_has_a_wake_trigger_version() {
            let (_dir, store) = act();
            let versions: Vec<Option<i64>> = store
                .connection()
                .prepare("SELECT wake_on_version FROM entry_versions")
                .unwrap()
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            assert!(
                !versions.is_empty() && versions.iter().all(Option::is_none),
                "{versions:?}"
            );
        }

        #[test]
        fn then_an_entry_keeps_its_revisit_time() {
            let (_dir, store) = act();
            let revisit: Option<String> = store
                .connection()
                .query_row("SELECT revisit_at FROM entries WHERE id = 1", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(revisit.as_deref(), Some("2026-12-20T00:00:00Z"));
        }

        #[test]
        fn then_no_workspace_has_a_deadline_warning() {
            let (_dir, store) = act();
            let warning: Option<i64> = store
                .connection()
                .query_row(
                    "SELECT deadline_warning_secs FROM workspaces WHERE id = 1",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(warning, None);
        }

        #[test]
        fn then_the_checkpoint_item_from_before_is_kept_as_it_was() {
            let (_dir, store) = act();
            let item: (String, i64, String, String) = store
                .connection()
                .query_row(
                    "SELECT kind, entry_id, outcome, settled_at FROM checkpoint_items WHERE id = 1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .unwrap();
            assert_eq!(
                item,
                (
                    "revisit_due".to_owned(),
                    1,
                    "still-current".to_owned(),
                    "t".to_owned()
                )
            );
        }

        #[test]
        fn then_the_setting_change_from_before_is_kept_as_it_was() {
            let (_dir, store) = act();
            let event: (String, i64, i64, String) = store
                .connection()
                .query_row(
                    "SELECT setting, old_value, new_value, user_said FROM workspace_setting_events",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .unwrap();
            assert_eq!(event, ("drift_after".to_owned(), 3, 5, "Five.".to_owned()));
        }

        #[test]
        fn then_the_rebuilt_tables_keep_every_trigger_and_index_they_had() {
            let (_dir, store) = act();
            let after: Vec<Vec<(String, String)>> = REBUILT
                .iter()
                .map(|table| schema_objects(store.connection(), table))
                .collect();
            assert_eq!(after, objects_at_schema_12());
        }

        #[test]
        fn then_the_wake_trigger_is_a_reference_to_an_entry() {
            let (_dir, store) = act();
            let referenced: String = store
                .connection()
                .query_row(
                    "SELECT \"table\" FROM pragma_foreign_key_list('entries')
                      WHERE \"from\" = 'wake_on_id'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(referenced, "entries");
        }
    }
}

mod given_a_migrated_database {
    use super::*;

    #[test]
    fn when_a_checkpoint_item_is_added_then_it_gets_a_global_id() {
        let (_dir, store) = act();
        let conn = store.connection();
        write(
            conn,
            "INSERT INTO checkpoint_items (id, checkpoint_id, number, kind, entry_id)
                 VALUES (2, 1, 2, 'deadline_near', 1)",
        );
        let gid: Option<String> = conn
            .query_row("SELECT gid FROM checkpoint_items WHERE id = 2", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert!(gid.is_some());
    }

    #[test]
    fn when_a_deadline_item_is_settled_on_track_then_it_has_the_time_it_was_settled_here() {
        let (_dir, store) = act();
        let conn = store.connection();
        write(
            conn,
            "INSERT INTO checkpoint_items (id, checkpoint_id, number, kind, entry_id)
                 VALUES (2, 1, 2, 'deadline_near', 1);
             UPDATE checkpoint_items SET outcome = 'on-track', note = 'Fine.', settled_at = 't'
              WHERE id = 2;",
        );
        let settled: Option<String> = conn
            .query_row(
                "SELECT settled_applied_at FROM checkpoint_items WHERE id = 2",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(settled.as_deref(), Some(APPLIED));
    }

    #[test]
    fn when_a_passed_deadline_item_is_settled_still_needed_then_it_is_kept() {
        let (_dir, store) = act();
        let conn = store.connection();
        write(
            conn,
            "INSERT INTO checkpoint_items (id, checkpoint_id, number, kind, entry_id, outcome,
                                           note, settled_at)
                 VALUES (2, 1, 2, 'deadline_passed', 1, 'still-needed', 'Later.', 't')",
        );
        let outcome: String = conn
            .query_row(
                "SELECT outcome FROM checkpoint_items WHERE id = 2",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(outcome, "still-needed");
    }

    #[test]
    fn when_the_deadline_warning_changes_then_the_change_is_stamped_with_its_time_applied() {
        let (_dir, store) = act();
        let conn = store.connection();
        write(
            conn,
            "INSERT INTO workspace_setting_events (workspace_id, setting, old_value, new_value,
                                                   user_said, session_id, at)
                 VALUES (1, 'deadline_warning_secs', NULL, 86400, 'One day.', 1, 't')",
        );
        let applied: Option<String> = conn
            .query_row(
                "SELECT applied_at FROM workspace_setting_events
                  WHERE setting = 'deadline_warning_secs'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(applied.as_deref(), Some(APPLIED));
    }
}

mod given_a_version_written_before_schema_13 {
    use orcnotes_core::version::Snapshot;

    /// A version's snapshot as schema 12 wrote it.
    const OLD: &str = r#"{"title":"Ship it","body":"","workflow":"work","status":"todo",
        "status_group":"todo","needs_human":false,"session":"s1","parent":null,
        "blocked_by":[],"related_to":[],"deleted":false,"next_step":"Start.",
        "next_by":"agent","checklist":[],"revisit_at":null}"#;

    fn act() -> Snapshot {
        serde_json::from_str(OLD).unwrap()
    }

    #[test]
    fn when_it_is_read_then_it_has_no_wake_trigger() {
        assert_eq!(act().wake_on, None);
    }

    #[test]
    fn when_it_is_read_then_it_has_no_park_reason() {
        assert_eq!(act().park_reason, None);
    }

    #[test]
    fn when_it_is_read_then_it_has_no_deadline() {
        assert_eq!(act().deadline_at, None);
    }
}
