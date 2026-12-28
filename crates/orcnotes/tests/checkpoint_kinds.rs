//! The checkpoint kinds of retro-findings (FR-017, FR-031, FR-036, FR-038,
//! FR-039, AC-005, AC-008, AC-009): `human_step_misplaced`,
//! `blocker_finished`, `revisit_due`, and `checklist_open`.

mod support;

use serde_json::{Value, json};
use support::{Env, Run};

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// Opens a checkpoint now and returns its items as `(id, kind, subject)`.
fn run_checkpoint(env: &Env) -> Vec<(String, String, Value)> {
    let run = s1(env, &["checkpoint", "run"]);
    assert_eq!(run.code, 0, "{}", run.stdout);
    run.json()["data"]["checkpoint"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["id"].as_str().unwrap().to_owned(),
                item["kind"].as_str().unwrap().to_owned(),
                item["subject"].clone(),
            )
        })
        .collect()
}

fn kinds_for(items: &[(String, String, Value)], entry: &str) -> Vec<String> {
    items
        .iter()
        .filter(|(_, _, subject)| *subject == json!(entry))
        .map(|(_, kind, _)| kind.clone())
        .collect()
}

fn item_of(items: &[(String, String, Value)], kind: &str) -> String {
    items
        .iter()
        .find(|(_, k, _)| k == kind)
        .map(|(id, _, _)| id.clone())
        .unwrap_or_else(|| panic!("no {kind} item in {items:?}"))
}

/// Whether the item is still pending in the session's open checkpoint.
fn pending(env: &Env, item: &str) -> bool {
    let shown = env.json(&["--session", "s1", "checkpoint", "show"]);
    shown["data"]["checkpoint"]["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .any(|i| i["id"] == json!(item) && i["state"] == json!("pending"))
        })
        .unwrap_or(false)
}

/// Settles every pending item of the open checkpoint that an outcome, or
/// confirming its entry's next step, settles.
fn settle_rest(env: &Env) {
    let shown = env.json(&["--session", "s1", "checkpoint", "show"]);
    for item in shown["data"]["checkpoint"]["items"].as_array().unwrap() {
        if item["state"] != json!("pending") {
            continue;
        }
        let id = item["id"].as_str().unwrap();
        if item["kind"] == json!("next_step_stale") {
            let entry = item["subject"].as_str().unwrap();
            let confirm = ["entry", "next", entry, "--still-current"];
            env.write(&[&confirm[..], &["--note", "Still right."]].concat());
            continue;
        }
        let outcome: &[&str] = match item["kind"].as_str().unwrap() {
            "friction" => &["--outcome", "none"],
            "log_line" => &["--outcome", "no-promise"],
            _ => continue,
        };
        let mut args = vec!["--session", "s1", "checkpoint", "settle", id];
        args.extend_from_slice(outcome);
        env.ok(&args);
    }
}

/// Session s1 holding e1 "build" in `work`/`doing`.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "build",
        "--workflow",
        "work",
        "--status",
        "doing",
    ]);
    env
}

mod given_an_entry_whose_human_step_sits_on_doing_from_before_the_rule {
    use super::*;

    fn setup_misplaced() -> Env {
        let env = setup();
        env.sql("UPDATE entries SET next_by = 'human' WHERE number = 1;");
        env
    }

    #[test]
    fn when_a_checkpoint_runs_then_it_raises_human_step_misplaced() {
        let items = run_checkpoint(&setup_misplaced());
        assert_eq!(kinds_for(&items, "e1"), vec!["human_step_misplaced"]);
    }

    #[test]
    fn when_its_step_is_given_to_the_agent_then_the_item_is_resolved() {
        let env = setup_misplaced();
        let item = item_of(&run_checkpoint(&env), "human_step_misplaced");
        s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Install it myself.",
                "--next-by",
                "agent",
            ],
        );
        assert!(!pending(&env, &item));
    }

    #[test]
    fn when_it_is_settled_with_an_outcome_then_it_is_refused() {
        let env = setup_misplaced();
        let item = item_of(&run_checkpoint(&env), "human_step_misplaced");
        let run = s1(
            &env,
            &["checkpoint", "settle", &item, "--outcome", "still-current"],
        );
        assert_eq!(run.code, 1);
    }
}

mod given_an_entry_blocked_by_another {
    use super::*;

    /// Session s1 with e1 "build" blocked by e2 "approve".
    fn blocked() -> Env {
        let env = setup();
        env.write(&[
            "entry",
            "add",
            "approve",
            "--workflow",
            "check",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "link", "e1", "--blocked-by", "e2"]);
        env
    }

    #[test]
    fn when_a_checkpoint_runs_before_the_blocker_finishes_then_it_raises_no_blocker_finished() {
        let items = run_checkpoint(&blocked());
        assert!(!kinds_for(&items, "e1").contains(&"blocker_finished".to_owned()));
    }

    mod when_the_blocker_finishes_and_a_checkpoint_runs {
        use super::*;

        fn act() -> (Env, Vec<(String, String, Value)>) {
            let env = blocked();
            env.write(&["entry", "status", "e2", "done"]);
            let items = run_checkpoint(&env);
            (env, items)
        }

        #[test]
        fn then_it_raises_blocker_finished_for_the_blocked_entry() {
            let (_, items) = act();
            assert_eq!(kinds_for(&items, "e1"), vec!["blocker_finished"]);
        }

        #[test]
        fn then_a_new_next_step_resolves_it() {
            let (env, items) = act();
            let item = item_of(&items, "blocker_finished");
            s1(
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
            assert!(!pending(&env, &item));
        }

        #[test]
        fn then_still_current_with_a_note_settles_it() {
            let (env, items) = act();
            let item = item_of(&items, "blocker_finished");
            let run = s1(
                &env,
                &[
                    "checkpoint",
                    "settle",
                    &item,
                    "--outcome",
                    "still-current",
                    "--note",
                    "Another blocker holds it.",
                ],
            );
            assert_eq!(run.code, 0, "{}", run.stdout);
        }

        #[test]
        fn then_the_next_checkpoint_raises_it_no_more() {
            let (env, items) = act();
            let item = item_of(&items, "blocker_finished");
            env.ok(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                &item,
                "--outcome",
                "still-current",
                "--note",
                "Held.",
            ]);
            settle_rest(&env);
            let again = run_checkpoint(&env);
            assert!(!kinds_for(&again, "e1").contains(&"blocker_finished".to_owned()));
        }
    }

    #[test]
    fn when_the_blocked_entry_is_parked_and_the_blocker_finishes_then_it_raises_blocker_finished() {
        let env = blocked();
        s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Wait.",
                "--next-by",
                "agent",
                "--revisit",
                "3d",
                "--reason",
                "Waits on the account.",
            ],
        );
        env.write(&["entry", "status", "e2", "done"]);
        let items = run_checkpoint(&env);
        assert_eq!(kinds_for(&items, "e1"), vec!["blocker_finished"]);
    }
}

mod given_a_parked_entry_whose_revisit_time_has_passed {
    use super::*;

    fn passed() -> Env {
        let env = setup();
        s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Wait.",
                "--next-by",
                "agent",
                "--revisit",
                "3d",
                "--reason",
                "Waits on the account.",
            ],
        );
        env.sql(
            "UPDATE entries SET revisit_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-1 minute')
              WHERE number = 1;",
        );
        env
    }

    #[test]
    fn when_a_checkpoint_runs_then_it_raises_revisit_due() {
        let items = run_checkpoint(&passed());
        assert_eq!(kinds_for(&items, "e1"), vec!["revisit_due"]);
    }

    #[test]
    fn when_a_new_next_step_is_given_then_revisit_due_is_resolved() {
        let env = passed();
        let item = item_of(&run_checkpoint(&env), "revisit_due");
        s1(
            &env,
            &[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Ask again.",
                "--next-by",
                "agent",
            ],
        );
        assert!(!pending(&env, &item));
    }

    #[test]
    fn when_it_is_parked_again_with_a_touch_then_revisit_due_is_resolved() {
        let env = passed();
        let item = item_of(&run_checkpoint(&env), "revisit_due");
        s1(
            &env,
            &[
                "entry",
                "touch",
                "e1",
                "--note",
                "Still waiting.",
                "--revisit",
                "2d",
            ],
        );
        assert!(!pending(&env, &item));
    }
}

mod given_an_entry_with_an_open_checklist_item {
    use super::*;

    fn with_item() -> Env {
        let env = setup();
        env.write(&["entry", "checklist", "add", "e1", "Run the tests"]);
        env
    }

    #[test]
    fn when_a_checkpoint_runs_then_it_raises_checklist_open_beside_the_entrys_other_item() {
        let items = run_checkpoint(&with_item());
        assert!(kinds_for(&items, "e1").contains(&"checklist_open".to_owned()));
    }

    #[test]
    fn when_its_last_open_item_is_ticked_then_checklist_open_is_resolved() {
        let env = with_item();
        let item = item_of(&run_checkpoint(&env), "checklist_open");
        s1(
            &env,
            &[
                "entry",
                "checklist",
                "tick",
                "e1",
                "1",
                "--evidence",
                "All passed.",
            ],
        );
        assert!(!pending(&env, &item));
    }

    #[test]
    fn when_it_is_settled_as_still_open_with_a_note_then_it_is_settled() {
        let env = with_item();
        let item = item_of(&run_checkpoint(&env), "checklist_open");
        let run = s1(
            &env,
            &[
                "checkpoint",
                "settle",
                &item,
                "--outcome",
                "still-open",
                "--note",
                "Tests run tonight.",
            ],
        );
        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}

mod given_an_entry_with_a_misplaced_human_step_and_a_finished_blocker {
    use super::*;

    #[test]
    fn when_a_checkpoint_runs_then_human_step_misplaced_comes_first() {
        let env = setup();
        env.write(&[
            "entry",
            "add",
            "approve",
            "--workflow",
            "check",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "link", "e1", "--blocked-by", "e2"]);
        env.write(&["entry", "status", "e2", "done"]);
        env.sql("UPDATE entries SET next_by = 'human' WHERE number = 1;");
        let items = run_checkpoint(&env);
        assert_eq!(kinds_for(&items, "e1"), vec!["human_step_misplaced"]);
    }
}

mod given_an_entry_overdue_when_its_blocker_finishes {
    use super::*;

    /// e1 "build", under a one-hour rule and overdue, blocked by e2
    /// "approve", which has finished.
    fn overdue_and_unblocked() -> Env {
        let env = setup();
        env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "doing",
            "--check-within",
            "1h",
        ]);
        env.write(&[
            "entry",
            "add",
            "approve",
            "--workflow",
            "check",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "link", "e1", "--blocked-by", "e2"]);
        env.write(&["entry", "status", "e2", "done"]);
        env.sql(
            "UPDATE entries SET checked_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-2 hours')
              WHERE number = 1;",
        );
        env
    }

    #[test]
    fn when_a_checkpoint_runs_then_overdue_takes_its_slot() {
        let items = run_checkpoint(&overdue_and_unblocked());
        assert_eq!(kinds_for(&items, "e1"), vec!["overdue"]);
    }

    #[test]
    fn when_it_is_touched_and_the_next_checkpoint_runs_then_it_raises_blocker_finished() {
        let env = overdue_and_unblocked();
        run_checkpoint(&env);
        s1(&env, &["entry", "touch", "e1", "--note", "Still building."]);
        settle_rest(&env);
        let again = run_checkpoint(&env);
        assert_eq!(kinds_for(&again, "e1"), vec!["blocker_finished"]);
    }
}

mod given_a_blocker_finished_item {
    use super::*;

    #[test]
    fn when_the_checkpoint_is_shown_then_the_item_names_the_blocker_and_when_it_finished() {
        let env = setup();
        env.write(&[
            "entry",
            "add",
            "approve",
            "--workflow",
            "check",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "link", "e1", "--blocked-by", "e2"]);
        env.write(&["entry", "status", "e2", "done"]);
        run_checkpoint(&env);
        let shown = env.json(&["--session", "s1", "checkpoint", "show"]);
        let text = shown["data"]["checkpoint"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["kind"] == json!("blocker_finished"))
            .unwrap()["text"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            text.starts_with("build (its blocker e2 approve finished "),
            "{text}"
        );
    }
}

mod given_a_pending_next_step_stale_item {
    use super::*;

    /// e1 changed since its next step did, with a checkpoint raising
    /// `next_step_stale` for it.
    fn stale() -> (Env, String) {
        let env = setup();
        env.write(&["entry", "edit", "e1", "--append", "More detail."]);
        let items = run_checkpoint(&env);
        let item = item_of(&items, "next_step_stale");
        (env, item)
    }

    #[test]
    fn when_the_entry_is_parked_with_a_touch_then_the_item_is_resolved() {
        let (env, item) = stale();
        s1(
            &env,
            &[
                "entry",
                "touch",
                "e1",
                "--note",
                "Waiting on CI.",
                "--revisit",
                "3d",
            ],
        );
        assert!(!pending(&env, &item));
    }

    #[test]
    fn when_the_entry_is_parked_and_the_next_checkpoint_runs_then_it_isnt_raised_again() {
        let (env, _) = stale();
        s1(
            &env,
            &[
                "entry",
                "touch",
                "e1",
                "--note",
                "Waiting on CI.",
                "--revisit",
                "3d",
            ],
        );
        settle_rest(&env);
        let again = run_checkpoint(&env);
        assert!(!kinds_for(&again, "e1").contains(&"next_step_stale".to_owned()));
    }

    #[test]
    fn when_the_checkpoint_is_shown_then_its_advice_offers_to_park_it() {
        let (env, item) = stale();
        let shown = env.json(&["--session", "s1", "checkpoint", "show"]);
        let found = shown["data"]["checkpoint"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == json!(item))
            .unwrap()
            .clone();
        assert!(
            found["alternatives"].as_array().unwrap().contains(&json!(
                "orcnotes entry touch e1 --note <text> --revisit <when> --session s1"
            )),
            "{found}"
        );
    }
}

mod given_an_entry_whose_only_change_is_its_checklist {
    use super::*;

    #[test]
    fn when_a_checkpoint_runs_then_it_raises_no_next_step_stale_item() {
        let env = setup();
        env.write(&["entry", "checklist", "add", "e1", "Run the tests"]);
        let items = run_checkpoint(&env);
        assert!(!kinds_for(&items, "e1").contains(&"next_step_stale".to_owned()));
    }
}

/// Session s1 with e1 "build" blocked by e2 "approve", e2 finished two days
/// ago and e1's next step set three days ago, both moved back in the tables:
/// e1's versions as well as its `next_step_changed_at`, since a blocker's
/// finish is compared with the latest version that changed the next step.
fn blocker_finished_two_days_ago() -> Env {
    let env = setup();
    env.write(&[
        "entry",
        "add",
        "approve",
        "--workflow",
        "check",
        "--status",
        "doing",
    ]);
    env.write(&["entry", "link", "e1", "--blocked-by", "e2"]);
    env.write(&["entry", "status", "e2", "done"]);
    let two_days = orcnotes_core::clock::seconds_ago(2 * 86_400);
    let three_days = orcnotes_core::clock::seconds_ago(3 * 86_400);
    env.sql(&format!(
        "UPDATE entry_versions SET written_at = '{two_days}'
          WHERE entry_id = (SELECT id FROM entries WHERE number = 2)
            AND version = (SELECT MAX(version) FROM entry_versions
                            WHERE entry_id = (SELECT id FROM entries WHERE number = 2));
         UPDATE entries SET updated_at = '{two_days}' WHERE number = 2;
         UPDATE entries SET next_step_changed_at = '{three_days}' WHERE number = 1;
         UPDATE entry_versions SET written_at = '{three_days}'
          WHERE entry_id = (SELECT id FROM entries WHERE number = 1);"
    ));
    env
}

/// The `blocker_finished` item of the checkpoint `checkpoint`, as `checkpoint
/// show` gives it.
fn blocker_item(env: &Env, checkpoint: &str) -> Value {
    let shown = env.json(&["--session", "s1", "checkpoint", "show", checkpoint]);
    shown["data"]["checkpoint"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["kind"] == json!("blocker_finished"))
        .cloned()
        .unwrap_or_else(|| panic!("{shown}"))
}

mod given_a_blocker_that_finished_two_days_ago {
    use super::*;

    #[test]
    fn when_it_is_edited_and_a_checkpoint_runs_then_the_item_names_when_it_finished() {
        let env = blocker_finished_two_days_ago();
        env.write(&["entry", "edit", "e2", "--append", "A late note."]);
        let items = run_checkpoint(&env);
        let checkpoint = item_of(&items, "blocker_finished")
            .split('.')
            .next()
            .unwrap()
            .to_owned();
        let text = blocker_item(&env, &checkpoint)["text"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(text.ends_with("finished 2d ago)"), "{text}");
    }

    mod when_its_item_is_settled_and_it_is_then_edited {
        use super::*;

        fn act() -> Env {
            let env = blocker_finished_two_days_ago();
            let items = run_checkpoint(&env);
            let item = item_of(&items, "blocker_finished");
            env.ok(&[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                &item,
                "--outcome",
                "still-current",
                "--note",
                "Another blocker holds it.",
            ]);
            settle_rest(&env);
            env.write(&["entry", "edit", "e2", "--append", "A late note."]);
            env
        }

        #[test]
        fn then_the_next_checkpoint_raises_no_blocker_finished() {
            let env = act();
            let again = run_checkpoint(&env);
            assert!(
                !kinds_for(&again, "e1").contains(&"blocker_finished".to_owned()),
                "{again:?}"
            );
        }
    }
}

mod given_a_blocker_finished_item_settled_as_still_current {
    use super::*;

    /// The settled item, as `checkpoint show` gives it.
    fn act() -> Value {
        let env = blocker_finished_two_days_ago();
        let items = run_checkpoint(&env);
        let item = item_of(&items, "blocker_finished");
        env.ok(&[
            "--session",
            "s1",
            "checkpoint",
            "settle",
            &item,
            "--outcome",
            "still-current",
            "--note",
            "Another blocker holds it.",
        ]);
        blocker_item(&env, item.split('.').next().unwrap())
    }

    #[test]
    fn then_it_still_names_its_blocker() {
        let text = act()["text"].as_str().unwrap().to_owned();
        assert!(
            text.starts_with("build (its blocker e2 approve finished "),
            "{text}"
        );
    }

    #[test]
    fn then_nothing_is_reported_as_what_settled_it() {
        assert_eq!(act()["settled_by"], Value::Null);
    }
}

mod given_an_overdue_entry_with_no_next_step {
    use super::*;

    /// The advice of e1's `overdue` item, e1 in `doing` checked within a
    /// day, last changed two days ago, with its next step cleared in the
    /// tables.
    fn advice() -> String {
        let env = setup();
        env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "doing",
            "--check-within",
            "1d",
        ]);
        let ago = orcnotes_core::clock::seconds_ago(2 * 86_400);
        env.sql(&format!(
            "UPDATE entries SET updated_at = '{ago}', checked_at = '{ago}',
                    next_step = NULL, next_by = NULL WHERE number = 1"
        ));
        let run = env.run(&["--session", "s1", "checkpoint", "run"]);
        run.stdout + &run.stderr
    }

    #[test]
    fn when_a_checkpoint_runs_then_its_advice_offers_to_park_it_with_entry_next() {
        let advice = advice();
        assert!(
            advice.contains(
                "`orcnotes entry next e1 --next-step <text> --next-by <owner> --revisit <when> --reason <text> --session s1`"
            ),
            "{advice}"
        );
    }
}

mod given_a_blocker_finished_item_settled_and_its_blocker_finished_again {
    use super::*;

    /// The blocker_finished item settled still-current, then e2 reopened,
    /// moved to doing, and finished again.
    fn act() -> Env {
        let env = blocker_finished_two_days_ago();
        let items = run_checkpoint(&env);
        let item = item_of(&items, "blocker_finished");
        env.ok(&[
            "--session",
            "s1",
            "checkpoint",
            "settle",
            &item,
            "--outcome",
            "still-current",
            "--note",
            "Another blocker holds it.",
        ]);
        settle_rest(&env);
        env.write(&[
            "entry",
            "reopen",
            "e2",
            "--reason",
            "It failed after all.",
            "--next-step",
            "Approve again.",
            "--next-by",
            "agent",
        ]);
        env.write(&["entry", "status", "e2", "doing"]);
        env.write(&["entry", "status", "e2", "done"]);
        env
    }

    #[test]
    fn when_the_next_checkpoint_runs_then_it_raises_blocker_finished_again() {
        let env = act();
        let again = run_checkpoint(&env);
        assert_eq!(kinds_for(&again, "e1"), vec!["blocker_finished"]);
    }
}
