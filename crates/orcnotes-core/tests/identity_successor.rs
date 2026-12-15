//! How a database resolves a machine removed and added again to the
//! identity it has now (sync-service FR-041, issue #235): through the
//! `successor:` keys that a `workspace.link` naming its `former` identities
//! records, a chain of any length, never looping, and this machine's own
//! identities to the one it connects as.

use orcnotes_core::sync::identity;
use orcnotes_core::sync::links;
use orcnotes_core::sync::operation::MachineInfo;
use rusqlite::Connection;

const A: &str = "0193a1b2-0000-7000-8000-00000000000a";
const B: &str = "0193a1b2-0000-7000-8000-00000000000b";
const C: &str = "0193a1b2-0000-7000-8000-00000000000c";
const OTHER: &str = "0193a1b2-0000-7000-8000-0000000000ff";

/// A database with only the table the identities live in.
fn database() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE sync_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
        .unwrap();
    conn
}

fn known(id: &str) -> MachineInfo {
    MachineInfo {
        id: id.to_owned(),
        name: "machine".to_owned(),
        slot: 1,
    }
}

mod given_b_took_over_from_a_and_c_from_b {
    use super::*;

    fn setup() -> Connection {
        let conn = database();
        links::apply_former(&conn, B, &[A.to_owned()], &[known(B)]).unwrap();
        links::apply_former(&conn, C, &[B.to_owned()], &[known(C)]).unwrap();
        conn
    }

    #[test]
    fn when_a_is_resolved_then_it_is_c() {
        let conn = setup();

        assert_eq!(identity::current_of(&conn, A).unwrap(), C);
    }

    #[test]
    fn when_a_and_c_are_compared_then_they_are_the_same_machine() {
        let conn = setup();

        assert!(identity::same_machine(&conn, A, C).unwrap());
    }

    #[test]
    fn when_a_and_another_machine_are_compared_then_they_are_not_the_same() {
        let conn = setup();

        assert!(!identity::same_machine(&conn, A, OTHER).unwrap());
    }
}

mod given_successors_that_loop {
    use super::*;

    #[test]
    fn when_a_is_resolved_then_it_stops_at_the_loop() {
        let conn = database();
        identity::record_successor(&conn, A, B).unwrap();
        identity::record_successor(&conn, B, A).unwrap();

        assert_eq!(identity::current_of(&conn, A).unwrap(), B);
    }
}

mod given_a_link_whose_former_identity_the_writer_knew_as_listed {
    use super::*;

    #[test]
    fn when_it_is_applied_then_that_machine_resolves_to_itself() {
        let conn = database();

        links::apply_former(&conn, B, &[OTHER.to_owned()], &[known(B), known(OTHER)]).unwrap();

        assert_eq!(identity::current_of(&conn, OTHER).unwrap(), OTHER);
    }
}

mod given_a_link_naming_its_writer_as_former {
    use super::*;

    #[test]
    fn when_it_is_applied_then_the_writer_resolves_to_itself() {
        let conn = database();

        links::apply_former(&conn, B, &[B.to_owned()], &[known(B)]).unwrap();

        assert_eq!(identity::current_of(&conn, B).unwrap(), B);
    }
}

/// This machine connected to the service `s1` as A, and then, removed and
/// added again, as B.
mod given_this_machine_connected_as_a_then_as_b {
    use super::*;

    fn setup() -> Connection {
        let conn = database();
        identity::record(&conn, A, "s1").unwrap();
        identity::record(&conn, B, "s1").unwrap();
        conn.execute(
            "INSERT INTO sync_state (key, value) VALUES ('this_machine', ?1)",
            [B],
        )
        .unwrap();
        conn
    }

    /// A connect records no successor for a former identity the service
    /// still lists, so `a` stays `a` here as on every other machine (round
    /// 1 of #245's review, M1).
    #[test]
    fn when_a_is_resolved_then_it_is_a() {
        let conn = setup();

        assert_eq!(identity::current_of(&conn, A).unwrap(), A);
    }

    #[test]
    fn when_b_is_recorded_as_its_successor_and_a_is_resolved_then_it_is_b() {
        let conn = setup();
        identity::record_successor(&conn, A, B).unwrap();

        assert_eq!(identity::current_of(&conn, A).unwrap(), B);
    }

    #[test]
    fn when_its_former_identities_on_s1_are_read_then_they_are_a() {
        let conn = setup();

        assert_eq!(identity::former_on(&conn, "s1", B).unwrap(), [A]);
    }

    #[test]
    fn when_its_former_identities_on_another_service_are_read_then_there_are_none() {
        let conn = setup();

        assert_eq!(
            identity::former_on(&conn, "s2", B).unwrap(),
            Vec::<String>::new()
        );
    }
}

/// Round 2 of #245's review, M1: this machine was A on s1, then switched
/// to s2 as B.
mod given_this_machine_connected_as_a_on_s1_then_as_b_on_s2 {
    use super::*;

    fn setup() -> Connection {
        let conn = database();
        identity::record(&conn, A, "s1").unwrap();
        identity::record(&conn, B, "s2").unwrap();
        conn.execute(
            "INSERT INTO sync_state (key, value) VALUES ('this_machine', ?1)",
            [B],
        )
        .unwrap();
        conn
    }

    #[test]
    fn when_a_is_resolved_then_it_is_b() {
        let conn = setup();

        assert_eq!(identity::current_of(&conn, A).unwrap(), B);
    }

    #[test]
    fn when_another_machines_identity_is_resolved_then_it_is_itself() {
        let conn = setup();

        assert_eq!(identity::current_of(&conn, C).unwrap(), C);
    }
}
