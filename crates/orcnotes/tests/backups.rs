//! When a machine deletes the old backups beside its database and beside its
//! copies of other machines, and what keeps it from it (prune-old-work
//! FR-018, AC-010). Which ones go is the core's `backups` tests' subject.

mod support;

use orcnotes::copies;
use orcnotes_core::names::legacy;
use orcnotes_core::schema::{SCHEMA_VERSION, create_at_version};
use orcnotes_core::store::DATABASE_FILE;
use orcnotes_core::{Store, clock};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use support::machines::Machine;
use support::sync_service::SyncService;

const DAY: i64 = 24 * 60 * 60;

mod given_a_machine_on_no_sync_service_with_a_backup_past_30_days {
    use super::*;

    fn setup() -> (Machine, PathBuf) {
        let mac = Machine::alone();
        let backup = old_backup(&mac.env.data);
        looked_yesterday(&mac);
        (mac, backup)
    }

    #[test]
    fn when_it_writes_then_the_backup_goes() {
        let (mac, backup) = setup();
        write(&mac);
        assert!(!backup.exists());
    }

    #[test]
    fn when_it_reads_then_the_backup_stays() {
        let (mac, backup) = setup();
        mac.env.ok(&["entry", "list"]);
        assert!(backup.exists());
    }

    #[test]
    fn when_its_write_is_refused_then_the_backup_stays() {
        let (mac, backup) = setup();
        let refused = mac
            .env
            .json(&["--session", "s1", "entry", "status", "e99", "done"]);
        assert_eq!(refused["ok"], false, "{refused}");
        assert!(backup.exists());
    }

    /// As in the first run after an update to the release that looks.
    #[test]
    fn when_it_never_looked_before_and_writes_then_the_backup_stays() {
        let (mac, backup) = setup();
        mac.env
            .sql("DELETE FROM sync_state WHERE key = 'backups_looked_at'");
        write(&mac);
        assert!(backup.exists());
    }

    /// The app promises that the folder is kept, untouched.
    #[test]
    fn when_the_data_folder_from_before_the_rename_is_beside_it_then_its_backups_stay() {
        let (mac, _, kept) = beside_the_folder_from_before_the_rename();
        write(&mac);
        assert!(kept.exists());
    }

    /// So a look did run beside that folder.
    #[test]
    fn when_the_data_folder_from_before_the_rename_is_beside_it_then_the_machines_own_backup_goes()
    {
        let (mac, own, _) = beside_the_folder_from_before_the_rename();
        write(&mac);
        assert!(!own.exists());
    }

    /// The machine, its own backup, and one in the folder that the rename kept.
    fn beside_the_folder_from_before_the_rename() -> (Machine, PathBuf, PathBuf) {
        let (mac, own) = setup();
        let stamp = stamp(40 * DAY);
        let folder = mac
            .env
            .data
            .with_file_name(format!("{}.backup-{stamp}", legacy::IDENTIFIER));
        std::fs::create_dir(&folder).unwrap();
        let kept = folder.join(format!("{}.backup-v7-{stamp}", legacy::DATABASE_FILE));
        std::fs::rename(old_backup(&mac.env.data), &kept).unwrap();
        // Making that backup counted as the day's look.
        looked_yesterday(&mac);
        (mac, own, kept)
    }
}

/// The new database takes the place of the one the backup is of, which was
/// deleted or moved aside.
mod given_a_new_database_beside_a_lost_ones_backup_past_30_days {
    use super::*;

    fn setup() -> (Machine, PathBuf) {
        let mac = Machine::alone();
        let backup = old_backup(&mac.env.data);
        delete_database(&mac);
        mac.env.ok(&["skills", "ack"]);
        mac.env.ok(&["init"]);
        looked_yesterday(&mac);
        (mac, backup)
    }

    #[test]
    fn when_the_machine_writes_then_the_backup_stays() {
        let (mac, backup) = setup();
        write_without_a_session(&mac);
        assert!(backup.exists());
    }

    #[test]
    fn when_the_time_it_was_made_cannot_be_read_and_the_machine_writes_then_the_backup_stays() {
        let (mac, backup) = setup();
        mac.env
            .sql("UPDATE sync_state SET value = 'soon' WHERE key = 'database_made_at'");
        write_without_a_session(&mac);
        assert!(backup.exists());
    }

    #[test]
    fn when_the_machine_writes_then_verbose_says_why_the_backup_stays() {
        let (mac, _) = setup();
        let run = write_without_a_session(&mac);
        assert!(
            run.stderr.contains("made before the database there"),
            "{run:?}"
        );
    }

    #[test]
    fn when_the_backup_is_put_back_and_the_machine_writes_then_the_backup_goes() {
        let (mac, backup) = setup();
        delete_database(&mac);
        std::fs::copy(&backup, mac.env.data.join(DATABASE_FILE)).unwrap();
        looked_yesterday(&mac);
        write_without_a_session(&mac);
        assert!(!backup.exists());
    }
}

/// A backup past 30 days, beside a database that an older release made. That
/// holds no time it was made, so its first rows say how old it is.
mod given_an_older_releases_database_beside_a_backup_past_30_days {
    use super::*;

    /// The database's first row is `first` seconds old, or it has none.
    fn setup(first: Option<i64>) -> (Machine, PathBuf) {
        let mac = Machine::alone();
        let backup = old_backup(&mac.env.data);
        delete_database(&mac);
        let conn = rusqlite::Connection::open(mac.env.data.join(DATABASE_FILE)).unwrap();
        orcnotes_core::sync::scope::register(&conn).unwrap();
        create_at_version(&conn, SCHEMA_VERSION - 1).unwrap();
        if let Some(age) = first {
            let sql = "INSERT INTO skill_acks (version, content_hash, acked_at)
                       VALUES ('0.1.0', 'made-up', ?1)";
            conn.execute(sql, [clock::seconds_ago(age)]).unwrap();
        }
        looked_yesterday(&mac);
        (mac, backup)
    }

    fn act(mac: &Machine) {
        mac.env.ok(&["skills", "ack"]);
        mac.env.ok(&["init"]);
        looked_yesterday(mac);
        write_without_a_session(mac);
    }

    #[test]
    fn when_its_first_row_is_5_days_old_and_the_machine_writes_then_the_backup_stays() {
        let (mac, backup) = setup(Some(5 * DAY));
        act(&mac);
        assert!(backup.exists());
    }

    #[test]
    fn when_its_first_row_is_40_days_old_and_the_machine_writes_then_the_backup_goes() {
        let (mac, backup) = setup(Some(40 * DAY));
        act(&mac);
        assert!(!backup.exists());
    }

    #[test]
    fn when_it_has_no_row_and_its_backups_are_looked_at_then_the_backup_stays() {
        let (mac, backup) = setup(None);
        copies::look_at_backups(&mac.env.data);
        assert!(backup.exists());
    }
}

mod given_a_machine_whose_database_was_deleted {
    use super::*;

    /// The first sync makes a new database, to keep this machine's place in
    /// what the service holds.
    #[test]
    fn when_it_is_connected_and_syncs_on_two_days_then_an_old_backup_stays() {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        mac.sync();
        let backup = old_backup(&mac.env.data);
        delete_database(&mac);
        mac.env.ok(&["sync", "now"]);
        looked_yesterday(&mac);
        mac.env.ok(&["sync", "now"]);
        assert!(backup.exists());
    }

    /// As at the end of `sync now` and of the app's round.
    #[test]
    fn when_its_backups_are_looked_at_then_no_database_is_made() {
        let mac = Machine::alone();
        delete_database(&mac);
        copies::look_at_backups(&mac.env.data);
        assert!(!mac.env.data.join(DATABASE_FILE).exists());
    }
}

/// The command's own temporary folder is another one, and outside it a test
/// build refuses to delete a backup, as the system refuses one in use on
/// Windows or in a folder it may not change.
mod given_a_backup_that_cannot_be_deleted {
    use super::*;

    fn run(mac: &Machine, args: &[&str]) -> support::Run {
        let elsewhere = mac.env.home();
        std::fs::create_dir_all(&elsewhere).unwrap();
        let elsewhere = elsewhere.to_str().unwrap();
        let folders = ["TMPDIR", "TMP", "TEMP"].map(|name| (name, elsewhere));
        mac.env.run_with(&mac.env.repo, args, &folders)
    }

    #[test]
    fn when_the_machine_writes_then_the_write_succeeds_and_verbose_names_it() {
        let mac = Machine::alone();
        let backup = old_backup(&mac.env.data);
        looked_yesterday(&mac);
        let line = ["--verbose", "--session", "s1", "log", "add", "Still here."];
        let run = run(&mac, &line);
        assert!(run.code == 0 && backup.exists(), "{run:?}");
        assert!(run.stderr.contains("couldn't delete the backup"), "{run:?}");
    }

    #[test]
    fn when_a_connected_machine_syncs_then_the_sync_succeeds_and_verbose_names_it() {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        let backup = old_backup(&mac.env.data);
        looked_yesterday(&mac);
        let run = run(&mac, &["--verbose", "sync", "now"]);
        assert!(run.code == 0 && backup.exists(), "{run:?}");
        assert!(run.stderr.contains("couldn't delete the backup"), "{run:?}");
    }
}

mod given_a_connect_that_backed_the_database_up_beside_a_backup_past_30_days {
    use super::*;

    /// The mac, in slot 2, whose next write backs its database up again
    /// before it gives its instruction a number of that slot, with a look
    /// due.
    fn setup() -> (SyncService, Machine, PathBuf) {
        let service = SyncService::start();
        Machine::reading(&service, "pc");
        let mut mac = Machine::alone();
        let add = ["instructions", "add", "Be kind.", "--layer", "global"];
        mac.env.write(&[&add[..], &["--cadence", "start"]].concat());
        let old = old_backup(&mac.env.data);
        mac.connect(&service, "mac");
        looked_yesterday(&mac);
        (service, mac, old)
    }

    #[test]
    fn when_the_next_write_backs_it_up_again_then_every_backup_stays() {
        let (_service, mac, old) = setup();
        write(&mac);
        assert!(old.exists());
        assert_eq!(labels(&mac), ["renumber", "renumber", "slot-numbers"]);
    }

    #[test]
    fn when_a_write_comes_a_day_after_that_then_the_old_one_goes() {
        let (_service, mac, old) = setup();
        write(&mac);
        looked_yesterday(&mac);
        write(&mac);
        assert!(!old.exists());
        assert_eq!(labels(&mac), ["renumber", "slot-numbers"]);
    }

    /// The labels of the backups beside the machine's database, sorted.
    fn labels(machine: &Machine) -> Vec<String> {
        let mut labels: Vec<String> = std::fs::read_dir(&machine.env.data)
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

mod given_a_connected_machine_with_backups_past_30_days {
    use super::*;

    /// The mac, and its old backups: beside its own database, and beside its
    /// copy of the pc.
    fn setup() -> (SyncService, Machine, PathBuf, PathBuf) {
        let service = SyncService::start();
        let pc = Machine::working(&service, "pc");
        pc.sync();
        let mac = Machine::working(&service, "mac");
        mac.sync();
        let own = old_backup(&mac.env.data);
        let of_the_copy = old_backup(&mac.copy_of(&pc));
        looked_yesterday(&mac);
        (service, mac, own, of_the_copy)
    }

    #[test]
    fn when_it_syncs_then_both_go() {
        let (_service, mac, own, of_the_copy) = setup();
        mac.sync();
        assert!(!own.exists() && !of_the_copy.exists());
    }

    #[test]
    fn when_it_writes_then_both_go() {
        let (_service, mac, own, of_the_copy) = setup();
        write(&mac);
        assert!(!own.exists() && !of_the_copy.exists());
    }

    /// A copy is made again from the service, so the time its database was
    /// made says nothing of its backups.
    #[test]
    fn when_the_copys_database_is_newer_than_its_backup_then_that_goes_too() {
        let (_service, mac, _, of_the_copy) = setup();
        made(of_the_copy.parent().unwrap(), DAY);
        mac.sync();
        assert!(!of_the_copy.exists());
    }

    #[test]
    fn when_the_copy_is_being_applied_then_its_backup_stays() {
        let (_service, mac, _, of_the_copy) = setup();
        let lock = std::fs::File::create(of_the_copy.with_file_name("apply.lock")).unwrap();
        lock.lock().unwrap();
        copies::prune_backups(&mut Store::open(&mac.env.data).unwrap());
        assert!(of_the_copy.exists());
    }

    #[test]
    fn when_the_copy_is_being_rebuilt_then_its_backup_stays() {
        let (_service, mac, _, of_the_copy) = setup();
        std::fs::write(of_the_copy.with_file_name(copies::REBUILDING), "").unwrap();
        copies::prune_backups(&mut Store::open(&mac.env.data).unwrap());
        assert!(of_the_copy.exists());
    }

    #[test]
    fn when_a_folder_beside_the_copies_is_no_machines_then_its_backup_stays() {
        let (_service, mac, _, of_the_copy) = setup();
        let mine = copies::copies_dir(&mac.env.data).join("my-backups");
        std::fs::create_dir(&mine).unwrap();
        let kept = mine.join(of_the_copy.file_name().unwrap());
        std::fs::rename(&of_the_copy, &kept).unwrap();
        mac.sync();
        assert!(kept.exists());
    }
}

/// A backup made 31 days ago of the database in `dir`, itself made 40 days
/// ago.
fn old_backup(dir: &Path) -> PathBuf {
    let age = 31 * DAY;
    made(dir, 40 * DAY);
    let made = Store::open(dir).unwrap().back_up("renumber").unwrap();
    let path = dir.join(format!("{DATABASE_FILE}.backup-renumber-{}", stamp(age)));
    std::fs::rename(made, &path).unwrap();
    let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(age as u64))
        .unwrap();
    path
}

/// Says that the database in `dir` was made `age` seconds ago.
fn made(dir: &Path, age: i64) {
    mark(dir, "database_made_at", age);
}

fn mark(dir: &Path, key: &str, ago: i64) {
    let sql = "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
               ON CONFLICT(key) DO UPDATE SET value = excluded.value";
    let store = Store::open(dir).unwrap();
    let conn = store.connection();
    conn.execute(sql, [key, &clock::seconds_ago(ago)]).unwrap();
}

fn delete_database(machine: &Machine) {
    for end in ["", "-wal", "-shm"] {
        let file = machine.env.data.join(format!("{DATABASE_FILE}{end}"));
        if file.exists() {
            std::fs::remove_file(file).unwrap();
        }
    }
}

/// The time `age` seconds ago, as a backup's name has it.
fn stamp(age: i64) -> String {
    clock::seconds_ago(age)
        .chars()
        .filter(char::is_ascii_digit)
        .collect()
}

fn looked_yesterday(machine: &Machine) {
    mark(&machine.env.data, "backups_looked_at", 25 * 60 * 60);
}

/// A write for a new database, which holds no session yet.
fn write_without_a_session(machine: &Machine) -> support::Run {
    let start = ["session", "start", "s2", "--harness", "claude-code"];
    machine.env.ok(&[&["--verbose"], &start[..]].concat())
}

fn write(machine: &Machine) {
    machine.env.write(&["log", "add", "Still here."]);
}
