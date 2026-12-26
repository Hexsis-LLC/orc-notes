//! A workspace linked across machines, as the app's views read it: every
//! machine's part in one list, each other machine's item marked and
//! read-only, and how old each other part is (sync-service FR-064, AC-058).

mod support;

use orcnotes_core::detect::Locator;
use orcnotes_core::entry::{self, NewEntry};
use orcnotes_core::sync::group::{self, Why};
use orcnotes_core::sync::operation::Ref;
use orcnotes_core::sync::settings::{Connection, Files, Machine, Service, Settings};
use orcnotes_core::types::{HumanNote, StatusGroup};
use orcnotes_core::workflow::{self, NewStatus};
use orcnotes_core::workspace::{self, InitSource};
use orcnotes_core::{Store, fog, log, session};
use orcnotes_desktop::commands::{self, FilterArgs, ScopeArgs, TargetArgs};
use orcnotes_desktop::error::CommandError;
use orcnotes_desktop::joined::Before;
use orcnotes_desktop::state::AppState;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::TempDir;

const PC: &str = "0193a1b2-0000-7000-8000-0000000000bb";
const MAC: &str = "0193a1b2-0000-7000-8000-0000000000aa";
const BOX: &str = "0193a1b2-0000-7000-8000-0000000000cc";

mod given_a_workspace_linked_on_two_machines {
    use super::*;

    fn setup() -> Shared {
        Shared::linked(&[MAC])
    }

    #[test]
    fn when_the_workspaces_are_read_then_the_workspace_has_one_card() {
        let shared = setup();
        let cards = rows(&commands::workspaces(&shared.state).unwrap(), "workspaces");
        let named: Vec<_> = cards.iter().filter(|card| card["name"] == "ws").collect();
        assert_eq!(named.len(), 1);
    }

    #[test]
    fn when_the_workspaces_are_read_then_its_card_names_both_machines() {
        let shared = setup();
        assert_eq!(names(&shared.card()["parts"], "machine"), ["pc", "mac"]);
    }

    #[test]
    fn when_the_workspaces_are_read_then_its_card_counts_every_machines_waiting_entries() {
        assert_eq!(setup().card()["waiting_on_human"], 2);
    }

    #[test]
    fn when_the_workspaces_are_read_then_its_card_marks_each_machines_open_session() {
        let shared = setup();
        assert_eq!(
            fields(&shared.card()["sessions"], &["name", "reference"]),
            [
                json!(["s1", "orcnotes://pc@ws/session/s1"]),
                json!(["s1", "orcnotes://mac@ws/session/s1"]),
            ]
        );
    }

    #[test]
    fn when_waiting_on_you_is_read_then_both_machines_entries_are_in_one_group() {
        let shared = setup();
        let groups = rows(
            &commands::waiting_on_you(&shared.state).unwrap(),
            "workspaces",
        );
        let of_ws: Vec<_> = groups.iter().filter(|g| g["workspace"] == "ws").collect();
        assert_eq!(
            of_ws
                .iter()
                .map(|group| sorted(references(&group["entries"])))
                .collect::<Vec<_>>(),
            [["orcnotes://mac@ws/entry/e1", "orcnotes://pc@ws/entry/e1"]]
        );
    }

    #[test]
    fn when_waiting_on_you_is_read_then_the_total_counts_both_machines_entries() {
        let waiting = commands::waiting_on_you(&setup().state).unwrap();
        assert_eq!(waiting["total"], 2);
    }

    #[test]
    fn when_the_workspace_is_read_then_it_lists_both_machines_sessions() {
        let shared = setup();
        let read = commands::workspace(&shared.state, None, "ws").unwrap();
        assert_eq!(
            references(&read["sessions"]),
            [
                "orcnotes://pc@ws/session/s1",
                "orcnotes://mac@ws/session/s1"
            ]
        );
    }

    mod when_its_entries_are_read {
        use super::*;

        fn act() -> (Shared, Value) {
            let shared = setup();
            let read = shared.entries(None, all());
            (shared, read)
        }

        #[test]
        fn then_the_same_short_id_is_listed_once_for_each_machine() {
            let (_shared, read) = act();
            let e1: Vec<Value> = rows(&read, "entries")
                .into_iter()
                .filter(|entry| entry["id"] == "e1")
                .collect();
            assert_eq!(
                sorted(references(&json!(e1))),
                ["orcnotes://mac@ws/entry/e1", "orcnotes://pc@ws/entry/e1"]
            );
        }

        #[test]
        fn then_only_the_other_machines_entries_are_read_only() {
            let (_shared, read) = act();
            for entry in rows(&read, "entries") {
                assert_eq!(entry["read_only"], entry["machine"]["name"] == "mac");
            }
        }

        #[test]
        fn then_the_most_recently_changed_entry_of_either_machine_comes_first() {
            let (_shared, read) = act();
            let times: Vec<String> = rows(&read, "entries")
                .iter()
                .map(|entry| text(entry, "updated_at"))
                .collect();
            let mut newest_first = times.clone();
            newest_first.sort_by(|a, b| b.cmp(a));
            assert_eq!(times, newest_first);
        }

        #[test]
        fn then_each_reference_opens_its_own_machines_entry() {
            let (shared, read) = act();
            for entry in rows(&read, "entries") {
                let opened =
                    commands::resolve_reference(&shared.state, &text(&entry, "reference"), None)
                        .unwrap();
                let machine = if entry["read_only"] == true {
                    format!("/m/{MAC}")
                } else {
                    String::new()
                };
                assert_eq!(
                    opened["route"],
                    format!("{machine}/w/ws/entry/{}", text(&entry, "id"))
                );
            }
        }

        #[test]
        fn then_fog_names_the_machine_it_is_on() {
            let (_shared, read) = act();
            assert_eq!(names(&read["fog"], "machine"), ["pc", "mac"]);
        }
    }

    #[test]
    fn when_its_entries_are_read_from_the_other_machines_part_then_they_are_the_same() {
        let shared = setup();
        assert_eq!(
            shared.entries(Some(MAC), all()),
            shared.entries(None, all())
        );
    }

    #[test]
    fn when_a_sessions_entries_are_read_then_they_are_only_that_machines() {
        let shared = setup();
        let read = shared.entries(
            Some(MAC),
            FilterArgs {
                session: Some("s1".to_owned()),
                ..all()
            },
        );
        assert!(
            rows(&read, "entries")
                .iter()
                .all(|entry| entry["machine"]["name"] == "mac")
        );
    }

    #[test]
    fn when_the_map_is_read_then_each_machines_session_is_a_lane() {
        let shared = setup();
        let read = commands::map(&shared.state, None, "ws", &ScopeArgs::default()).unwrap();
        assert_eq!(
            references(&read["sessions"]),
            [
                "orcnotes://pc@ws/session/s1",
                "orcnotes://mac@ws/session/s1"
            ]
        );
    }

    #[test]
    fn when_the_activity_is_read_then_it_holds_both_machines_changes() {
        let shared = setup();
        let read = commands::activity(&shared.state, None, "ws", None, None).unwrap();
        let mut machines = names(&read["items"], "machine");
        machines.sort();
        machines.dedup();
        assert_eq!(machines, ["mac", "pc"]);
    }

    #[test]
    fn when_a_reference_is_built_for_this_machines_entry_then_it_names_this_machine() {
        let shared = setup();
        let target = TargetArgs::Entry {
            workspace: "ws".to_owned(),
            entry: "e1".to_owned(),
        };
        let built = commands::build_reference(&shared.state, None, &target).unwrap();
        assert_eq!(built, json!({ "reference": "orcnotes://pc@ws/entry/e1" }));
    }

    #[test]
    fn when_the_other_machines_workspace_reference_is_opened_then_it_opens_the_shared_workspace() {
        let shared = setup();
        let opened = commands::resolve_reference(&shared.state, "orcnotes://mac@ws", None).unwrap();
        assert_eq!(opened["route"], "/w/ws");
    }

    #[test]
    fn when_the_workspaces_plain_reference_is_opened_then_no_notice_offers_the_other_machine() {
        let shared = setup();
        let opened = commands::resolve_reference(&shared.state, "orcnotes://ws", None).unwrap();
        assert_eq!(opened["notice"], Value::Null);
    }

    // Each machine has its own e1 in the one list, so a link in a note means
    // its own machine's (issue #325).
    #[test]
    fn when_a_link_in_the_other_machines_text_is_opened_then_it_opens_that_machines_entry() {
        let shared = setup();
        let opened =
            commands::resolve_reference(&shared.state, "orcnotes://ws/entry/e1", Some(MAC));
        assert_eq!(opened.unwrap()["route"], format!("/m/{MAC}/w/ws/entry/e1"));
    }

    mod when_the_workspace_is_deleted {
        use super::*;

        fn act() -> (Shared, Vec<(String, i64)>, CommandError) {
            let shared = setup();
            let before = shared.row_counts();
            let refused = commands::workspace_delete(&shared.state, "ws", "ws").unwrap_err();
            (shared, before, refused)
        }

        #[test]
        fn then_it_is_refused_as_linked() {
            let (_shared, _before, refused) = act();
            assert_eq!(refused.code, "WORKSPACE_LINKED");
        }

        #[test]
        fn then_the_refusal_says_how_to_unlink_it() {
            let (_shared, _before, refused) = act();
            assert!(
                refused
                    .message
                    .contains("orcnotes workspace unlink --reason")
            );
        }

        #[test]
        fn then_nothing_is_changed() {
            let (shared, before, _refused) = act();
            assert_eq!(shared.row_counts(), before);
        }
    }

    #[test]
    fn when_the_delete_is_previewed_then_it_is_refused_as_linked() {
        let shared = setup();
        let refused = commands::workspace_delete_preview(&shared.state, None, "ws").unwrap_err();
        assert_eq!(refused.code, "WORKSPACE_LINKED");
    }
}

mod given_another_machine_has_a_status_this_one_lacks {
    use super::*;

    fn setup() -> Shared {
        Shared::linked(&[MAC])
    }

    #[test]
    fn when_the_entries_are_read_then_the_other_machines_entry_keeps_its_own_status() {
        let shared = setup();
        let read = shared.entries(None, all());
        let parked: Vec<Value> = rows(&read, "entries")
            .into_iter()
            .filter(|entry| entry["status"] == "parked")
            .collect();
        assert_eq!(references(&json!(parked)), ["orcnotes://mac@ws/entry/e2"]);
    }

    #[test]
    fn when_the_entries_are_filtered_by_it_then_only_that_machines_are_listed() {
        let shared = setup();
        let read = shared.entries(None, in_status("parked"));
        assert_eq!(references(&read["entries"]), ["orcnotes://mac@ws/entry/e2"]);
    }

    #[test]
    fn when_the_entries_are_filtered_by_a_status_no_machine_has_then_it_is_refused() {
        let shared = setup();
        let filter = in_status("nowhere");
        let refused = commands::entries(&shared.state, None, "ws", &filter).unwrap_err();
        assert_eq!(refused.code, "STATUS_NOT_FOUND");
    }

    #[test]
    fn when_the_workspace_is_read_then_the_workflow_has_the_status_once() {
        let shared = setup();
        let read = commands::workspace(&shared.state, None, "ws").unwrap();
        let parked = rows(&read, "workflows")
            .iter()
            .filter(|workflow| workflow["name"] == "work")
            .flat_map(|workflow| rows(workflow, "statuses"))
            .filter(|status| status["name"] == "parked")
            .count();
        assert_eq!(parked, 1);
    }
}

mod given_the_other_machines_copy_stopped_a_day_ago {
    use super::*;

    const AS_OF: &str = "2026-12-24T09:00:00.000Z";

    fn setup() -> Shared {
        let shared = Shared::linked(&[MAC]);
        let copy = Store::open(&orcnotes::copies::copy_dir(shared.dir.path(), MAC)).unwrap();
        let stop = json!({ "machine": MAC, "seq": 41, "why": "an unknown kind" }).to_string();
        for (key, value) in [("copy_as_of", AS_OF), ("copy_stopped", &stop)] {
            copy.connection()
                .execute(
                    "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
                    [key, value],
                )
                .unwrap();
        }
        shared
    }

    #[test]
    fn when_the_workspace_is_read_then_its_part_says_how_old_it_is() {
        let shared = setup();
        let read = commands::workspace(&shared.state, None, "ws").unwrap();
        assert_eq!(read["parts"][1]["as_of"], AS_OF);
    }

    #[test]
    fn when_the_workspace_is_read_then_its_part_says_why_it_stopped() {
        let shared = setup();
        let read = commands::workspace(&shared.state, None, "ws").unwrap();
        assert_eq!(read["parts"][1]["stopped"]["why"], "an unknown kind");
    }

    #[test]
    fn when_the_entries_are_read_then_its_entries_are_still_listed() {
        let shared = setup();
        let machines = names(&shared.entries(None, all())["entries"], "machine");
        assert!(machines.contains(&"mac".to_owned()));
    }
}

mod given_a_workspace_linked_on_three_machines {
    use super::*;

    fn setup() -> Shared {
        Shared::linked(&[MAC, BOX])
    }

    #[test]
    fn when_the_workspace_is_read_then_its_parts_are_this_machine_then_the_others_by_name() {
        let shared = setup();
        let read = commands::workspace(&shared.state, None, "ws").unwrap();
        assert_eq!(names(&read["parts"], "machine"), ["pc", "box", "mac"]);
    }

    #[test]
    fn when_the_entries_are_read_then_every_machines_first_entry_is_listed() {
        let shared = setup();
        let read = shared.entries(None, all());
        let references = references(&read["entries"]);
        for machine in ["pc", "box", "mac"] {
            assert!(references.contains(&format!("orcnotes://{machine}@ws/entry/e1")));
        }
    }

    #[test]
    fn when_the_activity_is_read_a_page_at_a_time_then_every_change_is_shown_once() {
        let shared = Shared::linked_after(&[MAC, BOX], |store, _| {
            for n in 0..40 {
                write_log(store, &format!("Line {n}"));
                write_entry(store, &format!("Entry {n}"), "todo");
            }
        });
        let mut shown = Vec::new();
        let mut before: Option<Before> = None;
        loop {
            let page =
                commands::activity(&shared.state, None, "ws", None, before.as_ref()).unwrap();
            shown.extend(references(&page["items"]));
            if page["next_before"].is_null() {
                break;
            }
            before = Some(serde_json::from_value(page["next_before"].clone()).unwrap());
        }
        let mut once = shown.clone();
        once.sort();
        once.dedup();
        // Three machines, each with its two seeded entries and 40 more.
        assert_eq!((shown.len(), once.len()), (3 * 42, 3 * 42));
    }
}

mod given_a_part_that_has_not_arrived {
    use super::*;

    #[test]
    fn when_the_workspace_is_read_then_it_says_one_more_part_is_not_here_yet() {
        let shared = Shared::linked(&[MAC]);
        std::fs::remove_dir_all(orcnotes::copies::copy_dir(shared.dir.path(), MAC)).unwrap();
        let read = commands::workspace(&shared.state, None, "ws").unwrap();
        assert_eq!(read["not_here_yet"], 1);
    }
}

mod given_a_duplicate_merged_into_another_machines_entry {
    use super::*;

    const KEPT: &str = "orcnotes://pc@ws/entry/e2";
    const DUPLICATE: &str = "orcnotes://mac@ws/entry/e2";

    fn setup() -> Shared {
        let shared = Shared::linked(&[MAC]);
        shared.merge(MAC, "e2", "e2");
        shared
    }

    #[test]
    fn when_the_entries_are_read_then_only_the_kept_one_is_listed() {
        let listed = references(&setup().entries(None, all())["entries"]);
        assert!(listed.contains(&KEPT.to_owned()) && !listed.contains(&DUPLICATE.to_owned()));
    }

    #[test]
    fn when_the_entries_are_read_then_the_kept_one_names_what_was_merged_into_it() {
        let shared = setup();
        let listed = rows(&shared.entries(None, all()), "entries");
        let kept = listed.iter().find(|e| e["reference"] == KEPT).unwrap();
        assert_eq!(references(&kept["merged"]), [DUPLICATE]);
    }

    #[test]
    fn when_the_map_is_read_then_the_duplicate_has_no_card() {
        let shared = setup();
        let read = commands::map(&shared.state, None, "ws", &ScopeArgs::default()).unwrap();
        let lanes = rows(&read, "sessions");
        let mac = lanes
            .iter()
            .find(|l| l["machine"]["name"] == "mac")
            .unwrap();
        assert_eq!(ids(&mac["entries"]), ["e1"]);
    }

    #[test]
    fn when_the_duplicate_is_opened_then_it_leads_to_the_kept_entry() {
        let shared = setup();
        let read = commands::entry(&shared.state, Some(MAC), "ws", "e2").unwrap();
        assert_eq!(read["entry"]["merged_into"]["reference"], KEPT);
    }

    #[test]
    fn when_the_duplicate_changes_on_its_machine_then_it_is_listed_as_changed_since() {
        let shared = setup();
        shared.change(MAC, "e2");
        let listed = rows(&shared.entries(None, all()), "entries");
        let again = listed.iter().find(|e| e["reference"] == DUPLICATE).unwrap();
        assert_eq!(again["merged_into"]["changed_since"], true);
    }
}

mod given_a_question_merged_into_another_machines {
    use super::*;

    fn setup() -> Shared {
        let shared = Shared::linked(&[MAC]);
        shared.merge(MAC, "e1", "e1");
        shared
    }

    #[test]
    fn when_waiting_on_you_is_read_then_it_waits_once() {
        let read = commands::waiting_on_you(&setup().state).unwrap();
        assert_eq!(read["total"], 1);
    }

    #[test]
    fn when_the_workspaces_are_read_then_the_card_counts_it_once() {
        assert_eq!(setup().card()["waiting_on_human"], 1);
    }
}

mod given_a_duplicate_with_an_entry_inside_it {
    use super::*;

    #[test]
    fn when_the_map_is_read_then_what_is_inside_takes_its_place() {
        let shared = Shared::linked_after(&[MAC], |store, _| write_child(store, "e2"));
        shared.merge(MAC, "e2", "e2");
        let read = commands::map(&shared.state, None, "ws", &ScopeArgs::default()).unwrap();
        let lanes = rows(&read, "sessions");
        let mac = lanes
            .iter()
            .find(|l| l["machine"]["name"] == "mac")
            .unwrap();
        assert_eq!(ids(&mac["entries"]), ["e1", "e3"]);
    }
}

mod given_an_entry_blocked_by_a_duplicate_that_was_merged {
    use super::*;

    /// The mac's e3, blocked by its e2, which is merged into the PC's.
    fn setup() -> Shared {
        let shared = Shared::linked_after(&[MAC], |store, _| write_blocked(store, "e2"));
        shared.merge(MAC, "e2", "e2");
        shared
    }

    /// What blocks e3 on the mac's lane of the map.
    fn blockers(shared: &Shared) -> Value {
        let read = commands::map(&shared.state, None, "ws", &ScopeArgs::default()).unwrap();
        let lanes = rows(&read, "sessions");
        let mac = lanes
            .iter()
            .find(|l| l["machine"]["name"] == "mac")
            .unwrap();
        let cards = rows(mac, "entries");
        let blocked = cards.iter().find(|card| card["id"] == "e3").unwrap();
        blocked["blocked_by"].clone()
    }

    #[test]
    fn when_the_map_is_read_then_it_is_still_blocked() {
        assert_eq!(blockers(&setup()), json!(["e2"]));
    }

    #[test]
    fn when_the_duplicate_is_finished_then_nothing_blocks_it_on_the_map() {
        let shared = setup();
        shared.finish(MAC, "e2");
        assert_eq!(blockers(&shared), json!([]));
    }
}

/// Only the mac's part says that it's linked with the PC's.
mod given_the_copy_that_may_hold_the_link_cannot_be_read {
    use super::*;

    fn setup() -> Shared {
        let shared = Shared::apart(&[MAC]);
        shared.damage(MAC);
        shared
    }

    #[test]
    fn when_a_shared_workspace_is_deleted_then_it_is_refused_naming_the_machine() {
        let shared = setup();
        shared.record_shared();
        let refused = commands::workspace_delete(&shared.state, "ws", "ws").unwrap_err();
        assert!(
            refused.code == "DATABASE_BUSY"
                && refused
                    .message
                    .contains("mac's copy here can't be read now"),
            "{refused:?}"
        );
    }

    #[test]
    fn when_its_delete_is_previewed_then_it_is_refused() {
        let shared = setup();
        shared.record_shared();
        let refused = commands::workspace_delete_preview(&shared.state, None, "ws").unwrap_err();
        assert_eq!(refused.code, "DATABASE_BUSY");
    }

    #[test]
    fn when_a_workspace_that_was_never_shared_is_deleted_then_it_is_gone() {
        let shared = setup();
        commands::workspace_delete(&shared.state, "ws", "ws").unwrap();
        let gone = commands::workspace(&shared.state, None, "ws").unwrap_err();
        assert_eq!(gone.code, "WORKSPACE_DELETED");
    }
}

#[test]
fn given_a_shared_workspace_on_the_only_machine_when_it_is_deleted_then_it_is_gone() {
    let shared = Shared::apart(&[]);
    shared.record_shared();
    commands::workspace_delete(&shared.state, "ws", "ws").unwrap();
    let gone = commands::workspace(&shared.state, None, "ws").unwrap_err();
    assert_eq!(gone.code, "WORKSPACE_DELETED");
}

mod given_a_linked_machine_whose_copy_cannot_be_read {
    use super::*;

    /// The Mac's copy opens but lacks what every read needs; the box's is
    /// whole.
    fn setup() -> Shared {
        let shared = Shared::linked(&[MAC, BOX]);
        shared
            .copy_of(MAC)
            .execute_batch("PRAGMA foreign_keys = OFF; DROP TABLE statuses")
            .unwrap();
        shared
    }

    #[test]
    fn when_the_workspaces_are_read_then_the_card_counts_the_other_parts_waiting_entries() {
        assert_eq!(setup().card()["waiting_on_human"], 2);
    }

    #[test]
    fn when_waiting_on_you_is_read_then_it_holds_the_other_parts_entries() {
        let read = commands::waiting_on_you(&setup().state).unwrap();
        let groups = rows(&read, "workspaces");
        assert_eq!(
            sorted(names(&groups[0]["entries"], "machine")),
            ["box", "pc"]
        );
    }

    #[test]
    fn when_the_entries_are_read_then_they_are_the_other_parts() {
        let read = setup().entries(None, all());
        let mut machines = sorted(names(&read["entries"], "machine"));
        machines.dedup();
        assert_eq!(machines, ["box", "pc"]);
    }

    #[test]
    fn when_a_reference_is_opened_then_it_opens() {
        let shared = setup();
        let opened = commands::resolve_reference(&shared.state, "orcnotes://box@ws/entry/e1", None);
        assert_eq!(opened.unwrap()["route"], format!("/m/{BOX}/w/ws/entry/e1"));
    }
}

mod given_two_machines_with_workspaces_that_are_not_linked {
    use super::*;

    fn setup() -> Shared {
        Shared::apart(&[MAC])
    }

    #[test]
    fn when_the_workspaces_are_read_then_each_machine_keeps_its_own_card() {
        let shared = setup();
        let read = commands::workspaces(&shared.state).unwrap();
        assert_eq!(sorted(names(&read["workspaces"], "machine")), ["mac", "pc"]);
    }

    #[test]
    fn when_the_entries_are_read_then_they_are_this_machines_without_a_mark() {
        let shared = setup();
        let read = shared.entries(None, all());
        let marks: Vec<Option<Value>> = rows(&read, "entries")
            .iter()
            .map(|entry| entry.get("machine").cloned())
            .collect();
        assert_eq!(marks, [None, None]);
    }

    #[test]
    fn when_the_workspace_is_read_then_it_has_no_parts() {
        let shared = setup();
        let read = commands::workspace(&shared.state, None, "ws").unwrap();
        assert_eq!(read.get("parts"), None);
    }

    #[test]
    fn when_the_workspace_is_deleted_then_it_is_gone() {
        let shared = setup();
        commands::workspace_delete(&shared.state, "ws", "ws").unwrap();
        let gone = commands::workspace(&shared.state, None, "ws").unwrap_err();
        assert_eq!(gone.code, "WORKSPACE_DELETED");
    }
}

/// The PC's data folder, connected beside other machines, with a read-only
/// copy of each. Every machine has a workspace `ws` with a session `s1`,
/// holding e1, a question waiting on the person, and e2, work: in `todo`
/// on the PC, and in `parked`, a status only they have, on the others.
struct Shared {
    dir: TempDir,
    _home: TempDir,
    state: AppState,
}

impl Shared {
    /// The PC's `ws` linked to each of `others`' own.
    fn linked(others: &[&str]) -> Shared {
        Shared::linked_after(others, |_, _| {})
    }

    /// As [`Shared::linked`], once `more` has written to each machine's
    /// database, given its name.
    fn linked_after(others: &[&str], more: impl Fn(&mut Store, &str)) -> Shared {
        let (shared, gids) = Shared::build(others, more);
        let mut own = Store::open(shared.dir.path()).unwrap();
        own.write(|tx| {
            let gid = workspace::gid(tx, &workspace::find_by_name(tx, "ws")?)?.unwrap();
            let mut membership = group::read(tx, &gid)?;
            let why = Why {
                reason: "One project.",
                user_said: None,
                written_at: "2026-12-25T00:00:00Z",
            };
            let others: Vec<_> = gids.iter().map(|gid| (gid.clone(), "ws".into())).collect();
            membership.link(&others, why);
            group::write(tx, &gid, &membership)
        })
        .unwrap();
        shared
    }

    /// The same machines, with nothing linked.
    fn apart(others: &[&str]) -> Shared {
        Shared::build(others, |_, _| {}).0
    }

    /// The machines, and the global ID of each other machine's `ws`.
    fn build(others: &[&str], more: impl Fn(&mut Store, &str)) -> (Shared, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let folders: Vec<TempDir> = others
            .iter()
            .map(|_| tempfile::tempdir().unwrap())
            .collect();
        let mut paths: Vec<(PathBuf, &str)> = vec![(dir.path().to_owned(), PC)];
        for (folder, id) in folders.iter().zip(others) {
            paths.push((folder.path().to_owned(), id));
        }
        for (path, id) in &paths {
            begin(&mut Store::open(path).unwrap(), name_of(id));
        }
        // Each machine writes in turn, so no machine's entries are all newer
        // than another's.
        std::thread::sleep(Duration::from_millis(3));
        for (path, id) in &paths {
            let store = &mut Store::open(path).unwrap();
            let status = if *id == PC { "todo" } else { "parked" };
            write_entry(store, &format!("Build on {}", name_of(id)), status);
            more(store, name_of(id));
        }
        let gids = folders
            .iter()
            .zip(others)
            .map(|(folder, id)| copied(folder.path(), dir.path(), id))
            .collect();
        connect(dir.path(), others);
        let (state, home) = support::state(dir.path());
        let shared = Shared {
            dir,
            _home: home,
            state,
        };
        (shared, gids)
    }

    fn card(&self) -> Value {
        let read = commands::workspaces(&self.state).unwrap();
        rows(&read, "workspaces")
            .into_iter()
            .find(|card| card["name"] == "ws")
            .unwrap()
    }

    fn entries(&self, machine: Option<&str>, filter: FilterArgs) -> Value {
        commands::entries(&self.state, machine, "ws", &filter).unwrap()
    }

    /// The copy of `machine`'s database.
    fn copy_of(&self, machine: &str) -> rusqlite::Connection {
        let dir = orcnotes::copies::copy_dir(self.dir.path(), machine);
        rusqlite::Connection::open(dir.join("orcnotes.db")).unwrap()
    }

    /// Merges `machine`'s entry `duplicate` into the PC's `into`.
    fn merge(&self, machine: &str, duplicate: &str, into: &str) {
        let theirs = marked_ref(&self.copy_of(machine), duplicate);
        let mut own = Store::open(self.dir.path()).unwrap();
        own.write(|tx| {
            let (into, _) = marked_ref(tx, into);
            let gid = workspace::gid(tx, &workspace::find_by_name(tx, "ws")?)?.unwrap();
            let mut membership = group::read(tx, &gid)?;
            membership.merge(group::Mark {
                entry: theirs.0.clone(),
                into,
                version: theirs.1,
                adopted: false,
                reason: "The same work.".to_owned(),
                written_at: "2026-12-25T00:00:00Z".to_owned(),
                undone: None,
            });
            group::write(tx, &gid, &membership)
        })
        .unwrap();
    }

    /// Finishes `machine`'s entry `id`, as its copy shows once it syncs.
    fn finish(&self, machine: &str, id: &str) {
        let number = id.trim_start_matches('e');
        self.copy_of(machine)
            .execute(
                "UPDATE entries SET version = version + 1, status_id =
                    (SELECT st.id FROM statuses st JOIN statuses now ON now.id = entries.status_id
                      WHERE st.workflow_id = now.workflow_id AND st.status_group = 'done' LIMIT 1)
                  WHERE number = ?1",
                [number],
            )
            .unwrap();
    }

    /// Damages the copy of `machine`'s database.
    fn damage(&self, machine: &str) {
        let dir = orcnotes::copies::copy_dir(self.dir.path(), machine);
        std::fs::write(dir.join("orcnotes.db"), "not a database").unwrap();
    }

    /// Records that the PC's `ws` was shared with the service.
    fn record_shared(&self) {
        Store::open(self.dir.path())
            .unwrap()
            .connection()
            .execute(
                "INSERT INTO sync_state (key, value)
                 SELECT 'shared:service:' || gid, '1' FROM workspaces WHERE name = 'ws'",
                [],
            )
            .unwrap();
    }

    /// Changes `machine`'s entry `id`, as its copy shows once it syncs.
    fn change(&self, machine: &str, id: &str) {
        let number = id.trim_start_matches('e');
        self.copy_of(machine)
            .execute(
                "UPDATE entries SET version = version + 1 WHERE number = ?1",
                [number],
            )
            .unwrap();
    }

    /// How many rows each table of this machine's database holds.
    fn row_counts(&self) -> Vec<(String, i64)> {
        let conn = rusqlite::Connection::open(self.dir.path().join("orcnotes.db")).unwrap();
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        tables
            .into_iter()
            .map(|table| {
                let count = conn
                    .query_row(&format!("SELECT COUNT(*) FROM \"{table}\""), [], |row| {
                        row.get(0)
                    })
                    .unwrap();
                (table, count)
            })
            .collect()
    }
}

fn name_of(id: &str) -> &'static str {
    match id {
        PC => "pc",
        MAC => "mac",
        _ => "box",
    }
}

/// Gives the machine `name` its workspace, session, fog, and e1; and, on
/// any but the PC, the status `parked`.
fn begin(store: &mut Store, name: &str) {
    store
        .write(|tx| {
            let ws = workspace::init(
                tx,
                &Locator::Named("ws".to_owned()),
                None,
                &InitSource::Baseline,
            )?;
            let s1 = session::start(tx, &ws, "s1", "claude-code")?;
            if name != "pc" {
                let parked = NewStatus {
                    name: "parked",
                    group: Some(StatusGroup::Waiting),
                    needs_human: false,
                    requires_reason: false,
                    check_within: None,
                    after: None,
                };
                workflow::add_status(tx, &ws, &s1, "work", parked)?;
            }
            let question = NewEntry {
                title: format!("Pick a design on {name}"),
                workflow: "question".to_owned(),
                status: "asked".to_owned(),
                human_note: Some(HumanNote::new(support::FIRST_NOTE)?),
                next_step: Some(support::next_step()),
                ..Default::default()
            };
            entry::add(tx, &ws, &s1, &question)?;
            fog::add(tx, &ws, &s1, "Does it scale?", None)
        })
        .unwrap();
}

fn write_entry(store: &mut Store, title: &str, status: &str) {
    store
        .write(|tx| {
            let ws = workspace::find_by_name(tx, "ws")?;
            let s1 = session::acting(tx, &ws, "s1")?;
            let new = NewEntry {
                title: title.to_owned(),
                workflow: "work".to_owned(),
                status: status.to_owned(),
                next_step: Some(support::next_step()),
                ..Default::default()
            };
            entry::add(tx, &ws, &s1, &new)
        })
        .unwrap();
}

/// Writes an entry inside `parent`.
fn write_child(store: &mut Store, parent: &str) {
    let inside = NewEntry {
        parent: Some(parent.to_owned()),
        ..Default::default()
    };
    write_more(store, inside);
}

/// Writes an entry blocked by `blocker`.
fn write_blocked(store: &mut Store, blocker: &str) {
    let blocked = NewEntry {
        blocked_by: vec![blocker.to_owned()],
        ..Default::default()
    };
    write_more(store, blocked);
}

fn write_more(store: &mut Store, linked: NewEntry) {
    store
        .write(|tx| {
            let ws = workspace::find_by_name(tx, "ws")?;
            let s1 = session::acting(tx, &ws, "s1")?;
            let new = NewEntry {
                title: "A part of it".to_owned(),
                workflow: "work".to_owned(),
                status: "todo".to_owned(),
                next_step: Some(support::next_step()),
                ..linked
            };
            entry::add(tx, &ws, &s1, &new)
        })
        .unwrap();
}

/// How a merge names the entry `id` of `conn`'s database, and its version.
fn marked_ref(conn: &rusqlite::Connection, id: &str) -> (Ref, i64) {
    conn.query_row(
        "SELECT gid, 'e' || number, version FROM entries WHERE number = ?1",
        [id.trim_start_matches('e')],
        |row| {
            let named = Ref {
                gid: row.get(0)?,
                was: row.get(1)?,
            };
            Ok((named, row.get(2)?))
        },
    )
    .unwrap()
}

fn write_log(store: &mut Store, line: &str) {
    store
        .write(|tx| {
            let ws = workspace::find_by_name(tx, "ws")?;
            let s1 = session::acting(tx, &ws, "s1")?;
            log::add(tx, &ws, &s1, line, &[])
        })
        .unwrap();
}

/// Puts a copy of the machine `id`'s database, from its folder `from`, in
/// the PC's data folder `to`, and gives its workspace's global ID.
fn copied(from: &Path, to: &Path, id: &str) -> String {
    let copy = orcnotes::copies::copy_dir(to, id);
    std::fs::create_dir_all(&copy).unwrap();
    let mut store = Store::open(from).unwrap();
    store
        .connection()
        .execute(
            "VACUUM INTO ?1",
            [copy.join("orcnotes.db").to_string_lossy().into_owned()],
        )
        .unwrap();
    store
        .read(|tx| workspace::gid(tx, &workspace::find_by_name(tx, "ws")?))
        .unwrap()
        .unwrap()
}

/// Connects the PC's data folder `dir` beside `others`.
fn connect(dir: &Path, others: &[&str]) {
    let machine = |id: &str, slot| Machine {
        id: id.to_owned(),
        name: name_of(id).to_owned(),
        slot,
        version: None,
    };
    let mut machines = vec![machine(PC, 1)];
    machines.extend(others.iter().zip(2..).map(|(id, slot)| machine(id, slot)));
    Files::in_dir(dir)
        .write(&Settings {
            connection: Some(Connection {
                service: Service {
                    url: "https://sync.example".to_owned(),
                    id: "service".to_owned(),
                },
                machine: machine(PC, 1),
                machines,
                connected_at: "2026-12-04T10:00:00.000Z".to_owned(),
                removed_at: None,
                machines_seq: None,
                drops_replaced: None,
            }),
            last_disconnect: None,
        })
        .unwrap();
}

fn all() -> FilterArgs {
    FilterArgs {
        all: Some(true),
        ..FilterArgs::default()
    }
}

fn in_status(status: &str) -> FilterArgs {
    FilterArgs {
        status: Some(status.to_owned()),
        ..FilterArgs::default()
    }
}

fn rows(value: &Value, field: &str) -> Vec<Value> {
    value[field].as_array().unwrap().clone()
}

fn text(item: &Value, field: &str) -> String {
    item[field].as_str().unwrap().to_owned()
}

fn ids(items: &Value) -> Vec<String> {
    let items = items.as_array().unwrap();
    items.iter().map(|item| text(item, "id")).collect()
}

fn references(items: &Value) -> Vec<String> {
    let items = items.as_array().unwrap();
    items.iter().map(|item| text(item, "reference")).collect()
}

/// The name of each item's machine, or of another field that has one.
fn names(items: &Value, field: &str) -> Vec<String> {
    let items = items.as_array().unwrap();
    items
        .iter()
        .map(|item| text(&item[field], "name"))
        .collect()
}

fn fields(items: &Value, fields: &[&str]) -> Vec<Value> {
    let items = items.as_array().unwrap();
    items
        .iter()
        .map(|item| json!(fields.iter().map(|field| &item[field]).collect::<Vec<_>>()))
        .collect()
}

fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort();
    names
}
