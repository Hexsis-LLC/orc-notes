//! The app reads schemas 3 to 7 (see
//! `orcnotes_core::read_only::OLDEST_READABLE`): 7 directly, and 3 to 6
//! through a copy in memory that the core's migrations bring to 7, never
//! changing the file or writing beside it.

mod support;

use orcnotes_desktop::commands;
use serde_json::json;
use support::{Seeded, at_schema, every_read, seeded};

fn files(seeded: &Seeded) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(seeded.dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn database_bytes(seeded: &Seeded) -> Vec<u8> {
    std::fs::read(seeded.dir.path().join("orcnotes.db")).unwrap()
}

fn failures(seeded: &Seeded) -> Vec<(&'static str, String)> {
    every_read(&seeded.state)
        .into_iter()
        .filter_map(|(name, result)| result.err().map(|error| (name, error)))
        .collect()
}

mod given_a_seeded_database_at_the_newest_schema {
    use super::*;

    #[test]
    fn when_its_status_is_read_then_it_is_ready_at_the_newest_schema() {
        let seeded = seeded();
        let status = commands::database_status(&seeded.state).unwrap();
        assert_eq!(
            (&status["state"], &status["schema_version"]),
            (
                &json!("ready"),
                &json!(orcnotes_core::schema::SCHEMA_VERSION)
            )
        );
    }

    #[test]
    fn when_every_read_runs_then_none_fails() {
        let seeded = seeded();
        assert_eq!(failures(&seeded), []);
    }
}

macro_rules! older_schema {
    ($name:ident, $version:literal) => {
        mod $name {
            use super::*;

            #[test]
            fn when_its_status_is_read_then_it_is_ready_at_its_own_schema() {
                let seeded = at_schema($version);
                let status = commands::database_status(&seeded.state).unwrap();
                assert_eq!(
                    (&status["state"], &status["schema_version"]),
                    (&json!("ready"), &json!($version))
                );
            }

            #[test]
            fn when_every_read_runs_then_none_fails() {
                let seeded = at_schema($version);
                assert_eq!(failures(&seeded), []);
            }

            #[test]
            fn when_every_read_runs_then_the_file_is_unchanged() {
                let seeded = at_schema($version);
                let before = database_bytes(&seeded);
                every_read(&seeded.state);
                assert!(database_bytes(&seeded) == before);
            }

            #[test]
            fn when_every_read_runs_then_no_file_appears_beside_it() {
                let seeded = at_schema($version);
                let before = files(&seeded);
                every_read(&seeded.state);
                assert_eq!(files(&seeded), before);
            }

            #[test]
            fn when_another_process_commits_then_the_next_read_sees_it() {
                let seeded = at_schema($version);
                commands::entry(&seeded.state, None, "ws", "e2").unwrap();
                let conn =
                    rusqlite::Connection::open(seeded.dir.path().join("orcnotes.db")).unwrap();
                conn.execute("UPDATE entries SET title = 'Renamed' WHERE number = 2", [])
                    .unwrap();
                drop(conn);
                let entry = commands::entry(&seeded.state, None, "ws", "e2").unwrap();
                assert_eq!(entry["entry"]["title"], json!("Renamed"));
            }
        }
    };
}

older_schema!(given_the_seeded_database_at_schema_6, 6);
older_schema!(given_the_seeded_database_at_schema_5, 5);
older_schema!(given_the_seeded_database_at_schema_4, 4);
older_schema!(given_the_seeded_database_at_schema_3, 3);
