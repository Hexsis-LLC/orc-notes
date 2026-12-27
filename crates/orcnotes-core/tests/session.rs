mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::session::{self, SessionState};
use orcnotes_core::workspace::Workspace;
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

        fn act() -> (TestWorkspace, Workspace, orcnotes_core::Error) {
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
                [
                    "claude-code",
                    "codex",
                    "antigravity",
                    "grok-build",
                    "t3-code"
                ]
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
            session::delete(
                tx,
                &workspace,
                "s1",
                &support::reason_of("tidying up"),
                Some(&support::words("Yes, delete it.")),
            )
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

        fn act() -> (TestWorkspace, Workspace, orcnotes_core::Error) {
            let (mut test, workspace) = setup();
            let error = test.write_err(|tx| session::resume(tx, &workspace, "s1", None));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_needing_a_harness() {
            let (_, _, error) = act();
            assert_eq!(error.code, ErrorCode::HarnessRequired);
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

        #[test]
        fn then_its_advice_doesnt_resume_with_the_recorded_harness() {
            let (_, _, error) = act();
            assert!(
                !error.message.contains("--harness claude`"),
                "{}",
                error.message
            );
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
                session::delete(
                    tx,
                    &workspace,
                    "s1",
                    &support::reason_of("tidying up"),
                    Some(&support::words("Yes, delete it.")),
                )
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
                session::restore(
                    tx,
                    &workspace,
                    "s1",
                    None,
                    &support::reason_of("tidying up"),
                )
            });
            assert_eq!(restored.state, SessionState::Closed);
        }

        #[test]
        fn then_restoring_it_by_its_deletion_time_brings_it_back() {
            let (mut test, workspace) = act();
            let deleted_at: String = test.read(|tx| {
                Ok(tx.query_row(
                    "SELECT deleted_at FROM sessions WHERE name = 's1'",
                    [],
                    |row| row.get(0),
                )?)
            });
            let restored = test.write(|tx| {
                session::restore(
                    tx,
                    &workspace,
                    "s1",
                    Some(&deleted_at),
                    &support::reason_of("tidying up"),
                )
            });
            assert_eq!(restored.state, SessionState::Closed);
        }
    }

    mod when_deleted_and_a_session_starts_with_its_name_in_another_case {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, orcnotes_core::Error) {
            let (mut test, workspace) = setup();
            test.write(|tx| {
                session::delete(
                    tx,
                    &workspace,
                    "s1",
                    &support::reason_of("tidying up"),
                    Some(&support::words("Yes, delete it.")),
                )
            });
            let error = test.write_err(|tx| session::start(tx, &workspace, "S1", "codex"));
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_existing() {
            let (_, _, error) = act();
            assert_eq!(error.code, ErrorCode::SessionExists);
        }

        #[test]
        fn then_the_refusal_names_the_deleted_session() {
            let (_, _, error) = act();
            assert!(error.message.contains("'s1'"), "{}", error.message);
        }

        #[test]
        fn then_the_refusal_says_to_restore_it_or_pick_another_name() {
            let (_, _, error) = act();
            assert!(
                error
                    .message
                    .contains("orcnotes session restore s1 --reason <text>")
                    && error.message.contains("another name"),
                "{}",
                error.message
            );
        }

        #[test]
        fn then_restoring_it_as_the_refusal_says_brings_it_back() {
            let (mut test, workspace, _) = act();
            let restored = test.write(|tx| {
                session::restore(tx, &workspace, "s1", None, &support::reason_of("back"))
            });
            assert_eq!(restored.name, "s1");
        }

        #[test]
        fn then_another_name_can_be_started() {
            let (mut test, workspace, _) = act();
            let started = test.write(|tx| session::start(tx, &workspace, "s3", "codex"));
            assert_eq!(started.state, SessionState::Open);
        }
    }
}

/// Two deleted sessions named `a1`, which only a database from before
/// `session start` refused a deleted session's name can hold: the older,
/// deleted at [`OLDER`], and the newer, deleted at [`NEWER`].
mod given_two_deleted_sessions_of_one_name {
    use super::*;

    const OLDER: &str = "2026-01-01T00:00:00.000Z";
    const NEWER: &str = "2026-02-01T00:00:00.000Z";

    /// The workspace, and the row IDs of the older and the newer session.
    fn setup() -> (TestWorkspace, Workspace, i64, i64) {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        let older = test.write(|tx| session::start(tx, &workspace, "a1", "claude-code"));
        test.write(|tx| {
            tx.execute(
                "UPDATE sessions SET closed_at = ?1, deleted_at = ?1 WHERE name = 'a1'",
                [OLDER],
            )?;
            Ok(())
        });
        let newer = test.write(|tx| session::start(tx, &workspace, "b1", "claude-code"));
        test.write(|tx| {
            tx.execute(
                "UPDATE sessions SET name = 'a1', closed_at = ?1, deleted_at = ?1 WHERE name = 'b1'",
                [NEWER],
            )?;
            Ok(())
        });
        (test, workspace, older.id, newer.id)
    }

    mod when_restored_without_a_deletion_time {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, orcnotes_core::Error) {
            let (mut test, workspace, _, _) = setup();
            let error = test.write_err(|tx| {
                session::restore(tx, &workspace, "a1", None, &support::reason_of("back"))
            });
            (test, workspace, error)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            let (_, _, error) = act();
            assert_eq!(error.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_details_list_both_deletion_times() {
            let (_, _, error) = act();
            let times = deletion_times(&error);
            assert!(
                times.contains(&OLDER.to_owned()) && times.contains(&NEWER.to_owned()),
                "{times:?}"
            );
        }

        #[test]
        fn then_the_refusal_says_to_pass_deleted_at() {
            let (_, _, error) = act();
            assert!(error.message.contains("--deleted-at"), "{}", error.message);
        }

        #[test]
        fn then_neither_is_restored() {
            let (mut test, workspace, _) = act();
            let sessions = test.read(|tx| session::list(tx, &workspace, true));
            assert!(sessions.is_empty());
        }
    }

    /// Both renamed to a name a shell needs quoted.
    fn setup_named_with_a_space() -> (TestWorkspace, Workspace) {
        let (mut test, workspace, _, _) = setup();
        rename(&mut test, "a1", "Release 0.9");
        (test, workspace)
    }

    #[test]
    fn when_their_name_has_a_space_then_a_refused_restore_quotes_it_in_its_command() {
        let (mut test, workspace) = setup_named_with_a_space();

        let error = test.write_err(|tx| {
            let why = support::reason_of("back");
            session::restore(tx, &workspace, "Release 0.9", None, &why)
        });

        assert!(
            error
                .message
                .contains("`orcnotes session restore 'Release 0.9' --deleted-at <time>"),
            "{}",
            error.message
        );
    }

    #[test]
    fn when_their_name_has_a_space_then_a_refused_start_quotes_it_in_each_command() {
        let (mut test, workspace) = setup_named_with_a_space();

        let error =
            test.write_err(|tx| session::start(tx, &workspace, "Release 0.9", "claude-code"));

        assert!(
            [OLDER, NEWER]
                .iter()
                .all(|time| error.message.contains(&format!(
                    "`orcnotes session restore 'Release 0.9' --deleted-at {time} "
                ))),
            "{}",
            error.message
        );
    }

    #[test]
    fn when_restored_with_the_older_deletion_time_then_the_older_is_restored() {
        let (mut test, workspace, older, _) = setup();

        let restored = test.write(|tx| {
            session::restore(
                tx,
                &workspace,
                "a1",
                Some(OLDER),
                &support::reason_of("back"),
            )
        });

        assert_eq!(restored.id, older);
    }

    mod when_restored_with_a_deletion_time_that_matches_neither {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let (mut test, workspace, _, _) = setup();
            test.write_err(|tx| {
                session::restore(
                    tx,
                    &workspace,
                    "a1",
                    Some("2026-03-01T00:00:00.000Z"),
                    &support::reason_of("back"),
                )
            })
        }

        #[test]
        fn then_it_is_refused_as_not_found() {
            assert_eq!(act().code, ErrorCode::SessionNotFound);
        }

        #[test]
        fn then_the_details_list_both_deletion_times() {
            let times = deletion_times(&act());
            assert!(
                times.contains(&OLDER.to_owned()) && times.contains(&NEWER.to_owned()),
                "{times:?}"
            );
        }
    }

    mod when_the_older_is_restored_and_then_the_newer {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, i64, orcnotes_core::Error) {
            let (mut test, workspace, _, newer) = setup();
            test.write(|tx| {
                session::restore(
                    tx,
                    &workspace,
                    "a1",
                    Some(OLDER),
                    &support::reason_of("back"),
                )
            });
            let error = test.write_err(|tx| {
                session::restore(
                    tx,
                    &workspace,
                    "a1",
                    Some(NEWER),
                    &support::reason_of("back"),
                )
            });
            (test, workspace, newer, error)
        }

        #[test]
        fn then_the_newer_is_refused_as_existing() {
            let (_, _, _, error) = act();
            assert_eq!(error.code, ErrorCode::SessionExists);
        }

        #[test]
        fn then_the_refusal_says_to_delete_the_restored_one_then_restore_by_deletion_time() {
            let (_, _, _, error) = act();
            assert!(
                error.message.contains(
                    "orcnotes session delete a1 --user-said \"<their words>\" --reason <text>"
                ) && error.message.contains(&format!(
                    "orcnotes session restore a1 --deleted-at {NEWER} --reason <text>"
                )),
                "{}",
                error.message
            );
        }

        #[test]
        fn then_deleting_the_restored_one_lets_the_newer_be_restored() {
            let (mut test, workspace, newer, _) = act();
            test.write(|tx| {
                session::delete(
                    tx,
                    &workspace,
                    "a1",
                    &support::reason_of("swap"),
                    Some(&support::words("Yes, delete it.")),
                )
            });
            let restored = test.write(|tx| {
                session::restore(
                    tx,
                    &workspace,
                    "a1",
                    Some(NEWER),
                    &support::reason_of("back"),
                )
            });
            assert_eq!(restored.id, newer);
        }
    }
}

/// A deleted session `a1` whose name an open session also holds, which only
/// a database from before `session start` refused a deleted session's name
/// can hold.
mod given_an_open_session_holding_a_deleted_sessions_name {
    use super::*;

    const DELETED_AT: &str = "2026-01-01T00:00:00.000Z";

    /// The workspace and the deleted session's row ID.
    fn setup() -> (TestWorkspace, Workspace, i64) {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        let deleted = test.write(|tx| session::start(tx, &workspace, "a1", "claude-code"));
        test.write(|tx| {
            tx.execute(
                "UPDATE sessions SET closed_at = ?1, deleted_at = ?1 WHERE name = 'a1'",
                [DELETED_AT],
            )?;
            Ok(())
        });
        test.write(|tx| session::start(tx, &workspace, "b1", "claude-code"));
        test.write(|tx| {
            tx.execute("UPDATE sessions SET name = 'a1' WHERE name = 'b1'", [])?;
            Ok(())
        });
        (test, workspace, deleted.id)
    }

    #[test]
    fn when_their_name_has_a_space_then_a_refused_restore_quotes_it_in_each_command() {
        let (mut test, workspace, _) = setup();
        rename(&mut test, "a1", "Release 0.9");

        let error = test.write_err(|tx| {
            let why = support::reason_of("back");
            session::restore(tx, &workspace, "Release 0.9", None, &why)
        });

        assert!(
            ["close", "delete", "restore"].iter().all(|command| error
                .message
                .contains(&format!("`orcnotes session {command} 'Release 0.9'"))),
            "{}",
            error.message
        );
    }

    mod when_the_deleted_one_is_restored {
        use super::*;

        fn act() -> (TestWorkspace, Workspace, i64, orcnotes_core::Error) {
            let (mut test, workspace, deleted) = setup();
            let error = test.write_err(|tx| {
                session::restore(tx, &workspace, "a1", None, &support::reason_of("back"))
            });
            (test, workspace, deleted, error)
        }

        #[test]
        fn then_it_is_refused_as_existing() {
            let (_, _, _, error) = act();
            assert_eq!(error.code, ErrorCode::SessionExists);
        }

        #[test]
        fn then_the_refusal_says_to_close_and_delete_the_open_one_then_restore_by_deletion_time() {
            let (_, _, _, error) = act();
            assert!(
                error.message.contains("orcnotes session close a1")
                    && error.message.contains(
                        "orcnotes session delete a1 --user-said \"<their words>\" --reason <text>"
                    )
                    && error.message.contains(&format!(
                        "orcnotes session restore a1 --deleted-at {DELETED_AT} --reason <text>"
                    )),
                "{}",
                error.message
            );
        }

        #[test]
        fn then_following_the_refusal_restores_the_deleted_one() {
            let (mut test, workspace, deleted, _) = act();
            support::ack_all(&mut test, "a1");
            support::close_session(&mut test, "a1").unwrap();
            test.write(|tx| {
                session::delete(
                    tx,
                    &workspace,
                    "a1",
                    &support::reason_of("swap"),
                    Some(&support::words("Yes, delete it.")),
                )
            });
            let restored = test.write(|tx| {
                session::restore(
                    tx,
                    &workspace,
                    "a1",
                    Some(DELETED_AT),
                    &support::reason_of("back"),
                )
            });
            assert_eq!(restored.id, deleted);
        }
    }
}

/// Renames every session named `from`, deleted ones included, to `to`.
fn rename(test: &mut TestWorkspace, from: &str, to: &str) {
    test.write(|tx| {
        tx.execute("UPDATE sessions SET name = ?2 WHERE name = ?1", [from, to])?;
        Ok(())
    });
}

trait Names {
    fn names(self) -> Vec<String>;
}

impl Names for Vec<session::Session> {
    fn names(self) -> Vec<String> {
        self.into_iter().map(|session| session.name).collect()
    }
}

/// The deletion times a refused restore lists in `details.deleted`.
fn deletion_times(error: &orcnotes_core::Error) -> Vec<String> {
    error.details.as_ref().unwrap()["deleted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|deleted| deleted["deleted_at"].as_str().unwrap().to_owned())
        .collect()
}
