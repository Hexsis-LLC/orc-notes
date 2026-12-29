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
use support::advice::{commands_in, commands_of};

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

/// What a rename's own write brings due is built inside that write.
mod given_a_session_whose_first_write_renames_its_workspace {
    use super::*;

    const RENAME: [&str; 9] = [
        "workspace",
        "rename",
        "new",
        "--reason",
        "x",
        "--session",
        "s2",
        "--workspace",
        "repo",
    ];

    /// An instruction comes due at each write, and `s2` has had no
    /// checkpoint yet.
    fn setup() -> Env {
        let mut env = Env::with_session();
        env.settle_first_checkpoints = false;
        let add = ["instructions", "add", "Look.", "--layer", "workspace"];
        env.write(&[&add[..], &["--cadence", "every:1"]].concat());
        env.ok(&["session", "start", "s2", "--harness", "codex"]);
        env.ack_pending("s2");
        env
    }

    /// The commands printed that name a workspace.
    fn naming_one(commands: Vec<String>) -> Vec<String> {
        let named = commands.into_iter();
        named.filter(|it| it.contains(" --workspace ")).collect()
    }

    #[test]
    fn when_it_prints_text_then_every_command_has_the_new_name() {
        let run = setup().run(&RENAME);
        let named = naming_one(commands_in(&run.stdout));
        let old = |it: &&String| !it.contains(" --workspace new");
        assert!(
            run.stdout.contains("orcnotes checkpoint")
                && !named.is_empty()
                && !named.iter().any(|it| old(&it)),
            "{named:#?}\n{}{}",
            run.stdout,
            run.stderr
        );
    }

    #[test]
    fn when_it_prints_json_then_every_command_under_the_checkpoints_items_has_the_new_name() {
        let printed = setup().json(&RENAME);
        let named = naming_one(commands_of(&printed["checkpoint"]));
        assert!(
            !named.is_empty() && named.iter().all(|it| it.contains(" --workspace new")),
            "{printed:#}"
        );
    }

    #[test]
    fn when_it_prints_json_then_nothing_beside_a_due_instruction_has_the_old_name() {
        let printed = setup().json(&RENAME);
        assert!(
            printed["instructions"][0]["id"].is_string()
                && !printed.to_string().contains("--workspace repo"),
            "{printed:#}"
        );
    }

    /// The write stops as it counts itself, after the rename.
    #[test]
    fn when_the_write_is_stopped_after_the_rename_then_the_next_command_has_the_old_name() {
        use clap::Parser;
        use orcnotes_core::renamed::advised;
        let env = setup();
        env.sql(
            "CREATE TRIGGER stopped BEFORE UPDATE OF write_count ON sessions
             WHEN NEW.write_count > OLD.write_count
             BEGIN SELECT RAISE(ABORT, 'stopped'); END;",
        );
        let cli = Cli::parse_from([&["orcnotes"], &RENAME[..]].concat());
        orcnotes::place::set(&cli);
        let store = orcnotes_core::Store::open(&env.data).unwrap();
        let mut ctx = orcnotes::context::Context::new(&cli, String::new())
            .with_store(store)
            .with_cwd(env.repo.clone());

        let run = orcnotes::commands::run(&cli.command, &mut ctx);

        let next = advised("orcnotes entry show {}", &[&"e1"]);
        orcnotes_core::place::set(None);
        assert_eq!(
            (
                run.err().map(|failure| failure.error.message),
                next.as_str()
            ),
            (
                Some("database error: stopped".to_owned()),
                "orcnotes entry show e1 --workspace repo"
            )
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
