//! The app reads the record the move from OR Notes left in the data folder,
//! to say once, and keep saying in Settings, that the data moved (rename
//! track FR-005). Reading it changes nothing.

mod support;

use orcnotes_core::data_move::MOVED_RECORD;
use orcnotes_desktop::commands;
use orcnotes_desktop::state::AppState;
use serde_json::{Value, json};

fn state() -> (tempfile::TempDir, AppState) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("data")).unwrap();
    let state = AppState::new(
        dir.path().join("data"),
        support::host(&dir.path().join("claude")),
    );
    (dir, state)
}

mod given_a_data_folder_the_move_filled {
    use super::*;

    fn record() -> Value {
        json!({
            "from": "/home/Library/Application Support/com.exaby73.ornotes",
            "to": "/home/Library/Application Support/com.hexsis.orcnotes",
            "backup": "/home/Library/Application Support/com.exaby73.ornotes.backup-20261130",
            "moved_at": "2026-11-30T10:00:00Z",
            "version": "0.3.0",
        })
    }

    fn act() -> (tempfile::TempDir, AppState, Value) {
        let (dir, state) = state();
        std::fs::write(state.dir().join(MOVED_RECORD), record().to_string()).unwrap();
        let read = commands::data_move_record(&state).unwrap();
        (dir, state, read)
    }

    #[test]
    fn when_the_record_is_read_then_it_names_the_backup() {
        let (_dir, _state, read) = act();
        assert_eq!(read["backup"], record()["backup"]);
    }

    #[test]
    fn when_the_record_is_read_then_the_file_is_unchanged() {
        let (_dir, state, _) = act();
        let stored: Value =
            serde_json::from_slice(&std::fs::read(state.dir().join(MOVED_RECORD)).unwrap())
                .unwrap();
        assert_eq!(stored, record());
    }
}

mod given_a_data_folder_nothing_moved_into {
    use super::*;

    #[test]
    fn when_the_record_is_read_then_it_is_null() {
        let (_dir, state) = state();
        assert_eq!(commands::data_move_record(&state).unwrap(), Value::Null);
    }
}
