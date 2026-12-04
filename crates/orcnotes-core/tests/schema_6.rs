//! Schema 6: identity for sync (sync-service FR-014, AC-014). The migration
//! backs up first and invents nothing; every synced row gets a global ID;
//! a connected machine numbers short IDs in its slot and records itself on
//! its sessions and history rows.

mod support;

use orcnotes_core::Store;
use orcnotes_core::schema::{GLOBAL_ID_TABLES, HISTORY_TABLES, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use orcnotes_core::sync::scope::{Machine, Writer};
use rusqlite::Connection;
use support::{TestWorkspace, add_entry, start_session};

/// A database as schema 5 (Orc Notes 0.3.x) left it: a workspace with a
/// workflow, the session s1, the entry e1 with a version, a fog item, a
/// global instruction with an acknowledgement, a log line, and a threshold
/// change.
fn schema_5() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    create_at_version(&conn, 5).unwrap();
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, created_at) VALUES (1, 'kept', 't');
         INSERT INTO sessions (id, workspace_id, name, harness, write_count, created_at, last_activity_at)
             VALUES (1, 1, 's1', 'claude-code', 7, 't', 't');
         INSERT INTO workflows (id, workspace_id, name, created_at) VALUES (1, 1, 'work', 't');
         INSERT INTO statuses (id, workflow_id, name, status_group, position)
             VALUES (1, 1, 'doing', 'in_progress', 1);
         INSERT INTO entries (id, workspace_id, number, session_id, workflow_id, status_id,
                              title, version, created_at, updated_at, checked_at)
             VALUES (1, 1, 1, 1, 1, 1, 'Kept entry', 1, 't', 't', 't');
         INSERT INTO entry_versions (entry_id, version, session_id, written_at, changed, snapshot)
             VALUES (1, 1, 1, 't', '[\"created\"]', '{}');
         INSERT INTO fog_items (workspace_id, number, session_id, title, created_at, updated_at)
             VALUES (1, 1, 1, 'Kept fog', 't', 't');
         INSERT INTO instructions (id, layer, cadence, text, created_at, updated_at)
             VALUES (4, 'global', 'start', 'Kept instruction', 't', 't');
         INSERT INTO instruction_acks (session_id, instruction_id, moment, due_at, acked_at, note)
             VALUES (1, 4, 'start', 't', 't', 'kept note');
         INSERT INTO log_lines (id, session_id, text, written_at) VALUES (1, 1, 'Kept line', 't');
         INSERT INTO workspace_setting_events (workspace_id, setting, old_value, new_value, user_said, session_id, at)
             VALUES (1, 'drift_after', NULL, 5, 'Five, please.', 1, 't');",
    )
    .unwrap();
    dir
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn opened(dir: &tempfile::TempDir) -> Store {
    Store::open(dir.path()).unwrap()
}

mod given_a_schema_5_database_holding_work {
    use super::*;

    mod when_the_store_opens {
        use super::*;

        fn act() -> (tempfile::TempDir, Store) {
            let dir = schema_5();
            let store = opened(&dir);
            (dir, store)
        }

        #[test]
        fn then_it_backs_the_schema_5_database_up_first() {
            let (dir, _store) = act();
            let backups = std::fs::read_dir(dir.path())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(&format!("{DATABASE_FILE}.backup-v5-"))
                })
                .count();
            assert_eq!(backups, 1);
        }

        #[test]
        fn then_every_synced_row_has_a_global_id() {
            let (_dir, store) = act();
            let missing: i64 = GLOBAL_ID_TABLES
                .iter()
                .map(|table| {
                    count(
                        store.connection(),
                        &format!("SELECT COUNT(*) FROM {table} WHERE gid IS NULL"),
                    )
                })
                .sum();
            assert_eq!(missing, 0);
        }

        #[test]
        fn then_the_instruction_keeps_its_number() {
            let (_dir, store) = act();
            assert_eq!(
                count(store.connection(), "SELECT number FROM instructions"),
                4
            );
        }

        #[test]
        fn then_no_session_gains_a_machine() {
            let (_dir, store) = act();
            assert_eq!(
                count(
                    store.connection(),
                    "SELECT COUNT(*) FROM sessions WHERE machine_id IS NOT NULL"
                ),
                0
            );
        }

        #[test]
        fn then_no_history_row_gains_an_operation_machine_or_time_applied() {
            let (_dir, store) = act();
            let filled: i64 = HISTORY_TABLES
                .iter()
                .map(|table| {
                    count(
                        store.connection(),
                        &format!(
                            "SELECT COUNT(*) FROM {table}
                              WHERE op IS NOT NULL OR written_on IS NOT NULL OR applied_at IS NOT NULL"
                        ),
                    )
                })
                .sum();
            assert_eq!(filled, 0);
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
        fn then_no_machine_is_invented() {
            let (_dir, store) = act();
            assert_eq!(
                count(store.connection(), "SELECT COUNT(*) FROM machines"),
                0
            );
        }
    }
}

/// A connected machine in slot `slot`.
fn writer(slot: u8) -> Writer {
    let this = Machine {
        gid: "0193a1b2-0000-7000-8000-000000000001".to_owned(),
        name: "mac".to_owned(),
        slot,
    };
    Writer {
        known: vec![this.clone()],
        service: None,
        this,
    }
}

mod given_a_workspace_on_a_machine_that_isnt_connected {
    use super::*;

    mod when_an_entry_is_added {
        use super::*;

        fn act() -> (TestWorkspace, orcnotes_core::entry::Entry) {
            let mut test = TestWorkspace::new();
            let session = start_session(&mut test, "s1");
            let entry = add_entry(&mut test, &session, "First", "work", "todo");
            (test, entry)
        }

        #[test]
        fn then_it_takes_the_next_number() {
            assert_eq!(act().1.id, "e1");
        }

        #[test]
        fn then_it_gets_a_global_id() {
            let (test, entry) = act();
            let gid: Option<String> = test
                .test
                .store
                .connection()
                .query_row(
                    "SELECT gid FROM entries WHERE id = ?1",
                    [entry.row],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(gid.map(|gid| gid.len()), Some(36));
        }

        #[test]
        fn then_its_version_records_when_it_was_applied() {
            let (test, entry) = act();
            let applied: Option<String> = test
                .test
                .store
                .connection()
                .query_row(
                    "SELECT applied_at FROM entry_versions WHERE entry_id = ?1",
                    [entry.row],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(applied.is_some());
        }

        #[test]
        fn then_its_version_names_no_operation() {
            let (test, entry) = act();
            let op: Option<String> = test
                .test
                .store
                .connection()
                .query_row(
                    "SELECT op FROM entry_versions WHERE entry_id = ?1",
                    [entry.row],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(op, None);
        }
    }
}

mod given_a_workspace_on_a_machine_connected_in_slot_3 {
    use super::*;

    fn setup() -> (TestWorkspace, orcnotes_core::session::Session) {
        let mut test = TestWorkspace::new();
        test.test.store.set_writer(Some(writer(3)));
        let session = start_session(&mut test, "s1");
        (test, session)
    }

    #[test]
    fn when_two_entries_are_added_then_their_numbers_end_in_3() {
        let (mut test, session) = setup();

        let first = add_entry(&mut test, &session, "First", "work", "todo");
        let second = add_entry(&mut test, &session, "Second", "work", "todo");

        assert_eq!((first.id, second.id), ("e3".to_owned(), "e13".to_owned()));
    }

    #[test]
    fn when_a_session_starts_then_it_records_the_machine() {
        let (test, session) = setup();

        let machine: String = test
            .test
            .store
            .connection()
            .query_row(
                "SELECT m.name FROM sessions s JOIN machines m ON m.id = s.machine_id WHERE s.id = ?1",
                [session.id],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(machine, "mac");
    }

    #[test]
    fn when_an_entry_is_added_then_its_version_names_the_machine() {
        let (mut test, session) = setup();

        let entry = add_entry(&mut test, &session, "First", "work", "todo");

        let written_on: Option<String> = test
            .test
            .store
            .connection()
            .query_row(
                "SELECT written_on FROM entry_versions WHERE entry_id = ?1",
                [entry.row],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(written_on.as_deref(), Some(writer(3).this.gid.as_str()));
    }

    #[test]
    fn when_an_entry_is_added_then_its_version_names_an_operation() {
        let (mut test, session) = setup();

        let entry = add_entry(&mut test, &session, "First", "work", "todo");

        let op: Option<String> = test
            .test
            .store
            .connection()
            .query_row(
                "SELECT op FROM entry_versions WHERE entry_id = ?1",
                [entry.row],
                |row| row.get(0),
            )
            .unwrap();
        assert!(op.is_some());
    }

    #[test]
    fn when_a_workspace_instruction_is_added_then_its_number_ends_in_3() {
        let (mut test, _session) = setup();
        let workspace = test.workspace.clone();

        let added = test.write(|tx| {
            orcnotes_core::instruction::add(
                tx,
                orcnotes_core::instruction::Layer::Workspace,
                None,
                Some(&workspace),
                "start".parse().unwrap(),
                "Check the board.",
                None,
            )
        });

        assert!(added.id.ends_with('3'), "{}", added.id);
    }
}
