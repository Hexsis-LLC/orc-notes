//! A fresh connect keeps each identity the service lists itself in this
//! database (ADR 0028, issue #266): a successor recorded for it on another
//! service goes, and what named it names that successor.

use orcnotes_core::sync::identity;
use rusqlite::Connection;

/// The pc's identity on s1, which s1 still lists.
const PC_ON_S1: &str = "0193a1b2-0000-7000-8000-00000000001a";
/// The pc's identity on s2, which took over from it there.
const PC_ON_S2: &str = "0193a1b2-0000-7000-8000-00000000001b";
/// The box's identity on s1, removed there.
const BOX_ON_S1: &str = "0193a1b2-0000-7000-8000-00000000002a";
/// The box's identity on s1 after the admin added it again.
const BOX_AGAIN_ON_S1: &str = "0193a1b2-0000-7000-8000-00000000002b";

/// A database with the tables the identities, sessions and entries live
/// in.
fn database() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE sync_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE machines (id INTEGER PRIMARY KEY, gid TEXT NOT NULL);
         CREATE TABLE sessions (id INTEGER PRIMARY KEY, machine_id INTEGER);",
    )
    .unwrap();
    conn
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

/// Back on s1, which lists the pc's s1 identity: on s2 the pc's link took
/// it over to its s2 identity, which session 1 runs on as the pc's, and on
/// s1 the box's was taken over before this machine left.
mod given_a_successor_for_an_identity_s1_lists {
    use super::*;

    fn act() -> Connection {
        let conn = database();
        conn.execute("INSERT INTO machines (id, gid) VALUES (1, ?1)", [PC_ON_S1])
            .unwrap();
        conn.execute("INSERT INTO sessions (id, machine_id) VALUES (1, 1)", [])
            .unwrap();
        identity::record_successor(&conn, PC_ON_S1, PC_ON_S2).unwrap();
        identity::record_successor(&conn, BOX_ON_S1, BOX_AGAIN_ON_S1).unwrap();

        identity::keep_listed_whole(&conn, &[PC_ON_S1.to_owned()]).unwrap();

        conn
    }

    #[test]
    fn then_the_listed_identity_is_itself() {
        let conn = act();

        assert_eq!(identity::current_of(&conn, PC_ON_S1).unwrap(), PC_ON_S1);
    }

    #[test]
    fn then_the_session_runs_on_the_identity_that_took_over_from_it() {
        let conn = act();

        assert_eq!(machine_of(&conn, 1), PC_ON_S2);
    }

    #[test]
    fn then_an_identity_s1_no_longer_lists_keeps_its_successor() {
        let conn = act();

        assert_eq!(
            identity::current_of(&conn, BOX_ON_S1).unwrap(),
            BOX_AGAIN_ON_S1
        );
    }
}
