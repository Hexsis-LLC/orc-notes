//! The service's database: migrations that back up first and refuse a newer
//! schema, and nightly backups (FR-004, AC-008).

use orcnotes_sync_server::backup;
use orcnotes_sync_server::store::{DB_FILE, MIGRATIONS, Store};
use tempfile::TempDir;
use time::OffsetDateTime;
use time::macros::datetime;

const NOW: OffsetDateTime = datetime!(2026-11-30 14:00 UTC);

mod given_a_database_at_the_first_schema {
    use super::*;

    fn setup() -> TempDir {
        let dir = TempDir::new().expect("a temporary folder");
        Store::open_with(dir.path(), NOW, &MIGRATIONS[..1]).expect("opens");
        dir
    }

    mod when_a_newer_service_migrates_it {
        use super::*;

        const NEXT: &str = "CREATE TABLE later (id INTEGER PRIMARY KEY);";

        fn act() -> TempDir {
            let dir = setup();
            let migrations = [MIGRATIONS[0], NEXT];
            Store::open_with(dir.path(), NOW, &migrations).expect("migrates");
            dir
        }

        #[test]
        fn then_it_writes_a_backup_named_for_the_old_version_first_among_the_nightly_ones() {
            let dir = act();

            assert!(
                dir.path()
                    .join(backup::FOLDER)
                    .join("orcnotes-sync-2026-11-30T140000Z-before-v1.db")
                    .is_file()
            );
        }

        #[test]
        fn then_the_nightly_rotation_lists_its_backup() {
            let dir = act();

            assert_eq!(
                backup::list(&dir.path().join(backup::FOLDER))
                    .expect("lists")
                    .len(),
                1
            );
        }

        #[test]
        fn when_the_nightly_backup_of_the_same_day_runs_with_one_kept_then_the_nightly_one_stays() {
            // The upgrade at 01:00 UTC, before the 03:00 nightly backup.
            let dir = TempDir::new().expect("a temporary folder");
            let early = datetime!(2026-11-30 01:00 UTC);
            Store::open_with(dir.path(), early, &MIGRATIONS[..1]).expect("opens");
            let store =
                Store::open_with(dir.path(), early, &[MIGRATIONS[0], NEXT]).expect("migrates");

            let nightly = backup::run(&store, dir.path(), 1, datetime!(2026-11-30 03:00 UTC))
                .expect("backs up");

            assert_eq!(
                backup::list(&dir.path().join(backup::FOLDER)).expect("lists"),
                vec![nightly]
            );
        }

        #[test]
        fn when_the_same_days_nightly_runs_after_it_with_one_kept_then_the_nightly_one_just_written_stays()
         {
            // The upgrade at 10:00 UTC; that date's nightly backup, run late
            // after it, counts as taken at 03:00, before the upgrade's.
            let dir = TempDir::new().expect("a temporary folder");
            let late = datetime!(2026-11-30 10:00 UTC);
            Store::open_with(dir.path(), late, &MIGRATIONS[..1]).expect("opens");
            let store =
                Store::open_with(dir.path(), late, &[MIGRATIONS[0], NEXT]).expect("migrates");

            let nightly = backup::run(&store, dir.path(), 1, datetime!(2026-11-30 11:00 UTC))
                .expect("backs up");

            assert_eq!(
                backup::list(&dir.path().join(backup::FOLDER)).expect("lists"),
                vec![nightly]
            );
        }

        #[test]
        fn when_the_next_days_nightly_runs_with_two_kept_then_the_older_upgrade_backup_goes_first()
        {
            // The upgrade at 01:00 UTC, before that day's 03:00 nightly
            // backup, which sorts before it by name but after it in time.
            let dir = TempDir::new().expect("a temporary folder");
            let early = datetime!(2026-11-30 01:00 UTC);
            Store::open_with(dir.path(), early, &MIGRATIONS[..1]).expect("opens");
            let store =
                Store::open_with(dir.path(), early, &[MIGRATIONS[0], NEXT]).expect("migrates");
            let first = backup::run(&store, dir.path(), 2, datetime!(2026-11-30 03:00 UTC))
                .expect("backs up");

            let second = backup::run(&store, dir.path(), 2, datetime!(2026-12-01 03:00 UTC))
                .expect("backs up");

            assert_eq!(
                backup::list(&dir.path().join(backup::FOLDER)).expect("lists"),
                vec![first, second]
            );
        }

        #[test]
        fn when_later_nightly_backups_pass_the_number_kept_then_its_backup_ages_out() {
            let dir = act();
            let store = Store::open_with(dir.path(), NOW, &[MIGRATIONS[0], NEXT]).expect("opens");

            backup::run(&store, dir.path(), 1, NOW + time::Duration::days(1)).expect("backs up");

            assert!(
                !dir.path()
                    .join(backup::FOLDER)
                    .join("orcnotes-sync-2026-11-30T140000Z-before-v1.db")
                    .exists()
            );
        }

        #[test]
        fn then_the_backup_holds_the_old_schema() {
            let dir = act();
            let backup = rusqlite::Connection::open(
                dir.path()
                    .join(backup::FOLDER)
                    .join("orcnotes-sync-2026-11-30T140000Z-before-v1.db"),
            )
            .expect("the backup opens");

            let version: i64 = backup
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .expect("reads");

            assert_eq!(version, 1);
        }
    }

    /// Phase 3's operations come with schema 2, which a deployed phase 1 or
    /// 2 service's database migrates to on its first start.
    #[test]
    fn when_this_service_opens_it_with_a_machine_in_it_then_the_machine_is_kept() {
        let dir = setup();
        rusqlite::Connection::open(dir.path().join(DB_FILE))
            .expect("opens")
            .execute(
                "INSERT INTO machines (uid, name, slot, added_at) VALUES ('m1', 'mac', 1, 't')",
                [],
            )
            .expect("adds a machine");

        let machines = Store::open(dir.path(), NOW)
            .expect("migrates")
            .machines()
            .expect("lists");

        assert_eq!(machines[0].name, "mac");
    }

    #[test]
    fn when_it_is_opened_again_then_its_service_id_is_unchanged() {
        let dir = TempDir::new().expect("a temporary folder");
        let first = Store::open(dir.path(), NOW)
            .expect("opens")
            .service_id()
            .expect("an ID");

        let again = Store::open(dir.path(), NOW)
            .expect("opens")
            .service_id()
            .expect("an ID");

        assert_eq!(first, again);
    }
}

mod given_a_database_newer_than_the_service {
    use super::*;

    #[test]
    fn when_the_service_opens_it_then_it_is_refused() {
        let dir = TempDir::new().expect("a temporary folder");
        let conn = rusqlite::Connection::open(dir.path().join(DB_FILE)).expect("creates");
        conn.pragma_update(None, "user_version", 99)
            .expect("sets the version");
        drop(conn);

        let error = Store::open(dir.path(), NOW).err().expect("refused");

        assert!(
            error
                .0
                .contains("schema version 99, newer than this orcnotes-sync"),
            "{error}"
        );
    }
}

mod given_backups_from_three_nights {
    use super::*;

    fn setup() -> (TempDir, Store) {
        let dir = TempDir::new().expect("a temporary folder");
        let store = Store::open(dir.path(), NOW).expect("opens");
        for day in 1..=3 {
            let at = datetime!(2026-11-01 03:00 UTC)
                .replace_day(day)
                .expect("a day");
            backup::run(&store, dir.path(), 7, at).expect("backs up");
        }
        (dir, store)
    }

    #[test]
    fn when_a_fourth_runs_keeping_two_then_only_the_newest_two_remain() {
        let (dir, store) = setup();

        backup::run(&store, dir.path(), 2, datetime!(2026-11-04 03:00 UTC)).expect("backs up");
        let names: Vec<String> = backup::list(&dir.path().join(backup::FOLDER))
            .expect("lists")
            .iter()
            .filter_map(|path| path.file_name()?.to_str().map(str::to_string))
            .collect();

        assert_eq!(
            names,
            ["orcnotes-sync-2026-11-03.db", "orcnotes-sync-2026-11-04.db"]
        );
    }

    #[test]
    fn then_each_backup_is_a_database_with_the_service_id() {
        let (dir, store) = setup();
        let backup = rusqlite::Connection::open(
            dir.path()
                .join(backup::FOLDER)
                .join("orcnotes-sync-2026-11-02.db"),
        )
        .expect("opens");

        let id: String = backup
            .query_row("SELECT id FROM service", [], |row| row.get(0))
            .expect("reads");

        assert_eq!(id, store.service_id().expect("an ID"));
    }
}

mod given_the_nightly_schedule {
    use super::*;

    #[test]
    fn when_it_is_afternoon_then_the_next_run_is_3am_tomorrow() {
        assert_eq!(backup::next_run(NOW), datetime!(2026-12-01 03:00 UTC));
    }

    #[test]
    fn when_it_is_just_before_3am_then_the_next_run_is_today() {
        assert_eq!(
            backup::next_run(datetime!(2026-11-30 02:59 UTC)),
            datetime!(2026-11-30 03:00 UTC)
        );
    }
}
