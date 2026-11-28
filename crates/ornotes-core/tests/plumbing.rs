mod support;

use ornotes_core::ErrorCode;
use ornotes_core::types::{HARNESSES, Reason, validate_harness};
use ornotes_core::version::{self, VersionNote};
use support::{TestWorkspace, add_entry, start_session};

mod given_the_harness_set {
    use super::*;

    #[test]
    fn then_each_harness_in_it_is_accepted() {
        assert!(HARNESSES.iter().all(|name| validate_harness(name).is_ok()));
    }

    #[test]
    fn when_an_unknown_harness_is_checked_then_it_is_refused_as_unknown() {
        assert_eq!(
            validate_harness("claude").unwrap_err().code,
            ErrorCode::HarnessUnknown
        );
    }

    #[test]
    fn when_an_unknown_harness_is_checked_then_the_refusal_lists_the_set() {
        let error = validate_harness("claude").unwrap_err();
        assert_eq!(
            error.details.unwrap()["harnesses"],
            serde_json::json!(HARNESSES)
        );
    }
}

mod given_a_reason {
    use super::*;

    #[test]
    fn when_it_is_blank_then_it_is_refused_as_invalid_input() {
        assert_eq!(
            Reason::new("  \n", "reason").unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn when_it_has_text_then_it_is_kept_as_given() {
        assert_eq!(
            Reason::new(" not needed ", "reason").unwrap().as_str(),
            " not needed "
        );
    }
}

mod given_an_entry {
    use super::*;

    fn setup() -> (TestWorkspace, ornotes_core::session::Session, i64) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let entry = add_entry(&mut test, &session, "Ship it", "work", Some("todo"));
        (test, session, entry.row)
    }

    mod when_a_version_is_written_with_a_reason_and_no_other_change {
        use super::*;

        fn act() -> (TestWorkspace, Option<i64>, i64) {
            let (mut test, session, row) = setup();
            let written = test.write(|tx| {
                version::write_version_with(
                    tx,
                    row,
                    session.id,
                    VersionNote {
                        reason: Some("still going"),
                        also_changed: &["touched"],
                    },
                )
            });
            (test, written, row)
        }

        #[test]
        fn then_a_new_version_is_written() {
            let (_, written, _) = act();
            assert_eq!(written, Some(2));
        }

        #[test]
        fn then_the_version_keeps_the_reason() {
            let (test, _, row) = act();
            let reason: Option<String> = test
                .test
                .store
                .connection()
                .query_row(
                    "SELECT reason FROM entry_versions WHERE entry_id = ?1 AND version = 2",
                    [row],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(reason.as_deref(), Some("still going"));
        }

        #[test]
        fn then_the_version_reports_the_extra_field_as_changed() {
            let (test, _, row) = act();
            let changed: String = test
                .test
                .store
                .connection()
                .query_row(
                    "SELECT changed FROM entry_versions WHERE entry_id = ?1 AND version = 2",
                    [row],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(changed.contains("\"touched\""), "{changed}");
        }
    }

    mod when_its_human_note_changes {
        use super::*;

        fn act() -> (TestWorkspace, i64) {
            let (mut test, session, row) = setup();
            test.write(|tx| {
                tx.execute(
                    "UPDATE entries SET human_note = 'Read me' WHERE id = ?1",
                    [row],
                )?;
                version::write_version(tx, row, session.id)
            });
            (test, row)
        }

        #[test]
        fn then_the_version_reports_the_human_note_as_changed() {
            let (test, row) = act();
            let changed: String = test
                .test
                .store
                .connection()
                .query_row(
                    "SELECT changed FROM entry_versions WHERE entry_id = ?1 AND version = 2",
                    [row],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(changed.contains("\"human_note\""), "{changed}");
        }

        #[test]
        fn then_the_version_keeps_the_note_outside_its_snapshot() {
            let (test, row) = act();
            let (note, snapshot): (Option<String>, String) = test
                .test
                .store
                .connection()
                .query_row(
                    "SELECT human_note, snapshot FROM entry_versions
                      WHERE entry_id = ?1 AND version = 2",
                    [row],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(
                (note.as_deref(), snapshot.contains("Read me")),
                (Some("Read me"), false)
            );
        }
    }

    #[test]
    fn when_a_version_is_written_with_nothing_changed_then_none_is_written() {
        let (mut test, session, row) = setup();
        let written = test.write(|tx| version::write_version(tx, row, session.id));
        assert_eq!(written, None);
    }
}
