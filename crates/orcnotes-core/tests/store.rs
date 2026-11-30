mod support;

use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use orcnotes_core::{ErrorCode, Store};
use rusqlite::Connection;

mod given_an_empty_data_folder {
    use super::*;

    mod when_the_store_opens {
        use super::*;

        fn act() -> (tempfile::TempDir, std::path::PathBuf) {
            let parent = tempfile::tempdir().unwrap();
            let dir = parent.path().join("data");
            Store::open(&dir).unwrap();
            (parent, dir)
        }

        #[test]
        fn then_the_database_is_created_in_that_folder() {
            let (_parent, dir) = act();
            assert!(dir.join(DATABASE_FILE).is_file());
        }

        #[cfg(unix)]
        #[test]
        fn then_only_the_user_can_open_the_folder() {
            use std::os::unix::fs::PermissionsExt;
            let (_parent, dir) = act();
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0);
        }

        #[test]
        fn then_the_database_is_at_the_newest_schema() {
            let (_parent, dir) = act();
            assert_eq!(user_version(&dir), SCHEMA_VERSION);
        }

        #[test]
        fn then_the_database_is_at_schema_5() {
            let (_parent, dir) = act();
            assert_eq!(user_version(&dir), 5);
        }

        #[test]
        fn then_no_backup_is_written() {
            let (_parent, dir) = act();
            assert!(backups(&dir).is_empty());
        }

        #[test]
        fn then_the_database_uses_wal_mode() {
            let (_parent, dir) = act();
            let conn = Connection::open(dir.join(DATABASE_FILE)).unwrap();
            let mode: String = conn
                .pragma_query_value(None, "journal_mode", |row| row.get(0))
                .unwrap();
            assert_eq!(mode, "wal");
        }
    }
}

mod given_a_database_at_an_older_schema {
    use super::*;

    fn setup() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        conn.execute_batch("CREATE TABLE older (id INTEGER); PRAGMA user_version = 0;")
            .unwrap();
        dir
    }

    mod when_the_store_opens {
        use super::*;

        fn act() -> tempfile::TempDir {
            let dir = setup();
            Store::open(dir.path()).unwrap();
            dir
        }

        #[test]
        fn then_a_backup_exists_in_the_data_folder() {
            let dir = act();
            assert_eq!(backups(dir.path()).len(), 1);
        }

        #[test]
        fn then_the_database_reports_the_newest_schema() {
            let dir = act();
            assert_eq!(user_version(dir.path()), SCHEMA_VERSION);
        }
    }
}

mod given_a_database_at_schema_1_holding_a_workspace {
    use super::*;

    /// A database as schema 1 left it, holding one workspace.
    fn setup() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        create_at_version(&conn, 1).unwrap();
        conn.execute(
            "INSERT INTO workspaces (name, created_at) VALUES ('kept', 'now')",
            [],
        )
        .unwrap();
        dir
    }

    mod when_the_store_opens {
        use super::*;

        fn act() -> tempfile::TempDir {
            let dir = setup();
            Store::open(dir.path()).unwrap();
            dir
        }

        #[test]
        fn then_a_backup_named_for_schema_1_is_written() {
            let dir = act();
            let names: Vec<String> = backups(dir.path())
                .iter()
                .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            assert!(
                names
                    .iter()
                    .any(|name| name.starts_with(&format!("{DATABASE_FILE}.backup-v1-"))),
                "backups: {names:?}"
            );
        }

        #[test]
        fn then_the_session_log_tables_exist() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master
                      WHERE type = 'table' AND name IN ('log_lines', 'log_line_entries')",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 2);
        }

        #[test]
        fn then_the_workspace_it_held_is_kept() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let name: String = conn
                .query_row("SELECT name FROM workspaces", [], |row| row.get(0))
                .unwrap();
            assert_eq!(name, "kept");
        }
    }

    mod when_two_stores_open_it_at_once {
        use super::*;

        fn act() -> (tempfile::TempDir, Vec<orcnotes_core::Result<()>>) {
            let dir = setup();
            let start = std::sync::Barrier::new(2);
            let results = std::thread::scope(|scope| {
                let opens: Vec<_> = (0..2)
                    .map(|_| {
                        scope.spawn(|| {
                            start.wait();
                            Store::open(dir.path()).map(|_| ())
                        })
                    })
                    .collect();
                opens.into_iter().map(|open| open.join().unwrap()).collect()
            });
            (dir, results)
        }

        #[test]
        fn then_both_open() {
            let (_dir, results) = act();
            assert!(results.iter().all(Result::is_ok), "{results:?}");
        }

        #[test]
        fn then_exactly_one_backup_is_written() {
            let (dir, _) = act();
            assert_eq!(backups(dir.path()).len(), 1);
        }
    }
}

mod given_a_database_at_schema_2_holding_work {
    use super::*;

    /// A database as schema 2 left it: a workspace with a workflow, a
    /// session, an entry with a version, a fog item, an instruction, and a
    /// log line naming the entry.
    fn setup() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        create_at_version(&conn, 2).unwrap();
        conn.execute_batch(
            "INSERT INTO workspaces (id, name, created_at) VALUES (1, 'kept', 't');
             INSERT INTO sessions (id, workspace_id, name, harness, created_at, last_activity_at)
                 VALUES (1, 1, 's1', 'claude-code', 't', 't');
             INSERT INTO workflows (id, workspace_id, name, created_at) VALUES (1, 1, 'work', 't');
             INSERT INTO statuses (id, workflow_id, name, status_group, position)
                 VALUES (1, 1, 'todo', 'todo', 1);
             INSERT INTO transitions (workflow_id, from_status_id, to_status_id) VALUES (1, NULL, 1);
             INSERT INTO workflow_changes (workspace_id, workflow_id, workflow_name, change, changed_at)
                 VALUES (1, 1, 'work', '{}', 't');
             INSERT INTO entries (id, workspace_id, number, session_id, workflow_id, status_id,
                                  title, version, created_at, updated_at)
                 VALUES (1, 1, 1, 1, 1, 1, 'Kept entry', 1, 't', 't');
             INSERT INTO entry_versions (entry_id, version, session_id, written_at, changed, snapshot)
                 VALUES (1, 1, 1, 't', '[\"created\"]', '{}');
             INSERT INTO fog_items (workspace_id, number, session_id, title, created_at, updated_at)
                 VALUES (1, 1, 1, 'Kept fog', 't', 't');
             INSERT INTO instructions (layer, cadence, text, created_at, updated_at)
                 VALUES ('global', 'start', 'Kept instruction', 't', 't');
             INSERT INTO log_lines (id, session_id, text, written_at) VALUES (1, 1, 'Kept line', 't');
             INSERT INTO log_line_entries (log_line_id, entry_id) VALUES (1, 1);",
        )
        .unwrap();
        dir
    }

    mod when_the_store_opens {
        use super::*;

        fn act() -> tempfile::TempDir {
            let dir = setup();
            Store::open(dir.path()).unwrap();
            dir
        }

        #[test]
        fn then_a_backup_named_for_schema_2_is_written() {
            let dir = act();
            assert!(
                backups(dir.path()).iter().any(|path| path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(&format!("{DATABASE_FILE}.backup-v2-"))),
                "backups: {:?}",
                backups(dir.path())
            );
        }

        #[test]
        fn then_the_database_reaches_the_newest_schema() {
            let dir = act();
            assert_eq!(user_version(dir.path()), SCHEMA_VERSION);
        }

        #[test]
        fn then_every_row_it_held_is_kept() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let kept: Vec<String> = [
                "SELECT name FROM workspaces",
                "SELECT name FROM sessions",
                "SELECT name FROM workflows",
                "SELECT name FROM statuses",
                "SELECT workflow_name FROM workflow_changes",
                "SELECT title FROM entries",
                "SELECT changed FROM entry_versions",
                "SELECT title FROM fog_items",
                "SELECT text FROM instructions",
                "SELECT text FROM log_lines",
                "SELECT CAST(entry_id AS TEXT) FROM log_line_entries",
            ]
            .iter()
            .map(|sql| conn.query_row(sql, [], |row| row.get(0)).unwrap())
            .collect();
            assert_eq!(
                kept,
                [
                    "kept",
                    "s1",
                    "work",
                    "todo",
                    "work",
                    "Kept entry",
                    "[\"created\"]",
                    "Kept fog",
                    "Kept instruction",
                    "Kept line",
                    "1"
                ]
            );
        }

        #[test]
        fn then_existing_rows_carry_no_reason_rule_or_note() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let invented: i64 = conn
                .query_row(
                    "SELECT (SELECT COUNT(*) FROM statuses
                              WHERE requires_reason = 1 OR check_within_secs IS NOT NULL)
                          + (SELECT COUNT(*) FROM transitions WHERE requires_reason = 1)
                          + (SELECT COUNT(*) FROM workspaces WHERE session_idle_after_secs IS NOT NULL)
                          + (SELECT COUNT(*) FROM entries WHERE human_note IS NOT NULL)
                          + (SELECT COUNT(*) FROM entry_versions
                              WHERE reason IS NOT NULL OR human_note IS NOT NULL)
                          + (SELECT COUNT(*) FROM fog_items WHERE resolution IS NOT NULL)
                          + (SELECT COUNT(*) FROM instructions WHERE removed_at IS NOT NULL)",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(invented, 0);
        }

        #[test]
        fn then_no_event_pending_instruction_or_acknowledgement_is_invented() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let invented: i64 = conn
                .query_row(
                    "SELECT (SELECT COUNT(*) FROM session_events)
                          + (SELECT COUNT(*) FROM fog_events)
                          + (SELECT COUNT(*) FROM instruction_events)
                          + (SELECT COUNT(*) FROM pending_instructions)
                          + (SELECT COUNT(*) FROM instruction_acks)
                          + (SELECT COUNT(*) FROM skill_acks)",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(invented, 0);
        }
    }
}

mod given_a_database_at_schema_3_holding_work {
    use super::*;

    /// A database as schema 3 (Orc Notes 0.2.0) left it: a workspace with a
    /// workflow, the session s1 with its start instruction pending, the
    /// empty session s2, the entries e1 and e2 last changed at different
    /// times, each with a version carrying a reason, a fog item, a global
    /// start instruction, and a global close instruction.
    fn setup() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        create_at_version(&conn, 3).unwrap();
        conn.execute_batch(
            "INSERT INTO workspaces (id, name, created_at) VALUES (1, 'kept', 't');
             INSERT INTO sessions (id, workspace_id, name, harness, created_at, last_activity_at)
                 VALUES (1, 1, 's1', 'claude-code', 't', 't');
             INSERT INTO workflows (id, workspace_id, name, created_at) VALUES (1, 1, 'work', 't');
             INSERT INTO statuses (id, workflow_id, name, status_group, position, check_within_secs)
                 VALUES (1, 1, 'doing', 'in_progress', 1, 86400);
             INSERT INTO entries (id, workspace_id, number, session_id, workflow_id, status_id,
                                  title, version, created_at, updated_at)
                 VALUES (1, 1, 1, 1, 1, 1, 'Kept entry', 1, 't', '2026-11-01T10:00:00Z'),
                        (2, 1, 2, 1, 1, 1, 'Second kept entry', 1, 't', '2026-11-20T08:30:00Z');
             INSERT INTO entry_versions (entry_id, version, session_id, written_at, changed, snapshot, reason)
                 VALUES (1, 1, 1, 't', '[\"created\"]', '{}', 'kept reason'),
                        (2, 1, 1, 't', '[\"created\"]', '{}', NULL);
             INSERT INTO fog_items (workspace_id, number, session_id, title, created_at, updated_at)
                 VALUES (1, 1, 1, 'Kept fog', 't', 't');
             INSERT INTO instructions (id, layer, cadence, text, created_at, updated_at)
                 VALUES (1, 'global', 'start', 'Kept instruction', 't', 't'),
                        (2, 'global', 'close', 'Kept close instruction', 't', 't');
             INSERT INTO sessions (id, workspace_id, name, harness, created_at, last_activity_at)
                 VALUES (2, 1, 's2', 'claude-code', 't', 't');
             INSERT INTO pending_instructions (session_id, instruction_id, moment, write_count, due_at)
                 VALUES (1, 1, 'start', 3, 'kept due');",
        )
        .unwrap();
        dir
    }

    mod when_the_store_opens {
        use super::*;

        fn act() -> tempfile::TempDir {
            let dir = setup();
            Store::open(dir.path()).unwrap();
            dir
        }

        #[test]
        fn then_the_pending_instruction_it_held_is_kept() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let kept: Vec<(i64, i64, String, i64, String)> = conn
                .prepare(
                    "SELECT session_id, instruction_id, moment, write_count, due_at
                       FROM pending_instructions",
                )
                .unwrap()
                .query_map([], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                })
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            assert_eq!(kept, [(1, 1, "start".to_owned(), 3, "kept due".to_owned())]);
        }

        #[test]
        fn then_a_backup_named_for_schema_3_is_written() {
            let dir = act();
            assert!(
                backups(dir.path()).iter().any(|path| path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(&format!("{DATABASE_FILE}.backup-v3-"))),
                "backups: {:?}",
                backups(dir.path())
            );
        }

        #[test]
        fn then_the_database_reaches_the_newest_schema() {
            let dir = act();
            assert_eq!(user_version(dir.path()), SCHEMA_VERSION);
        }

        #[test]
        fn then_every_row_it_held_is_kept() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let kept: Vec<String> = [
                "SELECT name FROM workspaces",
                "SELECT name FROM sessions",
                "SELECT name FROM workflows",
                "SELECT name FROM statuses",
                "SELECT group_concat(title, '|') FROM (SELECT title FROM entries ORDER BY id)",
                "SELECT reason FROM entry_versions WHERE reason IS NOT NULL",
                "SELECT title FROM fog_items",
                "SELECT text FROM instructions",
            ]
            .iter()
            .map(|sql| conn.query_row(sql, [], |row| row.get(0)).unwrap())
            .collect();
            assert_eq!(
                kept,
                [
                    "kept",
                    "s1",
                    "work",
                    "doing",
                    "Kept entry|Second kept entry",
                    "kept reason",
                    "Kept fog",
                    "Kept instruction"
                ]
            );
        }

        #[test]
        fn then_each_entry_was_last_checked_when_it_last_changed() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let unequal: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM entries WHERE checked_at IS NOT updated_at",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(unequal, 0);
        }
    }

    #[test]
    fn when_the_store_opens_and_closing_the_empty_session_s2_is_refused_then_its_close_instruction_is_pending_at_the_close()
     {
        let dir = setup();
        let mut store = Store::open(dir.path()).unwrap();
        store
            .write(|tx| {
                let workspace = orcnotes_core::workspace::find_by_name(tx, "kept")?;
                orcnotes_core::session_work::close(tx, &workspace, "s2")
            })
            .and_then(orcnotes_core::session_work::CloseAttempt::into_result)
            .unwrap_err();

        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        let moments: Vec<(i64, String)> = conn
            .prepare("SELECT instruction_id, moment FROM pending_instructions WHERE session_id = 2")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(moments, [(2, "close".to_owned())]);
    }
}

mod given_a_database_at_schema_4_holding_work {
    use super::*;

    /// A database as schema 4 (Orc Notes 0.2.0) left it: a workspace with a
    /// workflow, the session s1 with its start instruction pending and an
    /// earlier acknowledgement, the entries e1 (two versions) and e2, a fog
    /// item, a global start instruction, and two log lines, one naming e1.
    fn setup() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        create_at_version(&conn, 4).unwrap();
        conn.execute_batch(
            "INSERT INTO workspaces (id, name, created_at) VALUES (1, 'kept', 't');
             INSERT INTO sessions (id, workspace_id, name, harness, write_count, created_at, last_activity_at)
                 VALUES (1, 1, 's1', 'claude-code', 7, 't', 't');
             INSERT INTO workflows (id, workspace_id, name, created_at) VALUES (1, 1, 'work', 't');
             INSERT INTO statuses (id, workflow_id, name, status_group, position)
                 VALUES (1, 1, 'doing', 'in_progress', 1), (2, 1, 'done', 'done', 2);
             INSERT INTO entries (id, workspace_id, number, session_id, workflow_id, status_id,
                                  title, version, created_at, updated_at, checked_at)
                 VALUES (1, 1, 1, 1, 1, 1, 'Kept entry', 2, 't', 't', 't'),
                        (2, 1, 2, 1, 1, 2, 'Finished entry', 1, 't', 't', 't');
             INSERT INTO entry_versions (entry_id, version, session_id, written_at, changed, snapshot)
                 VALUES (1, 1, 1, 't', '[\"created\"]', '{}'),
                        (1, 2, 1, 't', '[\"body\"]', '{}'),
                        (2, 1, 1, 't', '[\"created\"]', '{}');
             INSERT INTO fog_items (workspace_id, number, session_id, title, created_at, updated_at)
                 VALUES (1, 1, 1, 'Kept fog', 't', 't');
             INSERT INTO instructions (id, layer, cadence, text, created_at, updated_at)
                 VALUES (1, 'global', 'start', 'Kept instruction', 't', 't');
             INSERT INTO instruction_acks (session_id, instruction_id, moment, due_at, acked_at, note)
                 VALUES (1, 1, 'start', 't', 't', 'kept note');
             INSERT INTO pending_instructions (session_id, instruction_id, moment, write_count, due_at)
                 VALUES (1, 1, 'start', 7, 'kept due');
             INSERT INTO log_lines (id, session_id, text, written_at)
                 VALUES (1, 1, 'Kept line', 't'), (2, 1, 'Second kept line', 't');
             INSERT INTO log_line_entries (log_line_id, entry_id) VALUES (1, 1);",
        )
        .unwrap();
        dir
    }

    mod when_the_store_opens {
        use super::*;

        fn act() -> tempfile::TempDir {
            let dir = setup();
            Store::open(dir.path()).unwrap();
            dir
        }

        #[test]
        fn then_a_backup_named_for_schema_4_is_written() {
            let dir = act();
            assert!(
                backups(dir.path()).iter().any(|path| path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(&format!("{DATABASE_FILE}.backup-v4-"))),
                "backups: {:?}",
                backups(dir.path())
            );
        }

        #[test]
        fn then_the_backup_is_still_at_schema_4() {
            let dir = act();
            let backup = Connection::open(&backups(dir.path())[0]).unwrap();
            let version: i64 = backup
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap();
            assert_eq!(version, 4);
        }

        #[test]
        fn then_the_database_reaches_schema_5() {
            let dir = act();
            assert_eq!(user_version(dir.path()), 5);
        }

        #[test]
        fn then_every_row_it_held_is_kept() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let kept: Vec<(String, i64)> = [
                "workspaces",
                "sessions",
                "workflows",
                "statuses",
                "entries",
                "entry_versions",
                "fog_items",
                "instructions",
                "instruction_acks",
                "pending_instructions",
                "log_lines",
                "log_line_entries",
            ]
            .iter()
            .map(|table| {
                let count = conn
                    .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                        row.get(0)
                    })
                    .unwrap();
                ((*table).to_owned(), count)
            })
            .collect();
            let expected: Vec<(String, i64)> = [
                ("workspaces", 1),
                ("sessions", 1),
                ("workflows", 1),
                ("statuses", 2),
                ("entries", 2),
                ("entry_versions", 3),
                ("fog_items", 1),
                ("instructions", 1),
                ("instruction_acks", 1),
                ("pending_instructions", 1),
                ("log_lines", 2),
                ("log_line_entries", 1),
            ]
            .iter()
            .map(|(table, count)| ((*table).to_owned(), *count))
            .collect();
            assert_eq!(kept, expected);
        }

        #[test]
        fn then_the_pending_instruction_keeps_its_write_count() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let write_count: i64 = conn
                .query_row("SELECT write_count FROM pending_instructions", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(write_count, 7);
        }

        #[test]
        fn then_the_tracking_health_tables_exist() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master
                      WHERE type = 'table' AND name IN (
                        'log_line_follow_ups', 'workspace_setting_events', 'checkpoints',
                        'checkpoint_items', 'friction_keys', 'friction_occurrences',
                        'friction_settlements', 'friction_policies', 'friction_policy_events')",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 9);
        }

        // ADR 0010: "Migration invents nothing."
        #[test]
        fn then_no_next_step_setting_checkpoint_friction_or_evidence_is_invented() {
            let dir = act();
            let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
            let invented: i64 = conn
                .query_row(
                    "SELECT (SELECT COUNT(*) FROM entries
                              WHERE next_step IS NOT NULL OR next_by IS NOT NULL
                                 OR next_step_changed_at IS NOT NULL
                                 OR next_step_log_mark IS NOT NULL)
                          + (SELECT COUNT(*) FROM workspaces
                              WHERE drift_after IS NOT NULL OR friction_after IS NOT NULL
                                 OR checkpoint_every IS NOT NULL
                                 OR checkpoint_min_interval_secs IS NOT NULL)
                          + (SELECT COUNT(*) FROM instruction_acks
                              WHERE write_count IS NOT NULL OR evidence IS NOT NULL)
                          + (SELECT COUNT(*) FROM log_line_follow_ups)
                          + (SELECT COUNT(*) FROM workspace_setting_events)
                          + (SELECT COUNT(*) FROM checkpoints)
                          + (SELECT COUNT(*) FROM checkpoint_items)
                          + (SELECT COUNT(*) FROM friction_keys)
                          + (SELECT COUNT(*) FROM friction_occurrences)
                          + (SELECT COUNT(*) FROM friction_settlements)
                          + (SELECT COUNT(*) FROM friction_policies)
                          + (SELECT COUNT(*) FROM friction_policy_events)",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(invented, 0);
        }
    }
}

mod given_a_database_newer_than_the_cli {
    use super::*;

    #[test]
    fn when_the_store_opens_then_it_is_refused_as_too_new() {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();

        let error = Store::open(dir.path()).unwrap_err();

        assert_eq!(error.code, ErrorCode::DatabaseTooNew);
    }
}

mod given_an_open_store {
    use super::*;
    use support::TestStore;

    #[test]
    fn when_a_write_fails_then_nothing_it_wrote_is_kept() {
        let mut test = TestStore::new();

        let _ = test.store.write(|tx| {
            tx.execute(
                "INSERT INTO workspaces (name, created_at) VALUES ('kept', 'now')",
                [],
            )?;
            Err::<(), _>(orcnotes_core::Error::new(
                ErrorCode::InvalidInput,
                "refused",
            ))
        });

        let count: i64 = test
            .store
            .connection()
            .query_row("SELECT COUNT(*) FROM workspaces", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
}

fn user_version(dir: &std::path::Path) -> i64 {
    let conn = Connection::open(dir.join(DATABASE_FILE)).unwrap();
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap()
}

fn backups(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .contains(".backup-")
        })
        .collect()
}
