mod support;

use ornotes_core::ErrorCode;
use ornotes_core::session::{self, SessionState};
use ornotes_core::workspace::Workspace;
use support::TestWorkspace;

mod given_a_workspace {
    use super::*;

    mod when_a_session_starts {
        use super::*;

        fn act() -> session::Session {
            let mut test = TestWorkspace::new();
            let workspace = test.workspace.clone();
            test.write(|tx| session::start(tx, &workspace, "s1", "claude-code"))
        }

        #[test]
        fn then_it_records_its_harness() {
            assert_eq!(act().harness, "claude-code");
        }

        #[test]
        fn then_it_is_open() {
            assert_eq!(act().state, SessionState::Open);
        }
    }

    mod when_a_session_starts_with_a_harness_outside_the_set {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, ornotes_core::Error) {
            let mut test = TestWorkspace::new();
            let workspace = test.workspace.clone();
            let error = test.write_err(|tx| session::start(tx, &workspace, "s1", "claude"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_an_unknown_harness() {
            let (_, _, error) = act();
            assert_eq!(error.code, ErrorCode::HarnessUnknown);
        }

        #[test]
        fn then_the_refusal_lists_the_harness_set() {
            let (_, _, error) = act();
            assert!(
                ["claude-code", "codex", "t3-code"]
                    .iter()
                    .all(|harness| error.message.contains(harness)),
                "{}",
                error.message
            );
        }

        #[test]
        fn then_no_session_is_started() {
            let (mut test, workspace, _) = act();
            let sessions = test.read(|tx| session::list(tx, &workspace, true));
            assert!(sessions.is_empty());
        }
    }
}

mod given_a_started_session {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace) {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        test.write(|tx| session::start(tx, &workspace, "s1", "claude-code"));
        (test, workspace)
    }

    #[test]
    fn when_another_session_starts_with_its_name_then_it_is_refused() {
        let (mut test, workspace) = setup();

        let error = test.write_err(|tx| session::start(tx, &workspace, "S1", "codex"));

        assert_eq!(error.code, ErrorCode::SessionExists);
    }

    #[test]
    fn when_resumed_in_another_harness_then_it_records_that_harness() {
        let (mut test, workspace) = setup();

        let (resumed, _) = test.write(|tx| session::resume(tx, &workspace, "s1", Some("codex")));

        assert_eq!(resumed.harness, "codex");
    }

    #[test]
    fn when_resumed_with_a_harness_outside_the_set_then_it_is_refused_as_an_unknown_harness() {
        let (mut test, workspace) = setup();

        let error = test.write_err(|tx| session::resume(tx, &workspace, "s1", Some("claude")));

        assert_eq!(error.code, ErrorCode::HarnessUnknown);
    }

    #[test]
    fn when_two_writes_are_recorded_then_its_write_count_is_two() {
        let (mut test, workspace) = setup();

        let count = test.write(|tx| {
            let session = session::acting(tx, &workspace, "s1")?;
            session::record_write(tx, session.id)?;
            session::record_write(tx, session.id)
        });

        assert_eq!(count, 2);
    }

    #[test]
    fn when_deleted_while_open_then_it_is_refused() {
        let (mut test, workspace) = setup();

        let error = test.write_err(|tx| {
            session::delete(tx, &workspace, "s1", &support::reason_of("tidying up"))
        });

        assert_eq!(error.code, ErrorCode::SessionOpen);
    }
}

mod given_a_session_whose_stored_harness_is_outside_the_set {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace) {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        test.write(|tx| session::start(tx, &workspace, "s1", "claude-code"));
        test.write(|tx| {
            tx.execute(
                "UPDATE sessions SET harness = 'claude' WHERE name = 's1'",
                [],
            )?;
            Ok(())
        });
        (test, workspace)
    }

    mod when_resumed_without_a_harness {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, ornotes_core::Error) {
            let (mut test, workspace) = setup();
            let error = test.write_err(|tx| session::resume(tx, &workspace, "s1", None));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_an_unknown_harness() {
            let (_, _, error) = act();
            assert_eq!(error.code, ErrorCode::HarnessUnknown);
        }

        #[test]
        fn then_the_refusal_says_to_pass_a_harness() {
            let (_, _, error) = act();
            assert!(error.message.contains("--harness"), "{}", error.message);
        }

        #[test]
        fn then_its_harness_is_unchanged() {
            let (mut test, workspace, _) = act();
            let found = test.read(|tx| session::find(tx, &workspace, "s1"));
            assert_eq!(found.harness, "claude");
        }
    }

    #[test]
    fn when_resumed_with_a_harness_from_the_set_then_it_records_that_harness() {
        let (mut test, workspace) = setup();

        let (resumed, _) = test.write(|tx| session::resume(tx, &workspace, "s1", Some("t3-code")));

        assert_eq!(resumed.harness, "t3-code");
    }
}

mod given_a_closed_session {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace) {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        test.write(|tx| session::start(tx, &workspace, "s1", "claude-code"));
        test.write(|tx| session::start(tx, &workspace, "s2", "claude-code"));
        test.write(|tx| {
            tx.execute(
                "UPDATE sessions SET closed_at = 'then' WHERE name = 's1'",
                [],
            )?;
            Ok(())
        });
        (test, workspace)
    }

    #[test]
    fn when_listed_then_it_is_left_out() {
        let (mut test, workspace) = setup();

        let names = test.read(|tx| session::list(tx, &workspace, false)).names();

        assert!(!names.contains(&"s1".to_owned()));
    }

    #[test]
    fn when_listed_with_closed_sessions_then_it_is_included() {
        let (mut test, workspace) = setup();

        let names = test.read(|tx| session::list(tx, &workspace, true)).names();

        assert!(names.contains(&"s1".to_owned()));
    }

    #[test]
    fn when_resumed_then_it_is_refused_as_closed() {
        let (mut test, workspace) = setup();

        let error = test.write_err(|tx| session::resume(tx, &workspace, "s1", None));

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_a_write_acts_in_it_then_it_is_refused_as_closed() {
        let (mut test, workspace) = setup();

        let error = test.write_err(|tx| session::acting(tx, &workspace, "s1"));

        assert_eq!(error.code, ErrorCode::SessionClosed);
    }

    #[test]
    fn when_reopened_then_it_is_open() {
        let (mut test, workspace) = setup();

        let reopened = test
            .write(|tx| session::reopen(tx, &workspace, "s1", &support::reason_of("tidying up")));

        assert_eq!(reopened.state, SessionState::Open);
    }

    mod when_deleted {
        use super::*;

        fn act() -> (TestWorkspace, Workspace) {
            let (mut test, workspace) = setup();
            test.write(|tx| {
                session::delete(tx, &workspace, "s1", &support::reason_of("tidying up"))
            });
            (test, workspace)
        }

        #[test]
        fn then_it_is_left_out_of_every_list() {
            let (mut test, workspace) = act();
            let names = test.read(|tx| session::list(tx, &workspace, true)).names();
            assert!(!names.contains(&"s1".to_owned()));
        }

        #[test]
        fn then_restoring_it_brings_it_back_closed() {
            let (mut test, workspace) = act();
            let restored = test.write(|tx| {
                session::restore(tx, &workspace, "s1", &support::reason_of("tidying up"))
            });
            assert_eq!(restored.state, SessionState::Closed);
        }

        #[test]
        fn then_its_name_can_be_started_again() {
            let (mut test, workspace) = act();
            let started = test.write(|tx| session::start(tx, &workspace, "s1", "codex"));
            assert_eq!(started.state, SessionState::Open);
        }
    }
}

trait Names {
    fn names(self) -> Vec<String>;
}

impl Names for Vec<session::Session> {
    fn names(self) -> Vec<String> {
        self.into_iter().map(|session| session.name).collect()
    }
}
