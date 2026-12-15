//! Drift through the CLI: the `ENTRY_DRIFTING` refusal in text and JSON,
//! its advice, the threshold from `workspace set --drift-after`, and the
//! drift shown by `entry list` and `entry show` (spec FR-014 to FR-017,
//! FR-043, AC-014 to AC-018, AC-045).

mod support;

use support::{Env, Run};

/// Session s1 holding e1 "ship" in `work`/`doing` with the next step
/// "Carry on." taken by the agent.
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

/// [`setup`] with three log lines naming e1, which makes it drift at the
/// default threshold.
fn setup_drifting() -> Env {
    let env = setup();
    name_in_log(&env, 3);
    env
}

mod given_an_entry_with_a_next_step {
    use super::*;

    mod when_the_log_names_it_three_times {
        use super::*;

        fn act() -> (Env, Vec<Run>) {
            let env = setup();
            let runs = (1..=3)
                .map(|n| {
                    s1(
                        &env,
                        &["log", "add", &format!("Line {n}."), "--entry", "e1"],
                    )
                })
                .collect();
            (env, runs)
        }

        #[test]
        fn then_each_line_is_written() {
            let codes: Vec<i32> = act().1.iter().map(|run| run.code).collect();
            assert_eq!(codes, vec![0, 0, 0]);
        }

        #[test]
        fn then_appending_to_its_body_is_refused_as_entry_drifting() {
            let (env, _) = act();

            let run = s1(&env, &["entry", "edit", "e1", "--append", "x"]);

            assert_eq!(refusal(&run), (1, "ENTRY_DRIFTING".to_owned()));
        }

        #[test]
        fn then_the_refusal_lists_the_three_lines() {
            let (env, _) = act();

            let run = s1(&env, &["entry", "edit", "e1", "--append", "x"]);

            let texts: Vec<String> = run.json()["error"]["details"]["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|line| line["text"].as_str().unwrap().to_owned())
                .collect();
            assert_eq!(texts, vec!["Line 1.", "Line 2.", "Line 3."]);
        }
    }
}

mod given_a_drifting_entry {
    use super::*;

    mod when_the_log_names_it_again {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup_drifting();
            let run = s1(&env, &["log", "add", "Again.", "--entry", "e1"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(refusal(&act().1), (1, "ENTRY_DRIFTING".to_owned()));
        }

        #[test]
        fn then_no_log_line_is_written() {
            let (env, _) = act();
            assert_eq!(log_line_count(&env), 3);
        }
    }

    mod when_it_is_touched {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup_drifting();
            let run = s1(&env, &["entry", "touch", "e1", "--note", "still going"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(refusal(&act().1), (1, "ENTRY_DRIFTING".to_owned()));
        }

        #[test]
        fn then_no_version_is_written() {
            let (env, _) = act();
            assert_eq!(version(&env, "e1"), 1);
        }
    }

    mod when_a_fog_item_is_added_on_it {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup_drifting();
            let run = s1(&env, &["fog", "add", "Which API?", "--entry", "e1"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(refusal(&act().1), (1, "ENTRY_DRIFTING".to_owned()));
        }

        #[test]
        fn then_no_fog_item_is_added() {
            let (env, _) = act();
            let listed = env.json(&["fog", "list"]);
            assert!(listed["data"]["fog"].as_array().unwrap().is_empty());
        }
    }

    mod when_its_title_is_edited {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup_drifting();
            let run = s1(&env, &["entry", "edit", "e1", "--title", "renamed"]);
            (env, run)
        }

        #[test]
        fn then_the_refusal_gives_the_drift_count() {
            assert_eq!(act().1.json()["error"]["details"]["drift_count"], 3);
        }

        #[test]
        fn then_the_refusal_gives_the_threshold() {
            assert_eq!(act().1.json()["error"]["details"]["threshold"], 3);
        }

        #[test]
        fn then_the_refusal_gives_the_next_step() {
            assert_eq!(
                act().1.json()["error"]["details"]["next_step"],
                support::NEXT_STEP
            );
        }

        #[test]
        fn then_following_the_advice_lets_the_edit_succeed() {
            let (env, run) = act();
            let advice = advised(&run);

            let edited = after(
                &env,
                &advice,
                Some(&["entry", "edit", "e1", "--title", "renamed"]),
            );

            assert_eq!(edited.json()["data"]["entry"]["title"], "renamed");
        }
    }

    #[test]
    fn when_its_title_is_edited_in_text_then_the_refusal_names_each_counted_line() {
        let env = setup_drifting();

        let run = env.run(&[
            "--session",
            "s1",
            "entry",
            "edit",
            "e1",
            "--title",
            "renamed",
        ]);

        assert!(run.stderr.contains("lines: About e1, 2."), "{}", run.stderr);
    }

    #[test]
    fn when_its_title_is_edited_in_text_then_the_refusal_gives_when_each_line_was_written() {
        let env = setup_drifting();

        let run = env.run(&[
            "--session",
            "s1",
            "entry",
            "edit",
            "e1",
            "--title",
            "renamed",
        ]);

        assert!(
            run.stderr.contains("lines: About e1, 2. (written "),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_its_title_is_edited_in_text_then_the_refusal_gives_the_entry_next_command() {
        let env = setup_drifting();

        let run = env.run(&[
            "--session",
            "s1",
            "entry",
            "edit",
            "e1",
            "--title",
            "renamed",
        ]);

        assert!(
            run.stderr.contains(
                "`orcnotes entry next e1 --next-step <text> --next-by <owner> --session s1`"
            ),
            "{}",
            run.stderr
        );
    }

    mod when_it_moves_to_waiting_with_the_next_step_it_has {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup_drifting();
            let run = s1(
                &env,
                &[
                    "entry",
                    "status",
                    "e1",
                    "waiting",
                    "--next-step",
                    support::NEXT_STEP,
                    "--next-by",
                    "agent",
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_entry_drifting() {
            assert_eq!(refusal(&act().1), (1, "ENTRY_DRIFTING".to_owned()));
        }

        #[test]
        fn then_no_version_is_written() {
            let (env, _) = act();
            assert_eq!(version(&env, "e1"), 1);
        }
    }

    #[test]
    fn when_it_moves_to_waiting_with_a_new_next_step_then_it_is_no_longer_drifting() {
        let env = setup_drifting();

        let run = s1(
            &env,
            &[
                "entry",
                "status",
                "e1",
                "waiting",
                "--next-step",
                "Wait for review.",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(run.json()["data"]["entry"]["drifting"], false);
    }

    #[test]
    fn when_it_finishes_then_it_is_finished() {
        let env = setup_drifting();

        let run = s1(&env, &["entry", "status", "e1", "done"]);

        assert_eq!(run.json()["data"]["entry"]["status"], "done");
    }

    #[test]
    fn when_its_title_is_edited_with_a_new_next_step_then_the_title_changes() {
        let env = setup_drifting();

        let run = s1(
            &env,
            &[
                "entry",
                "edit",
                "e1",
                "--title",
                "renamed",
                "--next-step",
                "Ship it.",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(run.json()["data"]["entry"]["title"], "renamed");
    }

    #[test]
    fn when_entries_are_listed_as_json_then_it_is_drifting() {
        let env = setup_drifting();

        let listed = env.json(&["entry", "list"]);

        assert_eq!(listed["data"]["entries"][0]["drifting"], true);
    }

    #[test]
    fn when_it_is_shown_as_json_then_it_is_drifting() {
        let env = setup_drifting();

        let shown = env.json(&["entry", "show", "e1"]);

        assert_eq!(shown["data"]["entry"]["drifting"], true);
    }

    #[test]
    fn when_entries_are_listed_then_it_is_marked_drifting_with_its_count() {
        let env = setup_drifting();

        let listed = env.ok(&["entry", "list"]).stdout;

        assert!(
            listed.contains("drifting (3 log lines since the next step changed or was confirmed)"),
            "{listed}"
        );
    }

    #[test]
    fn when_it_is_shown_then_it_is_marked_drifting_with_its_count() {
        let env = setup_drifting();

        let shown = env.ok(&["entry", "show", "e1"]).stdout;

        assert!(
            shown.contains("drifting (3 log lines since the next step changed or was confirmed)"),
            "{shown}"
        );
    }
}

mod given_an_entry_the_log_named_twice {
    use super::*;

    #[test]
    fn when_entries_are_listed_then_it_is_not_marked_drifting() {
        let env = setup();
        name_in_log(&env, 2);

        let listed = env.ok(&["entry", "list"]).stdout;

        assert!(!listed.contains("drifting"), "{listed}");
    }
}

mod given_drift_after_set_to_5_with_the_users_words {
    use super::*;

    /// [`setup`] with drift after set to 5 and three lines naming e1.
    fn setup_five() -> Env {
        let env = setup();
        env.write(&[
            "workspace",
            "set",
            "--drift-after",
            "5",
            "--user-said",
            "let entries drift for five lines",
        ]);
        name_in_log(&env, 3);
        env
    }

    #[test]
    fn when_an_entry_three_lines_named_is_edited_then_the_edit_succeeds() {
        let env = setup_five();

        let run = s1(&env, &["entry", "edit", "e1", "--append", "x"]);

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_two_more_lines_name_it_then_an_edit_is_refused_as_entry_drifting() {
        let env = setup_five();
        name_in_log(&env, 2);

        let run = s1(&env, &["entry", "edit", "e1", "--append", "x"]);

        assert_eq!(refusal(&run), (1, "ENTRY_DRIFTING".to_owned()));
    }
}

mod given_a_drifting_entry_that_is_also_overdue {
    use super::*;

    /// [`setup_drifting`] with `doing` checked within 1d and e1 last checked
    /// two days ago.
    fn setup_overdue() -> Env {
        let env = setup_drifting();
        env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "doing",
            "--check-within",
            "1d",
        ]);
        env.sql(&format!(
            "UPDATE entries SET checked_at = '{}' WHERE number = 1",
            orcnotes_core::clock::seconds_ago(2 * 86_400)
        ));
        env
    }

    #[test]
    fn when_entry_next_runs_on_it_then_it_succeeds() {
        let env = setup_overdue();

        let run = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Ship it.",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_its_title_is_edited_with_a_new_next_step_then_it_is_not_refused_as_overdue() {
        let env = setup_overdue();

        let run = s1(
            &env,
            &[
                "entry",
                "edit",
                "e1",
                "--title",
                "renamed",
                "--next-step",
                "Ship it.",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}

/// Writes `count` log lines in s1 naming e1, each "About e1, <n>.",
/// numbering on from the lines already written.
fn name_in_log(env: &Env, count: usize) {
    let before = log_line_count(env);
    for n in 1..=count {
        env.write(&[
            "log",
            "add",
            &format!("About e1, {}.", before + n),
            "--entry",
            "e1",
        ]);
    }
}

/// How many log lines the workspace holds.
fn log_line_count(env: &Env) -> usize {
    env.json(&["log", "--limit", "1000"])["data"]["log_lines"]
        .as_array()
        .unwrap()
        .len()
}

/// Runs `args` as s1 with `--json`, as given.
fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// The exit code and error code of a refused run.
fn refusal(run: &Run) -> (i32, String) {
    let code = run.json()["error"]["code"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    (run.code, code)
}

/// The version entry `id` is at.
fn version(env: &Env, id: &str) -> i64 {
    env.json(&["entry", "show", id])["data"]["entry"]["version"]
        .as_i64()
        .unwrap()
}

/// The `orcnotes …` commands a refusal's message gives in backticks.
fn advised(run: &Run) -> Vec<String> {
    let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
    message
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with("orcnotes "))
        .map(str::to_owned)
        .collect()
}

/// Runs each advised command with "Next." for each `<text>` and `agent` for
/// each `<owner>`, requiring success, then runs `original`, if given, as s1,
/// and returns the last run.
fn after(env: &Env, advice: &[String], original: Option<&[&str]>) -> Run {
    assert!(!advice.is_empty(), "the refusal advised no command");
    let mut last = None;
    for command in advice {
        let words: Vec<&str> = command
            .split_whitespace()
            .skip(1)
            .map(|word| match word {
                "<text>" => "Next.",
                "<owner>" => "agent",
                word => word,
            })
            .collect();
        let mut all = vec!["--json"];
        all.extend(words);
        let run = env.run(&all);
        assert_eq!(run.code, 0, "{command} failed: {}", run.stdout);
        last = Some(run);
    }
    match original {
        Some(args) => s1(env, args),
        None => last.unwrap(),
    }
}
