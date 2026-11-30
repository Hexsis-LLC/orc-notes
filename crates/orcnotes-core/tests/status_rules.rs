//! A status can carry a check-within staleness rule that agents declare: a
//! duration above zero, never on a done-group status, shown in the workflow
//! and its reference, and copied by `init --from` (spec FR-033, FR-038).

mod support;

use orcnotes_core::session::Session;
use orcnotes_core::types::{StalenessRule, StatusGroup};
use orcnotes_core::workflow::{self, NewStatus, StatusChange, Workflow};
use orcnotes_core::workflow_reference::workflow_reference;
use orcnotes_core::workspace::{self, InitSource, Workspace};
use orcnotes_core::{Error, ErrorCode};
use support::{TestWorkspace, add_entry, start_session};

mod given_a_rule_written_as_a_duration {
    use super::*;

    #[test]
    fn when_it_is_zero_then_it_is_refused_as_invalid_input() {
        let error = StalenessRule::parse("0d", "--check-within").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_it_isnt_a_duration_then_it_is_refused_as_invalid_input() {
        let error = StalenessRule::parse("soon", "--check-within").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_it_is_one_day_then_it_is_86400_seconds() {
        let rule = StalenessRule::parse("1d", "--check-within").unwrap();

        assert_eq!(rule.secs(), 86_400);
    }

    #[test]
    fn when_it_is_120_minutes_then_it_shows_as_2h() {
        let rule = StalenessRule::parse("120m", "--check-within").unwrap();

        assert_eq!(rule.to_string(), "2h");
    }

    #[test]
    fn when_it_is_90_minutes_then_it_shows_as_90m() {
        let rule = StalenessRule::parse("90m", "--check-within").unwrap();

        assert_eq!(rule.to_string(), "90m");
    }

    #[test]
    fn when_it_is_serialized_then_it_is_its_duration_text() {
        let rule = StalenessRule::parse("3d", "--check-within").unwrap();

        assert_eq!(serde_json::to_value(rule).unwrap(), "3d");
    }
}

mod given_the_baseline_workflows {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        (test, workspace, session)
    }

    #[test]
    fn when_doing_is_given_a_rule_then_it_has_that_rule() {
        let (mut test, workspace, session) = setup();

        let changed = test.write(|tx| set_rule(tx, &workspace, &session, "doing", "1d"));

        assert_eq!(rule_of(&changed, "doing"), Some(day()));
    }

    #[test]
    fn when_a_status_is_added_with_a_rule_then_it_has_that_rule() {
        let (mut test, workspace, session) = setup();

        let added = test.write(|tx| {
            let new = NewStatus {
                name: "review",
                group: Some(StatusGroup::InProgress),
                check_within: Some(day()),
                ..Default::default()
            };
            workflow::add_status(tx, &workspace, &session, "work", new)
        });

        assert_eq!(rule_of(&added, "review"), Some(day()));
    }

    mod when_a_done_group_status_is_added_with_a_rule {
        use super::*;

        fn act() -> (Error, Workflow) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| {
                let new = NewStatus {
                    name: "shipped",
                    group: Some(StatusGroup::Done),
                    check_within: Some(day()),
                    ..Default::default()
                };
                workflow::add_status(tx, &workspace, &session, "work", new)
            });
            let work = test.read(|tx| workflow::get(tx, &workspace, "work"));
            (error, work)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().0.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_status_isnt_added() {
            assert!(!act().1.status_names().contains(&"shipped".to_owned()));
        }
    }

    mod when_done_is_given_a_rule {
        use super::*;

        fn act() -> (Error, Workflow) {
            let (mut test, workspace, session) = setup();
            let error = test.write_err(|tx| set_rule(tx, &workspace, &session, "done", "1d"));
            let work = test.read(|tx| workflow::get(tx, &workspace, "work"));
            (error, work)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().0.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_done_keeps_no_rule() {
            assert_eq!(rule_of(&act().1, "done"), None);
        }
    }

    #[test]
    fn when_a_status_is_regrouped_into_done_with_a_rule_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup();
        let change = StatusChange {
            group: Some(StatusGroup::Done),
            check_within: Some(day()),
            ..Default::default()
        };

        let error = test.write_err(|tx| {
            workflow::set_status(tx, &workspace, &session, "work", "waiting", change)
        });

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_a_rule_is_given_and_cleared_at_once_then_it_is_refused_as_invalid_input() {
        let (mut test, workspace, session) = setup();
        let change = StatusChange {
            check_within: Some(day()),
            clear_check_within: true,
            ..Default::default()
        };

        let error = test.write_err(|tx| {
            workflow::set_status(tx, &workspace, &session, "work", "doing", change)
        });

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_a_status_with_no_rule_is_cleared_then_it_is_refused_as_no_change() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| clear_rule(tx, &workspace, &session, "doing", None));

        assert_eq!(error.code, ErrorCode::NoChange);
    }
}

mod given_doing_with_a_one_day_rule {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, Session) {
        let mut test = TestWorkspace::new();
        let session = start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        test.write(|tx| set_rule(tx, &workspace, &session, "doing", "1d"));
        (test, workspace, session)
    }

    #[test]
    fn when_the_same_rule_is_set_then_it_is_refused_as_no_change() {
        let (mut test, workspace, session) = setup();

        let error = test.write_err(|tx| set_rule(tx, &workspace, &session, "doing", "24h"));

        assert_eq!(error.code, ErrorCode::NoChange);
    }

    #[test]
    fn when_another_rule_is_set_then_doing_has_the_new_rule() {
        let (mut test, workspace, session) = setup();

        let changed = test.write(|tx| set_rule(tx, &workspace, &session, "doing", "2h"));

        assert_eq!(
            rule_of(&changed, "doing").map(|rule| rule.secs()),
            Some(7_200)
        );
    }

    #[test]
    fn when_the_rule_is_cleared_then_doing_has_no_rule() {
        let (mut test, workspace, session) = setup();

        let changed = test.write(|tx| clear_rule(tx, &workspace, &session, "doing", None));

        assert_eq!(rule_of(&changed, "doing"), None);
    }

    #[test]
    fn when_the_rule_is_set_then_an_entry_in_doing_gets_no_new_version() {
        let (mut test, workspace, session) = setup();
        let added = add_entry(&mut test, &session, "ship", "work", "doing");

        test.write(|tx| set_rule(tx, &workspace, &session, "doing", "3d"));

        let found = test.read(|tx| orcnotes_core::entry::get(tx, &workspace, &added.id));
        assert_eq!(found.version, added.version);
    }

    #[test]
    fn when_the_workflow_reference_is_built_then_doing_carries_the_rule() {
        let (mut test, workspace, _) = setup();

        let reference = test.read(|tx| workflow_reference(tx, &workspace));

        let doing = reference
            .iter()
            .find(|workflow| workflow.name == "work")
            .and_then(|work| work.statuses.iter().find(|status| status.name == "doing"))
            .unwrap()
            .clone();
        assert_eq!(doing.check_within, Some(day()));
    }

    #[test]
    fn when_another_workspace_is_created_from_it_then_its_doing_has_the_rule() {
        let (mut test, workspace, _) = setup();

        let copied = test.write(|tx| {
            let created = workspace::init(
                tx,
                &orcnotes_core::detect::Locator::Named("copy".to_owned()),
                None,
                &InitSource::CopyFrom(workspace.name.clone()),
            )?;
            workflow::get(tx, &created, "work")
        });

        assert_eq!(rule_of(&copied, "doing"), Some(day()));
    }

    mod when_doing_is_regrouped_into_done_without_clearing_the_rule {
        use super::*;

        fn act() -> (Error, Workflow) {
            let (mut test, workspace, session) = setup();
            let change = StatusChange {
                group: Some(StatusGroup::Done),
                ..Default::default()
            };
            let error = test.write_err(|tx| {
                workflow::set_status(tx, &workspace, &session, "work", "doing", change)
            });
            let work = test.read(|tx| workflow::get(tx, &workspace, "work"));
            (error, work)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().0.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_doing_stays_in_progress() {
            let work = act().1;

            assert_eq!(work.status("doing").unwrap().group, StatusGroup::InProgress);
        }
    }

    mod when_doing_is_regrouped_into_done_clearing_the_rule {
        use super::*;

        fn act() -> Workflow {
            let (mut test, workspace, session) = setup();
            test.write(|tx| clear_rule(tx, &workspace, &session, "doing", Some(StatusGroup::Done)))
        }

        #[test]
        fn then_doing_is_in_the_done_group() {
            assert_eq!(act().status("doing").unwrap().group, StatusGroup::Done);
        }

        #[test]
        fn then_doing_has_no_rule() {
            assert_eq!(rule_of(&act(), "doing"), None);
        }
    }
}

/// One day as a rule.
fn day() -> StalenessRule {
    StalenessRule::from_secs(86_400).unwrap()
}

/// Gives `status` of `work` the rule `rule`, such as `1d`.
fn set_rule(
    tx: &rusqlite::Transaction<'_>,
    workspace: &Workspace,
    session: &Session,
    status: &str,
    rule: &str,
) -> orcnotes_core::Result<Workflow> {
    let change = StatusChange {
        check_within: Some(StalenessRule::parse(rule, "--check-within")?),
        ..Default::default()
    };
    workflow::set_status(tx, workspace, session, "work", status, change)
}

/// Clears the rule of `status` of `work`, regrouping it to `group` too when
/// given.
fn clear_rule(
    tx: &rusqlite::Transaction<'_>,
    workspace: &Workspace,
    session: &Session,
    status: &str,
    group: Option<StatusGroup>,
) -> orcnotes_core::Result<Workflow> {
    let change = StatusChange {
        group,
        clear_check_within: true,
        ..Default::default()
    };
    workflow::set_status(tx, workspace, session, "work", status, change)
}

/// The rule of the status `name` in `workflow`.
fn rule_of(workflow: &Workflow, name: &str) -> Option<StalenessRule> {
    workflow.status(name).unwrap().check_within
}
