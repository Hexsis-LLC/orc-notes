//! A new human note must be Markdown with the six required level-2 headings,
//! in order, each with text under it. Anything else is refused with
//! `HUMAN_NOTE_INVALID`, naming what is wrong and showing the template.

mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::note_shape::TEMPLATE;
use orcnotes_core::types::HumanNote;
use orcnotes_core::workflow::HumanNotes;
use serde_json::Value;
use support::noted;

/// The six sections in order, each `(heading, text)`, as a note.
fn note_of(sections: &[(&str, &str)]) -> String {
    sections
        .iter()
        .map(|(heading, text)| format!("## {heading}\n\n{text}\n"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The required sections, in order, each with text.
const SECTIONS: [(&str, &str); 6] = [
    ("What this is", "Entry e1 is the release."),
    ("What I need from you", "Pick a channel."),
    ("Why it needs you", "Only you decide who gets it."),
    ("Options", "1. Stable.\n2. Beta."),
    ("My recommendation", "Option 1."),
    ("How to answer", "Tell me in the chat."),
];

/// A refused note's details as a list of heading lines under `key`.
fn listed(details: &Option<Value>, key: &str) -> Vec<String> {
    details.as_ref().unwrap()[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|heading| heading.as_str().unwrap().to_owned())
        .collect()
}

mod given_a_note_in_the_required_shape {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_accepted() {
        assert!(HumanNote::new(&note_of(&SECTIONS)).is_ok());
    }

    #[test]
    fn when_other_headings_and_markdown_are_between_its_sections_then_it_is_accepted() {
        let mut sections = SECTIONS.to_vec();
        sections.insert(1, ("Background", "Some history.\n\n### More\n\n- a list"));
        let note = format!("Intro text.\n\n{}", note_of(&sections));

        assert!(HumanNote::new(&note).is_ok());
    }

    #[test]
    fn when_a_section_holds_only_a_fenced_code_block_then_it_is_accepted() {
        let mut sections = SECTIONS.to_vec();
        sections[5] = ("How to answer", "```sh\norcnotes entry show e1\n```");

        assert!(HumanNote::new(&note_of(&sections)).is_ok());
    }
}

/// `entry human-note --template` prints it, and a refusal shows it. An agent
/// that gives it back unfilled has told the person nothing
/// (`agent-paper-cuts` FR-044).
mod given_the_template {
    use super::*;

    /// The comments the template holds, in order.
    fn comments() -> Vec<&'static str> {
        let mut found = Vec::new();
        let mut rest = TEMPLATE;
        while let Some(start) = rest.find("<!--") {
            let end = start + rest[start..].find("-->").unwrap() + "-->".len();
            found.push(&rest[start..end]);
            rest = &rest[end..];
        }
        found
    }

    /// The template without its first comment, and with each section
    /// `filled` picks written in place of its guidance.
    fn with_filled(filled: impl Fn(usize) -> bool) -> String {
        let mut note = TEMPLATE.replace(comments()[0], "");
        for (index, (heading, text)) in SECTIONS.iter().enumerate() {
            if filled(index) {
                let start = note.find(&format!("## {heading}\n")).unwrap();
                let from = start + note[start..].find("<!--").unwrap();
                let to = from + note[from..].find("-->").unwrap() + "-->".len();
                note.replace_range(from..to, text);
            }
        }
        note
    }

    #[test]
    fn when_every_section_is_filled_in_then_it_is_accepted() {
        assert!(HumanNote::new(&with_filled(|_| true)).is_ok());
    }

    // The desktop app shows raw HTML as text, so the person would read the
    // guidance (#429).
    #[test]
    fn when_the_text_goes_under_each_comment_then_it_is_refused_for_every_comment() {
        let note = TEMPLATE.replace("-->\n", "-->\n\nThe text.\n");
        let refused = HumanNote::new(&note).unwrap_err();
        assert_eq!(listed(&refused.details, "template_comments"), comments());
    }

    #[test]
    fn when_one_comment_is_left_then_it_is_refused_for_that_comment() {
        for comment in comments() {
            let refused = HumanNote::new(&with_block_after_first(comment)).unwrap_err();
            assert_eq!(listed(&refused.details, "template_comments"), [comment]);
        }
    }

    #[test]
    fn when_a_comment_is_left_then_the_message_says_to_remove_it() {
        let comment = comments()[1];
        let refused = HumanNote::new(&with_block_after_first(comment)).unwrap_err();
        assert!(
            refused
                .message
                .contains(&format!("remove each: `{comment}`")),
            "{}",
            refused.message
        );
    }

    /// In a sentence, a list, and a quote, each wrapped onto a second line
    /// too.
    #[test]
    fn when_a_comment_is_left_anywhere_the_person_sees_it_then_it_is_refused() {
        let comment = comments()[1];
        let wrapped = |start: &str| comment.replacen(' ', &format!("\n{start}"), 3);
        for block in [
            format!("Some text {comment} and more."),
            format!("- An item\n\n  {comment}"),
            format!("> {comment}"),
            wrapped(""),
            format!("> {}", wrapped("> ")),
            format!("> Some text {} and more.", wrapped("> ")),
            format!("- {}", wrapped("  ")),
            format!("- > {}", wrapped("  > ")),
        ] {
            let refused = HumanNote::new(&with_block_after_first(&block)).unwrap_err();
            assert_eq!(
                listed(&refused.details, "template_comments"),
                [comment],
                "{block}"
            );
        }
    }

    /// There a person reads it as an example, as the note means them to.
    #[test]
    fn when_a_comment_is_quoted_as_code_then_it_is_accepted() {
        let comment = comments()[1];
        for block in [format!("```\n{comment}\n```"), format!("Say `{comment}`.")] {
            let note = with_block_after_first(&block);
            assert!(HumanNote::new(&note).is_ok(), "{block}");
        }
    }

    /// Every way to leave out at least one section, none filled in included.
    #[test]
    fn when_some_sections_are_left_as_they_are_then_each_is_refused_as_empty() {
        for filled in 0..(1 << SECTIONS.len()) - 1 {
            let is_filled = |index: usize| filled & (1 << index) != 0;
            let left: Vec<String> = (0..SECTIONS.len())
                .filter(|index| !is_filled(*index))
                .map(|index| format!("## {}", SECTIONS[index].0))
                .collect();
            let refused = HumanNote::new(&with_filled(is_filled)).unwrap_err();
            assert_eq!(listed(&refused.details, "empty"), left, "{filled:b}");
        }
    }
}

mod given_a_note_with_a_comment_of_its_own {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_accepted() {
        let note = with_block_after_first("<!-- Checked on Monday. -->");
        assert!(HumanNote::new(&note).is_ok());
    }
}

mod given_human_notes_where_one_holds_a_comment_of_the_template {
    use super::*;

    #[test]
    fn when_they_are_parsed_then_the_details_name_it_for_that_entry() {
        let comment = "<!-- Why you can't do it yourself. -->";
        let left = with_block_after_first(comment);
        let json = serde_json::json!({ "e1": noted("One."), "e2": left }).to_string();
        let refused = HumanNotes::parse(&json).unwrap_err();
        assert_eq!(
            refused.details.unwrap()["entries"],
            serde_json::json!([{ "id": "e2", "template_comments": [comment] }])
        );
    }
}

mod given_a_note_missing_a_heading {
    use super::*;

    mod when_it_is_made_a_human_note {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let without: Vec<(&str, &str)> = SECTIONS
                .iter()
                .copied()
                .filter(|(heading, _)| *heading != "How to answer")
                .collect();
            HumanNote::new(&note_of(&without)).unwrap_err()
        }

        #[test]
        fn then_it_is_refused_as_human_note_invalid() {
            assert_eq!(act().code, ErrorCode::HumanNoteInvalid);
        }

        #[test]
        fn then_the_details_name_the_missing_heading() {
            assert_eq!(listed(&act().details, "missing"), ["## How to answer"]);
        }

        #[test]
        fn then_the_message_names_the_missing_heading() {
            assert!(act().message.contains("`## How to answer`"));
        }

        #[test]
        fn then_the_message_shows_the_template() {
            assert!(act().message.contains(TEMPLATE));
        }
    }
}

mod given_a_note_with_two_headings_swapped {
    use super::*;

    mod when_it_is_made_a_human_note {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let mut sections = SECTIONS.to_vec();
            sections.swap(3, 4);
            HumanNote::new(&note_of(&sections)).unwrap_err()
        }

        #[test]
        fn then_it_is_refused_as_human_note_invalid() {
            assert_eq!(act().code, ErrorCode::HumanNoteInvalid);
        }

        #[test]
        fn then_the_details_name_one_heading_out_of_order() {
            assert_eq!(listed(&act().details, "out_of_order").len(), 1);
        }

        #[test]
        fn then_the_heading_named_out_of_order_is_one_of_the_swapped_pair() {
            let named = listed(&act().details, "out_of_order");
            assert!(
                ["## Options", "## My recommendation"].contains(&named[0].as_str()),
                "{named:?}"
            );
        }
    }
}

mod given_a_note_with_an_empty_section {
    use super::*;

    mod when_it_is_made_a_human_note {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let mut sections = SECTIONS.to_vec();
            sections[2] = ("Why it needs you", "   ");
            HumanNote::new(&note_of(&sections)).unwrap_err()
        }

        #[test]
        fn then_it_is_refused_as_human_note_invalid() {
            assert_eq!(act().code, ErrorCode::HumanNoteInvalid);
        }

        #[test]
        fn then_the_details_name_the_empty_heading() {
            assert_eq!(listed(&act().details, "empty"), ["## Why it needs you"]);
        }
    }
}

mod given_a_note_with_a_heading_repeated {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_details_name_the_repeated_heading() {
        let mut sections = SECTIONS.to_vec();
        sections.push(("Options", "3. Wait."));

        let error = HumanNote::new(&note_of(&sections)).unwrap_err();

        assert_eq!(listed(&error.details, "repeated"), ["## Options"]);
    }
}

mod given_a_note_whose_last_heading_is_inside_a_code_block {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_details_name_that_heading_missing() {
        let mut note = note_of(&SECTIONS[..5]);
        note.push_str("\n```markdown\n## How to answer\n\nTell me.\n```\n");

        let error = HumanNote::new(&note).unwrap_err();

        assert_eq!(listed(&error.details, "missing"), ["## How to answer"]);
    }
}

mod given_a_one_line_note_with_bold_labels {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_refused_as_human_note_invalid() {
        let note = "**What this is:** Entry e1. **Why it needs you:** Money. **Options:** 1. Buy. 2. Don't. **My recommendation:** Buy.";

        assert_eq!(
            HumanNote::new(note).unwrap_err().code,
            ErrorCode::HumanNoteInvalid
        );
    }
}

mod given_human_notes_where_one_isnt_in_the_required_shape {
    use super::*;

    mod when_they_are_parsed {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let json = serde_json::json!({ "e1": noted("One."), "e2": "Two." }).to_string();
            HumanNotes::parse(&json).unwrap_err()
        }

        #[test]
        fn then_they_are_refused_as_human_note_invalid() {
            assert_eq!(act().code, ErrorCode::HumanNoteInvalid);
        }

        #[test]
        fn then_the_details_name_only_that_entry() {
            let ids: Vec<String> = act().details.unwrap()["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| entry["id"].as_str().unwrap().to_owned())
                .collect();
            assert_eq!(ids, ["e2"]);
        }

        #[test]
        fn then_the_message_names_that_entry() {
            assert!(act().message.contains("the human note for e2"));
        }
    }
}

/// The required sections with `text` in place of the text under `heading`.
fn with_text(heading: &str, text: &'static str) -> Vec<(&'static str, &'static str)> {
    SECTIONS
        .iter()
        .map(|(name, body)| {
            if *name == heading {
                (*name, text)
            } else {
                (*name, *body)
            }
        })
        .collect()
}

/// The six sections with `inserted` as a paragraph after `## What this is`'s
/// text, so every later heading must still be found.
fn with_block_after_first(inserted: &str) -> String {
    let first = format!("{}\n\n{inserted}", SECTIONS[0].1);
    let mut sections: Vec<(&str, &str)> = SECTIONS.to_vec();
    sections[0] = ("What this is", &first);
    note_of(&sections)
}

mod given_a_line_that_starts_with_an_inline_code_span {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_accepted() {
        let note = with_block_after_first("```orcnotes entry show e12``` shows it.");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_a_fence_opened_after_a_list_marker {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_accepted() {
        let note = with_block_after_first(
            "- Run this:\n- ```sh\n  orcnotes entry show e1\n  ```\n- Then tell me.",
        );

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_a_fence_opened_after_a_numbered_list_marker {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_accepted() {
        let note = with_block_after_first("1. ```sh\n   orcnotes entry show e1\n   ```");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_a_fence_opened_in_a_blockquote {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_accepted() {
        let note = with_block_after_first("> ```sh\n> orcnotes entry show e1\n> ```");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_a_section_that_renders_as_nothing {
    use super::*;

    /// The heading lines `check` names empty when `## Options` holds only
    /// `text`.
    fn empty_with(text: &'static str) -> Vec<String> {
        let error = HumanNote::new(&note_of(&with_text("Options", text))).unwrap_err();
        listed(&error.details, "empty")
    }

    #[test]
    fn when_it_holds_only_an_html_comment_then_it_is_named_empty() {
        assert_eq!(empty_with("<!-- TODO -->"), ["## Options"]);
    }

    #[test]
    fn when_it_holds_only_a_multi_line_html_comment_then_it_is_named_empty() {
        assert_eq!(empty_with("<!--\nTODO\nlater\n-->"), ["## Options"]);
    }

    #[test]
    fn when_it_holds_only_a_dash_thematic_break_then_it_is_named_empty() {
        assert_eq!(empty_with("---"), ["## Options"]);
    }

    #[test]
    fn when_it_holds_only_a_star_thematic_break_then_it_is_named_empty() {
        assert_eq!(empty_with("* * *"), ["## Options"]);
    }

    #[test]
    fn when_it_holds_only_an_underscore_thematic_break_then_it_is_named_empty() {
        assert_eq!(empty_with("___"), ["## Options"]);
    }

    #[test]
    fn when_it_holds_only_an_empty_fenced_block_then_it_is_named_empty() {
        assert_eq!(empty_with("```\n\n```"), ["## Options"]);
    }

    #[test]
    fn when_it_holds_only_zero_width_spaces_then_it_is_named_empty() {
        assert_eq!(empty_with("\u{200B}\u{200B}"), ["## Options"]);
    }

    #[test]
    fn when_it_holds_only_non_breaking_spaces_then_it_is_named_empty() {
        assert_eq!(empty_with("\u{00A0}\u{3000}"), ["## Options"]);
    }
}

mod given_all_six_headings_inside_one_html_comment {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_details_name_every_heading_missing() {
        let note = format!("<!--\n{}-->\n", note_of(&SECTIONS));

        let error = HumanNote::new(&note).unwrap_err();

        assert_eq!(listed(&error.details, "missing").len(), 6);
    }
}

mod given_a_note_that_starts_with_a_byte_order_mark {
    use super::*;

    fn note() -> String {
        format!("\u{FEFF}{}", note_of(&SECTIONS))
    }

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_accepted() {
        assert!(HumanNote::new(&note()).is_ok());
    }

    #[test]
    fn when_it_is_made_a_human_note_then_the_stored_text_has_no_byte_order_mark() {
        assert!(
            !HumanNote::new(&note())
                .unwrap()
                .as_str()
                .starts_with('\u{FEFF}')
        );
    }

    #[test]
    fn when_it_is_one_of_the_human_notes_then_they_are_accepted() {
        let json = serde_json::json!({ "e1": note() }).to_string();

        assert!(HumanNotes::parse(&json).is_ok());
    }
}

mod given_a_heading_inside_a_tilde_fence {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_details_name_that_heading_missing() {
        let mut note = note_of(&SECTIONS[..5]);
        note.push_str("\n~~~markdown\n## How to answer\n\nTell me.\n~~~\n");

        let error = HumanNote::new(&note).unwrap_err();

        assert_eq!(listed(&error.details, "missing"), ["## How to answer"]);
    }
}

mod given_a_tilde_fence_that_closes {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_headings_after_it_are_found() {
        let note = with_block_after_first("~~~\n## Not a heading\n~~~");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_a_fence_indented_three_spaces {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_a_heading_inside_it_isnt_counted() {
        let mut note = note_of(&SECTIONS[..5]);
        note.push_str("\n   ```\n## How to answer\n\nTell me.\n   ```\n");

        let error = HumanNote::new(&note).unwrap_err();

        assert_eq!(listed(&error.details, "missing"), ["## How to answer"]);
    }
}

mod given_backticks_indented_four_spaces {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_they_dont_open_a_fence() {
        let note = with_block_after_first("    ```\n    indented code");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_headings_with_closing_hashes {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_accepted() {
        let note = note_of(&SECTIONS).replace("## Options\n", "## Options ##\n");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_a_note_with_crlf_line_endings {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_accepted() {
        let note = note_of(&SECTIONS).replace('\n', "\r\n");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_a_heading_indented_four_spaces {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_details_name_that_heading_missing() {
        let note = note_of(&SECTIONS).replace("## Options\n", "    ## Options\n");

        let error = HumanNote::new(&note).unwrap_err();

        assert_eq!(listed(&error.details, "missing"), ["## Options"]);
    }
}

mod given_a_comment_opener_inside_inline_code {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_headings_after_it_are_found() {
        let note = with_block_after_first("Write `<!--` to start a comment.");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_an_unclosed_comment_opener_in_the_middle_of_a_line {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_headings_after_it_are_found() {
        let note = with_block_after_first("Arrows like <!-- are odd.");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_a_comment_opener_inside_indented_code {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_headings_after_it_are_found() {
        let note = with_block_after_first("    echo '<!--'");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_a_quoted_fence_line_inside_a_top_level_fence {
    use super::*;

    /// `## What this is`, then a ```` ```md ```` block whose first line is
    /// `> ``` ` and which holds the other five sections, so a person sees
    /// only the first heading.
    fn note() -> String {
        format!(
            "{}\n```md\n> ```\n{}```\n",
            note_of(&SECTIONS[..1]),
            note_of(&SECTIONS[1..])
        )
    }

    #[test]
    fn when_it_is_made_a_human_note_then_the_details_name_the_five_headings_in_the_block_missing() {
        let error = HumanNote::new(&note()).unwrap_err();

        assert_eq!(listed(&error.details, "missing").len(), 5);
    }
}

mod given_an_unclosed_fence_in_a_blockquote {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_headings_after_the_quote_are_found() {
        let note = with_block_after_first("> ```\n> code");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_an_unclosed_fence_in_a_list_item {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_headings_after_the_list_are_found() {
        let note = with_block_after_first("- ```\n  code");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_a_list_item_fence_closed_three_spaces_past_the_item_content {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_headings_after_it_are_found() {
        let note = with_block_after_first("- item\n  ```\n  x\n     ```");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_a_section_holding_only_a_left_to_right_mark {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_details_name_it_empty() {
        let error = HumanNote::new(&note_of(&with_text("Options", "\u{200E}"))).unwrap_err();

        assert_eq!(listed(&error.details, "empty"), ["## Options"]);
    }
}

mod given_a_section_holding_only_variation_selectors {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_details_name_it_empty() {
        let error =
            HumanNote::new(&note_of(&with_text("Options", "\u{034F}\u{FE0F}"))).unwrap_err();

        assert_eq!(listed(&error.details, "empty"), ["## Options"]);
    }
}

mod given_a_heading_ending_in_a_zero_width_space {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_accepted() {
        let note = note_of(&SECTIONS).replace("## Options\n", "## Options\u{200B}\n");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_a_setext_heading_in_place_of_a_required_one {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_details_name_that_heading_missing() {
        let note = note_of(&SECTIONS).replace("## Options\n", "Options\n-------\n");

        let error = HumanNote::new(&note).unwrap_err();

        assert_eq!(listed(&error.details, "missing"), ["## Options"]);
    }
}

mod given_a_required_heading_inside_a_blockquote {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_the_details_name_that_heading_missing() {
        let note = note_of(&SECTIONS).replace("## Options\n", "> ## Options\n");

        let error = HumanNote::new(&note).unwrap_err();

        assert_eq!(listed(&error.details, "missing"), ["## Options"]);
    }
}

mod given_a_required_heading_in_bold {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_accepted() {
        let note = note_of(&SECTIONS).replace("## Options\n", "## **Options**\n");

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}

mod given_a_section_holding_only_raw_html_or_an_image_without_alt_text {
    use super::*;

    /// The refusal of a note whose `## Options` holds only `text`.
    fn refusal_with(text: &'static str) -> orcnotes_core::Error {
        HumanNote::new(&note_of(&with_text("Options", text))).unwrap_err()
    }

    #[test]
    fn when_it_holds_only_an_html_paragraph_then_it_is_named_empty() {
        assert_eq!(
            listed(&refusal_with("<p>Pick one</p>").details, "empty"),
            ["## Options"]
        );
    }

    #[test]
    fn when_it_holds_only_an_html_img_tag_then_it_is_named_empty() {
        assert_eq!(
            listed(
                &refusal_with("<img src=\"x.png\" alt=\"a\">").details,
                "empty"
            ),
            ["## Options"]
        );
    }

    #[test]
    fn when_it_holds_only_an_image_without_alt_text_then_it_is_named_empty() {
        assert_eq!(
            listed(&refusal_with("![](x.png)").details, "empty"),
            ["## Options"]
        );
    }

    #[test]
    fn when_it_is_refused_then_the_message_says_raw_html_and_images_without_alt_text_dont_count() {
        let message = refusal_with("<p>Pick one</p>").message;
        assert!(
            message.contains("raw HTML") && message.contains("images without alt text"),
            "{message}"
        );
    }
}

mod given_a_section_holding_only_an_image_with_alt_text {
    use super::*;

    #[test]
    fn when_it_is_made_a_human_note_then_it_is_accepted() {
        let note = note_of(&with_text("Options", "![Two options](x.png)"));

        assert!(HumanNote::new(&note).is_ok(), "{:?}", HumanNote::new(&note));
    }
}
