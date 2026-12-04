//! Renaming a workspace in the core: the rename and its history, its
//! refusals, former names answered with a pointer and kept reserved, and
//! the ownership check the CLI makes before it (workspace-rename FR-001 to
//! FR-009, AC-002 to AC-005, NFR-002, NFR-003).

mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::detect::Locator;
use orcnotes_core::session::Session;
use orcnotes_core::sync::identity;
use orcnotes_core::workspace::{self, InitSource, Workspace};
use support::{TestWorkspace, reason, start_session};

fn rename(test: &mut TestWorkspace, session: &Session, to: &str) -> workspace::Rename {
    let current = current(test);
    test.write(|tx| workspace::rename(tx, &current, session, to, &reason("A clearer name")))
}

fn rename_err(test: &mut TestWorkspace, session: &Session, to: &str) -> orcnotes_core::Error {
    let current = current(test);
    test.write_err(|tx| workspace::rename(tx, &current, session, to, &reason("A clearer name")))
}

/// The test workspace as it is now, under whatever name it has.
fn current(test: &mut TestWorkspace) -> Workspace {
    let id = test.workspace.id;
    test.read(|tx| {
        Ok(workspace::list(tx)?
            .into_iter()
            .find(|found| found.id == id)
            .unwrap())
    })
}

fn names(test: &mut TestWorkspace) -> Vec<String> {
    let mut names: Vec<String> = test.read(|tx| {
        Ok(workspace::list(tx)?
            .into_iter()
            .map(|found| found.name)
            .collect())
    });
    names.sort();
    names
}

fn rename_rows(test: &mut TestWorkspace) -> i64 {
    test.read(|tx| {
        Ok(
            tx.query_row("SELECT COUNT(*) FROM workspace_renames", [], |row| {
                row.get(0)
            })?,
        )
    })
}

fn init_named(test: &mut TestWorkspace, name: &str) -> Workspace {
    test.write(|tx| {
        workspace::init(
            tx,
            &Locator::Named(name.to_owned()),
            None,
            &InitSource::Empty,
        )
    })
}

mod given_the_workspace_test_with_a_session {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        (test, session)
    }

    mod when_it_is_renamed_to_new_name {
        use super::*;

        fn act() -> (TestWorkspace, workspace::Rename) {
            let (mut test, session) = setup();
            let renamed = rename(&mut test, &session, "new-name");
            (test, renamed)
        }

        #[test]
        fn then_it_is_named_new_name() {
            let (mut test, _) = act();
            assert_eq!(current(&mut test).name, "new-name");
        }

        #[test]
        fn then_the_rename_says_from_to_reason_and_session() {
            let (_, renamed) = act();
            assert_eq!(
                (
                    renamed.from.as_str(),
                    renamed.to.as_str(),
                    renamed.reason.as_str(),
                    renamed.session.as_str()
                ),
                ("test", "new-name", "A clearer name", "s1")
            );
        }

        #[test]
        fn then_its_history_holds_the_rename() {
            let (mut test, renamed) = act();
            let workspace = current(&mut test);
            let history = test.read(|tx| workspace::renames(tx, &workspace));
            assert_eq!(history, vec![renamed]);
        }

        #[test]
        fn then_test_is_its_former_name() {
            let (mut test, _) = act();
            let workspace = current(&mut test);
            let former = test.read(|tx| workspace::former_names(tx, &workspace));
            assert_eq!(former, ["test"]);
        }

        #[test]
        fn then_its_checkout_still_finds_it_by_its_repository() {
            let (mut test, _) = act();
            let found =
                test.read(|tx| workspace::find(tx, &Locator::Repository("/repos/test".into())));
            assert_eq!(found.name, "new-name");
        }
    }

    mod when_it_is_renamed_to_a_name_it_already_has {
        use super::*;

        #[test]
        fn then_it_is_refused_with_no_change() {
            let (mut test, session) = setup();
            let error = rename_err(&mut test, &session, "test");
            assert_eq!(error.code, ErrorCode::NoChange);
        }
    }

    mod when_it_is_renamed_to_an_invalid_name {
        use super::*;

        #[test]
        fn then_capitals_are_refused_with_invalid_name() {
            let (mut test, session) = setup();
            let error = rename_err(&mut test, &session, "New-Name");
            assert_eq!(error.code, ErrorCode::InvalidName);
        }

        #[test]
        fn then_a_double_hyphen_is_refused_with_invalid_name() {
            let (mut test, session) = setup();
            let error = rename_err(&mut test, &session, "a--b");
            assert_eq!(error.code, ErrorCode::InvalidName);
        }
    }

    mod when_its_reason_is_over_2000_characters {
        use super::*;

        fn act() -> (TestWorkspace, orcnotes_core::Error) {
            let (mut test, session) = setup();
            let workspace = current(&mut test);
            let long = "x".repeat(workspace::RENAME_REASON_MAX + 1);
            let error = test.write_err(|tx| {
                workspace::rename(tx, &workspace, &session, "new-name", &reason(&long))
            });
            (test, error)
        }

        #[test]
        fn then_it_is_refused_with_invalid_input() {
            assert_eq!(act().1.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_refusal_names_the_limit() {
            assert!(act().1.message.contains("2000"));
        }
    }

    mod when_it_is_renamed_to_another_workspaces_name {
        use super::*;

        fn act() -> (TestWorkspace, orcnotes_core::Error) {
            let (mut test, session) = setup();
            init_named(&mut test, "other");
            let error = rename_err(&mut test, &session, "other");
            (test, error)
        }

        #[test]
        fn then_it_is_refused_with_workspace_name_taken() {
            assert_eq!(act().1.code, ErrorCode::WorkspaceNameTaken);
        }

        #[test]
        fn then_the_details_name_the_name_and_its_workspace() {
            assert_eq!(
                act().1.details,
                Some(serde_json::json!({"name": "other", "workspace": "other"}))
            );
        }

        #[test]
        fn then_nothing_changes() {
            let (mut test, _) = act();
            assert_eq!(
                (names(&mut test), rename_rows(&mut test)),
                (vec!["other".to_owned(), "test".to_owned()], 0)
            );
        }
    }
}

mod given_test_renamed_to_new_name {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        rename(&mut test, &session, "new-name");
        (test, session)
    }

    mod when_test_is_looked_up_by_name {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let (mut test, _) = setup();
            test.test
                .store
                .read(|tx| workspace::find_by_name(tx, "test"))
                .unwrap_err()
        }

        #[test]
        fn then_it_is_refused_with_workspace_renamed() {
            assert_eq!(act().code, ErrorCode::WorkspaceRenamed);
        }

        #[test]
        fn then_the_details_name_the_former_and_current_names() {
            let details = act().details.unwrap();
            assert_eq!(
                (details["workspace"].as_str(), details["now"].as_str()),
                (Some("test"), Some("new-name"))
            );
        }

        #[test]
        fn then_the_refusal_gives_the_reason() {
            assert!(act().message.contains("(A clearer name)"));
        }
    }

    mod when_test_is_named_with_workspace_inside_its_repository {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let (mut test, _) = setup();
            test.test
                .store
                .read(|tx| {
                    workspace::find(
                        tx,
                        &Locator::RepositoryNamed {
                            root: "/repos/test".into(),
                            name: "test".to_owned(),
                        },
                    )
                })
                .unwrap_err()
        }

        #[test]
        fn then_it_is_refused_with_workspace_renamed() {
            assert_eq!(act().code, ErrorCode::WorkspaceRenamed);
        }

        #[test]
        fn then_the_refusal_says_to_leave_workspace_out() {
            assert!(act().message.contains("without it"));
        }
    }

    mod when_another_name_is_given_with_workspace_inside_its_repository {
        use super::*;

        #[test]
        fn then_it_is_still_refused_with_workspace_mismatch() {
            let (mut test, _) = setup();
            let error = test
                .test
                .store
                .read(|tx| {
                    workspace::find(
                        tx,
                        &Locator::RepositoryNamed {
                            root: "/repos/test".into(),
                            name: "elsewhere".to_owned(),
                        },
                    )
                })
                .unwrap_err();
            assert_eq!(error.code, ErrorCode::WorkspaceMismatch);
        }
    }

    mod when_a_new_workspace_is_initialised_as_test {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let (mut test, _) = setup();
            test.write_err(|tx| {
                workspace::init(
                    tx,
                    &Locator::Named("test".to_owned()),
                    None,
                    &InitSource::Empty,
                )
            })
        }

        #[test]
        fn then_it_is_refused_with_workspace_name_taken() {
            assert_eq!(act().code, ErrorCode::WorkspaceNameTaken);
        }

        #[test]
        fn then_the_refusal_names_the_workspace_that_had_it() {
            assert!(act().message.contains("now named 'new-name'"));
        }
    }

    mod when_another_repository_is_initialised_with_name_test {
        use super::*;

        #[test]
        fn then_it_is_refused_with_workspace_name_taken() {
            let (mut test, _) = setup();
            let error = test.write_err(|tx| {
                workspace::init(
                    tx,
                    &Locator::Repository("/repos/other".into()),
                    Some("test"),
                    &InitSource::Empty,
                )
            });
            assert_eq!(error.code, ErrorCode::WorkspaceNameTaken);
        }
    }

    mod when_a_repository_whose_folder_is_test_is_initialised {
        use super::*;

        fn act() -> orcnotes_core::Error {
            let (mut test, _) = setup();
            test.write_err(|tx| {
                workspace::init(
                    tx,
                    &Locator::Repository("/elsewhere/test".into()),
                    None,
                    &InitSource::Empty,
                )
            })
        }

        #[test]
        fn then_it_is_refused_with_workspace_name_taken() {
            assert_eq!(act().code, ErrorCode::WorkspaceNameTaken);
        }

        #[test]
        fn then_the_refusal_says_to_pass_name() {
            assert!(act().message.contains("pass --name <name>"));
        }
    }

    mod when_a_new_workspace_is_initialised_as_new_name {
        use super::*;

        #[test]
        fn then_it_is_refused_with_workspace_exists_as_before() {
            let (mut test, _) = setup();
            let error = test.write_err(|tx| {
                workspace::init(
                    tx,
                    &Locator::Named("new-name".to_owned()),
                    None,
                    &InitSource::Empty,
                )
            });
            assert_eq!(error.code, ErrorCode::WorkspaceExists);
        }
    }

    mod when_another_workspace_is_renamed_to_test {
        use super::*;

        fn act() -> (TestWorkspace, orcnotes_core::Error) {
            let (mut test, _) = setup();
            let other = init_named(&mut test, "other");
            let session =
                test.write(|tx| orcnotes_core::session::start(tx, &other, "s2", "claude-code"));
            let error = test.write_err(|tx| {
                workspace::rename(tx, &other, &session, "test", &reason("Take it"))
            });
            (test, error)
        }

        #[test]
        fn then_it_is_refused_with_workspace_name_taken() {
            assert_eq!(act().1.code, ErrorCode::WorkspaceNameTaken);
        }

        #[test]
        fn then_test_still_points_at_new_name() {
            let (mut test, _) = act();
            let error = test
                .test
                .store
                .read(|tx| workspace::find_by_name(tx, "test"))
                .unwrap_err();
            assert_eq!(error.details.unwrap()["now"], "new-name");
        }
    }

    mod when_it_takes_back_test {
        use super::*;

        fn act() -> TestWorkspace {
            let (mut test, session) = setup();
            rename(&mut test, &session, "test");
            test
        }

        #[test]
        fn then_it_is_named_test() {
            let mut test = act();
            assert_eq!(current(&mut test).name, "test");
        }

        #[test]
        fn then_new_name_is_its_former_name() {
            let mut test = act();
            let workspace = current(&mut test);
            let former = test.read(|tx| workspace::former_names(tx, &workspace));
            assert_eq!(former, ["new-name"]);
        }

        #[test]
        fn then_test_is_found_by_name() {
            let mut test = act();
            let found = test.read(|tx| workspace::find_by_name(tx, "test"));
            assert_eq!(found.id, test.workspace.id);
        }
    }

    mod when_its_renames_since_before_are_read_for_another_session {
        use super::*;

        #[test]
        fn then_none_are_listed() {
            let (mut test, _) = setup();
            let workspace = current(&mut test);
            let other =
                test.write(|tx| orcnotes_core::session::start(tx, &workspace, "s2", "claude-code"));
            let listed = test.read(|tx| {
                workspace::renames_since(tx, &workspace, "2000-01-01T00:00:00Z", Some(other.id))
            });
            assert!(listed.is_empty());
        }
    }

    mod when_its_renames_since_before_are_read {
        use super::*;

        #[test]
        fn then_the_rename_is_listed() {
            let (mut test, _) = setup();
            let workspace = current(&mut test);
            let listed = test
                .read(|tx| workspace::renames_since(tx, &workspace, "2000-01-01T00:00:00Z", None));
            assert_eq!(listed.len(), 1);
        }
    }
}

mod given_a_workspace_received_from_another_machine {
    use super::*;

    #[test]
    fn when_its_owner_is_checked_then_it_is_refused_with_workspace_on_other_machine() {
        let mut test = TestWorkspace::new();
        let id = test.workspace.id;
        test.write(|tx| {
            tx.execute(
                "UPDATE workspaces SET received_at = '2026-12-01T00:00:00Z' WHERE id = ?1",
                [id],
            )?;
            Ok(())
        });
        let workspace = current(&mut test);

        let error = test.write_err(|tx| workspace::check_rename_owner(tx, &workspace, None));

        assert_eq!(error.code, ErrorCode::WorkspaceOnOtherMachine);
    }
}

mod given_a_shared_workspace_and_its_outbox_rows {
    use super::*;

    /// A workspace whose outbox holds one row by each of `machines`, in
    /// order, with each machine's identity recorded for the service given,
    /// or not at all for `None`.
    fn setup(machines: &[(&str, Option<&str>)]) -> (TestWorkspace, Workspace) {
        let mut test = TestWorkspace::new();
        let workspace = current(&mut test);
        let gid = test.read(|tx| workspace::gid(tx, &workspace)).unwrap();
        test.write(|tx| {
            for (seq, (machine, service)) in machines.iter().enumerate() {
                tx.execute(
                    "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
                     VALUES (?1, ?2, ?3, ?4, 'entry.add', '{}', 't')",
                    rusqlite::params![format!("op-{seq}"), machine, seq as i64 + 1, gid],
                )?;
                if let Some(service) = service {
                    identity::record(tx, machine, service)?;
                }
            }
            Ok(())
        });
        (test, workspace)
    }

    fn check(test: &mut TestWorkspace, workspace: &Workspace) -> Result<(), orcnotes_core::Error> {
        test.test
            .store
            .read(|tx| workspace::check_rename_owner(tx, workspace, Some(("i4", "s1"))))
    }

    #[test]
    fn when_the_current_identity_wrote_first_then_the_rename_is_allowed() {
        let (mut test, workspace) = setup(&[("i4", Some("s1")), ("i3", Some("s1"))]);
        assert!(check(&mut test, &workspace).is_ok());
    }

    #[test]
    fn when_an_earlier_identity_on_the_service_wrote_first_then_it_is_refused_naming_it() {
        let (mut test, workspace) = setup(&[("i3", Some("s1")), ("i4", Some("s1"))]);
        let error = check(&mut test, &workspace).unwrap_err();
        assert_eq!(
            (
                error.code,
                error.details.unwrap()["earlier_identity"].clone()
            ),
            (ErrorCode::WorkspaceOnOtherMachine, serde_json::json!("i3"))
        );
    }

    #[test]
    fn when_it_was_on_s2_as_i2_then_s1_as_i3_then_re_added_as_i4_then_it_is_refused() {
        let (mut test, workspace) =
            setup(&[("i2", Some("s2")), ("i3", Some("s1")), ("i4", Some("s1"))]);
        assert_eq!(
            check(&mut test, &workspace).unwrap_err().code,
            ErrorCode::WorkspaceOnOtherMachine
        );
    }

    #[test]
    fn when_only_an_identity_on_another_service_wrote_before_then_the_rename_is_allowed() {
        let (mut test, workspace) = setup(&[("i2", Some("s2")), ("i4", Some("s1"))]);
        assert!(check(&mut test, &workspace).is_ok());
    }

    #[test]
    fn when_an_identity_with_no_record_wrote_first_then_it_counts_as_the_services_and_is_refused() {
        let (mut test, workspace) = setup(&[("i0", None), ("i4", Some("s1"))]);
        assert_eq!(
            check(&mut test, &workspace).unwrap_err().code,
            ErrorCode::WorkspaceOnOtherMachine
        );
    }
}

mod given_an_identity_recorded_for_s1 {
    use super::*;

    #[test]
    fn when_it_is_recorded_again_for_s2_then_it_keeps_s1() {
        let mut test = TestWorkspace::new();
        test.write(|tx| {
            identity::record(tx, "i1", "s1")?;
            identity::record(tx, "i1", "s2")
        });

        let service = test.read(|tx| identity::service_of(tx, "i1"));

        assert_eq!(service.as_deref(), Some("s1"));
    }
}

mod given_test_renamed_to_new_name_with_a_workspace_instruction {
    use super::*;

    #[test]
    fn when_an_instruction_reference_names_test_then_it_is_refused_with_workspace_renamed() {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        rename(&mut test, &session, "new-name");
        let reference = orcnotes_core::reference::parse("orcnotes://test/instruction/i1").unwrap();

        let error = test
            .test
            .store
            .read(|tx| orcnotes_core::instruction_read::resolve(tx, &reference))
            .unwrap_err();

        assert_eq!(
            (error.code, error.details.unwrap()["now"].clone()),
            (ErrorCode::WorkspaceRenamed, serde_json::json!("new-name"))
        );
    }
}

mod given_test_was_a_former_name_twice {
    use super::*;

    /// test → first-name (reason "first"), back to test ("second"), then
    /// test → last-name ("third"): test is a former name from two renames.
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        for (to, why) in [
            ("first-name", "first"),
            ("test", "second"),
            ("last-name", "third"),
        ] {
            let current = current(&mut test);
            test.write(|tx| workspace::rename(tx, &current, &session, to, &reason(why)));
        }
        test
    }

    #[test]
    fn when_test_is_looked_up_then_the_refusal_gives_the_latest_renames_reason() {
        let mut test = setup();
        let error = test
            .test
            .store
            .read(|tx| workspace::find_by_name(tx, "test"))
            .unwrap_err();
        assert!(error.message.contains("(third)"), "{}", error.message);
    }

    #[test]
    fn when_test_is_looked_up_then_the_refusal_gives_the_latest_renames_time() {
        let mut test = setup();
        let latest: String = test.read(|tx| {
            Ok(tx.query_row(
                "SELECT renamed_at FROM workspace_renames ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )?)
        });
        let error = test
            .test
            .store
            .read(|tx| workspace::find_by_name(tx, "test"))
            .unwrap_err();
        assert_eq!(
            error.details.unwrap()["renamed_at"],
            serde_json::json!(latest)
        );
    }
}
