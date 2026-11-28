mod support;

use ornotes_core::entry::{self, NewEntry};
use ornotes_core::session::Session;
use ornotes_core::workspace::Workspace;
use ornotes_core::{ErrorCode, fog, session_work};
use support::{TestWorkspace, start_session};

/// Session s1, closed, holding done entries e1 (with done child e2) and a
/// deleted, unfinished e3; session s2 open and acting.
fn setup() -> (TestWorkspace, Workspace, Session) {
    let mut test = TestWorkspace::new();
    let s1 = start_session(&mut test, "s1");
    let s2 = start_session(&mut test, "s2");
    let workspace = test.workspace.clone();
    let done = |title: &str, parent: Option<&str>| NewEntry {
        title: title.into(),
        workflow: "work".into(),
        status: Some("done".into()),
        parent: parent.map(str::to_owned),
        ..Default::default()
    };
    test.write(|tx| entry::add(tx, &workspace, &s1, &done("parent", None)));
    test.write(|tx| entry::add(tx, &workspace, &s1, &done("child", Some("e1"))));
    let unfinished = NewEntry {
        title: "deleted".into(),
        workflow: "work".into(),
        ..Default::default()
    };
    test.write(|tx| entry::add(tx, &workspace, &s1, &unfinished));
    test.write(|tx| entry::delete(tx, &workspace, &s1, "e3"));
    test.write(|tx| session_work::close(tx, &workspace, "s1"));
    (test, workspace, s2)
}

mod given_a_closed_session_holding_done_entries {
    use super::*;

    mod when_one_of_its_entries_moves_back_to_doing {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, ornotes_core::Error) {
            let (mut test, workspace, s2) = setup();
            let error = test.write_err(|tx| entry::set_status(tx, &workspace, &s2, "e1", "doing"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_closed() {
            let (_, _, error) = act();
            assert_eq!(error.code, ErrorCode::SessionClosed);
        }

        #[test]
        fn then_the_entry_stays_done() {
            let (mut test, workspace, _) = act();
            let e1 = test.read(|tx| entry::get(tx, &workspace, "e1"));
            assert_eq!((e1.status.as_str(), e1.version), ("done", 1));
        }
    }

    #[test]
    fn when_one_of_its_entries_moves_to_dropped_then_it_is_allowed() {
        let (mut test, workspace, s2) = setup();

        let moved = test.write(|tx| entry::set_status(tx, &workspace, &s2, "e1", "dropped"));

        assert_eq!(moved.status, "dropped");
    }

    #[test]
    fn when_one_of_its_entries_moves_to_another_workflows_unfinished_status_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let error =
            test.write_err(|tx| entry::set_workflow(tx, &workspace, &s2, "e1", "check", "todo"));

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_its_deleted_unfinished_entry_is_restored_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let error = test.write_err(|tx| entry::restore(tx, &workspace, &s2, "e3"));

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_fog_is_added_to_one_of_its_entries_then_it_is_refused() {
        let (mut test, workspace, s2) = setup();

        let error = test.write_err(|tx| fog::add(tx, &workspace, &s2, "unknown", Some("e1")));

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }
}
