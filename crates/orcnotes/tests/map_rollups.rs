//! `orcnotes map` rolls up each parent's live descendants: in JSON as
//! `rollup: {waiting_on_human, open_fog, done, total}`, null for an entry
//! without children, and in text after the parent's title (spec FR-054,
//! AC-055).

mod support;

use serde_json::{Value, json};
use support::{Env, noted};

/// Session s1 holding the parent e1 in `work`/`doing` and its three
/// children: e2 waiting on the human (`question`/`asked`), e3 done, and e4
/// in `work`/`todo` holding the open fog item f1.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "parent",
        "--workflow",
        "work",
        "--status",
        "doing",
    ]);
    env.write(&[
        "entry",
        "add",
        "asked",
        "--workflow",
        "question",
        "--status",
        "asked",
        "--part-of",
        "e1",
        "--human-note",
        &noted("Please answer."),
    ]);
    env.write(&[
        "entry",
        "add",
        "finished",
        "--workflow",
        "work",
        "--status",
        "doing",
        "--part-of",
        "e1",
    ]);
    env.write(&["entry", "status", "e3", "done"]);
    env.write(&[
        "entry",
        "add",
        "fogged",
        "--workflow",
        "work",
        "--status",
        "todo",
        "--part-of",
        "e1",
    ]);
    env.write(&["fog", "add", "who reviews?", "--entry", "e4"]);
    env
}

mod given_a_parent_with_a_waiting_a_done_and_a_fogged_child {
    use super::*;

    fn rollup() -> Value {
        json!({"waiting_on_human": 1, "open_fog": 1, "done": 1, "total": 3})
    }

    mod when_the_workspace_map_is_printed_as_json {
        use super::*;

        fn act() -> Value {
            setup().json(&["map"])
        }

        #[test]
        fn then_the_parent_rolls_up_its_children() {
            let map = act();
            assert_eq!(node(&map["data"], "e1")["rollup"], rollup());
        }

        #[test]
        fn then_a_child_without_children_has_a_null_rollup() {
            let map = act();
            assert_eq!(node(&map["data"], "e4")["rollup"], Value::Null);
        }
    }

    #[test]
    fn when_the_session_map_is_printed_as_json_then_the_parent_rolls_up_its_children() {
        let env = setup();

        let map = env.json(&["--session", "s1", "map"]);

        assert_eq!(node(&map["data"], "e1")["rollup"], rollup());
    }

    #[test]
    fn when_the_entry_map_is_printed_as_json_then_the_parent_rolls_up_its_children() {
        let env = setup();

        let map = env.json(&["map", "--entry", "e1"]);

        assert_eq!(map["data"]["entry"]["rollup"], rollup());
    }

    #[test]
    fn when_the_map_is_printed_then_the_rollup_follows_the_parents_title() {
        let env = setup();

        let text = env.ok(&["map"]).stdout;

        assert!(
            text.contains("e1 [doing] parent  1 waiting on you · 1 fog · 1/3 done\n"),
            "{text}"
        );
    }

    #[test]
    fn when_the_map_is_printed_then_a_child_without_children_has_no_rollup() {
        let env = setup();

        let text = env.ok(&["map"]).stdout;

        assert!(text.contains("e4 [todo] fogged\n"), "{text}");
    }
}

/// The node of entry `id` anywhere in a map's JSON `data`.
fn node<'m>(data: &'m Value, id: &str) -> &'m Value {
    fn in_node<'m>(node: &'m Value, id: &str) -> Option<&'m Value> {
        if node["id"] == id {
            return Some(node);
        }
        node["children"]
            .as_array()?
            .iter()
            .find_map(|child| in_node(child, id))
    }
    data["entry"]
        .as_object()
        .map(|_| &data["entry"])
        .into_iter()
        .chain(
            data["sessions"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|session| session["entries"].as_array().into_iter().flatten()),
        )
        .find_map(|node| in_node(node, id))
        .unwrap_or_else(|| panic!("{id} isn't on the map: {data}"))
}
