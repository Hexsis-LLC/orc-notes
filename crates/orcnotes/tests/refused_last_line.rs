//! A refusal's text ends, after everything the command prints on either
//! stream, with one line that names its code and says that nothing was
//! changed when that's so, so a filter that keeps the end of the output
//! can't hide it (agent-paper-cuts FR-010, FR-011, AC-010). Each test here
//! joins both streams in one file, as `2>&1` does. That every error code
//! ends so is tested beside `output::RefusalText`, which builds the text.

mod support;

use std::process::{Command, Stdio};
use support::Env;

mod given_a_session_with_an_entry {
    use super::*;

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

    #[test]
    fn when_a_write_is_refused_then_the_last_line_says_nothing_was_changed() {
        let run = joined(
            &setup(),
            &["--session", "s1", "entry", "touch", "e9", "--note", "x"],
        );
        assert_eq!(
            run.last(),
            "REFUSED ENTRY_NOT_FOUND: nothing was changed.",
            "{}",
            run.text
        );
    }

    #[test]
    fn when_a_read_is_refused_then_the_last_line_says_nothing_was_changed() {
        let run = joined(&setup(), &["entry", "show", "e9"]);
        assert_eq!(
            run.last(),
            "REFUSED ENTRY_NOT_FOUND: nothing was changed.",
            "{}",
            run.text
        );
    }

    #[test]
    fn when_a_command_is_refused_before_it_runs_then_the_last_line_says_nothing_was_changed() {
        let run = joined(&setup(), &["--session", "s1", "workspace", "list"]);
        assert_eq!(
            run.last(),
            "REFUSED INVALID_INPUT: nothing was changed.",
            "{}",
            run.text
        );
    }

    #[test]
    fn when_a_command_is_a_usage_error_then_the_last_line_says_nothing_was_changed() {
        let run = joined(&setup(), &["entry", "delete", "e1"]);
        assert_eq!(
            (run.code, run.last()),
            (2, "REFUSED USAGE: nothing was changed."),
            "{}",
            run.text
        );
    }

    #[test]
    fn when_a_write_is_refused_with_json_then_no_line_says_refused() {
        let run = joined(
            &setup(),
            &[
                "--json",
                "--session",
                "s1",
                "entry",
                "touch",
                "e9",
                "--note",
                "x",
            ],
        );
        assert!(!run.text.contains("REFUSED"), "{}", run.text);
    }

    #[test]
    fn when_help_is_asked_for_then_no_line_says_refused() {
        let run = joined(&setup(), &["entry", "--help"]);
        assert!(!run.text.contains("REFUSED"), "{}", run.text);
    }

    #[test]
    fn when_the_version_is_asked_for_then_no_line_says_refused() {
        let run = joined(&setup(), &["--version"]);
        assert!(!run.text.contains("REFUSED"), "{}", run.text);
    }

    // The entry holds the close, whose close instructions print too.
    mod when_the_close_of_the_session_is_refused_over_it {
        use super::*;

        fn act() -> Joined {
            joined(&setup(), &["session", "close", "s1"])
        }

        #[test]
        fn then_the_due_instructions_are_printed() {
            let text = act().text;
            assert!(text.contains("\nInstructions due:\n"), "{text}");
        }

        #[test]
        fn then_the_last_line_says_nothing_was_changed() {
            let run = act();
            assert_eq!(
                run.last(),
                "REFUSED SESSION_NOT_EMPTY: nothing was changed.",
                "{}",
                run.text
            );
        }
    }
}

mod given_an_empty_session_with_a_close_instruction {
    use super::*;

    fn setup() -> Env {
        Env::with_session()
    }

    mod when_its_close_is_refused_over_the_instruction {
        use super::*;

        fn act() -> (Env, Joined) {
            let env = setup();
            let run = joined(&env, &["session", "close", "s1"]);
            (env, run)
        }

        #[test]
        fn then_the_last_line_claims_nothing() {
            let (_, run) = act();
            assert_eq!(run.last(), "REFUSED INSTRUCTIONS_PENDING.", "{}", run.text);
        }

        #[test]
        fn then_the_instruction_is_pending() {
            let (env, _) = act();
            assert_eq!(pending_moments(&env), ["close"]);
        }
    }

    #[test]
    fn when_it_is_closed_again_unacknowledged_then_the_last_line_says_nothing_was_changed() {
        let env = setup();
        joined(&env, &["session", "close", "s1"]);

        let run = joined(&env, &["session", "close", "s1"]);

        assert_eq!(
            run.last(),
            "REFUSED INSTRUCTIONS_PENDING: nothing was changed.",
            "{}",
            run.text
        );
    }
}

mod given_a_pending_instruction {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&[
            "instructions",
            "add",
            "Note it.",
            "--layer",
            "global",
            "--cadence",
            "every:1",
        ]);
        env.write(&["log", "add", "Brings it due."]);
        env
    }

    // `repeated` is for `--json`: in text it says nothing an agent can use.
    #[test]
    fn when_it_first_holds_a_write_then_the_text_has_no_repeated_line() {
        let run = joined(&setup(), &["--session", "s1", "log", "add", "One."]);
        assert!(!run.text.contains("repeated"), "{}", run.text);
    }

    mod when_it_holds_a_second_write {
        use super::*;

        fn act() -> Joined {
            let env = setup();
            joined(&env, &["--session", "s1", "log", "add", "One."]);
            joined(&env, &["--session", "s1", "log", "add", "Two."])
        }

        #[test]
        fn then_the_output_is_one_line() {
            let text = act().text;
            assert_eq!(text.lines().count(), 1, "{text}");
        }

        #[test]
        fn then_the_line_starts_by_saying_nothing_was_changed() {
            let text = act().text;
            assert!(
                text.starts_with("REFUSED INSTRUCTIONS_PENDING: nothing was changed. "),
                "{text}"
            );
        }

        #[test]
        fn then_the_line_says_refused_once() {
            let text = act().text;
            assert_eq!(text.to_lowercase().matches("refused").count(), 1, "{text}");
        }

        #[test]
        fn then_the_line_names_the_command_that_lists_it() {
            let text = act().text;
            assert!(
                text.contains("`orcnotes instructions pending --session s1`"),
                "{text}"
            );
        }
    }
}

mod given_a_session_whose_context_check_is_due {
    use super::*;

    mod when_it_holds_a_second_write {
        use super::*;

        fn act() -> Joined {
            let env = Env::with_session();
            env.sql("UPDATE sessions SET write_count = write_count + 25 WHERE name = 's1';");
            joined(&env, &["--session", "s1", "log", "add", "One."]);
            joined(&env, &["--session", "s1", "log", "add", "Two."])
        }

        #[test]
        fn then_the_whole_list_prints_again() {
            let text = act().text;
            assert!(text.contains("standing instruction"), "{text}");
        }

        #[test]
        fn then_the_last_line_is_only_that_nothing_was_changed() {
            let run = act();
            assert_eq!(
                run.last(),
                "REFUSED CONTEXT_CHECK: nothing was changed.",
                "{}",
                run.text
            );
        }
    }
}

mod given_a_machine_that_never_connected {
    use super::*;

    // A `sync`, `skills`, or `update` command works in several steps, so
    // its refusal can't tell what an earlier one left.
    #[test]
    fn when_a_sync_command_is_refused_then_the_last_line_claims_nothing() {
        let run = joined(&Env::with_session(), &["sync", "now"]);
        assert_eq!(run.last(), "REFUSED SYNC_NOT_CONNECTED.", "{}", run.text);
    }
}

#[cfg(unix)]
mod given_a_person_at_a_terminal {
    use super::*;
    use support::terminal::{Stdout, run_at_terminal};

    /// The last line on standard error of deleting `env`'s workspace with
    /// `typed` as the name.
    fn delete(env: &Env, typed: &str) -> String {
        let name = workspace_name(env);
        let typed = if typed.is_empty() { &name } else { typed };
        let run = run_at_terminal(
            env,
            &env.repo,
            &["workspace", "delete", &name],
            format!("{typed}\n").as_bytes(),
            Stdout::Terminal,
        );
        run.stderr.lines().last().unwrap_or_default().to_owned()
    }

    #[test]
    fn when_the_name_typed_is_another_then_the_last_line_says_nothing_was_changed() {
        assert_eq!(
            delete(&Env::with_session(), "another"),
            "REFUSED DELETE_NOT_CONFIRMED: nothing was changed."
        );
    }

    #[test]
    fn when_the_delete_fails_once_confirmed_then_the_last_line_claims_nothing() {
        let env = Env::with_session();
        env.sql(
            "CREATE TRIGGER no_delete BEFORE DELETE ON workspaces
             BEGIN SELECT RAISE(ABORT, 'no'); END;",
        );
        assert_eq!(delete(&env, ""), "REFUSED STORAGE.");
    }
}

/// One run with both streams joined, as `2>&1` joins them.
struct Joined {
    code: i32,
    text: String,
}

impl Joined {
    fn last(&self) -> &str {
        self.text.lines().last().unwrap_or_default()
    }
}

/// Runs the CLI in the environment's repository with standard output and
/// standard error on one open file, so they land in the order written.
fn joined(env: &Env, args: &[&str]) -> Joined {
    let path = env.root.path().join("joined");
    let both = std::fs::File::create(&path).unwrap();
    let mut command = Command::new(support::built_binary());
    command
        .args(args)
        .current_dir(&env.repo)
        .env("ORCNOTES_DATA_DIR", &env.data)
        .env("CLAUDE_CONFIG_DIR", &env.claude)
        .env("HOME", env.home())
        .env("USERPROFILE", env.home())
        .env("XDG_DATA_HOME", env.app_data())
        .env("PATH", &env.bin)
        .stdin(Stdio::null())
        .stdout(both.try_clone().unwrap())
        .stderr(both);
    for name in support::inherited_variables() {
        command.env_remove(name);
    }
    let status = command.status().unwrap();
    Joined {
        code: status.code().unwrap_or(-1),
        text: std::fs::read_to_string(&path).unwrap(),
    }
}

/// The moment of each instruction pending in s1.
fn pending_moments(env: &Env) -> Vec<String> {
    let listed = env.json(&["--session", "s1", "instructions", "pending"]);
    listed["data"]["pending_instructions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pending| pending["moment"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[cfg(unix)]
fn workspace_name(env: &Env) -> String {
    env.json(&["workspace", "show"])["data"]["workspace"]["name"]
        .as_str()
        .unwrap()
        .to_owned()
}
