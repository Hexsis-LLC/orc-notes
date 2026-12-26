//! A flag given to a command that doesn't take it is refused with the
//! commands of the same group that do, by their shape and never as a command
//! to run (#336).

mod support;

use clap::Parser;
use orcnotes::cli::Cli;
use support::Env;

mod given_a_flag_other_commands_of_the_group_take {
    use super::*;

    mod when_entry_next_is_given_a_human_note_file {
        use super::*;

        fn act() -> String {
            refused(&[
                "entry",
                "next",
                "e1",
                "--next-step",
                "Read it",
                "--next-by",
                "agent",
                "--human-note-file",
                "note.md",
                "--session",
                "s1",
            ])
        }

        #[test]
        fn then_it_names_entry_status_add_and_edit() {
            let quoted = quoted(&act());
            for shape in [
                "orcnotes entry status <ENTRY> <STATUS> --human-note-file <PATH>",
                "orcnotes entry add <TITLE> --human-note-file <PATH>",
                "orcnotes entry edit <ENTRY> --human-note-file <PATH>",
            ] {
                assert!(quoted.contains(&shape.to_owned()), "{shape}: {quoted:?}");
            }
        }

        #[test]
        fn then_it_gives_no_tip() {
            let message = act();
            assert!(!message.contains("tip:"), "{message}");
        }
    }

    #[test]
    fn when_few_commands_take_it_then_each_is_shown_by_its_shape_in_the_clis_order() {
        let mut shapes = quoted(&refused(&["entry", "show", "e1", "--body-file", "body.md"]));
        let expected = [
            "orcnotes entry add <TITLE> --body-file <PATH>",
            "orcnotes entry edit <ENTRY> --body-file <PATH>",
        ];
        shapes.retain(|shape| expected.contains(&shape.as_str()));
        assert_eq!(shapes, expected);
    }

    #[test]
    fn when_many_commands_take_it_then_they_are_only_named_on_one_line() {
        let message = refused(&["entry", "show", "e1", "--reason", "x"]);
        let line = message
            .lines()
            .find(|line| line.contains("`entry delete`"))
            .unwrap();
        assert!(
            line.contains("`entry status`") && !line.contains("--reason <"),
            "{line}"
        );
    }

    #[test]
    fn when_it_comes_before_the_command_that_takes_it_then_it_says_where_it_goes() {
        let message = refused(&["entry", "--human-note-file", "note.md", "edit", "e1"]);
        assert!(
            message.contains(
                "goes after the name of the command that takes it: `orcnotes entry edit <ENTRY> --human-note-file <PATH>`"
            ),
            "{message}"
        );
    }
}

/// `session check --have-all` needs nothing else to run, and it says that the
/// agent still has its instructions.
mod given_a_flag_that_finishes_the_only_command_that_takes_it {
    use super::*;

    mod when_session_show_is_given_have_all {
        use super::*;

        fn act() -> Vec<String> {
            quoted(&refused(&["session", "show", "s1", "--have-all"]))
        }

        #[test]
        fn then_it_names_session_check() {
            let quoted = act();
            assert!(quoted.contains(&"session check".to_owned()), "{quoted:?}");
        }

        #[test]
        fn then_nothing_quoted_is_a_complete_command() {
            let mut quoted = act();
            quoted.retain(|text| Cli::try_parse_from(support::shell_words(text)).is_ok());
            assert_eq!(quoted, [""; 0]);
        }
    }
}

mod given_a_flag_not_known_to_come_before_the_command_that_takes_it {
    use super::*;

    #[test]
    fn when_it_follows_the_name_and_a_double_dash_then_it_isnt_said_to_go_after_the_name() {
        let message = refused(&["entry", "edit", "e1", "--", "--title", "New"]);
        assert!(!message.contains("goes after the name"), "{message}");
    }

    #[test]
    fn when_its_value_is_a_commands_name_then_that_command_isnt_taken_for_the_one_meant() {
        let message = refused(&["entry", "--reason", "delete", "edit", "e1"]);
        assert!(!message.contains("goes after the name"), "{message}");
    }
}

/// Agents follow advice literally, and these flags are also taken by commands
/// that remove or delete what the refused one named.
mod given_values_that_would_finish_another_command {
    use super::*;

    #[test]
    fn when_instructions_edit_is_given_a_reason_then_no_value_given_is_in_the_message() {
        let message = refused(&[
            "instructions",
            "edit",
            "i77",
            "--reason",
            "zebra",
            "--session",
            "quokka",
        ]);
        assert_eq!(given_in(&message, &["i77", "zebra", "quokka"]), [""; 0]);
    }

    #[test]
    fn when_session_show_is_given_a_reason_then_no_value_given_is_in_the_message() {
        let message = refused(&["session", "show", "quokka", "--reason", "zebra"]);
        assert_eq!(given_in(&message, &["quokka", "zebra"]), [""; 0]);
    }

    /// The `values` that `message` repeats.
    fn given_in<'v>(message: &str, values: &[&'v str]) -> Vec<&'v str> {
        let mut values = values.to_vec();
        values.retain(|value| message.contains(value));
        values
    }
}

mod given_a_flag_no_command_of_the_group_takes {
    use super::*;

    #[test]
    fn when_another_group_takes_it_then_it_isnt_said_to_pass_it_as_a_value() {
        let message = refused(&["entry", "show", "e1", "--user-said", "Yes"]);
        assert!(!message.contains("-- --user-said"), "{message}");
    }

    #[test]
    fn when_no_command_takes_it_then_it_is_still_said_to_pass_it_as_a_value() {
        let message = refused(&["entry", "show", "e1", "--zzz"]);
        assert!(message.contains("use '-- --zzz'"), "{message}");
    }

    #[test]
    fn when_it_is_a_typo_of_the_commands_own_flag_then_that_flag_is_still_suggested() {
        let message = refused(&["entry", "next", "e1", "--next-stp", "Go"]);
        assert!(
            message.contains("a similar argument exists: '--next-step'"),
            "{message}"
        );
    }
}

/// The message that refuses `args` as a usage error.
fn refused(args: &[&str]) -> String {
    let refused = Env::new().json(args);
    assert_eq!(refused["error"]["code"], "USAGE", "{refused}");
    refused["error"]["message"].as_str().unwrap().to_owned()
}

/// What `message` quotes in backticks, in order.
fn quoted(message: &str) -> Vec<String> {
    message
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}
