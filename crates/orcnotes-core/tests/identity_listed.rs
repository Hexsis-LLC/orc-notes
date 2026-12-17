//! A fresh connect keeps each identity the service lists itself in this
//! database (ADR 0028, issue #266): a successor recorded for it on another
//! service goes, and what named it names that successor.

use orcnotes_core::sync::identity;
use rusqlite::Connection;
use tempfile::TempDir;

/// The pc's identity on s1, which s1 still lists.
const PC_ON_S1: &str = "0193a1b2-0000-7000-8000-00000000001a";
/// The pc's identity on s2, which took over from it there.
const PC_ON_S2: &str = "0193a1b2-0000-7000-8000-00000000001b";
/// The box's identity on s1, removed there.
const BOX_ON_S1: &str = "0193a1b2-0000-7000-8000-00000000002a";
/// The box's identity on s1 after the admin added it again.
const BOX_AGAIN_ON_S1: &str = "0193a1b2-0000-7000-8000-00000000002b";
const AT: &str = "2026-12-17T10:00:00.000Z";

/// A database at the current schema, in its folder, with the workspace
/// `repo` and the pc's s1 identity, on which session 1 and entry 1 run.
/// Foreign keys hold, as on the store's own connections.
fn database() -> (TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    drop(orcnotes_core::Store::open(dir.path()).unwrap());
    let conn = Connection::open(dir.path().join(orcnotes_core::store::DATABASE_FILE)).unwrap();
    conn.pragma_update(None, "foreign_keys", true).unwrap();
    orcnotes_core::sync::scope::register(&conn).unwrap();
    conn.execute(
        "INSERT INTO workspaces (id, name, created_at) VALUES (1, 'repo', ?1)",
        [AT],
    )
    .unwrap();
    machine(&conn, 1, PC_ON_S1);
    conn.execute(
        "INSERT INTO sessions (id, workspace_id, name, harness, created_at, last_activity_at, machine_id)
         VALUES (1, 1, 'p1', 'codex', ?1, ?1, 1)",
        [AT],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO workflows (id, workspace_id, name, created_at) VALUES (1, 1, 'work', ?1)",
        [AT],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO statuses (id, workflow_id, name, status_group, position) VALUES (1, 1, 'todo', 'todo', 1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO entries (id, workspace_id, number, session_id, workflow_id, status_id, title, version, created_at, updated_at, runs_on)
         VALUES (1, 1, 1, 1, 1, 1, 'open work', 1, ?1, ?1, 1)",
        [AT],
    )
    .unwrap();
    (dir, conn)
}

/// Records the machine row `id` with the identity `gid`.
fn machine(conn: &Connection, id: i64, gid: &str) {
    conn.execute(
        "INSERT INTO machines (id, gid, name, kind, added_at) VALUES (?1, ?2, 'pc', 'connected', ?3)",
        rusqlite::params![id, gid, AT],
    )
    .unwrap();
}

/// The identity session `session` runs on.
fn machine_of(conn: &Connection, session: i64) -> String {
    conn.query_row(
        "SELECT m.gid FROM sessions s JOIN machines m ON m.id = s.machine_id WHERE s.id = ?1",
        [session],
        |row| row.get(0),
    )
    .unwrap()
}

/// The identity entry `entry` runs on, if its row names one there is.
fn runs_on_of(conn: &Connection, entry: i64) -> Option<String> {
    conn.query_row(
        "SELECT m.gid FROM entries e LEFT JOIN machines m ON m.id = e.runs_on WHERE e.id = ?1",
        [entry],
        |row| row.get(0),
    )
    .unwrap()
}

/// Back on s1, which lists the pc's s1 identity: on s2 the pc's link took
/// it over to its s2 identity, and on s1 the box's was taken over before
/// this machine left.
mod given_a_successor_for_an_identity_s1_lists {
    use super::*;

    fn act() -> (TempDir, Connection) {
        let (dir, conn) = database();
        identity::record_successor(&conn, PC_ON_S1, PC_ON_S2).unwrap();
        identity::record_successor(&conn, BOX_ON_S1, BOX_AGAIN_ON_S1).unwrap();

        identity::keep_listed_whole(&conn, &[PC_ON_S1.to_owned()]).unwrap();

        (dir, conn)
    }

    #[test]
    fn then_the_listed_identity_is_itself() {
        let (_dir, conn) = act();

        assert_eq!(identity::current_of(&conn, PC_ON_S1).unwrap(), PC_ON_S1);
    }

    #[test]
    fn then_the_session_runs_on_the_identity_that_took_over_from_it() {
        let (_dir, conn) = act();

        assert_eq!(machine_of(&conn, 1), PC_ON_S2);
    }

    #[test]
    fn then_an_identity_s1_no_longer_lists_keeps_its_successor() {
        let (_dir, conn) = act();

        assert_eq!(
            identity::current_of(&conn, BOX_ON_S1).unwrap(),
            BOX_AGAIN_ON_S1
        );
    }
}

/// Round 1 of #268's review, H1: as above, but a session the pc started on
/// s2 gave the database a machine row for the pc's s2 identity too.
mod given_a_successor_with_its_own_machine_row {
    use super::*;

    fn act() -> (TempDir, Connection, orcnotes_core::Result<()>) {
        let (dir, conn) = database();
        machine(&conn, 2, PC_ON_S2);
        identity::record_successor(&conn, PC_ON_S1, PC_ON_S2).unwrap();

        let kept = identity::keep_listed_whole(&conn, &[PC_ON_S1.to_owned()]);

        (dir, conn, kept)
    }

    #[test]
    fn then_it_keeps_the_identity_whole() {
        let (_dir, conn, kept) = act();

        assert!(kept.is_ok(), "{kept:?}");
        assert_eq!(identity::current_of(&conn, PC_ON_S1).unwrap(), PC_ON_S1);
    }

    #[test]
    fn then_the_session_runs_on_the_successors_row() {
        let (_dir, conn, _) = act();

        assert_eq!(machine_of(&conn, 1), PC_ON_S2);
    }

    #[test]
    fn then_the_entry_runs_on_the_successors_row() {
        let (_dir, conn, _) = act();

        assert_eq!(runs_on_of(&conn, 1).as_deref(), Some(PC_ON_S2));
    }

    /// A guard: it passes without the fix too.
    #[test]
    fn then_one_machine_row_names_the_successor() {
        let (_dir, conn, _) = act();

        let rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM machines WHERE gid = ?1",
                [PC_ON_S2],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(rows, 1);
    }
}
