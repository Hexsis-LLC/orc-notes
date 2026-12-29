//! What says a next step is still right at a checkpoint: a
//! `next_step_stale` item takes no `--outcome`, and is settled by confirming
//! the step with a note, one entry at a time, by the command its refusal
//! and its item give; a `drifting` item's refusal gives that command too;
//! and a `blocker_finished` item takes `still-current` with a note
//! (agent-paper-cuts FR-005 to FR-007, AC-005). The session's name needs
//! quoting, so each command has to run as printed.

mod support;

use serde_json::{Value, json};
use support::{Env, Run, shell_words};

const SESSION: &str = "Release 'x' day";

mod given_two_entries_whose_next_steps_may_be_stale {
    use super::*;

    /// e1 and e2, each edited since its next step was set, with a
    /// checkpoint open that asks about both steps.
    fn setup() -> Env {
        let env = with_entries(&["Ship", "Test"]);
        for entry in ["e1", "e2"] {
            acts(&env, &["entry", "edit", entry, "--append", "More."]);
        }
        acts(&env, &["checkpoint", "run"]);
        env
    }

    mod when_one_is_settled_as_still_current {
        use super::*;

        fn act() -> String {
            let env = setup();
            let items = ids(&env, "next_step_stale");
            message(&settle(&env, &items[..1], "still-current", &[]))
        }

        #[test]
        fn then_the_refusal_starts_with_the_command_that_confirms_its_step() {
            let message = act();
            assert!(
                message.starts_with("run `orcnotes entry next e1 --still-current --note <why> "),
                "{message}"
            );
        }

        #[test]
        fn then_the_refusal_says_nothing_of_several_items() {
            let message = act();
            assert!(!message.contains("one outcome"), "{message}");
        }
    }

    #[test]
    fn when_the_friction_item_is_settled_as_still_current_then_the_refusal_starts_with_a_command() {
        let env = setup();
        let refused = settle(&env, &ids(&env, "friction"), "still-current", &[]);
        let message = message(&refused);
        assert!(
            message.starts_with("run `orcnotes checkpoint show "),
            "{message}"
        );
    }

    mod when_both_are_settled_as_still_current {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let items = ids(&env, "next_step_stale");
            let refused = settle(&env, &items, "still-current", &["--note", "Read it."]);
            (env, refused)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().1.json()["error"]["code"], "INVALID_INPUT");
        }

        #[test]
        fn then_neither_is_settled() {
            assert_eq!(
                states(&act().0, "next_step_stale"),
                vec!["pending", "pending"]
            );
        }

        #[test]
        fn then_the_command_it_gives_for_each_run_as_printed_settles_both() {
            let (env, refused) = act();
            for command in confirmations(&refused) {
                advised(&env, &command);
            }
            assert_eq!(states(&env, "next_step_stale"), vec!["settled", "settled"]);
        }

        #[test]
        fn then_it_says_the_items_take_no_outcome() {
            let refused = act().1.json();
            assert_eq!(
                refused["error"]["details"]["items"][0]["outcomes"],
                json!([])
            );
        }

        #[test]
        fn then_it_says_one_outcome_must_suit_every_item() {
            let message = message(&act().1);
            assert!(
                message.contains("one outcome must suit every item named"),
                "{message}"
            );
        }

        #[test]
        fn then_it_says_only_the_write_that_clears_each_settles_it() {
            let message = message(&act().1);
            assert_eq!(
                message
                    .matches("which only the write that clears it settles")
                    .count(),
                2,
                "{message}"
            );
        }
    }

    mod when_one_is_settled_together_with_the_friction_item {
        use super::*;

        const WAYS: &str = "`orcnotes checkpoint show --session 'Release '\\''x'\\'' day'` gives every way to settle each";

        /// The refusal of `outcome` for both items.
        fn act(outcome: &str) -> String {
            let env = setup();
            let items = [
                &ids(&env, "next_step_stale")[..1],
                &ids(&env, "friction")[..],
            ]
            .concat();
            message(&settle(&env, &items, outcome, &["--note", "Read it."]))
        }

        #[test]
        fn then_an_outcome_neither_takes_is_refused_with_the_way_to_settle_each() {
            let message = act("still-current");
            assert!(message.contains(WAYS), "{message}");
        }

        #[test]
        fn then_an_outcome_only_the_friction_item_takes_is_refused_with_the_way_to_settle_each() {
            let message = act("none");
            assert!(message.contains(WAYS), "{message}");
        }
    }

    #[test]
    fn when_one_is_named_with_an_item_that_isnt_there_then_the_refusal_still_gives_its_confirmation()
     {
        let env = setup();
        let items = [&ids(&env, "next_step_stale")[..1], &["c9.9".to_owned()]].concat();

        let refused = settle(&env, &items, "still-current", &["--note", "Read it."]);

        assert_eq!(confirmations(&refused).len(), 1, "{}", refused.stdout);
    }

    #[test]
    fn when_the_checkpoint_is_shown_then_the_items_confirmation_run_as_printed_settles_it() {
        let env = setup();
        let item = &items(&env, "next_step_stale")[0];

        let ways = item["alternatives"].as_array().unwrap();
        let mut ways = ways.iter().filter_map(Value::as_str);
        let confirm = ways.find(|way| way.contains("--still-current"));
        advised(&env, confirm.unwrap());

        assert_eq!(states(&env, "next_step_stale"), vec!["settled", "pending"]);
    }

    #[test]
    fn when_friction_is_recorded_on_one_then_the_refusal_says_it_takes_no_outcome() {
        let env = setup();
        let items = ids(&env, "next_step_stale");

        let friction = ["--friction-kind", "error", "--friction-key", "slow-test"];
        let refused = settle(&env, &items[..1], "recorded", &friction);

        let message = refused.json()["error"]["message"].to_string();
        assert!(message.contains("which takes no --outcome"), "{message}");
    }
}

mod given_a_drifting_entry {
    use super::*;

    #[test]
    fn when_its_item_is_settled_with_an_outcome_then_the_confirmation_the_refusal_gives_settles_it()
    {
        let env = with_entries(&["Ship"]);
        for line in ["One.", "Two.", "Three."] {
            acts(&env, &["log", "add", line, "--entry", "e1"]);
        }
        acts(&env, &["checkpoint", "run"]);

        let refused = settle(&env, &ids(&env, "drifting"), "still-current", &[]);
        for command in confirmations(&refused) {
            advised(&env, &command);
        }

        assert_eq!(states(&env, "drifting"), vec!["settled"]);
    }
}

mod given_an_entry_whose_blocker_finished {
    use super::*;

    /// e1, blocked by e2, which finished, with a checkpoint open that says
    /// so.
    fn setup() -> Env {
        let env = with_entries(&["Ship", "Test"]);
        acts(&env, &["entry", "link", "e1", "--blocked-by", "e2"]);
        acts(&env, &["entry", "status", "e2", "done"]);
        acts(&env, &["checkpoint", "run"]);
        env
    }

    mod when_its_item_is_settled_as_still_current_without_a_note {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let refused = settle(&env, &ids(&env, "blocker_finished"), "still-current", &[]);
            (env, refused)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().1.json()["error"]["code"], "INVALID_INPUT");
        }

        #[test]
        fn then_it_says_to_give_a_note() {
            let message = act().1.json()["error"]["message"].to_string();
            assert!(message.contains("needs --note <text>"), "{message}");
        }

        #[test]
        fn then_it_isnt_settled() {
            assert_eq!(states(&act().0, "blocker_finished"), vec!["pending"]);
        }
    }

    #[test]
    fn when_its_item_is_settled_as_still_current_with_a_note_then_it_is_settled() {
        let env = setup();

        let note = ["--note", "Another blocker holds it."];
        settle(&env, &ids(&env, "blocker_finished"), "still-current", &note);

        assert_eq!(states(&env, "blocker_finished"), vec!["settled"]);
    }
}

/// The session [`SESSION`], ready to write, holding an entry of each title
/// in `check`/`doing`.
fn with_entries(titles: &[&str]) -> Env {
    let env = Env::new();
    env.ok(&["init"]);
    env.ok(&["session", "start", SESSION, "--harness", "claude-code"]);
    env.ack_pending(SESSION);
    for title in titles {
        let place = ["--workflow", "check", "--status", "doing"];
        acts(&env, &[&["entry", "add", title], &place[..]].concat());
    }
    env
}

/// Runs a command in the session, which must succeed.
fn acts(env: &Env, args: &[&str]) {
    env.ok(&[&["--session", SESSION], args].concat());
}

/// `checkpoint settle` of `items` with `outcome` and `extra`, as JSON.
fn settle(env: &Env, items: &[String], outcome: &str, extra: &[&str]) -> Run {
    let mut args = vec!["--json", "--session", SESSION, "checkpoint", "settle"];
    args.extend(items.iter().map(String::as_str));
    args.extend(["--outcome", outcome]);
    args.extend(extra);
    env.run(&args)
}

/// A refusal's message.
fn message(refused: &Run) -> String {
    let refused = refused.json();
    refused["error"]["message"].as_str().unwrap().to_owned()
}

/// The items of `kind` of the session's latest checkpoint.
fn items(env: &Env, kind: &str) -> Vec<Value> {
    let shown = env.json(&["--session", SESSION, "checkpoint", "show", "c2"]);
    let items = shown["data"]["checkpoint"]["items"].as_array().unwrap();
    let of_kind = items.iter().filter(|item| item["kind"] == kind);
    of_kind.cloned().collect()
}

fn ids(env: &Env, kind: &str) -> Vec<String> {
    let items = items(env, kind);
    let ids = items.iter().map(|item| item["id"].as_str().unwrap());
    ids.map(str::to_owned).collect()
}

fn states(env: &Env, kind: &str) -> Vec<String> {
    let items = items(env, kind);
    let states = items.iter().map(|item| item["state"].as_str().unwrap());
    states.map(str::to_owned).collect()
}

/// Each command in backticks that confirms a next step, in a refusal.
fn confirmations(refused: &Run) -> Vec<String> {
    let refused = refused.json();
    let message = refused["error"]["message"].as_str().unwrap();
    let commands = message.split('`').skip(1).step_by(2);
    let confirm = commands.filter(|command| command.contains("--still-current"));
    confirm.map(str::to_owned).collect()
}

/// Runs an `orcnotes …` command as advice prints it, its note filled in.
fn advised(env: &Env, command: &str) {
    let words = shell_words(&command.replace("<why>", "'Read it again.'"));
    let args: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
    env.ok(&args);
}
