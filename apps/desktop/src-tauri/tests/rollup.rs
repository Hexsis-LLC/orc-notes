//! The roll-up of what's inside an entry (FR-040) in the commands the map
//! and the list read: each entry carries what's inside it, at any depth.

mod support;

use orcnotes_core::entry::{self, NewEntry};
use orcnotes_core::types::HumanNote;
use orcnotes_core::{Store, session, workspace};
use orcnotes_desktop::commands::{self, FilterArgs, ScopeArgs};
use serde_json::{Value, json};

/// The seeded workspace, with e4, asked of the human, inside e3, which is
/// inside e2: e2 has a waiting entry two levels down.
fn with_deep_ask() -> support::Seeded {
    let seeded = support::seeded();
    let mut store = Store::open(seeded.dir.path()).unwrap();
    store
        .write(|tx| {
            let ws = workspace::find_by_name(tx, "ws")?;
            let s1 = session::find(tx, &ws, "s1")?;
            entry::add(
                tx,
                &ws,
                &s1,
                &NewEntry {
                    title: "Pick a font".to_owned(),
                    workflow: "question".to_owned(),
                    status: "asked".to_owned(),
                    parent: Some("e3".to_owned()),
                    human_note: Some(HumanNote::new(support::FIRST_NOTE)?),
                    next_step: Some(support::next_step()),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    seeded
}

/// Entry `id`'s node in the workspace map's JSON, at any depth.
fn node<'a>(value: &'a Value, id: &str) -> Option<&'a Value> {
    if value.get("id").and_then(Value::as_str) == Some(id) && value.get("status").is_some() {
        return Some(value);
    }
    match value {
        Value::Array(items) => items.iter().find_map(|item| node(item, id)),
        Value::Object(map) => map.values().find_map(|item| node(item, id)),
        _ => None,
    }
}

mod given_e4_waiting_two_levels_inside_e2 {
    use super::*;

    mod when_the_workspace_map_is_read {
        use super::*;

        #[test]
        fn then_e2s_card_rolls_up_e4_as_waiting_with_its_progress_and_fog() {
            let seeded = with_deep_ask();
            let map = commands::map(&seeded.state, None, "ws", &ScopeArgs::default()).unwrap();
            assert_eq!(
                node(&map, "e2").unwrap()["rollup"],
                json!({
                    "waiting": [{"id": "e4", "title": "Pick a font", "parent": "e3"}],
                    "done": 0,
                    "total": 2,
                    "open_fog": 0,
                    "blocked": 0
                })
            );
        }

        #[test]
        fn then_an_entry_with_nothing_inside_has_no_roll_up() {
            let seeded = with_deep_ask();
            let map = commands::map(&seeded.state, None, "ws", &ScopeArgs::default()).unwrap();
            assert_eq!(node(&map, "e1").unwrap()["rollup"], Value::Null);
        }
    }

    mod when_the_list_is_read {
        use super::*;

        #[test]
        fn then_e2s_row_and_e3s_row_each_name_e4() {
            let seeded = with_deep_ask();
            let listed =
                commands::entries(&seeded.state, None, "ws", &FilterArgs::default()).unwrap();
            let waiting = |id: &str| {
                listed["entries"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|e| e["id"] == id)
                    .unwrap()["rollup"]["waiting"][0]["id"]
                    .clone()
            };
            assert_eq!((waiting("e2"), waiting("e3")), (json!("e4"), json!("e4")));
        }
    }
}
