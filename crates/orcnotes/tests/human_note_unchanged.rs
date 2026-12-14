//! `orcnotes entry edit <entry> --append <text> --human-note-unchanged`: on
//! an entry in a status that needs the human, appends the text without
//! rewriting the human note, and its version records that the agent kept
//! the note (`human note kept` in history, `human_note_unchanged: true` in
//! JSON). The flag goes only with `--append`, never with another body or
//! note flag, and only on an entry in a status that needs the human; and
//! `HUMAN_NOTE_REQUIRED` refusing a plain `--append` offers it first
//! (agent-friction FR-022, FR-023, AC-015).

mod support;

use serde_json::Value;
use support::{Env, Run, noted, shell_words};

const NOTE: &str = "Please decide.";
const APPEND: &str = "Asked again on Monday.";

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
        &noted(NOTE),
    ]);
    env
}

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// `entry edit e1 --append <APPEND> --human-note-unchanged`, with `extra`
/// after it.
fn keep(env: &Env, extra: &[&str]) -> Run {
    let mut args = vec![
        "entry",
        "edit",
        "e1",
        "--append",
        APPEND,
        "--human-note-unchanged",
    ];
    args.extend_from_slice(extra);
    s1(env, &args)
}

fn shown(env: &Env) -> Value {
    env.json(&["entry", "show", "e1"])["data"]["entry"].clone()
}

fn note(env: &Env) -> String {
    env.json(&["entry", "human-note", "e1"])["data"]["human_note"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn versions(env: &Env) -> Vec<Value> {
    env.json(&["entry", "history", "e1"])["data"]["versions"]
        .as_array()
        .unwrap()
        .clone()
}

fn code(run: &Run) -> Value {
    run.json()["error"]["code"].clone()
}

/// The commands in backticks in `text`, in order.
fn commands(text: &str) -> Vec<String> {
    text.split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// Runs `command`, an `orcnotes …` command as advice gives it, as JSON.
fn run_advised(env: &Env, command: &str) -> Run {
    let words = shell_words(command);
    let mut args = vec!["--json"];
    args.extend(words.iter().skip(1).map(String::as_str));
    env.run(&args)
}

mod given_e1_in_needs_human_with_a_note {
    use super::*;

    mod when_text_is_appended_keeping_the_note {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = keep(&env, &[]);
            (env, run)
        }

        #[test]
        fn then_it_succeeds() {
            let (_, run) = act();
            assert_eq!(run.code, 0, "{}", run.stdout);
        }

        #[test]
        fn then_the_body_ends_with_the_text() {
            let (env, _) = act();
            let body = shown(&env)["body"].as_str().unwrap_or_default().to_owned();
            assert!(body.ends_with(APPEND), "{body}");
        }

        #[test]
        fn then_the_human_note_is_unchanged() {
            let (env, _) = act();
            assert_eq!(note(&env).trim_end(), noted(NOTE).trim_end());
        }

        #[test]
        fn then_its_version_gives_human_note_unchanged_true() {
            let (env, _) = act();
            let last = versions(&env).last().cloned().unwrap();
            assert_eq!(last["human_note_unchanged"], true, "{last}");
        }

        #[test]
        fn then_its_version_changes_the_body_alone() {
            let (env, _) = act();
            let last = versions(&env).last().cloned().unwrap();
            assert_eq!(last["changed"], serde_json::json!(["body"]));
        }

        #[test]
        fn then_the_history_shows_human_note_kept() {
            let (env, _) = act();
            let history = env.ok(&["entry", "history", "e1"]).stdout;
            let last = history.lines().last().unwrap_or_default().to_owned();
            assert!(last.contains("human note kept"), "{history}");
        }

        #[test]
        fn then_the_version_before_gives_human_note_unchanged_false() {
            let (env, _) = act();
            let first = versions(&env).first().cloned().unwrap();
            assert_eq!(first["human_note_unchanged"], false, "{first}");
        }
    }

    mod when_text_is_appended_keeping_the_note_with_a_new_title {
        use super::*;

        #[test]
        fn then_it_succeeds() {
            let env = setup();
            let run = keep(&env, &["--title", "Ship it"]);
            assert_eq!(run.code, 0, "{}", run.stdout);
        }
    }

    mod when_text_is_appended_without_a_note {
        use super::*;

        fn advice(env: &Env) -> String {
            let refused = s1(env, &["entry", "edit", "e1", "--append", APPEND]).json();
            assert_eq!(refused["error"]["code"], "HUMAN_NOTE_REQUIRED", "{refused}");
            refused["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        }

        #[test]
        fn then_the_first_command_of_its_advice_keeps_the_note() {
            let env = setup();
            let advice = advice(&env);
            let first = commands(&advice).into_iter().next().unwrap_or_default();
            assert!(first.contains("--human-note-unchanged"), "{advice}");
        }

        #[test]
        fn then_the_first_command_of_its_advice_run_as_given_succeeds() {
            let env = setup();
            let advice = advice(&env);
            let first = commands(&advice).into_iter().next().unwrap_or_default();
            let run = run_advised(&env, &first);
            assert_eq!(run.code, 0, "{first}: {}", run.stdout);
        }

        #[test]
        fn then_the_first_command_of_its_advice_appends_the_same_text() {
            let env = setup();
            let advice = advice(&env);
            let first = commands(&advice).into_iter().next().unwrap_or_default();
            run_advised(&env, &first);
            let body = shown(&env)["body"].as_str().unwrap_or_default().to_owned();
            assert!(body.ends_with(APPEND), "{body}");
        }

        #[test]
        fn then_its_advice_still_says_how_to_rewrite_the_note() {
            let env = setup();
            let advice = advice(&env);
            assert!(
                advice.contains("add --human-note-file <path> or --human-note <text> to this edit"),
                "{advice}"
            );
        }
    }

    mod when_the_flag_goes_with_another_body_or_note_flag {
        use super::*;

        #[test]
        fn then_with_a_body_it_is_refused_with_invalid_input() {
            let env = setup();
            let run = s1(
                &env,
                &[
                    "entry",
                    "edit",
                    "e1",
                    "--body",
                    "New body.",
                    "--human-note-unchanged",
                ],
            );
            assert_eq!(code(&run), "INVALID_INPUT", "{}", run.stdout);
        }

        #[test]
        fn then_with_a_body_file_it_is_refused_with_invalid_input() {
            let env = setup();
            let path = env.root.path().join("body.md");
            std::fs::write(&path, "New body.").unwrap();
            let path = path.to_string_lossy().into_owned();
            let run = s1(
                &env,
                &[
                    "entry",
                    "edit",
                    "e1",
                    "--body-file",
                    &path,
                    "--human-note-unchanged",
                ],
            );
            assert_eq!(code(&run), "INVALID_INPUT", "{}", run.stdout);
        }

        #[test]
        fn then_with_clear_body_it_is_refused_with_invalid_input() {
            let env = setup();
            let run = s1(
                &env,
                &[
                    "entry",
                    "edit",
                    "e1",
                    "--clear-body",
                    "--human-note-unchanged",
                ],
            );
            assert_eq!(code(&run), "INVALID_INPUT", "{}", run.stdout);
        }

        #[test]
        fn then_with_a_human_note_it_is_refused_with_invalid_input() {
            let env = setup();
            let run = keep(&env, &["--human-note", &noted("Decide now.")]);
            assert_eq!(code(&run), "INVALID_INPUT", "{}", run.stdout);
        }

        #[test]
        fn then_with_a_human_note_file_it_is_refused_with_invalid_input() {
            let env = setup();
            let path = env.root.path().join("note.md");
            std::fs::write(&path, noted("Decide now.")).unwrap();
            let path = path.to_string_lossy().into_owned();
            let run = keep(&env, &["--human-note-file", &path]);
            assert_eq!(code(&run), "INVALID_INPUT", "{}", run.stdout);
        }

        #[test]
        fn then_with_a_human_note_it_writes_no_version() {
            let env = setup();
            let before = versions(&env).len();
            keep(&env, &["--human-note", &noted("Decide now.")]);
            assert_eq!(versions(&env).len(), before);
        }
    }

    mod when_the_flag_is_given_without_append {
        use super::*;

        #[test]
        fn then_alone_it_is_refused_with_invalid_input() {
            let env = setup();
            let run = s1(&env, &["entry", "edit", "e1", "--human-note-unchanged"]);
            assert_eq!(code(&run), "INVALID_INPUT", "{}", run.stdout);
        }

        #[test]
        fn then_with_a_title_it_is_refused_with_invalid_input() {
            let env = setup();
            let run = s1(
                &env,
                &[
                    "entry",
                    "edit",
                    "e1",
                    "--title",
                    "Ship it",
                    "--human-note-unchanged",
                ],
            );
            assert_eq!(code(&run), "INVALID_INPUT", "{}", run.stdout);
        }
    }
}

mod given_e1_in_doing_then_e2_in_needs_human_with_a_note {
    use super::*;

    /// e1 in `doing` with two versions, then e2 "Ask" in `needs-human` with
    /// a note, so e2's versions aren't the first rows.
    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env.write(&["entry", "edit", "e1", "--append", "More."]);
        env.write(&[
            "entry",
            "add",
            "Ask",
            "--workflow",
            "work",
            "--status",
            "needs-human",
            "--human-note",
            &noted(NOTE),
        ]);
        env
    }

    fn versions_of(env: &Env, entry: &str) -> Vec<Value> {
        env.json(&["entry", "history", entry])["data"]["versions"]
            .as_array()
            .unwrap()
            .clone()
    }

    mod when_text_is_appended_to_e2_keeping_the_note {
        use super::*;

        fn act() -> Env {
            let env = setup();
            env.write(&[
                "entry",
                "edit",
                "e2",
                "--append",
                APPEND,
                "--human-note-unchanged",
            ]);
            env
        }

        #[test]
        fn then_e2s_version_gives_human_note_unchanged_true() {
            let env = act();
            let last = versions_of(&env, "e2").last().cloned().unwrap();
            assert_eq!(last["human_note_unchanged"], true, "{last}");
        }

        #[test]
        fn then_no_version_of_e1_gives_human_note_unchanged_true() {
            let env = act();
            let kept: Vec<Value> = versions_of(&env, "e1")
                .into_iter()
                .filter(|version| version["human_note_unchanged"] == true)
                .collect();
            assert!(kept.is_empty(), "{kept:?}");
        }
    }
}

mod given_e1_in_doing {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env
    }

    #[test]
    fn when_text_is_appended_keeping_the_note_then_it_is_refused_with_invalid_input() {
        let env = setup();
        let run = keep(&env, &[]);
        assert_eq!(code(&run), "INVALID_INPUT", "{}", run.stdout);
    }

    #[test]
    fn when_text_is_appended_keeping_the_note_then_the_body_is_unchanged() {
        let env = setup();
        let before = shown(&env)["body"].clone();
        keep(&env, &[]);
        assert_eq!(shown(&env)["body"], before);
    }
}
