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
            undo::put_back(conn, "op-s2").unwrap();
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

            undo::put_back(conn, "op-s2").unwrap();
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
            undo::put_back(conn, "op-s2").unwrap();
            (dir, store)
        }

        #[test]
        fn then_the_checkpoints_item_is_back_in_the_sessions_checkpoint() {
            let (_dir, store) = act();

            assert_eq!(items(store.connection()), vec!["gid-s2".to_owned()]);
        }
    }
}

/// Issue #301: a `CHECK` requires a reference the column's type lets be
/// empty, by the row's kind, in a row that a write no rewound operation
/// wrote made.
mod given_rows_a_check_makes_name_what_an_unconfirmed_write_made {
    use super::*;

    /// What this machine's unconfirmed operation `op-made` makes in s1.
    fn make(tx: &Connection) -> rusqlite::Result<()> {
        tx.execute_batch(&format!(
            "INSERT INTO entries (workspace_id, number, session_id, workflow_id, status_id,
                                  title, version, created_at, updated_at, gid)
                 VALUES (1, 1, 1, 1, 1, 'Test it', 1, '{AT}', '{AT}', 'gid-e');
             INSERT INTO fog_items (workspace_id, number, session_id, title, created_at,
                                    updated_at, gid)
                 VALUES (1, 1, 1, 'Which way?', '{AT}', '{AT}', 'gid-f');
             INSERT INTO log_lines (session_id, text, written_at, gid)
                 VALUES (1, 'It will be done.', '{AT}', 'gid-l');"
        ))
    }

    /// The rows naming them: a checkpoint's items, one of them settled, and
    /// a retro's link.
    fn named() -> (tempfile::TempDir, Store) {
        let (dir, mut store) = seeded();
        let undo_log = recorded(&mut store, make);
        let conn = store.connection();
        undo::log_unconfirmed(
            conn, "op-made", "gid-w", "machine", "log.add", AT, &undo_log,
        )
        .unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO checkpoints (session_id, number, opened_at, opened_by, opened_write_count, gid)
                 VALUES (1, 1, '{AT}', 'cadence', 0, 'gid-cp');
             INSERT INTO checkpoint_items (checkpoint_id, number, kind, entry_id, fog_id,
                                           log_line_id, outcome, settled_at)
                 VALUES (1, 1, 'overdue', (SELECT id FROM entries), NULL, NULL, NULL, NULL),
                        (1, 2, 'open_fog', NULL, (SELECT id FROM fog_items), NULL, NULL, NULL),
                        (1, 3, 'log_line', NULL, NULL, (SELECT id FROM log_lines), 'no-promise', '{AT}'),
                        (1, 4, 'friction', NULL, NULL, NULL, NULL, NULL);
             INSERT INTO retros (session_id, number, summary, since, recorded_at, gid)
                 VALUES (1, 1, 'It went well.', '{AT}', '{AT}', 'gid-r');
             INSERT INTO retro_links (retro_id, kind, entry_id)
                 VALUES (1, 'entry', (SELECT id FROM entries));"
        ))
        .unwrap();
        (dir, store)
    }

    /// Each checkpoint item and retro link, with what it names.
    fn naming(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare(
                "SELECT i.number || ' ' || COALESCE(e.gid, f.gid, l.gid, '') || ' '
                        || IFNULL(i.outcome, 'pending')
                   FROM checkpoint_items i LEFT JOIN entries e ON e.id = i.entry_id
                   LEFT JOIN fog_items f ON f.id = i.fog_id
                   LEFT JOIN log_lines l ON l.id = i.log_line_id
                 UNION ALL
                 SELECT 'retro ' || e.gid FROM retro_links r JOIN entries e ON e.id = r.entry_id
                 ORDER BY 1",
            )
            .unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn when_it_is_rewound_then_only_what_names_nothing_it_made_stays() {
        let (_dir, store) = named();

        undo::rewind(store.connection(), "gid-w").unwrap().unwrap();

        assert_eq!(naming(store.connection()), vec!["4  pending"]);
    }

    #[test]
    fn when_it_is_rewound_and_made_again_then_each_names_its_row_as_before() {
        let (_dir, mut store) = named();
        let before = naming(store.connection());
        undo::rewind(store.connection(), "gid-w").unwrap().unwrap();
        store.write(|tx| Ok(make(tx)?)).unwrap();

        undo::put_back(store.connection(), "op-made").unwrap();

        assert_eq!(naming(store.connection()), before);
    }

    mod when_a_constraint_refuses_to_let_one_be_set_aside {
        use super::*;

        /// What they name before the rewind and after it, and what the
        /// rewind answered.
        fn act() -> (Vec<String>, Vec<String>, Result<(), String>) {
            let (_dir, store) = named();
            let conn = store.connection();
            conn.execute_batch(
                "CREATE TEMP TRIGGER kept BEFORE DELETE ON main.retro_links
                 BEGIN SELECT RAISE(ABORT, 'it stays'); END;",
            )
            .unwrap();
            let before = naming(conn);
            let rewound = undo::rewind(conn, "gid-w").unwrap().map(drop);
            (before, naming(conn), rewound)
        }

        #[test]
        fn then_the_rewind_says_it_cant_be_made() {
            let (_, _, rewound) = act();

            assert!(rewound.is_err_and(|why| why.contains("it stays")));
        }

        #[test]
        fn then_every_row_is_as_before() {
            let (before, after, _) = act();

            assert_eq!(after, before);
        }
    }
}

/// Issue #292: `op-move` moves an entry out of the status `doing`, and
/// `op-remove` deletes that status and its transitions; then another
/// workspace's rows take their IDs.
mod given_another_workspace_took_the_ids_of_a_status_unconfirmed_writes_emptied_and_removed {
    use super::*;

    fn taken() -> (tempfile::TempDir, Store) {
        let (dir, mut store) = seeded();
        store
            .connection()
            .execute_batch(&format!(
                "INSERT INTO statuses (workflow_id, name, status_group, position, gid)
                     VALUES (1, 'doing', 'in_progress', 2, 'gid-doing');
                 INSERT INTO transitions (workflow_id, from_status_id, to_status_id, gid)
                     VALUES (1, 1, 2, 'gid-t1'), (1, 2, 1, 'gid-t2'), (1, NULL, 2, 'gid-t3');
                 INSERT INTO entries (workspace_id, number, session_id, workflow_id, status_id, title,
                                      version, created_at, updated_at, gid)
                     VALUES (1, 1, 1, 1, 2, 'entry 1', 1, '{AT}', '{AT}', 'gid-e1');
                 INSERT INTO workspaces (name, repo_root, created_at, gid)
                     VALUES ('other', '/repos/other', '{AT}', 'gid-o');"
            ))
            .unwrap();
        log(
            &mut store,
            "op-move",
            "gid-w",
            "UPDATE entries SET status_id = 1 WHERE gid = 'gid-e1'",
        );
        log(
            &mut store,
            "op-remove",
            "gid-w",
            "DELETE FROM statuses WHERE gid = 'gid-doing'",
        );
        store
            .connection()
            .execute_batch(&format!(
                "INSERT INTO workflows (workspace_id, name, created_at, gid)
                     VALUES (2, 'theirs', '{AT}', 'gid-owf');
                 INSERT INTO statuses (workflow_id, name, status_group, position, gid)
                     VALUES (2, 'open', 'todo', 1, 'gid-open');
                 INSERT INTO transitions (workflow_id, from_status_id, to_status_id, gid)
                     VALUES (2, NULL, 2, 'gid-ot');"
            ))
            .unwrap();
        (dir, store)
    }

    /// Runs `sql` as the unconfirmed operation `op` of the workspace `gid`.
    fn log(store: &mut Store, op: &str, gid: &str, sql: &str) {
        let undo_log = recorded(store, |tx| tx.execute_batch(sql));
        undo::log_unconfirmed(
            store.connection(),
            op,
            gid,
            "machine",
            "entry.move",
            AT,
            &undo_log,
        )
        .unwrap();
    }

    fn listed(store: &Store, sql: &str) -> Vec<String> {
        let mut stmt = store.connection().prepare(sql).unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    mod when_they_are_rewound {
        use super::*;

        fn act() -> (tempfile::TempDir, Store) {
            let (dir, store) = taken();
            undo::rewind(store.connection(), "gid-w").unwrap().unwrap();
            (dir, store)
        }

        #[test]
        fn then_the_entry_is_back_in_the_status() {
            let (_dir, store) = act();

            assert_eq!(
                listed(
                    &store,
                    "SELECT s.gid FROM entries e JOIN statuses s ON s.id = e.status_id"
                ),
                vec!["gid-doing"]
            );
        }

        #[test]
        fn then_the_transitions_name_it_in_the_order_they_had() {
            let (_dir, store) = act();

            assert_eq!(
                listed(
                    &store,
                    "SELECT t.gid || ':' || IFNULL(f.gid, 'any') || ':' || o.gid
                       FROM transitions t LEFT JOIN statuses f ON f.id = t.from_status_id
                       JOIN statuses o ON o.id = t.to_status_id
                      WHERE t.workflow_id = 1 ORDER BY t.id"
                ),
                vec![
                    "gid-t1:gid-todo:gid-doing",
                    "gid-t2:gid-doing:gid-todo",
                    "gid-t3:any:gid-doing",
                ]
            );
        }

        #[test]
        fn then_the_other_workspaces_rows_keep_their_ids() {
            let (_dir, store) = act();

            assert_eq!(
                listed(
                    &store,
                    "SELECT s.gid || ':' || s.id || ':' || t.id || ':' || t.to_status_id
                       FROM statuses s JOIN transitions t ON t.workflow_id = s.workflow_id
                      WHERE s.workflow_id = 2"
                ),
                vec!["gid-open:2:1:2"]
            );
        }
    }

    /// The other workspace's own rewind names its row by the ID it took,
    /// which the first rewind had moved a row away from.
    #[test]
    fn when_the_other_workspace_is_rewound_after_them_then_its_own_row_is_changed_back() {
        let (_dir, mut store) = taken();
        log(
            &mut store,
            "op-other",
            "gid-o",
            "UPDATE statuses SET name = 'renamed' WHERE gid = 'gid-open'",
        );
        undo::rewind(store.connection(), "gid-w").unwrap().unwrap();

        undo::rewind(store.connection(), "gid-o").unwrap().unwrap();

        assert_eq!(
            listed(
                &store,
                "SELECT gid || ':' || name FROM statuses ORDER BY gid"
            ),
            vec!["gid-doing:doing", "gid-open:open", "gid-todo:todo"]
        );
    }
}

/// A fresh connect takes back only the unsent operations, so one sent and
/// not confirmed keeps its undo log. Here `op-sent` changes the workflow of
/// `bench`, `op-unsent` deletes the status `doing`, another workspace's
/// status takes its ID, and the connect abandons `op-unsent`.
mod given_an_abandoned_delete_put_a_row_back_under_another_id {
    use super::*;

    /// `doing` is made before `op-sent` unless `op-sent` itself makes it.
    fn abandoned(before: &str, sent: &str) -> (tempfile::TempDir, Store) {
        let (dir, mut store) = seeded();
        store
            .connection()
            .execute_batch(&format!(
                "{before}
                 INSERT INTO workspaces (name, repo_root, created_at, gid)
                     VALUES ('other', '/repos/other', '{AT}', 'gid-o');
                 INSERT INTO workflows (workspace_id, name, created_at, gid)
                     VALUES (2, 'theirs', '{AT}', 'gid-owf');"
            ))
            .unwrap();
        log_op(&mut store, "op-sent", Some(AT), sent);
        log_op(
            &mut store,
            "op-unsent",
            None,
            "UPDATE entries SET status_id = 1;
             DELETE FROM statuses WHERE gid = 'gid-doing';",
        );
        let conn = store.connection();
        conn.execute_batch(
            "INSERT INTO statuses (workflow_id, name, status_group, position, gid)
                 VALUES (2, 'open', 'todo', 1, 'gid-open');",
        )
        .unwrap();
        undo::abandon(conn, "gid-w").unwrap().unwrap();
        (dir, store)
    }

    /// Runs `sql` as this machine's unconfirmed operation `op` of `bench`,
    /// sent at `sent`.
    fn log_op(store: &mut Store, op: &str, sent: Option<&str>, sql: &str) {
        let undo_log = recorded(store, |tx| tx.execute_batch(sql));
        let conn = store.connection();
        conn.execute(
            "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope,
                                      recorded_at, sent_at)
             VALUES (?1, 'machine', (SELECT COUNT(*) + 1 FROM sync_outbox), 'gid-w',
                     'workflow.status', '{}', ?2, ?3)",
            params![op, AT, sent],
        )
        .unwrap();
        undo::log_unconfirmed(
            conn,
            op,
            "gid-w",
            "machine",
            "workflow.status",
            AT,
            &undo_log,
        )
        .unwrap();
    }

    const DOING: &str = "INSERT INTO statuses (workflow_id, name, status_group, position, gid)
                             VALUES (1, 'doing', 'in_progress', 2, 'gid-doing');";
    const ENTRY: &str = "INSERT INTO entries (workspace_id, number, session_id, workflow_id,
                                              status_id, title, version, created_at, updated_at, gid)
                             VALUES (1, 1, 1, 1, 2, 'entry 1', 1, '2026-12-12', '2026-12-12', 'gid-e1');";

    /// Each status, and the status each entry is in.
    fn held(store: &Store) -> Vec<String> {
        let mut stmt = store
            .connection()
            .prepare(
                "SELECT s.gid || ' ' || s.name || ' of ' || w.gid
                   FROM statuses s JOIN workflows w ON w.id = s.workflow_id
                  UNION ALL
                 SELECT e.gid || ' in ' || s.gid
                   FROM entries e JOIN statuses s ON s.id = e.status_id
                  ORDER BY 1",
            )
            .unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    const TODO: &str = "gid-todo todo of gid-wf";
    const OPEN: &str = "gid-open open of gid-owf";

    #[test]
    fn when_the_sent_operation_that_made_the_row_is_rewound_then_only_that_row_goes() {
        let (_dir, store) = abandoned("", DOING);

        undo::rewind(store.connection(), "gid-w").unwrap().unwrap();

        assert_eq!(held(&store), vec![OPEN, TODO]);
    }

    #[test]
    fn when_the_sent_operation_that_renamed_the_row_is_rewound_then_that_row_has_its_name_back() {
        let (_dir, store) = abandoned(
            DOING,
            "UPDATE statuses SET name = 'begun' WHERE gid = 'gid-doing';",
        );

        undo::rewind(store.connection(), "gid-w").unwrap().unwrap();

        assert_eq!(held(&store), vec!["gid-doing doing of gid-wf", OPEN, TODO]);
    }

    #[test]
    fn when_the_sent_operation_that_moved_an_entry_out_of_the_row_is_rewound_then_it_is_back_in_it()
    {
        let (_dir, store) = abandoned(
            &format!("{DOING}{ENTRY}"),
            "UPDATE entries SET status_id = 1 WHERE gid = 'gid-e1';",
        );

        undo::rewind(store.connection(), "gid-w").unwrap().unwrap();

        assert_eq!(
            held(&store),
            vec![
                "gid-doing doing of gid-wf",
                "gid-e1 in gid-doing",
                OPEN,
                TODO
            ]
        );
    }

    /// The row's new ID is taken too, once a later operation deletes it
    /// again, so the rewind moves it a second time.
    #[test]
    fn when_the_rewind_moves_the_row_again_then_the_sent_operation_follows_it() {
        let (_dir, mut store) = abandoned(
            DOING,
            "UPDATE statuses SET name = 'begun' WHERE gid = 'gid-doing';",
        );
        log_op(
            &mut store,
            "op-later",
            None,
            "DELETE FROM statuses WHERE gid = 'gid-doing';",
        );
        let conn = store.connection();
        conn.execute_batch(
            "INSERT INTO statuses (workflow_id, name, status_group, position, gid)
                 VALUES (2, 'shut', 'done', 2, 'gid-shut');",
        )
        .unwrap();

        undo::rewind(conn, "gid-w").unwrap().unwrap();

        assert_eq!(
            held(&store),
            vec![
                "gid-doing doing of gid-wf",
                OPEN,
                "gid-shut shut of gid-owf",
                TODO
            ]
        );
    }

    /// Review round 1 of PR #299: an unsent operation makes a status under
    /// the ID of the one `op-sent` deleted, and another deletes it. The
    /// other workspace has that ID while they're abandoned, and the ID they
    /// were moved to when `op-sent` is rewound.
    #[test]
    fn when_only_the_moved_rows_id_is_taken_then_the_row_the_sent_operation_deleted_is_back() {
        let (_dir, mut store) = seeded();
        store
            .connection()
            .execute_batch(&format!(
                "{DOING}
                 INSERT INTO workspaces (name, repo_root, created_at, gid)
                     VALUES ('other', '/repos/other', '{AT}', 'gid-o');
                 INSERT INTO workflows (workspace_id, name, created_at, gid)
                     VALUES (2, 'theirs', '{AT}', 'gid-owf');"
            ))
            .unwrap();
        let delete = "DELETE FROM statuses WHERE id = 2;";
        log_op(&mut store, "op-sent", Some(AT), delete);
        log_op(
            &mut store,
            "op-makes",
            None,
            "INSERT INTO statuses (workflow_id, name, status_group, position, gid)
                 VALUES (1, 'brief', 'waiting', 2, 'gid-brief');",
        );
        log_op(&mut store, "op-deletes", None, delete);
        let conn = store.connection();
        let theirs = |name: &str| {
            conn.execute(
                "INSERT INTO statuses (workflow_id, name, status_group, position, gid)
                     VALUES (2, ?1, 'todo', 1, 'gid-' || ?1)",
                [name],
            )
            .unwrap();
        };
        theirs("shut");
        undo::abandon(conn, "gid-w").unwrap().unwrap();
        conn.execute(
            "INSERT INTO statuses (id, workflow_id, name, status_group, position, gid)
                 VALUES (3, 2, 'open', 'todo', 2, 'gid-open')",
            [],
        )
        .unwrap();
        conn.execute("DELETE FROM statuses WHERE gid = 'gid-shut'", [])
            .unwrap();

        undo::rewind(conn, "gid-w").unwrap().unwrap();

        assert_eq!(held(&store), vec!["gid-doing doing of gid-wf", OPEN, TODO]);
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
