//! Deadlines through the CLI (wake-triggers-deadlines FR-012 to FR-019,
//! AC-006 to AC-008): `entry add --deadline`, `entry deadline set|clear`,
//! `workspace set --deadline-warning`, the deadline items' outcomes, and
//! the deadline in `entry show`, `entry list`, `workspace show`, and
//! `session show`. Tests shift time by moving stored times, never a sleep.

mod support;

use serde_json::Value;
use support::{Env, Run};

/// Session s1 holding e1 "Ship the release" in `work`/`doing`.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Ship the release",
        "--workflow",
        "work",
        "--status",
        "doing",
    ]);
    env
}

/// Runs `args` as s1 with `--json`, whatever its outcome.
fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn e1(env: &Env) -> Value {
    env.json(&["entry", "show", "e1"])["data"]["entry"].clone()
}

fn set_e1(env: &Env, when: &str) -> Value {
    env.write(&["entry", "deadline", "set", "e1", when])
}

/// Moves e1's deadline to `offset` from now, such as `+1 day`, in the
/// tables.
fn deadline_in(env: &Env, offset: &str) {
    env.sql(&format!(
        "UPDATE entries SET deadline_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '{offset}')
          WHERE number = 1;"
    ));
}

/// The exit code and the error code `run` printed, if it printed JSON.
fn error_code(run: &Run) -> (i32, Option<String>) {
    let code = serde_json::from_str::<Value>(&run.stdout)
        .ok()
        .and_then(|out| out["error"]["code"].as_str().map(str::to_owned));
    (run.code, code)
}

mod given_an_entry_without_a_deadline {
    use super::*;

    #[test]
    fn when_a_deadline_of_3d_is_set_then_it_has_one() {
        let env = setup();

        set_e1(&env, "3d");

        assert!(e1(&env)["deadline_at"].is_string());
    }

    #[test]
    fn when_a_deadline_is_set_then_its_state_is_later() {
        let env = setup();

        set_e1(&env, "3d");

        assert_eq!(e1(&env)["deadline_state"], "later");
    }

    #[test]
    fn when_it_is_cleared_then_it_is_refused_as_no_change() {
        let env = setup();

        let run = s1(
            &env,
            &["entry", "deadline", "clear", "e1", "--reason", "No date."],
        );

        assert_eq!(error_code(&run), (1, Some("NO_CHANGE".to_owned())));
    }

    #[test]
    fn when_a_deadline_past_the_last_storable_time_is_set_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let run = s1(&env, &["entry", "deadline", "set", "e1", "99999999d"]);

        assert_eq!(error_code(&run), (1, Some("INVALID_INPUT".to_owned())));
    }

    #[test]
    fn when_it_is_cleared_without_a_reason_then_it_exits_2() {
        let env = setup();

        let run = s1(&env, &["entry", "deadline", "clear", "e1"]);

        assert_eq!(run.code, 2);
    }

    #[test]
    fn then_entry_show_prints_no_deadline() {
        let env = setup();

        let text = env.ok(&["entry", "show", "e1"]).stdout;

        assert!(!text.contains("deadline"), "{text}");
    }
}

mod given_an_entry_with_a_deadline {
    use super::*;

    const AT: &str = "2099-06-01T09:00:00.000Z";

    fn setup_with() -> Env {
        let env = setup();
        set_e1(&env, AT);
        env
    }

    #[test]
    fn when_it_is_moved_without_a_reason_then_it_is_refused_as_reason_required() {
        let env = setup_with();

        let run = s1(&env, &["entry", "deadline", "set", "e1", "2099-07-01"]);

        assert_eq!(error_code(&run), (1, Some("REASON_REQUIRED".to_owned())));
    }

    #[test]
    fn when_it_is_moved_without_a_reason_then_the_refusal_gives_the_command_with_one() {
        let env = setup_with();

        let run = s1(&env, &["entry", "deadline", "set", "e1", "2099-07-01"]);

        assert!(
            run.json()["error"]["message"].as_str().unwrap().contains(
                "`orcnotes entry deadline set e1 2099-07-01 --reason <text> --session s1`"
            ),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_it_is_moved_with_a_reason_then_it_has_the_new_deadline() {
        let env = setup_with();

        env.write(&[
            "entry",
            "deadline",
            "set",
            "e1",
            "2099-07-01",
            "--reason",
            "The launch moved.",
        ]);

        assert_eq!(e1(&env)["deadline_at"], "2099-07-01T00:00:00.000Z");
    }

    #[test]
    fn when_the_same_deadline_is_set_again_then_it_is_refused_as_no_change() {
        let env = setup_with();

        let run = s1(
            &env,
            &["entry", "deadline", "set", "e1", AT, "--reason", "Again."],
        );

        assert_eq!(error_code(&run), (1, Some("NO_CHANGE".to_owned())));
    }

    #[test]
    fn when_it_is_cleared_with_a_reason_then_it_has_none() {
        let env = setup_with();

        env.write(&[
            "entry",
            "deadline",
            "clear",
            "e1",
            "--reason",
            "No date any more.",
        ]);

        assert_eq!(e1(&env)["deadline_at"], Value::Null);
    }

    #[test]
    fn when_it_is_shown_then_it_prints_the_deadline_with_how_far_it_is() {
        let env = setup_with();

        let text = env.ok(&["entry", "show", "e1"]).stdout;

        assert!(text.contains(&format!("deadline {AT} (in ")), "{text}");
    }

    #[test]
    fn when_it_is_listed_then_the_list_prints_the_deadline() {
        let env = setup_with();

        let text = env.ok(&["entry", "list"]).stdout;

        assert!(text.contains(&format!("deadline {AT} (in ")), "{text}");
    }

    #[test]
    fn when_it_is_within_the_warning_then_entry_show_marks_it_near() {
        let env = setup_with();
        deadline_in(&env, "+1 day");

        let text = env.ok(&["entry", "show", "e1"]).stdout;

        assert!(text.contains(", near)"), "{text}");
    }

    #[test]
    fn when_it_has_passed_then_entry_show_marks_it_passed() {
        let env = setup_with();
        deadline_in(&env, "-3 hours");

        let text = env.ok(&["entry", "show", "e1"]).stdout;

        assert!(text.contains("(passed 3h ago)"), "{text}");
    }

    #[test]
    fn when_it_finishes_then_entry_show_prints_it_met() {
        let env = setup_with();
        env.write(&["entry", "status", "e1", "done"]);

        let text = env.ok(&["entry", "show", "e1"]).stdout;

        assert!(text.contains(&format!("deadline {AT} (met)")), "{text}");
    }
}

mod given_a_finished_entry {
    use super::*;

    #[test]
    fn when_a_deadline_is_set_then_it_is_refused_as_invalid_input() {
        let env = setup();
        env.write(&["entry", "status", "e1", "done"]);

        let run = s1(&env, &["entry", "deadline", "set", "e1", "3d"]);

        assert_eq!(error_code(&run), (1, Some("INVALID_INPUT".to_owned())));
    }

    #[test]
    fn when_a_deadline_is_set_then_the_refusals_reopen_command_names_the_acting_session() {
        let env = setup();
        env.write(&["entry", "status", "e1", "done"]);

        let run = s1(&env, &["entry", "deadline", "set", "e1", "3d"]);
        let message = run.json()["error"]["message"].as_str().unwrap().to_owned();

        assert!(
            message.contains("`orcnotes entry reopen e1 --reason <text>")
                && message.contains("--session s1`"),
            "{message}"
        );
    }
}

mod given_a_new_entry {
    use super::*;

    #[test]
    fn when_it_is_added_with_a_deadline_then_it_has_it() {
        let env = setup();

        let added = env.write(&[
            "entry",
            "add",
            "Write the notes",
            "--workflow",
            "work",
            "--status",
            "doing",
            "--deadline",
            "2099-06-01",
        ]);

        assert_eq!(
            added["data"]["entry"]["deadline_at"],
            "2099-06-01T00:00:00.000Z"
        );
    }

    #[test]
    fn when_it_is_added_with_a_deadline_past_the_last_storable_time_then_it_is_refused_as_invalid_input()
     {
        let env = setup();

        let run = s1(
            &env,
            &env.args_with_next_step(&[
                "entry",
                "add",
                "Write the notes",
                "--workflow",
                "work",
                "--status",
                "doing",
                "--deadline",
                "99999999d",
            ]),
        );

        assert_eq!(error_code(&run), (1, Some("INVALID_INPUT".to_owned())));
    }

    #[test]
    fn when_it_is_added_with_a_past_deadline_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let run = s1(
            &env,
            &env.args_with_next_step(&[
                "entry",
                "add",
                "Write the notes",
                "--workflow",
                "work",
                "--status",
                "doing",
                "--deadline",
                "2020-01-01",
            ]),
        );

        assert_eq!(error_code(&run), (1, Some("INVALID_INPUT".to_owned())));
    }
}

mod given_the_deadline_warning {
    use super::*;

    #[test]
    fn when_it_is_set_to_1d_with_the_users_words_then_workspace_show_prints_it() {
        let env = setup();
        env.write(&[
            "workspace",
            "set",
            "--deadline-warning",
            "1d",
            "--user-said",
            "Warn me a day before.",
        ]);

        let text = env.ok(&["workspace", "show"]).stdout;

        assert!(text.contains("deadline warning: 1d"), "{text}");
    }

    #[test]
    fn when_it_is_set_past_ten_years_then_it_is_refused_as_invalid_input() {
        let env = setup();

        let run = s1(
            &env,
            &[
                "workspace",
                "set",
                "--deadline-warning",
                "3651d",
                "--user-said",
                "Warn me forever.",
            ],
        );

        assert_eq!(error_code(&run), (1, Some("INVALID_INPUT".to_owned())));
    }

    #[test]
    fn when_it_is_set_to_ten_years_then_workspace_show_prints_it() {
        let env = setup();
        env.write(&[
            "workspace",
            "set",
            "--deadline-warning",
            "3650d",
            "--user-said",
            "Warn me a decade before.",
        ]);

        let text = env.ok(&["workspace", "show"]).stdout;

        assert!(text.contains("deadline warning: 3650d"), "{text}");
    }

    #[test]
    fn when_it_is_set_without_the_users_words_then_it_exits_2() {
        let env = setup();

        let run = s1(&env, &["workspace", "set", "--deadline-warning", "1d"]);

        assert_eq!(run.code, 2);
    }

    #[test]
    fn when_it_is_set_without_the_users_words_then_the_usage_line_names_it() {
        let env = setup();

        let run = env.run(&[
            "--session",
            "s1",
            "workspace",
            "set",
            "--deadline-warning",
            "1d",
        ]);

        assert!(
            usage_flags(&run.stderr).contains(&"--deadline-warning".to_owned()),
            "{}",
            run.stderr
        );
    }

    #[test]
    fn when_workspace_set_help_runs_then_its_usage_line_names_both_deadline_warning_flags() {
        let env = setup();

        let run = env.run(&["workspace", "set", "--help"]);

        let flags = usage_flags(&run.stdout);
        assert!(
            flags.contains(&"--deadline-warning".to_owned())
                && flags.contains(&"--clear-deadline-warning".to_owned()),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_it_was_never_set_then_workspace_show_prints_its_default() {
        let env = setup();

        let text = env.ok(&["workspace", "show"]).stdout;

        assert!(text.contains("deadline warning: 2d (default)"), "{text}");
    }

    #[test]
    fn when_it_is_set_to_1d_then_a_deadline_36h_away_is_later() {
        let env = setup();
        env.write(&[
            "workspace",
            "set",
            "--deadline-warning",
            "1d",
            "--user-said",
            "Warn me a day before.",
        ]);
        set_e1(&env, "2099-06-01");
        deadline_in(&env, "+36 hours");

        assert_eq!(e1(&env)["deadline_state"], "later");
    }
}

mod given_a_deadline_inside_the_warning {
    use super::*;

    /// e1 with a deadline a day away, and a checkpoint run.
    fn checkpoint() -> (Env, Value) {
        let env = setup();
        set_e1(&env, "1d");
        let run = env.write(&["checkpoint", "run"]);
        (env, run["data"]["checkpoint"].clone())
    }

    fn near_item(checkpoint: &Value) -> Value {
        checkpoint["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["kind"] == "deadline_near")
            .cloned()
            .expect("the checkpoint raised deadline_near")
    }

    #[test]
    fn when_a_checkpoint_runs_then_it_raises_deadline_near_about_e1() {
        let (_env, checkpoint) = checkpoint();

        assert_eq!(near_item(&checkpoint)["subject"], "e1");
    }

    #[test]
    fn when_the_item_is_settled_on_track_with_a_note_then_it_is_settled_on_track() {
        let (env, checkpoint) = checkpoint();
        let id = near_item(&checkpoint)["id"].as_str().unwrap().to_owned();

        let settled = env.write(&[
            "checkpoint",
            "settle",
            &id,
            "--outcome",
            "on-track",
            "--note",
            "On plan.",
        ]);

        assert_eq!(settled["data"]["settled"][0]["outcome"], "on-track");
    }

    #[test]
    fn when_the_deadline_is_moved_then_the_item_is_resolved() {
        let (env, checkpoint) = checkpoint();
        let id = near_item(&checkpoint)["id"].as_str().unwrap().to_owned();
        env.write(&[
            "entry",
            "deadline",
            "set",
            "e1",
            "5d",
            "--reason",
            "The review moved.",
        ]);

        let shown = env.json(&["checkpoint", "show", "--session", "s1"]);

        let item = shown["data"]["checkpoint"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == id.as_str())
            .cloned()
            .unwrap();
        assert_eq!(item["outcome"], "resolved");
    }
}

mod given_a_deadline_that_has_passed {
    use super::*;

    #[test]
    fn when_a_checkpoint_runs_then_it_raises_deadline_passed_about_e1() {
        let env = setup();
        set_e1(&env, "1d");
        deadline_in(&env, "-1 hour");

        let run = env.write(&["checkpoint", "run"]);

        let kinds: Vec<&str> = run["data"]["checkpoint"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["subject"] == "e1")
            .map(|item| item["kind"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["deadline_passed"]);
    }

    #[test]
    fn when_the_item_is_settled_still_needed_with_a_note_then_it_is_settled_still_needed() {
        let env = setup();
        set_e1(&env, "1d");
        deadline_in(&env, "-1 hour");
        let run = env.write(&["checkpoint", "run"]);
        let id = run["data"]["checkpoint"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["kind"] == "deadline_passed")
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();

        let settled = env.write(&[
            "checkpoint",
            "settle",
            &id,
            "--outcome",
            "still-needed",
            "--note",
            "Ship it tomorrow.",
        ]);

        assert_eq!(settled["data"]["settled"][0]["outcome"], "still-needed");
    }
}

mod given_a_session_with_a_near_deadline {
    use super::*;

    fn setup_near() -> Env {
        let env = setup();
        set_e1(&env, "1d");
        env
    }

    #[test]
    fn when_it_is_shown_then_its_json_lists_the_deadline() {
        let env = setup_near();

        let shown = env.json(&["session", "show", "s1"]);

        assert_eq!(
            (
                shown["data"]["deadlines"][0]["entry"].clone(),
                shown["data"]["deadlines"][0]["deadline_state"].clone()
            ),
            (Value::from("e1"), Value::from("near"))
        );
    }

    #[test]
    fn when_it_is_shown_then_its_text_lists_the_deadline_under_deadlines() {
        let env = setup_near();

        let text = env.ok(&["session", "show", "s1"]).stdout;

        let listed = text
            .split("Deadlines:\n")
            .nth(1)
            .and_then(|rest| rest.lines().next())
            .unwrap_or_default();
        assert!(
            listed.starts_with("  e1  Ship the release  deadline ") && listed.ends_with(", near)"),
            "{text}"
        );
    }

    #[test]
    fn when_it_is_resumed_then_its_text_lists_the_deadline_under_deadlines() {
        let env = setup_near();

        let resumed = env
            .ok(&["session", "resume", "s1", "--harness", "claude-code"])
            .stdout;

        assert!(
            resumed.contains("Deadlines:\n  e1  Ship the release  deadline "),
            "{resumed}"
        );
    }
}

/// The flags named on the `Usage:` line of `text`, such as `--idle-after`,
/// without the brackets and bars around them.
fn usage_flags(text: &str) -> Vec<String> {
    text.lines()
        .find_map(|line| line.trim_start().strip_prefix("Usage:"))
        .unwrap_or_default()
        .split_whitespace()
        .map(|word| word.trim_matches(|c| matches!(c, '[' | ']' | '|' | ',')))
        .filter(|word| word.starts_with("--"))
        .map(str::to_owned)
        .collect()
}
