//! `FRICTION_KEY_EXISTS` gives the command that records the friction under
//! the workspace's own key, and it runs as printed in the state it's
//! printed in: with a checkpoint open, with the key pending in another
//! session, and for a settle that names several keys (agent-paper-cuts
//! FR-045, #246).

mod support;

use serde_json::{Value, json};
use support::{Env, Run, shell_words};

/// A note that needs quoting, and holds a code span.
const NOTE: &str = "It's `two\nlines`; $(: > ran)";

mod given_a_prefixed_key_recorded_with_a_checkpoint_open {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&[
            "--session",
            "s1",
            "friction",
            "add",
            "shell",
            "--key",
            "a:x",
        ]);
        env.ok(&["--session", "s1", "checkpoint", "run"]);
        env
    }

    /// Records the bare key as another kind of friction.
    fn repeat(env: &Env) -> Run {
        let add = ["friction", "add", "error", "--key", "x"];
        env.run(&[&["--session", "s1"], &add[..], &["--note", NOTE]].concat())
    }

    #[test]
    fn when_the_bare_key_is_added_then_it_is_refused_with_friction_key_exists() {
        assert!(
            repeat(&setup())
                .stderr
                .contains("REFUSED FRICTION_KEY_EXISTS")
        );
    }

    #[test]
    fn when_the_command_it_advises_runs_then_the_first_key_has_both() {
        let env = setup();
        let refused = repeat(&env);

        run_advised(&env, &refused);

        assert_eq!(notes(&env, "a:x"), [json!(null), json!(NOTE)]);
    }

    #[test]
    fn when_the_bare_key_is_added_as_json_then_the_details_give_each_key_and_its_command() {
        let add = ["--json", "--session", "s1", "friction", "add", "error"];
        let refused = setup().run(&[&add[..], &["--key", "x"]].concat());

        assert_eq!(
            refused.json()["error"]["details"],
            json!({
                "key": "x",
                "existing": [{
                    "key": "a:x",
                    "kind": "shell",
                    "command": "orcnotes friction add shell --key a:x --session s1",
                }],
            })
        );
    }
}

mod given_a_bare_key_pending_in_another_session {
    use super::*;

    #[test]
    fn when_the_command_the_refusal_advises_runs_then_the_bare_key_counts_it() {
        let env = Env::with_session();
        env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        env.ack_pending("s2");
        for _ in 0..3 {
            env.ok(&["--session", "s2", "friction", "add", "shell", "--key", "x"]);
        }
        let refused = env.run(&[
            "--session",
            "s1",
            "friction",
            "add",
            "shell",
            "--key",
            "a:x",
        ]);

        run_advised(&env, &refused);

        assert_eq!(notes(&env, "x").len(), 4);
    }
}

mod given_the_friction_question_open_and_two_keys_recorded {
    use super::*;

    /// `x` twice, so that one more makes it pending, and `a:y`.
    fn setup() -> Env {
        let env = Env::with_session();
        for key in ["x", "x", "a:y"] {
            env.ok(&["--session", "s1", "friction", "add", "shell", "--key", key]);
        }
        env.ok(&["--session", "s1", "checkpoint", "run"]);
        env
    }

    /// Settles c2.1 recording a new key, repeats of the two, and two new
    /// ones that repeat each other.
    fn settle(env: &Env) -> Run {
        let mut args = vec!["--session", "s1", "checkpoint", "settle", "c2.1"];
        args.extend(["--outcome", "recorded"]);
        for key in ["new", "a:x", "y", "b:z", "z"] {
            args.extend(["--friction-kind", "shell", "--friction-key", key]);
            args.extend(["--friction-note", NOTE]);
        }
        env.run(&args)
    }

    #[test]
    fn when_a_settle_repeats_them_then_it_is_refused_with_friction_key_exists() {
        assert!(
            settle(&setup())
                .stderr
                .contains("REFUSED FRICTION_KEY_EXISTS")
        );
    }

    #[test]
    fn when_the_command_it_advises_runs_then_each_cause_counts_under_one_key() {
        let env = setup();
        let refused = settle(&env);

        run_advised(&env, &refused);

        let counts = ["x", "a:y", "new", "b:z"].map(|key| (key, notes(&env, key).len()));
        assert_eq!(counts, [("x", 3), ("a:y", 2), ("new", 1), ("b:z", 2)]);
    }

    #[test]
    fn when_the_command_it_advises_runs_then_the_item_is_settled() {
        let env = setup();
        let refused = settle(&env);

        run_advised(&env, &refused);

        let shown = env.json(&["--session", "s1", "checkpoint", "show", "c2"]);
        let item = &shown["data"]["checkpoint"]["items"][0];
        assert_eq!(item["outcome"], "recorded", "{shown}");
    }
}

mod given_a_prefixed_key_and_two_instructions_pending {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&[
            "--session",
            "s1",
            "friction",
            "add",
            "shell",
            "--key",
            "a:x",
        ]);
        let add = ["instructions", "add", "Read the map."];
        env.ok(&[&add[..], &["--layer", "global", "--cadence", "start"]].concat());
        env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        env
    }

    /// Records the bare key, carrying both instructions out.
    fn repeat(env: &Env) -> Run {
        let add = ["--session", "s2", "friction", "add", "shell", "--key", "x"];
        let [one, other] = &pending(env)[..] else {
            panic!("two instructions are pending");
        };
        env.run(&[&add[..], &["--for", one, "--for", other]].concat())
    }

    #[test]
    fn when_the_command_the_refusal_advises_runs_then_the_first_key_counts_it() {
        let env = setup();
        let refused = repeat(&env);

        run_advised(&env, &refused);

        assert_eq!(notes(&env, "a:x").len(), 2);
    }

    #[test]
    fn when_the_command_the_refusal_advises_runs_then_both_instructions_are_acknowledged() {
        let env = setup();
        let refused = repeat(&env);

        run_advised(&env, &refused);

        assert!(pending(&env).is_empty());
    }

    /// The IDs of the instructions pending in s2.
    fn pending(env: &Env) -> Vec<String> {
        let listed = env.json(&["--session", "s2", "instructions", "pending"]);
        listed["data"]["pending_instructions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| one["id"].as_str().unwrap().to_owned())
            .collect()
    }
}

mod given_the_friction_question_open_and_a_key_of_another_kind {
    use super::*;

    #[test]
    fn when_a_settle_gives_that_key_the_wrong_kind_after_a_repeat_then_the_command_it_advises_records_both()
     {
        let env = Env::with_session();
        for (kind, key) in [("shell", "a:x"), ("tool-gap", "b:y")] {
            env.ok(&["--session", "s1", "friction", "add", kind, "--key", key]);
        }
        env.ok(&["--session", "s1", "checkpoint", "run"]);
        let mut settle = vec!["--session", "s1", "checkpoint", "settle", "c2.1"];
        settle.extend(["--outcome", "recorded"]);
        for key in ["x", "b:y"] {
            settle.extend(["--friction-kind", "shell", "--friction-key", key]);
        }
        let refused = env.run(&settle);

        run_advised(&env, &refused);

        let counts = ["a:x", "b:y"].map(|key| notes(&env, key).len());
        assert_eq!(counts, [2, 2]);
    }
}

/// Runs the first command `refused` gives in its text, as a shell splits it.
fn run_advised(env: &Env, refused: &Run) {
    let command = spans(&refused.stderr)
        .into_iter()
        .find(|span| span.starts_with("orcnotes "))
        .unwrap_or_else(|| panic!("no command in {refused:?}"));
    let words = shell_words(&command);
    let words: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
    let run = env.run(&words);
    assert_eq!(run.code, 0, "`{command}`: {run:?}");
}

/// Each Markdown code span of `text`, whatever its fence.
fn spans(text: &str) -> Vec<String> {
    let mut spans = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('`') {
        let after = rest[start..].trim_start_matches('`');
        let fence = &rest[start..rest.len() - after.len()];
        let end = after.find(fence).expect("the span ends");
        spans.push(after[..end].to_owned());
        rest = &after[end + fence.len()..];
    }
    spans
}

/// The notes of `key`'s occurrences, oldest first.
fn notes(env: &Env, key: &str) -> Vec<Value> {
    let shown = env.json(&["friction", "show", key]);
    let mut notes: Vec<Value> = shown["data"]["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .map(|occurrence| occurrence["note"].clone())
        .collect();
    notes.sort_by_key(|note| note.is_string());
    notes
}
