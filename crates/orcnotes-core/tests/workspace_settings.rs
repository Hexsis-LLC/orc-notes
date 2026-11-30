//! A workspace's tracking thresholds: drift after, friction after,
//! checkpoint every, and the checkpoint's minimum interval, each with a
//! default, changed only with the user's words, and each change recorded
//! (spec FR-016, FR-028, FR-039, AC-017; ADR 0010).

mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::types::UserSaid;
use orcnotes_core::workspace::{self, SettingsChange, Threshold, ThresholdChange};
use support::{TestWorkspace, start_session};

/// The user's words every threshold change in these tests records.
const WORDS: &str = "let entries drift for five lines";

mod given_a_new_workspace {
    use super::*;

    fn setup() -> TestWorkspace {
        TestWorkspace::new()
    }

    #[test]
    fn then_each_threshold_has_its_default() {
        let mut test = setup();
        let workspace = test.workspace.clone();

        let settings = test.read(|tx| workspace::settings(tx, &workspace));

        assert_eq!(
            (
                settings.drift_after(),
                settings.friction_after(),
                settings.checkpoint_every(),
                settings.checkpoint_min_interval_secs()
            ),
            (3, 3, 10, 1_200)
        );
    }

    #[test]
    fn then_each_threshold_is_marked_as_its_default() {
        let mut test = setup();
        let workspace = test.workspace.clone();

        let settings = test.read(|tx| workspace::settings(tx, &workspace));

        assert!(Threshold::ALL.iter().all(|t| settings.is_default(*t)));
    }
}

mod given_a_workspace_with_the_session_s1 {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "s1");
        test
    }

    mod when_drift_after_is_set_to_5_with_the_users_words {
        use super::*;

        fn act() -> (TestWorkspace, workspace::SettingsChanged) {
            let mut test = setup();
            let changed = test
                .test
                .store
                .write(|tx| set(tx, &test.workspace, &[drift_after(Some(5))], Some(WORDS)))
                .unwrap();
            (test, changed)
        }

        #[test]
        fn then_its_drift_after_is_5() {
            let (mut test, _) = act();
            let workspace = test.workspace.clone();
            let settings = test.read(|tx| workspace::settings(tx, &workspace));
            assert_eq!(settings.drift_after(), 5);
        }

        #[test]
        fn then_its_drift_after_is_no_longer_the_default() {
            let (mut test, _) = act();
            let workspace = test.workspace.clone();
            let settings = test.read(|tx| workspace::settings(tx, &workspace));
            assert!(!settings.is_default(Threshold::DriftAfter));
        }

        #[test]
        fn then_one_setting_event_records_the_change_with_the_users_words_and_session() {
            let (_, changed) = act();
            let events: Vec<_> = changed
                .events
                .iter()
                .map(|event| {
                    (
                        event.setting,
                        event.old,
                        event.new,
                        event.user_said.as_str(),
                        event.session.as_str(),
                    )
                })
                .collect();
            assert_eq!(
                events,
                [(Threshold::DriftAfter, None, Some(5), WORDS, "s1")]
            );
        }

        #[test]
        fn then_the_workspace_view_shows_the_users_words_beside_it() {
            let (mut test, _) = act();
            let workspace = test.workspace.clone();
            let views = test.read(|tx| workspace::threshold_views(tx, &workspace));
            let drift = views
                .iter()
                .find(|view| view.threshold == Threshold::DriftAfter)
                .unwrap();
            assert_eq!(
                drift
                    .last_change
                    .as_ref()
                    .map(|event| event.user_said.as_str()),
                Some(WORDS)
            );
        }
    }

    #[test]
    fn when_two_thresholds_are_set_then_one_event_is_recorded_for_each() {
        let mut test = setup();
        let workspace = test.workspace.clone();
        let changes = [
            drift_after(Some(5)),
            ThresholdChange::new(Threshold::CheckpointMinInterval, Some(1_800)),
        ];

        let changed = test.write(|tx| set(tx, &workspace, &changes, Some(WORDS)));

        let settings: Vec<Threshold> = changed.events.iter().map(|e| e.setting).collect();
        assert_eq!(
            settings,
            [Threshold::DriftAfter, Threshold::CheckpointMinInterval]
        );
    }

    mod when_drift_after_is_set_without_the_users_words {
        use super::*;

        fn act() -> (TestWorkspace, orcnotes_core::Error) {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let error = test.write_err(|tx| set(tx, &workspace, &[drift_after(Some(5))], None));
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().1.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_drift_after_keeps_its_default() {
            let (mut test, _) = act();
            let workspace = test.workspace.clone();
            let settings = test.read(|tx| workspace::settings(tx, &workspace));
            assert!(settings.is_default(Threshold::DriftAfter));
        }
    }

    #[test]
    fn when_drift_after_is_set_to_0_then_it_is_refused_as_invalid_input() {
        let mut test = setup();
        let workspace = test.workspace.clone();

        let error = test.write_err(|tx| set(tx, &workspace, &[drift_after(Some(0))], Some(WORDS)));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_the_default_drift_after_is_cleared_then_it_is_refused_as_no_change() {
        let mut test = setup();
        let workspace = test.workspace.clone();

        let error = test.write_err(|tx| set(tx, &workspace, &[drift_after(None)], Some(WORDS)));

        assert_eq!(error.code, ErrorCode::NoChange);
    }

    mod when_friction_after_is_set_to_its_default_of_3 {
        use super::*;

        fn act() -> (TestWorkspace, orcnotes_core::Error) {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let error = test.write_err(|tx| {
                set(
                    tx,
                    &workspace,
                    &[ThresholdChange::new(Threshold::FrictionAfter, Some(3))],
                    Some(WORDS),
                )
            });
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_no_change() {
            assert_eq!(act().1.code, ErrorCode::NoChange);
        }

        #[test]
        fn then_no_setting_event_is_recorded() {
            let (mut test, _) = act();
            assert_eq!(setting_events(&mut test), 0);
        }

        #[test]
        fn then_friction_after_stays_the_default() {
            let (mut test, _) = act();
            let workspace = test.workspace.clone();
            let settings = test.read(|tx| workspace::settings(tx, &workspace));
            assert!(settings.is_default(Threshold::FrictionAfter));
        }
    }

    #[test]
    fn when_the_idle_after_rule_is_set_without_the_users_words_then_it_is_set() {
        let mut test = setup();
        let workspace = test.workspace.clone();
        let rule = orcnotes_core::types::StalenessRule::from_secs(86_400).unwrap();
        let change = SettingsChange {
            idle_after: Some(Some(rule)),
            ..Default::default()
        };

        let changed = test.write(|tx| {
            let acting = orcnotes_core::session::find(tx, &workspace, "s1")?;
            workspace::set_settings(tx, &workspace, &acting, &change)
        });

        assert_eq!(changed.workspace.idle_after, Some(rule));
    }
}

mod given_drift_after_set_to_5 {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        test.write(|tx| set(tx, &workspace, &[drift_after(Some(5))], Some(WORDS)));
        test
    }

    mod when_it_is_cleared {
        use super::*;

        const CLEAR_WORDS: &str = "go back to the default";

        fn act() -> (TestWorkspace, workspace::SettingsChanged) {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let changed =
                test.write(|tx| set(tx, &workspace, &[drift_after(None)], Some(CLEAR_WORDS)));
            (test, changed)
        }

        #[test]
        fn then_drift_after_is_3_again() {
            let (mut test, _) = act();
            let workspace = test.workspace.clone();
            let settings = test.read(|tx| workspace::settings(tx, &workspace));
            assert_eq!(settings.drift_after(), 3);
        }

        #[test]
        fn then_drift_after_is_the_default() {
            let (mut test, _) = act();
            let workspace = test.workspace.clone();
            let settings = test.read(|tx| workspace::settings(tx, &workspace));
            assert!(settings.is_default(Threshold::DriftAfter));
        }

        #[test]
        fn then_the_event_records_5_as_the_old_value_and_the_default_as_the_new() {
            let (_, changed) = act();
            let values: Vec<_> = changed.events.iter().map(|e| (e.old, e.new)).collect();
            assert_eq!(values, [(Some(5), None)]);
        }
    }

    mod when_it_is_set_to_5_again {
        use super::*;

        fn act() -> (TestWorkspace, orcnotes_core::Error) {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let error =
                test.write_err(|tx| set(tx, &workspace, &[drift_after(Some(5))], Some(WORDS)));
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_no_change() {
            assert_eq!(act().1.code, ErrorCode::NoChange);
        }

        #[test]
        fn then_no_second_event_is_recorded() {
            let (mut test, _) = act();
            let count: i64 = test.read(|tx| {
                Ok(
                    tx.query_row("SELECT COUNT(*) FROM workspace_setting_events", [], |row| {
                        row.get(0)
                    })?,
                )
            });
            assert_eq!(count, 1);
        }
    }

    mod when_it_stays_5_and_friction_after_changes {
        use super::*;

        fn act() -> (TestWorkspace, orcnotes_core::Error) {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let changes = [
                drift_after(Some(5)),
                ThresholdChange::new(Threshold::FrictionAfter, Some(4)),
            ];
            let error = test.write_err(|tx| set(tx, &workspace, &changes, Some(WORDS)));
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_no_change() {
            assert_eq!(act().1.code, ErrorCode::NoChange);
        }

        #[test]
        fn then_the_refusal_names_only_the_drift_after_flag() {
            let details = act().1.details.unwrap();
            assert_eq!(details["flags"], serde_json::json!(["--drift-after"]));
        }

        #[test]
        fn then_friction_after_keeps_its_default() {
            let (mut test, _) = act();
            let workspace = test.workspace.clone();
            let settings = test.read(|tx| workspace::settings(tx, &workspace));
            assert!(settings.is_default(Threshold::FrictionAfter));
        }
    }
}

mod given_an_idle_after_rule_of_3_days {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        start_session(&mut test, "s1");
        let workspace = test.workspace.clone();
        test.write(|tx| {
            let acting = orcnotes_core::session::find(tx, &workspace, "s1")?;
            let change = SettingsChange {
                idle_after: Some(Some(three_days())),
                ..Default::default()
            };
            workspace::set_settings(tx, &workspace, &acting, &change)
        });
        test
    }

    mod when_it_is_set_to_3_days_again_and_checkpoint_every_changes {
        use super::*;

        fn act() -> (TestWorkspace, orcnotes_core::Error) {
            let mut test = setup();
            let workspace = test.workspace.clone();
            let error = test.write_err(|tx| {
                let acting = orcnotes_core::session::find(tx, &workspace, "s1")?;
                let change = SettingsChange {
                    idle_after: Some(Some(three_days())),
                    thresholds: vec![ThresholdChange::new(Threshold::CheckpointEvery, Some(20))],
                    user_said: Some(UserSaid::new(WORDS).unwrap()),
                };
                workspace::set_settings(tx, &workspace, &acting, &change)
            });
            (test, error)
        }

        #[test]
        fn then_it_is_refused_as_no_change() {
            assert_eq!(act().1.code, ErrorCode::NoChange);
        }

        #[test]
        fn then_the_refusal_names_only_the_idle_after_flag() {
            let details = act().1.details.unwrap();
            assert_eq!(details["flags"], serde_json::json!(["--idle-after"]));
        }

        #[test]
        fn then_checkpoint_every_keeps_its_default() {
            let (mut test, _) = act();
            let workspace = test.workspace.clone();
            let settings = test.read(|tx| workspace::settings(tx, &workspace));
            assert!(settings.is_default(Threshold::CheckpointEvery));
        }
    }

    #[test]
    fn when_it_is_set_to_2_days_and_checkpoint_every_changes_then_both_change() {
        let mut test = setup();
        let workspace = test.workspace.clone();
        let two_days = orcnotes_core::types::StalenessRule::from_secs(172_800).unwrap();

        let changed = test.write(|tx| {
            let acting = orcnotes_core::session::find(tx, &workspace, "s1")?;
            let change = SettingsChange {
                idle_after: Some(Some(two_days)),
                thresholds: vec![ThresholdChange::new(Threshold::CheckpointEvery, Some(20))],
                user_said: Some(UserSaid::new(WORDS).unwrap()),
            };
            workspace::set_settings(tx, &workspace, &acting, &change)
        });

        assert_eq!(
            (changed.idle_changed, changed.events.len()),
            (true, 1),
            "{changed:?}"
        );
    }
}

mod given_the_users_words {
    use super::*;

    #[test]
    fn when_they_are_blank_then_they_are_refused_as_invalid_input() {
        let error = UserSaid::new("   ").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}

mod given_a_threshold_value_as_text {
    use super::*;

    #[test]
    fn when_drift_after_is_parsed_from_a_word_then_it_is_refused_as_invalid_input() {
        let error = Threshold::DriftAfter.parse("five").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_the_checkpoint_minimum_interval_is_parsed_from_30m_then_it_is_1800_seconds() {
        assert_eq!(
            Threshold::CheckpointMinInterval.parse("30m").unwrap(),
            1_800
        );
    }

    #[test]
    fn when_the_checkpoint_minimum_interval_is_parsed_from_0s_then_it_is_refused_as_invalid_input()
    {
        let error = Threshold::CheckpointMinInterval.parse("0s").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}

/// An idle-after rule of three days.
fn three_days() -> orcnotes_core::types::StalenessRule {
    orcnotes_core::types::StalenessRule::from_secs(259_200).unwrap()
}

/// A change of drift after to `value`, or back to the default.
fn drift_after(value: Option<i64>) -> ThresholdChange {
    ThresholdChange::new(Threshold::DriftAfter, value)
}

/// Changes `changes` in the session s1, with `words` as the user's words.
fn set(
    tx: &rusqlite::Transaction<'_>,
    workspace: &orcnotes_core::workspace::Workspace,
    changes: &[ThresholdChange],
    words: Option<&str>,
) -> orcnotes_core::Result<workspace::SettingsChanged> {
    let acting = orcnotes_core::session::find(tx, workspace, "s1")?;
    let change = SettingsChange {
        idle_after: None,
        thresholds: changes.to_vec(),
        user_said: words.map(|words| UserSaid::new(words).unwrap()),
    };
    workspace::set_settings(tx, workspace, &acting, &change)
}

/// The number of workspace setting events in the database.
fn setting_events(test: &mut TestWorkspace) -> i64 {
    test.read(|tx| {
        Ok(
            tx.query_row("SELECT COUNT(*) FROM workspace_setting_events", [], |row| {
                row.get(0)
            })?,
        )
    })
}
