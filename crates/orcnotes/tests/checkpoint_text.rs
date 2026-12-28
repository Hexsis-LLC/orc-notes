//! How checkpoint holds and checkpoints read in text: a `CHECKPOINT_PENDING`
//! refusal is a short header and one line per pending item with its first
//! way to settle it, printed once, while its JSON details keep every way; a
//! `FRICTION_PENDING` refusal lists each key once; the checkpoint a
//! session's first write opened is labelled so; and the `--for` refusals of
//! the commands that aren't writes name the session in their advice (spec
//! FR-032, FR-037, FR-038; review finding `checkpoint-advice-and-text`).
//!
//! Every test here turns off the helpers that fill in next steps and settle
//! a session's first checkpoint.

mod support;

use serde_json::Value;
use support::{Env, Run};

const KEY: &str = "shell:quote";

mod given_an_open_checkpoint_with_four_pending_items {
    use super::*;

    fn setup() -> Env {
        open_c2()
    }

    mod when_s1_logs_a_line_in_text {
        use super::*;

        fn act() -> Run {
            let env = setup();
            env.run(&["--session", "s1", "log", "add", "Another line."])
        }

        #[test]
        fn then_its_header_points_at_checkpoint_show_for_every_way() {
            let stderr = act().stderr;
            let header = stderr.lines().next().unwrap_or_default().to_owned();
            assert!(
                header.contains("4 pending items")
                    && header.contains(
                        "every way to settle each is in `orcnotes checkpoint show --session s1`"
                    ),
                "{stderr}"
            );
        }

        #[test]
        fn then_it_prints_one_line_per_pending_item() {
            let stderr = act().stderr;
            let ids: Vec<&str> = stderr
                .lines()
                .filter_map(|line| line.strip_prefix("  c2."))
                .map(|rest| rest.split(' ').next().unwrap_or_default())
                .collect();
            assert_eq!(ids, ["1", "2", "3", "4"], "{stderr}");
        }

        #[test]
        fn then_it_prints_no_detail_lines_repeating_the_items() {
            let stderr = act().stderr;
            assert!(!stderr.contains("\n  items: "), "{stderr}");
        }
    }

    mod when_s1_settles_the_line_item_in_text {
        use super::*;

        fn act() -> Run {
            let env = setup();
            env.run(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.3",
                "--outcome",
                "no-promise",
            ])
        }

        #[test]
        fn then_it_prints_the_item_it_settled() {
            let stdout = act().stdout;
            assert!(
                stdout
                    .lines()
                    .any(|line| line == "Settled c2.3 as no-promise."),
                "{stdout}"
            );
        }

        #[test]
        fn then_it_counts_the_pending_items_and_gives_the_first_items_line() {
            let stdout = act().stdout;
            assert!(
                stdout.contains("c2 has 3 pending items; next: c2.1 [entry_not_updated] e1 "),
                "{stdout}"
            );
        }

        #[test]
        fn then_it_points_at_checkpoint_show_for_all_of_them() {
            let stdout = act().stdout;
            assert!(
                stdout.contains("All of them: `orcnotes checkpoint show --session s1`."),
                "{stdout}"
            );
        }

        #[test]
        fn then_it_prints_no_line_for_the_other_pending_items() {
            let stdout = act().stdout;
            assert!(
                !stdout.contains("c2.2") && !stdout.contains("c2.4"),
                "{stdout}"
            );
        }
    }

    mod when_s1_settles_the_line_item {
        use super::*;

        fn act() -> Value {
            let env = setup();
            env.json(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.3",
                "--outcome",
                "no-promise",
            ])
        }

        #[test]
        fn then_its_checkpoint_still_lists_every_item() {
            let settled = act();
            assert_eq!(
                settled["data"]["checkpoint"]["items"]
                    .as_array()
                    .map(Vec::len),
                Some(4),
                "{settled}"
            );
        }
    }

    mod when_s1_settles_all_but_the_friction_item {
        use super::*;

        fn act() -> Run {
            let env = setup();
            env.ok(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.1",
                "--outcome",
                "no-update-needed",
                "--note",
                "Checked.",
            ]);
            env.ok(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.2",
                "--outcome",
                "still-open",
                "--note",
                "Checked.",
            ]);
            env.run(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.3",
                "--outcome",
                "no-promise",
            ])
        }

        #[test]
        fn then_it_counts_one_pending_item() {
            let stdout = act().stdout;
            assert!(
                stdout.contains("c2 has 1 pending item; next: c2.4 [friction] "),
                "{stdout}"
            );
        }
    }

    mod when_s1_settles_the_last_item {
        use super::*;

        fn act() -> Run {
            let env = setup();
            env.ok(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.1",
                "--outcome",
                "no-update-needed",
                "--note",
                "Checked.",
            ]);
            env.ok(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.2",
                "--outcome",
                "still-open",
                "--note",
                "Checked.",
            ]);
            env.ok(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.3",
                "--outcome",
                "no-promise",
            ]);
            env.run(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c2.4",
                "--outcome",
                "none",
            ])
        }

        #[test]
        fn then_it_says_the_checkpoint_is_fully_settled() {
            let stdout = act().stdout;
            assert!(
                stdout
                    .lines()
                    .any(|line| line == "The checkpoint c2 is fully settled."),
                "{stdout}"
            );
        }
    }

    mod when_s1_logs_a_line {
        use super::*;

        fn act() -> Value {
            let env = setup();
            env.run(&["--json", "--session", "s1", "log", "add", "Another line."])
                .json()
        }

        #[test]
        fn then_each_items_line_ends_with_its_first_way() {
            let refused = act();
            let message = refused["error"]["message"].as_str().unwrap().to_owned();
            let missing: Vec<String> = refused["error"]["details"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|item| {
                    let line = message
                        .lines()
                        .find(|line| {
                            line.starts_with(&format!("  {} [", item["id"].as_str().unwrap()))
                        })
                        .unwrap_or_default();
                    !line.contains(&format!(": `{}`", item["settle"].as_str().unwrap()))
                })
                .map(|item| item["id"].as_str().unwrap().to_owned())
                .collect();
            assert!(missing.is_empty(), "{missing:?} in {message}");
        }

        #[test]
        fn then_the_friction_items_line_also_gives_recorded() {
            let message = act()["error"]["message"].as_str().unwrap().to_owned();
            let line = message
                .lines()
                .find(|line| line.starts_with("  c2.4 [friction]"))
                .unwrap_or_default();
            assert!(
                line.contains("`orcnotes checkpoint settle c2.4 --outcome recorded --session s1`"),
                "{message}"
            );
        }

        #[test]
        fn then_its_message_leaves_out_the_log_lines_other_way() {
            let message = act()["error"]["message"].as_str().unwrap().to_owned();
            assert!(!message.contains("--outcome no-promise"), "{message}");
        }

        #[test]
        fn then_its_details_keep_the_log_lines_other_way() {
            let refused = act();
            let line = refused["error"]["details"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["kind"] == "log_line")
                .unwrap()
                .clone();
            assert_eq!(
                line["alternatives"],
                serde_json::json!([
                    "orcnotes checkpoint settle c2.3 --outcome no-promise --session s1"
                ])
            );
        }
    }
}

mod given_a_friction_key_pending_in_s1 {
    use super::*;

    fn setup() -> Env {
        let env = session_without_helpers();
        settle_first_checkpoint(&env);
        for _ in 0..3 {
            env.ok(&["--session", "s1", "friction", "add", "shell", "--key", KEY]);
        }
        env
    }

    #[test]
    fn when_s1_logs_a_line_in_text_then_it_prints_no_detail_lines_repeating_the_key() {
        let env = setup();

        let stderr = env
            .run(&["--session", "s1", "log", "add", "Another line."])
            .stderr;

        assert!(!stderr.contains("\n  friction: "), "{stderr}");
    }
}

mod given_a_session_whose_first_write_opened_c1 {
    use super::*;

    fn setup() -> Env {
        let env = session_without_helpers();
        env.ok(&["--session", "s1", "log", "add", "First line."]);
        env.ok(&[
            "--session",
            "s1",
            "checkpoint",
            "settle",
            "c1.1",
            "--outcome",
            "no-promise",
        ]);
        env.ok(&[
            "--session",
            "s1",
            "checkpoint",
            "settle",
            "c1.2",
            "--outcome",
            "none",
        ]);
        env
    }

    #[test]
    fn when_checkpoint_list_runs_then_it_labels_c1_as_opened_on_the_sessions_first_write() {
        let env = setup();

        let stdout = env.ok(&["--session", "s1", "checkpoint", "list"]).stdout;

        assert!(
            stdout.contains("(on the session's first write)"),
            "{stdout}"
        );
    }

    #[test]
    fn when_checkpoint_show_names_c1_then_it_labels_it_as_opened_on_the_sessions_first_write() {
        let env = setup();

        let stdout = env
            .ok(&["--session", "s1", "checkpoint", "show", "c1"])
            .stdout;

        assert!(
            stdout.contains("(on the session's first write)"),
            "{stdout}"
        );
    }

    #[test]
    fn when_changes_runs_then_it_labels_c1_as_opened_on_the_sessions_first_write() {
        let env = setup();

        let stdout = env.ok(&["changes", "--since", "1h"]).stdout;

        assert!(
            stdout.contains("(on the session's first write)"),
            "{stdout}"
        );
    }

    #[test]
    fn when_checkpoint_list_runs_in_json_then_c1_still_reads_as_opened_by_the_cadence() {
        let env = setup();

        let listed = env.json(&["--session", "s1", "checkpoint", "list"]);

        assert_eq!(listed["data"]["checkpoints"][0]["opened_reason"], "cadence");
    }
}

mod given_the_session_s1 {
    use super::*;

    fn setup() -> Env {
        session_without_helpers()
    }

    #[test]
    fn when_checkpoint_run_names_it_with_for_then_the_advice_names_the_session() {
        let env = setup();

        let run = env.run(&[
            "--json",
            "--session",
            "s1",
            "--for",
            "i1",
            "checkpoint",
            "run",
        ]);

        assert!(
            message(&run).contains("`orcnotes instructions ack <id> --session s1`"),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_checkpoint_settle_names_it_with_for_then_the_advice_names_the_session() {
        let env = setup();

        let run = env.run(&[
            "--json",
            "--session",
            "s1",
            "--for",
            "i1",
            "checkpoint",
            "settle",
            "c2.1",
            "--outcome",
            "none",
        ]);

        assert!(
            message(&run).contains("`orcnotes instructions ack <id> --session s1`"),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_friction_settle_names_it_with_for_then_the_advice_names_the_session() {
        let env = setup();

        let run = env.run(&[
            "--json",
            "--session",
            "s1",
            "--for",
            "i1",
            "friction",
            "settle",
            KEY,
            "--outcome",
            "dismissed",
            "--reason",
            "x",
        ]);

        assert!(
            message(&run).contains("`orcnotes instructions ack <id> --session s1`"),
            "{}",
            run.stdout
        );
    }
}

/// `init` and the session s1, its start instructions acknowledged, with
/// neither helper on.
fn session_without_helpers() -> Env {
    let mut env = Env::new();
    env.fill_next_steps = false;
    env.settle_first_checkpoints = false;
    env.ok(&["init"]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env.ack_pending("s1");
    env
}

/// Opens s1's first checkpoint with `checkpoint run` and settles its one
/// item, the friction question, as `none`.
fn settle_first_checkpoint(env: &Env) {
    env.ok(&["--session", "s1", "checkpoint", "run"]);
    env.ok(&[
        "--session",
        "s1",
        "checkpoint",
        "settle",
        "c1.1",
        "--outcome",
        "none",
    ]);
}

/// s1, its first checkpoint settled, with e1, its next step older than that
/// checkpoint, named by a line since it last changed, and the open fog item
/// f1; then `checkpoint run` opens c2: c2.1
/// entry_not_updated for e1, c2.2 open_fog for f1, c2.3 the line, and c2.4
/// the friction question.
fn open_c2() -> Env {
    let env = session_without_helpers();
    settle_first_checkpoint(&env);
    env.ok(&[
        "--session",
        "s1",
        "entry",
        "add",
        "Ship it",
        "--workflow",
        "work",
        "--status",
        "todo",
        "--next-step",
        "Write it",
        "--next-by",
        "agent",
    ]);
    env.ok(&["--session", "s1", "fog", "add", "Which DB?"]);
    env.sql(&format!(
        "UPDATE entries SET checked_at = '{0}', updated_at = '{0}', next_step_changed_at = '{0}'
          WHERE number = 1",
        orcnotes_core::clock::seconds_ago(60)
    ));
    env.ok(&[
        "--session",
        "s1",
        "log",
        "add",
        "Looked at e1",
        "--entry",
        "e1",
    ]);
    let opened = env.json(&["--session", "s1", "checkpoint", "run"]);
    assert_eq!(
        opened["checkpoint"]["items"].as_array().unwrap().len(),
        4,
        "{opened}"
    );
    env
}

fn message(run: &Run) -> String {
    run.json()["error"]["message"]
        .as_str()
        .unwrap_or("")
        .to_owned()
}
