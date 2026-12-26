//! A read-only copy whose database another connection holds, as the open
//! app does. Windows can't delete it, so it's emptied in place and rebuilt
//! into (sync-service FR-018). Every platform runs that path directly; on
//! Windows the last tests meet the refused delete itself.

mod support;

use orcnotes::copies;
use orcnotes_core::Store;
use orcnotes_core::read_only::{self, Opened, ReadOnlyStore};
use orcnotes_core::sync::settings::Files;
use orcnotes_sync_client::INTERACTIVE;
use std::path::PathBuf;
use support::Env;
use support::sync_service::SyncService;

/// What only the stopped copy holds, as text of a workspace deleted since.
const GONE: &str = "Text the service no longer holds.";

mod given_a_stopped_copy_a_reader_holds_open {
    use super::*;

    mod when_it_is_rebuilt_in_place {
        use super::*;

        fn act() -> (Late, ReadOnlyStore) {
            let late = Late::stopped();
            let reader = late.reader();
            let restarted = copies::restart_stopped_in_place(&late.files(), INTERACTIVE).unwrap();
            assert_eq!(restarted.len(), 1);
            (late, reader)
        }

        #[test]
        fn then_it_equals_one_rebuilt_by_deleting() {
            let (late, reader) = act();
            let in_place = late.rows();
            drop(reader);
            late.stop();

            copies::restart_stopped(&late.files(), INTERACTIVE).unwrap();

            assert_eq!(in_place, late.rows());
        }

        #[test]
        fn then_the_open_reader_sees_the_new_work() {
            let (_late, mut reader) = act();
            assert_eq!(lines(&mut reader), ["From the mac."]);
        }

        #[test]
        fn then_none_of_what_it_held_is_left_in_its_files() {
            let (late, _reader) = act();
            assert!(!late.holds_text(GONE));
        }
    }

    /// The reader keeps what it was reading, and the rebuild doesn't wait
    /// for it beyond its one bounded wait to clear the log.
    #[test]
    fn when_it_is_rebuilt_in_place_during_a_read_then_the_text_goes_once_the_read_ends() {
        let late = Late::stopped();
        let mut reader = late.reader();

        reader
            .read(|tx| {
                assert_eq!(lines_in(tx), [GONE]);
                copies::restart_stopped_in_place(&late.files(), INTERACTIVE)?;
                assert_eq!(lines_in(tx), [GONE]);
                Ok(())
            })
            .unwrap();
        late.copy();

        assert!(!late.holds_text(GONE));
    }

    mod when_the_copies_are_reset_in_place {
        use super::*;

        fn act() -> (Late, ReadOnlyStore) {
            let late = Late::stopped();
            std::fs::write(late.dir().join("orcnotes.db.backup-v1"), GONE).unwrap();
            let reader = late.reader();
            copies::reset_in_place(&late.env.data).unwrap();
            (late, reader)
        }

        #[test]
        fn then_none_of_what_the_copy_held_is_left_in_its_folder() {
            let (late, _reader) = act();
            assert!(!late.holds_text(GONE));
        }

        #[test]
        fn then_the_next_sync_now_brings_its_work_back_to_the_open_reader() {
            let (late, mut reader) = act();

            late.env.ok(&["sync", "now"]);

            assert_eq!(lines(&mut reader), ["From the mac."]);
        }
    }

    /// Its marker is the only sign that it isn't whole.
    #[test]
    fn when_it_cant_be_emptied_for_a_reset_then_its_rebuilding_marker_stays() {
        let late = Late::stopped();
        let marker = late.dir().join(copies::REBUILDING);
        std::fs::write(&marker, "").unwrap();
        let writer = late.copy();
        writer
            .connection()
            .execute_batch("BEGIN IMMEDIATE")
            .unwrap();

        let reset = copies::reset_in_place(&late.env.data);

        assert!(reset.is_err() && marker.exists(), "{reset:?}");
    }

    /// Windows refuses to delete the database the reader holds, so these
    /// take the paths people's machines do.
    #[cfg(windows)]
    mod on_windows {
        use super::*;

        #[test]
        fn when_the_machine_syncs_now_then_the_open_reader_sees_the_new_work() {
            let late = Late::stopped();
            let mut reader = late.reader();
            assert!(
                std::fs::remove_file(late.dir().join(orcnotes_core::store::DATABASE_FILE)).is_err()
            );

            late.env.ok(&["sync", "now"]);

            assert_eq!(lines(&mut reader), ["From the mac."]);
        }

        #[test]
        fn when_the_copies_are_reset_then_none_of_what_the_copy_held_is_left() {
            let late = Late::stopped();
            let _reader = late.reader();

            copies::reset(&late.env.data).unwrap();

            assert!(!late.holds_text(GONE));
        }

        /// A new lock file would let two processes write the copy at once.
        #[test]
        fn when_the_copies_are_reset_while_one_is_locked_then_it_stays_locked() {
            let late = Late::stopped();
            let _reader = late.reader();
            let lock = || {
                std::fs::OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .write(true)
                    .open(late.dir().join("apply.lock"))
                    .unwrap()
            };
            let held = lock();
            held.lock().unwrap();

            copies::reset(&late.env.data).unwrap();

            assert!(lock().try_lock().is_err());
        }
    }
}

/// As when the person disconnects just as the rebuild starts.
#[test]
fn given_a_stopped_copy_and_no_token_when_it_is_rebuilt_then_it_stays_stopped_as_it_was() {
    let late = Late::stopped();
    std::fs::remove_file(
        late.env
            .data
            .join(orcnotes_core::sync::settings::TOKEN_FILE),
    )
    .unwrap();

    let refused = copies::restart_stopped(&late.files(), INTERACTIVE).unwrap_err();

    assert!(refused.message.contains("no token"), "{refused:?}");
    assert_eq!(copies::stopped(&late.env.data).unwrap().len(), 1);
    assert_eq!(lines(&mut late.reader()), [GONE]);
}

/// A machine that connected after the mac wrote, and its copy of the mac.
struct Late {
    env: Env,
    machine: String,
    _service: SyncService,
}

impl Late {
    /// The copy stopped under another version, holding [`GONE`] in place of
    /// the mac's line.
    fn stopped() -> Late {
        let service = SyncService::start();
        let (mac, machine) = connected(&service, "mac");
        mac.write(&["log", "add", "From the mac."]);
        mac.ok(&["sync", "now"]);
        let (env, _) = connected(&service, "pc");
        env.ok(&["sync", "now"]);
        let late = Late {
            env,
            machine,
            _service: service,
        };
        late.copy()
            .connection()
            .execute("UPDATE log_lines SET text = ?1", [GONE])
            .unwrap();
        late.stop();
        late
    }

    fn stop(&self) {
        let stopped = serde_json::json!({
            "machine": self.machine, "seq": 1, "why": "It couldn't.", "version": "0.0.1",
        });
        self.copy()
            .connection()
            .execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                [copies::STOPPED, &stopped.to_string()],
            )
            .unwrap();
    }

    fn files(&self) -> Files {
        Files::in_dir(&self.env.data)
    }

    fn dir(&self) -> PathBuf {
        copies::copy_dir(&self.env.data, &self.machine)
    }

    fn copy(&self) -> Store {
        Store::open(&self.dir()).unwrap()
    }

    /// The copy opened as the app opens it, having read it.
    fn reader(&self) -> ReadOnlyStore {
        let Opened::Ready(mut reader) = read_only::open(&self.dir()).unwrap() else {
            panic!("the copy opens");
        };
        assert_eq!(lines(&mut reader), [GONE]);
        reader
    }

    /// Every row of every table, by table, but for when the database was made.
    fn rows(&self) -> Vec<String> {
        let copy = self.copy();
        let conn = copy.connection();
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let mut rows = Vec::new();
        for table in tables {
            let mut stmt = conn.prepare(&format!("SELECT * FROM \"{table}\"")).unwrap();
            let columns = stmt.column_count();
            let mut of_table: Vec<String> = stmt
                .query_map([], |row| {
                    let values: Vec<rusqlite::types::Value> =
                        (0..columns).map(|i| row.get(i)).collect::<Result<_, _>>()?;
                    Ok(format!("{table}: {values:?}"))
                })
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            of_table.retain(|row| !row.contains("database_made_at"));
            of_table.sort();
            rows.extend(of_table);
        }
        rows
    }

    /// Whether any file in the copy's folder holds `text`.
    fn holds_text(&self, text: &str) -> bool {
        std::fs::read_dir(self.dir()).unwrap().any(|file| {
            // SQLite's lock on the shared-memory file keeps Windows from
            // reading it; it holds page numbers only.
            let path = file.unwrap().path();
            !path.to_string_lossy().ends_with("-shm")
                && std::fs::read(&path)
                    .unwrap()
                    .windows(text.len())
                    .any(|bytes| bytes == text.as_bytes())
        })
    }
}

fn connected(service: &SyncService, name: &str) -> (Env, String) {
    let env = Env::with_session();
    let (uid, token) = service.add_machine(name);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env.ok(&["sync", "now"]);
    (env, uid)
}

fn lines(reader: &mut ReadOnlyStore) -> Vec<String> {
    reader.read(|tx| Ok(lines_in(tx))).unwrap()
}

fn lines_in(conn: &rusqlite::Connection) -> Vec<String> {
    conn.prepare("SELECT text FROM log_lines ORDER BY id")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}
