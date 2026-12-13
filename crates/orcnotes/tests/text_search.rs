//! `entry list --text` searches an entry's title, body, next step, checklist
//! items, and the log lines naming it, never its human note; a `#<n>` also
//! matches `<n>` standing as a whole number; each listed entry says where it
//! matched; and the finished entries that match too are counted
//! (agent-friction FR-013 to FR-016, AC-010).

mod support;

use serde_json::Value;
use support::{Env, noted};

/// AC-010's workspace: e1 unfinished with `pull/212` in its body, e2
/// unfinished whose only mention is a log line naming it that says `merged
/// #213`, and e3 finished with `#212` in its title.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Ship the parser",
        "--workflow",
        "work",
        "--status",
        "doing",
        "--body",
        "Opened as pull/212.",
    ]);
    env.write(&[
        "entry",
        "add",
        "Ship the docs",
        "--workflow",
        "work",
        "--status",
        "doing",
    ]);
    env.write(&["log", "add", "Docs merged #213.", "--entry", "e2"]);
    env.write(&[
        "entry",
        "add",
        "Fix #212",
        "--workflow",
        "work",
        "--status",
        "doing",
    ]);
    env.write(&["entry", "status", "e3", "done"]);
    env
}

fn list(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["entry", "list"];
    all.extend_from_slice(args);
    env.json(&all)["data"].clone()
}

/// The IDs of the listed entries, in order.
fn ids(data: &Value) -> Vec<String> {
    data["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_str().unwrap().to_owned())
        .collect()
}

/// The sorted IDs of the listed entries.
fn sorted_ids(data: &Value) -> Vec<String> {
    let mut ids = ids(data);
    ids.sort();
    ids
}

/// The listed entry `id`'s `matched_in`.
fn matched_in(data: &Value, id: &str) -> Value {
    data["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == id)
        .unwrap()["matched_in"]
        .clone()
}

fn text(env: &Env, args: &[&str]) -> String {
    let mut all = vec!["entry", "list"];
    all.extend_from_slice(args);
    env.ok(&all).stdout
}

mod given_ac_010s_entries {
    use super::*;

    #[test]
    fn when_the_text_is_hash_212_then_it_lists_the_entry_whose_body_says_pull_212() {
        let env = setup();

        let data = list(&env, &["--text", "#212"]);

        assert_eq!(ids(&data), ["e1"]);
    }

    #[test]
    fn when_the_text_is_hash_212_then_the_entry_matched_in_its_body() {
        let env = setup();

        let data = list(&env, &["--text", "#212"]);

        assert_eq!(matched_in(&data, "e1"), serde_json::json!(["body"]));
    }

    #[test]
    fn when_the_text_is_hash_212_then_its_json_counts_one_finished_match() {
        let env = setup();

        let data = list(&env, &["--text", "#212"]);

        assert_eq!(data["finished_matches"], 1);
    }

    #[test]
    fn when_the_text_is_hash_212_then_its_text_says_where_the_entry_matched() {
        let env = setup();

        let out = text(&env, &["--text", "#212"]);

        assert!(out.contains("\n  matched in: body"), "{out}");
    }

    #[test]
    fn when_the_text_is_hash_212_then_its_text_says_one_finished_entry_also_matches() {
        let env = setup();

        let out = text(&env, &["--text", "#212"]);

        assert!(
            out.contains("1 finished entry also matches; add --all to list it."),
            "{out}"
        );
    }

    #[test]
    fn when_the_text_is_hash_213_then_it_lists_the_entry_a_log_line_names() {
        let env = setup();

        let data = list(&env, &["--text", "#213"]);

        assert_eq!(ids(&data), ["e2"]);
    }

    #[test]
    fn when_the_text_is_hash_213_then_the_entry_matched_in_the_log() {
        let env = setup();

        let data = list(&env, &["--text", "#213"]);

        assert_eq!(matched_in(&data, "e2"), serde_json::json!(["log"]));
    }

    #[test]
    fn when_the_text_is_21_then_it_matches_both_unfinished_entries_as_a_substring() {
        let env = setup();

        let data = list(&env, &["--text", "21"]);

        assert_eq!(sorted_ids(&data), ["e1", "e2"]);
    }

    #[test]
    fn when_the_text_is_hash_21_then_it_matches_only_the_entry_holding_hash_213() {
        let env = setup();

        let data = list(&env, &["--text", "#21"]);

        assert_eq!(ids(&data), ["e2"]);
    }

    #[test]
    fn when_the_text_is_hash_212_with_all_then_it_lists_the_finished_entry_too() {
        let env = setup();

        let data = list(&env, &["--text", "#212", "--all"]);

        assert_eq!(sorted_ids(&data), ["e1", "e3"]);
    }

    #[test]
    fn when_the_text_is_hash_212_with_all_then_the_finished_entry_matched_in_its_title() {
        let env = setup();

        let data = list(&env, &["--text", "#212", "--all"]);

        assert_eq!(matched_in(&data, "e3"), serde_json::json!(["title"]));
    }

    #[test]
    fn when_the_text_is_given_with_all_then_its_json_has_no_finished_matches() {
        let env = setup();

        let data = list(&env, &["--text", "#212", "--all"]);

        assert!(data.get("finished_matches").is_none(), "{data}");
    }

    #[test]
    fn when_no_text_is_given_then_its_json_has_no_finished_matches() {
        let env = setup();

        let data = list(&env, &[]);

        assert!(data.get("finished_matches").is_none(), "{data}");
    }

    #[test]
    fn when_no_text_is_given_then_no_entry_has_matched_in() {
        let env = setup();

        let data = list(&env, &[]);

        assert!(
            data["entries"]
                .as_array()
                .unwrap()
                .iter()
                .all(|entry| entry.get("matched_in").is_none()),
            "{data}"
        );
    }

    #[test]
    fn when_only_finished_entries_match_then_its_text_still_counts_them() {
        let env = setup();

        let out = text(&env, &["--text", "Fix"]);

        assert!(
            out.contains("1 finished entry also matches; add --all to list it."),
            "{out}"
        );
    }

    #[test]
    fn when_no_finished_entry_matches_then_its_json_counts_zero() {
        let env = setup();

        let data = list(&env, &["--text", "#213"]);

        assert_eq!(data["finished_matches"], 0);
    }

    #[test]
    fn when_no_finished_entry_matches_then_its_text_has_no_finished_line() {
        let env = setup();

        let out = text(&env, &["--text", "#213"]);

        assert!(!out.contains("finished"), "{out}");
    }
}

mod given_whole_numbers_in_text {
    use super::*;

    /// e1 to e4, each in `work`/`doing`, with the given bodies.
    fn bodies(bodies: &[&str]) -> Env {
        let env = Env::with_session();
        for (n, body) in bodies.iter().enumerate() {
            let title = format!("Entry {}", n + 1);
            env.write(&[
                "entry",
                "add",
                &title,
                "--workflow",
                "work",
                "--status",
                "doing",
                "--body",
                body,
            ]);
        }
        env
    }

    #[test]
    fn when_the_text_is_hash_212_then_it_matches_212_standing_alone_and_not_inside_other_numbers() {
        let env = bodies(&["PR 212", "Merged #212.", "2120 rows", "Ticket 1212"]);

        let data = list(&env, &["--text", "#212"]);

        assert_eq!(sorted_ids(&data), ["e1", "e2"]);
    }

    #[test]
    fn when_the_text_is_hash_212_then_it_matches_212_at_the_start_and_end() {
        let env = bodies(&["212 is open", "See 212"]);

        let data = list(&env, &["--text", "#212"]);

        assert_eq!(sorted_ids(&data), ["e1", "e2"]);
    }

    #[test]
    fn when_the_text_is_212_without_a_hash_then_it_matches_as_a_substring_only() {
        let env = bodies(&["PR 212", "2120 rows", "Nothing here"]);

        let data = list(&env, &["--text", "212"]);

        assert_eq!(sorted_ids(&data), ["e1", "e2"]);
    }

    #[test]
    fn when_the_text_is_hash_then_letters_then_it_matches_as_a_substring_only() {
        let env = bodies(&["Tagged #abc", "Plain abc"]);

        let data = list(&env, &["--text", "#abc"]);

        assert_eq!(ids(&data), ["e1"]);
    }
}

mod given_text_in_each_place {
    use super::*;

    /// e1 with `marker` in its next step, e2 with it in a checklist item, and
    /// e3 in `needs-human` with it only in its human note.
    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "First",
            "--workflow",
            "work",
            "--status",
            "doing",
            "--next-step",
            "Ask about the marker.",
            "--next-by",
            "agent",
        ]);
        env.write(&[
            "entry",
            "add",
            "Second",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "checklist", "add", "e2", "Check the marker"]);
        env.write(&[
            "entry",
            "add",
            "Third",
            "--workflow",
            "work",
            "--status",
            "needs-human",
            "--human-note",
            &noted("Pick a marker."),
        ]);
        env
    }

    #[test]
    fn when_the_text_is_in_a_next_step_then_the_entry_matched_in_its_next_step() {
        let env = setup();

        let data = list(&env, &["--text", "MARKER"]);

        assert_eq!(matched_in(&data, "e1"), serde_json::json!(["next step"]));
    }

    #[test]
    fn when_the_text_is_in_a_checklist_item_then_the_entry_matched_in_its_checklist() {
        let env = setup();

        let data = list(&env, &["--text", "marker"]);

        assert_eq!(matched_in(&data, "e2"), serde_json::json!(["checklist"]));
    }

    #[test]
    fn when_the_text_is_only_in_a_human_note_then_the_entry_is_not_listed() {
        let env = setup();

        let data = list(&env, &["--text", "marker"]);

        assert!(!ids(&data).contains(&"e3".to_owned()), "{data}");
    }

    #[test]
    fn when_the_text_is_in_several_places_then_they_are_named_in_order() {
        let env = setup();
        env.write(&["entry", "edit", "e2", "--title", "Second marker"]);
        env.write(&["log", "add", "Looked at the marker.", "--entry", "e2"]);

        let data = list(&env, &["--text", "marker"]);

        assert_eq!(
            matched_in(&data, "e2"),
            serde_json::json!(["title", "checklist", "log"])
        );
    }
}

// Review round 1 of #223, L3: `--overdue` with `--text` says where each
// entry matched. Review round 2, M: no finished entry is ever overdue, so
// `--all` lists none there; none is left out, and no line says one is.
mod given_an_overdue_entry_and_a_finished_one_holding_212 {
    use super::*;

    /// e1 overdue in `work`/`todo` with `#212` in its title, and e2
    /// finished with `#212` in its title.
    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "Ship #212",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.write(&[
            "entry",
            "add",
            "Fix #212",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "status", "e2", "done"]);
        env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "todo",
            "--check-within",
            "1d",
        ]);
        env.sql(&format!(
            "UPDATE entries SET updated_at = '{0}', checked_at = '{0}' WHERE number = 1",
            orcnotes_core::clock::seconds_ago(2 * 86_400)
        ));
        env
    }

    #[test]
    fn when_overdue_entries_are_listed_with_text_then_its_text_says_where_each_matched() {
        let env = setup();

        let out = text(&env, &["--overdue", "--text", "#212"]);

        assert!(out.contains("\n  matched in: title"), "{out}");
    }

    #[test]
    fn when_overdue_entries_are_listed_with_text_then_its_text_says_no_finished_entry_also_matches()
    {
        let env = setup();

        let out = text(&env, &["--overdue", "--text", "#212"]);

        assert!(!out.contains("finished"), "{out}");
    }

    #[test]
    fn when_overdue_entries_are_listed_with_text_then_its_json_counts_no_finished_match() {
        let env = setup();

        let data = list(&env, &["--overdue", "--text", "#212"]);

        assert_eq!(data["finished_matches"], 0);
    }
}
