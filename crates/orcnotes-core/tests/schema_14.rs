//! Schema 14: a log line's declaration that it promises nothing, and an
//! entry version's record that the agent kept its human note unchanged
//! (agent-friction FR-024, AC-016). It follows #228's schema 13. The
//! migration backs up first and invents no declaration: every line and
//! version from before reads as false, and so does every one a schema 13
//! snapshot brings.

mod support;

use orcnotes_core::Store;
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use orcnotes_core::sync::operation::WorkspaceSnapshot;
use orcnotes_core::sync::snapshot;
use rusqlite::Connection;
use support::{TestWorkspace, add_entry, start_session};

/// A database as schema 13 left it: the workspace `kept` with the session
/// s1, its log line, and the entry e1 with its first version.
fn schema_13() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    orcnotes_core::sync::scope::register(&conn).unwrap();
    create_at_version(&conn, 13).unwrap();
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
         INSERT INTO log_lines (id, session_id, text, written_at) VALUES (1, 1, 'Parsed.', 't');",
    )
    .unwrap();
    dir
}

/// Every value of `column` in `table`.
fn values(conn: &Connection, table: &str, column: &str) -> Vec<i64> {
    let mut stmt = conn
        .prepare(&format!("SELECT {column} FROM {table} ORDER BY id"))
        .unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

mod given_a_schema_13_database {
    use super::*;

    mod when_the_store_opens {
        use super::*;

        fn act() -> (tempfile::TempDir, Store) {
            let dir = schema_13();
            let store = Store::open(dir.path()).unwrap();
            (dir, store)
        }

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
        fn then_its_log_line_declares_no_promise_as_false() {
            let (_dir, store) = act();

            assert_eq!(values(store.connection(), "log_lines", "no_promise"), [0]);
        }

        #[test]
        fn then_its_entry_version_keeps_no_human_note_unchanged() {
            let (_dir, store) = act();

            assert_eq!(
                values(store.connection(), "entry_versions", "human_note_unchanged"),
                [0]
            );
        }

        #[test]
        fn then_a_backup_of_schema_13_is_written_beside_it() {
            let (dir, _store) = act();

            let backups = std::fs::read_dir(dir.path())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("orcnotes.db.backup-v13-")
                })
                .count();
            assert_eq!(backups, 1);
        }
    }
}

mod given_a_schema_13_snapshot_of_another_machines_workspace {
    use super::*;

    /// The workspace `theirs`, with a session, an entry and its version, and
    /// a log line, taken on a machine of its own, then with the two columns
    /// schema 13 doesn't have taken out, as a machine at schema 13 takes it.
    fn setup() -> WorkspaceSnapshot {
        let mut other = TestWorkspace::new();
        other.write(|tx| {
            tx.execute("UPDATE workspaces SET name = 'theirs'", [])?;
            Ok(())
        });
        let session = start_session(&mut other, "s1");
        add_entry(&mut other, &session, "Theirs", "work", "todo");
        other.write(|tx| {
            tx.execute(
                "INSERT INTO log_lines (session_id, text, written_at) VALUES (?1, 'Parsed.', 't')",
                [session.id],
            )?;
            Ok(())
        });
        let id = other.workspace.id;
        let mut taken = other.read(|tx| snapshot::take(tx, id));
        for (table, column) in [
            ("log_lines", "no_promise"),
            ("entry_versions", "human_note_unchanged"),
        ] {
            let table = taken.tables.iter_mut().find(|t| t.table == table).unwrap();
            let at = table.columns.iter().position(|c| c == column).unwrap();
            table.columns.remove(at);
            for row in &mut table.rows {
                row.remove(at);
            }
        }
        taken
    }

    mod when_it_is_migrated_and_applied_here {
        use super::*;

        fn act() -> TestWorkspace {
            let mut taken = setup();
            let mut here = TestWorkspace::new();
            snapshot::migrate(&mut taken, 13).unwrap();
            here.write(|tx| snapshot::apply(tx, &taken));
            here
        }

        /// The value of `column` for each of `table`'s rows that belong to
        /// the workspace `theirs`, through its sessions or entries.
        fn theirs(here: &mut TestWorkspace, table: &str, column: &str, by: &str) -> Vec<i64> {
            let sql = match by {
                "session" => format!(
                    "SELECT {column} FROM {table} WHERE session_id IN
                         (SELECT s.id FROM sessions s JOIN workspaces w ON w.id = s.workspace_id
                          WHERE w.name = 'theirs')"
                ),
                _ => format!(
                    "SELECT {column} FROM {table} WHERE entry_id IN
                         (SELECT e.id FROM entries e JOIN workspaces w ON w.id = e.workspace_id
                          WHERE w.name = 'theirs')"
                ),
            };
            here.read(|tx| {
                let mut stmt = tx.prepare(&sql)?;
                let found = stmt
                    .query_map([], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                Ok(found)
            })
        }

        #[test]
        fn then_its_log_line_declares_no_promise_as_false() {
            let mut here = act();

            assert_eq!(theirs(&mut here, "log_lines", "no_promise", "session"), [0]);
        }

        #[test]
        fn then_its_entry_version_keeps_no_human_note_unchanged() {
            let mut here = act();

            assert_eq!(
                theirs(&mut here, "entry_versions", "human_note_unchanged", "entry"),
                [0]
            );
        }
    }
}
