mod support;

use orcnotes_core::entry::{self, ListFilter, NewEntry};
use orcnotes_core::map::{self, MapScope};
use orcnotes_core::note_history;
use orcnotes_core::types::HumanNote;
use support::{TestWorkspace, start_session};

/// Notes in the shape every new note follows; only the second paragraph
/// under "What this is" changes between them.
const FIRST: &str = "## What this is\nPick a design.\n\nA is quiet.\n\n## What I need from you\nA pick of one design.\n\n## Why it needs you\nThe look is your call.\n\n## Options\n1. A, quiet.\n2. B, soft.\n\n## My recommendation\nA.\n\n## How to answer\nSay A or B in the chat.\n";
const SECOND: &str = "## What this is\nPick a design.\n\nA is quiet, B is soft.\n\n## What I need from you\nA pick of one design.\n\n## Why it needs you\nThe look is your call.\n\n## Options\n1. A, quiet.\n2. B, soft.\n\n## My recommendation\nA.\n\n## How to answer\nSay A or B in the chat.\n";

/// e1, asked with FIRST as its note (version 1), its note then changed to
/// SECOND (version 2).
fn setup() -> TestWorkspace {
    let mut test = TestWorkspace::new();
    let workspace = test.workspace.clone();
    let s1 = start_session(&mut test, "s1");
    let new = NewEntry {
        title: "Pick a design".to_owned(),
        workflow: "question".to_owned(),
        status: "asked".to_owned(),
        human_note: Some(HumanNote::new(FIRST).unwrap()),
        next_step: Some(support::next_step()),
        ..Default::default()
    };
    test.write(|tx| entry::add(tx, &workspace, &s1, &new));
    test.write(|tx| {
        entry::set_human_note(tx, &workspace, &s1, "e1", &HumanNote::new(SECOND).unwrap())
    });
    test
}

mod given_an_entry_whose_human_note_changed {
    use super::*;

    mod when_its_note_is_read_now_and_as_of_version_1 {
        use super::*;

        #[test]
        fn then_each_is_the_note_of_that_time() {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let notes = test.read(|tx| {
                Ok((
                    entry::human_note(tx, &workspace, "e1", None)?.human_note,
                    entry::human_note(tx, &workspace, "e1", Some(1))?.human_note,
                ))
            });
            assert_eq!(notes, (Some(SECOND.to_owned()), Some(FIRST.to_owned())));
        }
    }

    mod when_versions_1_and_2_are_compared {
        use super::*;

        #[test]
        fn then_the_note_diff_shows_the_changed_line() {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let diff = test.read(|tx| note_history::human_note_diff(tx, &workspace, "e1", 1, 2));
            let changed: Vec<&str> = diff
                .as_deref()
                .unwrap()
                .lines()
                .filter(|l| {
                    (l.starts_with('-') || l.starts_with('+'))
                        && !l.starts_with("---")
                        && !l.starts_with("+++")
                })
                .collect();
            assert_eq!(changed, ["-A is quiet.", "+A is quiet, B is soft."]);
        }
    }

    mod when_a_version_is_compared_with_itself {
        use super::*;

        #[test]
        fn then_there_is_no_note_diff() {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let diff = test.read(|tx| note_history::human_note_diff(tx, &workspace, "e1", 2, 2));
            assert_eq!(diff, None);
        }
    }

    // The reads the app shares with the CLI say only that a note exists
    // (AC-033).
    mod when_the_shared_reads_run {
        use super::*;

        fn shared_json() -> Vec<(&'static str, String)> {
            let mut test = setup();
            let workspace = test.workspace.clone();
            test.read(|tx| {
                let all = ListFilter {
                    all: true,
                    ..Default::default()
                };
                Ok(vec![
                    (
                        "entry",
                        serde_json::to_string(&entry::get(tx, &workspace, "e1")?)?,
                    ),
                    (
                        "list",
                        serde_json::to_string(&entry::list(tx, &workspace, &all)?)?,
                    ),
                    (
                        "map",
                        serde_json::to_string(&map::map(tx, &workspace, MapScope::Workspace)?)?,
                    ),
                    (
                        "version",
                        serde_json::to_string(&entry::show_version(tx, &workspace, "e1", 1)?)?,
                    ),
                    (
                        "diff",
                        serde_json::to_string(&entry::diff(tx, &workspace, "e1", 1, Some(2))?)?,
                    ),
                ])
            })
        }

        #[test]
        fn then_each_carries_has_human_note() {
            let missing: Vec<&str> = shared_json()
                .into_iter()
                .filter(|(_, json)| !json.contains("\"has_human_note\":true"))
                .map(|(name, _)| name)
                .collect();
            assert!(missing.is_empty(), "without has_human_note: {missing:?}");
        }

        #[test]
        fn then_none_carries_the_note_text() {
            let leaking: Vec<&str> = shared_json()
                .into_iter()
                .filter(|(_, json)| json.contains("A is quiet"))
                .map(|(name, _)| name)
                .collect();
            assert!(leaking.is_empty(), "with the note's text: {leaking:?}");
        }
    }
}
