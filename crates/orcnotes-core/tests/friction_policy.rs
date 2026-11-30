//! Friction policies: set and cleared only with the user's words, each
//! change recorded as an event, an unchanged mode refused as `NO_CHANGE`,
//! and a kind's effective policy resolved from the workspace's policy for
//! the kind, the workspace's for every kind, the global one for the kind,
//! the global one for every kind, then the default `surface` (spec FR-026
//! to FR-028, AC-028; ADR 0010).

mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::friction::{self, FrictionKind, Mode, PolicySource, Scope};
use support::{TestWorkspace, friction_tables, set_friction_policy};

const WORDS: &str = "file shell friction as issues";

mod given_a_workspace_with_no_friction_policy {
    use super::*;

    #[test]
    fn then_every_kind_is_surfaced_by_default() {
        let mut test = TestWorkspace::new();

        let policies = policies(&mut test);

        assert!(
            policies
                .iter()
                .all(|policy| (policy.policy.mode, policy.policy.source)
                    == (Mode::Surface, PolicySource::Default))
        );
    }

    #[test]
    fn then_the_policy_view_lists_every_kind() {
        let mut test = TestWorkspace::new();

        let kinds: Vec<FrictionKind> = policies(&mut test).iter().map(|p| p.kind).collect();

        assert_eq!(kinds, FrictionKind::ALL);
    }

    mod when_a_workspace_policy_for_shell_is_set_to_fix {
        use super::*;

        fn act() -> (TestWorkspace, friction::PolicyEvent) {
            let mut test = TestWorkspace::new();
            let event = set_friction_policy(
                &mut test,
                Scope::Workspace,
                Some("shell"),
                Some("fix"),
                WORDS,
            )
            .unwrap();
            (test, event)
        }

        #[test]
        fn then_shells_effective_mode_is_fix() {
            let (mut test, _) = act();
            assert_eq!(effective(&mut test, FrictionKind::Shell).mode, Mode::Fix);
        }

        #[test]
        fn then_another_kind_keeps_the_default() {
            let (mut test, _) = act();
            assert_eq!(
                effective(&mut test, FrictionKind::Error).source,
                PolicySource::Default
            );
        }

        #[test]
        fn then_the_event_records_the_old_and_new_mode() {
            let event = act().1;
            assert_eq!((event.old_mode, event.new_mode), (None, Some(Mode::Fix)));
        }

        #[test]
        fn then_the_event_records_the_users_words() {
            assert_eq!(act().1.user_said, WORDS);
        }

        #[test]
        fn then_the_history_lists_the_event() {
            let (mut test, event) = act();
            let workspace = test.workspace.clone();
            let history = test.read(|tx| friction::policy_history(tx, Some(&workspace)));
            assert_eq!(history, [event]);
        }
    }

    mod when_a_workspace_policy_is_cleared {
        use super::*;

        fn act() -> (orcnotes_core::Error, [i64; 6]) {
            let mut test = TestWorkspace::new();
            let error =
                set_friction_policy(&mut test, Scope::Workspace, Some("shell"), None, WORDS)
                    .unwrap_err();
            (error, friction_tables(&mut test))
        }

        #[test]
        fn then_it_is_refused_as_no_change() {
            assert_eq!(act().0.code, ErrorCode::NoChange);
        }

        #[test]
        fn then_no_event_is_recorded() {
            assert_eq!(act().1[4], 0);
        }
    }

    #[test]
    fn when_a_policy_names_an_unknown_kind_then_it_is_refused_as_friction_kind_unknown() {
        let mut test = TestWorkspace::new();

        let error = set_friction_policy(
            &mut test,
            Scope::Global,
            Some("teleport"),
            Some("fix"),
            WORDS,
        )
        .unwrap_err();

        assert_eq!(error.code, ErrorCode::FrictionKindUnknown);
    }
}

mod given_a_workspace_fix_policy_for_shell {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        set_friction_policy(
            &mut test,
            Scope::Workspace,
            Some("shell"),
            Some("fix"),
            WORDS,
        )
        .unwrap();
        test
    }

    mod when_it_is_set_to_fix_again {
        use super::*;

        fn act() -> (orcnotes_core::Error, [i64; 6], [i64; 6]) {
            let mut test = setup();
            let before = friction_tables(&mut test);
            let error = set_friction_policy(
                &mut test,
                Scope::Workspace,
                Some("shell"),
                Some("fix"),
                WORDS,
            )
            .unwrap_err();
            (error, before, friction_tables(&mut test))
        }

        #[test]
        fn then_it_is_refused_as_no_change() {
            assert_eq!(act().0.code, ErrorCode::NoChange);
        }

        #[test]
        fn then_nothing_changes() {
            let (_, before, after) = act();
            assert_eq!(after, before);
        }
    }

    mod when_it_is_cleared {
        use super::*;

        fn act() -> (TestWorkspace, friction::PolicyEvent) {
            let mut test = setup();
            let event =
                set_friction_policy(&mut test, Scope::Workspace, Some("shell"), None, WORDS)
                    .unwrap();
            (test, event)
        }

        #[test]
        fn then_shell_returns_to_the_default() {
            let (mut test, _) = act();
            assert_eq!(
                effective(&mut test, FrictionKind::Shell).source,
                PolicySource::Default
            );
        }

        #[test]
        fn then_the_event_records_fix_as_old_and_no_new_mode() {
            let event = act().1;
            assert_eq!((event.old_mode, event.new_mode), (Some(Mode::Fix), None));
        }
    }

    #[test]
    fn when_a_global_policy_for_every_kind_is_set_to_instruct_then_the_workspace_policy_for_shell_wins()
     {
        let mut test = setup();

        set_friction_policy(&mut test, Scope::Global, None, Some("instruct"), WORDS).unwrap();

        assert_eq!(
            effective(&mut test, FrictionKind::Shell),
            friction::Policy {
                mode: Mode::Fix,
                source: PolicySource::WorkspaceKind
            }
        );
    }
}

mod given_policies_at_every_level_but_the_workspaces_for_shell {
    use super::*;

    /// A workspace policy for every kind (instruct), a global policy for
    /// shell (fix), and a global policy for every kind (fix).
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        set_friction_policy(&mut test, Scope::Workspace, None, Some("instruct"), WORDS).unwrap();
        set_friction_policy(&mut test, Scope::Global, Some("shell"), Some("fix"), WORDS).unwrap();
        set_friction_policy(&mut test, Scope::Global, None, Some("fix"), WORDS).unwrap();
        test
    }

    #[test]
    fn then_shell_takes_the_workspaces_policy_for_every_kind() {
        let mut test = setup();

        assert_eq!(
            effective(&mut test, FrictionKind::Shell).source,
            PolicySource::WorkspaceAll
        );
    }
}

mod given_global_policies_for_shell_and_for_every_kind {
    use super::*;

    /// A global policy for shell (instruct) and for every kind (fix).
    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        set_friction_policy(
            &mut test,
            Scope::Global,
            Some("shell"),
            Some("instruct"),
            WORDS,
        )
        .unwrap();
        set_friction_policy(&mut test, Scope::Global, None, Some("fix"), WORDS).unwrap();
        test
    }

    #[test]
    fn then_shell_takes_the_global_policy_for_shell() {
        let mut test = setup();

        assert_eq!(
            effective(&mut test, FrictionKind::Shell),
            friction::Policy {
                mode: Mode::Instruct,
                source: PolicySource::GlobalKind
            }
        );
    }

    #[test]
    fn then_another_kind_takes_the_global_policy_for_every_kind() {
        let mut test = setup();

        assert_eq!(
            effective(&mut test, FrictionKind::Error),
            friction::Policy {
                mode: Mode::Fix,
                source: PolicySource::GlobalAll
            }
        );
    }
}

fn effective(test: &mut TestWorkspace, kind: FrictionKind) -> friction::Policy {
    let workspace = test.workspace.clone();
    test.read(|tx| friction::effective_policy(tx, &workspace, kind))
}

fn policies(test: &mut TestWorkspace) -> Vec<friction::KindPolicy> {
    let workspace = test.workspace.clone();
    test.read(|tx| friction::policies(tx, &workspace))
}
