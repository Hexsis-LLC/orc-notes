//! The words advice gives a command: a name as one shell word, a flag's
//! value after `=` when it starts with `-`, positional arguments after `--`
//! when one starts with `-`, and a code span its text can't end early
//! (review rounds 1 and 2 of #223).

use orcnotes_core::renamed::{
    Arg, advised, advised_for_listed, advised_span, code_span, command, flag, shell_word,
};

mod given_a_name {
    use super::*;

    #[test]
    fn when_it_holds_only_plain_characters_then_it_is_given_as_it_is() {
        assert_eq!(shell_word("needs-human/2.x_y"), "needs-human/2.x_y");
    }

    #[test]
    fn when_it_holds_a_space_then_it_is_quoted() {
        assert_eq!(shell_word("in review"), "'in review'");
    }

    #[test]
    fn when_it_holds_a_quote_then_the_quote_is_escaped() {
        assert_eq!(shell_word("user's"), r"'user'\''s'");
    }

    #[test]
    fn when_it_starts_with_an_equals_sign_then_it_is_quoted() {
        assert_eq!(shell_word("=ls"), "'=ls'");
    }

    #[test]
    fn when_it_starts_with_an_at_sign_then_it_is_quoted() {
        assert_eq!(shell_word("@ana"), "'@ana'");
    }

    #[test]
    fn when_its_letters_are_outside_ascii_then_it_is_given_as_it_is() {
        assert_eq!(shell_word("café"), "café");
    }

    // PowerShell reads a smart quote as a quote.
    #[test]
    fn when_it_holds_a_smart_quote_then_it_is_quoted() {
        assert_eq!(shell_word("ana’s"), "'ana’s'");
    }
}

mod given_a_reference {
    use super::*;

    #[test]
    fn when_it_names_a_machine_then_it_is_given_as_it_is() {
        let reference = "orcnotes://mac@repo/entry/e1";
        assert_eq!(shell_word(reference), reference);
    }

    #[test]
    fn when_it_holds_a_query_then_it_is_quoted() {
        assert_eq!(
            shell_word("orcnotes://repo/entries?session=s1&status=doing"),
            "'orcnotes://repo/entries?session=s1&status=doing'"
        );
    }
}

mod given_a_flag {
    use super::*;

    #[test]
    fn when_its_value_starts_with_a_dash_then_the_value_follows_an_equals_sign() {
        assert_eq!(flag("from", "-x"), "--from=-x");
    }

    #[test]
    fn when_its_value_starts_with_a_dash_and_needs_quoting_then_it_is_quoted_after_the_equals_sign()
    {
        assert_eq!(flag("next-step", "- Ask"), "--next-step='- Ask'");
    }

    #[test]
    fn when_its_value_is_plain_then_the_value_follows_a_space() {
        assert_eq!(flag("session", "s1"), "--session s1");
    }
}

mod given_a_command {
    use super::*;

    #[test]
    fn when_no_argument_starts_with_a_dash_then_the_arguments_come_before_the_flags() {
        assert_eq!(
            command(
                "orcnotes entry status",
                &[Arg::Name("e1"), Arg::Name("done")],
                " --session s1"
            ),
            "orcnotes entry status e1 done --session s1"
        );
    }

    #[test]
    fn when_a_name_starts_with_a_dash_then_the_arguments_follow_a_double_dash() {
        assert_eq!(
            command(
                "orcnotes entry status",
                &[Arg::Name("e1"), Arg::Name("-x")],
                " --session s1"
            ),
            "orcnotes entry status --session s1 -- e1 -x"
        );
    }

    #[test]
    fn when_text_starts_with_a_dash_then_it_is_quoted_after_a_double_dash() {
        assert_eq!(
            command("orcnotes log add", &[Arg::Text("- Done.")], " --entry e1"),
            "orcnotes log add --entry e1 -- '- Done.'"
        );
    }

    #[test]
    fn when_text_is_one_plain_word_then_it_is_still_quoted() {
        assert_eq!(
            command("orcnotes log add", &[Arg::Text("Done.")], " --entry e1"),
            "orcnotes log add 'Done.' --entry e1"
        );
    }

    #[test]
    fn when_a_placeholder_is_given_then_it_is_given_as_it_is() {
        assert_eq!(
            command(
                "orcnotes entry status",
                &[Arg::Name("e1"), Arg::Placeholder("<status>")],
                ""
            ),
            "orcnotes entry status e1 <status>"
        );
    }
}

mod given_a_template {
    use super::*;

    const STATUS: &str = "orcnotes entry status {} <status> --reason <text> {+} --session {}";

    #[test]
    fn when_its_values_are_plain_then_it_is_the_template_filled_in() {
        assert_eq!(
            advised(STATUS, &[&"e1", &"--next-by agent", &"s1"]),
            "orcnotes entry status e1 <status> --reason <text> --next-by agent --session s1"
        );
    }

    #[test]
    fn when_text_given_as_it_is_is_empty_then_it_leaves_no_space() {
        assert_eq!(
            advised(STATUS, &[&"e1", &"", &"s1"]),
            "orcnotes entry status e1 <status> --reason <text> --session s1"
        );
    }

    #[test]
    fn when_a_flags_value_starts_with_a_dash_then_it_follows_an_equals_sign() {
        assert_eq!(
            advised("orcnotes checkpoint show --session {}", &[&"-Release 0.9"]),
            "orcnotes checkpoint show --session='-Release 0.9'"
        );
    }

    #[test]
    fn when_a_positional_value_starts_with_a_dash_then_every_one_goes_last_after_a_double_dash() {
        assert_eq!(
            advised(STATUS, &[&"-x", &"--next-by agent", &"s1"]),
            "orcnotes entry status --reason <text> --next-by agent --session s1 -- -x <status>"
        );
    }

    #[test]
    fn when_two_values_make_one_word_then_the_word_is_quoted_whole() {
        assert_eq!(
            advised(
                "orcnotes workflow move-entries --from {}:{} --to <workflow>:<status>",
                &[&"my work", &"doing"]
            ),
            "orcnotes workflow move-entries --from 'my work:doing' --to <workflow>:<status>"
        );
    }

    #[test]
    fn when_a_value_holds_a_backtick_then_a_longer_fence_spans_the_command() {
        assert_eq!(
            advised_span("orcnotes session close {}", &[&"a`b"]),
            "``orcnotes session close 'a`b'``"
        );
    }
}

mod given_a_template_with_a_placeholder_filled_from_listed_names {
    use super::*;

    fn act(names: [&str; 2]) -> String {
        let template = "orcnotes entry status {} <name> --session <name>";
        advised_for_listed(template, &[&"e1"], "<name>", names)
    }

    #[test]
    fn when_no_name_starts_with_a_dash_then_it_is_the_template_filled_in() {
        assert_eq!(
            act(["done", "dropped"]),
            "orcnotes entry status e1 <name> --session <name>"
        );
    }

    #[test]
    fn when_a_name_starts_with_a_dash_then_the_placeholder_stands_where_that_name_would() {
        assert_eq!(
            act(["done", "-dropped"]),
            "orcnotes entry status --session=<name> -- e1 <name>"
        );
    }
}

mod given_text_for_a_code_span {
    use super::*;

    #[test]
    fn when_it_holds_no_backtick_then_one_backtick_fences_it() {
        assert_eq!(code_span("orcnotes log"), "`orcnotes log`");
    }

    #[test]
    fn when_it_holds_one_backtick_then_two_fence_it() {
        assert_eq!(code_span("a ` b"), "``a ` b``");
    }

    #[test]
    fn when_it_holds_a_run_of_two_backticks_then_three_fence_it() {
        assert_eq!(code_span("a `` b"), "```a `` b```");
    }

    #[test]
    fn when_it_starts_with_a_backtick_then_a_space_pads_each_fence() {
        assert_eq!(code_span("`a"), "`` `a ``");
    }
}
