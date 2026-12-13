//! `--session` is refused with `INVALID_INPUT` where it would be ignored: on
//! commands that neither act in a session nor filter by one, on `session`
//! subcommands, which name their session as an argument, and with `map
//! --entry`; commands that act in a session or filter by one still take it
//! (spec FR-011, PR #27 round 1, review 6101201941 Low 4 and review
//! 6101208011 Low 3).

mod support;

use support::{Env, Run};

/// The session s1, its start instructions acknowledged, holding e1.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Ship it",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env
}

mod given_the_session_s1 {
    use super::*;

    mod when_s1_is_resumed_with_session_naming_another_session {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = attempt(
                &env,
                &[
                    "--session",
                    "nonexistent",
                    "session",
                    "resume",
                    "s1",
                    "--harness",
                    "claude-code",
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_invalid_input() {
            assert_eq!(refusal(&act().1), (1, "INVALID_INPUT".to_owned()));
        }

        #[test]
        fn then_the_message_says_the_subcommand_names_its_session() {
            let message = act().1.json()["error"]["message"]
                .as_str()
                .unwrap()
                .to_owned();
            assert!(message.contains("the session it names"), "{message}");
        }

        #[test]
        fn then_s1_records_no_resume() {
            let (env, _) = act();
            assert_eq!(resumes(&env), 0);
        }
    }

    #[test]
    fn when_s1_is_resumed_with_session_naming_s1_then_it_exits_1_as_invalid_input() {
        let env = setup();

        let run = attempt(
            &env,
            &[
                "--session",
                "s1",
                "session",
                "resume",
                "s1",
                "--harness",
                "claude-code",
            ],
        );

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    mod when_an_entrys_map_is_printed_with_session {
        use super::*;

        fn act() -> Run {
            attempt(&setup(), &["--session", "s1", "map", "--entry", "e1"])
        }

        #[test]
        fn then_it_exits_1_as_invalid_input() {
            assert_eq!(refusal(&act()), (1, "INVALID_INPUT".to_owned()));
        }

        #[test]
        fn then_the_message_names_map_entry() {
            let message = act().json()["error"]["message"]
                .as_str()
                .unwrap()
                .to_owned();
            assert!(message.contains("`map --entry`"), "{message}");
        }
    }

    #[test]
    fn when_workflows_are_listed_with_session_then_it_exits_1_as_invalid_input() {
        let run = attempt(&setup(), &["--session", "s1", "workflow", "list"]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_an_entry_is_shown_with_session_then_it_exits_1_as_invalid_input() {
        let run = attempt(&setup(), &["--session", "s1", "entry", "show", "e1"]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_instructions_are_listed_with_session_then_it_exits_1_as_invalid_input() {
        let run = attempt(&setup(), &["--session", "s1", "instructions", "list"]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_the_skill_status_is_read_with_session_then_it_exits_1_as_invalid_input() {
        let run = attempt(&setup(), &["--session", "s1", "skills", "status"]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    #[test]
    fn when_an_entry_reference_is_built_with_session_then_it_exits_1_as_invalid_input() {
        let run = attempt(&setup(), &["--session", "s1", "link", "entry", "e1"]);

        assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
    }

    mod when_a_session_is_started_with_session {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = attempt(
                &env,
                &[
                    "--session",
                    "s1",
                    "session",
                    "start",
                    "s2",
                    "--harness",
                    "claude-code",
                ],
            );
            (env, run)
        }

        #[test]
        fn then_it_exits_1_as_invalid_input() {
            assert_eq!(refusal(&act().1), (1, "INVALID_INPUT".to_owned()));
        }

        #[test]
        fn then_no_session_s2_exists() {
            let (env, _) = act();
            let listed = env.json(&["session", "list", "--all"]);
            let names: Vec<&str> = listed["data"]["sessions"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|session| session["name"].as_str())
                .collect();
            assert!(!names.contains(&"s2"), "{names:?}");
        }
    }

    #[test]
    fn when_entries_are_listed_with_session_then_it_succeeds() {
        let run = attempt(&setup(), &["--session", "s1", "entry", "list"]);

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_the_workspace_map_is_printed_with_session_then_it_succeeds() {
        let run = attempt(&setup(), &["--session", "s1", "map"]);

        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_a_global_instruction_is_added_with_session_then_it_acts_in_s1() {
        let run = attempt(
            &setup(),
            &[
                "--session",
                "s1",
                "instructions",
                "add",
                "Unlink merged pull requests.",
                "--layer",
                "global",
                "--cadence",
                "start",
            ],
        );

        assert_eq!(run.json()["session"], "s1", "{}", run.stdout);
    }
}

#[test]
fn when_init_is_run_with_session_then_it_exits_1_as_invalid_input() {
    let env = Env::new();

    let run = attempt(&env, &["--session", "s1", "init"]);

    assert_eq!(refusal(&run), (1, "INVALID_INPUT".to_owned()));
}

/// Runs a command with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json"];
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

/// How many `resumed` events the database holds.
fn resumes(env: &Env) -> i64 {
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    conn.query_row(
        "SELECT COUNT(*) FROM session_events WHERE kind = 'resumed'",
        [],
        |row| row.get(0),
    )
    .unwrap()
}
