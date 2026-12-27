//! Each command over a seeded temporary data folder (FR-002 and the command
//! contract in `docs/design/desktop-app.md`).

mod support;

use orcnotes_desktop::commands::{self, FilterArgs, ScopeArgs, TargetArgs};
use orcnotes_desktop::state::AppState;
use serde_json::{Value, json};
use support::{SECOND_NOTE, seeded};

fn ids(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect()
}

mod given_no_database {
    use super::*;

    fn state() -> (tempfile::TempDir, AppState) {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(
            dir.path().join("data"),
            support::host(&dir.path().join("claude")),
        );
        (dir, state)
    }

    #[test]
    fn when_its_status_is_read_then_it_is_missing() {
        let (_dir, state) = state();
        assert_eq!(
            commands::database_status(&state).unwrap()["state"],
            "missing"
        );
    }

    #[test]
    fn when_a_read_runs_then_it_is_refused_as_database_missing() {
        let (_dir, state) = state();
        assert_eq!(
            commands::workspaces(&state).unwrap_err().code,
            "DATABASE_MISSING"
        );
    }

    #[test]
    fn when_the_database_appears_then_the_next_read_succeeds() {
        let (dir, state) = state();
        let _ = commands::workspaces(&state);
        orcnotes_core::Store::open(&dir.path().join("data")).unwrap();
        assert_eq!(
            commands::workspaces(&state).unwrap()["workspaces"],
            json!([])
        );
    }

    #[test]
    fn when_a_read_runs_then_nothing_is_created() {
        let (dir, state) = state();
        let _ = commands::workspaces(&state);
        assert!(!dir.path().join("data").exists());
    }

    /// The README's first steps, which create the database: `init` alone
    /// refuses on a fresh install, before the skill is installed and
    /// acknowledged (issue #214).
    #[test]
    fn when_a_read_is_refused_then_it_names_the_first_steps_in_order() {
        let (_dir, state) = state();
        let message = commands::workspaces(&state).unwrap_err().message;
        let at = |step: &str| {
            message
                .find(step)
                .unwrap_or_else(|| panic!("{step} isn't in: {message}"))
        };
        assert!(
            at("`orcnotes skills install --all`") < at("`orcnotes skills ack`")
                && at("`orcnotes skills ack`") < at("`orcnotes init`"),
            "{message}"
        );
    }

    /// Every command Add a project and Settings call while there's no
    /// database, which open without one (issue #214). Connecting from
    /// Settings › Sync needs a sync service, so `tests/sync.rs`
    /// (`given_a_machine_with_no_database_that_connects_from_the_app`)
    /// checks that `sync_connect`, the sync worker, and `sync_now` create
    /// none.
    fn open_add_a_project_and_settings(state: &AppState) -> Vec<(&'static str, bool)> {
        let prompt = commands::setup_prompt(&commands::SetupArgs {
            harness: "claude-code".to_owned(),
            harness_name: None,
            repository: None,
            session: None,
            repository_rule: false,
        });
        vec![
            ("setup_prompt", prompt.is_ok()),
            ("sync_status", commands::sync_status(state).is_ok()),
            ("app_versions", commands::app_versions(state).is_ok()),
            ("update_status", commands::update_status(state).is_ok()),
            (
                "data_move_record",
                commands::data_move_record(state).is_ok(),
            ),
            (
                "close_behaviour",
                commands::close_behaviour(state, true).is_ok(),
            ),
        ]
    }

    #[test]
    fn when_add_a_project_and_settings_open_then_each_of_their_commands_answers() {
        let (_dir, state) = state();
        let refused: Vec<_> = open_add_a_project_and_settings(&state)
            .into_iter()
            .filter(|(_, answered)| !answered)
            .map(|(command, _)| command)
            .collect();
        assert_eq!(refused, Vec::<&str>::new());
    }

    #[test]
    fn when_add_a_project_and_settings_open_then_no_database_is_created() {
        let (dir, state) = state();
        let _ = open_add_a_project_and_settings(&state);
        assert!(
            !dir.path()
                .join("data")
                .join(orcnotes_core::store::DATABASE_FILE)
                .exists()
        );
    }
}

mod given_a_seeded_workspace {
    use super::*;

    #[test]
    fn when_its_status_is_read_then_it_is_ready_at_the_apps_schema() {
        let seeded = seeded();
        let status = commands::database_status(&seeded.state).unwrap();
        assert_eq!(
            (&status["state"], &status["schema_version"]),
            (&json!("ready"), &status["app_schema_version"])
        );
    }

    #[test]
    fn when_the_workspaces_are_read_then_its_card_has_its_counts_and_reference() {
        let seeded = seeded();
        let card = commands::workspaces(&seeded.state).unwrap()["workspaces"][0].clone();
        assert_eq!(
            (
                &card["name"],
                &card["open_sessions"],
                &card["waiting_on_human"],
                &card["reference"]
            ),
            (&json!("ws"), &json!(1), &json!(1), &json!("orcnotes://ws"))
        );
    }

    #[test]
    fn when_waiting_on_you_is_read_then_it_holds_e1() {
        let seeded = seeded();
        let waiting = commands::waiting_on_you(&seeded.state).unwrap();
        assert_eq!(
            (&waiting["total"], ids(&waiting["workspaces"][0]["entries"])),
            (&json!(1), vec!["e1"])
        );
    }

    #[test]
    fn when_the_workspace_is_read_then_it_has_its_sessions_workflows_and_reference() {
        let seeded = seeded();
        let found = commands::workspace(&seeded.state, None, "ws").unwrap();
        let workflows: Vec<&str> = found["workflows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            (
                &found["sessions"][0]["name"],
                workflows.contains(&"work"),
                &found["reference"]
            ),
            (&json!("s1"), true, &json!("orcnotes://ws"))
        );
    }

    #[test]
    fn when_an_unknown_workspace_is_read_then_it_is_refused_as_not_found() {
        let seeded = seeded();
        assert_eq!(
            commands::workspace(&seeded.state, None, "nope")
                .unwrap_err()
                .code,
            "WORKSPACE_NOT_FOUND"
        );
    }

    #[test]
    fn when_its_entries_are_listed_then_each_comes_with_the_workspaces_fog() {
        let seeded = seeded();
        let listed = commands::entries(&seeded.state, None, "ws", &FilterArgs::default()).unwrap();
        let mut entries = ids(&listed["entries"]);
        entries.sort();
        assert_eq!(
            (entries, ids(&listed["fog"])),
            (vec!["e1", "e2", "e3"], vec!["f1", "f2"])
        );
    }

    #[test]
    fn when_its_entries_are_filtered_then_only_matches_come() {
        let seeded = seeded();
        let filter = FilterArgs {
            needs_human: Some(true),
            ..Default::default()
        };
        let listed = commands::entries(&seeded.state, None, "ws", &filter).unwrap();
        assert_eq!(ids(&listed["entries"]), ["e1"]);
    }

    #[test]
    fn when_the_session_map_is_read_then_fog_items_carry_their_resolutions() {
        let seeded = seeded();
        let scope = ScopeArgs {
            session: Some("s1".to_owned()),
            entry: None,
        };
        let map = commands::map(&seeded.state, None, "ws", &scope).unwrap();
        let lane = &map["sessions"][0];
        let e2 = lane["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["id"] == "e2")
            .unwrap();
        assert_eq!(
            (
                &e2["fog"][0]["resolution"],
                &e2["fog"][0]["entry"],
                &lane["fog"][0]["resolution"],
                &lane["fog"][0]["reason"]
            ),
            (
                &Value::Null,
                &json!("e2"),
                &json!("dismissed"),
                &json!("answered")
            )
        );
    }

    #[test]
    fn when_an_entrys_map_is_read_then_its_children_are_there() {
        let seeded = seeded();
        let scope = ScopeArgs {
            session: None,
            entry: Some("e2".to_owned()),
        };
        let map = commands::map(&seeded.state, None, "ws", &scope).unwrap();
        assert_eq!(ids(&map["entry"]["children"]), ["e3"]);
    }

    #[test]
    fn when_e2_is_read_then_it_has_its_links_children_fog_and_no_note_text() {
        let seeded = seeded();
        let shown = commands::entry(&seeded.state, None, "ws", "e2").unwrap();
        assert_eq!(
            (
                &shown["entry"]["blocked_by"],
                ids(&shown["children"]),
                ids(&shown["fog"]),
                &shown["deleted_links"]
            ),
            (&json!(["e1"]), vec!["e3"], vec!["f1"], &json!([]))
        );
    }

    #[test]
    fn when_e1_is_read_then_it_lists_e2_as_one_it_blocks() {
        let seeded = seeded();
        let shown = commands::entry(&seeded.state, None, "ws", "e1").unwrap();
        assert_eq!(ids(&shown["blocks"]), ["e2"]);
    }

    #[test]
    fn when_e1s_note_is_read_then_it_is_the_note_now() {
        let seeded = seeded();
        let note = commands::human_note(&seeded.state, None, "ws", "e1", None).unwrap();
        assert_eq!(
            (&note["version"], &note["human_note"]),
            (&json!(2), &json!(SECOND_NOTE))
        );
    }

    #[test]
    fn when_e1s_history_is_read_then_both_versions_come() {
        let seeded = seeded();
        let history = commands::history(&seeded.state, None, "ws", "e1").unwrap();
        assert_eq!(history["versions"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn when_e1s_first_version_is_read_then_it_is_version_1() {
        let seeded = seeded();
        let shown = commands::version(&seeded.state, None, "ws", "e1", 1).unwrap();
        assert_eq!(
            (
                &shown["version"]["version"],
                &shown["version"]["has_human_note"]
            ),
            (&json!(1), &json!(true))
        );
    }

    #[test]
    fn when_e1s_versions_are_compared_then_the_note_diff_comes() {
        let seeded = seeded();
        let diff = commands::compare(&seeded.state, None, "ws", "e1", 1, 2).unwrap();
        assert!(
            diff["diff"]["human_note_diff"]
                .as_str()
                .unwrap()
                .contains("+Pick a design, A or B.")
        );
    }

    #[test]
    fn when_its_activity_is_read_then_every_version_comes_newest_first() {
        let seeded = seeded();
        let page = commands::activity(&seeded.state, None, "ws", None, None).unwrap();
        assert_eq!(
            (
                &page["items"][0]["entry"],
                page["items"].as_array().unwrap().len(),
                &page["next_before"]
            ),
            (&json!("e3"), 4, &Value::Null)
        );
    }

    #[test]
    fn when_s1s_log_is_read_then_its_line_names_e1() {
        let seeded = seeded();
        let page = commands::session_log(&seeded.state, None, "ws", "s1", None).unwrap();
        assert_eq!(page["lines"][0]["entries"], json!(["e1"]));
    }

    #[test]
    fn when_the_machines_instructions_are_read_then_the_global_one_has_its_reference() {
        let seeded = seeded();
        let machine = commands::machine_instructions(&seeded.state).unwrap();
        assert_eq!(
            machine["global"][0]["reference"],
            json!(format!("orcnotes:///instruction/{}", seeded.global))
        );
    }

    #[test]
    fn when_the_workspaces_instructions_are_read_then_they_come_with_its_workflows() {
        let seeded = seeded();
        let read = commands::workspace_instructions(&seeded.state, None, "ws").unwrap();
        assert_eq!(
            (
                read["instructions"].as_array().unwrap().is_empty(),
                read["workflows"].as_array().unwrap().is_empty()
            ),
            (false, false)
        );
    }

    #[test]
    fn when_app_versions_are_read_then_the_app_is_the_cores_version() {
        let seeded = seeded();
        assert_eq!(
            commands::app_versions(&seeded.state).unwrap()["app"]["version"],
            json!(orcnotes_core::VERSION)
        );
    }
}

mod given_targets_of_every_kind {
    use super::*;

    fn built(target: Value) -> String {
        let seeded = seeded();
        let target: TargetArgs = serde_json::from_value(target).unwrap();
        commands::build_reference(&seeded.state, None, &target).unwrap()["reference"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn when_their_references_are_built_then_each_has_its_form() {
        let references = [
            built(json!({"kind": "workspace", "workspace": "ws"})),
            built(json!({"kind": "session", "workspace": "ws", "session": "s 1"})),
            built(json!({"kind": "entry", "workspace": "ws", "entry": "e1"})),
            built(json!({"kind": "human_note", "workspace": "ws", "entry": "e1"})),
            built(json!({"kind": "version", "workspace": "ws", "entry": "e1", "version": 2})),
            built(json!({"kind": "compare", "workspace": "ws", "entry": "e1", "from": 1, "to": 2})),
            built(
                json!({"kind": "view", "workspace": "ws", "filter": {"session": "s1", "needs_human": true}}),
            ),
            built(json!({"kind": "instruction", "workspace": null, "instruction": "i4"})),
            built(json!({"kind": "instruction", "workspace": "ws", "instruction": "i1"})),
        ];
        assert_eq!(
            references,
            [
                "orcnotes://ws",
                "orcnotes://ws/session/s%201",
                "orcnotes://ws/entry/e1",
                "orcnotes://ws/entry/e1/human-note",
                "orcnotes://ws/entry/e1/version/2",
                "orcnotes://ws/entry/e1/compare/1..2",
                "orcnotes://ws/entries?session=s1&needs-human=true",
                "orcnotes:///instruction/i4",
                "orcnotes://ws/instruction/i1",
            ]
        );
    }

    #[test]
    fn when_a_target_names_a_malformed_entry_then_it_is_refused() {
        let target: TargetArgs =
            serde_json::from_value(json!({"kind": "entry", "workspace": "ws", "entry": "x"}))
                .unwrap();
        assert_eq!(
            commands::build_reference(&seeded().state, None, &target)
                .unwrap_err()
                .code,
            "INVALID_REFERENCE"
        );
    }

    #[test]
    fn when_an_entry_target_holds_a_path_that_reads_as_another_target_then_it_is_refused() {
        let target: TargetArgs = serde_json::from_value(
            json!({"kind": "entry", "workspace": "ws", "entry": "e1/version/2"}),
        )
        .unwrap();
        assert_eq!(
            commands::build_reference(&seeded().state, None, &target)
                .unwrap_err()
                .code,
            "INVALID_REFERENCE"
        );
    }
}

mod given_references_to_what_the_workspace_holds {
    use super::*;

    fn route(seeded: &support::Seeded, reference: &str) -> String {
        commands::resolve_reference(&seeded.state, reference, None).unwrap()["route"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn when_each_is_resolved_then_it_routes_to_its_screen() {
        let seeded = seeded();
        let global = format!("orcnotes:///instruction/{}", seeded.global);
        let routes: Vec<String> = [
            "orcnotes://ws",
            "orcnotes://ws/session/s1",
            "orcnotes://ws/entry/e1",
            "orcnotes://ws/entry/e1/human-note",
            "orcnotes://ws/entry/e1/version/1",
            "orcnotes://ws/entry/e1/compare/1..2",
            "orcnotes://ws/entries?group=todo&needs-human=true",
            global.as_str(),
            "orcnotes://ws/instruction/i1",
        ]
        .iter()
        .map(|reference| route(&seeded, reference))
        .collect();
        assert_eq!(
            routes,
            [
                "/w/ws".to_owned(),
                "/w/ws/list?session=s1".to_owned(),
                "/w/ws/entry/e1".to_owned(),
                "/w/ws/entry/e1/human-note".to_owned(),
                "/w/ws/entry/e1/version/1".to_owned(),
                "/w/ws/entry/e1/compare/1..2".to_owned(),
                "/w/ws/list?group=todo&needs-human=true".to_owned(),
                format!("/instructions?focus={}", seeded.global),
                "/w/ws/instructions?focus=i1".to_owned(),
            ]
        );
    }

    #[test]
    fn when_ones_naming_nothing_are_resolved_then_each_is_refused_with_its_code() {
        let seeded = seeded();
        let codes: Vec<String> = [
            "orcnotes://ws/entry/e99",
            "orcnotes://nope",
            "orcnotes://ws/session/nobody",
            "orcnotes://ws/entry/e1/version/9",
            "orcnotes://ws/instruction/i99",
            "https://example.com",
        ]
        .iter()
        .map(|reference| {
            commands::resolve_reference(&seeded.state, reference, None)
                .unwrap_err()
                .code
        })
        .collect();
        assert_eq!(
            codes,
            [
                "ENTRY_NOT_FOUND",
                "WORKSPACE_NOT_FOUND",
                "SESSION_NOT_FOUND",
                "VERSION_NOT_FOUND",
                "INSTRUCTION_NOT_FOUND",
                "INVALID_REFERENCE",
            ]
        );
    }
}

mod given_an_entry_removed_for_good {
    use super::*;

    /// e1, deleted late on 3 January 2026, UTC.
    fn setup() -> support::Seeded {
        let seeded = seeded();
        orcnotes_core::Store::open(seeded.dir.path())
            .unwrap()
            .write(|tx| {
                let deleted =
                    "UPDATE entries SET deleted_at = '2026-01-03T20:00:00.000Z' WHERE number = 1";
                tx.execute(deleted, [])?;
                orcnotes_core::removal::remove_due(tx)
            })
            .unwrap();
        seeded
    }

    // The app shows this message in the person's time zone by replacing
    // " on 3 January 2026 and has" in it (apps/desktop/src/lib/api/errors.ts,
    // `inLocalTime`). If the core words it another way, change errors.ts with
    // it, or a UTC date reaches people.
    #[test]
    fn when_it_is_opened_then_it_is_refused_with_the_date_it_was_deleted() {
        let refused = commands::entry(&setup().state, None, "ws", "e1").unwrap_err();
        assert_eq!(
            (
                refused.code.as_str(),
                refused.message.as_str(),
                refused.details
            ),
            (
                "ENTRY_REMOVED",
                "e1 was deleted on 3 January 2026 and has been removed for good",
                Some(json!({"entry": "e1", "deleted_at": "2026-01-03T20:00:00.000Z"}))
            )
        );
    }

    #[test]
    fn when_its_reference_is_opened_then_it_is_refused_as_removed_too() {
        let opened = commands::resolve_reference(&setup().state, "orcnotes://ws/entry/e1", None);
        assert_eq!(opened.unwrap_err().code, "ENTRY_REMOVED");
    }
}
