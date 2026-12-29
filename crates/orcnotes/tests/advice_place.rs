//! The table of what each command takes of the place another was given,
//! against the parser and against what each does outside a repository, and
//! the place after a rename (agent-paper-cuts FR-020).
//! `tests/advised_commands.rs` walks the refusals and runs what they print.

mod support;

use clap::CommandFactory;
use orcnotes::cli::{Cli, Kind};
use orcnotes::only_reads::shortest_line;
use orcnotes::place::takes;
use support::Env;

mod given_every_command {
    use super::*;

    #[test]
    fn then_the_table_says_whether_it_takes_a_machine_as_the_parser_does() {
        let wrong: Vec<String> = commands()
            .into_iter()
            .filter(|(line, cli)| takes(&strs(line)).machine != cli.command.takes_machine())
            .map(|(line, _)| line.join(" "))
            .collect();
        assert_eq!(wrong, Vec::<String>::new());
    }

    #[test]
    fn when_run_outside_a_repository_then_each_that_needs_a_workspace_is_given_one_by_the_table() {
        let env = Env::with_session();
        let outside = env.outside();
        let mut wrong = Vec::new();
        for (line, cli) in commands() {
            // Those that sync or update reach out, and `init` names the
            // workspace it makes.
            if cli.command.kind() == Kind::Skills || line == ["init"] {
                continue;
            }
            let mut args = strs(&line);
            let mut run = env.run_with(&outside, &args, &[]);
            if run.stderr.contains("REFUSED SESSION_REQUIRED") {
                args.extend(["--session", "s1"]);
                run = env.run_with(&outside, &args, &[]);
            }
            if run.stderr.contains("REFUSED NOT_IN_WORKSPACE") && !takes(&strs(&line)).workspace {
                wrong.push(line.join(" "));
            }
        }
        assert_eq!(wrong, Vec::<String>::new());
    }
}

mod given_an_instruction_due_at_every_write {
    use super::*;

    #[test]
    fn when_the_workspace_it_names_is_renamed_then_the_next_command_has_the_new_name() {
        let env = Env::with_session();
        let add = ["instructions", "add", "Look.", "--layer", "workspace"];
        env.write(&[&add[..], &["--cadence", "every:1"]].concat());
        let rename = ["workspace", "rename", "new", "--reason", "x"];
        let run = env.run(&[&rename[..], &["--session", "s1", "--workspace", "repo"]].concat());
        assert!(
            run.stdout
                .contains("instructions ack <id> --session s1 --workspace new"),
            "{}{}",
            run.stdout,
            run.stderr
        );
    }
}

/// The shortest line of every command that runs, and what it parses to.
fn commands() -> Vec<(Vec<String>, Cli)> {
    fn walk(command: &clap::Command, names: &[String], found: &mut Vec<(Vec<String>, Cli)>) {
        if !command.is_subcommand_required_set() {
            found.push(shortest_line(names).unwrap_or_else(|| panic!("no line: {names:?}")));
        }
        for sub in command.get_subcommands() {
            let names = [names, &[sub.get_name().to_owned()]].concat();
            walk(sub, &names, found);
        }
    }

    let mut found = Vec::new();
    walk(&Cli::command(), &[], &mut found);
    found
}

fn strs(line: &[String]) -> Vec<&str> {
    line.iter().map(String::as_str).collect()
}
