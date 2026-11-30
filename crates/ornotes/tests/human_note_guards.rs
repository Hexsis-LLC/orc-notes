//! The CLI refuses every path into a status that needs the human without
//! the entry's human note, and takes the notes for workflow changes from a
//! `--human-notes` file (spec FR-047, FR-048, AC-053 to AC-059).

mod support;

use support::{Env, Run, noted, noted_json};

/// Session s1 with e1 in `work`/`doing`.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "ship",
        "--workflow",
        "work",
        "--status",
        "doing",
    ]);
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

/// The refusal every guarded path gives without a note.
fn human_note_required() -> (i32, String) {
    (1, "HUMAN_NOTE_REQUIRED".to_owned())
}

/// Writes `json` to a notes file in the environment and returns its path.
fn notes_file(env: &Env, json: &str) -> String {
    let path = env.root.path().join("notes.json");
    std::fs::write(&path, noted_json(json)).unwrap();
    path.to_string_lossy().into_owned()
}

/// An entry's status and version.
fn state(env: &Env, id: &str) -> (String, i64) {
    let entry = env.json(&["entry", "show", id])["data"]["entry"].clone();
    (
        entry["status"].as_str().unwrap().to_owned(),
        entry["version"].as_i64().unwrap(),
    )
}

mod given_an_entry_in_doing {
    use super::*;

    #[test]
    fn when_it_moves_to_needs_human_without_a_note_then_it_exits_1_as_human_note_required() {
        let env = setup();

        let run = attempt(&env, &["entry", "status", "e1", "needs-human"]);

        assert_eq!(refusal(&run), human_note_required());
    }

    #[test]
    fn when_it_moves_to_needs_human_without_a_note_then_it_keeps_its_status_and_version() {
        let env = setup();
        attempt(&env, &["entry", "status", "e1", "needs-human"]);

        assert_eq!(state(&env, "e1"), ("doing".to_owned(), 1));
    }

    #[test]
    fn when_it_moves_to_needs_human_with_a_note_then_it_is_in_needs_human() {
        let env = setup();

        let envelope = env.write(&[
            "entry",
            "status",
            "e1",
            "needs-human",
            "--human-note",
            &noted("Please decide."),
        ]);

        assert_eq!(envelope["data"]["entry"]["status"], "needs-human");
    }
}

mod given_the_baseline {
    use super::*;

    #[test]
    fn when_an_entry_is_added_in_needs_human_without_a_note_then_it_exits_1_as_human_note_required()
    {
        let env = Env::with_session();

        let run = attempt(
            &env,
            &[
                "entry",
                "add",
                "x",
                "--workflow",
                "work",
                "--status",
                "needs-human",
            ],
        );

        assert_eq!(refusal(&run), human_note_required());
    }

    #[test]
    fn when_an_entry_is_added_in_needs_human_with_a_note_from_standard_input_then_it_has_that_note()
    {
        let env = Env::with_session();
        env.command(&env.repo)
            .args(env.args_with_next_step(&[
                "--session",
                "s1",
                "entry",
                "add",
                "x",
                "--workflow",
                "work",
                "--status",
                "needs-human",
                "--human-note-file",
                "-",
            ]))
            .write_stdin(noted("Please decide."))
            .assert()
            .success();

        let run = env.ok(&["entry", "human-note", "e1"]);

        assert_eq!(run.stdout.trim(), noted("Please decide.").trim());
    }
}

mod given_an_entry_in_check_and_a_fog_item {
    use super::*;

    /// e1 in `check`/`todo`, and the top-level fog item f1.
    fn setup_check() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "verify",
            "--workflow",
            "check",
            "--status",
            "todo",
        ]);
        env.write(&["fog", "add", "which host?"]);
        env
    }

    #[test]
    fn when_the_entry_moves_to_question_asked_without_a_note_then_it_exits_1_as_human_note_required()
     {
        let env = setup_check();

        let run = attempt(
            &env,
            &["entry", "workflow", "e1", "question", "--status", "asked"],
        );

        assert_eq!(refusal(&run), human_note_required());
    }

    #[test]
    fn when_the_fog_item_is_promoted_to_question_asked_without_a_note_then_it_exits_1_as_human_note_required()
     {
        let env = setup_check();

        let run = attempt(
            &env,
            &[
                "fog",
                "promote",
                "f1",
                "--workflow",
                "question",
                "--status",
                "asked",
            ],
        );

        assert_eq!(refusal(&run), human_note_required());
    }

    #[test]
    fn when_the_fog_item_is_promoted_without_a_note_then_it_stays_open() {
        let env = setup_check();
        attempt(
            &env,
            &[
                "fog",
                "promote",
                "f1",
                "--workflow",
                "question",
                "--status",
                "asked",
            ],
        );

        let envelope = env.json(&["fog", "list"]);

        assert_eq!(
            envelope["data"]["fog"][0]["resolution"],
            serde_json::Value::Null
        );
    }
}

mod given_an_entry_deleted_while_waiting_on_the_human {
    use super::*;

    #[test]
    fn when_it_is_restored_without_a_note_then_it_exits_1_as_human_note_required() {
        let env = setup();
        env.write(&[
            "entry",
            "status",
            "e1",
            "needs-human",
            "--human-note",
            &noted("Please decide."),
        ]);
        // An unfinished entry can't be deleted, so it is deleted directly, as
        // data written before that guard may hold it.
        env.sql("UPDATE entries SET deleted_at = 'now' WHERE number = 1");

        let run = attempt(
            &env,
            &["entry", "restore", "e1", "--reason", "still needed"],
        );

        assert_eq!(refusal(&run), human_note_required());
    }
}

mod given_an_entry_waiting_on_the_human {
    use super::*;

    /// e1 moved to `needs-human` with a note.
    fn setup_waiting() -> Env {
        let env = setup();
        env.write(&[
            "entry",
            "status",
            "e1",
            "needs-human",
            "--human-note",
            &noted("Please decide."),
        ]);
        env
    }

    #[test]
    fn when_its_body_is_replaced_without_a_note_then_it_exits_1_as_human_note_required() {
        let env = setup_waiting();

        let run = attempt(&env, &["entry", "edit", "e1", "--body", "new"]);

        assert_eq!(refusal(&run), human_note_required());
    }

    #[test]
    fn when_text_is_appended_without_a_note_then_it_exits_1_as_human_note_required() {
        let env = setup_waiting();

        let run = attempt(&env, &["entry", "edit", "e1", "--append", "more"]);

        assert_eq!(refusal(&run), human_note_required());
    }

    #[test]
    fn when_its_body_is_replaced_with_a_note_then_both_change_in_one_version() {
        let env = setup_waiting();

        let envelope = env.write(&[
            "entry",
            "edit",
            "e1",
            "--body",
            "new",
            "--human-note",
            &noted("Still waiting on you."),
        ]);

        assert_eq!(envelope["data"]["entry"]["version"], 3);
    }

    #[test]
    fn when_only_its_title_is_edited_then_it_succeeds() {
        let env = setup_waiting();

        let envelope = env.write(&["entry", "edit", "e1", "--title", "Renamed"]);

        assert_eq!(envelope["data"]["entry"]["title"], "Renamed");
    }
}

mod given_entries_in_waiting {
    use super::*;

    /// e1 and e2 in `work`/`waiting`, and e3 in `work`/`todo`.
    fn setup_waiting() -> Env {
        let env = Env::with_session();
        for (title, status) in [("one", "waiting"), ("two", "waiting"), ("three", "todo")] {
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

    /// `workflow status set work waiting --needs-human` with `extra` flags.
    fn mark(env: &Env, extra: &[&str]) -> Run {
        let mut args = vec![
            "workflow",
            "status",
            "set",
            "work",
            "waiting",
            "--needs-human",
        ];
        args.extend_from_slice(extra);
        attempt(env, &args)
    }

    mod when_waiting_is_marked_as_needing_the_human_without_notes {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup_waiting();
            let run = mark(&env, &[]);
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_human_note_required() {
            assert_eq!(refusal(&act().1), human_note_required());
        }

        #[test]
        fn then_the_details_list_e1_and_e2() {
            let ids: Vec<String> = act().1.json()["error"]["details"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| entry["id"].as_str().unwrap().to_owned())
                .collect();
            assert_eq!(ids, ["e1", "e2"]);
        }

        #[test]
        fn then_the_status_is_unchanged() {
            let (env, _) = act();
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
    }

    #[test]
    fn when_waiting_is_marked_with_notes_for_only_e1_then_it_exits_1_as_invalid_input() {
        let env = setup_waiting();
        let path = notes_file(&env, r#"{"e1": "One."}"#);

        let run = mark(&env, &["--human-notes", &path]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_waiting_is_marked_with_notes_naming_e3_then_it_exits_1_as_invalid_input() {
        let env = setup_waiting();
        let path = notes_file(&env, r#"{"e1": "One.", "e2": "Two.", "e3": "Three."}"#);

        let run = mark(&env, &["--human-notes", &path]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_waiting_is_marked_with_a_blank_note_then_it_exits_1_as_invalid_input() {
        let env = setup_waiting();
        let path = notes_file(&env, r#"{"e1": "One.", "e2": " "}"#);

        let run = mark(&env, &["--human-notes", &path]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    mod when_waiting_is_marked_with_notes_for_exactly_e1_and_e2 {
        use super::*;

        fn act() -> Env {
            let env = setup_waiting();
            let path = notes_file(&env, r#"{"e1": "One.", "e2": "Two."}"#);
            assert_eq!(mark(&env, &["--human-notes", &path]).code, 0);
            env
        }

        #[test]
        fn then_e1_has_its_note() {
            assert_eq!(
                act().ok(&["entry", "human-note", "e1"]).stdout.trim(),
                noted("One.").trim()
            );
        }

        #[test]
        fn then_e2_has_its_note() {
            assert_eq!(
                act().ok(&["entry", "human-note", "e2"]).stdout.trim(),
                noted("Two.").trim()
            );
        }
    }
}

mod given_entries_in_doing {
    use super::*;

    /// e1 and e2 in `work`/`doing`, and e3 in `check`/`doing`.
    fn setup_doing() -> Env {
        let env = setup();
        env.write(&[
            "entry",
            "add",
            "two",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        env.write(&[
            "entry",
            "add",
            "three",
            "--workflow",
            "check",
            "--status",
            "doing",
        ]);
        env
    }

    /// Runs a workflow change without notes, and returns its refusal with
    /// e1's status and version after it.
    fn refused(args: &[&str]) -> ((i32, String), (String, i64)) {
        let env = setup_doing();
        let run = attempt(&env, args);
        (refusal(&run), state(&env, "e1"))
    }

    /// The refusal and e1's unchanged status and version.
    fn expected() -> ((i32, String), (String, i64)) {
        (human_note_required(), ("doing".to_owned(), 1))
    }

    #[test]
    fn when_doing_is_merged_into_needs_human_then_it_is_refused_and_nothing_moves() {
        assert_eq!(
            refused(&[
                "workflow",
                "status",
                "merge",
                "work",
                "doing",
                "--into",
                "needs-human",
                "--reason",
                "reshaping the workflow"
            ]),
            expected()
        );
    }

    #[test]
    fn when_doing_is_removed_moving_its_entries_to_needs_human_then_it_is_refused_and_nothing_moves()
     {
        assert_eq!(
            refused(&[
                "workflow",
                "status",
                "remove",
                "work",
                "doing",
                "--move-to",
                "needs-human",
                "--reason",
                "reshaping the workflow"
            ]),
            expected()
        );
    }

    #[test]
    fn when_its_entries_move_to_question_asked_then_it_is_refused_and_nothing_moves() {
        assert_eq!(
            refused(&[
                "workflow",
                "move-entries",
                "--from",
                "work:doing",
                "--to",
                "question:asked",
                "--reason",
                "reshaping the workflow"
            ]),
            expected()
        );
    }

    #[test]
    fn when_work_is_deleted_moving_its_entries_to_question_asked_then_it_is_refused_and_nothing_moves()
     {
        assert_eq!(
            refused(&[
                "workflow",
                "delete",
                "work",
                "--move-to",
                "question:asked",
                "--reason",
                "reshaping the workflow"
            ]),
            expected()
        );
    }

    #[test]
    fn when_its_entries_move_to_question_asked_with_their_notes_then_they_are_asked() {
        let env = setup_doing();
        let path = notes_file(&env, r#"{"e1": "One.", "e2": "Two."}"#);

        env.write(&[
            "workflow",
            "move-entries",
            "--from",
            "work:doing",
            "--to",
            "question:asked",
            "--reason",
            "reshaping the workflow",
            "--human-notes",
            &path,
        ]);

        assert_eq!(state(&env, "e2").0, "asked");
    }
}
