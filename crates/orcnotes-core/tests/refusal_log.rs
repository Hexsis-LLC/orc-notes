//! The refusal log's bound and its reach (retro-findings FR-058, FR-060,
//! NFR-005): it keeps its newest rows, and recording a refusal never creates
//! a database.

use orcnotes_core::Store;
use orcnotes_core::refusal::{self, KEEP, Refusal};
use orcnotes_core::store::DATABASE_FILE;

fn refusal() -> Refusal<'static> {
    Refusal {
        code: "ENTRY_NOT_FOUND",
        command: "entry show",
        locator: None,
        session: Some("s1"),
        hold: None,
    }
}

mod given_a_full_refusal_log {
    use super::*;

    fn setup() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        store
            .connection()
            .execute_batch(&format!(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {KEEP})
                 INSERT INTO refusals (code, command, refused_at) SELECT 'OLD', 'entry show', 't' FROM n;"
            ))
            .unwrap();
        (dir, store)
    }

    mod when_one_more_refusal_is_recorded {
        use super::*;

        fn act() -> (tempfile::TempDir, Store) {
            let (dir, store) = setup();
            refusal::record(dir.path(), &refusal());
            (dir, store)
        }

        #[test]
        fn then_it_keeps_10000_rows() {
            let (_dir, store) = act();
            let rows: i64 = store
                .connection()
                .query_row("SELECT COUNT(*) FROM refusals", [], |row| row.get(0))
                .unwrap();
            assert_eq!(rows, 10_000);
        }

        #[test]
        fn then_the_newest_row_is_kept() {
            let (_dir, store) = act();
            let newest: String = store
                .connection()
                .query_row(
                    "SELECT code FROM refusals ORDER BY id DESC LIMIT 1",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(newest, "ENTRY_NOT_FOUND");
        }
    }
}

mod given_a_data_folder_with_no_database {
    use super::*;

    #[test]
    fn when_a_refusal_is_recorded_then_no_database_is_created() {
        let dir = tempfile::tempdir().unwrap();
        refusal::record(dir.path(), &refusal());
        assert!(!dir.path().join(DATABASE_FILE).exists());
    }
}

mod given_a_database_at_an_older_schema {
    use super::*;

    #[test]
    fn when_a_refusal_is_recorded_then_the_database_stays_at_its_schema() {
        let dir = tempfile::tempdir().unwrap();
        let conn = rusqlite::Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        orcnotes_core::schema::create_at_version(&conn, 5).unwrap();
        drop(conn);
        refusal::record(dir.path(), &refusal());
        let conn = rusqlite::Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 5);
    }
}
