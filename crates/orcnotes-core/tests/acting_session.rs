mod support;

use orcnotes_core::entry::{self, EntryEdit, NewEntry};
use orcnotes_core::link::{self, LinkKind};
use orcnotes_core::session::Session;
use orcnotes_core::types::Reason;
use orcnotes_core::workspace::Workspace;
use orcnotes_core::{Error, ErrorCode, Result, fog};
use rusqlite::Transaction;
use support::{TestWorkspace, mark_deleted, reason_of, start_session};

/// Sessions a, b, and c. Session a owns e1 (blocked by e2), e2, and the
/// deleted e3; f1 is attached to e1 and f2 sits at a's top level. Session b
/// owns e4.
struct Scenario {
    test: TestWorkspace,
    workspace: Workspace,
    a: Session,
    b: Session,
}

fn setup() -> Scenario {
    let mut test = TestWorkspace::new();
    let a = start_session(&mut test, "a");
    let b = start_session(&mut test, "b");
    start_session(&mut test, "c");
    let workspace = test.workspace.clone();
    let todo = |title: &str| NewEntry {
        title: title.into(),
        workflow: "work".into(),
        status: "todo".into(),
        next_step: Some(crate::support::next_step()),
        ..Default::default()
    };
    test.write(|tx| entry::add(tx, &workspace, &a, &todo("one")));
    test.write(|tx| entry::add(tx, &workspace, &a, &todo("two")));
    test.write(|tx| entry::add(tx, &workspace, &a, &todo("three")));
    test.write(|tx| entry::add(tx, &workspace, &b, &todo("four")));
    test.write(|tx| link::link(tx, &workspace, &a, "e1", LinkKind::BlockedBy, "e2"));
    // e3 is deleted while unfinished, as data written before deletion was
    // guarded may hold it.
    mark_deleted(&mut test, 3);
    test.write(|tx| fog::add(tx, &workspace, &a, "attached", Some("e1")));
    test.write(|tx| fog::add(tx, &workspace, &a, "top level", None));
    Scenario {
        test,
        workspace,
        a,
        b,
    }
}

/// Runs a write as session b that must fail, returning the scenario after it
/// and the error.
fn refused_for_b(
    write: impl FnOnce(&Transaction<'_>, &Workspace, &Session) -> Result<()>,
) -> (Scenario, Error) {
    let mut scenario = setup();
    let workspace = scenario.workspace.clone();
    let b = scenario.b.clone();
    let error = scenario.test.write_err(|tx| write(tx, &workspace, &b));
    (scenario, error)
}

fn version(scenario: &mut Scenario, id: &str) -> i64 {
    let workspace = scenario.workspace.clone();
    scenario
        .test
        .read(|tx| entry::get(tx, &workspace, id))
        .version
}

fn fog_item(scenario: &mut Scenario, id: &str) -> fog::FogItem {
    let workspace = scenario.workspace.clone();
    scenario.test.read(|tx| fog::get(tx, &workspace, id))
}

fn reason() -> Reason {
    Reason::new("taking over", "reason").unwrap()
}

/// Asserts the refusal is `NOT_IN_ACTING_SESSION` naming session a.
fn assert_names_a(error: &Error) {
    assert_eq!(
        (
            error.code,
            error.details.clone().unwrap()["session"].clone()
        ),
        (ErrorCode::NotInActingSession, "a".into())
    );
    assert!(error.message.contains("'a'"), "{}", error.message);
}

mod given_an_entry_of_session_a {
    use super::*;

    mod when_session_b_edits_it {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                let edit = EntryEdit {
                    title: Some("taken".into()),
                    ..Default::default()
                };
                entry::edit(tx, workspace, b, "e1", &edit).map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_no_version_is_written() {
            assert_eq!(version(&mut act().0, "e1"), 2);
        }
    }

    mod when_session_b_moves_its_status {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                crate::support::set_status(tx, workspace, b, "e1", "doing").map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_no_version_is_written() {
            assert_eq!(version(&mut act().0, "e1"), 2);
        }
    }

    mod when_session_b_moves_it_to_another_workflow {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                crate::support::set_workflow(tx, workspace, b, "e1", "check", "todo").map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_no_version_is_written() {
            assert_eq!(version(&mut act().0, "e1"), 2);
        }
    }

    mod when_session_b_deletes_it {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                entry::delete(tx, workspace, b, "e2", &reason_of("not needed")).map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_no_version_is_written() {
            assert_eq!(version(&mut act().0, "e2"), 1);
        }
    }

    mod when_session_b_restores_its_deleted_entry {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                entry::restore(tx, workspace, b, "e3", &reason_of("still needed")).map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_no_version_is_written() {
            // e3 has only its first version: it was marked deleted directly.
            assert_eq!(version(&mut act().0, "e3"), 1);
        }
    }

    mod when_session_b_links_it {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                link::link(tx, workspace, b, "e1", LinkKind::RelatedTo, "e4").map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_no_version_is_written_for_either_entry() {
            let (mut scenario, _) = act();
            assert_eq!(
                (version(&mut scenario, "e1"), version(&mut scenario, "e4")),
                (2, 1)
            );
        }
    }

    mod when_session_b_sets_its_human_note {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                let note = support::human_note("Read me");
                entry::set_human_note(tx, workspace, b, "e1", &note).map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_no_version_is_written() {
            assert_eq!(version(&mut act().0, "e1"), 2);
        }
    }

    mod when_session_b_replaces_its_parent {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                link::replace_parent(tx, workspace, b, "e1", "e4", &reason_of("not ours")).map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_no_version_is_written() {
            assert_eq!(version(&mut act().0, "e1"), 2);
        }
    }

    mod when_session_b_unlinks_it {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                link::unlink(
                    tx,
                    workspace,
                    b,
                    "e1",
                    LinkKind::BlockedBy,
                    Some("e2"),
                    &reason_of("not ours"),
                )
                .map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_no_version_is_written() {
            assert_eq!(version(&mut act().0, "e1"), 2);
        }
    }

    mod when_session_b_attaches_fog_to_it {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                fog::add(tx, workspace, b, "mine?", Some("e1")).map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_no_fog_item_is_added() {
            let (mut scenario, _) = act();
            let workspace = scenario.workspace.clone();
            let listed = scenario
                .test
                .read(|tx| fog::list(tx, &workspace, None, Some("e1")));
            assert_eq!(listed.len(), 1);
        }
    }

    mod when_session_b_moves_it_to_session_c {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                entry::move_to_session(tx, workspace, b, "e1", "c", &reason()).map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_it_stays_in_session_a_with_no_new_version() {
            let (mut scenario, _) = act();
            let workspace = scenario.workspace.clone();
            let found = scenario.test.read(|tx| entry::get(tx, &workspace, "e1"));
            assert_eq!((found.session.as_str(), found.version), ("a", 2));
        }
    }

    mod when_session_b_takes_it_over {
        use super::*;

        fn act() -> Scenario {
            let mut scenario = setup();
            let workspace = scenario.workspace.clone();
            let b = scenario.b.clone();
            scenario
                .test
                .write(|tx| entry::move_to_session(tx, &workspace, &b, "e1", "b", &reason()));
            scenario
        }

        #[test]
        fn then_it_belongs_to_session_b() {
            let mut scenario = act();
            let workspace = scenario.workspace.clone();
            let found = scenario.test.read(|tx| entry::get(tx, &workspace, "e1"));
            assert_eq!(found.session, "b");
        }

        #[test]
        fn then_its_fog_moves_with_it() {
            assert_eq!(fog_item(&mut act(), "f1").session, "b");
        }

        #[test]
        fn then_its_new_version_keeps_the_reason() {
            let mut scenario = act();
            let reason: Option<String> = scenario.test.read(|tx| {
                Ok(tx.query_row(
                    "SELECT v.reason FROM entry_versions v JOIN entries e ON e.id = v.entry_id
                      WHERE e.number = 1 ORDER BY v.version DESC LIMIT 1",
                    [],
                    |row| row.get(0),
                )?)
            });
            assert_eq!(reason.as_deref(), Some("taking over"));
        }
    }

    #[test]
    fn when_session_a_moves_it_to_session_c_then_it_belongs_to_session_c() {
        let mut scenario = setup();
        let workspace = scenario.workspace.clone();
        let a = scenario.a.clone();

        let moved = scenario
            .test
            .write(|tx| entry::move_to_session(tx, &workspace, &a, "e1", "c", &reason()));

        assert_eq!(moved.session, "c");
    }
}

mod given_a_fog_item_of_session_a {
    use super::*;

    mod when_session_b_retitles_it {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| fog::edit(tx, workspace, b, "taken", "f2").map(drop))
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_its_title_is_unchanged() {
            assert_eq!(fog_item(&mut act().0, "f2").title, "top level");
        }
    }

    mod when_session_b_moves_it_to_itself {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                fog::move_to(tx, workspace, b, "f2", "b", None, &reason_of("not ours")).map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_it_stays_in_session_a() {
            assert_eq!(fog_item(&mut act().0, "f2").session, "a");
        }
    }

    mod when_session_b_promotes_it {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                fog::promote(
                    tx,
                    workspace,
                    b,
                    "f2",
                    "work",
                    "todo",
                    &crate::support::next_step(),
                )
                .map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_the_fog_item_remains() {
            assert_eq!(fog_item(&mut act().0, "f2").id, "f2");
        }

        #[test]
        fn then_no_entry_is_added() {
            let (mut scenario, _) = act();
            let workspace = scenario.workspace.clone();
            let error = scenario
                .test
                .test
                .store
                .read(|tx| entry::get(tx, &workspace, "e5"))
                .unwrap_err();
            assert_eq!(error.code, ErrorCode::EntryNotFound);
        }
    }

    mod when_session_b_dismisses_it {
        use super::*;

        fn act() -> (Scenario, Error) {
            refused_for_b(|tx, workspace, b| {
                fog::dismiss(tx, workspace, b, "f2", &reason_of("not ours")).map(drop)
            })
        }

        #[test]
        fn then_it_is_refused_naming_session_a() {
            assert_names_a(&act().1);
        }

        #[test]
        fn then_the_fog_item_stays_open() {
            assert_eq!(fog_item(&mut act().0, "f2").resolution, None);
        }
    }
}
