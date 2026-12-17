//! The switches of service a database holds a workspace by (sync-service
//! FR-041, issue #266; the extra round of #268's review).

use orcnotes_core::sync::switch;
use rusqlite::Connection;
use tempfile::TempDir;

/// The workspace's global ID.
const WORKSPACE: &str = "0193a1b2-0000-7000-8000-00000000000a";
/// The share of the first switch of service.
const FIRST: &str = "0193a1b2-0000-7000-8000-00000000001a";
/// The share of the second.
const SECOND: &str = "0193a1b2-0000-7000-8000-00000000001b";

/// A database at the current schema, in its folder.
fn database() -> (TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    drop(orcnotes_core::Store::open(dir.path()).unwrap());
    let conn = Connection::open(dir.path().join(orcnotes_core::store::DATABASE_FILE)).unwrap();
    (dir, conn)
}

mod given_a_workspace_no_switch_set_up {
    use super::*;

    #[test]
    fn then_it_is_held_by_its_global_id() {
        let (_dir, conn) = database();

        assert_eq!(
            switch::held(&conn, WORKSPACE).unwrap(),
            vec![WORKSPACE.to_owned()]
        );
    }
}

mod given_a_database_took_the_share_of_a_second_switch {
    use super::*;

    fn act() -> (TempDir, Connection) {
        let (dir, conn) = database();
        switch::took(&conn, WORKSPACE, &[WORKSPACE.to_owned()], FIRST).unwrap();
        switch::took(
            &conn,
            WORKSPACE,
            &[WORKSPACE.to_owned(), FIRST.to_owned()],
            SECOND,
        )
        .unwrap();
        (dir, conn)
    }

    #[test]
    fn then_it_holds_the_workspace_by_every_switch_oldest_first() {
        let (_dir, conn) = act();

        assert_eq!(
            switch::held(&conn, WORKSPACE).unwrap(),
            vec![WORKSPACE.to_owned(), FIRST.to_owned(), SECOND.to_owned()]
        );
    }

    #[test]
    fn when_a_share_naming_no_switch_replaces_it_then_it_is_held_by_its_global_id() {
        let (_dir, conn) = act();

        switch::took(&conn, WORKSPACE, &[], FIRST).unwrap();

        assert_eq!(switch::last(&conn, WORKSPACE).unwrap(), WORKSPACE);
    }
}
