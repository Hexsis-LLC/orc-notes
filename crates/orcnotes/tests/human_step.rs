//! A next step the human takes sits on a status that needs the human
//! (issue #54; retro-findings FR-026 to FR-030, AC-007): every command that
//! gives one elsewhere is refused with `HUMAN_STEP_NEEDS_HUMAN_STATUS`, with
//! advice that works, and so is a workflow change that would move one out.

mod support;

use support::{Env, Run, noted};

/// Session s1, with next steps left for each command to give, holding e1
/// "ship" in `work`/`doing` with the agent's next step.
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
        "doing",
        "--next-step",
        "Build it.",
        "--next-by",
        "agent",
    ]);
    env
}

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn code(run: &Run) -> String {
    run.json()["error"]["code"]
        .as_str()
        .unwrap_or("")
        .to_owned()
}

/// The backticked commands of a refusal's message, in order.
fn advised(run: &Run) -> Vec<String> {
    run.json()["error"]["message"]
        .as_str()
        .unwrap()
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with("orcnotes "))
        .map(str::to_owned)
        .collect()
}

mod given_an_entry_in_doing {
    use super::*;

    mod when_entry_next_gives_the_human_its_next_step {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = s1(
                &env,
                &[
                    "entry",
                    "next",
                    "e1",
                    "--next-step",
                    "Install it.",
                    "--next-by",
                    "human",
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_human_step_needs_human_status() {
            assert_eq!(code(&act().1), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
        }

        #[test]
        fn then_it_names_needs_human_as_reachable() {
            let (_env, run) = act();
            assert_eq!(
                run.json()["error"]["details"]["reachable"],
                serde_json::json!(["needs-human"])
            );
        }

        #[test]
        fn then_the_entry_keeps_the_agents_next_step() {
            let (env, _run) = act();
            assert_eq!(
                env.json(&["entry", "show", "e1"])["data"]["entry"]["next_by"],
                "agent"
            );
        }

        #[test]
        fn then_following_its_advice_puts_the_humans_step_in_needs_human() {
            let (env, run) = act();
            let note = env.outside().join("human-step-note.md");
            std::fs::write(&note, noted("Install the release.")).unwrap();
            let note = note.to_str().unwrap().to_owned();
            for command in advised(&run) {
                // The advice quotes the step for the shell (agent-friction
                // FR-011), so it's split as a shell splits it.
                let words: Vec<String> = support::shell_words(&command)
                    .into_iter()
                    .skip(1)
                    .map(|word| match word.as_str() {
                        "<path>" => note.clone(),
                        "<text>" => "Install it.".to_owned(),
                        _ => word,
                    })
                    .collect();
                let mut all = vec!["--json".to_owned()];
                all.extend(words);
                let all: Vec<&str> = all.iter().map(String::as_str).collect();
                let followed = env.run(&all);
                assert_eq!(followed.code, 0, "{command}: {}", followed.stdout);
            }
            let shown = env.json(&["entry", "show", "e1"]);
            assert_eq!(
                (
                    shown["data"]["entry"]["status"].clone(),
                    shown["data"]["entry"]["next_by"].clone()
                ),
                (serde_json::json!("needs-human"), serde_json::json!("human"))
            );
        }
    }

    #[test]
    fn when_entry_edit_gives_the_human_its_next_step_then_it_is_refused() {
        let env = setup();
        let run = s1(
            &env,
            &[
                "entry",
                "edit",
                "e1",
                "--next-step",
                "Install it.",
                "--next-by",
                "human",
            ],
        );
        assert_eq!(code(&run), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
    }

    #[test]
    fn when_entry_status_moves_it_to_waiting_with_the_humans_step_then_it_is_refused() {
        let env = setup();
        let run = s1(
            &env,
            &[
                "entry",
                "status",
                "e1",
                "waiting",
                "--next-step",
                "Install it.",
                "--next-by",
                "human",
            ],
        );
        assert_eq!(code(&run), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
    }

    #[test]
    fn when_entry_status_moves_it_to_needs_human_with_the_humans_step_then_it_moves() {
        let env = setup();
        let run = s1(
            &env,
            &[
                "entry",
                "status",
                "e1",
                "needs-human",
                "--human-note",
                &noted("Install the release."),
                "--next-step",
                "Install it.",
                "--next-by",
                "human",
            ],
        );
        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_entry_workflow_moves_it_with_the_humans_step_outside_needs_human_then_it_is_refused() {
        let env = setup();
        let run = s1(
            &env,
            &[
                "entry",
                "workflow",
                "e1",
                "check",
                "--status",
                "doing",
                "--next-step",
                "Install it.",
                "--next-by",
                "human",
            ],
        );
        assert_eq!(code(&run), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
    }
}

mod given_a_session_with_next_steps_left_to_each_command {
    use super::*;

    #[test]
    fn when_an_entry_is_added_in_todo_with_the_humans_step_then_it_is_refused() {
        let env = setup();
        let run = s1(
            &env,
            &[
                "entry",
                "add",
                "ask",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                "Decide.",
                "--next-by",
                "human",
            ],
        );
        assert_eq!(code(&run), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
    }

    #[test]
    fn when_a_fog_item_is_promoted_in_todo_with_the_humans_step_then_it_is_refused() {
        let env = setup();
        env.write(&["fog", "add", "Unknown"]);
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
                "--next-step",
                "Decide.",
                "--next-by",
                "human",
            ],
        );
        assert_eq!(code(&run), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
    }

    #[test]
    fn when_a_log_line_creates_a_follow_up_with_the_humans_step_then_it_is_refused() {
        let env = setup();
        let run = s1(
            &env,
            &[
                "log",
                "add",
                "The user will review it",
                "--follow-up",
                "Review",
                "--follow-up-next",
                "Review it.",
                "--follow-up-by",
                "human",
                "--follow-up-workflow",
                "work",
                "--follow-up-status",
                "todo",
            ],
        );
        assert_eq!(code(&run), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
    }
}

mod given_an_entry_waiting_on_the_human {
    use super::*;

    /// [`setup`], with e1 moved to `needs-human` with the human's step.
    pub(super) fn waiting() -> Env {
        let env = setup();
        env.write(&[
            "entry",
            "status",
            "e1",
            "needs-human",
            "--human-note",
            &noted("Install the release."),
            "--next-step",
            "Install it.",
            "--next-by",
            "human",
        ]);
        env
    }

    mod when_needs_human_stops_needing_the_human {
        use super::*;

        fn act() -> (Env, Run) {
            let env = waiting();
            let run = s1(
                &env,
                &[
                    "workflow",
                    "status",
                    "set",
                    "work",
                    "needs-human",
                    "--not-needs-human",
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_is_refused_naming_the_entry() {
            let (_env, run) = act();
            assert_eq!(
                (
                    code(&run),
                    run.json()["error"]["details"]["entries"][0]["id"].clone()
                ),
                (
                    "HUMAN_STEP_NEEDS_HUMAN_STATUS".to_owned(),
                    serde_json::json!("e1")
                )
            );
        }

        #[test]
        fn then_following_its_advice_lets_the_change_through() {
            let (env, run) = act();
            for command in advised(&run) {
                let words: Vec<String> = command
                    .split_whitespace()
                    .skip(1)
                    .map(|word| match word {
                        "<text>" => "Install it myself.".to_owned(),
                        word => word.to_owned(),
                    })
                    .collect();
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                let followed = env.run(&words);
                assert_eq!(followed.code, 0, "{command}: {}", followed.stderr);
            }
            let again = s1(
                &env,
                &[
                    "workflow",
                    "status",
                    "set",
                    "work",
                    "needs-human",
                    "--not-needs-human",
                ],
            );
            assert_eq!(again.code, 0, "{}", again.stdout);
        }
    }

    #[test]
    fn when_its_status_merges_into_doing_then_it_is_refused() {
        let env = waiting();
        let run = s1(
            &env,
            &[
                "workflow",
                "status",
                "merge",
                "work",
                "needs-human",
                "--into",
                "doing",
                "--reason",
                "Folding statuses.",
            ],
        );
        assert_eq!(code(&run), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
    }

    #[test]
    fn when_its_entries_move_to_doing_then_it_is_refused() {
        let env = waiting();
        let run = s1(
            &env,
            &[
                "workflow",
                "move-entries",
                "--from",
                "work:needs-human",
                "--to",
                "work:doing",
                "--reason",
                "Moving them back.",
            ],
        );
        assert_eq!(code(&run), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
    }
}

mod given_an_entry_waiting_on_the_human_in_a_status_being_removed {
    use super::*;

    #[test]
    fn when_needs_human_is_removed_moving_it_to_doing_then_it_is_refused() {
        let env = given_an_entry_waiting_on_the_human::waiting();
        let run = s1(
            &env,
            &[
                "workflow",
                "status",
                "remove",
                "work",
                "needs-human",
                "--move-to",
                "doing",
                "--reason",
                "Dropping the status.",
            ],
        );
        assert_eq!(code(&run), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
    }
}

mod given_an_entry_waiting_on_the_human_in_a_workflow_being_deleted {
    use super::*;

    /// [`setup`], with a workflow `w2` whose `ask` status needs the human,
    /// and e2 there with the human's step.
    fn waiting_in_w2() -> Env {
        let env = setup();
        env.write(&["workflow", "create", "w2"]);
        env.write(&["workflow", "status", "add", "w2", "shut", "--group", "done"]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "w2",
            "--from",
            "any",
            "--to",
            "shut",
        ]);
        env.write(&[
            "workflow",
            "status",
            "add",
            "w2",
            "ask",
            "--group",
            "waiting",
            "--needs-human",
        ]);
        env.write(&[
            "entry",
            "add",
            "question",
            "--workflow",
            "w2",
            "--status",
            "ask",
            "--human-note",
            &noted("Answer the question."),
            "--next-step",
            "Answer it.",
            "--next-by",
            "human",
        ]);
        env
    }

    #[test]
    fn when_the_workflow_is_deleted_moving_it_to_doing_then_it_is_refused() {
        let env = waiting_in_w2();
        let run = s1(
            &env,
            &[
                "workflow",
                "delete",
                "w2",
                "--move-to",
                "work:doing",
                "--reason",
                "Folding workflows.",
            ],
        );
        assert_eq!(code(&run), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
    }
}

mod given_a_finished_entry {
    use super::*;

    /// [`setup`], with e1 finished.
    fn finished() -> Env {
        let env = setup();
        env.write(&["entry", "status", "e1", "done"]);
        env
    }

    #[test]
    fn when_it_is_reopened_with_the_humans_step_then_it_is_refused() {
        let run = s1(
            &finished(),
            &[
                "entry",
                "reopen",
                "e1",
                "--reason",
                "It failed.",
                "--next-step",
                "Check it.",
                "--next-by",
                "human",
            ],
        );
        assert_eq!(code(&run), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
    }
}

mod given_a_deleted_entry_still_in_doing_from_before_the_guards {
    use super::*;

    #[test]
    fn when_it_is_restored_with_the_humans_step_then_it_is_refused() {
        let env = setup();
        env.sql(
            "UPDATE entries SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE number = 1;",
        );
        let run = s1(
            &env,
            &[
                "entry",
                "restore",
                "e1",
                "--reason",
                "Needed after all.",
                "--next-step",
                "Check it.",
                "--next-by",
                "human",
            ],
        );
        assert_eq!(code(&run), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
    }
}

mod given_a_log_line_a_checkpoint_raised {
    use super::*;

    #[test]
    fn when_it_is_settled_with_a_follow_up_the_human_takes_then_it_is_refused() {
        let env = setup();
        env.write(&["log", "add", "Will ask the owner."]);
        let opened = s1(&env, &["checkpoint", "run"]);
        let item = opened.json()["data"]["checkpoint"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["kind"] == serde_json::json!("log_line"))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let run = s1(
            &env,
            &[
                "checkpoint",
                "settle",
                &item,
                "--outcome",
                "follow-up",
                "--follow-up",
                "Ask the owner",
                "--follow-up-next",
                "Answer it.",
                "--follow-up-by",
                "human",
                "--follow-up-workflow",
                "work",
                "--follow-up-status",
                "todo",
            ],
        );
        assert_eq!(code(&run), "HUMAN_STEP_NEEDS_HUMAN_STATUS");
    }
}

mod given_an_entry_whose_human_step_was_misplaced_before_the_rule {
    use super::*;

    #[test]
    fn when_an_unrelated_write_touches_it_then_it_goes_through() {
        let env = setup();
        env.sql("UPDATE entries SET next_by = 'human' WHERE number = 1;");
        let run = s1(&env, &["entry", "edit", "e1", "--append", "More detail."]);
        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}
