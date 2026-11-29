//! `--human-notes` is refused with `INVALID_INPUT` on a workflow change that
//! puts no live entry into a status that needs the human, and a notes file
//! holding an empty object is refused the same way (spec FR-047).

mod support;

use support::{Env, Run, noted_json};

/// Session s1 with e1 in `work`/`todo` and e2 in `check`/`todo`, so `work`'s
/// `waiting` and `needs-human` hold no entries.
fn setup() -> Env {
    let env = Env::with_session();
    for workflow in ["work", "check"] {
        env.write(&[
            "entry",
            "add",
            workflow,
            "--workflow",
            workflow,
            "--status",
            "todo",
        ]);
    }
    env
}

const DROP_THEM: &str = "drop --human-notes";

mod given_a_change_that_puts_no_entry_in_a_status_that_needs_the_human {
    use super::*;

    #[test]
    fn when_move_entries_into_a_status_that_doesnt_need_the_human_takes_human_notes_then_it_is_refused_saying_to_drop_them()
     {
        assert_eq!(
            with_notes(&[
                "workflow",
                "move-entries",
                "--from",
                "work:todo",
                "--to",
                "work:doing",
                "--reason",
                "reshaping"
            ]),
            refused()
        );
    }

    #[test]
    fn when_a_status_is_only_moved_with_human_notes_then_it_is_refused_saying_to_drop_them() {
        assert_eq!(
            with_notes(&[
                "workflow",
                "status",
                "set",
                "work",
                "doing",
                "--position",
                "1"
            ]),
            refused()
        );
    }

    #[test]
    fn when_a_status_holding_entries_is_regrouped_with_human_notes_then_it_is_refused_saying_to_drop_them()
     {
        assert_eq!(
            with_notes(&[
                "workflow", "status", "set", "work", "todo", "--group", "waiting"
            ]),
            refused()
        );
    }

    #[test]
    fn when_an_empty_status_is_marked_as_needing_the_human_with_human_notes_then_it_is_refused_saying_to_drop_them()
     {
        assert_eq!(
            with_notes(&[
                "workflow",
                "status",
                "set",
                "work",
                "waiting",
                "--needs-human"
            ]),
            refused()
        );
    }

    #[test]
    fn when_a_status_is_merged_into_one_that_doesnt_need_the_human_with_human_notes_then_it_is_refused_saying_to_drop_them()
     {
        assert_eq!(
            with_notes(&[
                "workflow",
                "status",
                "merge",
                "work",
                "todo",
                "--into",
                "doing",
                "--reason",
                "reshaping"
            ]),
            refused()
        );
    }

    #[test]
    fn when_an_empty_status_is_removed_with_human_notes_then_it_is_refused_saying_to_drop_them() {
        assert_eq!(
            with_notes(&["workflow", "status", "remove", "work", "waiting"]),
            refused()
        );
    }

    #[test]
    fn when_a_status_is_removed_moving_its_entries_where_no_note_applies_with_human_notes_then_it_is_refused_saying_to_drop_them()
     {
        assert_eq!(
            with_notes(&[
                "workflow",
                "status",
                "remove",
                "work",
                "todo",
                "--move-to",
                "doing",
                "--reason",
                "reshaping"
            ]),
            refused()
        );
    }

    #[test]
    fn when_an_empty_workflow_is_deleted_with_human_notes_then_it_is_refused_saying_to_drop_them() {
        let env = setup();
        env.write(&["workflow", "create", "spare"]);

        let run = attempt_with_notes(&env, &["workflow", "delete", "spare"]);

        assert_eq!(outcome(&run), refused());
    }

    #[test]
    fn when_a_workflow_is_deleted_moving_its_entries_where_no_note_applies_with_human_notes_then_it_is_refused_saying_to_drop_them()
     {
        assert_eq!(
            with_notes(&[
                "workflow",
                "delete",
                "check",
                "--move-to",
                "work:todo",
                "--reason",
                "reshaping"
            ]),
            refused()
        );
    }
}

mod given_a_notes_file_holding_an_empty_object {
    use super::*;

    #[test]
    fn when_entries_move_where_no_note_applies_with_it_then_it_is_refused_as_invalid_input() {
        let env = setup();
        let path = notes_file(&env, "{}");

        let run = attempt(
            &env,
            &[
                "workflow",
                "move-entries",
                "--from",
                "work:todo",
                "--to",
                "check:todo",
                "--reason",
                "reshaping",
                "--human-notes",
                &path,
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }
}

/// The outcome every refused change gives: exit 1, `INVALID_INPUT`, and a
/// message that says to drop `--human-notes`.
fn refused() -> (i32, String, bool) {
    (1, "INVALID_INPUT".to_owned(), true)
}

/// Runs `args` from [`setup`] with a notes file naming e1, and returns its
/// outcome.
fn with_notes(args: &[&str]) -> (i32, String, bool) {
    outcome(&attempt_with_notes(&setup(), args))
}

/// Runs `args` as s1 with `--human-notes` naming e1.
fn attempt_with_notes(env: &Env, args: &[&str]) -> Run {
    let path = notes_file(env, r#"{"e1": "Please decide."}"#);
    let mut all = args.to_vec();
    all.extend_from_slice(&["--human-notes", &path]);
    attempt(env, &all)
}

/// The exit code, the error code, and whether the message says to drop
/// `--human-notes`.
fn outcome(run: &Run) -> (i32, String, bool) {
    let (code, error) = refusal(run);
    let message = run.json()["error"]["message"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    (code, error, message.contains(DROP_THEM))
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

/// Writes `json` to a notes file in the environment and returns its path.
fn notes_file(env: &Env, json: &str) -> String {
    let path = env.root.path().join("notes.json");
    std::fs::write(&path, noted_json(json)).unwrap();
    path.to_string_lossy().into_owned()
}
