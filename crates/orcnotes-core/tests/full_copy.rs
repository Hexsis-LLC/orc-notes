//! When this machine records full copies of its work, what it asks the sync
//! service to drop, and what it then empties (prune-old-work FR-005 to
//! FR-007).

mod support;

use orcnotes_core::detect::Locator;
use orcnotes_core::sync::full_copy::{
    self, Ask, Behind, Gate, HeldBack, JOINS_A_ROUND, READERS_JUDGED_AT_SCHEMA, READERS_SINCE,
    REMOVAL_STARTS_A_ROUND_EVERY, ROUND_EVERY, STARTS_A_ROUND,
};
use orcnotes_core::sync::outbox;
use orcnotes_core::sync::settings::{Connection, Machine, Service};
use orcnotes_core::workspace::InitSource;
use serde_json::{Value, json};
use support::TestWorkspace;

const DAY: i64 = 24 * 60 * 60;

mod given_a_workspace_with_one_change_too_few_for_a_round {
    use super::*;

    #[test]
    fn when_a_round_is_looked_for_then_none_is_recorded() {
        let mut test = sender();
        change(&mut test, "test", STARTS_A_ROUND - 1);

        assert_eq!(round(&mut test), None);
    }

    #[test]
    fn when_one_more_is_made_then_a_round_copies_it() {
        let mut test = sender();
        change(&mut test, "test", STARTS_A_ROUND - 1);
        change(&mut test, "test", 1);

        round(&mut test);

        assert_eq!(copied(&mut test), ["test"]);
    }
}

mod given_a_small_workspace_beside_one_that_starts_a_round {
    use super::*;

    fn act(changes: u64) -> Vec<String> {
        let mut test = sender();
        add_workspace(&mut test, "small", &InitSource::Empty);
        change(&mut test, "test", STARTS_A_ROUND);
        change(&mut test, "small", changes);
        round(&mut test);
        copied(&mut test)
    }

    #[test]
    fn when_it_has_one_change_too_few_then_it_is_left_out() {
        assert!(!act(JOINS_A_ROUND - 1).contains(&"small".to_owned()));
    }

    #[test]
    fn when_it_has_just_enough_changes_then_it_is_copied_too() {
        assert!(act(JOINS_A_ROUND).contains(&"small".to_owned()));
    }

    #[test]
    fn when_no_workspace_starts_a_round_then_it_waits() {
        let mut test = sender();
        add_workspace(&mut test, "small", &InitSource::Empty);
        change(&mut test, "test", STARTS_A_ROUND - 1);
        change(&mut test, "small", JOINS_A_ROUND);

        assert_eq!(round(&mut test), None);
    }
}

mod given_a_round_recorded_a_while_ago_and_enough_changes_since {
    use super::*;

    fn act(ago: i64) -> Option<usize> {
        let mut test = after_a_round();
        change(&mut test, "test", STARTS_A_ROUND);
        age(&mut test, "$.recorded_at", ago);
        round(&mut test)
    }

    #[test]
    fn when_it_was_a_minute_less_than_a_day_then_no_round_is_recorded() {
        assert_eq!(act(DAY - 60), None);
    }

    #[test]
    fn when_it_was_a_day_then_a_round_is_recorded() {
        assert_eq!(act(DAY), Some(1));
    }
}

mod given_deleted_work_that_is_due {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        delete_entry(&mut test, 14 * DAY);
        test
    }

    #[test]
    fn when_a_round_is_looked_for_then_it_is_removed() {
        let mut test = setup();
        round(&mut test);
        assert!(!holds_deleted(&mut test));
    }

    #[test]
    fn when_a_round_is_looked_for_then_the_workspace_it_went_from_is_copied() {
        let mut test = setup();
        round(&mut test);
        assert_eq!(copied(&mut test), ["test"]);
    }

    #[test]
    fn when_a_round_is_looked_for_then_the_copy_holds_none_of_it() {
        let mut test = setup();
        round(&mut test);
        assert_eq!(count(&mut test, "envelope LIKE '%zebra%'"), 0);
    }

    #[test]
    fn when_a_round_is_looked_for_then_another_workspace_with_enough_changes_is_copied_too() {
        let mut test = setup();
        add_workspace(&mut test, "small", &InitSource::Empty);
        change(&mut test, "small", JOINS_A_ROUND);

        round(&mut test);

        assert_eq!(copied(&mut test), ["small", "test"]);
    }

    #[test]
    fn when_a_round_is_looked_for_then_a_workspace_made_from_its_own_is_copied_too() {
        let mut test = setup();
        let (from, made) = (gid(&mut test, "test"), {
            add_workspace(&mut test, "made", &InitSource::Empty);
            gid(&mut test, "made")
        });
        let source = json!({"copy_from": {"gid": from}});
        record(
            &mut test,
            Some(&made),
            "workspace.create",
            json!({ "source": source }),
        );

        round(&mut test);

        assert_eq!(copied(&mut test), ["made", "test"]);
    }

    #[test]
    fn when_a_machine_is_on_an_older_release_then_it_stays() {
        let mut test = setup();
        full_copy::record_due(&mut test.test.store, &connection(Some("0.8.0"))).unwrap();
        assert!(holds_deleted(&mut test));
    }

    #[test]
    fn when_a_machine_is_on_an_older_release_then_that_machine_holds_it_back() {
        let held = setup().read(|tx| full_copy::held_back(tx, &connection(Some("0.8.0"))));
        assert!(matches!(held, Some(HeldBack::Machines { .. })), "{held:?}");
    }

    #[test]
    fn when_a_workspace_starts_a_round_too_then_it_goes_in_that_round() {
        let mut test = setup();
        change(&mut test, "test", STARTS_A_ROUND);

        round(&mut test);

        assert!(!holds_deleted(&mut test));
    }
}

mod given_deleted_work_a_minute_too_new_to_go {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = TestWorkspace::new();
        delete_entry(&mut test, 14 * DAY - 60);
        test
    }

    #[test]
    fn when_a_round_is_looked_for_then_none_is_recorded() {
        assert_eq!(round(&mut setup()), None);
    }

    #[test]
    fn when_another_change_starts_a_round_then_it_stays() {
        let mut test = setup();
        change(&mut test, "test", STARTS_A_ROUND);

        round(&mut test).expect("a round");

        assert!(holds_deleted(&mut test));
    }
}

mod given_deleted_work_due_since_a_round {
    use super::*;

    /// A look `ago` seconds after the last round, with `changes` since.
    fn act(ago: i64, changes: u64) -> TestWorkspace {
        let mut test = recorded(TestWorkspace::new());
        delete_entry(&mut test, 14 * DAY);
        change(&mut test, "test", changes);
        age(&mut test, "$.recorded_at", ago);
        round(&mut test);
        test
    }

    #[test]
    fn when_the_round_is_a_minute_too_new_for_a_removal_then_it_stays() {
        let mut test = act(REMOVAL_STARTS_A_ROUND_EVERY - 60, 0);
        assert!(holds_deleted(&mut test));
    }

    #[test]
    fn when_the_round_is_just_old_enough_for_a_removal_then_it_is_removed() {
        let mut test = act(REMOVAL_STARTS_A_ROUND_EVERY, 0);
        assert!(!holds_deleted(&mut test));
    }

    #[test]
    fn when_many_changes_start_a_round_a_day_later_then_it_is_removed() {
        let mut test = act(ROUND_EVERY, STARTS_A_ROUND);
        assert!(!holds_deleted(&mut test));
    }

    #[test]
    fn when_many_changes_wait_for_the_day_to_pass_then_it_stays() {
        let mut test = act(ROUND_EVERY - 60, STARTS_A_ROUND);
        assert!(holds_deleted(&mut test));
    }
}

mod given_deleted_work_that_is_due_and_a_round_the_service_refused {
    use super::*;

    /// A look a day after the service refused the round, saying `details`.
    fn act(code: &str, details: Option<Value>) -> TestWorkspace {
        let mut test = recorded(TestWorkspace::new());
        send(&mut test);
        let asked = ask(&mut test).expect("an ask");
        let to = connection(None);
        full_copy::refuse(
            &mut test.test.store,
            &to,
            &asked,
            code,
            "",
            details.as_ref(),
        )
        .unwrap();
        delete_entry(&mut test, 14 * DAY);
        age(&mut test, "$.recorded_at", REMOVAL_STARTS_A_ROUND_EVERY);
        round(&mut test);
        test
    }

    #[test]
    fn when_a_new_round_may_do_then_it_is_removed_in_it() {
        assert!(!holds_deleted(&mut act("REPLACED_COPY_MISSING", None)));
    }

    #[test]
    fn when_no_new_round_would_do_then_it_stays() {
        let gone = json!({"workspace": "a-workspace-that-is-gone"});
        let mut test = act("REPLACED_NEEDS_COPY", Some(gone));
        assert!(holds_deleted(&mut test));
    }
}

/// As when the machine connects to another service before its copies went,
/// which drops what it hadn't sent and counts on from what it had.
mod given_a_round_dropped_by_a_connect_to_another_service {
    use super::*;

    #[test]
    fn when_it_is_back_a_day_later_then_a_round_is_recorded_again() {
        let mut test = sender();
        change(&mut test, "test", STARTS_A_ROUND);
        send(&mut test);
        round(&mut test).expect("a round");
        test.write(|tx| outbox::settle_backlog(tx, &outbox::Backlog::Fresh));
        age(&mut test, "$.recorded_at", DAY);

        assert_eq!(round(&mut test), Some(1));
    }
}

/// As when a connect to another service dropped the parts not sent yet.
mod given_only_the_first_part_of_a_machine_share {
    use super::*;

    #[test]
    fn when_a_round_is_looked_for_then_it_is_recorded() {
        let mut test = sender();
        let part = json!({"part": 1, "parts": 3, "text": "{\"kind\":\"machine.snap"});
        record(&mut test, None, "operation.part", part);
        test.write(|tx| {
            let names_itself =
                "UPDATE sync_outbox SET envelope = json_set(envelope, '$.body.of', op)";
            Ok(tx.execute(names_itself, [])?)
        });
        change(&mut test, "test", STARTS_A_ROUND);

        assert_eq!(round(&mut test), Some(1));
    }
}

mod given_changes_that_a_round_already_copied {
    use super::*;

    #[test]
    fn when_a_day_has_passed_then_they_start_no_other_round() {
        let mut test = after_a_round();
        change(&mut test, "test", STARTS_A_ROUND - 10);
        age(&mut test, "$.recorded_at", DAY);

        assert_eq!(round(&mut test), None);
    }

    /// The last round left the small workspace out, so what it had then
    /// still counts.
    #[test]
    fn when_a_workspace_it_left_out_reaches_the_limit_then_a_round_is_recorded() {
        let mut test = sender();
        add_workspace(&mut test, "small", &InitSource::Empty);
        change(&mut test, "small", JOINS_A_ROUND - 1);
        change(&mut test, "test", STARTS_A_ROUND);
        round(&mut test);
        change(&mut test, "small", STARTS_A_ROUND - JOINS_A_ROUND + 1);
        age(&mut test, "$.recorded_at", DAY);

        assert_eq!(round(&mut test), Some(1));
    }
}

/// The app looks every 15 seconds, and a look reads the whole outbox.
mod given_changes_enough_for_a_round_only_together {
    use super::*;

    const HALF: u64 = STARTS_A_ROUND / 2;

    /// Two workspaces with half of a round's changes each, looked at once.
    fn looked_at() -> TestWorkspace {
        let mut test = sender();
        add_workspace(&mut test, "small", &InitSource::Empty);
        change(&mut test, "test", HALF);
        change(&mut test, "small", HALF);
        assert_eq!(round(&mut test), None);
        test
    }

    /// They'd be enough if they were counted.
    #[test]
    fn when_neither_can_have_reached_the_limit_since_then_they_are_not_counted_again() {
        let mut test = looked_at();
        let (small, large) = (gid(&mut test, "small"), gid(&mut test, "test"));
        test.write(|tx| {
            let moved = "UPDATE sync_outbox SET workspace = ?2 WHERE workspace = ?1";
            Ok(tx.execute(moved, [small, large])?)
        });

        assert_eq!(round(&mut test), None);
    }

    #[test]
    fn when_one_reaches_the_limit_then_a_round_is_recorded() {
        let mut test = looked_at();
        change(&mut test, "test", HALF);

        assert_eq!(round(&mut test), Some(2));
    }
}

/// The share replaces a change of a global instruction, which may have made
/// something due in the session's workspace, so that one is copied too.
mod given_a_small_workspace_whose_session_changed_something_global {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = sender();
        add_workspace(&mut test, "small", &InitSource::Empty);
        change(&mut test, "test", STARTS_A_ROUND);
        test
    }

    #[test]
    fn when_a_round_is_recorded_then_it_is_copied() {
        let mut test = setup();
        change_global(&mut test, "small");
        round(&mut test);

        assert!(copied(&mut test).contains(&"small".to_owned()));
    }

    #[test]
    fn when_it_was_by_settling_friction_then_it_is_copied() {
        let mut test = setup();
        let gid = gid(&mut test, "small");
        record(&mut test, Some(&gid), "friction.settle", json!({}));
        round(&mut test);

        assert!(copied(&mut test).contains(&"small".to_owned()));
    }

    #[test]
    fn when_an_earlier_round_copied_it_since_then_it_is_left_out() {
        let mut test = setup();
        change_global(&mut test, "small");
        round(&mut test);
        change(&mut test, "test", STARTS_A_ROUND);
        age(&mut test, "$.recorded_at", DAY);

        assert_eq!(round(&mut test), Some(1));
    }
}

/// A machine that hasn't read that far makes a workspace from the one it was
/// made from, so dropping that one's changes needs a copy of both.
mod given_small_workspaces_made_one_from_the_other {
    use super::*;

    fn setup(padding: usize) -> TestWorkspace {
        let mut test = sender();
        for (name, from) in [("child", "test"), ("grandchild", "child")] {
            add_workspace(&mut test, name, &InitSource::Empty);
            let (made, from) = (gid(&mut test, name), gid(&mut test, from));
            let source = json!({"copy_from": {"gid": from, "was": "x".repeat(padding)}});
            record(
                &mut test,
                Some(&made),
                "workspace.create",
                json!({ "source": source }),
            );
        }
        change(&mut test, "test", STARTS_A_ROUND);
        test
    }

    #[test]
    fn when_the_first_is_copied_then_they_all_are() {
        let mut test = setup(0);
        round(&mut test);

        assert_eq!(copied(&mut test), ["child", "grandchild", "test"]);
    }

    #[test]
    fn when_their_making_was_sent_in_parts_then_they_are_all_copied() {
        let mut test = setup(outbox::SPLIT_OVER);
        test.write(|tx| outbox::split_oversized(tx, THIS));
        round(&mut test);

        assert_eq!(copied(&mut test), ["child", "grandchild", "test"]);
    }
}

mod given_a_round {
    use super::*;

    #[test]
    fn then_the_copy_follows_the_share_which_follows_every_change() {
        let mut test = after_a_round();
        let kinds = kinds_after(&mut test, STARTS_A_ROUND as i64);

        assert_eq!(kinds[..2], ["machine.snapshot", "workspace.snapshot"]);
    }

    /// A copy says neither, so another machine would lose it otherwise.
    #[test]
    fn then_where_the_workspace_is_follows_its_copy() {
        let mut test = after_a_round();
        let kinds = kinds_after(&mut test, STARTS_A_ROUND as i64);

        assert!(
            kinds[2..].contains(&"workspace.locate".to_owned()),
            "{kinds:?}"
        );
    }
}

mod given_the_versions_other_machines_report {
    use super::*;

    fn act(version: Option<&str>) -> Gate {
        full_copy::gate(&connection(version))
    }

    fn behind(version: Option<&str>) -> Gate {
        Gate::Machines(vec![Behind {
            name: "box".to_owned(),
            version: version.map(str::to_owned),
        }])
    }

    #[test]
    fn when_one_runs_the_first_release_that_reads_copies_then_the_gate_is_open() {
        assert_eq!(act(Some(READERS_SINCE)), Gate::Open);
    }

    #[test]
    fn when_one_runs_the_release_before_it_then_it_is_closed() {
        assert_eq!(act(Some("0.9.9")), behind(Some("0.9.9")));
    }

    #[test]
    fn when_one_has_never_connected_then_it_is_closed() {
        assert_eq!(act(None), behind(None));
    }

    #[test]
    fn when_one_reports_no_version_that_can_be_read_then_it_is_closed() {
        assert_eq!(act(Some("dev")), behind(Some("dev")));
    }
}

mod given_a_service_that_drops_nothing {
    use super::*;

    fn act(drops: Option<bool>) -> Gate {
        full_copy::gate(&Connection {
            drops_replaced: drops,
            ..connection(Some(READERS_SINCE))
        })
    }

    #[test]
    fn when_it_said_so_then_the_gate_is_closed() {
        assert_eq!(act(Some(false)), Gate::OldService);
    }

    #[test]
    fn when_it_has_not_been_asked_yet_then_the_gate_is_not_open() {
        assert_eq!(act(None), Gate::Unknown);
    }
}

mod given_a_round_due_and_a_machine_on_an_older_release {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = sender();
        change(&mut test, "test", STARTS_A_ROUND);
        test
    }

    #[test]
    fn when_a_round_is_looked_for_then_none_is_recorded() {
        let mut test = setup();
        let recorded = full_copy::record_due(&mut test.test.store, &connection(Some("0.8.0")));

        assert_eq!(recorded.unwrap(), None);
    }

    #[test]
    fn then_that_machine_is_what_holds_it_back() {
        let mut test = setup();
        let held = test.read(|tx| full_copy::held_back(tx, &connection(Some("0.8.0"))));

        let machines = vec![Behind {
            name: "box".to_owned(),
            version: Some("0.8.0".to_owned()),
        }];
        assert_eq!(held, Some(HeldBack::Machines { machines }));
    }
}

mod given_no_round_due {
    use super::*;

    #[test]
    fn when_a_machine_is_on_an_older_release_then_nothing_is_held_back() {
        let mut test = sender();
        change(&mut test, "test", STARTS_A_ROUND - 1);
        let held = test.read(|tx| full_copy::held_back(tx, &connection(Some("0.8.0"))));

        assert_eq!(held, None);
    }
}

mod given_a_round_not_sent_whole {
    use super::*;

    #[test]
    fn then_there_is_no_ask() {
        let mut test = after_a_round();
        test.write(|tx| {
            tx.execute(
                "UPDATE sync_outbox SET sent_at = 't' WHERE kind <> 'workspace.snapshot'",
                [],
            )?;
            Ok(())
        });

        assert_eq!(ask(&mut test), None);
    }
}

mod given_a_round_sent {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = after_a_round();
        send(&mut test);
        test
    }

    #[test]
    fn then_the_ask_names_where_the_copy_and_the_share_are() {
        let mut test = setup();
        let workspace = gid(&mut test, "test");
        let share = STARTS_A_ROUND + 1;

        assert_eq!(
            serde_json::to_value(ask(&mut test).unwrap()).unwrap(),
            json!({
                "copies": [{"workspace": workspace, "first": share + 1, "last": share + 1}],
                "machine": {"first": share, "last": share},
            })
        );
    }

    #[test]
    fn when_a_machine_on_an_older_release_joins_then_there_is_no_ask() {
        let mut test = setup();
        let asked = test.read(|tx| full_copy::next_ask(tx, &connection(Some("0.8.0"))));

        assert_eq!(asked, None);
    }

    #[test]
    fn when_the_workspace_is_no_longer_here_then_the_ask_leaves_it_out() {
        let mut test = setup();
        test.write(|tx| {
            tx.execute("UPDATE workspaces SET gid = 'another'", [])?;
            Ok(())
        });

        assert_eq!(ask(&mut test).unwrap().copies, []);
    }

    /// The service still holds the making of a workspace deleted here until
    /// it takes the delete, and refuses an ask that leaves its copy out.
    #[test]
    fn when_a_workspaces_delete_is_not_sent_yet_then_the_ask_waits_for_it() {
        let mut test = setup();
        record(&mut test, Some("another"), "workspace.delete", json!({}));
        let waiting = ask(&mut test);
        send(&mut test);

        assert_eq!((waiting.is_some(), ask(&mut test).is_some()), (false, true));
    }

    mod when_the_service_confirms {
        use super::*;

        fn act() -> TestWorkspace {
            let mut test = setup();
            confirm(&mut test);
            test
        }

        #[test]
        fn then_the_changes_before_the_copy_are_emptied() {
            let mut test = act();
            assert_eq!(
                count(
                    &mut test,
                    "machine_seq <= 2000 AND kind <> 'operation.erased'"
                ),
                0
            );
        }

        #[test]
        fn then_the_latest_copy_stays_whole() {
            let mut test = act();
            assert_eq!(count(&mut test, "kind = 'workspace.snapshot'"), 1);
        }

        #[test]
        fn then_each_keeps_its_place_and_its_id() {
            let mut before = setup();
            let expected = places(&mut before);
            confirm(&mut before);

            assert_eq!(places(&mut before), expected);
        }

        #[test]
        fn then_no_operation_holds_their_text() {
            let mut test = act();
            assert_eq!(count(&mut test, &format!("envelope LIKE '%{TEXT}%'")), 0);
        }

        /// SQLite may keep a few in the unused part of a page.
        #[test]
        fn then_the_database_files_hold_almost_none_of_their_text() {
            let test = act();
            let left = times_in_files(&test, TEXT);
            assert!(left < 20, "{left} of {STARTS_A_ROUND}");
        }

        #[test]
        fn then_it_asks_again_only_after_a_day() {
            let mut test = act();
            age(&mut test, "$.confirmed_at", DAY - 60);
            let early = ask(&mut test);
            age(&mut test, "$.confirmed_at", DAY);

            assert_eq!((early.is_some(), ask(&mut test).is_some()), (false, true));
        }

        #[test]
        fn when_the_service_then_loses_something_then_it_asks_again_once_it_is_sent() {
            let mut test = act();
            test.write(|tx| outbox::resend_from(tx, THIS, 1500));
            let waiting = ask(&mut test);
            send(&mut test);

            assert_eq!((waiting.is_some(), ask(&mut test).is_some()), (false, true));
        }
    }

    /// The service was restored while the answer was on its way.
    #[test]
    fn when_it_loses_something_before_the_confirmation_is_kept_then_nothing_is_emptied() {
        let mut test = setup();
        let asked = ask(&mut test).unwrap();
        test.write(|tx| outbox::resend_from(tx, THIS, 1500));
        full_copy::confirm(&mut test.test.store, &connection(None), &asked).unwrap();

        assert_eq!(count(&mut test, "kind = 'operation.erased'"), 0);
    }
}

mod given_operations_a_copy_does_not_replace {
    use super::*;

    fn act(label: Option<&str>, kind: &str) -> i64 {
        let mut test = sender();
        record(&mut test, label, kind, json!({}));
        change(&mut test, "test", STARTS_A_ROUND);
        round(&mut test);
        send(&mut test);
        confirm(&mut test);
        count(&mut test, &format!("machine_seq = 1 AND kind = '{kind}'"))
    }

    #[test]
    fn when_the_service_confirms_then_another_workspaces_change_stays() {
        assert_eq!(act(Some("another"), "log.add"), 1);
    }

    #[test]
    fn when_the_service_confirms_then_a_machines_name_stays() {
        assert_eq!(act(None, "machine.add"), 1);
    }

    #[test]
    fn when_the_service_confirms_then_a_workspaces_delete_stays() {
        assert_eq!(act(Some("another"), "workspace.delete"), 1);
    }
}

mod given_operations_emptied_a_while_ago {
    use super::*;

    fn act(ago: i64) -> i64 {
        let mut test = after_a_round();
        send(&mut test);
        confirm(&mut test);
        age(&mut test, "$.emptied[0].at", ago);
        age(&mut test, "$.confirmed_at", DAY);
        confirm(&mut test);
        count(&mut test, "kind = 'operation.erased'")
    }

    #[test]
    fn when_it_was_a_minute_less_than_30_days_then_they_stay() {
        assert_eq!(act(30 * DAY - 60), STARTS_A_ROUND as i64);
    }

    #[test]
    fn when_it_was_30_days_then_they_are_deleted() {
        assert_eq!(act(30 * DAY), 0);
    }

    /// As after the clock is set back.
    #[test]
    fn when_it_was_at_a_time_still_to_come_then_they_stay() {
        assert_eq!(act(-DAY), STARTS_A_ROUND as i64);
    }
}

/// Each round's rows go 30 days after it, whatever came since.
#[test]
fn given_two_rounds_emptied_when_only_the_first_was_30_days_ago_then_only_its_rows_are_deleted() {
    let mut test = after_a_round();
    send(&mut test);
    confirm(&mut test);
    change(&mut test, "test", STARTS_A_ROUND);
    age(&mut test, "$.recorded_at", DAY);
    round(&mut test).expect("a second round");
    send(&mut test);
    age(&mut test, "$.confirmed_at", DAY);
    confirm(&mut test);
    let second = format!("machine_seq > {STARTS_A_ROUND} AND kind = 'operation.erased'");
    let emptied = count(&mut test, &second);

    age(&mut test, "$.emptied[0].at", 30 * DAY);
    age(&mut test, "$.confirmed_at", DAY);
    confirm(&mut test);

    let first = format!("machine_seq <= {STARTS_A_ROUND}");
    let left = (count(&mut test, &first), count(&mut test, &second));
    assert_eq!(left, (0, emptied));
}

mod given_an_ask_the_service_refused {
    use super::*;

    fn setup() -> TestWorkspace {
        let mut test = after_a_round();
        send(&mut test);
        let asked = ask(&mut test).unwrap();
        full_copy::refuse(
            &mut test.test.store,
            &connection(None),
            &asked,
            "REPLACED_MISMATCH",
            "That isn't one full copy.",
            None,
        )
        .unwrap();
        test
    }

    #[test]
    fn then_nothing_is_emptied() {
        assert_eq!(count(&mut setup(), "kind = 'operation.erased'"), 0);
    }

    #[test]
    fn then_it_is_not_asked_again() {
        assert_eq!(ask(&mut setup()), None);
    }

    #[test]
    fn then_the_refusal_is_what_holds_it_back() {
        let held = setup().read(|tx| full_copy::held_back(tx, &connection(Some(READERS_SINCE))));

        assert!(
            matches!(&held, Some(HeldBack::Refused { code, .. }) if code == "REPLACED_MISMATCH"),
            "{held:?}"
        );
    }

    /// When a new copy is due, for a round recorded `ago`.
    fn again_at(ago: i64) -> (Option<String>, String) {
        let mut test = setup();
        age(&mut test, "$.recorded_at", ago);
        let ready = connection(Some(READERS_SINCE));
        match test.read(|tx| full_copy::held_back(tx, &ready)) {
            Some(HeldBack::Refused { again_at, .. }) => (again_at, recorded_at(&mut test)),
            held => panic!("{held:?}"),
        }
    }

    #[test]
    fn when_its_round_is_an_hour_old_then_it_tries_again_a_day_after_the_round() {
        let (again_at, recorded_at) = again_at(60 * 60);
        assert_eq!(again_at, orcnotes_core::clock::later(&recorded_at, DAY));
    }

    /// The ask is repeated daily, so its refusal can come long after.
    #[test]
    fn when_its_round_is_days_old_then_no_time_is_left_to_wait_for() {
        assert_eq!(again_at(3 * DAY).0, None);
    }

    #[test]
    fn when_a_day_has_passed_then_a_new_round_copies_the_same_without_new_changes() {
        let mut test = setup();
        age(&mut test, "$.recorded_at", DAY);

        assert_eq!(round(&mut test), Some(1));
    }

    mod when_its_workspaces_are_gone_a_day_later {
        use super::*;

        fn act() -> TestWorkspace {
            let mut test = setup();
            test.write(|tx| Ok(tx.execute("UPDATE workspaces SET gid = 'another'", [])?));
            age(&mut test, "$.recorded_at", DAY);
            assert_eq!(round(&mut test), None);
            test
        }

        #[test]
        fn then_nothing_is_held_back() {
            let ready = connection(Some(READERS_SINCE));
            let held = act().read(|tx| full_copy::held_back(tx, &ready));
            assert_eq!(held, None);
        }

        #[test]
        fn then_there_is_no_ask() {
            assert_eq!(ask(&mut act()), None);
        }
    }
}

/// The words FR-006 fixes, and what a person can do about each.
mod given_what_holds_old_changes_back {
    use super::*;

    fn machines(machines: &[(&str, Option<&str>)]) -> String {
        said(&HeldBack::Machines {
            machines: machines
                .iter()
                .map(|(name, version)| Behind {
                    name: (*name).to_owned(),
                    version: version.map(str::to_owned),
                })
                .collect(),
        })
    }

    fn said(held: &HeldBack) -> String {
        format!("{} {}", held.why(), held.way_out(str::to_owned))
    }

    #[test]
    fn when_one_machine_is_behind_then_it_says_to_update_or_remove_it() {
        assert_eq!(
            machines(&[("box", Some("0.8.0"))]),
            "Old changes stay on the service until box updates Orc Notes. Update it to 0.10.0 or later, or, if it's gone, remove it from the service in its web UI."
        );
    }

    #[test]
    fn when_two_machines_are_behind_then_it_names_both() {
        assert_eq!(
            machines(&[("box", Some("0.8.0")), ("pc", Some("0.9.0"))]),
            "Old changes stay on the service until box and pc update Orc Notes. Update each to 0.10.0 or later, or remove any that's gone from the service in its web UI."
        );
    }

    #[test]
    fn when_one_has_never_connected_then_it_says_to_connect_or_remove_it() {
        assert_eq!(
            machines(&[("box", None)]),
            "Old changes stay on the service until box connects with Orc Notes 0.10.0 or later. Connect it, or, if it's gone, remove it from the service in its web UI."
        );
    }

    #[test]
    fn when_one_is_behind_and_one_never_connected_then_it_says_what_each_needs() {
        assert_eq!(
            machines(&[("box", Some("0.8.0")), ("vm", None)]),
            "Old changes stay on the service until box updates Orc Notes, and vm connects with Orc Notes 0.10.0 or later. Update box to 0.10.0 or later and connect vm, or remove any that's gone from the service in its web UI."
        );
    }

    #[test]
    fn when_the_service_is_older_then_it_says_so() {
        assert_eq!(
            said(&HeldBack::Service),
            "Old changes stay on the service until it's upgraded. Upgrade your sync service to 0.10.0 or later."
        );
    }

    #[test]
    fn when_the_refusal_is_for_good_then_it_says_what_the_next_try_waits_for() {
        let held = HeldBack::Refused {
            code: "REPLACED_NEEDS_COPY".to_owned(),
            message: "Name a copy.".to_owned(),
            again_at: None,
            for_good: true,
        };

        assert_eq!(
            held.way_out(str::to_owned),
            "Nothing is lost. The service still holds a workspace that was deleted here, so this machine tries again only once it has enough new changes."
        );
    }

    fn refused(again_at: Option<&str>) -> String {
        said(&HeldBack::Refused {
            code: "REPLACED_MISMATCH".to_owned(),
            message: "That isn't one full copy.".to_owned(),
            again_at: again_at.map(str::to_owned),
            for_good: false,
        })
    }

    #[test]
    fn when_the_service_refused_then_it_says_why_and_when_it_tries_again() {
        assert_eq!(
            refused(Some("tomorrow")),
            "The sync service refused to drop old changes (REPLACED_MISMATCH: That isn't one full copy). Nothing is lost. This machine tries again with a new copy after tomorrow."
        );
    }

    #[test]
    fn when_a_new_copy_is_due_already_then_it_says_it_tries_again_at_the_next_sync() {
        let said = refused(None);
        let end = "This machine tries again with a new copy at the next sync.";

        assert!(said.ends_with(end), "{said}");
    }
}

mod given_this_build {
    use super::*;

    /// A schema step changes what a full copy holds. Before raising the
    /// constant, check that `READERS_SINCE` still names a release that reads
    /// it, and raise that too if it doesn't.
    #[test]
    fn then_the_release_that_reads_its_copies_was_judged_at_its_schema() {
        assert_eq!(
            orcnotes_core::schema::SCHEMA_VERSION,
            READERS_JUDGED_AT_SCHEMA
        );
    }

    /// Main kept 0.8.0's version while full copies were built, and 0.9.0 was
    /// cut without them. A release that has them under any other earlier
    /// version would tell the other machines it can't read theirs.
    #[test]
    fn then_no_release_before_the_one_that_reads_copies_is_built_from_it() {
        use orcnotes_core::semver::Version;
        let version = orcnotes_core::VERSION;

        assert!(
            ["0.8.0", "0.9.0"].contains(&version)
                || Version::parse(version) >= Version::parse(READERS_SINCE),
            "{version}"
        );
    }
}

const THIS: &str = "0193a1b2-0000-7000-8000-000000000001";
const TEXT: &str = "Wrote the replaced line.";

/// This machine, the mac, on a service that drops what copies replace, with
/// the box, which last reported `version`.
fn connection(version: Option<&str>) -> Connection {
    let machine = |id: &str, name: &str, slot: u8, version: Option<&str>| Machine {
        id: id.to_owned(),
        name: name.to_owned(),
        slot,
        version: version.map(str::to_owned),
    };
    let this = machine(THIS, "mac", 1, None);
    Connection {
        service: Service {
            url: "https://sync.example".to_owned(),
            id: "service-a".to_owned(),
        },
        machine: this.clone(),
        machines: vec![this, machine("box-id", "box", 2, version)],
        connected_at: "2026-12-16T10:00:00.000Z".to_owned(),
        removed_at: None,
        machines_seq: None,
        drops_replaced: Some(true),
    }
}

/// A connected machine with the empty workspace `test`.
fn sender() -> TestWorkspace {
    TestWorkspace::with_source(InitSource::Empty)
}

/// [`sender`], with just enough changes for a round, which is recorded.
fn after_a_round() -> TestWorkspace {
    recorded(sender())
}

/// `test` with a round recorded, which changes of its workspace started.
fn recorded(mut test: TestWorkspace) -> TestWorkspace {
    change(&mut test, "test", STARTS_A_ROUND);
    round(&mut test).expect("a round");
    test
}

fn round(test: &mut TestWorkspace) -> Option<usize> {
    full_copy::record_due(&mut test.test.store, &connection(Some(READERS_SINCE))).unwrap()
}

fn ask(test: &mut TestWorkspace) -> Option<Ask> {
    test.read(|tx| full_copy::next_ask(tx, &connection(Some(READERS_SINCE))))
}

/// Keeps the service's confirmation of the ask that's due.
fn confirm(test: &mut TestWorkspace) {
    let asked = ask(test).expect("an ask");
    full_copy::confirm(&mut test.test.store, &connection(None), &asked).unwrap();
}

/// Marks everything in the outbox sent.
fn send(test: &mut TestWorkspace) {
    test.write(|tx| {
        tx.execute(
            "UPDATE sync_outbox SET sent_at = 't' WHERE sent_at IS NULL",
            [],
        )?;
        Ok(())
    });
}

fn add_workspace(test: &mut TestWorkspace, name: &str, source: &InitSource) {
    let locator = Locator::Named(name.to_owned());
    test.write(|tx| orcnotes_core::workspace::init(tx, &locator, None, source));
}

fn gid(test: &mut TestWorkspace, workspace: &str) -> String {
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT gid FROM workspaces WHERE name = ?1",
            [workspace],
            |row| row.get(0),
        )?)
    })
}

/// Records `count` made-up changes of the workspace `workspace`, as this
/// machine's.
fn change(test: &mut TestWorkspace, workspace: &str, count: u64) {
    let gid = gid(test, workspace);
    test.write(|tx| {
        for _ in 0..count {
            insert(tx, Some(&gid), "log.add", json!({ "text": TEXT }))?;
        }
        Ok(())
    });
}

/// Records a change of a global instruction by a session of the workspace
/// `workspace`.
fn change_global(test: &mut TestWorkspace, workspace: &str) {
    let locator = Locator::Named(workspace.to_owned());
    let gid = test.write(|tx| {
        let found = orcnotes_core::workspace::find(tx, &locator)?;
        orcnotes_core::session::start(tx, &found, "Builder", "claude-code")?;
        Ok(tx.query_row(
            "SELECT gid FROM sessions WHERE name = 'Builder'",
            [],
            |row| row.get::<_, String>(0),
        )?)
    });
    let session = json!({"gid": gid, "was": "Builder"});
    record(
        test,
        None,
        "instructions.add",
        json!({ "session": session }),
    );
}

fn record(test: &mut TestWorkspace, workspace: Option<&str>, kind: &str, body: Value) {
    test.write(|tx| insert(tx, workspace, kind, body));
}

/// Adds an operation of this machine's to the outbox, as a write does, with
/// only what a round reads of it.
fn insert(
    tx: &rusqlite::Connection,
    workspace: Option<&str>,
    kind: &str,
    body: Value,
) -> orcnotes_core::Result<()> {
    let key = format!("machine_seq:{THIS}");
    let seq: i64 = tx.query_row(
        "SELECT IFNULL(MAX(machine_seq), 0) + 1 FROM sync_outbox WHERE machine = ?1",
        [THIS],
        |row| row.get(0),
    )?;
    let op = orcnotes_core::sync::scope::new_gid();
    let envelope = json!({
        "v": 1, "op": op, "machine": THIS, "machine_seq": seq, "workspace": workspace,
        "schema": 1, "written_by": "0.8.0", "written_at": "t", "base_seq": 0,
        "kind": kind, "body": body,
    });
    tx.prepare_cached(
        "INSERT INTO sync_outbox (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 't')",
    )?
    .execute(rusqlite::params![
        op,
        THIS,
        seq,
        workspace,
        kind,
        envelope.to_string()
    ])?;
    tx.prepare_cached("INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, ?2)")?
        .execute([&key, &seq.to_string()])?;
    Ok(())
}

/// Adds an entry and deletes it, `ago` seconds ago, straight in the database,
/// so no operation holds its text.
fn delete_entry(test: &mut TestWorkspace, ago: i64) {
    let session = support::start_session(test, "deleter");
    support::ack_all(test, "deleter");
    support::add_done_entry(test, &session, "zebra", "work");
    test.write(|tx| {
        Ok(tx.execute(
            "UPDATE entries SET deleted_at = ?1 WHERE title = 'zebra'",
            [orcnotes_core::clock::seconds_ago(ago)],
        )?)
    });
}

/// Whether the entry of [`delete_entry`] is still here, to be restored.
fn holds_deleted(test: &mut TestWorkspace) -> bool {
    let sql = "SELECT EXISTS (SELECT 1 FROM entries WHERE title = 'zebra')";
    test.read(|tx| Ok(tx.query_row(sql, [], |row| row.get(0))?))
}

fn recorded_at(test: &mut TestWorkspace) -> String {
    let sql = "SELECT value ->> '$.recorded_at' FROM sync_state WHERE key = ?1";
    let key = full_copy::state_key(THIS);
    test.read(|tx| Ok(tx.query_row(sql, [key], |row| row.get(0))?))
}

/// How many times the database's files hold `text`.
fn times_in_files(test: &TestWorkspace, text: &str) -> usize {
    let files = std::fs::read_dir(test.test.dir.path()).unwrap();
    let files = files.map(|file| file.unwrap().path());
    files
        // SQLite's lock on the shared-memory file keeps Windows from reading
        // it; it holds page numbers only.
        .filter(|path| path.is_file() && !path.to_string_lossy().ends_with("-shm"))
        .map(|path| {
            let bytes = std::fs::read(path).unwrap();
            let found = bytes.windows(text.len());
            found.filter(|bytes| *bytes == text.as_bytes()).count()
        })
        .sum()
}

/// The names of the workspaces the last round copied, in order.
fn copied(test: &mut TestWorkspace) -> Vec<String> {
    test.read(|tx| {
        let mut stmt = tx.prepare(
            "SELECT DISTINCT w.name FROM sync_outbox o JOIN workspaces w ON w.gid = o.workspace
              WHERE o.kind = 'workspace.snapshot' ORDER BY w.name",
        )?;
        let names = stmt
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(names)
    })
}

fn kinds_after(test: &mut TestWorkspace, machine_seq: i64) -> Vec<String> {
    test.read(|tx| {
        let mut stmt =
            tx.prepare("SELECT kind FROM sync_outbox WHERE machine_seq > ?1 ORDER BY machine_seq")?;
        let kinds = stmt
            .query_map([machine_seq], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(kinds)
    })
}

/// Each operation's ID, `machine_seq`, and workspace, as its row and its
/// envelope name them.
fn places(test: &mut TestWorkspace) -> Vec<(String, i64, String)> {
    test.read(|tx| {
        let mut stmt = tx.prepare(
            "SELECT op || json_extract(envelope, '$.op'),
                    machine_seq + json_extract(envelope, '$.machine_seq'),
                    IFNULL(workspace, '') || IFNULL(json_extract(envelope, '$.workspace'), '')
               FROM sync_outbox ORDER BY id",
        )?;
        let places = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(places)
    })
}

fn count(test: &mut TestWorkspace, rows: &str) -> i64 {
    let sql = format!("SELECT COUNT(*) FROM sync_outbox WHERE {rows}");
    test.read(|tx| Ok(tx.query_row(&sql, [], |row| row.get(0))?))
}

/// Makes the time at `path` in what the machine knows about its copies
/// `seconds` ago.
fn age(test: &mut TestWorkspace, path: &str, seconds: i64) {
    let at = orcnotes_core::clock::seconds_ago(seconds);
    test.write(|tx| {
        tx.execute(
            "UPDATE sync_state SET value = json_set(value, ?2, ?3) WHERE key = ?1",
            [&full_copy::state_key(THIS), path, &at],
        )?;
        Ok(())
    });
}
