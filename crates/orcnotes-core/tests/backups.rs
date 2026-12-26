//! Which of the backups Orc Notes made of a database a daily look deletes,
//! and which files it never touches (prune-old-work FR-018, AC-010).

use orcnotes_core::names::legacy;
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use orcnotes_core::{Store, backups, clock};
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;

mod given_young_backups_of_more_than_two {
    use super::*;

    /// The names left after a look at a folder holding one backup of each
    /// `(label, days old)`.
    fn left(backups: &[(&str, i64)]) -> Vec<String> {
        let folder = Folder::new();
        for (label, days) in backups {
            folder.backup(label, days * DAY);
        }
        folder.look();
        folder.labels()
    }

    #[test]
    fn when_a_connects_backups_are_newer_then_the_newest_of_a_migration_stays() {
        let left = left(&[("v14", 9), ("v15", 8), ("renumber", 2), ("slot-numbers", 1)]);
        assert_eq!(left, ["slot-numbers", "v15"]);
    }

    #[test]
    fn when_the_two_newest_are_of_one_migration_then_the_second_is_of_another() {
        let left = left(&[("v14", 9), ("v15", 2), ("v15", 1)]);
        assert_eq!(left, ["v14", "v15"]);
    }

    #[test]
    fn when_all_are_of_one_migration_then_two_stay() {
        assert_eq!(left(&[("v15", 3), ("v15", 2), ("v15", 1)]), ["v15", "v15"]);
    }

    #[test]
    fn when_none_is_of_a_migration_then_the_two_newest_kinds_stay() {
        let left = left(&[("replace", 3), ("renumber", 2), ("slot-numbers", 1)]);
        assert_eq!(left, ["renumber", "slot-numbers"]);
    }

    #[test]
    fn when_one_is_from_before_the_rename_then_it_counts_as_one_of_them() {
        let folder = Folder::new();
        folder.backup("v15", DAY);
        folder.backup("v14", 2 * DAY);
        let old = folder.named(
            &format!("{}.backup-v7-{}", legacy::DATABASE_FILE, stamp(3 * DAY)),
            7,
            3 * DAY,
        );
        folder.look();
        assert!(!old.exists());
    }

    #[test]
    fn when_several_have_one_time_then_the_highest_counter_stays() {
        let folder = Folder::new();
        folder.backup("renumber", DAY);
        let first = name("v15", 2 * DAY);
        folder.named(&first, 15, 2 * DAY);
        let later: Vec<PathBuf> = (2..=11)
            .map(|counter| folder.named(&format!("{first}-{counter}"), 15, 2 * DAY))
            .collect();
        folder.look();
        assert!(later[9].exists());
    }
}

mod given_a_backup_near_30_days_old {
    use super::*;

    #[test]
    fn when_it_is_an_hour_short_of_30_days_then_it_stays() {
        let folder = Folder::new();
        let backup = folder.backup("v15", 30 * DAY - HOUR);
        folder.look();
        assert!(backup.exists());
    }

    #[test]
    fn when_it_is_an_hour_past_30_days_then_it_goes() {
        let folder = Folder::new();
        let backup = folder.backup("v15", 30 * DAY + HOUR);
        folder.look();
        assert!(!backup.exists());
    }

    #[test]
    fn when_only_the_name_is_past_30_days_then_it_stays() {
        let folder = Folder::new();
        let backup = folder.named(&name("v15", 40 * DAY), 15, DAY);
        folder.look();
        assert!(backup.exists());
    }

    #[test]
    fn when_only_the_files_time_is_past_30_days_then_it_stays() {
        let folder = Folder::new();
        let backup = folder.named(&name("v15", DAY), 15, 40 * DAY);
        folder.look();
        assert!(backup.exists());
    }
}

mod given_two_backups {
    use super::*;

    #[test]
    fn when_one_is_past_30_days_then_the_younger_one_stays() {
        let folder = Folder::new();
        folder.backup("v15", 31 * DAY);
        folder.backup("renumber", 29 * DAY);
        folder.look();
        assert_eq!(folder.labels(), ["renumber"]);
    }

    /// Its name can't say how old it is, so it neither goes nor takes the
    /// place of one that can.
    #[test]
    fn when_a_third_is_named_ahead_of_the_clock_then_all_three_stay() {
        let folder = Folder::new();
        folder.backup("v14", 2 * DAY);
        folder.backup("renumber", DAY);
        folder.named(&name("v15", -40 * DAY), 15, 40 * DAY);
        folder.look();
        assert_eq!(folder.labels(), ["renumber", "v14", "v15"]);
    }
}

mod given_a_database_made_5_days_ago {
    use super::*;

    /// The labels left after a look at a folder holding one backup of each
    /// `(label, days old)`.
    fn left(backups: &[(&str, i64)]) -> Vec<String> {
        let folder = Folder::new();
        for (label, days) in backups {
            folder.backup(label, days * DAY);
        }
        folder.look_since(5 * DAY);
        folder.labels()
    }

    #[test]
    fn when_every_backup_is_older_then_all_stay() {
        let left = left(&[("v13", 50), ("v14", 40), ("renumber", 7), ("v15", 6)]);
        assert_eq!(left, ["renumber", "v13", "v14", "v15"]);
    }

    #[test]
    fn when_three_backups_are_younger_then_two_of_them_stay_beside_the_older() {
        let left = left(&[("v13", 6), ("v14", 3), ("v15", 2), ("renumber", 1)]);
        assert_eq!(left, ["renumber", "v13", "v15"]);
    }

    #[test]
    fn when_none_is_older_then_the_look_says_nothing() {
        let folder = Folder::new();
        folder.backup("v15", DAY);
        assert_eq!(folder.look_since(5 * DAY), Vec::<String>::new());
    }
}

#[test]
fn given_a_folder_with_no_database_when_one_is_made_there_then_it_holds_the_time() {
    let before = clock::system_now();
    let folder = Folder::new();
    let after = clock::system_now();
    let made = folder.made_at();
    assert!(before <= made && made <= after, "{made}");
}

/// It holds no time it was made.
mod given_a_database_an_older_release_made {
    use super::*;

    const FIRST: &str = "2026-01-02T03:04:05.006Z";
    const LATER: &str = "2026-02-02T03:04:05.006Z";

    /// One with a skill acknowledged, a workspace of its own, and a session
    /// in it, made at these times.
    fn setup(acked: &str, workspace: &str, session: &str) -> Folder {
        let folder = Folder::at_version(SCHEMA_VERSION - 1);
        folder.store().connection().execute_batch(&format!(
            "INSERT INTO skill_acks (version, content_hash, acked_at) VALUES ('0.1.0', 'made-up', '{acked}');
             INSERT INTO workspaces (id, name, created_at) VALUES (1, 'own', '{workspace}');
             INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at)
             VALUES (1, 's1', 'claude-code', '{session}', '{session}');"
        )).unwrap();
        folder
    }

    #[test]
    fn when_its_first_row_is_an_acknowledged_skill_then_that_is_when_it_was_made() {
        assert_eq!(setup(FIRST, LATER, LATER).made_at(), FIRST);
    }

    #[test]
    fn when_its_first_row_is_a_workspace_then_that_is_when_it_was_made() {
        assert_eq!(setup(LATER, FIRST, LATER).made_at(), FIRST);
    }

    #[test]
    fn when_its_first_row_is_a_session_then_that_is_when_it_was_made() {
        assert_eq!(setup(LATER, LATER, FIRST).made_at(), FIRST);
    }

    /// Another machine made it, maybe before this database.
    #[test]
    fn when_an_older_workspace_came_from_another_machine_then_it_does_not_count() {
        let folder = setup(LATER, LATER, LATER);
        folder.store().connection().execute_batch(&format!(
            "INSERT INTO workspaces (id, name, created_at, received_at) VALUES (2, 'theirs', '{FIRST}', '{LATER}');
             INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at)
             VALUES (2, 's1', 'claude-code', '{FIRST}', '{FIRST}');"
        )).unwrap();
        assert_eq!(folder.made_at(), LATER);
    }

    #[test]
    fn when_it_has_no_such_row_then_it_counts_as_made_now() {
        let folder = Folder::at_version(SCHEMA_VERSION - 1);
        let before = clock::system_now();
        assert!(folder.made_at() >= before);
    }
}

mod given_a_database_that_is_damaged {
    use super::*;

    fn damaged() -> Folder {
        let folder = Folder::new();
        let path = folder.dir.path().join(DATABASE_FILE);
        let length = std::fs::metadata(&path).unwrap().len() as usize;
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[4_096..length].fill(0x5a);
        std::fs::write(&path, bytes).unwrap();
        folder
    }

    #[test]
    fn when_its_last_backup_is_past_30_days_then_it_stays() {
        let folder = damaged();
        let backup = folder.backup("v15", 40 * DAY);
        folder.look();
        assert!(backup.exists());
    }

    #[test]
    fn when_its_last_backup_is_past_30_days_then_the_look_says_why_it_stays() {
        let folder = damaged();
        folder.backup("v15", 40 * DAY);
        let said = folder.look();
        assert!(said[0].contains("damaged"), "{said:?}");
    }

    #[test]
    fn when_a_younger_backup_is_left_then_the_old_one_goes() {
        let folder = damaged();
        let old = folder.backup("v15", 40 * DAY);
        folder.backup("renumber", DAY);
        folder.look();
        assert!(!old.exists());
    }
}

mod given_a_folder_whose_database_is_gone {
    use super::*;

    #[test]
    fn when_its_last_backup_is_past_30_days_then_it_stays() {
        let folder = Folder::new();
        std::fs::remove_file(folder.dir.path().join(DATABASE_FILE)).unwrap();
        let backup = folder.backup("v15", 40 * DAY);
        folder.look();
        assert!(backup.exists());
    }

    #[test]
    fn when_its_last_backup_is_past_30_days_then_the_look_makes_no_database() {
        let folder = Folder::new();
        let database = folder.dir.path().join(DATABASE_FILE);
        std::fs::remove_file(&database).unwrap();
        folder.backup("v15", 40 * DAY);
        folder.look();
        assert!(!database.exists());
    }

    #[test]
    fn when_an_empty_file_stands_in_its_place_then_the_last_backup_stays() {
        let folder = Folder::new();
        std::fs::write(folder.dir.path().join(DATABASE_FILE), "").unwrap();
        let backup = folder.backup("v15", 40 * DAY);
        folder.look();
        assert!(backup.exists());
    }
}

mod given_a_backup_whose_process_ended_partway {
    use super::*;

    /// Cuts the backup at `path` as a process that ended does: `empty`, with
    /// a `zeroed` header, or `short` of its last page.
    fn cut(path: &Path, how: &str, age: i64) {
        let mut bytes = std::fs::read(path).unwrap();
        match how {
            "empty" => bytes.clear(),
            "zeroed" => bytes[..4_096].fill(0),
            "short" => bytes.truncate(bytes.len() - 4_096),
            _ => unreachable!(),
        }
        std::fs::write(path, bytes).unwrap();
        set_age(path, age);
    }

    /// Whether each kind of it stays after a look, `age` seconds after it
    /// was made.
    fn stays(age: i64) -> Vec<bool> {
        ["empty", "zeroed", "short"]
            .iter()
            .map(|how| {
                let folder = Folder::new();
                let backup = folder.backup("v15", age);
                cut(&backup, how, age);
                folder.look();
                backup.exists()
            })
            .collect()
    }

    #[test]
    fn when_it_is_past_30_days_then_it_goes() {
        assert_eq!(stays(31 * DAY), [false; 3]);
    }

    #[test]
    fn when_it_is_under_30_days_then_it_stays() {
        assert_eq!(stays(29 * DAY), [true; 3]);
    }

    #[test]
    fn when_two_whole_ones_are_older_then_it_takes_neither_place() {
        for how in ["empty", "zeroed", "short"] {
            let folder = Folder::new();
            let first = folder.backup("v14", 3 * DAY);
            let second = folder.backup("renumber", 2 * DAY);
            cut(&folder.backup("v15", DAY), how, DAY);
            folder.look();
            assert!(first.exists() && second.exists(), "{how}");
        }
    }

    #[test]
    fn when_a_journal_is_beside_a_whole_file_then_it_takes_no_place() {
        let folder = Folder::new();
        let first = folder.backup("v14", 3 * DAY);
        folder.backup("renumber", 2 * DAY);
        folder.journal(&folder.backup("v15", DAY));
        folder.look();
        assert!(first.exists());
    }

    #[test]
    fn when_it_goes_then_its_journal_goes_with_it() {
        let folder = Folder::new();
        let backup = folder.backup("v15", 31 * DAY);
        cut(&backup, "short", 31 * DAY);
        let journal = folder.journal(&backup);
        folder.look();
        assert!(!journal.exists());
    }
}

/// Two newer backups stand beside each, so one taken for a backup of ours
/// would go.
mod given_an_old_file_that_is_not_a_backup_of_ours {
    use super::*;

    fn setup() -> Folder {
        let folder = Folder::new();
        folder.backup("v15", DAY);
        folder.backup("renumber", 2 * DAY);
        folder
    }

    #[test]
    fn when_its_name_differs_in_any_part_then_it_stays() {
        let folder = setup();
        let time = stamp(40 * DAY);
        let names = [
            format!("{DATABASE_FILE}.backup-v14-{time}.zip"),
            format!("{DATABASE_FILE}.backup-v14-{time}-copy"),
            format!("{DATABASE_FILE}.backup-v14-{time}-1"),
            format!("{DATABASE_FILE}.backup-v14-{time}-02"),
            format!("{DATABASE_FILE}.backup-v014-{time}"),
            format!("{DATABASE_FILE}.backup-v-{time}"),
            format!("{DATABASE_FILE}.backup-mine-{time}"),
            format!("{DATABASE_FILE}.backup-{time}"),
            format!("{DATABASE_FILE}.backup-v14-20260231000000000"),
            format!("{DATABASE_FILE}.backup-v14-{}", &time[..14]),
            format!("{DATABASE_FILE}.bak-v14-{time}"),
            format!("my-{DATABASE_FILE}.backup-v14-{time}"),
            format!("{}.backup-renumber-{time}", legacy::DATABASE_FILE),
            format!("orcnotes-sync.db.backup-v14-{time}"),
        ];
        let files: Vec<PathBuf> = names
            .iter()
            .map(|name| folder.named(name, 14, 40 * DAY))
            .collect();
        folder.look();
        let gone: Vec<&PathBuf> = files.iter().filter(|file| !file.exists()).collect();
        assert!(gone.is_empty(), "{gone:?}");
    }

    #[test]
    fn when_it_is_no_database_then_it_stays() {
        let folder = setup();
        let file = folder.dir.path().join(name("v14", 40 * DAY));
        std::fs::write(&file, "notes about the backup\n".repeat(40)).unwrap();
        set_age(&file, 40 * DAY);
        folder.look();
        assert!(file.exists());
    }

    #[test]
    fn when_it_holds_another_version_than_its_name_then_it_stays() {
        let folder = setup();
        let file = folder.named(&name("v14", 40 * DAY), 13, 40 * DAY);
        folder.look();
        assert!(file.exists());
    }

    #[test]
    fn when_it_is_a_folder_then_it_stays() {
        let folder = setup();
        let inner = folder.dir.path().join(name("v14", 40 * DAY));
        std::fs::create_dir(&inner).unwrap();
        folder.look();
        assert!(inner.exists());
    }

    #[test]
    fn when_a_backup_lies_in_a_folder_inside_then_it_stays() {
        let folder = setup();
        let inner = folder.dir.path().join("kept");
        std::fs::create_dir(&inner).unwrap();
        let file = inner.join(name("v14", 40 * DAY));
        std::fs::rename(folder.backup("v14", 40 * DAY), &file).unwrap();
        folder.look();
        assert!(file.exists());
    }

    #[cfg(unix)]
    #[test]
    fn when_it_is_a_link_to_a_backup_elsewhere_then_both_stay() {
        let folder = setup();
        let elsewhere = tempfile::tempdir().unwrap();
        let target = elsewhere.path().join("database");
        std::fs::rename(folder.backup("v14", 40 * DAY), &target).unwrap();
        let link = folder.dir.path().join(name("v14", 40 * DAY));
        std::os::unix::fs::symlink(&target, &link).unwrap();
        // The link's own time, which Rust can't set.
        let old = ["-h", "-t", "202001010000"];
        let touched = std::process::Command::new("touch")
            .args(old)
            .arg(&link)
            .status();
        assert!(touched.unwrap().success());
        folder.look();
        assert!(link.exists() && target.exists());
    }
}

/// On Unix a folder that can't be written keeps its files, and on Windows a
/// file another program holds open does.
mod given_a_backup_that_cannot_be_deleted {
    use super::*;

    /// What a look says, whether the backup stayed, and whether the next
    /// look, once it can be deleted, deletes it.
    fn act() -> (Vec<String>, bool, bool) {
        let folder = Folder::new();
        let old = folder.backup("v15", 40 * DAY);
        folder.backup("renumber", DAY);
        let held = hold(&old);
        let said = folder.look();
        let stayed = old.exists();
        drop(held);
        folder.look();
        (said, stayed, !old.exists())
    }

    /// Keeps the backup from being deleted until it's dropped.
    #[cfg(unix)]
    struct Held(PathBuf);

    #[cfg(unix)]
    impl Drop for Held {
        fn drop(&mut self) {
            set_mode(&self.0, 0o700);
        }
    }

    #[cfg(unix)]
    fn hold(backup: &Path) -> Held {
        let dir = backup.parent().unwrap();
        set_mode(dir, 0o500);
        Held(dir.to_path_buf())
    }

    #[cfg(unix)]
    fn set_mode(dir: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    /// Shares reading alone, as a program that copies the file may.
    #[cfg(windows)]
    fn hold(backup: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(backup)
            .unwrap()
    }

    #[test]
    fn then_the_look_names_it() {
        let (said, stayed, _) = act();
        assert!(stayed && said[0].contains(".backup-v15-"), "{said:?}");
    }

    #[test]
    fn then_the_next_look_deletes_it() {
        assert!(act().2);
    }
}

mod given_a_machine {
    use super::*;

    /// Says that its last look was `ago` seconds ago.
    fn looked(folder: &Folder, ago: i64) {
        folder.sql(&format!(
            "INSERT INTO sync_state (key, value) VALUES ('backups_looked_at', '{}')",
            clock::seconds_ago(ago)
        ));
    }

    #[test]
    fn when_it_never_looked_then_it_only_marks_the_day() {
        let folder = Folder::new();
        assert!(!folder.begins());
        assert_eq!(folder.marks(), 1);
    }

    #[test]
    fn when_it_looked_an_hour_short_of_a_day_ago_then_no_look_begins() {
        let folder = Folder::new();
        looked(&folder, DAY - HOUR);
        assert!(!folder.begins());
    }

    #[test]
    fn when_it_looked_over_a_day_ago_then_one_look_begins() {
        let folder = Folder::new();
        looked(&folder, DAY + HOUR);
        assert_eq!((folder.begins(), folder.begins()), (true, false));
    }

    #[test]
    fn when_another_process_holds_the_database_then_no_look_begins() {
        let folder = Folder::new();
        looked(&folder, 2 * DAY);
        let other = Connection::open(folder.dir.path().join(DATABASE_FILE)).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(!folder.begins());
    }

    #[test]
    fn when_a_newer_build_migrated_it_since_it_was_opened_then_no_look_begins() {
        let folder = Folder::new();
        looked(&folder, 2 * DAY);
        let mut store = folder.store();
        folder.sql("PRAGMA user_version = 9999");
        assert!(!backups::begin_look(&mut store).unwrap());
    }

    #[test]
    fn when_its_data_folder_is_still_being_moved_then_no_look_begins() {
        let folder = Folder::new();
        looked(&folder, 2 * DAY);
        let journal = folder.dir.path().join(orcnotes_core::data_move::JOURNAL);
        std::fs::write(journal, "{}").unwrap();
        assert!(!folder.begins());
    }

    #[test]
    fn when_it_made_a_backup_of_any_label_then_no_look_begins() {
        let begins = ["renumber", "slot-numbers", "replace", "abandon"].map(|label| {
            let folder = Folder::new();
            looked(&folder, 2 * DAY);
            folder.store().back_up(label).unwrap();
            (label, folder.begins())
        });
        assert_eq!(begins.map(|(label, _)| (label, false)), begins);
    }

    #[test]
    fn when_it_never_looked_and_made_a_backup_then_its_first_look_is_still_to_come() {
        let folder = Folder::new();
        folder.store().back_up("renumber").unwrap();
        assert_eq!(folder.marks(), 0);
    }

    #[test]
    fn when_the_days_look_cannot_be_marked_then_the_backup_is_still_made() {
        let folder = Folder::new();
        looked(&folder, 2 * DAY);
        folder.sql(
            "CREATE TRIGGER held BEFORE UPDATE ON sync_state
             BEGIN SELECT RAISE(ABORT, 'held'); END",
        );
        let made = folder.store().back_up("renumber").unwrap();
        assert!(made.exists());
    }

    #[test]
    fn when_the_look_cannot_be_marked_before_the_copy_then_it_is_marked_after_it() {
        let folder = Folder::new();
        looked(&folder, 2 * DAY);
        let store = folder.store();
        let conn = store.connection();
        // Refuses one update. FAIL keeps what the trigger did before it.
        conn.execute_batch(
            "CREATE TEMP TABLE held AS SELECT 1;
             CREATE TEMP TRIGGER hold BEFORE UPDATE ON main.sync_state
              WHEN EXISTS (SELECT 1 FROM held)
             BEGIN DELETE FROM held; SELECT RAISE(FAIL, 'held'); END",
        )
        .unwrap();
        store.back_up("renumber").unwrap();
        assert!(!folder.begins());
    }

    #[test]
    fn when_a_backup_fails_then_a_look_that_was_due_still_begins() {
        let folder = Folder::new();
        looked(&folder, 2 * DAY);
        let store = folder.store();
        store.connection().execute_batch("BEGIN").unwrap();
        store.back_up("renumber").unwrap_err(); // No copy is made in a transaction.
        store.connection().execute_batch("COMMIT").unwrap();
        assert!(folder.begins());
    }

    #[test]
    fn when_a_backup_fails_and_the_earlier_look_cannot_be_put_back_then_the_error_is_the_copys() {
        let folder = Folder::new();
        looked(&folder, 2 * DAY);
        folder.sql(
            "CREATE TRIGGER held BEFORE UPDATE ON sync_state WHEN NEW.value < OLD.value
             BEGIN SELECT RAISE(ABORT, 'held'); END",
        );
        let store = folder.store();
        store.connection().execute_batch("BEGIN").unwrap();
        let error = store.back_up("renumber").unwrap_err();
        assert!(error.message.contains("VACUUM"), "{error:?}");
    }

    #[test]
    fn when_this_run_migrated_it_then_no_look_begins() {
        let folder = Folder::at_version(SCHEMA_VERSION - 1);
        looked(&folder, 2 * DAY);
        assert!(!folder.begins());
    }
}

/// A data folder with a database.
struct Folder {
    dir: TempDir,
}

impl Folder {
    fn new() -> Folder {
        let dir = tempfile::tempdir().unwrap();
        Store::open(dir.path()).unwrap();
        Folder { dir }
    }

    /// One whose database an older release left at schema `version`.
    fn at_version(version: i64) -> Folder {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        orcnotes_core::sync::scope::register(&conn).unwrap();
        create_at_version(&conn, version).unwrap();
        Folder { dir }
    }

    fn store(&self) -> Store {
        Store::open(self.dir.path()).unwrap()
    }

    /// When the database counts as made.
    fn made_at(&self) -> String {
        clock::format(backups::database_made_at(&mut self.store()).unwrap())
    }

    fn begins(&self) -> bool {
        backups::begin_look(&mut self.store()).unwrap()
    }

    /// How many looks the database holds the time of.
    fn marks(&self) -> i64 {
        self.store()
            .connection()
            .query_row(
                "SELECT COUNT(*) FROM sync_state WHERE key = 'backups_looked_at'",
                [],
                |row| row.get(0),
            )
            .unwrap()
    }

    fn sql(&self, sql: &str) {
        Connection::open(self.dir.path().join(DATABASE_FILE))
            .unwrap()
            .execute_batch(sql)
            .unwrap();
    }

    fn look(&self) -> Vec<String> {
        backups::prune(self.dir.path(), None)
    }

    /// A look when the database was made `age` seconds ago.
    fn look_since(&self, age: i64) -> Vec<String> {
        let made = time::OffsetDateTime::now_utc() - Duration::from_secs(age as u64);
        backups::prune(self.dir.path(), Some(made))
    }

    /// A whole backup labelled `label`, made `age` seconds ago.
    fn backup(&self, label: &str, age: i64) -> PathBuf {
        let version = label
            .strip_prefix('v')
            .map_or(16, |version| version.parse().unwrap());
        self.named(&name(label, age), version, age)
    }

    /// A small database called `name`, at schema `version`, whose file's
    /// time is `age` seconds ago.
    fn named(&self, name: &str, version: i64, age: i64) -> PathBuf {
        let path = self.dir.path().join(name);
        let source = Connection::open_in_memory().unwrap();
        source
            .execute_batch(&format!(
                "CREATE TABLE notes (text); INSERT INTO notes VALUES ('kept'); PRAGMA user_version = {version}"
            ))
            .unwrap();
        source
            .execute("VACUUM INTO ?1", [path.to_str().unwrap()])
            .unwrap();
        set_age(&path, age);
        path
    }

    /// The journal SQLite leaves beside an unfinished `backup`.
    fn journal(&self, backup: &Path) -> PathBuf {
        let path = PathBuf::from(format!("{}-journal", backup.display()));
        std::fs::write(&path, "journal").unwrap();
        path
    }

    /// The labels of the backups in the folder, sorted.
    fn labels(&self) -> Vec<String> {
        let mut labels: Vec<String> = std::fs::read_dir(self.dir.path())
            .unwrap()
            .filter_map(|entry| {
                let name = entry.unwrap().file_name().into_string().unwrap();
                let rest = name.split_once(".backup-")?.1;
                Some(rest.rsplit_once('-')?.0.to_owned())
            })
            .collect();
        labels.sort();
        labels
    }
}

/// The name of a backup made `age` seconds ago.
fn name(label: &str, age: i64) -> String {
    format!("{DATABASE_FILE}.backup-{label}-{}", stamp(age))
}

/// The time `age` seconds ago, as a backup's name has it.
fn stamp(age: i64) -> String {
    clock::seconds_ago(age)
        .chars()
        .filter(char::is_ascii_digit)
        .collect()
}

fn set_age(path: &Path, age: i64) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(age as u64))
        .unwrap();
}
