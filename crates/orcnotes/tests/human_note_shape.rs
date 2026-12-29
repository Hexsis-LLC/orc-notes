//! Every path that writes a human note refuses one that isn't in the
//! required shape with `HUMAN_NOTE_INVALID` and changes nothing, and shows
//! the template.

mod support;

use serde_json::Value;
use support::{Env, Run, noted};

/// A note with only the first heading.
const MALFORMED: &str = "## What this is\n\nEntry e1 is the release.\n";

/// Session s1 with e1 "ship" in `work`/`doing`, and e2 and e3 in
/// `work`/`waiting`.
fn setup() -> Env {
    let env = Env::with_session();
    for (title, status) in [("ship", "doing"), ("two", "waiting"), ("three", "waiting")] {
        env.write(&[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            status,
        ]);
    }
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

fn human_note_invalid() -> (i32, String) {
    (1, "HUMAN_NOTE_INVALID".to_owned())
}

/// Writes `text` to a file in the environment and returns its path.
fn file(env: &Env, name: &str, text: &str) -> String {
    let path = env.root.path().join(name);
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

/// s1's write count.
fn write_count(env: &Env) -> i64 {
    env.json(&["session", "list"])["data"]["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|session| session["name"] == "s1")
        .unwrap()["write_count"]
        .as_i64()
        .unwrap()
}

/// An entry as `entry show` gives it.
fn entry(env: &Env, id: &str) -> Value {
    env.json(&["entry", "show", id])["data"]["entry"].clone()
}

/// What a refused write must leave as it was: s1's write count, how many
/// entries there are, and e1's version, status, and whether it has a note.
fn snapshot(env: &Env) -> (i64, usize, Value, Value, Value) {
    let e1 = entry(env, "e1");
    let entries = env.json(&["entry", "list", "--all"])["data"]["entries"]
        .as_array()
        .unwrap()
        .len();
    (
        write_count(env),
        entries,
        e1["version"].clone(),
        e1["status"].clone(),
        e1["has_human_note"].clone(),
    )
}

/// Runs `args` on a fresh setup, returning the run and whether the snapshot
/// is the same after it as before.
fn refused_unchanged(args: impl Fn(&Env) -> Vec<String>) -> (Run, bool) {
    let env = setup();
    let before = snapshot(&env);
    let args = args(&env);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let run = attempt(&env, &args);
    (run, snapshot(&env) == before)
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

mod given_a_note_that_isnt_in_the_required_shape {
    use super::*;

    mod when_an_entry_is_added_with_it_in_human_note {
        use super::*;

        fn act() -> (Run, bool) {
            refused_unchanged(|_| {
                strings(&[
                    "entry",
                    "add",
                    "ask",
                    "--workflow",
                    "work",
                    "--status",
                    "needs-human",
                    "--human-note",
                    MALFORMED,
                ])
            })
        }

        #[test]
        fn then_it_exits_1_as_human_note_invalid() {
            assert_eq!(refusal(&act().0), human_note_invalid());
        }

        #[test]
        fn then_nothing_changes() {
            assert!(act().1);
        }
    }

    mod when_an_entry_moves_with_it_in_human_note_file {
        use super::*;

        fn act() -> (Run, bool) {
            refused_unchanged(|env| {
                let path = file(env, "note.md", MALFORMED);
                strings(&[
                    "entry",
                    "status",
                    "e1",
                    "needs-human",
                    "--human-note-file",
                    &path,
                ])
            })
        }

        #[test]
        fn then_it_exits_1_as_human_note_invalid() {
            assert_eq!(refusal(&act().0), human_note_invalid());
        }

        #[test]
        fn then_nothing_changes() {
            assert!(act().1);
        }
    }

    mod when_it_is_set_with_text {
        use super::*;

        fn act() -> (Run, bool) {
            refused_unchanged(|_| {
                strings(&["entry", "human-note", "set", "e1", "--text", MALFORMED])
            })
        }

        #[test]
        fn then_it_exits_1_as_human_note_invalid() {
            assert_eq!(refusal(&act().0), human_note_invalid());
        }

        #[test]
        fn then_nothing_changes() {
            assert!(act().1);
        }
    }

    mod when_it_is_set_from_a_file {
        use super::*;

        fn act() -> (Run, bool) {
            refused_unchanged(|env| {
                let path = file(env, "note.md", MALFORMED);
                strings(&["entry", "human-note", "set", "e1", "--file", &path])
            })
        }

        #[test]
        fn then_it_exits_1_as_human_note_invalid() {
            assert_eq!(refusal(&act().0), human_note_invalid());
        }

        #[test]
        fn then_nothing_changes() {
            assert!(act().1);
        }
    }

    mod when_it_is_one_of_the_human_notes_marking_waiting_as_needing_the_human {
        use super::*;

        /// Marks `work`/`waiting` as needing the human with a good note for
        /// e2 and the malformed one for e3.
        fn mark(env: &Env) -> Vec<String> {
            let notes = serde_json::json!({ "e2": noted("Two."), "e3": MALFORMED }).to_string();
            let path = file(env, "notes.json", &notes);
            strings(&[
                "workflow",
                "status",
                "set",
                "work",
                "waiting",
                "--needs-human",
                "--human-notes",
                &path,
            ])
        }

        #[test]
        fn then_it_exits_1_as_human_note_invalid() {
            assert_eq!(refusal(&refused_unchanged(mark).0), human_note_invalid());
        }

        #[test]
        fn then_the_details_name_the_entry_whose_note_is_malformed() {
            let run = refused_unchanged(mark).0;
            assert_eq!(run.json()["error"]["details"]["entries"][0]["id"], "e3");
        }

        #[test]
        fn then_waiting_doesnt_need_the_human() {
            let env = setup();
            let args = mark(&env);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            attempt(&env, &args);
            let workflow = env.json(&["workflow", "show", "work"]);
            let waiting = workflow["data"]["workflow"]["statuses"]
                .as_array()
                .unwrap()
                .iter()
                .find(|status| status["name"] == "waiting")
                .unwrap()
                .clone();
            assert_eq!(waiting["needs_human"], false);
        }

        #[test]
        fn then_the_write_count_is_unchanged() {
            assert!(refused_unchanged(mark).1);
        }
    }

    mod when_it_is_set_and_the_refusal_is_printed_as_text {
        use super::*;

        fn act() -> Run {
            let env = setup();
            env.run(&[
                "--session",
                "s1",
                "entry",
                "human-note",
                "set",
                "e1",
                "--text",
                MALFORMED,
            ])
        }

        #[test]
        fn then_it_names_a_missing_heading() {
            assert!(act().stderr.contains("`## How to answer`"));
        }

        #[test]
        fn then_it_shows_the_template() {
            assert!(act().stderr.contains(orcnotes_core::note_shape::TEMPLATE));
        }
    }
}

mod given_a_note_in_the_required_shape {
    use super::*;

    #[test]
    fn when_it_is_set_from_a_file_then_the_entry_has_it() {
        let env = setup();
        let path = file(&env, "note.md", &noted("Pick a channel."));

        env.write(&["entry", "human-note", "set", "e1", "--file", &path]);

        assert_eq!(
            env.ok(&["entry", "human-note", "e1"]).stdout.trim(),
            noted("Pick a channel.").trim()
        );
    }
}

mod given_a_note_file_that_starts_with_a_byte_order_mark {
    use super::*;

    #[test]
    fn when_it_is_set_then_the_stored_note_has_no_byte_order_mark() {
        let env = setup();
        let path = file(
            &env,
            "note.md",
            &format!("\u{FEFF}{}", noted("Pick a channel.")),
        );

        env.write(&["entry", "human-note", "set", "e1", "--file", &path]);

        let stored = env.json(&["entry", "human-note", "e1"])["data"]["human_note"].clone();
        assert_eq!(stored, noted("Pick a channel."));
    }
}

mod given_the_template_a_refusal_shows {
    use super::*;

    /// The template, taken from the refusal's message: everything after its
    /// first blank line.
    fn template_from_refusal(env: &Env) -> String {
        let run = attempt(
            env,
            &["entry", "human-note", "set", "e1", "--text", MALFORMED],
        );
        let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
        let start = message
            .find("\n\n")
            .expect("the message shows the template");
        message[start + 2..].to_owned()
    }

    #[test]
    fn when_it_is_filled_in_and_given_as_the_note_then_the_command_succeeds() {
        let env = setup();
        let template = template_from_refusal(&env);
        // Its first line says how to fill it in.
        let lines = template.lines().skip(1);
        let filled: Vec<&str> = lines
            .map(|line| match line.starts_with("<!--") {
                true => "What the person reads.",
                false => line,
            })
            .collect();
        let filled = filled.join("\n");

        let run = attempt(
            &env,
            &["entry", "human-note", "set", "e1", "--text", &filled],
        );

        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}
