//! The read-only boundary (ADR 0007, NFR-001, NFR-002, AC-004, AC-005,
//! AC-026). Each list is pinned so an addition fails here and gets reviewed
//! against the ADR before it lands.

mod support;

use orcnotes_desktop::commands::{self, FilterArgs, ScopeArgs, SetupArgs, TargetArgs};
use orcnotes_desktop::ipc::COMMANDS;
use orcnotes_desktop::state::AppState;
use serde_json::{Value, json};

const MANIFEST: &str = concat!(env!("CARGO_MANIFEST_DIR"));

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{MANIFEST}/{path}")).unwrap()
}

/// The command names `build.rs` gives tauri-build, in order.
fn build_commands() -> Vec<String> {
    let text = read("build.rs");
    let list = text
        .split_once("const COMMANDS: &[&str] = &[")
        .and_then(|(_, rest)| rest.split_once("];"))
        .map(|(list, _)| list)
        .unwrap();
    list.split(',')
        .map(|item| item.trim().trim_matches('"').to_owned())
        .filter(|item| !item.is_empty())
        .collect()
}

fn capability() -> Value {
    serde_json::from_str(&read("capabilities/default.json")).unwrap()
}

fn config() -> Value {
    serde_json::from_str(&read("tauri.conf.json")).unwrap()
}

mod given_the_registered_commands {
    use super::*;

    // Pinned: every command is a door through the read-only boundary. The
    // three sync commands manage the sync connection, Orc Notes' own
    // management (ADR 0007's 2026-12-01 note); `other_machines` only reads
    // the other machines' read-only copies, and `sync_now` sends and fetches
    // at once, as the worker does (its 2026-12-03 note). The two workspace
    // delete commands are the one place the app changes work, a person's
    // delete in Settings › Workspaces (workspace-delete FR-017). The three
    // close commands read and write only the app's own `window.json`, and
    // hide the window or quit (close-to-menu-bar FR-011).
    #[test]
    fn then_they_are_exactly_the_contracts_43() {
        assert_eq!(
            COMMANDS,
            [
                "database_status",
                "workspaces",
                "waiting_on_you",
                "workspace",
                "entries",
                "map",
                "entry",
                "human_note",
                "history",
                "version",
                "compare",
                "activity",
                "session_log",
                "session_overview",
                "harnesses",
                "machine_instructions",
                "workspace_instructions",
                "build_reference",
                "resolve_reference",
                "setup_prompt",
                "app_versions",
                "skill_install",
                "skill_update",
                "skill_remove",
                "update_status",
                "set_update_check",
                "check_for_updates",
                "install_update",
                "restart_app",
                "reveal_data_folder",
                "data_move_record",
                "platform",
                "quit_app",
                "sync_status",
                "sync_connect",
                "sync_disconnect",
                "other_machines",
                "sync_now",
                "workspace_delete_preview",
                "workspace_delete",
                "close_behaviour",
                "set_close_behaviour",
                "answer_close",
            ]
        );
    }

    #[test]
    fn then_the_build_manifest_lists_the_same_ones() {
        assert_eq!(build_commands(), COMMANDS);
    }

    #[test]
    fn then_the_front_end_pins_the_same_ones() {
        let client = read("../src/lib/api/commands.ts");
        let missing: Vec<&str> = COMMANDS
            .iter()
            .copied()
            .filter(|cmd| !client.contains(&format!("'{cmd}'")))
            .collect();
        assert!(missing.is_empty(), "not in commands.ts: {missing:?}");
    }
}

mod given_the_main_windows_capability {
    use super::*;

    // Pinned: a permission is something the webview may do; ADR 0007 names
    // exactly these.
    #[test]
    fn then_its_permissions_are_exactly_the_adrs() {
        let mut expected: Vec<Value> = vec![
            json!("core:event:allow-listen"),
            json!("core:event:allow-unlisten"),
            json!("core:window:allow-start-dragging"),
            json!("core:window:allow-internal-toggle-maximize"),
            json!("core:window:allow-close"),
            json!("deep-link:allow-get-current"),
            json!("clipboard-manager:allow-write-text"),
            json!({
                "identifier": "opener:allow-open-url",
                "allow": [{"url": "http://*"}, {"url": "https://*"}, {"url": "mailto:*"}]
            }),
        ];
        expected.extend(
            COMMANDS
                .iter()
                .map(|cmd| json!(format!("allow-{}", cmd.replace('_', "-")))),
        );
        assert_eq!(capability()["permissions"], Value::Array(expected));
    }

    #[test]
    fn then_it_applies_to_the_main_window_only() {
        assert_eq!(capability()["windows"], json!(["main"]));
    }
}

mod given_the_window {
    use super::*;

    // The owner's decisions of 2026-11-29: no title bar, and macOS places the
    // traffic lights in the unified toolbar band (src/macos.rs), not a
    // hand-picked offset.
    #[test]
    fn then_it_has_no_title_bar_and_lets_macos_place_the_traffic_lights() {
        let window = &config()["app"]["windows"][0];
        assert_eq!(
            (
                &window["titleBarStyle"],
                &window["hiddenTitle"],
                window.get("trafficLightPosition")
            ),
            (&json!("Overlay"), &json!(true), None)
        );
    }
}

mod given_the_content_security_policy {
    use super::*;

    // Pinned: the app loads nothing from anywhere but itself and Tauri's IPC.
    #[test]
    fn then_it_allows_only_the_apps_own_assets_and_the_ipc() {
        assert_eq!(
            config()["app"]["security"]["csp"],
            "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src ipc: http://ipc.localhost"
        );
    }

    #[test]
    fn then_no_source_names_a_remote_origin() {
        let csp = config()["app"]["security"]["csp"]
            .as_str()
            .unwrap()
            .to_owned();
        let remote: Vec<&str> = csp
            .split([' ', ';'])
            .filter(|source| source.starts_with("http") && *source != "http://ipc.localhost")
            .collect();
        assert!(remote.is_empty(), "remote origins: {remote:?}");
    }
}

/// What a write would change: SQLite's data version as another connection
/// sees it, every table's row count, and the newest version ID.
fn fingerprint(dir: &std::path::Path) -> (i64, Vec<(String, i64)>, Option<i64>) {
    let conn = rusqlite::Connection::open(dir.join("orcnotes.db")).unwrap();
    let data_version: i64 = conn
        .pragma_query_value(None, "data_version", |row| row.get(0))
        .unwrap();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let counts = tables
        .into_iter()
        .map(|table| {
            let count: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM \"{table}\""), [], |row| {
                    row.get(0)
                })
                .unwrap();
            (table, count)
        })
        .collect();
    let newest: Option<i64> = conn
        .query_row("SELECT MAX(id) FROM entry_versions", [], |row| row.get(0))
        .unwrap();
    (data_version, counts, newest)
}

/// Runs every command except the skill ones, which write only the skill's
/// file, and the update ones, which write only the settings file and reach
/// the network.
fn run_every_read(state: &AppState) {
    let _ = commands::database_status(state);
    let _ = commands::workspaces(state);
    let _ = commands::waiting_on_you(state);
    let _ = commands::workspace(state, None, "ws");
    let _ = commands::entries(state, None, "ws", &FilterArgs::default());
    let _ = commands::map(state, None, "ws", &ScopeArgs::default());
    let _ = commands::entry(state, None, "ws", "e2");
    let _ = commands::human_note(state, None, "ws", "e1", Some(1));
    let _ = commands::history(state, None, "ws", "e1");
    let _ = commands::version(state, None, "ws", "e1", 1);
    let _ = commands::compare(state, None, "ws", "e1", 1, 2);
    let _ = commands::activity(state, None, "ws", None, None);
    let _ = commands::session_log(state, None, "ws", "s1", None);
    let _ = commands::session_overview(state, None, "ws", "s1");
    let _ = commands::harnesses(state);
    let _ = commands::machine_instructions(state);
    let _ = commands::workspace_instructions(state, None, "ws");
    let target: TargetArgs =
        serde_json::from_value(json!({"kind": "workspace", "workspace": "ws"})).unwrap();
    let _ = commands::build_reference(state, None, &target);
    let _ = commands::resolve_reference(state, "orcnotes://ws/entry/e1", None);
    let _ = commands::setup_prompt(&SetupArgs {
        harness: "claude-code".to_owned(),
        ..Default::default()
    });
    let _ = commands::app_versions(state);
    let _ = commands::update_status(state);
    let _ = commands::workspace_delete_preview(state, None, "ws");
    let _ = commands::close_behaviour(state, true);
}

/// Every file the reads may leave in the data folder: the database, and the
/// index files SQLite keeps beside a WAL database, which a read-only open
/// creates when they're missing (ADR 0007). No backup, copy, or other file.
const BESIDE_THE_DATABASE: [&str; 3] = ["orcnotes.db", "orcnotes.db-shm", "orcnotes.db-wal"];

mod given_a_seeded_database {
    use super::*;

    mod when_every_non_skill_command_runs {
        use super::*;

        #[test]
        fn then_its_data_version_row_counts_and_newest_version_are_unchanged() {
            let seeded = support::seeded();
            let before = fingerprint(seeded.dir.path());

            run_every_read(&seeded.state);

            assert_eq!(fingerprint(seeded.dir.path()), before);
        }

        #[test]
        fn then_only_the_database_and_sqlites_index_files_are_in_its_folder() {
            let seeded = support::seeded();

            run_every_read(&seeded.state);

            let unexpected: Vec<String> = std::fs::read_dir(seeded.dir.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| !BESIDE_THE_DATABASE.contains(&name.as_str()))
                .collect();
            assert_eq!(unexpected, Vec::<String>::new());
        }
    }
}
