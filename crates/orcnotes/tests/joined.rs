//! Reading the parts of a linked workspace as one project, and refusing to
//! write another machine's (sync-service FR-056).
#![cfg(not(feature = "sharing"))]

mod support;

use serde_json::Value;
use support::Env;
use support::linked::*;
use support::sync_service::SyncService;

/// The pc's own `e1` and the mac's `e1`, which are different entries, and
/// the mac's `e2`, in a workflow and a status only the mac has.
mod given_a_project_of_two_machines_read_on_the_pc {
    use super::*;

    const MACS_E1: &str = "orcnotes://mac@repo/entry/e1";

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = working(&service, "mac", Some(ORIGIN));
        mac.ok(&["--session", "s1", "workflow", "create", "review"]);
        for step in [
            "workflow status add review done --group done",
            "workflow transition add review --from any --to done",
            "workflow status add review with-owner --group in_progress --needs-human",
        ] {
            mac.write(&step.split(' ').collect::<Vec<_>>());
        }
        mac.write(&[
            "entry",
            "add",
            "Choose the mac's name",
            "--workflow",
            "review",
            "--status",
            "with-owner",
            "--human-note",
            &support::noted("Choose one name."),
            "--next-step",
            "Choose a name.",
            "--next-by",
            "human",
        ]);
        mac.write(&["log", "add", "Written on the mac."]);
        mac.ok(&["sync", "now"]);
        let pc = working(&service, "pc", Some(ORIGIN));
        linked(&pc);
        pc.write(&["log", "add", "Written on the pc."]);
        (service, mac, pc)
    }

    /// The ID the mac gave its second entry, which the pc has none of.
    fn macs_second(mac: &Env) -> String {
        let entries = mac.json(&["entry", "list", "--text", "Choose"]);
        entries["data"]["entries"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn then_the_entry_list_holds_every_machines_entries_each_with_its_machine() {
        let (_service, _mac, pc) = setup();
        assert_eq!(
            on_machines(&pc.json(&["entry", "list"])["data"]["entries"], "title"),
            [
                ("Choose the mac's name", "mac"),
                ("Ship mac's parser", "mac"),
                ("Ship pc's parser", "pc"),
            ]
        );
    }

    #[test]
    fn then_the_entry_lists_text_names_the_macs_e1_by_its_reference_and_the_pcs_by_its_id() {
        let (_service, _mac, pc) = setup();
        let text = pc.ok(&["entry", "list"]).stdout;
        let starts = |start: &str, title: &str| {
            text.lines()
                .any(|line| line.starts_with(start) && line.contains(title))
        };
        assert!(
            starts(&format!("{MACS_E1}  "), "Ship mac's parser")
                && starts("e1  ", "Ship pc's parser"),
            "{text}"
        );
    }

    #[test]
    fn then_the_entry_list_says_how_old_the_macs_part_is() {
        let (_service, _mac, pc) = setup();
        let listed = pc.json(&["entry", "list"]);
        assert!(
            listed["data"]["linked"]["parts"][1]["as_of"].is_string(),
            "{listed}"
        );
    }

    #[test]
    fn then_an_entry_in_a_status_the_pc_lacks_shows_it_under_its_own_name() {
        let (_service, _mac, pc) = setup();
        let found = pc.json(&["entry", "list", "--workflow", "review"]);
        assert_eq!(
            found["data"]["entries"][0]["status"], "with-owner",
            "{found}"
        );
    }

    #[test]
    fn then_entry_list_with_the_macs_machine_reads_only_the_macs_part() {
        let (_service, _mac, pc) = setup();
        let listed = pc.json(&["entry", "list", "--machine", "mac", "--workspace", "repo"]);
        assert_eq!(listed["data"]["entries"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn then_an_id_both_have_shows_the_pcs_with_a_notice_giving_the_macs_reference() {
        let (_service, _mac, pc) = setup();
        let shown = pc.json(&["entry", "show", "e1"]);
        assert!(
            shown["data"]["entry"]["title"] == "Ship pc's parser"
                && shown["notices"].to_string().contains(MACS_E1),
            "{shown}"
        );
    }

    #[test]
    fn then_the_macs_reference_shows_the_macs_entry_and_that_it_is_the_macs() {
        let (_service, _mac, pc) = setup();
        let shown = pc.json(&["entry", "show", MACS_E1]);
        assert_eq!(
            (
                shown["data"]["entry"]["title"].as_str(),
                shown["held_on"]["machine"]["name"].as_str()
            ),
            (Some("Ship mac's parser"), Some("mac")),
            "{shown}"
        );
    }

    #[test]
    fn then_an_id_only_the_mac_has_shows_the_macs_entry() {
        let (_service, mac, pc) = setup();
        let shown = pc.json(&["entry", "show", &macs_second(&mac)]);
        assert_eq!(
            shown["data"]["entry"]["title"], "Choose the mac's name",
            "{shown}"
        );
    }

    #[test]
    fn then_the_macs_human_note_reads_by_its_id() {
        let (_service, mac, pc) = setup();
        let note = pc.ok(&["entry", "human-note", &macs_second(&mac)]).stdout;
        assert!(note.contains("Choose one name."), "{note}");
    }

    #[test]
    fn then_the_session_list_holds_every_machines_sessions_each_with_its_machine() {
        let (_service, _mac, pc) = setup();
        assert_eq!(
            on_machines(&pc.json(&["session", "list"])["data"]["sessions"], "name"),
            [("s1", "mac"), ("s1", "pc")]
        );
    }

    #[test]
    fn then_the_macs_session_shows_by_its_reference() {
        let (_service, _mac, pc) = setup();
        let shown = pc.json(&["session", "show", "orcnotes://mac@repo/session/s1"]);
        assert_eq!(shown["held_on"]["machine"]["name"], "mac", "{shown}");
    }

    #[test]
    fn then_the_log_holds_both_machines_lines_oldest_first() {
        let (_service, _mac, pc) = setup();
        let log = pc.json(&["log"]);
        let lines: Vec<(&str, &str)> = log["data"]["log_lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|line| {
                (
                    line["text"].as_str().unwrap(),
                    line["machine"]["name"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            lines,
            [("Written on the mac.", "mac"), ("Written on the pc.", "pc")]
        );
    }

    #[test]
    fn then_the_changes_hold_every_machines_entries_each_with_its_machine() {
        let (_service, _mac, pc) = setup();
        let changes = pc.json(&["changes", "--since", "1h"]);
        assert_eq!(
            on_machines(&changes["data"]["changes"], "title"),
            [
                ("Choose the mac's name", "mac"),
                ("Ship mac's parser", "mac"),
                ("Ship pc's parser", "pc"),
            ]
        );
    }

    #[test]
    fn then_what_waits_on_the_person_on_the_mac_shows_with_its_machine() {
        let (_service, _mac, pc) = setup();
        let waiting = pc.json(&["waiting"]);
        assert_eq!(
            on_machines(&waiting["data"]["waiting_on_human"], "title"),
            [("Choose the mac's name", "mac")]
        );
    }

    #[test]
    fn when_a_write_names_the_macs_entry_then_it_is_refused_as_the_macs_and_nothing_changes() {
        let (_service, mac, pc) = setup();
        for id in [macs_second(&mac).as_str(), MACS_E1] {
            let refused = pc.json(&[
                "--session",
                "s1",
                "entry",
                "edit",
                id,
                "--title",
                "Changed here",
            ]);
            assert_eq!(
                refused["error"]["code"], "ENTRY_ON_OTHER_MACHINE",
                "{refused}"
            );
        }
        let listed = pc.json(&["entry", "list"]);
        assert!(!listed.to_string().contains("Changed here"), "{listed}");
    }

    #[test]
    fn when_a_write_acts_in_a_session_only_the_mac_has_then_it_is_refused_as_the_macs() {
        let (_service, mac, pc) = setup();
        mac.ok(&["session", "start", "night", "--harness", "codex"]);
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        let refused = pc.json(&["--session", "night", "log", "add", "Written here."]);
        assert_eq!(
            refused["error"]["code"], "SESSION_ON_OTHER_MACHINE",
            "{refused}"
        );
    }
}

/// The pc's workspace was `repo` too until it was renamed, before the link.
#[test]
fn given_a_part_the_pc_renamed_when_the_macs_reference_is_shown_then_it_opens_the_macs_entry() {
    let service = SyncService::start();
    let _mac = working(&service, "mac", Some(ORIGIN));
    let pc = working(&service, "pc", Some(ORIGIN));
    pc.write(&["workspace", "rename", "mine", "--reason", "Clearer name."]);
    linked(&pc);

    let shown = pc.json(&["entry", "show", "orcnotes://mac@repo/entry/e1"]);

    assert_eq!(
        shown["data"]["entry"]["title"], "Ship mac's parser",
        "{shown}"
    );
}

/// Windows can't delete a copy the open app holds, so a rebuild there
/// empties it in place first, with its marker beside it.
mod given_a_macs_copy_on_the_pc_that_is_rebuilt_in_place {
    use super::*;
    use orcnotes::copies;
    use orcnotes_core::sync::{receive, settings::Files};

    fn setup() -> (SyncService, Env, std::path::PathBuf) {
        let service = SyncService::start();
        let _mac = working(&service, "mac", Some(ORIGIN));
        let pc = working(&service, "pc", Some(ORIGIN));
        linked(&pc);
        let copies = std::fs::read_dir(copies::copies_dir(&pc.data)).unwrap();
        let copy = copies.flatten().next().unwrap().path();
        (service, pc, copy)
    }

    #[test]
    fn when_it_is_empty_so_far_then_the_pcs_own_part_still_lists() {
        let (_service, pc, copy) = setup();
        std::fs::write(copy.join(copies::REBUILDING), "").unwrap();
        receive::empty_in_place(&copy).unwrap();

        let listed = pc.json(&["entry", "list"]);

        assert_eq!(listed["data"]["entries"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn when_it_is_whole_again_then_both_parts_list() {
        let (_service, pc, copy) = setup();
        std::fs::write(copy.join(copies::REBUILDING), "").unwrap();
        copies::restart_stopped_in_place(
            &Files::in_dir(&pc.data),
            orcnotes_sync_client::INTERACTIVE,
        )
        .unwrap();

        let listed = pc.json(&["entry", "list"]);

        assert_eq!(
            on_machines(&listed["data"]["entries"], "title"),
            [("Ship mac's parser", "mac"), ("Ship pc's parser", "pc")]
        );
    }
}

/// Each item's `key` and the machine it's marked with, by `key`.
fn on_machines<'v>(items: &'v Value, key: &str) -> Vec<(&'v str, &'v str)> {
    let mut found: Vec<(&str, &str)> = items
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item[key].as_str().unwrap(),
                item["machine"]["name"].as_str().unwrap(),
            )
        })
        .collect();
    found.sort_unstable();
    found
}
