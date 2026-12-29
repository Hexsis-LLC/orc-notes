//! `HUMAN_NOTE_REQUIRED` refusing a body change of an entry in a status that
//! needs the human says how to keep the note as it is: print it to a file
//! with `entry human-note`, then run the same edit with `--human-note-file`
//! (agent-friction FR-012, AC-009).

mod support;

use support::{Env, Run, noted, shell_words};

const EDIT: [&str; 5] = ["entry", "edit", "e1", "--append", "Asked again on Monday."];

/// Session s1 holding e1 "Ship" in `work`/`needs-human`, with a note and the
/// body "Waiting on the user."
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Ship",
        "--workflow",
        "work",
        "--status",
        "needs-human",
        "--body",
        "Waiting on the user.",
        "--human-note",
        &noted("Please decide."),
    ]);
    env
}

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// The refusal's message, after checking it is `HUMAN_NOTE_REQUIRED`.
fn message(run: &Run) -> String {
    let refused = run.json();
    assert_eq!(refused["error"]["code"], "HUMAN_NOTE_REQUIRED", "{refused}");
    refused["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// The commands in backticks in `text`, in order.
fn commands(text: &str) -> Vec<String> {
    text.split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// Runs the advice's `orcnotes entry human-note <entry> > <path>` with
/// `path` in place of `<path>`, writing its standard output there as a
/// shell would.
fn print_note_to(env: &Env, command: &str, path: &str) {
    let words = shell_words(command);
    let redirect = words.iter().position(|word| word == ">").unwrap();
    assert_eq!(words[redirect + 1], "<path>", "{command}");
    let args: Vec<&str> = words[1..redirect].iter().map(String::as_str).collect();
    let run = env.ok(&args);
    std::fs::write(path, run.stdout).unwrap();
}

fn show(env: &Env) -> serde_json::Value {
    env.json(&["entry", "show", "e1"])["data"]["entry"].clone()
}

fn note(env: &Env) -> String {
    env.json(&["entry", "human-note", "e1"])["data"]["human_note"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

mod given_e1_in_needs_human_with_a_note {
    use super::*;

    #[test]
    fn when_its_body_is_changed_without_a_note_then_the_advice_prints_the_note_to_a_file() {
        let env = setup();

        let advice = message(&s1(&env, &EDIT));

        assert!(
            commands(&advice).contains(&"orcnotes entry human-note e1 > <path>".to_owned()),
            "{advice}"
        );
    }

    #[test]
    fn when_its_body_is_changed_without_a_note_then_the_advice_runs_the_same_edit_with_the_file() {
        let env = setup();

        let advice = message(&s1(&env, &EDIT));

        assert!(
            advice.contains("this same `entry edit` with `--human-note-file <path>` added"),
            "{advice}"
        );
    }

    #[test]
    fn when_its_body_is_changed_without_a_note_then_the_advice_says_to_check_the_file() {
        let env = setup();

        let advice = message(&s1(&env, &EDIT));

        assert!(
            advice.contains("check that <path> holds only the note"),
            "{advice}"
        );
    }

    #[test]
    fn when_its_body_is_changed_without_a_note_then_it_still_names_the_flags() {
        let env = setup();

        let advice = message(&s1(&env, &EDIT));

        assert!(
            advice.contains("add --human-note-file <path> or --human-note <text> to this edit"),
            "{advice}"
        );
    }

    mod when_the_advice_is_followed {
        use super::*;

        fn follow(env: &Env) -> Run {
            let advice = message(&s1(env, &EDIT));
            let path = env.root.path().join("note.md");
            let path = path.to_string_lossy().into_owned();
            let print = commands(&advice)
                .into_iter()
                .find(|command| command.starts_with("orcnotes entry human-note e1"))
                .unwrap();
            print_note_to(env, &print, &path);
            let mut again = EDIT.to_vec();
            again.extend(["--human-note-file", &path]);
            s1(env, &again)
        }

        #[test]
        fn then_the_edit_succeeds() {
            let env = setup();

            let run = follow(&env);

            assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        }

        #[test]
        fn then_the_body_has_the_text_appended() {
            let env = setup();

            follow(&env);

            assert_eq!(
                show(&env)["body"],
                "Waiting on the user.\n\nAsked again on Monday."
            );
        }

        #[test]
        fn then_the_human_note_is_unchanged() {
            let env = setup();
            let before = note(&env);

            follow(&env);

            assert_eq!(note(&env), before);
        }
    }
}

// Review round 1 of #223, M4: printing a note ends it with one line break,
// so a note stored with none, or with two, comes back with one; the edit
// keeps the stored note as it was.
mod given_e1_in_needs_human_with_a_note_ending_otherwise {
    use super::*;

    /// e1 in `needs-human` with `note`, through `--human-note-file`, which
    /// keeps the text as given.
    fn setup_with(note: &str) -> Env {
        let env = Env::with_session();
        let path = env.root.path().join("first.md");
        std::fs::write(&path, note).unwrap();
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "needs-human",
            "--body",
            "Waiting on the user.",
            "--human-note-file",
            path.to_str().unwrap(),
        ]);
        env
    }

    /// Follows the advice: prints the note to a file and runs the same edit
    /// with it.
    fn follow(env: &Env) {
        let advice = message(&s1(env, &EDIT));
        let path = env.root.path().join("note.md");
        let path = path.to_string_lossy().into_owned();
        let print = commands(&advice)
            .into_iter()
            .find(|command| command.starts_with("orcnotes entry human-note e1"))
            .unwrap();
        print_note_to(env, &print, &path);
        let mut again = EDIT.to_vec();
        again.extend(["--human-note-file", &path]);
        let run = s1(env, &again);
        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    /// The fields the latest version of e1 changed.
    fn last_changed(env: &Env) -> Vec<String> {
        let history = env.json(&["entry", "history", "e1"]);
        let versions = history["data"]["versions"].as_array().unwrap();
        versions
            .iter()
            .max_by_key(|version| version["version"].as_i64())
            .unwrap()["changed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|field| field.as_str().unwrap().to_owned())
            .collect()
    }

    fn without_a_trailing_line_break() -> String {
        noted("Please decide.").trim_end().to_owned()
    }

    fn with_two_trailing_line_breaks() -> String {
        format!("{}\n", noted("Please decide."))
    }

    #[test]
    fn when_a_note_without_a_trailing_line_break_is_kept_then_it_is_byte_for_byte_the_same() {
        let note = without_a_trailing_line_break();
        let env = setup_with(&note);

        follow(&env);

        assert_eq!(super::note(&env), note);
    }

    #[test]
    fn when_a_note_without_a_trailing_line_break_is_kept_then_the_version_doesnt_change_it() {
        let env = setup_with(&without_a_trailing_line_break());

        follow(&env);

        assert!(
            !last_changed(&env).contains(&"human_note".to_owned()),
            "{:?}",
            last_changed(&env)
        );
    }

    #[test]
    fn when_a_note_with_two_trailing_line_breaks_is_kept_then_it_is_byte_for_byte_the_same() {
        let note = with_two_trailing_line_breaks();
        let env = setup_with(&note);

        follow(&env);

        assert_eq!(super::note(&env), note);
    }

    #[test]
    fn when_a_note_with_two_trailing_line_breaks_is_kept_then_the_version_doesnt_change_it() {
        let env = setup_with(&with_two_trailing_line_breaks());

        follow(&env);

        assert!(
            !last_changed(&env).contains(&"human_note".to_owned()),
            "{:?}",
            last_changed(&env)
        );
    }
}
