//! No command, flag, or help text of the first build of shared workspaces is
//! left (sync-service FR-052, AC-046), hidden ones included: the command
//! tree is read itself, not the help it prints.

use clap::CommandFactory;
use orcnotes::cli::Cli;

/// Every command's path, below `path`, with its long flags and its help.
fn commands(path: &str, command: &clap::Command) -> Vec<(String, Vec<String>, String)> {
    let flags = command
        .get_arguments()
        .filter_map(|arg| arg.get_long().map(str::to_owned))
        .collect();
    let help = command.clone().render_long_help().to_string();
    let mut all = vec![(path.to_owned(), flags, help)];
    for sub in command.get_subcommands() {
        all.extend(commands(format!("{path} {}", sub.get_name()).trim(), sub));
    }
    all
}

mod given_the_command_tree {
    use super::*;

    #[test]
    fn then_sync_has_only_the_commands_for_connecting_and_copies() {
        let cli = Cli::command();

        let mut names: Vec<&str> = cli
            .find_subcommand("sync")
            .unwrap()
            .get_subcommands()
            .map(clap::Command::get_name)
            .collect();
        names.sort();

        assert_eq!(names, ["connect", "disconnect", "now", "status"]);
    }

    #[test]
    fn then_no_command_drops_writes_to_a_shared_workspace() {
        let with_flag: Vec<String> = commands("", &Cli::command())
            .into_iter()
            .filter(|(_, flags, _)| flags.iter().any(|flag| flag == "abandon-unsent"))
            .map(|(path, _, _)| path)
            .collect();

        assert_eq!(with_flag, Vec::<String>::new());
    }

    #[test]
    fn then_session_resume_takes_no_reason_to_move_a_session() {
        let resume = commands("", &Cli::command())
            .into_iter()
            .find(|(path, _, _)| path == "session resume")
            .unwrap();

        assert!(!resume.1.contains(&"reason".to_owned()), "{:?}", resume.1);
    }

    #[test]
    fn then_no_help_text_names_a_sync_conflict_or_a_rebuild_of_a_workspace() {
        let naming: Vec<String> = commands("", &Cli::command())
            .into_iter()
            .filter(|(_, _, help)| {
                let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
                ["sync conflict", "sync settle", "sync show", "sync rebuild"]
                    .iter()
                    .any(|retired| help.to_lowercase().contains(retired))
            })
            .map(|(path, _, _)| path)
            .collect();

        assert_eq!(naming, Vec::<String>::new());
    }
}
