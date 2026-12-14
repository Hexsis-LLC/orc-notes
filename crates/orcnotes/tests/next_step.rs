//! Next steps through the CLI: `--next-step` and `--next-by` on the commands
//! that give one, `entry next`, the `NEXT_STEP_REQUIRED` refusal and its
//! advice, and the next step in `entry list`, `entry show`, and `session
//! resume`, in text and JSON (spec FR-007 to FR-012, AC-006 to AC-013).

mod support;

use serde_json::Value;
use support::{Env, Run, noted};

/// Session s1, with the next step left for each command to give, holding e1
/// "ship" in `work`/`todo` with the next step "Draft it." taken by the agent.
fn setup() -> Env {
    let mut env = Env::with_session();
    env.fill_next_steps = false;
    env.write(&[
        "entry",
        "add",
        "ship",
        "--workflow",
        "work",
        "--status",
        "todo",
        "--next-step",
        "Draft it.",
        "--next-by",
        "agent",
    ]);
    env
}

mod given_a_session {
    use super::*;

    #[test]
    fn when_an_entry_is_added_without_a_next_step_then_it_exits_2() {
        let env = setup();

        let run = s1(
            &env,
            &[
                "entry",
                "add",
                "plan",
                "--workflow",
                "work",
                "--status",
                "todo",
            ],
        );

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_an_entry_is_added_with_a_next_step_but_no_owner_then_it_exits_2() {
        let env = setup();

        let run = s1(
            &env,
            &[
                "entry",
                "add",
                "plan",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                "Draft it.",
            ],
        );

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_a_fog_item_is_promoted_without_a_next_step_then_it_exits_2() {
        let env = setup();
        env.write(&["fog", "add", "Which API?"]);

        let run = s1(
            &env,
            &[
                "fog",
                "promote",
                "f1",
                "--workflow",
                "work",
                "--status",
                "todo",
            ],
        );

        assert_eq!(run.code, 2);
    }

    mod when_an_entry_is_added_with_a_next_step {
        use super::*;

        fn act() -> Value {
            let env = setup();
            env.json(&["entry", "show", "e1"])
        }

        #[test]
        fn then_entry_show_returns_its_next_step() {
            assert_eq!(act()["data"]["entry"]["next_step"], "Draft it.");
        }

        #[test]
        fn then_entry_show_returns_who_takes_it() {
            assert_eq!(act()["data"]["entry"]["next_by"], "agent");
        }

        #[test]
        fn then_entry_show_returns_when_it_changed() {
            assert!(act()["data"]["entry"]["next_step_changed_at"].is_string());
        }
    }

    #[test]
    fn when_a_next_step_is_too_long_then_it_is_refused_as_invalid_input() {
        let env = setup();
        let long = "a".repeat(201);

        let run = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                &long,
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_a_next_step_is_blank_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let run = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                " ",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_a_next_step_holds_a_line_break_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let run = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "one\ntwo",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_a_next_steps_owner_is_outside_the_closed_set_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let run = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Go.",
                "--next-by",
                "robot",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }
}

mod given_an_unfinished_entry {
    use super::*;

    mod when_it_moves_to_doing_without_a_next_step {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = s1(&env, &["entry", "status", "e1", "doing"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(refusal(&act().1), (1, "NEXT_STEP_REQUIRED".to_owned()));
        }

        #[test]
        fn then_no_version_is_written() {
            let (env, _) = act();
            assert_eq!(version(&env, "e1"), 1);
        }

        #[test]
        fn then_the_advised_command_names_the_session() {
            let (_, run) = act();

            assert!(advised(&run)[0].contains("--session s1"));
        }

        #[test]
        fn then_the_advised_command_moves_it() {
            let (env, run) = act();
            let advice = advised(&run);

            let moved = after(&env, &advice, None);

            assert_eq!(moved.json()["data"]["entry"]["status"], "doing");
        }
    }

    mod when_it_moves_to_another_workflow_without_a_next_step {
        use super::*;

        #[test]
        fn then_the_advised_command_names_the_session() {
            let env = setup();

            let run = s1(
                &env,
                &["entry", "workflow", "e1", "check", "--status", "doing"],
            );

            assert!(advised(&run)[0].contains("--session s1"));
        }
    }

    mod when_its_next_step_changes_with_entry_next {
        use super::*;

        fn act() -> Env {
            let env = setup();
            s1(
                &env,
                &[
                    "entry",
                    "next",
                    "e1",
                    "--next-step",
                    "Test it.",
                    "--next-by",
                    "subagent",
                ],
            );
            env
        }

        #[test]
        fn then_it_has_the_new_next_step() {
            assert_eq!(
                act().json(&["entry", "show", "e1"])["data"]["entry"]["next_step"],
                "Test it."
            );
        }

        #[test]
        fn then_its_new_version_names_the_next_step_as_changed() {
            let history = act().json(&["entry", "history", "e1"]);
            let changed = &history["data"]["versions"][1]["changed"];
            assert!(
                changed
                    .as_array()
                    .unwrap()
                    .contains(&Value::from("next_step"))
            );
        }
    }

    #[test]
    fn when_entry_next_gives_the_next_step_it_has_then_it_exits_0_unchanged() {
        let env = setup();

        let run = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Draft it.",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(
            (run.code, run.json()["data"]["changed"].clone()),
            (0, false.into())
        );
    }

    #[test]
    fn when_it_is_edited_with_a_next_step_then_it_has_that_next_step() {
        let env = setup();

        let edited = env.write(&[
            "entry",
            "edit",
            "e1",
            "--next-step",
            "Review it.",
            "--next-by",
            "subagent",
        ]);

        assert_eq!(edited["data"]["entry"]["next_by"], "subagent");
    }

    #[test]
    fn when_it_is_edited_with_a_next_step_but_no_owner_then_it_exits_2() {
        let env = setup();

        let run = s1(&env, &["entry", "edit", "e1", "--next-step", "Review it."]);

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_the_skill_isnt_acknowledged_then_entry_next_is_refused_as_a_write() {
        let env = setup();
        env.sql("DELETE FROM skill_acks");

        let run = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Go.",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(refusal(&run), (1, "SKILL_ACK_REQUIRED".to_owned()));
    }
}

mod given_an_overdue_entry {
    use super::*;

    /// e1 of [`setup`] in `todo`, which is checked within 1d, last changed
    /// two days ago.
    fn setup_overdue() -> Env {
        let env = setup();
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
    fn when_entry_next_runs_on_it_then_it_is_not_refused_as_overdue() {
        let env = setup_overdue();

        let run = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Go.",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_entry_next_has_run_on_it_then_it_is_no_longer_overdue() {
        let env = setup_overdue();
        s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Go.",
                "--next-by",
                "agent",
            ],
        );

        let overdue = env.json(&["entry", "list", "--overdue"]);

        assert_eq!(overdue["data"]["entries"].as_array().unwrap().len(), 0);
    }
}

mod given_an_entry_in_doing {
    use super::*;

    /// e1 of [`setup`] moved to `doing` with the next step "Build it.".
    fn setup_doing() -> Env {
        let env = setup();
        env.write(&[
            "entry",
            "status",
            "e1",
            "doing",
            "--next-step",
            "Build it.",
            "--next-by",
            "agent",
        ]);
        env
    }

    #[test]
    fn when_it_finishes_then_its_next_step_is_cleared() {
        let env = setup_doing();

        let done = env.write(&["entry", "status", "e1", "done"]);

        assert_eq!(done["data"]["entry"]["next_step"], Value::Null);
    }

    #[test]
    fn when_it_finishes_with_a_next_step_then_it_is_refused_as_invalid_input() {
        let env = setup_doing();

        let run = s1(
            &env,
            &[
                "entry",
                "status",
                "e1",
                "done",
                "--next-step",
                "x",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_entry_next_runs_after_it_finished_then_it_is_refused_as_invalid_input() {
        let env = setup_doing();
        env.write(&["entry", "status", "e1", "done"]);

        let run = s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Go.",
                "--next-by",
                "agent",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }
}

mod given_an_unfinished_entry_with_no_next_step {
    use super::*;

    /// e1 of [`setup`] with its next step cleared in the tables, as a
    /// database migrated to version 5 holds an entry from before it.
    fn setup_migrated() -> Env {
        let env = setup();
        env.sql(
            "UPDATE entries SET next_step = NULL, next_by = NULL, next_step_changed_at = NULL
              WHERE number = 1",
        );
        env
    }

    mod when_its_title_is_edited {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup_migrated();
            let run = s1(&env, &["entry", "edit", "e1", "--title", "renamed"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_next_step_required() {
            assert_eq!(refusal(&act().1), (1, "NEXT_STEP_REQUIRED".to_owned()));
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
    fn when_entries_are_listed_then_it_shows_no_next_step() {
        let env = setup_migrated();

        let listed = env.ok(&["entry", "list"]).stdout;

        assert!(listed.contains("\n  next: none"), "{listed}");
    }
}

mod given_unfinished_and_waiting_entries {
    use super::*;

    /// e1 of [`setup`], and e2 "decide" in `work`/`needs-human`, which waits
    /// on the human, with the next step "Answer the question." taken by the
    /// human.
    fn setup_waiting() -> Env {
        let env = setup();
        env.write(&[
            "entry",
            "add",
            "decide",
            "--workflow",
            "work",
            "--status",
            "needs-human",
            "--human-note",
            &noted("Please decide."),
            "--next-step",
            "Answer the question.",
            "--next-by",
            "human",
        ]);
        env
    }

    #[test]
    fn when_entries_are_listed_then_each_next_step_is_under_its_entry() {
        let env = setup_waiting();

        let listed = env.ok(&["entry", "list"]).stdout;

        let under = listed
            .lines()
            .zip(listed.lines().skip(1))
            .any(|(entry, next)| entry.starts_with("e1 ") && next == "  next (agent): Draft it.");
        assert!(under, "{listed}");
    }

    #[test]
    fn when_entries_are_listed_as_json_then_each_carries_the_next_step_fields() {
        let env = setup_waiting();

        let listed = env.json(&["entry", "list"]);

        let entry = &listed["data"]["entries"][0];
        let fields = ["next_step", "next_by", "next_step_changed_at", "drifting"];
        let missing: Vec<&str> = fields
            .into_iter()
            .filter(|field| entry.get(field).is_none())
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn when_the_entry_is_shown_then_it_prints_its_next_step_with_its_age() {
        let env = setup_waiting();

        let shown = env.ok(&["entry", "show", "e1"]).stdout;

        assert!(
            shown.contains("  next (agent): Draft it.  (changed or confirmed "),
            "{shown}"
        );
    }

    mod when_the_session_is_resumed {
        use super::*;

        fn act() -> String {
            let env = setup_waiting();
            env.ok(&["session", "resume", "s1", "--harness", "claude-code"])
                .stdout
        }

        #[test]
        fn then_it_prints_the_next_step_of_an_unfinished_entry() {
            assert!(act().contains("    next (agent): Draft it."), "{}", act());
        }

        #[test]
        fn then_it_prints_the_next_step_of_an_entry_waiting_on_the_human() {
            let text = act();
            let waiting = text.split("Waiting on the human:").nth(1).unwrap();
            assert!(
                waiting.contains("    next (human): Answer the question."),
                "{text}"
            );
        }
    }

    #[test]
    fn when_the_session_is_resumed_as_json_then_its_waiting_entries_carry_the_next_step() {
        let env = setup_waiting();

        let resumed = env.json(&["session", "resume", "s1", "--harness", "claude-code"]);

        assert_eq!(
            resumed["data"]["waiting_on_human"][0]["next_step"],
            "Answer the question."
        );
    }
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

/// Runs each advised command as s1 (which a command naming `--session`
/// already does), with "Next." for each `<text>` and `agent` for each
/// `<owner>`, requiring success, then runs `original`, if given, as s1, and
/// returns the last run.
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
        let run = if words.contains(&"--session") {
            let mut all = vec!["--json"];
            all.extend(words);
            env.run(&all)
        } else {
            s1(env, &words)
        };
        assert_eq!(run.code, 0, "{command} failed: {}", run.stdout);
        last = Some(run);
    }
    match original {
        Some(args) => s1(env, args),
        None => last.unwrap(),
    }
}
