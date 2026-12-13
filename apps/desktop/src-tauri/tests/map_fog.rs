//! Map fog items name their entry. Dismissed fog of a deleted entry shows
//! with its session's top-level fog and still names that entry.

mod support;

use orcnotes_core::types::Reason;
use orcnotes_core::{Store, entry, fog, session, workspace};
use orcnotes_desktop::commands::{self, ScopeArgs};
use serde_json::{Value, json};

/// The seeded workspace with fog f3 on e3 dismissed, then e3 dropped and
/// deleted.
fn with_deleted_entrys_fog() -> support::Seeded {
    let seeded = support::seeded();
    let mut store = Store::open(seeded.dir.path()).unwrap();
    store
        .write(|tx| {
            let ws = workspace::find_by_name(tx, "ws")?;
            let s1 = session::find(tx, &ws, "s1")?;
            fog::add(tx, &ws, &s1, "Still needed?", Some("e3"))?;
            fog::dismiss(tx, &ws, &s1, "f3", &Reason::new("answered", "reason")?)?;
            let dropped = Reason::new("folded into e2", "reason")?;
            entry::set_status_with(
                tx,
                &ws,
                &s1,
                "e3",
                "dropped",
                entry::ChangeNotes::reason(&dropped),
            )?;
            entry::delete(tx, &ws, &s1, "e3", &dropped)?;
            Ok(())
        })
        .unwrap();
    seeded
}

fn lane_fog(map: &Value) -> Vec<(String, Value)> {
    map["sessions"][0]["fog"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["id"].as_str().unwrap().to_owned(),
                item["entry"].clone(),
            )
        })
        .collect()
}

mod given_a_deleted_entrys_dismissed_fog {
    use super::*;

    mod when_the_session_map_is_read {
        use super::*;

        #[test]
        fn then_it_shows_with_the_sessions_fog_naming_its_entry() {
            let seeded = with_deleted_entrys_fog();
            let scope = ScopeArgs {
                session: Some("s1".to_owned()),
                entry: None,
            };
            let map = commands::map(&seeded.state, None, "ws", &scope).unwrap();
            assert_eq!(
                lane_fog(&map),
                [
                    ("f2".to_owned(), Value::Null),
                    ("f3".to_owned(), json!("e3"))
                ]
            );
        }
    }
}
