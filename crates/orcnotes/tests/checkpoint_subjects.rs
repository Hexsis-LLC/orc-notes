//! The writes an open checkpoint lets through: `entry` commands on the
//! entry a pending item is about, `entry delete` among them, and `fog`
//! commands on the fog item one is about, and a write that resolves an
//! overdue entry of the session; a `log add` that declares nothing and
//! `fog add` stay held even when they name that entry, and the refusal says
//! exactly that (spec FR-037, AC-034; review finding
//! `subject-writes-held-by-checkpoint`; agent-friction FR-019).
//!
//! Every test here turns off the helpers that fill in next steps and settle
//! a session's first checkpoint.

mod support;

use serde_json::Value;
use support::{Env, Run};

mod given_a_pending_item_about_the_unfinished_entry_e1 {
    use super::*;

    fn setup() -> Env {
        open_c2()
    }

    #[test]
    fn when_s1_deletes_e1_then_it_is_refused_only_as_unfinished() {
        let env = setup();

        let run = attempt(&env, &["entry", "delete", "e1", "--reason", "Obsolete"]);

        assert_eq!(code(&run), "ENTRY_UNFINISHED");
    }

    #[test]
    fn when_s1_logs_a_line_naming_e1_then_it_is_refused_as_checkpoint_pending() {
        let env = setup();

        let run = attempt(&env, &["log", "add", "Still on e1", "--entry", "e1"]);

        assert_eq!(code(&run), "CHECKPOINT_PENDING");
    }

    #[test]
    fn when_s1_adds_fog_to_e1_then_it_is_refused_as_checkpoint_pending() {
        let env = setup();

        let run = attempt(&env, &["fog", "add", "Which API?", "--entry", "e1"]);

        assert_eq!(code(&run), "CHECKPOINT_PENDING");
    }

    mod when_s1_adds_an_entry {
        use super::*;

        fn act() -> String {
            let env = setup();
            let run = attempt(
                &env,
                &[
                    "entry",
                    "add",
                    "Another",
                    "--workflow",
                    "work",
                    "--status",
                    "todo",
                    "--next-step",
                    "Start it",
                    "--next-by",
                    "agent",
                ],
            );
            message(&run)
        }

        #[test]
        fn then_its_message_says_entry_commands_on_an_items_entry_go_through() {
            let message = act();
            assert!(
                message.contains(
                    "an `entry` command on the entry a pending item is about, `entry delete` of it alone included"
                ),
                "{message}"
            );
        }

        #[test]
        fn then_its_message_says_fog_commands_on_an_items_fog_item_go_through() {
            let message = act();
            assert!(
                message.contains("a `fog` command on the fog item a pending item is about"),
                "{message}"
            );
        }

        // An entry that went overdue after the checkpoint opened has no
        // item, and the write that resolves it passes the hold (ADR 0006).
        #[test]
        fn then_its_message_says_a_write_resolving_an_overdue_entry_goes_through() {
            let message = act();
            assert!(
                message.contains(
                    "`entry status`, `entry workflow`, `entry move`, `entry touch`, `entry next`, or `entry edit` with a next step on an overdue entry of the session"
                ),
                "{message}"
            );
        }

        #[test]
        fn then_its_message_says_log_add_and_fog_add_stay_held_even_naming_that_entry() {
            let message = act();
            assert!(
                message.contains(
                    "a `log add` that declares nothing and `fog add` stay held, even with --entry"
                ),
                "{message}"
            );
        }
    }
}

mod given_a_pending_item_about_the_finished_entry_e1 {
    use super::*;

    /// c2 with its item c2.1 about e1, and e1 finished in the tables, as no
    /// command can leave it: every command that finishes an entry settles
    /// its items in the same write.
    fn setup() -> Env {
        let env = open_c2();
        env.sql(
            "UPDATE entries SET next_step = NULL, next_by = NULL,
                    status_id = (SELECT id FROM statuses
                                  WHERE workflow_id = entries.workflow_id
                                    AND status_group = 'done' LIMIT 1)
              WHERE number = 1",
        );
        env
    }

    #[test]
    fn when_s1_deletes_e1_and_another_entry_then_it_is_refused_as_checkpoint_pending() {
        let env = setup();
        let other = support::finished_entries(&env, "s1", 1).remove(0);

        let run = attempt(
            &env,
            &["entry", "delete", "e1", &other, "--reason", "Obsolete"],
        );

        assert_eq!(code(&run), "CHECKPOINT_PENDING");
    }

    mod when_s1_deletes_e1 {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = attempt(&env, &["entry", "delete", "e1", "--reason", "Obsolete"]);
            (env, run)
        }

        #[test]
        fn then_the_delete_succeeds() {
            let run = act().1;
            assert_eq!(run.code, 0, "{}", run.stdout);
        }

        #[test]
        fn then_its_item_is_settled_as_resolved_with_the_deletes_version() {
            let (env, run) = act();
            let item = item(&env, "c2.1");
            assert_eq!(
                (
                    item["outcome"].clone(),
                    item["settled_by"]["version"].clone()
                ),
                (
                    Value::from("resolved"),
                    run.json()["data"]["entry"]["version"].clone()
                )
            );
        }
    }
}

/// s1, its first checkpoint settled, with e1, its next step older than that
/// checkpoint, named by a line since it last changed, and the open fog item
/// f1; then `checkpoint run` opens c2: c2.1
/// entry_not_updated for e1, c2.2 open_fog for f1, c2.3 the line, and c2.4
/// the friction question.
fn open_c2() -> Env {
    let mut env = Env::new();
    env.fill_next_steps = false;
    env.settle_first_checkpoints = false;
    env.ok(&["init"]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env.ack_pending("s1");
    let s1 = ["--session", "s1"];
    let run = |args: &[&str]| env.ok(&[&s1[..], args].concat());
    run(&["checkpoint", "run"]);
    run(&["checkpoint", "settle", "c1.1", "--outcome", "none"]);
    run(&[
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
    run(&["fog", "add", "Which DB?"]);
    env.sql(&format!(
        "UPDATE entries SET checked_at = '{0}', updated_at = '{0}', next_step_changed_at = '{0}'
          WHERE number = 1",
        orcnotes_core::clock::seconds_ago(60)
    ));
    run(&["log", "add", "Looked at e1", "--entry", "e1"]);
    let opened = env.json(&["--session", "s1", "checkpoint", "run"]);
    assert_eq!(
        (opened["checkpoint"]["id"].clone(), item_kinds(&opened)),
        (
            Value::from("c2"),
            ["entry_not_updated", "open_fog", "log_line", "friction"]
                .map(str::to_owned)
                .to_vec()
        ),
        "{opened}"
    );
    env
}

fn item_kinds(opened: &Value) -> Vec<String> {
    opened["checkpoint"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["kind"].as_str().unwrap().to_owned())
        .collect()
}

/// Runs a command as s1 with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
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

fn message(run: &Run) -> String {
    run.json()["error"]["message"]
        .as_str()
        .unwrap_or("")
        .to_owned()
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
