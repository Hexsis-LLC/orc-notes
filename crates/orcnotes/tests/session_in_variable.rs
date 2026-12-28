//! The skill's way to keep the session's flag in a shell variable, as one
//! word, names the session (agent-paper-cuts FR-014, #179).
#![cfg(unix)]

mod support;

use std::process::{Command, Output};
use support::Env;

const SKILL: &str = include_str!("../../../skills/orcnotes/SKILL.md");
const ASSIGNMENT: &str = r#"S="--session=<name>""#;
const WRITE: &str = r#"orcnotes log add <text> "$S""#;

mod given_the_skills_lines_on_a_shell_variable {
    use super::*;

    #[test]
    fn when_a_shell_runs_them_then_the_write_goes_to_the_session() {
        let env = Env::with_session();

        let run = shell(
            &env,
            &format!("{}\n{}", skill_line(ASSIGNMENT), skill_line(WRITE)),
        );

        let log = env.json(&["log", "--session", "s1"]);
        assert!(log.to_string().contains("From a variable."), "{run:?}");
    }
}

/// `line`, which the skill must give, with its placeholders filled in.
fn skill_line(line: &str) -> String {
    assert!(
        SKILL.contains(&format!("`{line}`")),
        "the skill lacks {line}"
    );
    line.replace("<name>", "s1")
        .replace("<text>", "'From a variable.'")
}

/// Runs `script` in `sh`, in the environment `env` gives the CLI, whose
/// `PATH` has the built `orcnotes`.
fn shell(env: &Env, script: &str) -> Output {
    let cli = env.command(&env.repo);
    let mut shell = Command::new("/bin/sh");
    shell.current_dir(&env.repo).args(["-c", script]);
    for (name, value) in cli.get_envs() {
        match value {
            Some(value) => shell.env(name, value),
            None => shell.env_remove(name),
        };
    }
    shell.output().unwrap()
}
