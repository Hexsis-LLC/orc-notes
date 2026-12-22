//! The undo log of an unconfirmed operation (sync-service FR-019, NFR-004;
//! ADR 0028): what a write changed, recorded by the connection's temporary
//! triggers as the statements that take it back, takes the write back, its
//! triggers' changes included, and leaves this machine's own tables alone.

use orcnotes_core::Store;
use orcnotes_core::sync::undo;
use rusqlite::{Connection, params};

const AT: &str = "2026-12-12T10:00:00.000Z";

/// A store with the workspace `bench` and its workflow, status, and
/// session, all with global IDs.
fn seeded() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    store
        .write(|tx| {
            tx.execute_batch(&format!(
                "INSERT INTO workspaces (name, repo_root, created_at, gid)
                     VALUES ('bench', '/repos/bench', '{AT}', 'gid-w');
                 INSERT INTO workflows (workspace_id, name, created_at, gid)
                     VALUES (1, 'work', '{AT}', 'gid-wf');
                 INSERT INTO statuses (workflow_id, name, status_group, position, gid)
                     VALUES (1, 'todo', 'todo', 1, 'gid-todo');
                 INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at, gid)
                     VALUES (1, 's1', 'claude-code', '{AT}', '{AT}', 'gid-s1');"
            ))?;
            Ok(())
        })
        .unwrap();
    (dir, store)
}

/// A session write: an entry added, its first version, and the session's
/// write counted.
fn add_entry(tx: &Connection, number: i64) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO entries (workspace_id, number, session_id, workflow_id, status_id, title,
                              version, created_at, updated_at)
         VALUES (1, ?1, 1, 1, 1, ?2, 1, ?3, ?3)",
        params![number, format!("entry {number}"), AT],
    )?;
    tx.execute(
        "INSERT INTO entry_versions (entry_id, version, session_id, written_at, changed, snapshot)
         VALUES (?1, 1, 1, ?2, '[]', '{}')",
        params![tx.last_insert_rowid(), AT],
    )?;
    tx.execute(
        "UPDATE sessions SET write_count = write_count + 1 WHERE id = 1",
        [],
    )?;
    Ok(())
}

/// Every row an entry write touches, as text, for comparing states.
fn state(conn: &Connection) -> Vec<String> {
    let mut rows = Vec::new();
    for sql in [
        "SELECT id || ':' || gid || ':' || title FROM entries ORDER BY id",
        "SELECT id || ':' || entry_id || ':' || version FROM entry_versions ORDER BY id",
        "SELECT name || ':' || write_count FROM sessions ORDER BY id",
    ] {
        let mut stmt = conn.prepare(sql).unwrap();
        rows.extend(
            stmt.query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .map(Result::unwrap),
        );
    }
    rows
}

/// Runs `write` in `store`, recording it, and returns its undo log.
fn recorded(store: &mut Store, write: impl FnOnce(&Connection) -> rusqlite::Result<()>) -> String {
    let conn = store.connection();
    let mut recording = undo::record(conn).unwrap();
    write(conn).unwrap();
    let changes = recording.changes().unwrap();
    undo::undo_of(&[changes]).unwrap()
}

fn apply(store: &Store, undo_log: &str) {
    undo::apply_undo(store.connection(), undo_log).unwrap();
}

mod given_an_entry_write_recorded {
    use super::*;

    mod when_its_undo_log_is_applied {
        use super::*;

        fn act() -> (Vec<String>, Vec<String>) {
            let (_dir, mut store) = seeded();
            let before = state(store.connection());
            let undo_log = recorded(&mut store, |tx| add_entry(tx, 1));
            apply(&store, &undo_log);
            (before, state(store.connection()))
        }

        #[test]
        fn then_every_row_it_touched_is_as_before() {
            let (before, after) = act();

            assert_eq!(after, before);
        }
    }

    mod when_a_trigger_gave_its_entry_a_global_id {
        use super::*;

        #[test]
        fn then_its_undo_log_takes_the_entry_back_with_it() {
            let (_dir, mut store) = seeded();
            let undo_log = recorded(&mut store, |tx| add_entry(tx, 1));
            apply(&store, &undo_log);

            let entries: i64 = store
                .connection()
                .query_row("SELECT COUNT(*) FROM entries", [], |row| row.get(0))
                .unwrap();
            assert_eq!(entries, 0);
        }
    }
}

mod given_a_write_that_deletes_a_row {
    use super::*;

    mod when_its_undo_log_is_applied {
        use super::*;

        #[test]
        fn then_the_row_is_back_with_every_column() {
            let (_dir, mut store) = seeded();
            store.write(|tx| Ok(add_entry(tx, 1)?)).unwrap();
            let before = state(store.connection());
            let undo_log = recorded(&mut store, |tx| {
                tx.execute("DELETE FROM entry_versions", [])?;
                tx.execute("DELETE FROM entries", [])?;
                Ok(())
            });
            apply(&store, &undo_log);

            assert_eq!(state(store.connection()), before);
        }
    }
}

/// Issue #271: a workflow's delete takes its statuses, their transitions and
/// its history rows' names of it with it, through its foreign keys.
mod given_a_write_that_deletes_a_row_others_go_with {
    use super::*;

    /// The workflow, its statuses and transitions, and the workflow its
    /// history row names.
    fn workflow(conn: &Connection) -> Vec<String> {
        let mut rows = Vec::new();
        for sql in [
            "SELECT id || ':' || gid || ':' || name FROM workflows ORDER BY id",
            "SELECT id || ':' || gid || ':' || workflow_id FROM statuses ORDER BY id",
            "SELECT id || ':' || gid || ':' || IFNULL(from_status_id, 0) || ':' || to_status_id
               FROM transitions ORDER BY id",
            "SELECT id || ':' || IFNULL(workflow_id, 0) FROM workflow_changes ORDER BY id",
        ] {
            let mut stmt = conn.prepare(sql).unwrap();
            rows.extend(
                stmt.query_map([], |row| row.get::<_, String>(0))
                    .unwrap()
                    .map(Result::unwrap),
            );
        }
        rows
    }

    #[test]
    fn when_its_undo_log_is_applied_then_every_row_is_back_as_before() {
        let (_dir, mut store) = seeded();
        store
            .connection()
            .execute_batch(&format!(
                "INSERT INTO statuses (workflow_id, name, status_group, position, gid)
                     VALUES (1, 'done', 'done', 2, 'gid-done');
                 INSERT INTO transitions (workflow_id, from_status_id, to_status_id, gid)
                     VALUES (1, 1, 2, 'gid-t1'), (1, NULL, 1, 'gid-t2');
                 INSERT INTO workflow_changes (workspace_id, workflow_id, workflow_name, change,
                                               changed_at)
                     VALUES (1, 1, 'work', '{{}}', '{AT}');"
            ))
            .unwrap();
        let before = workflow(store.connection());
        let undo_log = recorded(&mut store, |tx| {
            tx.execute("DELETE FROM workflows WHERE id = 1", [])
                .map(|_| ())
        });

        apply(&store, &undo_log);

        assert_eq!(workflow(store.connection()), before);
    }
}

mod given_a_write_that_also_changes_this_machines_own_tables {
    use super::*;

    mod when_its_undo_log_is_applied {
        use super::*;

        #[test]
        fn then_the_own_tables_keep_what_it_wrote() {
            let (_dir, mut store) = seeded();
            let undo_log = recorded(&mut store, |tx| {
                add_entry(tx, 1)?;
                tx.execute(
                    "INSERT INTO sync_state (key, value) VALUES ('cursor', '7')",
                    [],
                )?;
                Ok(())
            });
            apply(&store, &undo_log);

            let cursor: String = store
                .connection()
                .query_row(
                    "SELECT value FROM sync_state WHERE key = 'cursor'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(cursor, "7");
        }
    }
}

mod given_a_write_that_updates_one_column_of_a_row {
    use super::*;

    mod when_a_write_never_rewound_changes_another_column_and_the_first_is_taken_back {
        use super::*;

        /// The session's write count, which the recorded write changed, and
        /// its last activity, which the later write changed.
        fn act() -> (i64, String) {
            let (_dir, mut store) = seeded();
            let undo_log = recorded(&mut store, |tx| {
                tx.execute(
                    "UPDATE sessions SET write_count = write_count + 1 WHERE id = 1",
                    [],
                )?;
                Ok(())
            });
            store
                .connection()
                .execute(
                    "UPDATE sessions SET last_activity_at = '2026-12-12T11:00:00.000Z' WHERE id = 1",
                    [],
                )
                .unwrap();
            apply(&store, &undo_log);
            store
                .connection()
                .query_row(
                    "SELECT write_count, last_activity_at FROM sessions WHERE id = 1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap()
        }

        #[test]
        fn then_the_column_it_changed_is_put_back() {
            let (write_count, _last_activity) = act();

            assert_eq!(write_count, 0);
        }

        #[test]
        fn then_the_column_the_later_write_changed_keeps_its_value() {
            let (_write_count, last_activity) = act();

            assert_eq!(last_activity, "2026-12-12T11:00:00.000Z");
        }
    }
}

mod given_two_writes_recorded_one_after_the_other {
    use super::*;

    mod when_their_undo_logs_are_applied_newest_first {
        use super::*;

        fn act() -> (Vec<String>, Vec<String>) {
            let (_dir, mut store) = seeded();
            let before = state(store.connection());
            let first = recorded(&mut store, |tx| add_entry(tx, 1));
            let second = recorded(&mut store, |tx| {
                tx.execute("UPDATE entries SET title = 'renamed' WHERE number = 1", [])?;
                add_entry(tx, 2)
            });
            apply(&store, &second);
            apply(&store, &first);
            (before, state(store.connection()))
        }

        #[test]
        fn then_every_row_is_as_before_both() {
            let (before, after) = act();

            assert_eq!(after, before);
        }
    }
}

mod given_a_workspace_the_size_of_the_recorded_day {
    use super::*;

    /// NFR-004: an own write to a linked workspace adds at most 50 ms for its
    /// undo log, on a workspace the size of the recorded day (729
    /// operations, T3.10): here 729 entries with a version each. The added
    /// time is recording the write, inverting its changes, and logging them.
    /// A timing, so it runs by hand:
    /// `cargo test --release -p orcnotes-core --test undo_log -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing: run by hand and record the result"]
    fn when_a_write_keeps_an_undo_log_then_it_adds_under_fifty_milliseconds() {
        let (dir, mut store) = seeded();
        store
            .write(|tx| {
                for number in 1..=729 {
                    add_entry(tx, number)?;
                }
                Ok(())
            })
            .unwrap();
        const WRITES: i64 = 100;
        let plain = std::time::Instant::now();
        for number in 0..WRITES {
            store.write(|tx| Ok(add_entry(tx, 1000 + number)?)).unwrap();
        }
        let plain = plain.elapsed() / WRITES as u32;
        let logged = std::time::Instant::now();
        for number in 0..WRITES {
            store
                .write(|tx| {
                    let mut recording = undo::record(tx)?;
                    add_entry(tx, 2000 + number)?;
                    let undo_log = undo::undo_of(&[recording.changes()?])?;
                    let op = format!("op-{number}");
                    undo::log_unconfirmed(tx, &op, "gid-w", "machine", "entry.add", AT, &undo_log)
                })
                .unwrap();
        }
        let logged = logged.elapsed() / WRITES as u32;
        // A command opens its own connection, which adds the recording
        // triggers at its first write.
        let fresh = Store::open(dir.path()).unwrap();
        let installing = std::time::Instant::now();
        drop(undo::record(fresh.connection()).unwrap());
        let installing = installing.elapsed();
        let added = logged.saturating_sub(plain) + installing;
        eprintln!(
            "a write takes {plain:?}, {logged:?} with its undo log, plus {installing:?} for a new connection's triggers: {added:?} added"
        );
        assert!(
            added < std::time::Duration::from_millis(50),
            "{added:?} added"
        );
    }
}

/// A row outside the operations a rewind takes back that must name a row
/// it takes back, as a global instruction's pending row names a session
/// this machine started ahead of the service's order: set aside, and put
/// back by the session's global ID (sync-service FR-019; review of PR
/// #210, M1).
mod given_a_pending_row_naming_a_session_an_unconfirmed_write_started {
    use super::*;

    /// The session s2, started by this machine's unconfirmed operation
    /// `op-s2`, with a global instruction pending in it that no rewound
    /// operation wrote: s2's row ID.
    fn started(store: &mut Store) -> i64 {
        let undo_log = recorded(store, |tx| {
            tx.execute(
                "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at, gid)
                 VALUES (1, 's2', 'codex', ?1, ?1, 'gid-s2')",
                [AT],
            )?;
            Ok(())
        });
        let conn = store.connection();
        undo::log_unconfirmed(
            conn,
            "op-s2",
            "gid-w",
            "machine",
            "session.start",
            AT,
            &undo_log,
        )
        .unwrap();
        let s2: i64 = conn
            .query_row("SELECT id FROM sessions WHERE gid = 'gid-s2'", [], |row| {
                row.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO instructions (layer, cadence, text, created_at, updated_at)
             VALUES ('global', 'start', 'Read the plan first.', ?1, ?1)",
            [AT],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO pending_instructions (session_id, instruction_id, moment, write_count, due_at)
             VALUES (?1, last_insert_rowid(), 'start', 0, ?2)",
            params![s2, AT],
        )
        .unwrap();
        s2
    }

    fn pending(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare(
                "SELECT s.gid FROM pending_instructions p JOIN sessions s ON s.id = p.session_id
                  ORDER BY s.gid",
            )
            .unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    mod when_it_is_rewound {
        use super::*;

        #[test]
        fn then_the_rewind_is_made() {
            let (_dir, mut store) = seeded();
            started(&mut store);

            let rewound = undo::rewind(store.connection(), "gid-w").unwrap();

            assert!(rewound.is_ok(), "{rewound:?}");
        }

        #[test]
        fn then_the_pending_row_is_set_aside_with_the_session() {
            let (_dir, mut store) = seeded();
            started(&mut store);

            undo::rewind(store.connection(), "gid-w").unwrap().unwrap();

            assert_eq!(pending(store.connection()), Vec::<String>::new());
        }
    }

    mod when_an_arrival_takes_the_sessions_row_id_and_the_session_is_started_again {
        use super::*;

        fn act() -> (tempfile::TempDir, Store) {
            let (dir, mut store) = seeded();
            let s2 = started(&mut store);
            let conn = store.connection();
            undo::rewind(conn, "gid-w").unwrap().unwrap();
            conn.execute(
                "INSERT INTO sessions (id, workspace_id, name, harness, created_at, last_activity_at, gid)
                 VALUES (?1, 1, 'm2', 'claude-code', ?2, ?2, 'gid-m2')",
                params![s2, AT],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at, gid)
                 VALUES (1, 's2', 'codex', ?1, ?1, 'gid-s2')",
                [AT],
            )
            .unwrap();
            undo::put_back(conn).unwrap();
            (dir, store)
        }

        #[test]
        fn then_the_pending_row_names_the_session_by_its_global_id() {
            let (_dir, store) = act();

            assert_eq!(pending(store.connection()), vec!["gid-s2".to_owned()]);
        }
    }

    mod when_the_session_doesnt_come_back {
        use super::*;

        #[test]
        fn then_the_pending_row_goes_with_it() {
            let (_dir, mut store) = seeded();
            started(&mut store);
            let conn = store.connection();
            undo::rewind(conn, "gid-w").unwrap().unwrap();

            undo::put_back(conn).unwrap();
            undo::forget_set_aside(conn).unwrap();

            assert_eq!(
                conn.query_row("SELECT COUNT(*) FROM pending_instructions", [], |row| row
                    .get::<_, i64>(
                    0
                ))
                .unwrap(),
                0
            );
        }
    }
}

mod given_a_checkpoint_with_items_naming_a_session_an_unconfirmed_write_started {
    use super::*;

    /// The session s2, started by this machine's unconfirmed operation
    /// `op-s2`, which gave it its global ID after inserting it, and a
    /// checkpoint with one item opened in it by a write no rewound operation
    /// wrote: s2's row ID.
    fn started(store: &mut Store) -> i64 {
        let undo_log = recorded(store, |tx| {
            tx.execute(
                "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at)
                 VALUES (1, 's2', 'codex', ?1, ?1)",
                [AT],
            )?;
            tx.execute(
                "UPDATE sessions SET gid = 'gid-s2' WHERE id = last_insert_rowid()",
                [],
            )?;
            Ok(())
        });
        let conn = store.connection();
        undo::log_unconfirmed(
            conn,
            "op-s2",
            "gid-w",
            "machine",
            "session.start",
            AT,
            &undo_log,
        )
        .unwrap();
        let s2: i64 = conn
            .query_row("SELECT id FROM sessions WHERE gid = 'gid-s2'", [], |row| {
                row.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO checkpoints (session_id, number, opened_at, opened_by, opened_write_count, gid)
             VALUES (?1, 1, ?2, 'run', 0, 'gid-cp')",
            params![s2, AT],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO checkpoint_items (checkpoint_id, number, kind)
             VALUES (last_insert_rowid(), 1, 'friction')",
            [],
        )
        .unwrap();
        s2
    }

    /// The global ID of the session each checkpoint item's checkpoint is in.
    fn items(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare(
                "SELECT s.gid FROM checkpoint_items i
                   JOIN checkpoints c ON c.id = i.checkpoint_id
                   JOIN sessions s ON s.id = c.session_id
                  ORDER BY s.gid",
            )
            .unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    mod when_it_is_rewound {
        use super::*;

        #[test]
        fn then_the_rewind_is_made() {
            let (_dir, mut store) = seeded();
            started(&mut store);

            let rewound = undo::rewind(store.connection(), "gid-w").unwrap();

            assert!(rewound.is_ok(), "{rewound:?}");
        }
    }

    mod when_an_arrival_takes_the_sessions_row_id_and_the_session_is_started_again {
        use super::*;

        fn act() -> (tempfile::TempDir, Store) {
            let (dir, mut store) = seeded();
            let s2 = started(&mut store);
            let conn = store.connection();
            undo::rewind(conn, "gid-w").unwrap().unwrap();
            conn.execute(
                "INSERT INTO sessions (id, workspace_id, name, harness, created_at, last_activity_at, gid)
                 VALUES (?1, 1, 'm2', 'claude-code', ?2, ?2, 'gid-m2')",
                params![s2, AT],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at, gid)
                 VALUES (1, 's2', 'codex', ?1, ?1, 'gid-s2')",
                [AT],
            )
            .unwrap();
            undo::put_back(conn).unwrap();
            (dir, store)
        }

        #[test]
        fn then_the_checkpoints_item_is_back_in_the_sessions_checkpoint() {
            let (_dir, store) = act();

            assert_eq!(items(store.connection()), vec!["gid-s2".to_owned()]);
        }
    }
}

/// The titles of the entries `store` holds, in order.
fn titles(store: &Store) -> Vec<String> {
    let mut stmt = store
        .connection()
        .prepare("SELECT title FROM entries ORDER BY id")
        .unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn write_entry(store: &mut Store, number: i64) {
    store
        .write_unscoped(|tx| add_entry(tx, number).map_err(Into::into))
        .unwrap();
}

/// The undo log of entry 1's write alone, captured from a fresh store.
fn first_write_alone() -> String {
    let (_dir, mut store) = seeded();
    store.capture_undo();
    write_entry(&mut store, 1);
    store.take_undo().unwrap()
}

/// Entry 1 written, then entry 2 written in an atomic unit that commits
/// when `commit`, every write captured for an undo log, in a catch-up when
/// `catching_up`. Returns the store, with the catch-up ended, and the undo
/// log (#227).
fn atomic_after_a_write(commit: bool, catching_up: bool) -> (tempfile::TempDir, Store, String) {
    let (dir, mut store) = seeded();
    if catching_up {
        store.begin_catch_up().unwrap();
    }
    store.capture_undo();
    write_entry(&mut store, 1);
    let atomic = store.begin_atomic().unwrap();
    write_entry(&mut store, 2);
    store.end_atomic(atomic, commit).unwrap();
    let undo = store.take_undo().unwrap();
    store.end_catch_up(true).unwrap();
    (dir, store, undo)
}

/// The tests of an atomic unit after a write, in a catch-up when
/// `$catching_up`.
macro_rules! an_atomic_unit_after_a_write {
    ($catching_up:expr) => {
        mod when_the_unit_rolls_back {
            use super::*;

            #[test]
            fn then_the_database_holds_only_the_first_write() {
                let (_dir, store, _undo) = atomic_after_a_write(false, $catching_up);

                assert_eq!(titles(&store), ["entry 1"]);
            }

            #[test]
            fn then_the_undo_log_holds_only_the_first_write() {
                let (_dir, _store, undo) = atomic_after_a_write(false, $catching_up);

                assert_eq!(undo, first_write_alone());
            }
        }

        mod when_the_unit_commits {
            use super::*;

            #[test]
            fn then_the_database_holds_both_writes() {
                let (_dir, store, _undo) = atomic_after_a_write(true, $catching_up);

                assert_eq!(titles(&store), ["entry 1", "entry 2"]);
            }

            #[test]
            fn then_the_undo_log_takes_back_both_writes() {
                let (_dir, store, undo) = atomic_after_a_write(true, $catching_up);
                apply(&store, &undo);

                assert_eq!(titles(&store), Vec::<String>::new());
            }
        }
    };
}

mod given_an_atomic_unit_after_a_write_in_a_catch_up {
    use super::*;

    an_atomic_unit_after_a_write!(true);
}

mod given_an_atomic_unit_after_a_write_outside_a_catch_up {
    use super::*;

    an_atomic_unit_after_a_write!(false);

    #[test]
    fn when_the_unit_ends_then_the_store_is_no_longer_in_a_transaction() {
        let (_dir, mut store) = seeded();
        let atomic = store.begin_atomic().unwrap();
        store.end_atomic(atomic, true).unwrap();

        assert!(!store.catching_up());
    }
}
