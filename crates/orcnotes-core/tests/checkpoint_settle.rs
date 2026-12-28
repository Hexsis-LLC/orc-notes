//! Settling checkpoint items: the write that clears an item's condition
//! settles it as `resolved` with the version or fog event that did it, and
//! `checkpoint settle` settles named items with an outcome their kind takes,
//! all or nothing, without counting a write (spec FR-035, FR-036, AC-034 to
//! AC-038; ADR 0010).

mod support;

use orcnotes_core::checkpoint::{
    self, Checkpoint, Item, ItemId, ItemKind, ItemState, Outcome, Settle, Settled,
};
use orcnotes_core::entry::{self, EntryEdit};
use orcnotes_core::link::LinkKind;
use orcnotes_core::log::{FollowUp, FollowUps};
use orcnotes_core::session::Session;
use orcnotes_core::session_work::{self, WriteOptions};
use orcnotes_core::types::{Reason, StalenessRule};
use orcnotes_core::workflow::{self, StatusChange};
use orcnotes_core::{Error, ErrorCode, Result, clock, fog, link, log};
use serde_json::json;
use support::{
    TestWorkspace, add_entry, log_write, next_step, record_friction, session_without_checkpoint,
    set_status_because, settle_checkpoints_by_sql, start_session,
};

const DAY: i64 = 86_400;

mod given_a_checkpoint_with_an_item_of_every_kind {
    use super::*;

    #[test]
    fn when_e1_gets_an_entry_level_change_then_its_entry_not_updated_item_is_resolved() {
        let (mut test, s1) = setup();
        let version = edit_body(&mut test, &s1, "e1");

        assert_eq!(
            settled(&mut test, ItemKind::EntryNotUpdated, "e1"),
            (
                Some(Outcome::Resolved),
                Some(json!({"entry": "e1", "version": version}))
            )
        );
    }

    #[test]
    fn when_another_entry_links_to_e1_then_its_entry_not_updated_item_stays_pending() {
        let (mut test, s1) = setup();
        write(
            &mut test,
            &s1,
            WriteOptions::on_entry("e4"),
            |tx, workspace| {
                link::link(tx, workspace, &s1, "e4", LinkKind::RelatedTo, "e1").map(|_| ())
            },
        );

        assert_eq!(
            state(&mut test, ItemKind::EntryNotUpdated, "e1"),
            ItemState::Pending
        );
    }

    #[test]
    fn when_e2_gets_a_new_next_step_then_its_drifting_item_is_resolved() {
        let (mut test, s1) = setup();
        next(&mut test, &s1, "e2");

        assert_eq!(
            settled(&mut test, ItemKind::Drifting, "e2").0,
            Some(Outcome::Resolved)
        );
    }

    #[test]
    fn when_e3_gets_a_next_step_then_its_next_step_missing_item_is_resolved() {
        let (mut test, s1) = setup();
        next(&mut test, &s1, "e3");

        assert_eq!(
            settled(&mut test, ItemKind::NextStepMissing, "e3").0,
            Some(Outcome::Resolved)
        );
    }

    #[test]
    fn when_e4_gets_a_new_next_step_then_its_next_step_stale_item_is_resolved() {
        let (mut test, s1) = setup();
        next(&mut test, &s1, "e4");

        assert_eq!(
            settled(&mut test, ItemKind::NextStepStale, "e4").0,
            Some(Outcome::Resolved)
        );
    }

    #[test]
    fn when_e4_body_changes_again_then_its_next_step_stale_item_stays_pending() {
        let (mut test, s1) = setup();
        edit_body(&mut test, &s1, "e4");

        assert_eq!(
            state(&mut test, ItemKind::NextStepStale, "e4"),
            ItemState::Pending
        );
    }

    #[test]
    fn when_e4_is_finished_then_its_next_step_stale_item_is_resolved() {
        let (mut test, s1) = setup();
        write(
            &mut test,
            &s1,
            WriteOptions::resolving("e4"),
            |tx, workspace| {
                set_status_because(tx, workspace, &s1, "e4", "dropped", "not needed").map(|_| ())
            },
        );

        assert_eq!(
            settled(&mut test, ItemKind::NextStepStale, "e4").0,
            Some(Outcome::Resolved)
        );
    }

    #[test]
    fn when_the_fog_item_is_dismissed_then_its_open_fog_item_is_resolved_with_the_event() {
        let (mut test, s1) = setup();
        write(
            &mut test,
            &s1,
            WriteOptions::on_fog("f1"),
            |tx, workspace| {
                fog::dismiss(tx, workspace, &s1, "f1", &reason("not needed")).map(|_| ())
            },
        );

        assert_eq!(
            settled(&mut test, ItemKind::OpenFog, "f1"),
            (
                Some(Outcome::Resolved),
                Some(json!({"fog": "f1", "event": "dismissed"}))
            )
        );
    }

    #[test]
    fn when_the_fog_item_is_retitled_then_its_open_fog_item_stays_pending() {
        let (mut test, s1) = setup();
        write(
            &mut test,
            &s1,
            WriteOptions::on_fog("f1"),
            |tx, workspace| fog::edit(tx, workspace, &s1, "Which database?", "f1").map(|_| ()),
        );

        assert_eq!(
            state(&mut test, ItemKind::OpenFog, "f1"),
            ItemState::Pending
        );
    }

    mod when_two_log_line_items_are_settled_as_no_promise {
        use super::*;

        fn act() -> (Settled, TestWorkspace) {
            let (mut test, s1) = setup();
            let ids = log_line_ids(&mut test, 2);
            let settled = settle(&mut test, &s1, &ids, Outcome::NoPromise, None).unwrap();
            (settled, test)
        }

        #[test]
        fn then_both_are_settled_as_no_promise() {
            let outcomes: Vec<Option<Outcome>> =
                act().0.items.iter().map(|item| item.outcome).collect();
            assert_eq!(outcomes, vec![Some(Outcome::NoPromise); 2]);
        }

        #[test]
        fn then_it_isnt_counted_as_a_write() {
            let (_, mut test) = act();
            assert_eq!(write_count(&mut test), 1);
        }
    }

    mod when_a_settled_item_and_an_open_fog_item_are_named_with_no_promise {
        use super::*;

        fn act() -> (Error, Vec<String>, TestWorkspace) {
            let (mut test, s1) = setup();
            let lines = log_line_ids(&mut test, 2);
            settle(&mut test, &s1, &lines[..1], Outcome::NoPromise, None).unwrap();
            let fog = id_of(&mut test, ItemKind::OpenFog, "f1");
            let before = pending_ids(&mut test);
            let error = settle(
                &mut test,
                &s1,
                &[lines[0].clone(), lines[1].clone(), fog],
                Outcome::NoPromise,
                None,
            )
            .unwrap_err();
            assert_eq!(pending_ids(&mut test), before);
            (error, lines, test)
        }

        #[test]
        fn then_it_is_refused_as_checkpoint_item_not_pending() {
            assert_eq!(act().0.code, ErrorCode::CheckpointItemNotPending);
        }

        #[test]
        fn then_the_details_name_each_offending_item_with_the_outcomes_its_kind_takes() {
            let (error, lines, _) = act();
            let offenders: Vec<(String, serde_json::Value)> = error.details.unwrap()["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    (
                        item["id"].as_str().unwrap().to_owned(),
                        item["outcomes"].clone(),
                    )
                })
                .collect();
            assert_eq!(
                offenders,
                vec![
                    (lines[0].clone(), json!(["no-promise", "follow-up"])),
                    ("c2.5".to_owned(), json!(["still-open"])),
                ]
            );
        }

        #[test]
        fn then_the_message_gives_the_command_for_the_item_left() {
            let (error, lines, _) = act();
            assert!(
                error.message.contains(&format!(
                    "`orcnotes checkpoint settle {} --outcome no-promise --session s1`",
                    lines[1]
                )),
                "{}",
                error.message
            );
        }
    }

    mod when_the_open_fog_item_is_settled_as_no_promise {
        use super::*;

        fn act() -> Error {
            let (mut test, s1) = setup();
            let fog = id_of(&mut test, ItemKind::OpenFog, "f1");
            settle(&mut test, &s1, &[fog], Outcome::NoPromise, None).unwrap_err()
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_details_give_the_outcomes_its_kind_takes() {
            assert_eq!(
                act().details.unwrap()["items"][0]["outcomes"],
                json!(["still-open"])
            );
        }
    }

    #[test]
    fn when_an_item_that_doesnt_exist_is_named_then_it_is_refused_as_checkpoint_item_not_pending() {
        let (mut test, s1) = setup();

        let error = settle(
            &mut test,
            &s1,
            &["c2.99".to_owned()],
            Outcome::NoPromise,
            None,
        )
        .unwrap_err();

        assert_eq!(error.code, ErrorCode::CheckpointItemNotPending);
    }

    #[test]
    fn when_the_open_fog_item_is_settled_as_still_open_without_a_note_then_it_is_refused() {
        let (mut test, s1) = setup();
        let fog = id_of(&mut test, ItemKind::OpenFog, "f1");

        let error = settle(&mut test, &s1, &[fog], Outcome::StillOpen, None).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_the_open_fog_item_is_settled_as_still_open_with_a_note_then_the_note_is_recorded() {
        let (mut test, s1) = setup();
        let fog = id_of(&mut test, ItemKind::OpenFog, "f1");

        let settled = settle(
            &mut test,
            &s1,
            &[fog],
            Outcome::StillOpen,
            Some("asked the user"),
        )
        .unwrap();

        assert_eq!(settled.items[0].note.as_deref(), Some("asked the user"));
    }

    #[test]
    fn when_the_drifting_and_missing_items_are_named_then_every_outcome_is_refused() {
        let (mut test, s1) = setup();
        let ids = vec![
            id_of(&mut test, ItemKind::Drifting, "e2"),
            id_of(&mut test, ItemKind::NextStepMissing, "e3"),
        ];

        let codes: Vec<ErrorCode> = Outcome::ALL
            .into_iter()
            .map(|outcome| {
                settle(&mut test, &s1, &ids, outcome, Some("x"))
                    .unwrap_err()
                    .code
            })
            .collect();

        assert_eq!(codes, vec![ErrorCode::InvalidInput; Outcome::ALL.len()]);
    }

    mod when_the_friction_item_is_settled_as_recorded_before_any_friction {
        use super::*;

        fn act() -> (Error, TestWorkspace) {
            let (mut test, s1) = setup();
            let item = friction_item(&mut test);
            let error = settle(&mut test, &s1, &[item], Outcome::Recorded, None).unwrap_err();
            (error, test)
        }

        #[test]
        fn then_it_is_refused_as_invalid_input() {
            assert_eq!(act().0.code, ErrorCode::InvalidInput);
        }

        #[test]
        fn then_the_item_stays_pending() {
            let (_, mut test) = act();
            let item = friction_item(&mut test);
            assert!(pending_ids(&mut test).contains(&item));
        }
    }

    #[test]
    fn when_friction_is_recorded_after_the_checkpoint_opened_then_recorded_settles_it_with_the_occurrence()
     {
        let (mut test, s1) = setup();
        age_opening(&mut test);
        record_friction(&mut test, &s1, "shell", "shell:quote-in-log-text");
        let item = friction_item(&mut test);

        let settled = settle(&mut test, &s1, &[item], Outcome::Recorded, None).unwrap();

        assert_eq!(
            settled.items[0].settled_by.as_ref().unwrap()["friction"][0]["key"],
            "shell:quote-in-log-text"
        );
    }

    mod when_a_log_line_item_is_settled_with_a_follow_up {
        use super::*;

        fn act() -> (Settled, TestWorkspace) {
            let (mut test, s1) = setup();
            let item = id_of_line(&mut test, "Will check CI later");
            let follow_ups = FollowUps {
                workflow: "check".to_owned(),
                status: "todo".to_owned(),
                items: vec![FollowUp {
                    title: "Check CI".to_owned(),
                    next_step: next_step(),
                }],
            };
            let workspace = test.workspace.clone();
            let settled = test.write(|tx| {
                session_work::settle_checkpoint(tx, &workspace, &s1, || {
                    checkpoint::settle(
                        tx,
                        &workspace,
                        &s1,
                        &[ItemId::parse(&item)?],
                        &Settle {
                            outcome: Outcome::FollowUp,
                            note: None,
                            follow_ups: Some(&follow_ups),
                        },
                    )
                })
            });
            (settled, test)
        }

        #[test]
        fn then_it_creates_the_follow_up_entry() {
            assert_eq!(act().0.follow_ups[0].title, "Check CI");
        }

        #[test]
        fn then_the_item_records_the_follow_up() {
            let (settled, _) = act();
            assert_eq!(
                settled.items[0].settled_by,
                Some(json!({"follow_ups": [settled.follow_ups[0].id]}))
            );
        }

        #[test]
        fn then_the_line_records_the_follow_up() {
            let (settled, mut test) = act();
            let workspace = test.workspace.clone();
            let page = test.read(|tx| log::list(tx, &workspace, &Default::default()));
            let line = page
                .log_lines
                .iter()
                .find(|line| line.text == "Will check CI later")
                .unwrap();
            assert_eq!(line.follow_ups, vec![settled.follow_ups[0].id.clone()]);
        }

        #[test]
        fn then_the_item_is_settled_as_follow_up() {
            assert_eq!(act().0.items[0].outcome, Some(Outcome::FollowUp));
        }
    }

    #[test]
    fn when_every_item_is_settled_then_the_checkpoint_is_fully_settled() {
        let (mut test, s1) = setup();
        settle_everything(&mut test, &s1);

        assert!(open(&mut test, &s1).is_none());
    }
}

/// The checkpoint of [`setup`], with the session s2 to move entries to.
mod given_a_checkpoint_with_an_item_of_every_kind_and_the_session_s2 {
    use super::*;

    #[test]
    fn when_e4_moves_to_s2_then_its_next_step_stale_item_is_resolved_by_the_move() {
        let (mut test, s1) = setup();
        start_session(&mut test, "s2");

        let version = move_to_s2(&mut test, &s1, "e4");

        assert_eq!(
            settled(&mut test, ItemKind::NextStepStale, "e4"),
            (
                Some(Outcome::Resolved),
                Some(json!({"entry": "e4", "version": version}))
            )
        );
    }

    #[test]
    fn when_e1_moves_to_s2_then_its_entry_not_updated_item_is_resolved_by_the_move() {
        let (mut test, s1) = setup();
        start_session(&mut test, "s2");

        let version = move_to_s2(&mut test, &s1, "e1");

        assert_eq!(
            settled(&mut test, ItemKind::EntryNotUpdated, "e1"),
            (
                Some(Outcome::Resolved),
                Some(json!({"entry": "e1", "version": version}))
            )
        );
    }

    /// e2 can move only once it no longer drifts, here because drift after
    /// was raised past its count while its item stayed pending.
    #[test]
    fn when_e2_stops_drifting_and_moves_to_s2_then_its_drifting_item_is_resolved_by_the_move() {
        let (mut test, s1) = setup();
        start_session(&mut test, "s2");
        test.write(|tx| {
            tx.execute("UPDATE workspaces SET drift_after = 10", [])?;
            Ok(())
        });

        let version = move_to_s2(&mut test, &s1, "e2");

        assert_eq!(
            settled(&mut test, ItemKind::Drifting, "e2"),
            (
                Some(Outcome::Resolved),
                Some(json!({"entry": "e2", "version": version}))
            )
        );
    }
}

mod given_a_checkpoint_with_an_overdue_entry {
    use super::*;

    /// `doing` is checked within a day; s1 holds e1 in `doing`, last
    /// checked two days ago, and c2 raises it as overdue.
    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = session_without_checkpoint("s1");
        let workspace = test.workspace.clone();
        test.write(|tx| {
            let change = StatusChange {
                check_within: Some(StalenessRule::from_secs(DAY)?),
                ..Default::default()
            };
            workflow::set_status(tx, &workspace, &s1, "work", "doing", change)
        });
        add_entry(&mut test, &s1, "overdue", "work", "doing");
        log_write(&mut test, &s1, "opens c1", &[]);
        settle_checkpoints_by_sql(&mut test, &s1, DAY);
        test.write(|tx| {
            tx.execute(
                "UPDATE entries SET checked_at = ?1 WHERE number = 1",
                [clock::seconds_ago(2 * DAY)],
            )?;
            checkpoint::run(tx, &workspace, &s1)
        });
        (test, s1)
    }

    #[test]
    fn when_e1_is_touched_then_its_overdue_item_is_resolved() {
        let (mut test, s1) = setup();
        let workspace = test.workspace.clone();
        test.write(|tx| {
            session_work::session_write(tx, &workspace, &s1, &WriteOptions::resolving("e1"), || {
                entry::touch(tx, &workspace, &s1, "e1", &reason("still on it"))
            })
        });

        assert_eq!(
            settled(&mut test, ItemKind::Overdue, "e1").0,
            Some(Outcome::Resolved)
        );
    }

    #[test]
    fn when_the_overdue_item_is_named_then_every_outcome_is_refused() {
        let (mut test, s1) = setup();
        let ids = vec![id_of(&mut test, ItemKind::Overdue, "e1")];

        let codes: Vec<ErrorCode> = Outcome::ALL
            .into_iter()
            .map(|outcome| {
                settle(&mut test, &s1, &ids, outcome, Some("x"))
                    .unwrap_err()
                    .code
            })
            .collect();

        assert_eq!(codes, vec![ErrorCode::InvalidInput; Outcome::ALL.len()]);
    }
}

mod given_an_overdue_entry_that_needs_a_next_step_first {
    use super::*;

    /// c2's item about e1, overdue in `doing` and, in each variant, either
    /// without a next step or drifting: `entry touch` refuses both, so only
    /// a new next step, which restarts its clock, or finishing it settles
    /// the item.
    fn setup(variant: Variant) -> (TestWorkspace, Session) {
        overdue_c2(variant)
    }

    #[test]
    fn then_each_items_first_way_gives_it_a_next_step() {
        let settles: Vec<String> = [Variant::NoNextStep, Variant::Drifting]
            .into_iter()
            .map(|variant| {
                let (mut test, _) = setup(variant);
                item(&mut test, ItemKind::Overdue, "e1").settle.unwrap()
            })
            .collect();

        assert!(
            settles
                .iter()
                .all(|settle| settle.starts_with("orcnotes entry next e1 ")),
            "{settles:?}"
        );
    }

    #[test]
    fn when_e1_gets_a_next_step_then_each_item_is_resolved() {
        let outcomes: Vec<Option<Outcome>> = [Variant::NoNextStep, Variant::Drifting]
            .into_iter()
            .map(|variant| {
                let (mut test, s1) = setup(variant);
                let workspace = test.workspace.clone();
                test.write(|tx| {
                    session_work::session_write(
                        tx,
                        &workspace,
                        &s1,
                        &WriteOptions::resolving("e1"),
                        || {
                            let next = orcnotes_core::next_step::NextStep::new(
                                "Write the next part",
                                "agent",
                            )?;
                            entry::set_next_step(tx, &workspace, &s1, "e1", &next)
                        },
                    )
                });
                settled(&mut test, ItemKind::Overdue, "e1").0
            })
            .collect();

        assert_eq!(outcomes, vec![Some(Outcome::Resolved); 2]);
    }
}

mod given_a_session_whose_first_write_records_friction {
    use super::*;

    /// s1's first write, `friction add`, records the occurrence and opens
    /// c1, whose one item, c1.1, asks about friction.
    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = session_without_checkpoint("s1");
        record_friction(&mut test, &s1, "shell", "shell:quote-in-log-text");
        (test, s1)
    }

    #[test]
    fn then_the_pending_friction_item_has_no_settled_by() {
        let (mut test, s1) = setup();

        let item = open(&mut test, &s1).unwrap().items.remove(0);

        assert_eq!(item.settled_by, None);
    }

    mod when_its_friction_item_is_settled_as_recorded {
        use super::*;

        fn act() -> (Result<Settled>, TestWorkspace) {
            let (mut test, s1) = setup();
            let settled = settle(
                &mut test,
                &s1,
                &["c1.1".to_owned()],
                Outcome::Recorded,
                None,
            );
            (settled, test)
        }

        #[test]
        fn then_it_records_the_occurrence_of_the_opening_write() {
            let settled = act().0.unwrap();
            assert_eq!(
                settled.items[0].settled_by.as_ref().unwrap()["friction"][0]["key"],
                "shell:quote-in-log-text"
            );
        }

        #[test]
        fn then_no_other_occurrence_is_recorded() {
            let (_, mut test) = act();
            let occurrences: i64 = test.read(|tx| {
                Ok(
                    tx.query_row("SELECT COUNT(*) FROM friction_occurrences", [], |row| {
                        row.get(0)
                    })?,
                )
            });
            assert_eq!(occurrences, 1);
        }
    }
}

/// Why an overdue entry also needs a next step.
#[derive(Debug, Clone, Copy)]
enum Variant {
    NoNextStep,
    Drifting,
}

/// s1 holds e1 in `doing`, checked within a day and last checked two days
/// ago, with no next step or drifting after one log line (the workspace
/// drifts at 1); c1 opened at s1's first write and was settled a day ago,
/// and `checkpoint run` opens c2, which raises e1 as overdue.
fn overdue_c2(variant: Variant) -> (TestWorkspace, Session) {
    let (mut test, s1) = session_without_checkpoint("s1");
    let workspace = test.workspace.clone();
    test.write(|tx| {
        let change = StatusChange {
            check_within: Some(StalenessRule::from_secs(DAY)?),
            ..Default::default()
        };
        workflow::set_status(tx, &workspace, &s1, "work", "doing", change)
    });
    add_entry(&mut test, &s1, "overdue", "work", "doing");
    log_write(&mut test, &s1, "opens c1", &[]);
    settle_checkpoints_by_sql(&mut test, &s1, DAY);
    match variant {
        Variant::NoNextStep => test.write(|tx| {
            tx.execute(
                "UPDATE entries SET next_step = NULL, next_by = NULL WHERE number = 1",
                [],
            )?;
            Ok(())
        }),
        Variant::Drifting => {
            test.write(|tx| {
                tx.execute("UPDATE workspaces SET drift_after = 1", [])?;
                Ok(())
            });
            log_write(&mut test, &s1, "Still on e1", &["e1"]);
        }
    }
    test.write(|tx| {
        tx.execute(
            "UPDATE entries SET checked_at = ?1 WHERE number = 1",
            [clock::seconds_ago(2 * DAY)],
        )?;
        checkpoint::run(tx, &workspace, &s1)
    });
    (test, s1)
}

/// s1 holds, at its checkpoint c2: e1 named by a line since it last
/// changed (entry_not_updated), e2 drifting, e3 with no next step, e4
/// changed since its next step (next_step_stale), the open fog item f1,
/// five covered lines, and the friction question. c1 opened at s1's first
/// write and was settled a day ago, so s1 has made one write.
fn setup() -> (TestWorkspace, Session) {
    let (mut test, s1) = session_without_checkpoint("s1");
    let workspace = test.workspace.clone();
    for title in ["not updated", "drifting", "missing", "stale"] {
        add_entry(&mut test, &s1, title, "work", "todo");
    }
    test.write(|tx| {
        entry::edit(
            tx,
            &workspace,
            &s1,
            "e4",
            &EntryEdit {
                body: Some("more detail".to_owned()),
                ..Default::default()
            },
        )
    });
    log_write(&mut test, &s1, "opens c1", &[]);
    settle_checkpoints_by_sql(&mut test, &s1, DAY);
    test.write(|tx| {
        tx.execute(
            "UPDATE entries SET checked_at = ?1, updated_at = ?1 WHERE number IN (1, 2)",
            [clock::seconds_ago(60)],
        )?;
        tx.execute(
            "UPDATE entries SET next_step = NULL, next_by = NULL WHERE number = 3",
            [],
        )?;
        fog::add(tx, &workspace, &s1, "Which DB?", None)?;
        log::add(tx, &workspace, &s1, "Looked at e1", &["e1".to_owned()])?;
        for text in ["one", "two", "three"] {
            log::add(tx, &workspace, &s1, text, &["e2".to_owned()])?;
        }
        log::add(tx, &workspace, &s1, "Will check CI later", &[])?;
        checkpoint::run(tx, &workspace, &s1)
    });
    (test, s1)
}

/// Runs `f` in s1 as a session write with `options`.
fn write(
    test: &mut TestWorkspace,
    session: &Session,
    options: WriteOptions<'_>,
    f: impl FnOnce(&rusqlite::Connection, &orcnotes_core::workspace::Workspace) -> Result<()>,
) {
    let workspace = test.workspace.clone();
    test.write(|tx| {
        session_work::session_write(tx, &workspace, session, &options, || f(tx, &workspace))
    });
}

/// Appends to the body of `id` in a session write, returning its new
/// version.
fn edit_body(test: &mut TestWorkspace, session: &Session, id: &str) -> i64 {
    let workspace = test.workspace.clone();
    test.write(|tx| {
        session_work::session_write(tx, &workspace, session, &WriteOptions::on_entry(id), || {
            entry::edit(
                tx,
                &workspace,
                session,
                id,
                &EntryEdit {
                    append: Some("an update".to_owned()),
                    ..Default::default()
                },
            )
        })
    })
    .value
    .version
}

/// Moves `id` to s2 with `entry move`, a session write, returning the
/// version the move wrote.
fn move_to_s2(test: &mut TestWorkspace, session: &Session, id: &str) -> i64 {
    let workspace = test.workspace.clone();
    test.write(|tx| {
        session_work::session_write(
            tx,
            &workspace,
            session,
            &WriteOptions::resolving(id),
            || entry::move_to_session(tx, &workspace, session, id, "s2", &reason("handoff")),
        )
    })
    .value
    .version
}

/// Gives `id` a new next step with `entry next`, a session write.
fn next(test: &mut TestWorkspace, session: &Session, id: &str) {
    let step = orcnotes_core::next_step::NextStep::new("A new step.", "agent").unwrap();
    write(
        test,
        session,
        WriteOptions::resolving(id),
        |tx, workspace| entry::set_next_step(tx, workspace, session, id, &step).map(|_| ()),
    );
}

/// Settles `ids` in `session` with `outcome` and `note`, as `checkpoint
/// settle` does.
fn settle(
    test: &mut TestWorkspace,
    session: &Session,
    ids: &[String],
    outcome: Outcome,
    note: Option<&str>,
) -> Result<Settled> {
    let workspace = test.workspace.clone();
    let note = note.map(reason);
    test.test.store.write(|tx| {
        let ids = ids
            .iter()
            .map(|id| ItemId::parse(id))
            .collect::<Result<Vec<_>>>()?;
        session_work::settle_checkpoint(tx, &workspace, session, || {
            checkpoint::settle(
                tx,
                &workspace,
                session,
                &ids,
                &Settle {
                    outcome,
                    note: note.as_ref(),
                    follow_ups: None,
                },
            )
        })
    })
}

/// Settles every pending item of s1's checkpoint: each by an outcome its
/// kind takes, or by the write that clears it.
fn settle_everything(test: &mut TestWorkspace, session: &Session) {
    for id in ["e2", "e3", "e4"] {
        next(test, session, id);
    }
    for item in open(test, session).unwrap().items {
        if item.state == ItemState::Settled {
            continue;
        }
        let outcome = item.kind.outcomes()[0];
        settle(test, session, &[item.id], outcome, Some("checked")).unwrap();
    }
}

fn open(test: &mut TestWorkspace, session: &Session) -> Option<Checkpoint> {
    test.read(|tx| checkpoint::open_checkpoint(tx, session))
}

fn c2(test: &mut TestWorkspace) -> Checkpoint {
    let workspace = test.workspace.clone();
    test.read(|tx| {
        let s1 = orcnotes_core::session::find(tx, &workspace, "s1")?;
        checkpoint::get(tx, &s1, 2)
    })
}

fn item(test: &mut TestWorkspace, kind: ItemKind, subject: &str) -> Item {
    c2(test)
        .items
        .into_iter()
        .find(|item| item.kind == kind && item.subject.as_deref() == Some(subject))
        .unwrap_or_else(|| panic!("no {kind} item about {subject}"))
}

fn id_of(test: &mut TestWorkspace, kind: ItemKind, subject: &str) -> String {
    item(test, kind, subject).id
}

fn id_of_line(test: &mut TestWorkspace, text: &str) -> String {
    c2(test)
        .items
        .into_iter()
        .find(|item| item.kind == ItemKind::LogLine && item.text == text)
        .unwrap()
        .id
}

fn log_line_ids(test: &mut TestWorkspace, count: usize) -> Vec<String> {
    c2(test)
        .items
        .into_iter()
        .filter(|item| item.kind == ItemKind::LogLine)
        .take(count)
        .map(|item| item.id)
        .collect()
}

fn friction_item(test: &mut TestWorkspace) -> String {
    c2(test)
        .items
        .into_iter()
        .find(|item| item.kind == ItemKind::Friction)
        .unwrap()
        .id
}

fn pending_ids(test: &mut TestWorkspace) -> Vec<String> {
    c2(test)
        .items
        .into_iter()
        .filter(|item| item.state == ItemState::Pending)
        .map(|item| item.id)
        .collect()
}

fn state(test: &mut TestWorkspace, kind: ItemKind, subject: &str) -> ItemState {
    item(test, kind, subject).state
}

fn settled(
    test: &mut TestWorkspace,
    kind: ItemKind,
    subject: &str,
) -> (Option<Outcome>, Option<serde_json::Value>) {
    let found = item(test, kind, subject);
    (found.outcome, found.settled_by)
}

/// Moves c2's opening a minute back, so friction recorded now is after it.
fn age_opening(test: &mut TestWorkspace) {
    test.write(|tx| {
        tx.execute(
            "UPDATE checkpoints SET opened_at = ?1 WHERE number = 2",
            [clock::seconds_ago(60)],
        )?;
        Ok(())
    });
}

fn write_count(test: &mut TestWorkspace) -> i64 {
    test.read(|tx| {
        Ok(tx.query_row(
            "SELECT write_count FROM sessions WHERE name = 's1'",
            [],
            |row| row.get(0),
        )?)
    })
}

fn reason(text: &str) -> Reason {
    Reason::new(text, "note").unwrap()
}
