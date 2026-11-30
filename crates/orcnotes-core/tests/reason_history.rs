//! Every version keeps the reason its change gave, and the history reads
//! show it: `entry history`, `entry show --version`, `entry diff`, and
//! `changes` (spec FR-026).

mod support;

use orcnotes_core::entry::{self, EntryEdit, Since, VersionReason};
use orcnotes_core::workspace::Workspace;
use support::{TestWorkspace, add_entry, set_status_because, start_session};

/// e1 added in `work`/`doing` (v1), dropped with the reason "not needed"
/// (v2), and retitled with no reason (v3).
fn setup() -> (TestWorkspace, Workspace) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "ship", "work", "doing");
    test.write(|tx| set_status_because(tx, &workspace, &session, "e1", "dropped", "not needed"));
    let edit = EntryEdit {
        title: Some("ship it".into()),
        ..Default::default()
    };
    test.write(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));
    (test, workspace)
}

/// The reasons of versions 2 and 3.
fn expected_reasons() -> Vec<VersionReason> {
    vec![
        VersionReason {
            version: 2,
            reason: Some("not needed".into()),
        },
        VersionReason {
            version: 3,
            reason: None,
        },
    ]
}

mod given_an_entry_dropped_with_a_reason {
    use super::*;

    #[test]
    fn when_its_history_is_read_then_each_version_has_its_reason_or_none() {
        let (mut test, workspace) = setup();

        let history = test.read(|tx| entry::history(tx, &workspace, "e1"));

        let reasons: Vec<Option<&str>> = history.iter().map(|v| v.reason.as_deref()).collect();
        assert_eq!(reasons, [None, Some("not needed"), None]);
    }

    #[test]
    fn when_the_drop_version_is_read_then_it_has_the_reason() {
        let (mut test, workspace) = setup();

        let detail = test.read(|tx| entry::show_version(tx, &workspace, "e1", 2));

        assert_eq!(detail.reason.as_deref(), Some("not needed"));
    }

    #[test]
    fn when_its_first_and_last_versions_are_compared_then_the_diff_lists_each_later_versions_reason()
     {
        let (mut test, workspace) = setup();

        let diff = test.read(|tx| entry::diff(tx, &workspace, "e1", 1, Some(3)));

        assert_eq!(diff.reasons, expected_reasons());
    }

    #[test]
    fn when_its_versions_are_compared_newest_first_then_the_diff_lists_the_same_reasons() {
        let (mut test, workspace) = setup();

        let diff = test.read(|tx| entry::diff(tx, &workspace, "e1", 3, Some(1)));

        assert_eq!(diff.reasons, expected_reasons());
    }

    #[test]
    fn when_the_changes_since_its_first_version_are_listed_then_they_list_each_later_versions_reason()
     {
        let (mut test, workspace) = setup();
        let since = Since::Version {
            entry: "e1".into(),
            version: 1,
        };

        let changes = test.read(|tx| entry::changes_since(tx, &workspace, &since, None));

        assert_eq!(changes[0].reasons, expected_reasons());
    }
}
