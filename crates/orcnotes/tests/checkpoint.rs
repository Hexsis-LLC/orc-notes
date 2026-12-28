//! `orcnotes checkpoint`: a checkpoint opening on a session write, the
//! envelope's `checkpoint` and the text's `Checkpoint c<N> due:` block, the
//! `CHECKPOINT_PENDING` hold and its advice, settling named items with
//! `CHECKPOINT_ITEM_NOT_PENDING` and its advice, `checkpoint run`, `show`,
//! and `list`, the open checkpoint and pending friction in `session
//! resume`, the `Checkpoints` section of `changes`, and the baseline without
//! the every-10 instruction (spec FR-030, FR-032 to FR-041, AC-031 to
//! AC-045).

mod support;

use serde_json::Value;
use support::{Env, Run};

mod given_a_new_workspace {
    use super::*;

    #[test]
    fn when_it_is_initialised_then_it_has_two_baseline_instructions_without_the_routine_check() {
        let env = Env::new();
        env.ok(&["init"]);

        let texts: Vec<String> = env.json(&["instructions", "list"])["data"]["instructions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|instruction| instruction["text"].as_str().unwrap().to_owned())
            .collect();

        assert!(
            texts.len() == 2
                && !texts
                    .iter()
                    .any(|text| text.contains("List the unfinished entries")),
            "{texts:?}"
        );
    }
}

mod given_a_session_with_no_checkpoint {
    use super::*;

    fn setup() -> Env {
        let mut env = Env::new();
        env.settle_first_checkpoints = false;
        env.ok(&["init"]);
        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        env.ack_pending("s1");
        env
    }

    #[test]
    fn when_it_writes_then_the_envelope_names_the_checkpoint_it_opened() {
        let env = setup();

        let envelope = env.write(&["log", "add", "First line."]);

        assert_eq!(envelope["checkpoint"]["id"], "c1");
    }

    mod when_it_writes_in_text {
        use super::*;

        fn act() -> String {
            let env = setup();
            env.ok(&["--session", "s1", "log", "add", "First line."])
                .stdout
        }

        #[test]
        fn then_it_prints_the_checkpoint_due() {
            assert!(act().contains("\nCheckpoint c1 due:\n"), "{}", act());
        }

        #[test]
        fn then_it_prints_each_items_settle_command() {
            let stdout = act();
            assert!(
                stdout.contains("`orcnotes checkpoint settle c1.2 --outcome none --session s1`"),
                "{stdout}"
            );
        }

        #[test]
        fn then_it_prints_creating_the_log_lines_follow_up_before_no_promise() {
            let stdout = act();
            let follow_up = stdout
                .find("`orcnotes checkpoint settle c1.1 --outcome follow-up")
                .unwrap_or(usize::MAX);
            let no_promise = stdout
                .find("`orcnotes checkpoint settle c1.1 --outcome no-promise --session s1`")
                .unwrap_or(usize::MAX);
            assert!(
                follow_up < no_promise && no_promise < usize::MAX,
                "{stdout}"
            );
        }
    }

    #[test]
    fn when_a_write_is_refused_then_the_error_envelope_has_no_checkpoint() {
        let env = setup();

        let envelope = attempt(&env, &["entry", "edit", "e9", "--append", "x"]).json();

        assert_eq!(envelope["checkpoint"], Value::Null);
    }
}

mod given_an_open_checkpoint_with_an_item_of_each_settled_kind {
    use super::*;

    fn setup() -> Env {
        open_c2()
    }

    mod when_s1_logs_a_line {
        use super::*;

        fn act() -> (Env, Run, i64) {
            let env = setup();
            let before = line_count(&env);
            let run = attempt(&env, &["log", "add", "Another line."]);
            (env, run, before)
        }

        #[test]
        fn then_it_exits_1_as_checkpoint_pending() {
            assert_eq!(refusal(&act().1), (1, "CHECKPOINT_PENDING".to_owned()));
        }

        #[test]
        fn then_the_details_list_each_pending_item() {
            let ids: Vec<String> = act().1.json()["error"]["details"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| item["id"].as_str().unwrap().to_owned())
                .collect();
            assert_eq!(ids, ["c2.1", "c2.2", "c2.3", "c2.4", "c2.5"]);
        }

        #[test]
        fn then_no_line_is_written() {
            let (env, _, before) = act();
            assert_eq!(line_count(&env), before);
        }

        #[test]
        fn then_following_the_first_way_of_each_item_lets_the_line_be_written() {
            let (env, run, _) = act();
            let first_ways: Vec<String> = run.json()["error"]["details"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| item["settle"].as_str().unwrap().to_owned())
                .collect();
            let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
            assert!(
                first_ways
                    .iter()
                    .all(|way| message.contains(&format!("`{way}`"))),
                "{message}"
            );

            let again = after(&env, &first_ways, &["log", "add", "Another line."]);

            assert_eq!(again.code, 0, "{}{}", again.stdout, again.stderr);
        }
    }

    mod when_s1_edits_e1_the_subject_of_a_pending_item {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let edited = env.write(&["entry", "edit", "e1", "--append", "Checked again."]);
            (env, edited)
        }

        #[test]
        fn then_the_edit_succeeds() {
            assert_eq!(act().1["ok"], true);
        }

        #[test]
        fn then_its_item_is_settled_as_resolved_with_that_version() {
            let (env, edited) = act();
            let item = item(&env, "c2.1");
            assert_eq!(
                (
                    item["outcome"].clone(),
                    item["settled_by"]["version"].clone()
                ),
                (
                    Value::from("resolved"),
                    edited["data"]["entry"]["version"].clone()
                )
            );
        }
    }

    mod when_a_settled_item_and_the_open_fog_item_are_named_with_no_promise {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            env.write(&["checkpoint", "settle", "c2.5", "--outcome", "none"]);
            let run = attempt(
                &env,
                &[
                    "checkpoint",
                    "settle",
                    "c2.5",
                    "c2.3",
                    "c2.4",
                    "--outcome",
                    "no-promise",
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_checkpoint_item_not_pending() {
            assert_eq!(
                refusal(&act().1),
                (1, "CHECKPOINT_ITEM_NOT_PENDING".to_owned())
            );
        }

        #[test]
        fn then_the_details_name_each_offending_item_with_the_outcomes_its_kind_takes() {
            let offenders: Vec<(String, Value)> = act().1.json()["error"]["details"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    (
                        item["id"].as_str().unwrap().to_owned(),
                        item["outcomes"].clone(),
                    )
                })
                .collect();
            assert_eq!(
                offenders,
                vec![
                    ("c2.5".to_owned(), serde_json::json!(["none", "recorded"])),
                    ("c2.3".to_owned(), serde_json::json!(["still-open"])),
                ]
            );
        }

        #[test]
        fn then_the_log_line_item_stays_pending() {
            let (env, _) = act();
            assert_eq!(item(&env, "c2.4")["state"], "pending");
        }

        #[test]
        fn then_following_its_advice_settles_the_item_left() {
            let (env, run) = act();
            let advice = advised(&run);

            follow(&env, &advice);

            assert_eq!(item(&env, "c2.4")["outcome"], "no-promise");
        }
    }

    mod when_the_friction_item_is_settled_as_recorded_before_any_friction {
        use super::*;

        fn act() -> Run {
            let env = setup();
            attempt(
                &env,
                &["checkpoint", "settle", "c2.5", "--outcome", "recorded"],
            )
        }

        #[test]
        fn then_it_exits_1_as_invalid_input() {
            assert_eq!(refusal(&act()), (1, "INVALID_INPUT".to_owned()));
        }
    }

    #[test]
    fn when_friction_is_recorded_first_then_recorded_settles_the_friction_item() {
        let env = setup();
        env.write(&["friction", "add", "shell", "--key", "shell:quote"]);

        let settled = env.write(&["checkpoint", "settle", "c2.5", "--outcome", "recorded"]);

        assert_eq!(
            settled["data"]["settled"][0]["settled_by"]["friction"][0]["key"],
            "shell:quote"
        );
    }

    mod when_the_log_line_item_is_settled_with_a_follow_up {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            let settled = env.write(&[
                "checkpoint",
                "settle",
                "c2.4",
                "--outcome",
                "follow-up",
                "--follow-up",
                "Check CI",
                "--follow-up-next",
                "Read the CI run",
                "--follow-up-by",
                "agent",
                "--follow-up-workflow",
                "check",
                "--follow-up-status",
                "todo",
            ]);
            (env, settled)
        }

        #[test]
        fn then_it_creates_the_follow_up_entry() {
            assert_eq!(act().1["data"]["follow_ups"][0]["title"], "Check CI");
        }

        #[test]
        fn then_the_line_records_the_follow_up() {
            let (env, settled) = act();
            let lines = env.json(&["--session", "s1", "log"]);
            let line = lines["data"]["log_lines"]
                .as_array()
                .unwrap()
                .iter()
                .find(|line| line["text"] == "Looked at e1")
                .unwrap()
                .clone();
            assert_eq!(
                line["follow_ups"],
                serde_json::json!([settled["data"]["follow_ups"][0]["id"]])
            );
        }

        #[test]
        fn then_the_item_is_settled_as_follow_up() {
            assert_eq!(act().1["data"]["settled"][0]["outcome"], "follow-up");
        }
    }

    mod when_the_log_line_item_is_settled_with_a_follow_up_that_needs_the_human {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = attempt(
                &env,
                &[
                    "checkpoint",
                    "settle",
                    "c2.4",
                    "--outcome",
                    "follow-up",
                    "--follow-up",
                    "Ask about X",
                    "--follow-up-next",
                    "Ask the user",
                    "--follow-up-by",
                    "human",
                    "--follow-up-workflow",
                    "work",
                    "--follow-up-status",
                    "needs-human",
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_invalid_input() {
            assert_eq!(refusal(&act().1), (1, "INVALID_INPUT".to_owned()));
        }

        #[test]
        fn then_the_item_stays_pending() {
            let (env, _) = act();
            assert_eq!(item(&env, "c2.4")["state"], "pending");
        }
    }

    #[test]
    fn when_follow_up_counts_differ_then_it_exits_2() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "checkpoint",
                "settle",
                "c2.4",
                "--outcome",
                "follow-up",
                "--follow-up",
                "Check CI",
                "--follow-up",
                "Check docs",
                "--follow-up-next",
                "Read the CI run",
                "--follow-up-by",
                "agent",
                "--follow-up-workflow",
                "check",
                "--follow-up-status",
                "todo",
            ],
        );

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_follow_up_is_the_outcome_without_follow_ups_then_it_exits_2() {
        let env = setup();

        let run = attempt(
            &env,
            &["checkpoint", "settle", "c2.4", "--outcome", "follow-up"],
        );

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_an_item_is_settled_then_it_isnt_counted_as_a_write() {
        let env = setup();
        let before = write_count(&env);

        env.write(&["checkpoint", "settle", "c2.5", "--outcome", "none"]);

        assert_eq!(write_count(&env), before);
    }

    #[test]
    fn when_an_item_is_settled_with_for_then_it_exits_1_as_invalid_input() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "--for",
                "i1",
                "checkpoint",
                "settle",
                "c2.5",
                "--outcome",
                "none",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_checkpoint_run_runs_then_it_exits_1_as_checkpoint_pending() {
        let env = setup();

        assert_eq!(
            refusal(&attempt(&env, &["checkpoint", "run"])),
            (1, "CHECKPOINT_PENDING".to_owned())
        );
    }

    #[test]
    fn when_s1_closes_then_it_exits_1_as_checkpoint_pending() {
        let env = setup();

        let run = env.run(&["--json", "session", "close", "s1"]);

        assert_eq!(refusal(&run), (1, "CHECKPOINT_PENDING".to_owned()));
    }

    mod when_s1_resumes {
        use super::*;

        fn act() -> String {
            let env = setup();
            env.ok(&["session", "resume", "s1", "--harness", "claude-code"])
                .stdout
        }

        #[test]
        fn then_it_prints_the_open_checkpoints_pending_items() {
            let stdout = act();
            assert!(
                stdout.contains("Open checkpoint c2:")
                    && stdout
                        .contains("`orcnotes checkpoint settle c2.5 --outcome none --session s1`"),
                "{stdout}"
            );
        }
    }

    mod when_checkpoint_show_runs {
        use super::*;

        fn act() -> String {
            let env = setup();
            env.ok(&["--session", "s1", "checkpoint", "show"]).stdout
        }

        #[test]
        fn then_it_names_each_way_to_settle_the_log_line_action_first() {
            let stdout = act();
            let follow_up = stdout
                .find("`orcnotes checkpoint settle c2.4 --outcome follow-up --follow-up <title>")
                .unwrap_or(usize::MAX);
            let no_promise = stdout
                .find("`orcnotes checkpoint settle c2.4 --outcome no-promise --session s1`")
                .unwrap_or(usize::MAX);
            assert!(
                follow_up < no_promise && no_promise < usize::MAX,
                "{stdout}"
            );
        }

        #[test]
        fn then_it_prints_each_items_kind_and_subject() {
            let stdout = act();
            assert!(
                stdout.contains("- c2.1 [entry_not_updated] e1")
                    && stdout.contains("- c2.3 [open_fog] f1"),
                "{stdout}"
            );
        }
    }
}

mod given_a_friction_key_pending_in_s1 {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        for _ in 0..3 {
            env.write(&["friction", "add", "shell", "--key", "shell:quote"]);
        }
        env
    }

    #[test]
    fn when_s1_resumes_then_it_prints_the_pending_key_with_its_settle_command() {
        let env = setup();

        let stdout = env
            .ok(&["session", "resume", "s1", "--harness", "claude-code"])
            .stdout;

        assert!(
            stdout.contains("Pending friction:")
                && stdout.contains(
                    "`orcnotes friction settle shell:quote --outcome surfaced --note <text> --session s1`"
                ),
            "{stdout}"
        );
    }

    #[test]
    fn when_checkpoint_run_runs_then_it_exits_1_as_friction_pending() {
        let env = setup();

        assert_eq!(
            refusal(&attempt(&env, &["checkpoint", "run"])),
            (1, "FRICTION_PENDING".to_owned())
        );
    }
}

mod given_a_session_whose_checkpoints_are_settled {
    use super::*;

    /// s1's first checkpoint, c1, settled when it started, then c2 from
    /// `checkpoint run`, settled with `none`.
    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&["checkpoint", "run"]);
        env.write(&["checkpoint", "settle", "c2.1", "--outcome", "none"]);
        env
    }

    #[test]
    fn when_checkpoint_list_runs_then_it_lists_each_with_when_it_was_settled() {
        let env = setup();

        let listed = env.json(&["--session", "s1", "checkpoint", "list"]);

        let settled: Vec<(String, bool)> = listed["data"]["checkpoints"]
            .as_array()
            .unwrap()
            .iter()
            .map(|checkpoint| {
                (
                    checkpoint["id"].as_str().unwrap().to_owned(),
                    checkpoint["settled_at"].is_string(),
                )
            })
            .collect();
        assert_eq!(
            settled,
            vec![("c1".to_owned(), true), ("c2".to_owned(), true)]
        );
    }

    #[test]
    fn when_checkpoint_show_names_c2_then_it_prints_its_settled_item() {
        let env = setup();

        let stdout = env
            .ok(&["--session", "s1", "checkpoint", "show", "c2"])
            .stdout;

        assert!(stdout.contains("settled as none"), "{stdout}");
    }

    #[test]
    fn when_changes_runs_then_its_checkpoints_section_lists_the_opening_and_the_settled_item() {
        let env = setup();

        let stdout = env.ok(&["changes", "--since", "1h"]).stdout;

        assert!(
            stdout.contains("Checkpoints:")
                && stdout.contains("opened c2")
                && stdout.contains("c2.1 [friction]"),
            "{stdout}"
        );
    }

    #[test]
    fn when_checkpoint_run_runs_then_it_opens_c3_at_once() {
        let env = setup();

        let opened = env.write(&["checkpoint", "run"]);

        assert_eq!(opened["checkpoint"]["id"], "c3");
    }
}

/// s1, whose first checkpoint is settled, with e1, its next step older than
/// that checkpoint, named by a line since it last changed, e2 with no next step, the open fog item f1, and the line;
/// then `checkpoint run` opens c2: c2.1 entry_not_updated for e1, c2.2
/// next_step_missing for e2, c2.3 open_fog for f1, c2.4 the line, and c2.5
/// the friction question.
fn open_c2() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Ship it",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env.write(&[
        "entry",
        "add",
        "Plan it",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env.write(&["fog", "add", "Which DB?"]);
    let minute_ago = orcnotes_core::clock::seconds_ago(60);
    env.sql(&format!(
        "UPDATE entries SET checked_at = '{minute_ago}', updated_at = '{minute_ago}',
                next_step_changed_at = '{minute_ago}' WHERE number = 1;
         UPDATE entries SET next_step = NULL, next_by = NULL WHERE number = 2;"
    ));
    env.write(&["log", "add", "Looked at e1", "--entry", "e1"]);
    let opened = env.write(&["checkpoint", "run"]);
    assert_eq!(opened["checkpoint"]["id"], "c2", "{opened}");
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

/// Each `orcnotes ...` command quoted in a refusal's message, in order.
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

/// Runs each advised command, requiring success, with a value for each
/// placeholder: text, an owner, a title, and the `check` workflow's `todo`.
fn follow(env: &Env, advice: &[String]) {
    assert!(!advice.is_empty(), "the refusal gave no advice");
    for command in advice {
        let mut words = vec!["--json"];
        words.extend(command.split_whitespace().skip(1).map(|word| match word {
            "<text>" => "following the advice",
            "<owner>" => "agent",
            "<title>" => "Follow the advice up",
            "<workflow>" => "check",
            "<status>" => "todo",
            word => word,
        }));
        let run = env.run(&words);
        assert_eq!(
            run.code, 0,
            "advised `{command}` failed: {}{}",
            run.stdout, run.stderr
        );
    }
}

/// [`follow`], then runs `args` as s1.
fn after(env: &Env, advice: &[String], args: &[&str]) -> Run {
    follow(env, advice);
    attempt(env, args)
}

/// Item `id` of s1's checkpoint c2, as `checkpoint show c2` gives it.
fn item(env: &Env, id: &str) -> Value {
    env.json(&["--session", "s1", "checkpoint", "show", "c2"])["data"]["checkpoint"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == id)
        .unwrap()
        .clone()
}

fn line_count(env: &Env) -> i64 {
    env.json(&["--session", "s1", "log", "--limit", "1000"])["data"]["log_lines"]
        .as_array()
        .unwrap()
        .len() as i64
}

fn write_count(env: &Env) -> i64 {
    env.json(&["session", "list"])["data"]["sessions"][0]["write_count"]
        .as_i64()
        .unwrap()
}
