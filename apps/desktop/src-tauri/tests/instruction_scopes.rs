//! The Instructions screen's read of scopes and owners (sync-service phase
//! 5, FR-036): this machine once it has connected, and each instruction's
//! owner.

mod support;

use orcnotes_desktop::commands;
use support::seeded;

const MAC: &str = "0193a1b2-0000-7000-8000-0000000000aa";

mod given_a_machine_that_has_connected_as_the_mac {
    use super::*;

    fn read() -> serde_json::Value {
        let seeded = seeded();
        let conn = rusqlite::Connection::open(seeded.dir.path().join("orcnotes.db")).unwrap();
        orcnotes_core::instruction::record_this_machine(&conn, MAC, "mac").unwrap();
        drop(conn);
        commands::machine_instructions(&seeded.state).unwrap()
    }

    #[test]
    fn when_its_instructions_are_read_then_this_machine_is_the_mac() {
        let read = read();

        assert_eq!(
            read["this_machine"],
            serde_json::json!({"id": MAC, "name": "mac"})
        );
    }

    #[test]
    fn when_its_instructions_are_read_then_its_global_one_is_owned_by_the_mac() {
        let read = read();

        assert_eq!(read["global"][0]["owner"]["name"], "mac");
    }
}

#[test]
fn given_a_machine_that_never_connected_when_its_instructions_are_read_then_no_machine_is_named() {
    let seeded = seeded();

    let read = commands::machine_instructions(&seeded.state).unwrap();

    assert_eq!(
        (&read["this_machine"], &read["global"][0]["owner"]),
        (&serde_json::Value::Null, &serde_json::Value::Null)
    );
}
