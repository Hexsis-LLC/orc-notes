mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::baseline;
use orcnotes_core::detect::Locator;
use orcnotes_core::workspace::{self, InitSource};
use rusqlite::Connection;
use support::TestStore;

mod given_a_new_repository {
    use super::*;

    mod when_initialised_from_the_baseline {
        use super::*;

        fn act() -> (TestStore, i64) {
            let mut test = TestStore::new();
            let id = test
                .store
                .write(|tx| workspace::init(tx, &repo("orc_notes"), None, &InitSource::Baseline))
                .unwrap()
                .id;
            (test, id)
        }

        #[test]
        fn then_it_is_named_after_its_folder() {
            let (mut test, _) = act();
            let found = test
                .store
                .read(|tx| workspace::find(tx, &repo("orc_notes")))
                .unwrap();
            assert_eq!(found.name, "orc-notes");
        }

        // The Baseline is a contract with the skill, so it is pinned exactly.
        #[test]
        fn then_it_holds_exactly_the_baseline_statuses() {
            let (test, id) = act();
            assert_eq!(statuses(test.store.connection(), id), expected_statuses());
        }

        // The Baseline is a contract with the skill, so it is pinned exactly.
        #[test]
        fn then_it_holds_exactly_the_baseline_transitions() {
            let (test, id) = act();
            assert_eq!(
                transitions(test.store.connection(), id),
                expected_transitions()
            );
        }

        // The Baseline is a contract with the skill, so it is pinned exactly.
        #[test]
        fn then_it_holds_exactly_the_baseline_instructions() {
            let (test, id) = act();
            assert_eq!(
                instructions(test.store.connection(), id),
                expected_instructions()
            );
        }
    }

    mod when_initialised_twice {
        use super::*;

        fn act() -> (TestStore, orcnotes_core::Error) {
            let mut test = TestStore::new();
            test.store
                .write(|tx| workspace::init(tx, &repo("app"), None, &InitSource::Baseline))
                .unwrap();
            let error = test
                .store
                .write(|tx| workspace::init(tx, &repo("app"), None, &InitSource::Baseline))
                .unwrap_err();
            (test, error)
        }

        #[test]
        fn then_the_second_init_is_refused() {
            let (_, error) = act();
            assert_eq!(error.code, ErrorCode::WorkspaceExists);
        }

        #[test]
        fn then_only_one_workspace_exists() {
            let (mut test, _) = act();
            assert_eq!(test.store.read(|tx| workspace::list(tx)).unwrap().len(), 1);
        }
    }

    #[test]
    fn when_initialised_empty_then_it_has_no_workflows() {
        let mut test = TestStore::new();

        let id = test
            .store
            .write(|tx| workspace::init(tx, &repo("app"), None, &InitSource::Empty))
            .unwrap()
            .id;

        assert!(statuses(test.store.connection(), id).is_empty());
    }
}

mod given_a_repository_whose_folder_name_another_repository_has_taken {
    use super::*;

    fn setup() -> TestStore {
        let mut test = TestStore::new();
        test.store
            .write(|tx| workspace::init(tx, &repo_at("/a/app"), None, &InitSource::Empty))
            .unwrap();
        test
    }

    mod when_it_is_initialised_without_a_name {
        use super::*;

        fn act() -> (TestStore, orcnotes_core::Error) {
            let mut test = setup();
            let error = test
                .store
                .write(|tx| workspace::init(tx, &repo_at("/b/app"), None, &InitSource::Empty))
                .unwrap_err();
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_a_taken_name() {
            assert_eq!(act().1.code, ErrorCode::WorkspaceNameTaken);
        }

        #[test]
        fn then_the_refusal_says_to_pass_a_name() {
            let (_, error) = act();
            assert!(error.message.contains("--name"), "{}", error.message);
        }

        #[test]
        fn then_no_workspace_is_created_for_it() {
            let (mut test, _) = act();
            let error = test
                .store
                .read(|tx| workspace::find(tx, &repo_at("/b/app")))
                .unwrap_err();
            assert_eq!(error.code, ErrorCode::WorkspaceNotInitialised);
        }
    }

    #[test]
    fn when_it_is_initialised_with_a_name_then_it_has_that_name() {
        let mut test = setup();

        let created = test
            .store
            .write(|tx| workspace::init(tx, &repo_at("/b/app"), Some("app-b"), &InitSource::Empty))
            .unwrap();

        assert_eq!(created.name, "app-b");
    }
}

mod given_a_repository_whose_workspace_is_alpha {
    use super::*;

    fn setup() -> TestStore {
        let mut test = TestStore::new();
        test.store
            .write(|tx| {
                workspace::init(tx, &repo_at("/r/alpha"), Some("alpha"), &InitSource::Empty)
            })
            .unwrap();
        test.store
            .write(|tx| workspace::init(tx, &named("beta"), None, &InitSource::Empty))
            .unwrap();
        test
    }

    fn inside_naming(name: &str) -> Locator {
        Locator::RepositoryNamed {
            root: "/r/alpha".into(),
            name: name.to_owned(),
        }
    }

    #[test]
    fn when_found_naming_beta_then_it_is_refused_as_a_mismatch() {
        let mut test = setup();

        let error = test
            .store
            .read(|tx| workspace::find(tx, &inside_naming("beta")))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::WorkspaceMismatch);
    }

    #[test]
    fn when_found_naming_beta_then_the_refusal_names_both_workspaces() {
        let mut test = setup();

        let error = test
            .store
            .read(|tx| workspace::find(tx, &inside_naming("beta")))
            .unwrap_err();

        assert!(
            error.message.contains("'alpha'") && error.message.contains("'beta'"),
            "{}",
            error.message
        );
    }

    #[test]
    fn when_found_naming_alpha_then_it_is_alpha() {
        let mut test = setup();

        let found = test
            .store
            .read(|tx| workspace::find(tx, &inside_naming("alpha")))
            .unwrap();

        assert_eq!(found.name, "alpha");
    }
}

mod given_a_repository_with_no_workspace {
    use super::*;

    fn inside_naming_notes() -> Locator {
        Locator::RepositoryNamed {
            root: "/r/new".into(),
            name: "notes".to_owned(),
        }
    }

    mod when_initialised_with_a_workspace_name {
        use super::*;

        fn act() -> (TestStore, orcnotes_core::Error) {
            let mut test = TestStore::new();
            let error = test
                .store
                .write(|tx| workspace::init(tx, &inside_naming_notes(), None, &InitSource::Empty))
                .unwrap_err();
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_a_mismatch() {
            assert_eq!(act().1.code, ErrorCode::WorkspaceMismatch);
        }

        #[test]
        fn then_no_workspace_is_created() {
            let (mut test, _) = act();
            assert!(
                test.store
                    .read(|tx| workspace::list(tx))
                    .unwrap()
                    .is_empty()
            );
        }
    }
}

mod given_a_workspace_with_a_custom_workflow_and_instruction {
    use super::*;

    fn setup() -> TestStore {
        let mut test = TestStore::new();
        test.store
            .write(|tx| {
                let source = workspace::init(tx, &repo("source"), None, &InitSource::Empty)?;
                tx.execute(
                    "INSERT INTO workflows (workspace_id, name, created_at) VALUES (?1, 'review', 'now')",
                    [source.id],
                )?;
                let workflow = tx.last_insert_rowid();
                tx.execute(
                    "INSERT INTO statuses (workflow_id, name, status_group, position) VALUES (?1, 'open', 'todo', 0)",
                    [workflow],
                )?;
                tx.execute(
                    "INSERT INTO instructions (layer, workspace_id, cadence, text, created_at, updated_at)
                     VALUES ('workspace', ?1, 'start', 'Review often.', 'now', 'now')",
                    [source.id],
                )?;
                Ok(())
            })
            .unwrap();
        test
    }

    mod when_another_workspace_is_initialised_from_it {
        use super::*;

        fn act() -> (TestStore, i64) {
            let mut test = setup();
            let id = test
                .store
                .write(|tx| {
                    workspace::init(
                        tx,
                        &repo("copy"),
                        None,
                        &InitSource::CopyFrom("source".into()),
                    )
                })
                .unwrap()
                .id;
            (test, id)
        }

        #[test]
        fn then_it_has_the_copied_workflow() {
            let (test, id) = act();
            assert!(statuses(test.store.connection(), id).contains(&(
                "review".into(),
                "open".into(),
                "todo".into(),
                false,
                false
            )));
        }

        #[test]
        fn then_it_has_the_copied_instruction() {
            let (test, id) = act();
            assert!(
                instructions(test.store.connection(), id)
                    .contains(&("Review often.".into(), "start".into()))
            );
        }
    }
}

mod given_a_baseline_workspace {
    use super::*;

    mod when_another_workspace_is_initialised_from_it {
        use super::*;

        fn act() -> (TestStore, i64) {
            let mut test = TestStore::new();
            let id = test
                .store
                .write(|tx| {
                    workspace::init(tx, &repo("source"), None, &InitSource::Baseline)?;
                    workspace::init(
                        tx,
                        &repo("copy"),
                        None,
                        &InitSource::CopyFrom("source".into()),
                    )
                })
                .unwrap()
                .id;
            (test, id)
        }

        #[test]
        fn then_its_statuses_keep_their_reason_marks() {
            let (test, id) = act();
            assert_eq!(statuses(test.store.connection(), id), expected_statuses());
        }

        #[test]
        fn then_its_transitions_keep_their_reason_marks() {
            let (test, id) = act();
            assert_eq!(
                transitions(test.store.connection(), id),
                expected_transitions()
            );
        }
    }
}

mod given_no_workspace_with_a_name {
    use super::*;

    #[test]
    fn when_found_by_that_name_then_it_is_not_found() {
        let mut test = TestStore::new();

        let error = test
            .store
            .read(|tx| workspace::find(tx, &Locator::Named("missing".into())))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::WorkspaceNotFound);
    }

    #[test]
    fn when_its_repository_is_found_then_it_is_not_initialised() {
        let mut test = TestStore::new();

        let error = test
            .store
            .read(|tx| workspace::find(tx, &repo("app")))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::WorkspaceNotInitialised);
    }

    #[test]
    fn when_initialised_with_an_invalid_name_then_it_is_refused() {
        let mut test = TestStore::new();

        let error = test
            .store
            .write(|tx| {
                workspace::init(
                    tx,
                    &Locator::Named("Not A Slug".into()),
                    None,
                    &InitSource::Empty,
                )
            })
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidName);
    }
}

fn repo(name: &str) -> Locator {
    Locator::Repository(format!("/repos/{name}").into())
}

/// A status: workflow, name, group, needs the human, requires a reason.
type StatusRow = (String, String, String, bool, bool);

/// A transition: workflow, from (`None` for any), to, requires a reason.
type TransitionRow = (String, Option<String>, String, bool);

fn statuses(conn: &Connection, workspace: i64) -> Vec<StatusRow> {
    let mut stmt = conn
        .prepare(
            "SELECT w.name, s.name, s.status_group, s.needs_human, s.requires_reason FROM statuses s
             JOIN workflows w ON w.id = s.workflow_id WHERE w.workspace_id = ?1 ORDER BY w.id, s.position",
        )
        .unwrap();
    stmt.query_map([workspace], |row| {
        Ok((
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get(4)?,
        ))
    })
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

fn transitions(conn: &Connection, workspace: i64) -> Vec<TransitionRow> {
    let mut stmt = conn
        .prepare(
            "SELECT w.name, f.name, t2.name, t.requires_reason FROM transitions t
             JOIN workflows w ON w.id = t.workflow_id
             LEFT JOIN statuses f ON f.id = t.from_status_id
             JOIN statuses t2 ON t2.id = t.to_status_id
             WHERE w.workspace_id = ?1 ORDER BY w.id, t.id",
        )
        .unwrap();
    stmt.query_map([workspace], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

fn instructions(conn: &Connection, workspace: i64) -> Vec<(String, String)> {
    let mut stmt = conn
        .prepare("SELECT text, cadence FROM instructions WHERE workspace_id = ?1 ORDER BY id")
        .unwrap();
    stmt.query_map([workspace], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn expected_statuses() -> Vec<StatusRow> {
    baseline::WORKFLOWS
        .iter()
        .flat_map(|workflow| {
            workflow.statuses.iter().map(|status| {
                (
                    workflow.name.to_owned(),
                    status.name.to_owned(),
                    status.group.as_str().to_owned(),
                    status.needs_human,
                    status.requires_reason,
                )
            })
        })
        .collect()
}

fn expected_transitions() -> Vec<TransitionRow> {
    baseline::WORKFLOWS
        .iter()
        .flat_map(|workflow| {
            workflow.transitions.iter().map(|transition| {
                (
                    workflow.name.to_owned(),
                    transition.from.map(str::to_owned),
                    transition.to.to_owned(),
                    transition.requires_reason,
                )
            })
        })
        .collect()
}

fn expected_instructions() -> Vec<(String, String)> {
    baseline::INSTRUCTIONS
        .iter()
        .map(|instruction| (instruction.text.to_owned(), instruction.cadence.to_owned()))
        .collect()
}

fn repo_at(root: &str) -> Locator {
    Locator::Repository(root.into())
}

fn named(name: &str) -> Locator {
    Locator::Named(name.to_owned())
}
