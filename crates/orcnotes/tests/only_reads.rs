//! Which command lines the parser refused are known to name a command that
//! only reads, so no notice calls one a refused write (agent-paper-cuts
//! FR-012).

use clap::CommandFactory;
use orcnotes::cli::Cli;
use orcnotes::only_reads::{only_reads, path_only_reads};

mod given_every_command {
    use super::*;

    // One it can't tell about is counted as a write, so a read added with
    // an argument it can't fill in has to be seen here.
    #[test]
    fn then_whether_it_only_reads_is_known() {
        let unknown: Vec<String> = commands()
            .into_iter()
            .filter(|names| path_only_reads(names).is_none())
            .map(|names| names.join(" "))
            .collect();
        assert!(unknown.is_empty(), "{unknown:#?}");
    }
}

mod given_a_line_that_names_a_read {
    use super::*;

    #[test]
    fn when_an_option_is_unknown_then_it_only_reads() {
        assert!(only_reads(&words("--session s1 entry list --bogus")));
    }

    // The skill says to write the flag as one word.
    #[test]
    fn when_the_session_is_given_as_one_word_then_it_only_reads() {
        assert!(only_reads(&words("--session=s1 entry list --bogus")));
    }

    #[test]
    fn when_a_flag_could_make_it_a_write_then_it_isnt_known_to_only_read() {
        assert!(!only_reads(&words("--session s1 session check --have-al")));
    }
}

mod given_a_line_that_may_name_a_write {
    use super::*;

    #[test]
    fn when_it_names_a_write_then_it_isnt_known_to_only_read() {
        assert!(!only_reads(&words("--session s1 entry touch")));
    }

    #[test]
    fn when_its_command_is_misspelt_then_it_isnt_known_to_only_read() {
        assert!(!only_reads(&words("--session s1 entri touch e1")));
    }

    #[test]
    fn when_its_subcommand_is_misspelt_in_a_group_that_reads_then_it_isnt_known_to_only_read() {
        assert!(!only_reads(&words("--session s1 log ad Done.")));
    }

    #[test]
    fn when_its_subcommand_is_misspelt_before_a_reads_name_then_it_isnt_known_to_only_read() {
        assert!(!only_reads(&words("--session s1 entry ad list")));
    }

    #[test]
    fn when_a_group_that_reads_gets_its_subcommands_option_then_it_isnt_known_to_only_read() {
        assert!(!only_reads(&words("--session s1 retro --summary=Done")));
    }

    #[test]
    fn when_a_group_that_reads_gets_a_misspelt_option_then_it_isnt_known_to_only_read() {
        assert!(!only_reads(&words("--session s1 retro --sumary=Done")));
    }

    #[test]
    fn when_an_unknown_option_follows_one_whose_value_is_missing_then_it_isnt_known_to_only_read() {
        assert!(!only_reads(&words(
            "--session s1 retro --since --summary=Done"
        )));
    }

    #[test]
    fn when_a_reads_name_may_be_an_unknown_options_value_then_it_isnt_known_to_only_read() {
        assert!(!only_reads(&words("--session s1 entry --titel list ad")));
    }
}

/// The subcommand path of every command that runs, one that needs a
/// subcommand left out.
fn commands() -> Vec<Vec<String>> {
    fn walk(command: &clap::Command, names: &[String], found: &mut Vec<Vec<String>>) {
        if !command.is_subcommand_required_set() {
            found.push(names.to_vec());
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

fn words(line: &str) -> Vec<String> {
    line.split(' ').map(str::to_owned).collect()
}
