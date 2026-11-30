//! Entry and fog titles have no surrounding whitespace or control
//! characters, and a point to list changes since is never in the future or
//! a zero duration (spec FR-032, FR-033, AC-040, AC-041).

mod support;

use orcnotes_core::entry::{self, EntryEdit, NewEntry, Since};
use orcnotes_core::session::Session;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{ErrorCode, fog};
use support::{TestWorkspace, add_entry, start_session};

/// Session s1, holding e1 "Ship it" in `work`/`todo`.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let session = start_session(&mut test, "s1");
    let workspace = test.workspace.clone();
    add_entry(&mut test, &session, "Ship it", "work", "todo");
    (test, workspace, session)
}

/// The error code of adding an entry titled `title` to s1.
fn add_code(title: &str) -> ErrorCode {
    let (mut test, workspace, session) = setup();
    let new = NewEntry {
        title: title.to_owned(),
        workflow: "work".to_owned(),
        status: "todo".to_owned(),
        next_step: Some(crate::support::next_step()),
        ..Default::default()
    };
    test.write_err(|tx| entry::add(tx, &workspace, &session, &new))
        .code
}

mod given_a_session {
    use super::*;

    #[test]
    fn when_an_entry_is_added_with_a_leading_space_then_it_is_refused_as_invalid_input() {
        assert_eq!(add_code(" padded"), ErrorCode::InvalidInput);
    }

    #[test]
    fn when_an_entry_is_added_with_a_trailing_space_then_it_is_refused_as_invalid_input() {
        assert_eq!(add_code("padded "), ErrorCode::InvalidInput);
    }

    #[test]
    fn when_an_entry_is_added_with_a_tab_inside_then_it_is_refused_as_invalid_input() {
        assert_eq!(add_code("one\ttwo"), ErrorCode::InvalidInput);
    }

    #[test]
    fn when_an_entry_is_added_with_a_control_character_then_it_is_refused_as_invalid_input() {
        assert_eq!(add_code("ring\u{7}"), ErrorCode::InvalidInput);
    }

    #[test]
    fn when_an_entry_is_added_with_inner_spaces_then_it_is_added() {
        let (mut test, workspace, session) = setup();
        let new = NewEntry {
            title: "Ship  the CLI".to_owned(),
            workflow: "work".to_owned(),
            status: "todo".to_owned(),
            next_step: Some(crate::support::next_step()),
            ..Default::default()
        };

        let added = test.write(|tx| entry::add(tx, &workspace, &session, &new));

        assert_eq!(added.title, "Ship  the CLI");
    }

    #[test]
    fn when_a_fog_item_is_added_with_a_trailing_space_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| fog::add(tx, &workspace, &session, "Which API? ", None));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}

mod given_an_entry {
    use super::*;

    mod when_it_is_retitled_with_a_leading_space {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, ErrorCode) {
            let (mut test, workspace, session) = setup();
            let edit = EntryEdit {
                title: Some(" Ship it now".to_owned()),
                ..Default::default()
            };
            let error = test.write_err(|tx| entry::edit(tx, &workspace, &session, "e1", &edit));
            (test, workspace, error.code)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().2, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_no_version_is_written() {
            let (mut test, workspace, _) = act();
            assert_eq!(test.read(|tx| entry::get(tx, &workspace, "e1")).version, 1);
        }
    }
}

mod given_a_fog_item {
    use super::*;

    /// f1 "Which API?" at s1's top level.
    fn setup() -> (TestWorkspace, Workspace, Session) {
        let (mut test, workspace, session) = super::setup();
        test.write(|tx| fog::add(tx, &workspace, &session, "Which API?", None));
        (test, workspace, session)
    }

    #[test]
    fn when_it_is_retitled_with_a_line_break_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| fog::edit(tx, &workspace, &session, "Which\nAPI?", "f1"));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_it_holds_a_padded_title_and_is_promoted_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup();
        test.write(|tx| {
            tx.execute("UPDATE fog_items SET title = ' Which API?'", [])?;
            Ok(())
        });

        let error = test.write_err(|tx| {
            fog::promote(
                tx,
                &workspace,
                &session,
                "f1",
                "work",
                "todo",
                &crate::support::next_step(),
            )
        });

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}

mod given_a_point_to_list_changes_since {
    use super::*;

    #[test]
    fn when_it_is_zero_seconds_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            entry::parse_since("0s").unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_it_is_zero_minutes_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            entry::parse_since("0m").unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_it_is_zero_hours_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            entry::parse_since("0h").unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_it_is_zero_days_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            entry::parse_since("00d").unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_it_is_a_time_in_the_future_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            entry::parse_since("2999-01-01T00:00:00Z").unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_it_is_a_time_in_the_past_then_it_is_that_time() {
        assert_eq!(
            entry::parse_since("2026-01-01T00:00:00Z").unwrap(),
            Since::Time("2026-01-01T00:00:00.000Z".to_owned())
        );
    }

    #[test]
    fn when_it_is_a_version_point_then_it_names_that_version() {
        assert_eq!(
            entry::parse_since("e1@1").unwrap(),
            Since::Version {
                entry: "e1".to_owned(),
                version: 1
            }
        );
    }
}
