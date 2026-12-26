//! Checklists (retro-findings FR-010 to FR-019, AC-004): items added one by
//! one or from a file, ticked with evidence or waived with a reason, shown
//! in `entry show` and `entry list`, kept in history, and refusing to finish
//! the entry while any is open, by every path.

mod support;

use serde_json::{Value, json};
use support::{Env, Run};

/// Session s1 holding e1 "release" in `check`/`doing`.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "release",
        "--workflow",
        "check",
        "--status",
        "doing",
    ]);
    env
}

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn code(run: &Run) -> Value {
    run.json()["error"]["code"].clone()
}

fn checklist(env: &Env) -> Value {
    env.json(&["entry", "show", "e1"])["data"]["entry"]["checklist"].clone()
}

/// [`setup`], with 19 items added from a file.
fn with_19() -> Env {
    let env = setup();
    let file = env.outside().join("checks.txt");
    let lines: Vec<String> = (1..=19).map(|n| format!("Check {n}")).collect();
    std::fs::write(&file, format!("{}\n\n", lines.join("\n"))).unwrap();
    env.write(&[
        "entry",
        "checklist",
        "add",
        "e1",
        "--from-file",
        file.to_str().unwrap(),
    ]);
    env
}

mod given_an_entry_without_a_checklist {
    use super::*;

    #[test]
    fn when_shown_then_its_checklist_is_empty() {
        assert_eq!(checklist(&setup()), json!([]));
    }

    mod when_two_items_are_added_as_arguments {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let added = env.write(&[
                "entry",
                "checklist",
                "add",
                "e1",
                "Run the tests",
                "Read the log",
            ]);
            (env, added)
        }

        #[test]
        fn then_they_are_numbered_in_order_and_open() {
            let (env, _) = act();
            let items = checklist(&env);
            assert_eq!(
                (
                    items[0]["number"].clone(),
                    items[0]["text"].clone(),
                    items[1]["state"].clone()
                ),
                (json!(1), json!("Run the tests"), json!("open"))
            );
        }

        #[test]
        fn then_one_version_names_the_checklist_as_changed() {
            let (env, _) = act();
            let history = env.json(&["entry", "history", "e1"]);
            let last = history["data"]["versions"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()
                .clone();
            assert_eq!(last["changed"], json!(["checklist"]));
        }
    }

    #[test]
    fn when_an_item_is_blank_then_it_is_refused_as_invalid_input() {
        let run = s1(&setup(), &["entry", "checklist", "add", "e1", "Fine", "  "]);
        assert_eq!(code(&run), json!("INVALID_INPUT"));
    }

    #[test]
    fn when_both_arguments_and_a_file_are_given_then_it_exits_2() {
        let env = setup();
        let run = s1(
            &env,
            &[
                "entry",
                "checklist",
                "add",
                "e1",
                "One",
                "--from-file",
                "x.txt",
            ],
        );
        assert_eq!(run.code, 2);
    }
}

mod given_an_entry_with_19_items_from_a_file {
    use super::*;

    #[test]
    fn then_it_shows_19_open_items() {
        let items = checklist(&with_19());
        assert_eq!(
            items
                .as_array()
                .unwrap()
                .iter()
                .filter(|item| item["state"] == "open")
                .count(),
            19
        );
    }

    #[test]
    fn then_entry_list_shows_its_progress() {
        let env = with_19();
        assert!(env.ok(&["entry", "list"]).stdout.contains("checklist 0/19"));
    }

    mod when_it_is_finished {
        use super::*;

        fn act() -> Run {
            s1(&with_19(), &["entry", "status", "e1", "done"])
        }

        #[test]
        fn then_it_is_refused_as_checklist_open() {
            assert_eq!(code(&act()), json!("CHECKLIST_OPEN"));
        }

        #[test]
        fn then_it_names_every_open_item() {
            assert_eq!(
                act().json()["error"]["details"]["items"]
                    .as_array()
                    .unwrap()
                    .len(),
                19
            );
        }
    }

    #[test]
    fn when_it_is_dropped_then_it_is_refused_as_checklist_open() {
        let run = s1(
            &with_19(),
            &[
                "entry",
                "status",
                "e1",
                "dropped",
                "--reason",
                "Not needed.",
            ],
        );
        assert_eq!(code(&run), json!("CHECKLIST_OPEN"));
    }

    #[test]
    fn when_its_status_s_entries_move_to_done_then_it_is_refused_as_checklist_open() {
        let run = s1(
            &with_19(),
            &[
                "workflow",
                "move-entries",
                "--from",
                "check:doing",
                "--to",
                "check:done",
                "--reason",
                "Closing them.",
            ],
        );
        assert_eq!(code(&run), json!("CHECKLIST_OPEN"));
    }

    mod when_18_are_ticked_with_evidence_and_one_is_waived {
        use super::*;

        fn act() -> Env {
            let env = with_19();
            for n in 1..=18 {
                env.write(&[
                    "entry",
                    "checklist",
                    "tick",
                    "e1",
                    &n.to_string(),
                    "--evidence",
                    &format!("Ran check {n}: it passed."),
                ]);
            }
            env.write(&[
                "entry",
                "checklist",
                "waive",
                "e1",
                "19",
                "--reason",
                "Covered by check 3.",
            ]);
            env
        }

        #[test]
        fn then_the_entry_finishes() {
            let env = act();
            let run = s1(&env, &["entry", "status", "e1", "done"]);
            assert_eq!(run.code, 0, "{}", run.stdout);
        }

        #[test]
        fn then_each_ticked_item_keeps_its_evidence() {
            let items = checklist(&act());
            assert_eq!(items[4]["evidence"], json!("Ran check 5: it passed."));
        }

        #[test]
        fn then_the_waived_item_keeps_its_reason() {
            let items = checklist(&act());
            assert_eq!(
                (items[18]["state"].clone(), items[18]["reason"].clone()),
                (json!("waived"), json!("Covered by check 3."))
            );
        }

        #[test]
        fn then_each_tick_wrote_one_version_with_its_evidence_as_the_reason() {
            let env = act();
            let history = env.json(&["entry", "history", "e1"]);
            let reasons: Vec<Value> = history["data"]["versions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|version| version["reason"].clone())
                .collect();
            assert!(reasons.contains(&json!("Ran check 7: it passed.")));
        }

        #[test]
        fn then_history_text_says_which_item_was_ticked() {
            let env = act();
            let history = env.ok(&["entry", "history", "e1"]).stdout;
            assert!(history.contains("checklist: ticked 7"), "{history}");
        }
    }

    #[test]
    fn when_an_item_that_doesnt_exist_is_ticked_then_it_is_refused_as_not_found() {
        let run = s1(
            &with_19(),
            &["entry", "checklist", "tick", "e1", "20", "--evidence", "x"],
        );
        assert_eq!(code(&run), json!("CHECKLIST_ITEM_NOT_FOUND"));
    }

    #[test]
    fn when_a_ticked_item_is_waived_then_it_is_refused_as_not_open() {
        let env = with_19();
        env.write(&[
            "entry",
            "checklist",
            "tick",
            "e1",
            "1",
            "--evidence",
            "Ran it.",
        ]);
        let run = s1(
            &env,
            &[
                "entry",
                "checklist",
                "waive",
                "e1",
                "1",
                "2",
                "--reason",
                "x",
            ],
        );
        assert_eq!(code(&run), json!("CHECKLIST_ITEM_NOT_OPEN"));
    }

    #[test]
    fn when_a_waive_names_a_ticked_item_then_the_open_one_stays_open() {
        let env = with_19();
        env.write(&[
            "entry",
            "checklist",
            "tick",
            "e1",
            "1",
            "--evidence",
            "Ran it.",
        ]);
        s1(
            &env,
            &[
                "entry",
                "checklist",
                "waive",
                "e1",
                "1",
                "2",
                "--reason",
                "x",
            ],
        );
        assert_eq!(checklist(&env)[1]["state"], json!("open"));
    }

    #[test]
    fn when_shown_as_text_then_it_counts_the_open_items() {
        let env = with_19();
        env.write(&[
            "entry",
            "checklist",
            "tick",
            "e1",
            "1",
            "--evidence",
            "Ran it.",
        ]);
        let shown = env.ok(&["entry", "show", "e1"]).stdout;
        assert!(shown.contains("Checklist: 1/19 done, 18 open"), "{shown}");
    }

    #[test]
    fn when_the_advice_of_checklist_open_is_followed_then_the_entry_finishes() {
        let env = setup();
        env.write(&["entry", "checklist", "add", "e1", "Run the tests"]);
        let refused = s1(&env, &["entry", "status", "e1", "done"]);
        let message = refused.json()["error"]["message"]
            .as_str()
            .unwrap()
            .to_owned();
        let tick = message
            .split('`')
            .skip(1)
            .step_by(2)
            .find(|quoted| quoted.starts_with("orcnotes entry checklist tick"))
            .unwrap()
            .to_owned();
        let words: Vec<String> = tick
            .split_whitespace()
            .skip(1)
            .map(|word| match word {
                "<n>" => "1".to_owned(),
                "<text>" => "Ran the tests: all passed.".to_owned(),
                word => word.to_owned(),
            })
            .collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        assert_eq!(env.run(&words).code, 0);
        let run = s1(&env, &["entry", "status", "e1", "done"]);
        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}

mod given_a_finished_entry {
    use super::*;

    #[test]
    fn when_an_item_is_added_then_it_is_refused_as_invalid_input() {
        let env = setup();
        env.write(&["entry", "status", "e1", "done"]);
        let run = s1(&env, &["entry", "checklist", "add", "e1", "Late check"]);
        assert_eq!(code(&run), json!("INVALID_INPUT"));
    }
}

/// No command deletes an entry with an open item, since only a finished
/// entry can be deleted, so its ticked item is opened again in the database.
mod given_a_deleted_entry_in_a_finished_status_with_an_open_item {
    use super::*;

    fn deleted() -> Env {
        let env = setup();
        env.write(&["entry", "checklist", "add", "e1", "Run the tests"]);
        env.write(&[
            "entry",
            "checklist",
            "tick",
            "e1",
            "1",
            "--evidence",
            "Ran them.",
        ]);
        env.write(&["entry", "status", "e1", "done"]);
        env.write(&["entry", "delete", "e1", "--reason", "Not needed."]);
        env.sql(
            "UPDATE entry_checklist_items
                SET state = 'open', evidence = NULL, settled_at = NULL, settled_session_id = NULL;",
        );
        env
    }

    mod when_it_is_restored {
        use super::*;

        fn act() -> (Env, Run) {
            let env = deleted();
            let run = s1(&env, &["entry", "restore", "e1", "--reason", "Needed."]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_checklist_open() {
            assert_eq!(code(&act().1), json!("CHECKLIST_OPEN"));
        }

        #[test]
        fn then_it_stays_deleted() {
            let (env, _) = act();
            assert_eq!(
                env.json(&["entry", "show", "e1"])["data"]["entry"]["deleted"],
                true
            );
        }
    }
}
