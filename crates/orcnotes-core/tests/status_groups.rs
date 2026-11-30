//! A status group is one of `todo`, `in_progress`, `waiting`, and `done`,
//! spelled exactly; any other spelling is refused with `INVALID_INPUT`
//! naming them (spec FR-034, PR #27 round 1, review 6101207078 Low 7).

use orcnotes_core::ErrorCode;
use orcnotes_core::types::StatusGroup;

/// Spellings of the groups that aren't their names.
const OTHER_SPELLINGS: [&str; 6] = [
    "to-do",
    "to do",
    "in-progress",
    "in progress",
    "Todo",
    "DONE",
];

#[test]
fn when_each_group_name_is_parsed_then_it_is_that_group() {
    let parsed: Vec<StatusGroup> = ["todo", "in_progress", "waiting", "done"]
        .iter()
        .map(|name| name.parse().unwrap())
        .collect();

    assert_eq!(parsed, StatusGroup::ALL);
}

#[test]
fn when_each_other_spelling_is_parsed_then_it_is_refused_as_invalid_input() {
    let codes: Vec<Option<ErrorCode>> = OTHER_SPELLINGS
        .iter()
        .map(|text| text.parse::<StatusGroup>().err().map(|error| error.code))
        .collect();

    assert_eq!(codes, [Some(ErrorCode::InvalidInput); 6]);
}

#[test]
fn when_an_other_spelling_is_parsed_then_the_refusal_names_the_four_groups() {
    let error = "in-progress".parse::<StatusGroup>().unwrap_err();

    assert!(
        error
            .message
            .contains("todo, in_progress, waiting, or done"),
        "{}",
        error.message
    );
}
