//! Which of this machine's identities a switch of service names in a
//! workspace's link (sync-service FR-041, issue #248): those recorded with
//! another service than the one it's on now that a session in that
//! workspace runs on.

use orcnotes_core::sync::identity;
use rusqlite::Connection;

/// This machine's identity on s1, which a session in workspace 1 runs on.
const ON_S1: &str = "0193a1b2-0000-7000-8000-00000000000a";
/// Its earlier identity on s2, which a session in workspace 1 runs on.
const EARLIER_ON_S2: &str = "0193a1b2-0000-7000-8000-00000000000b";
/// Its identity on s2 now.
const NOW_ON_S2: &str = "0193a1b2-0000-7000-8000-00000000000c";
/// Its identity on s3, which only a session in workspace 2 runs on.
const ON_S3: &str = "0193a1b2-0000-7000-8000-00000000000d";

/// A database with the tables the identities and sessions live in.
fn database() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE sync_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE machines (id INTEGER PRIMARY KEY, gid TEXT NOT NULL);
         CREATE TABLE sessions (id INTEGER PRIMARY KEY, workspace_id INTEGER NOT NULL,
                                machine_id INTEGER);",
    )
    .unwrap();
    conn
}

/// Records `machine` as this machine's identity on `service`, with a
/// session in the workspace `workspace` when one is given.
fn identity_with_session(conn: &Connection, machine: &str, service: &str, workspace: Option<i64>) {
    identity::record(conn, machine, service).unwrap();
    let Some(workspace) = workspace else {
        return;
    };
    conn.execute("INSERT INTO machines (gid) VALUES (?1)", [machine])
        .unwrap();
    conn.execute(
        "INSERT INTO sessions (workspace_id, machine_id) VALUES (?1, last_insert_rowid())",
        [workspace],
    )
    .unwrap();
}

mod given_this_machine_on_s2_with_identities_on_s1_s2_and_s3 {
    use super::*;

    fn setup() -> Connection {
        let conn = database();
        identity_with_session(&conn, ON_S1, "s1", Some(1));
        identity_with_session(&conn, EARLIER_ON_S2, "s2", Some(1));
        identity_with_session(&conn, ON_S3, "s3", Some(2));
        identity_with_session(&conn, NOW_ON_S2, "s2", None);
        conn
    }

    #[test]
    fn when_workspace_1_is_asked_for_then_the_identity_on_s1_is_named() {
        let conn = setup();

        let moved = identity::moved_onto_other_services(&conn, 1, NOW_ON_S2).unwrap();

        assert!(moved.contains(&ON_S1.to_owned()), "{moved:?}");
    }

    #[test]
    fn when_workspace_1_is_asked_for_then_the_earlier_identity_on_s2_is_left_out() {
        let conn = setup();

        let moved = identity::moved_onto_other_services(&conn, 1, NOW_ON_S2).unwrap();

        assert!(!moved.contains(&EARLIER_ON_S2.to_owned()), "{moved:?}");
    }

    #[test]
    fn when_workspace_1_is_asked_for_then_the_identity_with_no_session_in_it_is_left_out() {
        let conn = setup();

        let moved = identity::moved_onto_other_services(&conn, 1, NOW_ON_S2).unwrap();

        assert!(!moved.contains(&ON_S3.to_owned()), "{moved:?}");
    }
}

mod given_an_identity_with_no_service_recorded_as_current {
    use super::*;

    #[test]
    fn when_a_workspace_is_asked_for_then_none_is_named() {
        let conn = database();
        identity_with_session(&conn, ON_S1, "s1", Some(1));

        let moved = identity::moved_onto_other_services(&conn, 1, NOW_ON_S2).unwrap();

        assert_eq!(moved, Vec::<String>::new());
    }
}
