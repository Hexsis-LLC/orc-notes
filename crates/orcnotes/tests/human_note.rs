//! The CLI writes an entry's human note, shows it only through `entry
//! human-note` and its reference, and says elsewhere only whether there is
//! one (spec FR-045, FR-046, FR-049, AC-052, AC-060, AC-061).

mod support;

use serde_json::Value;
use support::{Env, Run, noted};

/// The note no normal view may print.
const SECRET: &str = "SECRET-NOTE-TEXT";

/// Session s1 with e1 in `work`/`doing`.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "ship",
        "--workflow",
        "work",
        "--status",
        "doing",
    ]);
    env
}

/// Runs a command as s1 with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// The exit code and the envelope's error code.
fn refusal(run: &Run) -> (i32, String) {
    (
        run.code,
        run.json()["error"]["code"]
            .as_str()
            .unwrap_or("")
            .to_owned(),
    )
}

mod given_an_entry_whose_note_is_set_twice {
    use super::*;

    /// e1's note set to "first" (v2), then "second" (v3).
    fn setup_notes() -> Env {
        let env = setup();
        env.write(&[
            "entry",
            "human-note",
            "set",
            "e1",
            "--text",
            &noted("first"),
        ]);
        env.write(&[
            "entry",
            "human-note",
            "set",
            "e1",
            "--text",
            &noted("second"),
        ]);
        env
    }

    #[test]
    fn when_its_history_is_read_then_both_versions_say_the_human_note_changed() {
        let env = setup_notes();

        let run = env.ok(&["entry", "history", "e1"]);

        let changed = run
            .stdout
            .lines()
            .filter(|line| line.contains("human note changed"))
            .count();
        assert_eq!(changed, 2);
    }

    #[test]
    fn when_its_history_is_read_then_neither_note_shows() {
        let env = setup_notes();

        let run = env.ok(&["entry", "history", "e1"]);

        assert!(!run.stdout.contains("first") && !run.stdout.contains("second"));
    }

    #[test]
    fn when_its_note_is_read_then_it_prints_the_second() {
        let env = setup_notes();

        let run = env.ok(&["entry", "human-note", "e1"]);

        assert_eq!(run.stdout.trim(), noted("second").trim());
    }

    #[test]
    fn when_its_note_is_read_at_the_first_notes_version_then_it_prints_the_first() {
        let env = setup_notes();

        let run = env.ok(&["entry", "human-note", "e1", "--version", "2"]);

        assert_eq!(run.stdout.trim(), noted("first").trim());
    }

    mod when_the_two_note_versions_are_diffed {
        use super::*;

        fn act() -> Run {
            let env = setup_notes();
            env.ok(&["entry", "diff", "e1", "2", "3"])
        }

        #[test]
        fn then_the_text_says_the_human_note_changed() {
            let run = act();
            assert!(
                run.stdout
                    .lines()
                    .any(|line| line == "  human note changed"),
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_the_text_does_not_say_no_changes() {
            let run = act();
            assert!(!run.stdout.contains("no changes"), "{}", run.stdout);
        }
    }

    #[test]
    fn when_the_second_is_set_again_then_it_exits_0_unchanged() {
        let env = setup_notes();

        let run = attempt(
            &env,
            &[
                "entry",
                "human-note",
                "set",
                "e1",
                "--text",
                &noted("second"),
            ],
        );

        assert_eq!(
            (run.code, run.json()["data"]["changed"].clone()),
            (0, false.into())
        );
    }
}

mod given_an_entry_without_a_note {
    use super::*;

    #[test]
    fn when_a_blank_note_is_set_then_it_exits_1_as_invalid_input() {
        let env = setup();

        let run = attempt(&env, &["entry", "human-note", "set", "e1", "--text", " "]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_its_note_is_read_then_it_says_there_is_none() {
        let env = setup();

        let run = env.ok(&["entry", "human-note", "e1"]);

        assert_eq!(run.stdout.trim(), "e1 has no human note.");
    }

    #[test]
    fn when_its_note_is_read_as_json_then_the_note_is_null() {
        let env = setup();

        let envelope = env.json(&["entry", "human-note", "e1"]);

        assert_eq!(envelope["data"]["human_note"], Value::Null);
    }

    #[test]
    fn when_a_note_is_set_with_both_text_and_file_then_it_exits_2_as_a_usage_error() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "entry",
                "human-note",
                "set",
                "e1",
                "--text",
                &noted("a"),
                "--file",
                "b",
            ],
        );

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_it_moves_with_both_note_flags_then_it_exits_2_as_a_usage_error() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "entry",
                "status",
                "e1",
                "waiting",
                "--human-note",
                &noted("a"),
                "--human-note-file",
                "b",
            ],
        );

        assert_eq!(refusal(&run), (2, "USAGE".to_owned()));
    }

    #[test]
    fn when_it_moves_with_a_note_read_from_standard_input_then_it_has_that_note() {
        let env = setup();
        env.command(&env.repo)
            .args(env.args_with_next_step(&[
                "--session",
                "s1",
                "entry",
                "status",
                "e1",
                "waiting",
                "--human-note-file",
                "-",
            ]))
            .write_stdin(noted("from stdin"))
            .assert()
            .success();

        let run = env.ok(&["entry", "human-note", "e1"]);

        assert_eq!(run.stdout.trim(), noted("from stdin").trim());
    }
}

mod given_an_entry_with_a_secret_note {
    use super::*;

    /// e1 with the note [`SECRET`], blocked by e2, with a fog item, so every
    /// view has something to show.
    fn setup_secret() -> Env {
        let env = setup();
        env.write(&[
            "entry",
            "add",
            "other",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.write(&["entry", "link", "e1", "--blocked-by", "e2"]);
        env.write(&["entry", "human-note", "set", "e1", "--text", &noted(SECRET)]);
        env.write(&["fog", "add", "which host?", "--entry", "e1"]);
        env
    }

    /// Every normal view of e1, as arguments.
    fn views() -> Vec<Vec<&'static str>> {
        vec![
            vec!["entry", "show", "e1"],
            vec!["entry", "list"],
            vec!["session", "resume", "s1", "--harness", "claude-code"],
            vec!["changes", "--since", "1h"],
            vec!["entry", "history", "e1"],
            vec!["entry", "show", "e1", "--version", "3"],
            vec!["entry", "diff", "e1", "1", "3"],
            vec!["map"],
            vec!["map", "--entry", "e1"],
        ]
    }

    #[test]
    fn when_each_normal_view_is_printed_as_text_then_none_shows_the_note() {
        let env = setup_secret();

        let leaking: Vec<String> = views()
            .into_iter()
            .filter(|args| env.ok(args).stdout.contains(SECRET))
            .map(|args| args.join(" "))
            .collect();

        assert!(leaking.is_empty(), "these views show the note: {leaking:?}");
    }

    #[test]
    fn when_each_normal_view_is_printed_as_json_then_none_shows_the_note() {
        let env = setup_secret();

        let leaking: Vec<String> = views()
            .into_iter()
            .filter(|args| env.json(args).to_string().contains(SECRET))
            .map(|args| args.join(" "))
            .collect();

        assert!(leaking.is_empty(), "these views show the note: {leaking:?}");
    }

    #[test]
    fn when_it_is_shown_as_json_then_it_has_a_human_note() {
        let env = setup_secret();

        let envelope = env.json(&["entry", "show", "e1"]);

        assert_eq!(envelope["data"]["entry"]["has_human_note"], true);
    }

    #[test]
    fn when_the_entries_are_listed_as_json_then_it_has_a_human_note() {
        let env = setup_secret();

        let envelope = env.json(&["entry", "list"]);

        let e1 = envelope["data"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["id"] == "e1")
            .unwrap()
            .clone();
        assert_eq!(e1["has_human_note"], true);
    }

    #[test]
    fn when_the_changes_are_listed_as_json_then_it_has_a_human_note() {
        let env = setup_secret();

        let envelope = env.json(&["changes", "--since", "1h"]);

        let e1 = envelope["data"]["changes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|change| change["id"] == "e1")
            .unwrap()
            .clone();
        assert_eq!(e1["has_human_note"], true);
    }

    #[test]
    fn when_the_entry_map_is_printed_as_json_then_it_has_a_human_note() {
        let env = setup_secret();

        let envelope = env.json(&["map", "--entry", "e1"]);

        assert_eq!(envelope["data"]["entry"]["has_human_note"], true);
    }

    #[test]
    fn when_its_note_is_read_as_json_then_it_is_the_note() {
        let env = setup_secret();

        let envelope = env.json(&["entry", "human-note", "e1"]);

        assert_eq!(envelope["data"]["human_note"], noted(SECRET));
    }
}

mod given_an_entry_with_a_note_and_one_without {
    use super::*;

    /// e1 with the note "please choose", and e2 without one.
    fn setup_two() -> Env {
        let env = setup();
        env.write(&[
            "entry",
            "add",
            "other",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.write(&[
            "entry",
            "human-note",
            "set",
            "e1",
            "--text",
            &noted("please choose"),
        ]);
        env
    }

    #[test]
    fn when_a_human_note_link_is_built_then_it_names_the_entrys_note() {
        let env = setup_two();

        let run = env.ok(&["link", "entry", "e1", "--human-note"]);

        assert_eq!(run.stdout.trim(), "orcnotes://repo/entry/e1/human-note");
    }

    #[test]
    fn when_the_first_entrys_note_reference_is_shown_then_it_prints_the_note() {
        let env = setup_two();

        let run = env.ok(&["show", "orcnotes://repo/entry/e1/human-note"]);

        assert_eq!(run.stdout.trim(), noted("please choose").trim());
    }

    #[test]
    fn when_the_second_entrys_note_reference_is_shown_then_it_says_the_person_asked_for_one() {
        let env = setup_two();

        let run = env.ok(&["show", "orcnotes://repo/entry/e2/human-note"]);

        assert!(
            run.stdout.contains("asked for a human note")
                && run.stdout.contains("orcnotes entry human-note set")
        );
    }
}
