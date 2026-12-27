//! `orcnotes workspace delete <name>` (workspace-delete FR-001 to FR-004,
//! FR-008, AC-001, AC-002, AC-004): only a person at a terminal completes
//! it, by typing the workspace's name; an agent, off a terminal or with
//! `--json`, is refused with `HUMAN_ONLY` and told to ask the user.
#![cfg(unix)]

mod support;

use support::terminal::{Stdout, TerminalRun, run_at_terminal, run_piped_to_terminal};
use support::{Env, Run};

mod given_a_workspace {
    use super::*;

    fn setup() -> (Env, String) {
        let env = Env::with_session();
        let name = workspace_name(&env);
        (env, name)
    }

    mod when_it_is_deleted_with_standard_input_closed {
        use super::*;

        fn act() -> (Env, String, Run) {
            let (env, name) = setup();
            let run = env.run(&["workspace", "delete", &name]);
            (env, name, run)
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().2.code, 1);
        }

        #[test]
        fn then_it_is_refused_with_the_exact_advice_to_ask_the_user() {
            let (_, name, run) = act();
            // The advice is for the person: it isn't run, because only the
            // user may delete a workspace (actionable-refusals pattern).
            assert_eq!(
                run.stderr.lines().next().unwrap(),
                format!("error: {}", human_only(&name))
            );
        }

        #[test]
        fn then_the_workspace_is_still_there() {
            let (env, name, _) = act();
            assert!(listed(&env, &name));
        }

        #[test]
        fn then_the_refusal_log_holds_one_row_naming_no_session_or_workspace() {
            let (env, _, _) = act();
            assert_eq!(
                refusals(&env, "HUMAN_ONLY"),
                vec![(None::<i64>, None::<String>)]
            );
        }
    }

    #[test]
    fn when_it_is_deleted_from_a_pipe_then_it_is_refused_as_human_only() {
        let (env, name) = setup();
        let output = env
            .command(&env.repo)
            .args(["--json", "workspace", "delete", &name])
            .write_stdin(format!("{name}\n"))
            .output()
            .unwrap();
        let run = Run {
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        };
        assert_eq!(run.json()["error"]["code"], "HUMAN_ONLY");
    }

    #[test]
    fn when_it_is_deleted_at_a_terminal_with_standard_output_piped_then_it_is_refused_as_human_only()
     {
        let (env, name) = setup();
        let run = at_terminal(&env, &["workspace", "delete", &name], &name, Stdout::Pipe);
        assert_eq!(
            run.stderr.lines().next().unwrap(),
            format!("error: {}", human_only(&name))
        );
    }

    mod when_its_name_is_piped_in_with_standard_output_at_a_terminal {
        use super::*;

        fn act() -> (Env, String, TerminalRun) {
            let (env, name) = setup();
            let run = run_piped_to_terminal(
                &env,
                &env.repo,
                &["workspace", "delete", &name],
                format!("{name}\n").as_bytes(),
            );
            (env, name, run)
        }

        #[test]
        fn then_it_is_refused_as_human_only() {
            let (_, name, run) = act();
            assert_eq!(
                run.stderr.lines().next().unwrap(),
                format!("error: {}", human_only(&name))
            );
        }

        #[test]
        fn then_the_workspace_is_still_there() {
            let (env, name, _) = act();
            assert!(listed(&env, &name));
        }
    }

    mod when_it_is_deleted_at_a_terminal_with_json {
        use super::*;

        fn act() -> serde_json::Value {
            let (env, name) = setup();
            let run = at_terminal(
                &env,
                &["--json", "workspace", "delete", &name],
                &name,
                Stdout::Terminal,
            );
            let line = run
                .terminal
                .lines()
                .find(|line| line.starts_with('{'))
                .unwrap()
                .to_owned();
            serde_json::from_str(&line).unwrap()
        }

        #[test]
        fn then_it_is_refused_as_human_only() {
            assert_eq!(act()["error"]["code"], "HUMAN_ONLY");
        }

        #[test]
        fn then_its_details_name_the_workspace_and_the_terminal_it_needs() {
            let details = &act()["error"]["details"];
            assert_eq!(details["needs"], "terminal");
            assert!(details["workspace"].is_string());
        }
    }

    mod when_its_name_is_typed_at_a_terminal {
        use super::*;

        fn act() -> (Env, String, TerminalRun) {
            let (env, name) = setup();
            let run = at_terminal(
                &env,
                &["workspace", "delete", &name],
                &name,
                Stdout::Terminal,
            );
            (env, name, run)
        }

        #[test]
        fn then_it_exits_0() {
            assert_eq!(act().2.code, 0);
        }

        #[test]
        fn then_it_shows_what_goes_before_asking() {
            let run = act().2;
            let asked = run.terminal.find("Type the workspace's name").unwrap();
            let sessions = run.terminal.find("Sessions: 1 (open: s1)").unwrap();
            assert!(sessions < asked);
        }

        #[test]
        fn then_it_says_it_makes_no_backup_and_cant_be_undone() {
            assert!(
                act()
                    .2
                    .terminal
                    .contains("It can't be undone, and Orc Notes makes no backup of it.")
            );
        }

        #[test]
        fn then_it_says_the_workspace_is_deleted() {
            let (_, name, run) = act();
            assert!(
                run.terminal
                    .contains(&format!("Deleted the workspace '{name}'."))
            );
        }

        #[test]
        fn then_the_workspace_is_gone() {
            let (env, name, _) = act();
            assert!(!listed(&env, &name));
        }
    }

    mod when_another_name_is_typed_at_a_terminal {
        use super::*;

        fn act() -> (Env, String, TerminalRun) {
            let (env, name) = setup();
            let run = at_terminal(
                &env,
                &["workspace", "delete", &name],
                "Other",
                Stdout::Terminal,
            );
            (env, name, run)
        }

        #[test]
        fn then_it_is_refused_as_not_confirmed() {
            let (_, name, run) = act();
            assert_eq!(
                run.stderr.lines().next().unwrap(),
                format!("error: Not deleted: you typed 'Other', not '{name}'.")
            );
        }

        #[test]
        fn then_the_workspace_is_still_there() {
            let (env, name, _) = act();
            assert!(listed(&env, &name));
        }
    }

    mod when_a_near_miss_of_its_name_is_typed_at_a_terminal {
        use super::*;

        /// Types `near` for the workspace's name; whether it was refused as
        /// not confirmed, and whether the workspace is still listed.
        fn act(near: impl Fn(&str) -> String) -> (bool, bool) {
            let (env, name) = setup();
            let typed = near(&name);
            assert_ne!(typed, name);
            let run = at_terminal(
                &env,
                &["workspace", "delete", &name],
                &typed,
                Stdout::Terminal,
            );
            let refused = run.stderr.lines().next()
                == Some(&format!(
                    "error: Not deleted: you typed '{typed}', not '{name}'."
                ));
            (refused, listed(&env, &name))
        }

        #[test]
        fn with_a_trailing_space_then_it_is_refused_and_the_workspace_stays() {
            assert_eq!(act(|name| format!("{name} ")), (true, true));
        }

        #[test]
        fn in_another_case_then_it_is_refused_and_the_workspace_stays() {
            assert_eq!(act(str::to_uppercase), (true, true));
        }

        #[test]
        fn with_a_lookalike_letter_then_it_is_refused_and_the_workspace_stays() {
            // A Cyrillic о for the Latin o.
            assert_eq!(act(|name| name.replacen('o', "\u{43e}", 1)), (true, true));
        }
    }

    #[test]
    fn when_input_ends_at_a_terminal_then_the_workspace_is_still_there() {
        let (env, name) = setup();
        let run = run_at_terminal(
            &env,
            &env.repo,
            &["workspace", "delete", &name],
            b"\x04",
            Stdout::Terminal,
        );
        assert_eq!(run.code, 1);
        assert!(listed(&env, &name));
    }
}

mod given_a_workspace_and_no_skill_installed {
    use super::*;

    #[test]
    fn when_its_name_is_typed_at_a_terminal_then_it_is_deleted_without_the_skill_gate() {
        let env = Env::with_session();
        let name = workspace_name(&env);
        env.ok(&["skills", "remove", "--all"]);
        let run = at_terminal(
            &env,
            &["workspace", "delete", &name],
            &name,
            Stdout::Terminal,
        );
        assert_eq!(run.code, 0, "{run:?}");
    }
}

mod given_a_workspace_and_a_record_of_deletions_that_cannot_be_read {
    use super::*;

    fn act() -> (Env, TerminalRun) {
        let env = Env::with_session();
        let name = workspace_name(&env);
        std::fs::write(env.data.join("deleted-workspaces.json"), "not json").unwrap();
        let run = at_terminal(
            &env,
            &["workspace", "delete", &name],
            &name,
            Stdout::Terminal,
        );
        (env, run)
    }

    #[test]
    fn when_its_name_is_typed_then_it_names_the_records_full_path_as_unreadable() {
        let (env, run) = act();
        let path = env.data.join("deleted-workspaces.json");
        assert!(
            run.terminal.contains(&format!(
                "The record of deletions at {} can't be read (",
                path.display()
            )),
            "{run:?}"
        );
    }

    #[test]
    fn when_its_name_is_typed_then_it_says_earlier_deletions_are_no_longer_reported() {
        let (_, run) = act();
        assert!(
            run.terminal
                .contains("the deletions it holds are no longer reported either"),
            "{run:?}"
        );
    }
}

mod given_a_deleted_workspace {
    use super::*;

    fn setup() -> (Env, String) {
        let env = Env::with_session();
        let name = workspace_name(&env);
        let run = at_terminal(
            &env,
            &["workspace", "delete", &name],
            &name,
            Stdout::Terminal,
        );
        assert_eq!(run.code, 0, "{run:?}");
        (env, name)
    }

    mod when_a_command_runs_in_its_checkout {
        use super::*;

        fn act() -> serde_json::Value {
            let (env, _) = setup();
            env.json(&["session", "list"])
        }

        #[test]
        fn then_it_is_refused_as_deleted() {
            assert_eq!(act()["error"]["code"], "WORKSPACE_DELETED");
        }

        #[test]
        fn then_its_details_name_the_workspace_and_its_repository() {
            let details = act()["error"]["details"].clone();
            assert!(details["workspace"].is_string());
            assert!(details["repo_root"].is_string());
            assert!(details["deleted_at"].is_string());
        }
    }

    #[test]
    fn when_the_advice_is_followed_then_the_checkout_works_again() {
        let (env, _) = setup();
        let refused = env.run(&["session", "list"]);
        for command in backticked(&refused.stderr) {
            let words: Vec<&str> = command.split_whitespace().skip(1).collect();
            env.ok(&words);
        }
        assert_eq!(env.run(&["session", "list"]).code, 0);
    }
}

// --- Utilities ---

/// `HUMAN_ONLY`'s message for the workspace `name`, pinned exactly
/// (workspace-delete FR-002).
fn human_only(name: &str) -> String {
    format!(
        "Only the user can delete a workspace. Don't look for another way to do it: ask the user to run `orcnotes workspace delete {name}` in their own terminal, or to delete it in the Orc Notes app under Settings › Workspaces."
    )
}

/// Runs `args` in the repository with a terminal as standard input, typing
/// `typed` and Enter.
fn at_terminal(env: &Env, args: &[&str], typed: &str, stdout: Stdout) -> TerminalRun {
    run_at_terminal(
        env,
        &env.repo,
        args,
        format!("{typed}\n").as_bytes(),
        stdout,
    )
}

fn workspace_name(env: &Env) -> String {
    env.json(&["workspace", "show"])["data"]["workspace"]["name"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn listed(env: &Env, name: &str) -> bool {
    env.json(&["workspace", "list"])["data"]["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .any(|workspace| workspace["name"] == name)
}

/// The refusal log's rows with `code`: each one's workspace id and session.
fn refusals(env: &Env, code: &str) -> Vec<(Option<i64>, Option<String>)> {
    let store = orcnotes_core::Store::open(&env.data).unwrap();
    let mut stmt = store
        .connection()
        .prepare("SELECT workspace_id, session FROM refusals WHERE code = ?1")
        .unwrap();
    stmt.query_map([code], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// The `orcnotes …` commands in backticks in `text`, in order.
fn backticked(text: &str) -> Vec<String> {
    text.split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with("orcnotes "))
        .map(str::to_owned)
        .collect()
}
