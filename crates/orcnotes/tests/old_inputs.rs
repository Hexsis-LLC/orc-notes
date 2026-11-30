//! Inputs from before the rename to Orc Notes are refused with advice that
//! works: an `ORNOTES_*` environment variable (ENV_VAR_RENAMED) and an
//! `ornotes://` reference (REFERENCE_SCHEME_RENAMED) (rename track FR-006,
//! FR-007, NFR-004, AC-007, AC-008).

mod support;

use support::{Env, Run};

fn output_run(output: std::process::Output) -> Run {
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

/// The backticked commands in a refusal's message, in order.
fn advised_commands(message: &str) -> Vec<String> {
    message
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

mod given_an_old_data_folder_variable {
    use super::*;

    /// A run with the old variable pointing at a folder of its own, beside
    /// the harness's ORCNOTES_DATA_DIR.
    fn run_with_old_variable(env: &Env, args: &[&str]) -> Run {
        let mut command = env.command(&env.repo);
        command.env("ORNOTES_DATA_DIR", env.root.path().join("old-data"));
        output_run(command.args(args).output().unwrap())
    }

    #[test]
    fn when_a_read_runs_then_it_is_refused_as_renamed() {
        let env = Env::new();
        let refused = run_with_old_variable(&env, &["--json", "workspace", "list"]);
        assert_eq!(refused.json()["error"]["code"], "ENV_VAR_RENAMED");
    }

    #[test]
    fn when_a_read_runs_then_the_details_name_the_variable_and_its_replacement() {
        let env = Env::new();
        let refused = run_with_old_variable(&env, &["--json", "workspace", "list"]);
        let variable = &refused.json()["error"]["details"]["variables"][0];
        assert_eq!(variable["name"], "ORNOTES_DATA_DIR");
        assert_eq!(variable["replacement"], "ORCNOTES_DATA_DIR");
    }

    #[test]
    fn when_a_read_runs_then_no_folder_is_made_at_the_old_variables_path() {
        let env = Env::new();
        run_with_old_variable(&env, &["workspace", "list"]);
        assert!(!env.root.path().join("old-data").exists());
    }

    #[test]
    fn when_the_version_is_asked_then_it_still_prints() {
        let env = Env::new();
        let run = run_with_old_variable(&env, &["--version"]);
        assert!(run.stdout.starts_with("orcnotes "), "{}", run.stdout);
    }

    // Following the advice literally (each `export` and `unset`) makes the
    // refused command succeed.
    #[test]
    fn when_its_advice_is_followed_then_the_command_succeeds() {
        let env = Env::new();
        let refused = run_with_old_variable(&env, &["--json", "workspace", "list"]).json();
        let message = refused["error"]["message"].as_str().unwrap().to_owned();
        let mut command = env.command(&env.repo);
        command.env("ORNOTES_DATA_DIR", env.root.path().join("old-data"));
        for advised in advised_commands(&message) {
            if let Some(assignment) = advised.strip_prefix("export ") {
                let (name, value) = assignment.split_once('=').unwrap();
                command.env(name, value.trim_matches('\''));
            } else if let Some(name) = advised.strip_prefix("unset ") {
                command.env_remove(name);
            } else {
                panic!("unexpected advice `{advised}` in: {message}");
            }
        }
        let run = output_run(command.args(["workspace", "list"]).output().unwrap());
        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }
}

mod given_a_reference_with_the_old_scheme {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "Ship the rename",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env
    }

    #[test]
    fn when_it_is_shown_then_it_is_refused_as_renamed() {
        let env = setup();
        let refused = env.json(&["show", "ornotes://repo/entry/e1"]);
        assert_eq!(refused["error"]["code"], "REFERENCE_SCHEME_RENAMED");
    }

    // The advice is the same command with the reference rewritten; running
    // it shows the entry (NFR-004).
    #[test]
    fn when_its_advice_is_run_then_it_shows_the_entry() {
        let env = setup();
        let refused = env.json(&["show", "ornotes://repo/entry/e1"]);
        let message = refused["error"]["message"].as_str().unwrap();
        let advised = advised_commands(message);
        let command = advised
            .iter()
            .find(|command| command.starts_with("orcnotes "))
            .unwrap_or_else(|| panic!("no command in: {message}"));
        let args: Vec<&str> = command.split_whitespace().skip(1).collect();
        assert!(args.contains(&"orcnotes://repo/entry/e1"), "{args:?}");
        let shown = env.run(&args);
        assert_eq!(shown.code, 0, "{}{}", shown.stdout, shown.stderr);
        assert!(shown.stdout.contains("Ship the rename"));
    }
}
