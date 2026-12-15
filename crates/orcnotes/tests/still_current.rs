//! `orcnotes entry next <entry> --still-current --note <why>`: confirms
//! that the entry's next step and owner are still right, in a version whose
//! changed field is `next_step_confirmed` with the note as its reason,
//! restarting its drift count and staleness clock and leaving the next step
//! as it is; it meets the rules `entry next` meets, skips the holds a new
//! next step skips for its entry, and settles its pending `drifting` or
//! `next_step_stale` item; and `ENTRY_DRIFTING` and the `drifting` item
//! offer it (agent-friction FR-020, FR-021, AC-014).

mod support;

use orcnotes_core::clock;
use serde_json::Value;
use support::{Env, Run};

const NOTE: &str = "Still waiting on the review.";

/// `entry next e1 --still-current --note <NOTE>` in s1, with `extra` after
/// it, as JSON.
fn confirm(env: &Env, extra: &[&str]) -> Run {
    let mut args = vec![
        "--json",
        "--session",
        "s1",
        "entry",
        "next",
        "e1",
        "--still-current",
        "--note",
        NOTE,
    ];
    args.extend_from_slice(extra);
    env.run(&args)
}

/// Session s1 holding e1 "ship" in `work`/`doing` with the next step
/// "Carry on." taken by the agent.
fn with_e1() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "ship",
        "--workflow",
        "work",
        "--status",
        "doing",
        "--next-step",
        "Carry on.",
        "--next-by",
        "agent",
    ]);
    env
}

/// Writes `count` lines in s1 naming e1.
fn name_in_log(env: &Env, count: usize) {
    for n in 1..=count {
        env.write(&["log", "add", &format!("About e1, {n}."), "--entry", "e1"]);
    }
}

fn shown(env: &Env) -> Value {
    env.json(&["entry", "show", "e1"])["data"]["entry"].clone()
}

fn versions(env: &Env) -> Vec<Value> {
    env.json(&["entry", "history", "e1"])["data"]["versions"]
        .as_array()
        .unwrap()
        .clone()
}

/// The checkpoint's items of `kind`, as `checkpoint show` gives them.
fn items_of(env: &Env, kind: &str) -> Vec<Value> {
    env.json(&["--session", "s1", "checkpoint", "show"])["data"]["checkpoint"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["kind"] == kind)
        .cloned()
        .collect()
}

/// Settles every pending item of the open checkpoint but those of `keep`.
fn settle_all_but(env: &Env, keep: &str) {
    let shown = env.json(&["--session", "s1", "checkpoint", "show"]);
    for item in shown["data"]["checkpoint"]["items"].as_array().unwrap() {
        if item["state"] == "pending" && item["kind"] != keep {
            let outcome = if item["kind"] == "log_line" {
                "no-promise"
            } else {
                "none"
            };
            env.ok(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                item["id"].as_str().unwrap(),
                "--outcome",
                outcome,
            ]);
        }
    }
}

/// The first backticked command of `message` that contains `part`.
fn command_with(message: &str, part: &str) -> String {
    message
        .split('`')
        .skip(1)
        .step_by(2)
        .find(|command| command.contains(part))
        .unwrap_or_default()
        .to_owned()
}

/// Runs `command`, an `orcnotes …` command as advice gives it, with the
/// note filled in.
fn run_advised(env: &Env, command: &str) -> Run {
    let command = command.replace("<why>", &format!("'{NOTE}'"));
    let words = support::shell_words(&command);
    let mut args = vec!["--json"];
    args.extend(words.iter().skip(1).map(String::as_str));
    env.run(&args)
}

mod given_a_drifting_entry_with_a_pending_drifting_item {
    use super::*;

    /// e1 named three times since its next step changed, which drift-after
    /// 3 makes drifting, then c2 opened with a `drifting` item about it.
    fn setup() -> Env {
        let env = with_e1();
        name_in_log(&env, 3);
        env.ok(&["--session", "s1", "checkpoint", "run"]);
        env
    }

    mod when_its_next_step_is_confirmed {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = confirm(&env, &[]);
            (env, run)
        }

        #[test]
        fn then_it_succeeds() {
            let (_, run) = act();
            assert_eq!(run.code, 0, "{}", run.stdout);
        }

        #[test]
        fn then_the_drifting_item_is_settled_as_resolved() {
            let (env, _) = act();
            let items = items_of(&env, "drifting");
            assert_eq!(items[0]["outcome"], "resolved", "{items:?}");
        }

        #[test]
        fn then_the_next_step_text_is_unchanged() {
            let (env, _) = act();
            assert_eq!(shown(&env)["next_step"], "Carry on.");
        }

        #[test]
        fn then_the_next_steps_owner_is_unchanged() {
            let (env, _) = act();
            assert_eq!(shown(&env)["next_by"], "agent");
        }

        #[test]
        fn then_it_no_longer_drifts() {
            let (env, _) = act();
            assert_eq!(shown(&env)["drifting"], false);
        }

        #[test]
        fn then_its_version_changes_only_next_step_confirmed() {
            let (env, _) = act();
            let last = versions(&env).last().cloned().unwrap();
            assert_eq!(last["changed"], serde_json::json!(["next_step_confirmed"]));
        }

        #[test]
        fn then_its_version_has_the_note_as_its_reason() {
            let (env, _) = act();
            let last = versions(&env).last().cloned().unwrap();
            assert_eq!(last["reason"], NOTE);
        }

        #[test]
        fn then_the_history_shows_next_step_confirmed_with_the_note() {
            let (env, _) = act();
            let history = env.ok(&["entry", "history", "e1"]).stdout;
            assert!(
                history.contains(&format!("next step confirmed: {NOTE}")),
                "{history}"
            );
        }

        #[test]
        fn then_changes_shows_next_step_confirmed_with_the_note() {
            let (env, _) = act();
            let changes = env.ok(&["changes", "--since", "1h"]).stdout;
            assert!(
                changes.contains(&format!("next step confirmed: {NOTE}")),
                "{changes}"
            );
        }
    }

    mod when_three_more_lines_name_it_after_the_confirmation {
        use super::*;

        /// e1 confirmed, c2's other items settled, then three more lines
        /// naming e1.
        fn act() -> Env {
            let env = setup();
            confirm(&env, &[]);
            settle_all_but(&env, "drifting");
            name_in_log(&env, 3);
            env
        }

        #[test]
        fn then_it_drifts_again() {
            let env = act();
            assert_eq!(shown(&env)["drifting"], true);
        }

        #[test]
        fn then_a_line_naming_it_is_refused_counting_since_its_next_step_last_changed_or_was_confirmed()
         {
            let env = act();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "log",
                "add",
                "About e1, again.",
                "--entry",
                "e1",
            ]);
            let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
            assert!(
                message.contains(
                    "the session log has named it 3 times since its next step last changed or was confirmed"
                ),
                "{message}"
            );
        }
    }

    mod when_a_line_that_declares_nothing_is_held_by_the_checkpoint {
        use super::*;

        #[test]
        fn then_its_refusal_says_entry_next_still_current_goes_through() {
            let env = setup();
            let run = env.run(&["--json", "--session", "s1", "log", "add", "Plain."]);
            let message = run.json()["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            assert!(
                message.contains(
                    "`entry next` with a new next step or with `--still-current` on any entry of the session"
                ),
                "{message}"
            );
        }
    }

    mod when_its_next_step_is_confirmed_twice_straight_after {
        use super::*;

        fn act() -> (Env, usize, Run) {
            let env = setup();
            confirm(&env, &[]);
            let before = versions(&env).len();
            let run = confirm(&env, &[]);
            (env, before, run)
        }

        #[test]
        fn then_the_second_exits_0() {
            let (_, _, run) = act();
            assert_eq!(run.code, 0, "{}", run.stdout);
        }

        #[test]
        fn then_the_second_gives_changed_false() {
            let (_, _, run) = act();
            assert_eq!(run.json()["data"]["changed"], false);
        }

        #[test]
        fn then_the_second_writes_no_version() {
            let (env, before, _) = act();
            assert_eq!(versions(&env).len(), before);
        }
    }
}

mod given_a_drifting_entry {
    use super::*;

    fn setup() -> Env {
        let env = with_e1();
        name_in_log(&env, 3);
        env
    }

    mod when_it_is_touched {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "entry",
                "touch",
                "e1",
                "--note",
                "On it.",
            ]);
            (env, run)
        }

        #[test]
        fn then_its_refusal_offers_still_current_after_the_commands_that_change_the_next_step() {
            let (_, run) = act();
            let refused = run.json();
            let message = refused["error"]["message"].as_str().unwrap_or_default();
            let change = message.find("--next-step").unwrap_or(usize::MAX);
            let confirm = message.find("--still-current").unwrap_or(0);
            assert!(change < confirm, "{message}");
        }

        #[test]
        fn then_its_rule_says_a_confirmation_clears_drift() {
            let (_, run) = act();
            let refused = run.json();
            let message = refused["error"]["message"].as_str().unwrap_or_default();
            assert!(
                message.contains(
                    "a drifting entry takes no other write until its next step changes or is confirmed, or it finishes"
                ),
                "{message}"
            );
        }

        #[test]
        fn then_its_still_current_command_run_as_given_succeeds() {
            let (env, run) = act();
            let refused = run.json();
            let message = refused["error"]["message"].as_str().unwrap_or_default();
            let command = command_with(message, "--still-current");
            let rerun = run_advised(&env, &command);
            assert_eq!(rerun.code, 0, "{command}: {}", rerun.stdout);
        }

        #[test]
        fn then_after_its_still_current_command_the_touch_succeeds() {
            let (env, run) = act();
            let refused = run.json();
            let message = refused["error"]["message"].as_str().unwrap_or_default();
            run_advised(&env, &command_with(message, "--still-current"));
            let again = env.run(&[
                "--json",
                "--session",
                "s1",
                "entry",
                "touch",
                "e1",
                "--note",
                "On it.",
            ]);
            assert_eq!(again.code, 0, "{}", again.stdout);
        }
    }

    mod when_a_checkpoint_raises_its_drifting_item {
        use super::*;

        fn act() -> (Env, Value) {
            let env = setup();
            env.ok(&["--session", "s1", "checkpoint", "run"]);
            let item = items_of(&env, "drifting")[0].clone();
            (env, item)
        }

        #[test]
        fn then_the_item_lists_still_current_among_its_alternatives() {
            let (_, item) = act();
            let alternatives = item["alternatives"].as_array().unwrap();
            assert!(
                alternatives
                    .iter()
                    .any(|way| way.as_str().unwrap_or_default().contains("--still-current")),
                "{item}"
            );
        }

        #[test]
        fn then_its_still_current_alternative_run_as_given_settles_it() {
            let (env, item) = act();
            let command = item["alternatives"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .find(|way| way.contains("--still-current"))
                .unwrap_or_default()
                .to_owned();
            run_advised(&env, &command);
            assert_eq!(items_of(&env, "drifting")[0]["outcome"], "resolved");
        }
    }
}

mod given_an_entry_with_a_pending_next_step_stale_item {
    use super::*;

    /// e1 with a line naming it, then a version, since its next step
    /// changed, so its next step is stale and the entry is up to date with
    /// the log, then c2 opened with a `next_step_stale` item about it.
    fn setup() -> Env {
        let env = with_e1();
        name_in_log(&env, 1);
        env.write(&["entry", "edit", "e1", "--append", "More."]);
        env.ok(&["--session", "s1", "checkpoint", "run"]);
        env
    }

    mod when_its_next_step_is_confirmed {
        use super::*;

        #[test]
        fn then_the_stale_item_is_settled_as_resolved() {
            let env = setup();
            confirm(&env, &[]);
            let items = items_of(&env, "next_step_stale");
            assert_eq!(items[0]["outcome"], "resolved", "{items:?}");
        }
    }
}

mod given_an_entry_whose_next_step_two_edits_alone_made_stale {
    use super::*;

    /// e1 with two versions and no line naming it since its next step
    /// changed, so its next step is stale while it doesn't drift, then c2
    /// opened with a `next_step_stale` item about it (review of #233, M1).
    fn setup() -> Env {
        let env = with_e1();
        env.write(&["entry", "edit", "e1", "--append", "More."]);
        env.write(&["entry", "edit", "e1", "--append", "Even more."]);
        env.ok(&["--session", "s1", "checkpoint", "run"]);
        env
    }

    mod when_its_next_step_is_confirmed {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = confirm(&env, &[]);
            (env, run)
        }

        #[test]
        fn then_it_gives_changed_true() {
            let (_, run) = act();
            assert_eq!(run.json()["data"]["changed"], true, "{}", run.stdout);
        }

        #[test]
        fn then_the_stale_item_is_settled_as_resolved() {
            let (env, _) = act();
            let items = items_of(&env, "next_step_stale");
            assert_eq!(items[0]["outcome"], "resolved", "{items:?}");
        }
    }

    mod when_its_next_step_is_confirmed_twice_straight_after {
        use super::*;

        fn act() -> (Env, usize, Run) {
            let env = setup();
            confirm(&env, &[]);
            let before = versions(&env).len();
            let run = confirm(&env, &[]);
            (env, before, run)
        }

        #[test]
        fn then_the_second_gives_changed_false() {
            let (_, _, run) = act();
            assert_eq!(run.json()["data"]["changed"], false, "{}", run.stdout);
        }

        #[test]
        fn then_the_second_writes_no_version() {
            let (env, before, _) = act();
            assert_eq!(versions(&env).len(), before);
        }
    }
}

mod given_an_overdue_entry_named_in_the_log {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "doing",
            "--check-within",
            "1d",
        ]);
        env.write(&[
            "entry",
            "add",
            "ship",
            "--workflow",
            "work",
            "--status",
            "doing",
            "--next-step",
            "Carry on.",
            "--next-by",
            "agent",
        ]);
        name_in_log(&env, 1);
        let ago = clock::seconds_ago(2 * 86_400);
        env.sql(&format!(
            "UPDATE entries SET updated_at = '{ago}', checked_at = '{ago}'"
        ));
        env
    }

    mod when_its_next_step_is_confirmed {
        use super::*;

        #[test]
        fn then_it_succeeds() {
            let env = setup();
            let run = confirm(&env, &[]);
            assert_eq!(run.code, 0, "{}", run.stdout);
        }
    }
}

/// Session s1 holding e1 "ship" in `work`/`doing`, which must be checked
/// within a day, last checked two days ago with no line or second version
/// naming it, so it is overdue while its next step isn't stale, and e2
/// "docs" in `work`/`todo`, which needs no check (review 1, BUG-001).
fn with_e1_overdue_and_not_stale() -> Env {
    let env = Env::with_session();
    env.write(&[
        "workflow",
        "status",
        "set",
        "work",
        "doing",
        "--check-within",
        "1d",
    ]);
    for (title, status) in [("ship", "doing"), ("docs", "todo")] {
        env.write(&[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            status,
            "--next-step",
            "Carry on.",
            "--next-by",
            "agent",
        ]);
    }
    let ago = clock::seconds_ago(2 * 86_400);
    env.sql(&format!(
        "UPDATE entries SET updated_at = '{ago}', checked_at = '{ago}' WHERE number = 1"
    ));
    env
}

mod given_an_overdue_entry_whose_next_step_isnt_stale {
    use super::*;

    mod when_its_next_step_is_confirmed {
        use super::*;

        fn act() -> (Env, Run) {
            let env = with_e1_overdue_and_not_stale();
            let run = confirm(&env, &[]);
            (env, run)
        }

        #[test]
        fn then_it_gives_changed_true() {
            let (_, run) = act();
            assert_eq!(run.json()["data"]["changed"], true, "{}", run.stdout);
        }

        #[test]
        fn then_its_latest_version_changes_touched() {
            let (env, _) = act();
            let latest = versions(&env).last().unwrap().clone();
            assert_eq!(latest["changed"], serde_json::json!(["touched"]));
        }

        #[test]
        fn then_its_latest_version_has_the_note_as_its_reason() {
            let (env, _) = act();
            let latest = versions(&env).last().unwrap().clone();
            assert_eq!(latest["reason"], NOTE);
        }

        #[test]
        fn then_the_sessions_next_write_to_another_entry_goes_through() {
            let (env, _) = act();
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "entry",
                "edit",
                "e2",
                "--title",
                "renamed",
            ]);
            assert_eq!(run.code, 0, "{}", run.stdout);
        }
    }
}

mod given_an_overdue_entry_whose_next_step_isnt_stale_confirmed {
    use super::*;

    mod when_a_checkpoint_runs {
        use super::*;

        /// The confirmation counted as a check, then `checkpoint run`
        /// (review round 1 of #239, the Medium).
        fn act() -> Env {
            let env = with_e1_overdue_and_not_stale();
            confirm(&env, &[]);
            env.ok(&["--session", "s1", "checkpoint", "run"]);
            env
        }

        #[test]
        fn then_no_next_step_stale_item_names_it() {
            let env = act();
            let items = items_of(&env, "next_step_stale");
            assert!(items.is_empty(), "{items:?}");
        }
    }
}

/// Session s1 holding e1 "ship" in `work`/`doing`, which must be checked
/// within a day, blocked by e2 "approve" in `work`/`doing`, with a line
/// naming e1, so its next step is stale (review round 2 of #239).
fn with_e1_blocked_and_named() -> Env {
    let env = Env::with_session();
    env.write(&[
        "workflow",
        "status",
        "set",
        "work",
        "doing",
        "--check-within",
        "1d",
    ]);
    for title in ["ship", "approve"] {
        env.write(&[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "doing",
            "--next-step",
            "Carry on.",
            "--next-by",
            "agent",
        ]);
    }
    env.write(&["entry", "link", "e1", "--blocked-by", "e2"]);
    name_in_log(&env, 1);
    env
}

/// Finishes e2, e1's blocker, by dropping it.
fn drop_e2(env: &Env) {
    env.write(&[
        "entry",
        "status",
        "e2",
        "dropped",
        "--reason",
        "Not needed.",
    ]);
}

/// The open checkpoint's `blocker_finished` items about e1, after
/// `checkpoint run`.
fn blocker_items_for_e1(env: &Env) -> Vec<Value> {
    env.ok(&["--session", "s1", "checkpoint", "run"]);
    e1s(items_of(env, "blocker_finished"))
}

/// The items of `items` about e1.
fn e1s(items: Vec<Value>) -> Vec<Value> {
    items
        .into_iter()
        .filter(|item| item["subject"] == "e1")
        .collect()
}

mod given_e1_confirmed_then_its_blocker_finished {
    use super::*;

    mod when_e1_is_overdue_and_confirmed_with_nothing_to_confirm {
        use super::*;

        /// e1 confirmed, e2 dropped, e1 aged past its check, then e1's
        /// still-right next step confirmed again, which counts as a check.
        fn act() -> Vec<Value> {
            let env = with_e1_blocked_and_named();
            confirm(&env, &[]);
            drop_e2(&env);
            let ago = clock::seconds_ago(2 * 86_400);
            env.sql(&format!(
                "UPDATE entries SET updated_at = '{ago}', checked_at = '{ago}' WHERE number = 1"
            ));
            confirm(&env, &[]);
            blocker_items_for_e1(&env)
        }

        #[test]
        fn then_a_checkpoint_raises_blocker_finished_for_e1() {
            let items = act();
            assert_eq!(items.len(), 1, "{items:?}");
        }
    }
}

mod given_e1s_blocker_finished {
    use super::*;

    mod when_e1s_stale_next_step_is_confirmed {
        use super::*;

        fn act() -> Vec<Value> {
            let env = with_e1_blocked_and_named();
            drop_e2(&env);
            confirm(&env, &[]);
            blocker_items_for_e1(&env)
        }

        #[test]
        fn then_a_checkpoint_raises_blocker_finished_for_e1() {
            let items = act();
            assert_eq!(items.len(), 1, "{items:?}");
        }
    }

    mod when_e1_is_given_a_new_next_step {
        use super::*;

        fn act() -> Vec<Value> {
            let env = with_e1_blocked_and_named();
            drop_e2(&env);
            env.write(&[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Ship it without approval.",
                "--next-by",
                "agent",
            ]);
            blocker_items_for_e1(&env)
        }

        #[test]
        fn then_a_checkpoint_raises_no_blocker_finished_for_e1() {
            let items = act();
            assert!(items.is_empty(), "{items:?}");
        }
    }

    mod when_e1_is_reparked_with_the_same_next_step {
        use super::*;

        /// e1 blocked by e2, e2 dropped, then e1's own next step given again
        /// with a revisit time, which changes only its park.
        fn act() -> Env {
            let env = with_e1_blocked_and_named();
            drop_e2(&env);
            env.write(&[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Carry on.",
                "--next-by",
                "agent",
                "--revisit",
                "2999-01-31",
                "--reason",
                "Later.",
            ]);
            env.ok(&["--session", "s1", "checkpoint", "run"]);
            env
        }

        #[test]
        fn then_a_checkpoint_raises_blocker_finished_for_e1() {
            let env = act();
            let items = e1s(items_of(&env, "blocker_finished"));
            assert_eq!(items.len(), 1, "{items:?}");
        }

        #[test]
        fn then_its_version_does_not_name_next_step_as_changed() {
            let env = act();
            let versions = versions(&env);
            let changed = versions.last().unwrap()["changed"].as_array().unwrap();
            assert!(
                !changed.iter().any(|field| field == "next_step"),
                "{changed:?}"
            );
        }
    }

    mod when_e1_moves_with_only_its_machine_changed {
        use super::*;

        /// e1's subagent step on buildbox, blocked by e2; e2 dropped, then
        /// e1 moved to `waiting` with the same step on otherbox, then
        /// `checkpoint run` (review round 4 of #239).
        fn act() -> Env {
            let env = with_e1_blocked_and_named();
            for machine in ["buildbox", "otherbox"] {
                env.ok(&["machine", "add", machine, "--reason", "A build box."]);
            }
            env.write(&[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Build it.",
                "--next-by",
                "subagent",
                "--runs-on",
                "buildbox",
            ]);
            drop_e2(&env);
            env.write(&[
                "entry",
                "status",
                "e1",
                "waiting",
                "--reason",
                "Moved to another box.",
                "--next-step",
                "Build it.",
                "--next-by",
                "subagent",
                "--runs-on",
                "otherbox",
            ]);
            env.ok(&["--session", "s1", "checkpoint", "run"]);
            env
        }

        #[test]
        fn then_a_checkpoint_raises_no_blocker_finished_for_e1() {
            let env = act();
            let items = e1s(items_of(&env, "blocker_finished"));
            assert!(items.is_empty(), "{items:?}");
        }
    }

    mod when_only_e1s_deadline_is_set {
        use super::*;

        fn act() -> Vec<Value> {
            let env = with_e1_blocked_and_named();
            drop_e2(&env);
            env.write(&["entry", "deadline", "set", "e1", "30d"]);
            blocker_items_for_e1(&env)
        }

        #[test]
        fn then_a_checkpoint_raises_blocker_finished_for_e1() {
            let items = act();
            assert_eq!(items.len(), 1, "{items:?}");
        }
    }

    mod when_e1_is_given_a_new_next_step_then_only_its_deadline_is_set {
        use super::*;

        fn act() -> Vec<Value> {
            let env = with_e1_blocked_and_named();
            drop_e2(&env);
            env.write(&[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Ship it without approval.",
                "--next-by",
                "agent",
            ]);
            env.write(&["entry", "deadline", "set", "e1", "30d"]);
            blocker_items_for_e1(&env)
        }

        #[test]
        fn then_a_checkpoint_raises_no_blocker_finished_for_e1() {
            let items = act();
            assert!(items.is_empty(), "{items:?}");
        }
    }
}

mod given_an_entry_neither_overdue_nor_stale {
    use super::*;

    mod when_its_next_step_is_confirmed {
        use super::*;

        fn act() -> (Env, usize, Run) {
            let env = with_e1();
            let before = versions(&env).len();
            let run = confirm(&env, &[]);
            (env, before, run)
        }

        #[test]
        fn then_it_exits_0() {
            let (_, _, run) = act();
            assert_eq!(run.code, 0, "{}", run.stdout);
        }

        #[test]
        fn then_it_gives_changed_false() {
            let (_, _, run) = act();
            assert_eq!(run.json()["data"]["changed"], false, "{}", run.stdout);
        }

        #[test]
        fn then_it_writes_no_version() {
            let (env, before, _) = act();
            assert_eq!(versions(&env).len(), before);
        }
    }
}

/// Session s1 holding e1 "ship" and e2 "docs" in `work`/`doing`, which
/// must be checked within a day, with a line naming e1, then e2 last
/// checked two days ago, so e2 is overdue and e1 isn't.
fn with_e1_named_and_e2_overdue() -> Env {
    let env = Env::with_session();
    env.write(&[
        "workflow",
        "status",
        "set",
        "work",
        "doing",
        "--check-within",
        "1d",
    ]);
    for title in ["ship", "docs"] {
        env.write(&[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "doing",
            "--next-step",
            "Carry on.",
            "--next-by",
            "agent",
        ]);
    }
    name_in_log(&env, 1);
    let ago = clock::seconds_ago(2 * 86_400);
    env.sql(&format!(
        "UPDATE entries SET updated_at = '{ago}', checked_at = '{ago}' WHERE number = 2"
    ));
    env
}

mod given_e1_named_in_the_log_and_another_entry_overdue {
    use super::*;

    mod when_e1s_next_step_is_confirmed {
        use super::*;

        fn act() -> (Env, Run) {
            let env = with_e1_named_and_e2_overdue();
            let run = confirm(&env, &[]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_entries_overdue() {
            let (_, run) = act();
            assert_eq!(
                run.json()["error"]["code"],
                "ENTRIES_OVERDUE",
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_it_writes_no_version() {
            let (env, _) = act();
            assert_eq!(versions(&env).len(), 1);
        }
    }
}

/// Session s1 holding e1 named in the log, then the global instruction i3,
/// asking for a log line after every write, which the next line naming e1
/// makes pending.
fn with_e1_named_and_an_instruction_pending() -> Env {
    let env = with_e1();
    env.ok(&[
        "instructions",
        "add",
        "Write a log line saying where you are.",
        "--layer",
        "global",
        "--cadence",
        "every:1",
    ]);
    name_in_log(&env, 1);
    env
}

mod given_e1_named_in_the_log_and_a_pending_instruction {
    use super::*;

    mod when_e1s_next_step_is_confirmed {
        use super::*;

        fn act() -> (Env, Run) {
            let env = with_e1_named_and_an_instruction_pending();
            let run = confirm(&env, &[]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_instructions_pending() {
            let (_, run) = act();
            assert_eq!(
                run.json()["error"]["code"],
                "INSTRUCTIONS_PENDING",
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_it_writes_no_version() {
            let (env, _) = act();
            assert_eq!(versions(&env).len(), 1);
        }
    }
}

mod given_an_entry_named_in_the_log {
    use super::*;

    fn setup() -> Env {
        let env = with_e1();
        name_in_log(&env, 1);
        env
    }

    #[test]
    fn when_still_current_is_given_without_a_note_then_it_exits_2() {
        let env = setup();
        let run = env.run(&["--session", "s1", "entry", "next", "e1", "--still-current"]);
        assert_eq!(run.code, 2, "{}", run.stderr);
    }

    #[test]
    fn when_still_current_is_given_with_a_next_step_then_it_exits_2() {
        let env = setup();
        let run = confirm(&env, &["--next-step", "Ship it.", "--next-by", "agent"]);
        assert_eq!(run.code, 2, "{}", run.stderr);
    }

    #[test]
    fn when_still_current_is_given_with_an_owner_then_it_exits_2() {
        let env = setup();
        let run = confirm(&env, &["--next-by", "agent"]);
        assert_eq!(run.code, 2, "{}", run.stderr);
    }

    #[test]
    fn when_still_current_is_given_with_a_revisit_time_then_it_exits_2() {
        let env = setup();
        let run = confirm(&env, &["--revisit", "3d"]);
        assert_eq!(run.code, 2, "{}", run.stderr);
    }

    #[test]
    fn when_still_current_is_given_with_a_wake_trigger_then_it_exits_2() {
        let env = setup();
        env.write(&[
            "entry",
            "add",
            "docs",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        let run = confirm(&env, &["--wake-on", "e2"]);
        assert_eq!(run.code, 2, "{}", run.stderr);
    }

    #[test]
    fn when_still_current_is_given_with_a_park_reason_then_it_exits_2() {
        let env = setup();
        let run = confirm(&env, &["--reason", "Waits on the review."]);
        assert_eq!(run.code, 2, "{}", run.stderr);
    }

    #[test]
    fn when_a_note_is_given_without_still_current_then_it_exits_2() {
        let env = setup();
        let run = env.run(&[
            "--session",
            "s1",
            "entry",
            "next",
            "e1",
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
            "--note",
            NOTE,
        ]);
        assert_eq!(run.code, 2, "{}", run.stderr);
    }

    mod when_its_next_step_is_confirmed {
        use super::*;

        #[test]
        fn then_its_revisit_time_is_unchanged() {
            let env = setup();
            env.write(&[
                "entry",
                "touch",
                "e1",
                "--note",
                "Parked.",
                "--revisit",
                "3d",
            ]);
            name_in_log(&env, 1);
            let before = shown(&env)["revisit_at"].clone();
            confirm(&env, &[]);
            assert_eq!(shown(&env)["revisit_at"], before);
        }
    }
}

mod given_a_finished_entry {
    use super::*;

    fn setup() -> Env {
        let env = with_e1();
        env.write(&["entry", "status", "e1", "done"]);
        env
    }

    #[test]
    fn when_its_next_step_is_confirmed_then_it_is_refused_as_entry_next_refuses_it() {
        let env = setup();
        let next = env.run(&[
            "--json",
            "--session",
            "s1",
            "entry",
            "next",
            "e1",
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
        ]);
        let confirmed = confirm(&env, &[]);
        assert_eq!(
            confirmed.json()["error"]["code"],
            next.json()["error"]["code"]
        );
    }
}

mod given_an_entry_of_another_session {
    use super::*;

    fn setup() -> Env {
        let env = with_e1();
        env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        env.ack_pending("s2");
        name_in_log(&env, 1);
        env
    }

    #[test]
    fn when_its_next_step_is_confirmed_then_it_is_refused_with_not_in_acting_session() {
        let env = setup();
        let run = env.run(&[
            "--json",
            "--session",
            "s2",
            "entry",
            "next",
            "e1",
            "--still-current",
            "--note",
            NOTE,
        ]);
        assert_eq!(run.json()["error"]["code"], "NOT_IN_ACTING_SESSION");
    }
}

mod given_an_entry_with_no_next_step {
    use super::*;

    fn setup() -> Env {
        let env = with_e1();
        env.sql("UPDATE entries SET next_step = NULL, next_by = NULL");
        env
    }

    #[test]
    fn when_its_next_step_is_confirmed_then_it_is_refused_with_invalid_input() {
        let env = setup();
        let run = confirm(&env, &[]);
        assert_eq!(run.json()["error"]["code"], "INVALID_INPUT");
    }
}
