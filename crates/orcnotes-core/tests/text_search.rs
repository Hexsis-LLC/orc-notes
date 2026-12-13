//! A text filter says where each listed entry matched and how many finished
//! entries it left out (agent-friction FR-015, FR-016).

mod support;

use orcnotes_core::entry::{self, ListFilter};
use orcnotes_core::types::StatusGroup;
use orcnotes_core::workspace::Workspace;
use support::{TestWorkspace, add_done_entry, add_entry, start_session};

/// Session s1 holding e1 "Ship #212" in `work`/`doing` and e2 "Fix #212",
/// finished.
fn setup() -> (TestWorkspace, Workspace) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "Ship #212", "work", "doing");
    add_done_entry(&mut test, &session, "Fix #212", "work");
    (test, workspace)
}

fn text(text: &str) -> ListFilter {
    ListFilter {
        text: Some(text.to_owned()),
        ..Default::default()
    }
}

fn finished(filter: ListFilter) -> Option<i64> {
    let (mut test, workspace) = setup();
    test.read(|tx| entry::finished_matches(tx, &workspace, &filter))
}

fn matched_in(filter: ListFilter) -> Vec<Option<Vec<String>>> {
    let (mut test, workspace) = setup();
    test.read(|tx| entry::list(tx, &workspace, &filter))
        .into_iter()
        .map(|entry| entry.matched_in)
        .collect()
}

mod given_an_unfinished_and_a_finished_entry_holding_212 {
    use super::*;

    #[test]
    fn when_the_text_matches_both_then_one_finished_entry_also_matches() {
        assert_eq!(finished(text("#212")), Some(1));
    }

    #[test]
    fn when_the_text_matches_neither_then_no_finished_entry_also_matches() {
        assert_eq!(finished(text("#999")), Some(0));
    }

    #[test]
    fn when_there_is_no_text_then_there_is_no_finished_count() {
        assert_eq!(finished(ListFilter::default()), None);
    }

    #[test]
    fn when_the_text_is_given_with_all_then_there_is_no_finished_count() {
        let filter = ListFilter {
            all: true,
            ..text("#212")
        };

        assert_eq!(finished(filter), None);
    }

    #[test]
    fn when_the_text_is_given_with_the_done_group_then_none_is_left_out() {
        let filter = ListFilter {
            group: Some(StatusGroup::Done),
            ..text("#212")
        };

        assert_eq!(finished(filter), Some(0));
    }

    #[test]
    fn when_the_text_matches_then_the_listed_entry_matched_in_its_title() {
        assert_eq!(matched_in(text("#212")), [Some(vec!["title".to_owned()])]);
    }

    #[test]
    fn when_there_is_no_text_then_the_listed_entry_has_no_matched_in() {
        assert_eq!(matched_in(ListFilter::default()), [None]);
    }
}
