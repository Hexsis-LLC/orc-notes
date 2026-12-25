//! An atomic unit of writes ([`Store::begin_atomic`]), after a write in a
//! catch-up and outside one: it commits or rolls back alone (#227).

use orcnotes_core::Store;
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

/// Entry 1 written, then entry 2 written in an atomic unit that commits
/// when `commit`, in a catch-up when `catching_up`. Returns the store, with
/// the catch-up ended (#227).
fn atomic_after_a_write(commit: bool, catching_up: bool) -> (tempfile::TempDir, Store) {
    let (dir, mut store) = seeded();
    if catching_up {
        store.begin_catch_up().unwrap();
    }
    write_entry(&mut store, 1);
    let atomic = store.begin_atomic().unwrap();
    write_entry(&mut store, 2);
    store.end_atomic(atomic, commit).unwrap();
    store.end_catch_up(true).unwrap();
    (dir, store)
}

/// The tests of an atomic unit after a write, in a catch-up when
/// `$catching_up`.
macro_rules! an_atomic_unit_after_a_write {
    ($catching_up:expr) => {
        #[test]
        fn when_the_unit_rolls_back_then_the_database_holds_only_the_first_write() {
            let (_dir, store) = atomic_after_a_write(false, $catching_up);

            assert_eq!(titles(&store), ["entry 1"]);
        }

        #[test]
        fn when_the_unit_commits_then_the_database_holds_both_writes() {
            let (_dir, store) = atomic_after_a_write(true, $catching_up);

            assert_eq!(titles(&store), ["entry 1", "entry 2"]);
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
