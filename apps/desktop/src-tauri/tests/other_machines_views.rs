//! The app's views over other machines' read-only copies (sync-service
//! FR-030): the main views read a copy with its machine, label it, and
//! build and open references that name the machine.

mod support;

use orcnotes_core::Store;
use orcnotes_core::sync::settings::{Connection, Files, Machine, Service, Settings};
use orcnotes_core::types::Reason;
use orcnotes_core::{session, workspace};
use orcnotes_desktop::commands::{self, TargetArgs};
use orcnotes_desktop::error::CommandError;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use support::{Seeded, seeded};

/// The Mac's global ID: its copy's folder.
const MAC: &str = "0193a1b2-0000-7000-8000-0000000000aa";
/// This machine's, the PC's.
const PC: &str = "0193a1b2-0000-7000-8000-0000000000bb";

/// The seeded data folder as the PC's, connected beside the Mac, holding
/// a copy of the Mac that has a workspace `ws` too.
fn with_a_copy_of_the_mac() -> Seeded {
    with_a_copy_of_the_mac_after("SELECT 1")
}

/// As [`with_a_copy_of_the_mac`], running `sql` on the seeded database
/// before the copy is taken, so both hold its change.
fn with_a_copy_of_the_mac_after(sql: &str) -> Seeded {
    let seeded = seeded();
    let dir = seeded.dir.path();
    let copy = orcnotes::copies::copy_dir(dir, MAC);
    std::fs::create_dir_all(&copy).unwrap();
    let conn = rusqlite::Connection::open(dir.join("orcnotes.db")).unwrap();
    conn.execute_batch(sql).unwrap();
    conn.execute(
        "VACUUM INTO ?1",
        [copy.join("orcnotes.db").to_string_lossy().into_owned()],
    )
    .unwrap();
    let machine = |id: &str, name: &str, slot| Machine {
        id: id.to_owned(),
        name: name.to_owned(),
        slot,
        version: None,
    };
    Files::in_dir(dir)
        .write(&Settings {
            connection: Some(Connection {
                service: Service {
                    url: "https://sync.example".to_owned(),
                    id: "service".to_owned(),
                },
                machine: machine(PC, "pc", 2),
                machines: vec![machine(MAC, "mac", 1), machine(PC, "pc", 2)],
                connected_at: "2026-12-04T10:00:00.000Z".to_owned(),
                removed_at: None,
                machines_seq: None,
                drops_replaced: None,
            }),
            last_disconnect: None,
        })
        .unwrap();
    seeded
}

fn cards(seeded: &Seeded) -> Vec<Value> {
    commands::workspaces(&seeded.state).unwrap()["workspaces"]
        .as_array()
        .unwrap()
        .clone()
}

fn bytes_of(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                std::fs::read(entry.path()).unwrap_or_default(),
            )
        })
        .collect();
    files.sort();
    files
}

mod given_a_copy_of_another_machine {
    use super::*;

    #[test]
    fn when_the_workspaces_are_read_then_each_machines_card_names_its_machine() {
        let seeded = with_a_copy_of_the_mac();

        let machines: Vec<(Value, Value)> = cards(&seeded)
            .iter()
            .map(|card| (card["machine"]["name"].clone(), card["read_only"].clone()))
            .collect();

        assert_eq!(
            machines,
            [(json!("pc"), json!(false)), (json!("mac"), json!(true))]
        );
    }

    #[test]
    fn when_the_workspaces_are_read_then_each_reference_names_its_machine() {
        let seeded = with_a_copy_of_the_mac();

        let references: Vec<Value> = cards(&seeded)
            .iter()
            .map(|card| card["reference"].clone())
            .collect();

        assert_eq!(
            references,
            [json!("orcnotes://pc@ws"), json!("orcnotes://mac@ws")]
        );
    }

    #[test]
    fn when_the_workspaces_are_read_then_a_card_lists_its_open_sessions_with_their_harness() {
        let seeded = with_a_copy_of_the_mac();

        let sessions = cards(&seeded)[1]["sessions"].clone();

        assert_eq!(
            sessions,
            json!([{"name": "s1", "harness": "claude-code", "machine": {"id": MAC, "name": "mac"}}])
        );
    }

    #[test]
    fn when_the_macs_workspace_is_read_then_its_reference_names_the_mac() {
        let seeded = with_a_copy_of_the_mac();

        let read = commands::workspace(&seeded.state, Some(MAC), "ws").unwrap();

        assert_eq!(read["reference"], "orcnotes://mac@ws");
    }

    #[test]
    fn when_an_entry_is_read_on_the_mac_then_held_on_names_the_mac() {
        let seeded = with_a_copy_of_the_mac();

        let read = commands::owned(
            &seeded.state,
            Some(MAC),
            commands::entry(&seeded.state, Some(MAC), "ws", "e1"),
        )
        .unwrap();

        assert_eq!(read["held_on"]["machine"]["name"], "mac");
    }

    #[test]
    fn when_an_entry_is_read_on_the_mac_then_its_owner_is_on_the_mac() {
        let seeded = with_a_copy_of_the_mac();

        let read = commands::owned(
            &seeded.state,
            Some(MAC),
            commands::entry(&seeded.state, Some(MAC), "ws", "e1"),
        )
        .unwrap();

        assert_eq!(read["entry"]["owner"]["machine"]["name"], "mac");
    }

    #[test]
    fn when_an_entry_is_read_on_this_machine_then_held_on_is_absent() {
        let seeded = with_a_copy_of_the_mac();

        let read = commands::owned(
            &seeded.state,
            None,
            commands::entry(&seeded.state, None, "ws", "e1"),
        )
        .unwrap();

        assert_eq!(read.get("held_on"), None);
    }

    #[test]
    fn when_the_copy_is_read_then_its_files_are_unchanged() {
        let seeded = with_a_copy_of_the_mac();
        let copy = orcnotes::copies::copy_dir(seeded.dir.path(), MAC);
        let before = bytes_of(&copy);

        commands::map(&seeded.state, Some(MAC), "ws", &Default::default()).unwrap();
        commands::workspaces(&seeded.state).unwrap();

        assert_eq!(bytes_of(&copy), before);
    }

    #[test]
    fn when_waiting_on_you_is_read_then_the_macs_group_names_the_mac() {
        let seeded = with_a_copy_of_the_mac();

        let waiting = commands::waiting_on_you(&seeded.state).unwrap();

        let machines: Vec<Value> = waiting["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|group| group["machine"]["name"].clone())
            .collect();
        assert_eq!(machines, [json!("pc"), json!("mac")]);
    }

    #[test]
    fn when_a_reference_to_an_entry_on_the_mac_is_built_then_it_names_the_mac() {
        let seeded = with_a_copy_of_the_mac();
        let target: TargetArgs =
            serde_json::from_value(json!({"kind": "entry", "workspace": "ws", "entry": "e1"}))
                .unwrap();

        let built = commands::build_reference(&seeded.state, Some(MAC), &target).unwrap();

        assert_eq!(built["reference"], "orcnotes://mac@ws/entry/e1");
    }

    #[test]
    fn when_a_reference_naming_the_mac_is_opened_then_it_routes_to_the_copy() {
        let seeded = with_a_copy_of_the_mac();

        let resolved =
            commands::resolve_reference(&seeded.state, "orcnotes://mac@ws/entry/e1", None).unwrap();

        assert_eq!(resolved["route"], format!("/m/{MAC}/w/ws/entry/e1"));
    }

    #[test]
    fn when_a_reference_without_a_machine_is_opened_then_it_routes_here_with_a_notice() {
        let seeded = with_a_copy_of_the_mac();

        let resolved =
            commands::resolve_reference(&seeded.state, "orcnotes://ws/entry/e1", None).unwrap();

        assert_eq!(
            (
                resolved["route"].as_str(),
                resolved["notice"]
                    .as_str()
                    .is_some_and(|notice| notice.contains("orcnotes://mac@ws/entry/e1"))
            ),
            (Some("/w/ws/entry/e1"), true)
        );
    }

    #[test]
    fn when_a_reference_without_a_machine_is_opened_then_the_mac_is_offered_with_its_reference() {
        let seeded = with_a_copy_of_the_mac();

        let resolved =
            commands::resolve_reference(&seeded.state, "orcnotes://ws/entry/e1", None).unwrap();

        assert_eq!(
            resolved["elsewhere"],
            json!([{
                "machine": {"id": MAC, "name": "mac"},
                "reference": "orcnotes://mac@ws/entry/e1",
            }])
        );
    }

    #[test]
    fn when_a_reference_naming_the_mac_is_opened_then_no_other_machine_is_offered() {
        let seeded = with_a_copy_of_the_mac();

        let resolved =
            commands::resolve_reference(&seeded.state, "orcnotes://mac@ws/entry/e1", None).unwrap();

        assert_eq!(resolved["elsewhere"], json!([]));
    }

    #[test]
    fn when_the_macs_global_instruction_is_opened_then_instructions_focuses_it_by_machine() {
        let seeded = with_a_copy_of_the_mac();
        let reference = format!("orcnotes://mac@/instruction/{}", seeded.global);

        let resolved = commands::resolve_reference(&seeded.state, &reference, None).unwrap();

        assert_eq!(
            resolved["route"],
            format!("/instructions?focus={MAC}:{}", seeded.global)
        );
    }

    #[test]
    fn when_the_copy_changes_then_the_watcher_notices() {
        let seeded = with_a_copy_of_the_mac();
        let mut copies = orcnotes_desktop::watcher::Copies::default();
        copies.poll(seeded.dir.path());
        let copy = orcnotes::copies::copy_dir(seeded.dir.path(), MAC);
        let conn = rusqlite::Connection::open(copy.join("orcnotes.db")).unwrap();
        conn.execute(
            "INSERT INTO sync_state (key, value) VALUES ('copy_as_of', 'now')",
            [],
        )
        .unwrap();

        let changed = copies.poll(seeded.dir.path());

        assert!(changed);
    }
}

#[test]
fn given_no_copy_when_an_entry_is_read_on_an_unknown_machine_then_it_is_refused_as_machine_unknown()
{
    let seeded = seeded();

    let refused = commands::entry(&seeded.state, Some(MAC), "ws", "e1").unwrap_err();

    assert_eq!(refused.code, "MACHINE_UNKNOWN");
}

#[test]
fn given_a_copy_and_no_connection_when_the_workspaces_are_read_then_the_macs_card_has_no_places() {
    let seeded = with_a_copy_of_the_mac();
    Files::in_dir(seeded.dir.path())
        .write(&Settings {
            connection: None,
            last_disconnect: None,
        })
        .unwrap();

    let cards = cards(&seeded);

    let macs = cards.iter().find(|card| card["read_only"] == true).unwrap();
    assert_eq!(
        (&macs["location"], &macs["machines"]),
        (&Value::Null, &json!([]))
    );
}

/// A copy of the Mac whose `ws` the Mac deleted: the copy no longer holds
/// it, and the record of deletions names it under the Mac's copy
/// (workspace-delete FR-020).
fn with_the_macs_ws_deleted() -> Seeded {
    let seeded = with_a_copy_of_the_mac();
    let dir = seeded.dir.path();
    let copy = orcnotes::copies::copy_dir(dir, MAC);
    rusqlite::Connection::open(copy.join("orcnotes.db"))
        .unwrap()
        .execute("UPDATE workspaces SET name = 'kept' WHERE name = 'ws'", [])
        .unwrap();
    std::fs::write(
        dir.join("deleted-workspaces.json"),
        json!([{
            "workspace": "ws",
            "gid": "gid-ws",
            "repo_root": null,
            "deleted_at": "2026-12-08T10:00:00.000Z",
            "deleted_on": MAC,
            "checkpointed": true,
            "copy": MAC,
        }])
        .to_string(),
    )
    .unwrap();
    seeded
}

mod given_a_copy_of_the_mac_whose_ws_the_mac_deleted {
    use super::*;

    #[test]
    fn when_its_reference_is_resolved_then_it_is_refused_as_deleted() {
        let seeded = with_the_macs_ws_deleted();
        let refused =
            commands::resolve_reference(&seeded.state, "orcnotes://mac@ws", None).unwrap_err();
        assert_eq!(refused.code, "WORKSPACE_DELETED");
    }

    #[test]
    fn when_a_reference_names_a_workspace_the_mac_never_had_then_it_is_refused_as_not_found() {
        let seeded = with_the_macs_ws_deleted();
        let refused = commands::resolve_reference(&seeded.state, "orcnotes://mac@never-made", None)
            .unwrap_err();
        assert_eq!(refused.code, "WORKSPACE_NOT_FOUND");
    }

    #[test]
    fn when_the_workspaces_are_read_then_the_deleted_names_it_under_the_macs_id() {
        let seeded = with_the_macs_ws_deleted();
        let listed = commands::workspaces(&seeded.state).unwrap();
        assert_eq!(
            listed["deleted"],
            json!([{ "workspace": "ws", "machine": MAC, "deleted_at": "2026-12-08T10:00:00.000Z" }])
        );
    }
}

/// Renames `ws` to `to` in the database in `dir`, through its session s1.
fn rename_ws(dir: &Path, to: &str) {
    Store::open(dir)
        .unwrap()
        .write(|tx| {
            let ws = workspace::find_by_name(tx, "ws")?;
            let s1 = session::find(tx, &ws, "s1")?;
            workspace::rename(tx, &ws, &s1, to, &Reason::new("Clearer", "reason")?)
        })
        .unwrap();
}

/// A copy of the Mac whose `ws` the Mac renamed to `renamed`, while this
/// machine keeps its own `ws`.
fn with_the_macs_ws_renamed() -> Seeded {
    let seeded = with_a_copy_of_the_mac();
    rename_ws(
        &orcnotes::copies::copy_dir(seeded.dir.path(), MAC),
        "renamed",
    );
    seeded
}

// The app follows this refusal to the new name on the same machine
// (apps/desktop/src/lib/nav/open.ts, issue #327).
mod given_a_copy_of_the_mac_whose_ws_the_mac_renamed_beside_this_machines_own_ws {
    use super::*;

    #[test]
    fn when_a_reference_naming_the_mac_and_the_former_name_is_opened_then_it_is_refused_as_renamed()
    {
        let seeded = with_the_macs_ws_renamed();

        let refused =
            commands::resolve_reference(&seeded.state, "orcnotes://mac@ws/entry/e1", None)
                .unwrap_err();

        let details = refused.details.unwrap_or_default();
        assert_eq!(
            (
                refused.code.as_str(),
                &details["workspace"],
                &details["now"]
            ),
            ("WORKSPACE_RENAMED", &json!("ws"), &json!("renamed"))
        );
    }

    #[test]
    fn when_a_reference_naming_the_mac_and_the_new_name_is_opened_then_it_routes_to_the_copy() {
        let seeded = with_the_macs_ws_renamed();

        let resolved =
            commands::resolve_reference(&seeded.state, "orcnotes://mac@renamed/entry/e1", None)
                .unwrap();

        assert_eq!(resolved["route"], format!("/m/{MAC}/w/renamed/entry/e1"));
    }
}

/// Opens `link` from text the Mac wrote, such as an entry's human note in
/// its copy here.
fn open_from_the_macs_text(seeded: &Seeded, link: &str) -> Result<Value, CommandError> {
    commands::resolve_reference(&seeded.state, link, Some(MAC))
}

// The machine that owns the text is the one its writer meant (issue #325,
// ADR 0025).
mod given_text_the_mac_wrote_with_a_workspace_ws_on_both_machines {
    use super::*;

    #[test]
    fn when_a_link_without_a_machine_opens_then_it_routes_to_the_macs_copy() {
        let opened =
            open_from_the_macs_text(&with_a_copy_of_the_mac(), "orcnotes://ws/entry/e1").unwrap();

        assert_eq!(opened["route"], format!("/m/{MAC}/w/ws/entry/e1"));
    }

    #[test]
    fn when_a_link_without_a_machine_opens_then_no_notice_offers_another_machine() {
        let opened =
            open_from_the_macs_text(&with_a_copy_of_the_mac(), "orcnotes://ws/entry/e1").unwrap();

        assert_eq!(
            (&opened["notice"], &opened["elsewhere"]),
            (&Value::Null, &json!([]))
        );
    }

    #[test]
    fn when_a_link_naming_this_machine_opens_then_it_routes_here() {
        let opened =
            open_from_the_macs_text(&with_a_copy_of_the_mac(), "orcnotes://pc@ws/entry/e1")
                .unwrap();

        assert_eq!(opened["route"], "/w/ws/entry/e1");
    }

    #[test]
    fn when_a_link_to_a_global_instruction_opens_then_it_focuses_this_machines() {
        let seeded = with_a_copy_of_the_mac();
        let link = format!("orcnotes:///instruction/{}", seeded.global);

        let opened = open_from_the_macs_text(&seeded, &link).unwrap();

        assert_eq!(
            opened["route"],
            format!("/instructions?focus={}", seeded.global)
        );
    }

    #[test]
    fn when_the_mac_renamed_its_ws_then_a_link_to_ws_is_refused_with_the_macs_new_name() {
        let refused =
            open_from_the_macs_text(&with_the_macs_ws_renamed(), "orcnotes://ws/entry/e1")
                .unwrap_err();

        let details = refused.details.unwrap_or_default();
        assert_eq!(
            (refused.code.as_str(), &details["now"], &details["machine"]),
            ("WORKSPACE_RENAMED", &json!("renamed"), &json!("mac"))
        );
    }
}

mod given_text_the_mac_wrote_naming_a_workspace_only_this_machine_holds {
    use super::*;

    #[test]
    fn when_a_link_without_a_machine_opens_then_it_routes_here() {
        let seeded = with_a_copy_of_the_mac();
        let copy = orcnotes::copies::copy_dir(seeded.dir.path(), MAC);
        rusqlite::Connection::open(copy.join("orcnotes.db"))
            .unwrap()
            .execute("UPDATE workspaces SET name = 'kept' WHERE name = 'ws'", [])
            .unwrap();

        let opened = open_from_the_macs_text(&seeded, "orcnotes://ws/entry/e1").unwrap();

        assert_eq!(opened["route"], "/w/ws/entry/e1");
    }
}

// A reference naming no machine finds the Mac's former name when this machine
// has none. This machine's own workspace with the new name would answer the
// retry, so the refusal says whose rename it is (issue #333).
mod given_only_the_mac_had_ws_and_renamed_it_to_a_name_this_machine_has {
    use super::*;

    #[test]
    fn when_a_reference_to_ws_without_a_machine_is_opened_then_the_refusal_names_the_mac() {
        let seeded = with_a_copy_of_the_mac();
        rename_ws(
            &orcnotes::copies::copy_dir(seeded.dir.path(), MAC),
            "renamed",
        );
        rusqlite::Connection::open(seeded.dir.path().join("orcnotes.db"))
            .unwrap()
            .execute(
                "UPDATE workspaces SET name = 'renamed' WHERE name = 'ws'",
                [],
            )
            .unwrap();

        let refused =
            commands::resolve_reference(&seeded.state, "orcnotes://ws/entry/e1", None).unwrap_err();

        let details = refused.details.unwrap_or_default();
        assert_eq!(
            (refused.code.as_str(), &details["machine"]),
            ("WORKSPACE_RENAMED", &json!("mac"))
        );
    }
}

// A reference naming a machine is answered by that machine's work, never by
// a rename of this machine's own (sync-service FR-027, review of #332).
mod given_this_machine_renamed_its_own_ws_to_mine {
    use super::*;

    /// This machine's `ws` renamed to `mine`, beside the Mac's copy.
    fn setup() -> (Seeded, PathBuf) {
        let seeded = with_a_copy_of_the_mac();
        rename_ws(seeded.dir.path(), "mine");
        let copy = orcnotes::copies::copy_dir(seeded.dir.path(), MAC);
        (seeded, copy)
    }

    #[test]
    fn when_the_macs_ws_was_renamed_too_then_its_reference_is_refused_with_the_macs_new_name() {
        let (seeded, copy) = setup();
        rename_ws(&copy, "renamed");

        let refused =
            commands::resolve_reference(&seeded.state, "orcnotes://mac@ws/entry/e1", None)
                .unwrap_err();

        let details = refused.details.unwrap_or_default();
        assert_eq!(
            (refused.code.as_str(), &details["now"]),
            ("WORKSPACE_RENAMED", &json!("renamed"))
        );
    }

    #[test]
    fn when_the_mac_has_both_ws_and_mine_then_its_reference_to_ws_routes_to_its_ws() {
        let (seeded, copy) = setup();
        Store::open(&copy)
            .unwrap()
            .write(|tx| {
                workspace::init(
                    tx,
                    &orcnotes_core::detect::Locator::Named("mine".to_owned()),
                    None,
                    &workspace::InitSource::Empty,
                )
            })
            .unwrap();

        let resolved =
            commands::resolve_reference(&seeded.state, "orcnotes://mac@ws/entry/e1", None)
                .map(|resolved| resolved["route"].clone())
                .map_err(|refused| refused.code);

        assert_eq!(resolved, Ok(json!(format!("/m/{MAC}/w/ws/entry/e1"))));
    }

    #[test]
    fn when_the_mac_has_no_ws_then_its_reference_is_refused_as_the_mac_not_having_it() {
        let (seeded, copy) = setup();
        rusqlite::Connection::open(copy.join("orcnotes.db"))
            .unwrap()
            .execute("UPDATE workspaces SET name = 'kept' WHERE name = 'ws'", [])
            .unwrap();

        let refused =
            commands::resolve_reference(&seeded.state, "orcnotes://mac@ws/entry/e1", None)
                .unwrap_err();

        let details = refused.details.unwrap_or_default();
        assert_eq!(
            (refused.code.as_str(), &details["machine"]),
            ("WORKSPACE_NOT_FOUND", &json!("mac"))
        );
    }

    #[test]
    fn when_a_reference_names_this_machine_and_ws_then_it_is_refused_with_this_machines_new_name() {
        let (seeded, _copy) = setup();

        let refused = commands::resolve_reference(&seeded.state, "orcnotes://pc@ws/entry/e1", None)
            .unwrap_err();

        let details = refused.details.unwrap_or_default();
        assert_eq!(
            (refused.code.as_str(), &details["now"]),
            ("WORKSPACE_RENAMED", &json!("mine"))
        );
    }
}

mod given_a_copy_of_the_mac_in_settings_workspaces {
    use super::*;

    // workspace-delete FR-018: another machine's row counts its sessions
    // and entries from that machine's copy, as this machine's rows do.
    #[test]
    fn when_the_macs_workspace_is_previewed_then_it_counts_its_entries() {
        let seeded = with_a_copy_of_the_mac();
        let preview = commands::workspace_delete_preview(&seeded.state, Some(MAC), "ws").unwrap();
        assert_eq!(preview["entries"], 3);
    }
}

mod given_e1_parked_on_e2_with_a_deadline_here_and_on_the_mac {
    use super::*;

    // e1, which waits on the human, is parked until 2099 or until e2
    // finishes, with a reason, and is due in 2099; the Mac's copy holds the
    // same.
    fn setup() -> Seeded {
        with_a_copy_of_the_mac_after(
            "UPDATE entries SET revisit_at = '2099-01-01T00:00:00.000Z',
                    wake_on_id = (SELECT id FROM entries WHERE number = 2),
                    park_reason = 'Until the build lands',
                    deadline_at = '2099-01-02T00:00:00.000Z'
              WHERE number = 1",
        )
    }

    /// The park and deadline fields of an entry's JSON, with whether it
    /// carries `waiting_since`.
    fn fields(entry: &Value) -> Value {
        json!({
            "waiting_since": entry["waiting_since"].is_string(),
            "deadline_at": entry["deadline_at"],
            "deadline_state": entry["deadline_state"],
            "parked": entry["parked"],
            "revisit_at": entry["revisit_at"],
            "wake_on": entry["wake_on"],
            "park_reason": entry["park_reason"],
        })
    }

    fn expected(waiting_since: bool) -> Value {
        json!({
            "waiting_since": waiting_since,
            "deadline_at": "2099-01-02T00:00:00.000Z",
            "deadline_state": "later",
            "parked": true,
            "revisit_at": "2099-01-01T00:00:00.000Z",
            "wake_on": {"entry": "e2", "title": "Build it", "finished": false},
            "park_reason": "Until the build lands",
        })
    }

    #[test]
    fn when_waiting_on_you_is_read_then_each_machines_e1_carries_its_wait_park_and_deadline() {
        let seeded = setup();

        let waiting = commands::waiting_on_you(&seeded.state).unwrap();

        let entries: Vec<Value> = waiting["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|group| fields(&group["entries"][0]))
            .collect();
        assert_eq!(entries, [expected(true), expected(true)]);
    }

    #[test]
    fn when_e1_is_read_on_each_machine_then_it_carries_its_park_and_deadline() {
        let seeded = setup();

        let entries: Vec<Value> = [None, Some(MAC)]
            .into_iter()
            .map(|machine| {
                let read = commands::entry(&seeded.state, machine, "ws", "e1").unwrap();
                fields(&read["entry"])
            })
            .collect();

        assert_eq!(entries, [expected(false), expected(false)]);
    }
}

// The app's reads give the time each unfinished entry's deadline turns near,
// its deadline less the workspace's own warning, so an open view can move it
// into near without a new read (review cycle 1 of wake-triggers-deadlines,
// BUG-002).
mod given_e1_due_in_2099_under_a_one_day_warning_here_and_on_the_mac {
    use super::*;

    fn setup() -> Seeded {
        with_a_copy_of_the_mac_after(
            "UPDATE entries SET deadline_at = '2099-01-02T00:00:00.000Z' WHERE number = 1;
             UPDATE workspaces SET deadline_warning_secs = 86400",
        )
    }

    #[test]
    fn when_waiting_on_you_is_read_then_each_machines_e1_turns_near_a_day_before_it() {
        let seeded = setup();

        let waiting = commands::waiting_on_you(&seeded.state).unwrap();

        let near: Vec<Value> = waiting["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|group| group["entries"][0]["deadline_near_at"].clone())
            .collect();
        assert_eq!(
            near,
            [
                json!("2099-01-01T00:00:00.000Z"),
                json!("2099-01-01T00:00:00.000Z")
            ]
        );
    }

    #[test]
    fn when_e1_is_read_on_each_machine_then_it_turns_near_a_day_before_it() {
        let seeded = setup();

        let near: Vec<Value> = [None, Some(MAC)]
            .into_iter()
            .map(|machine| {
                let read = commands::entry(&seeded.state, machine, "ws", "e1").unwrap();
                read["entry"]["deadline_near_at"].clone()
            })
            .collect();

        assert_eq!(
            near,
            [
                json!("2099-01-01T00:00:00.000Z"),
                json!("2099-01-01T00:00:00.000Z")
            ]
        );
    }
}
