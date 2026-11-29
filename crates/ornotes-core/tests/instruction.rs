mod support;

use ornotes_core::detect::Locator;
use ornotes_core::instruction::{self, Cadence, Instruction, Layer, Moment};
use ornotes_core::session;
use ornotes_core::workspace::{self, InitSource, Workspace};
use ornotes_core::{Error, ErrorCode};
use support::{TestWorkspace, reason_of, start_session};

mod given_a_global_every_2_and_a_start_instruction_per_harness {
    use super::*;

    struct Scenario {
        test: TestWorkspace,
        workspace: Workspace,
        every_2: String,
        claude_code: String,
        codex: String,
    }

    fn setup() -> Scenario {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        let every_2 = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Global,
                None,
                None,
                Cadence::Every(2),
                "Review",
                None,
            )
        });
        let claude_code = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Harness,
                Some("claude-code"),
                None,
                Cadence::Start,
                "Use the Claude Code task list",
                None,
            )
        });
        let codex = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Harness,
                Some("codex"),
                None,
                Cadence::Start,
                "Use the Codex plan",
                None,
            )
        });
        test.write(|tx| session::start(tx, &workspace, "s1", "claude-code"));
        Scenario {
            test,
            workspace,
            every_2: every_2.id,
            claude_code: claude_code.id,
            codex: codex.id,
        }
    }

    mod when_a_claude_code_session_starts {
        use super::*;

        fn act() -> (Scenario, Vec<String>) {
            let mut scenario = setup();
            let workspace = scenario.workspace.clone();
            let due = scenario
                .test
                .read(|tx| instruction::due(tx, &workspace, "claude-code", Moment::Start));
            (scenario, ids(due))
        }

        #[test]
        fn then_the_claude_code_instruction_is_due() {
            let (scenario, due) = act();
            assert!(due.contains(&scenario.claude_code));
        }

        #[test]
        fn then_the_codex_instruction_is_not_due() {
            let (scenario, due) = act();
            assert!(!due.contains(&scenario.codex));
        }
    }

    #[test]
    fn when_the_session_makes_its_first_write_then_the_every_2_instruction_is_not_due() {
        let mut scenario = setup();
        let workspace = scenario.workspace.clone();

        let due = scenario.test.write(|tx| {
            let session = session::acting(tx, &workspace, "s1")?;
            let count = session::record_write(tx, session.id)?;
            instruction::due(tx, &workspace, &session.harness, Moment::Write { count })
        });

        assert!(!ids(due).contains(&scenario.every_2));
    }

    #[test]
    fn when_the_session_makes_its_second_write_then_the_every_2_instruction_is_due() {
        let mut scenario = setup();
        let workspace = scenario.workspace.clone();

        let due = scenario.test.write(|tx| {
            let session = session::acting(tx, &workspace, "s1")?;
            session::record_write(tx, session.id)?;
            let count = session::record_write(tx, session.id)?;
            instruction::due(tx, &workspace, &session.harness, Moment::Write { count })
        });

        assert!(ids(due).contains(&scenario.every_2));
    }

    #[test]
    fn when_the_session_closes_then_no_start_instruction_is_due() {
        let mut scenario = setup();
        let workspace = scenario.workspace.clone();

        let due = scenario
            .test
            .read(|tx| instruction::due(tx, &workspace, "claude-code", Moment::Close));

        assert!(!ids(due).contains(&scenario.claude_code));
    }

    #[test]
    fn when_listed_for_one_harness_then_the_other_harness_is_left_out() {
        let mut scenario = setup();
        let workspace = scenario.workspace.clone();

        let listed = scenario
            .test
            .read(|tx| instruction::list(tx, Some(&workspace), None, Some("claude-code"), false));

        assert!(!ids(listed).contains(&scenario.codex));
    }

    #[test]
    fn when_listed_for_one_layer_then_only_that_layer_is_listed() {
        let mut scenario = setup();
        let workspace = scenario.workspace.clone();

        let listed = scenario
            .test
            .read(|tx| instruction::list(tx, Some(&workspace), Some(Layer::Harness), None, false));

        assert!(listed.iter().all(|found| found.layer == Layer::Harness));
    }

    #[test]
    fn when_listed_then_global_comes_before_harness_before_workspace() {
        let mut scenario = setup();
        let workspace = scenario.workspace.clone();

        let listed = scenario
            .test
            .read(|tx| instruction::list(tx, Some(&workspace), None, None, false));

        let ranks: Vec<usize> = listed
            .iter()
            .map(|found| Layer::ALL.iter().position(|l| *l == found.layer).unwrap())
            .collect();
        assert!(ranks.is_sorted());
    }
}

mod given_a_workspace_instruction_of_another_workspace {
    use super::*;

    fn setup() -> (TestWorkspace, Workspace, String) {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        let other = named_workspace(&mut test, "other");
        let id = test
            .write(|tx| {
                instruction::add(
                    tx,
                    Layer::Workspace,
                    None,
                    Some(&other),
                    Cadence::Start,
                    "Only for other",
                    None,
                )
            })
            .id;
        (test, workspace, id)
    }

    #[test]
    fn when_the_instructions_that_apply_are_found_then_it_is_left_out() {
        let (mut test, workspace, id) = setup();

        let applicable =
            test.read(|tx| instruction::applicable(tx, Some(&workspace), Some("codex")));

        assert!(!ids(applicable).contains(&id));
    }

    #[test]
    fn when_edited_from_this_workspace_then_it_is_not_found() {
        let (mut test, workspace, id) = setup();

        let error = test
            .write_err(|tx| instruction::edit(tx, &id, Some(&workspace), Some("x"), None, None));

        assert_eq!(error.code, ErrorCode::InstructionNotFound);
    }

    #[test]
    fn when_removed_without_a_workspace_then_it_is_not_found() {
        let (mut test, _, id) = setup();

        let error = test.write_err(|tx| {
            instruction::remove(tx, &id, None, &reason_of("No longer needed"), None)
        });

        assert_eq!(error.code, ErrorCode::InstructionNotFound);
    }
}

mod given_a_global_instruction {
    use super::*;

    fn setup() -> (TestWorkspace, Instruction) {
        let mut test = TestWorkspace::new();
        let added = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Global,
                None,
                None,
                Cadence::Start,
                "Say hello",
                None,
            )
        });
        (test, added)
    }

    // The instruction object is part of the JSON contract (ADR 0004), so its
    // fields are pinned exactly.
    #[test]
    fn then_it_serializes_to_exactly_id_layer_harness_cadence_and_text() {
        let (_, added) = setup();

        let json = serde_json::to_value(&added).unwrap();

        assert_eq!(
            json,
            serde_json::json!({
                "id": added.id,
                "layer": "global",
                "harness": null,
                "cadence": "start",
                "text": "Say hello",
            })
        );
    }

    #[test]
    fn then_its_id_is_i_and_its_number() {
        let (_, added) = setup();
        assert_eq!(added.id, format!("i{}", added.row_id));
    }

    #[test]
    fn when_its_text_is_edited_then_it_has_the_new_text() {
        let (mut test, added) = setup();

        let edited = test
            .write(|tx| instruction::edit(tx, &added.id, None, Some("Say goodbye"), None, None));

        assert_eq!(edited.text, "Say goodbye");
    }

    #[test]
    fn when_its_cadence_is_edited_then_it_has_the_new_cadence() {
        let (mut test, added) = setup();

        let edited = test.write(|tx| {
            instruction::edit(tx, &added.id, None, None, Some(Cadence::Every(5)), None)
        });

        assert_eq!(edited.cadence, Cadence::Every(5));
    }

    #[test]
    fn when_edited_with_nothing_to_change_then_it_is_refused() {
        let (mut test, added) = setup();

        let error = test.write_err(|tx| instruction::edit(tx, &added.id, None, None, None, None));

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    mod when_removed {
        use super::*;

        fn act() -> (TestWorkspace, Instruction, Instruction) {
            let (mut test, added) = setup();
            let removed = test.write(|tx| {
                instruction::remove(tx, &added.id, None, &reason_of("No longer needed"), None)
            });
            (test, added, removed)
        }

        #[test]
        fn then_it_keeps_its_id() {
            let (_, added, removed) = act();
            assert_eq!(removed.id, added.id);
        }

        #[test]
        fn then_it_carries_its_reason() {
            let (_, _, removed) = act();
            assert_eq!(removed.removal.unwrap().removed_reason, "No longer needed");
        }

        #[test]
        fn then_it_is_no_longer_listed() {
            let (mut test, added, _) = act();
            let listed = test.read(|tx| instruction::list(tx, None, None, None, false));
            assert!(!ids(listed).contains(&added.id));
        }

        #[test]
        fn then_it_is_listed_as_removed() {
            let (mut test, added, _) = act();
            let listed = test.read(|tx| instruction::list(tx, None, None, None, true));
            assert!(ids(listed).contains(&added.id));
        }

        #[test]
        fn then_it_is_never_due_again() {
            let (mut test, added, _) = act();
            let workspace = test.workspace.clone();
            let due =
                test.read(|tx| instruction::due(tx, &workspace, "claude-code", Moment::Start));
            assert!(!ids(due).contains(&added.id));
        }

        #[test]
        fn then_a_removed_event_keeps_the_reason() {
            let (mut test, added, _) = act();
            let reason: String = test.read(|tx| {
                Ok(tx.query_row(
                    "SELECT reason FROM instruction_events WHERE instruction_id = ?1 AND kind = 'removed'",
                    [added.row_id],
                    |row| row.get(0),
                )?)
            });
            assert_eq!(reason, "No longer needed");
        }

        #[test]
        fn then_editing_it_is_refused_as_not_found() {
            let (mut test, added, _) = act();
            let error =
                test.write_err(|tx| instruction::edit(tx, &added.id, None, Some("x"), None, None));
            assert_eq!(error.code, ErrorCode::InstructionNotFound);
        }

        #[test]
        fn then_the_refusal_to_edit_it_says_it_was_removed() {
            let (mut test, added, _) = act();
            let error =
                test.write_err(|tx| instruction::edit(tx, &added.id, None, Some("x"), None, None));
            assert!(error.message.contains("was removed"));
        }

        #[test]
        fn then_removing_it_again_is_refused_as_not_found() {
            let (mut test, added, _) = act();
            let error = test.write_err(|tx| {
                instruction::remove(tx, &added.id, None, &reason_of("Again"), None)
            });
            assert_eq!(error.code, ErrorCode::InstructionNotFound);
        }
    }

    #[test]
    fn then_an_added_event_keeps_its_text_and_cadence() {
        let (mut test, added) = setup();

        let event: (String, String) = test.read(|tx| {
            Ok(tx.query_row(
                "SELECT new_text, new_cadence FROM instruction_events
                  WHERE instruction_id = ?1 AND kind = 'added'",
                [added.row_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?)
        });

        assert_eq!(event, ("Say hello".to_owned(), "start".to_owned()));
    }

    #[test]
    fn when_it_is_edited_then_an_edited_event_keeps_the_old_and_new_text_and_cadence() {
        let (mut test, added) = setup();
        test.write(|tx| {
            instruction::edit(
                tx,
                &added.id,
                None,
                Some("Say goodbye"),
                Some(Cadence::Close),
                None,
            )
        });

        let event: [String; 4] = test.read(|tx| {
            Ok(tx.query_row(
                "SELECT old_text, new_text, old_cadence, new_cadence FROM instruction_events
                  WHERE instruction_id = ?1 AND kind = 'edited'",
                [added.row_id],
                |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?]),
            )?)
        });

        assert_eq!(event, ["Say hello", "Say goodbye", "start", "close"]);
    }
}

mod given_a_session_with_its_start_instruction_pending {
    use super::*;

    /// The baseline's start instruction.
    const START: &str = "i1";

    mod when_the_start_instruction_is_removed_in_the_session {
        use super::*;

        fn act() -> (TestWorkspace, session::Session, Instruction) {
            let mut test = TestWorkspace::new();
            let started = start_session(&mut test, "s1");
            let workspace = test.workspace.clone();
            let removed = test.write(|tx| {
                instruction::remove(
                    tx,
                    START,
                    Some(&workspace),
                    &reason_of("Covered by the skill"),
                    Some(&started),
                )
            });
            (test, started, removed)
        }

        #[test]
        fn then_nothing_is_pending_in_the_session() {
            let (mut test, started, _) = act();
            assert!(
                test.read(|tx| instruction::pending(tx, &started))
                    .is_empty()
            );
        }

        #[test]
        fn then_it_names_the_session_that_removed_it() {
            let (_, _, removed) = act();
            assert_eq!(
                removed.removal.unwrap().removed_session.as_deref(),
                Some("s1")
            );
        }

        #[test]
        fn then_the_removed_event_lists_the_session_where_it_was_pending() {
            let (mut test, _, removed) = act();
            let details: String = test.read(|tx| {
                Ok(tx.query_row(
                    "SELECT details FROM instruction_events WHERE instruction_id = ?1 AND kind = 'removed'",
                    [removed.row_id],
                    |row| row.get(0),
                )?)
            });
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&details).unwrap()["sessions"],
                serde_json::json!(["s1"])
            );
        }
    }
}

mod given_a_workspace_with_a_removed_workspace_instruction {
    use super::*;

    #[test]
    fn when_another_workspace_is_initialised_from_it_then_the_removed_instruction_is_not_copied() {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();
        let removed = test.write(|tx| {
            instruction::remove(tx, "i1", Some(&workspace), &reason_of("Outdated"), None)
        });

        let copy = test.write(|tx| {
            workspace::init(
                tx,
                &Locator::Named("copy".to_owned()),
                None,
                &InitSource::CopyFrom(workspace.name.clone()),
            )
        });

        let texts: Vec<String> = test
            .read(|tx| instruction::list(tx, Some(&copy), Some(Layer::Workspace), None, false))
            .into_iter()
            .map(|instruction| instruction.text)
            .collect();
        assert!(!texts.contains(&removed.text));
    }
}

mod given_a_baseline_workspace {
    use super::*;

    #[test]
    fn then_each_of_its_instructions_has_an_added_event() {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();

        let missing: i64 = test.read(|tx| {
            Ok(tx.query_row(
                "SELECT COUNT(*) FROM instructions i WHERE i.workspace_id = ?1 AND NOT EXISTS
                   (SELECT 1 FROM instruction_events e WHERE e.instruction_id = i.id AND e.kind = 'added')",
                [workspace.id],
                |row| row.get(0),
            )?)
        });

        assert_eq!(missing, 0);
    }
}

mod given_a_workspace {
    use super::*;

    #[test]
    fn when_an_unknown_instruction_is_removed_then_it_is_not_found() {
        let mut test = TestWorkspace::new();

        let error = test.write_err(|tx| {
            instruction::remove(tx, "i999", None, &reason_of("No longer needed"), None)
        });

        assert_eq!(error.code, ErrorCode::InstructionNotFound);
    }

    #[test]
    fn when_a_harness_instruction_is_added_without_a_harness_then_it_is_refused() {
        let mut test = TestWorkspace::new();

        let error = test.write_err(|tx| {
            instruction::add(tx, Layer::Harness, None, None, Cadence::Start, "x", None)
        });

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_a_harness_instruction_is_added_with_a_harness_outside_the_set_then_it_is_refused() {
        let mut test = TestWorkspace::new();

        let error = test.write_err(|tx| {
            instruction::add(
                tx,
                Layer::Harness,
                Some("claude"),
                None,
                Cadence::Start,
                "x",
                None,
            )
        });

        assert_eq!(error.code, ErrorCode::HarnessUnknown);
    }

    #[test]
    fn when_instructions_are_listed_for_a_harness_outside_the_set_then_it_is_refused() {
        let mut test = TestWorkspace::new();

        let error = test
            .test
            .store
            .read(|tx| instruction::list(tx, None, None, Some("claude"), false))
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::HarnessUnknown);
    }

    #[test]
    fn when_a_global_instruction_is_added_with_a_harness_then_it_is_refused() {
        let mut test = TestWorkspace::new();

        let error = test.write_err(|tx| {
            instruction::add(
                tx,
                Layer::Global,
                Some("codex"),
                None,
                Cadence::Start,
                "x",
                None,
            )
        });

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_a_workspace_instruction_is_added_without_a_workspace_then_it_is_refused() {
        let mut test = TestWorkspace::new();

        let error = test.write_err(|tx| {
            instruction::add(tx, Layer::Workspace, None, None, Cadence::Start, "x", None)
        });

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_an_instruction_is_added_with_blank_text_then_it_is_refused() {
        let mut test = TestWorkspace::new();

        let error = test.write_err(|tx| {
            instruction::add(tx, Layer::Global, None, None, Cadence::Start, "  ", None)
        });

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_a_workspace_instruction_is_added_then_it_applies_to_the_workspace() {
        let mut test = TestWorkspace::new();
        let workspace = test.workspace.clone();

        let added = test.write(|tx| {
            instruction::add(
                tx,
                Layer::Workspace,
                None,
                Some(&workspace),
                Cadence::Close,
                "Wrap up",
                None,
            )
        });

        let applicable = test.read(|tx| instruction::applicable(tx, Some(&workspace), None));
        assert!(ids(applicable).contains(&added.id));
    }
}

mod given_cadence_text {
    use super::*;

    #[test]
    fn when_every_0_is_parsed_then_it_is_refused() {
        let error = "every:0".parse::<Cadence>().unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_an_unknown_cadence_is_parsed_then_it_is_refused() {
        let error = "weekly".parse::<Cadence>().unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn when_an_unknown_cadence_is_parsed_then_the_error_names_the_valid_cadences() {
        let error: Error = "weekly".parse::<Cadence>().unwrap_err();

        assert!(
            ["start", "close", "every:<N>"]
                .iter()
                .all(|cadence| error.message.contains(cadence))
        );
    }

    #[test]
    fn when_every_10_is_parsed_then_it_is_every_ten_writes() {
        assert_eq!("every:10".parse::<Cadence>().unwrap(), Cadence::Every(10));
    }

    #[test]
    fn when_every_10_is_written_out_then_it_reads_every_10() {
        assert_eq!(Cadence::Every(10).to_string(), "every:10");
    }
}

mod given_instruction_id_text {
    use super::*;

    #[test]
    fn when_i3_is_parsed_then_it_is_row_3() {
        assert_eq!(instruction::parse_id("i3").unwrap(), 3);
    }

    #[test]
    fn when_a_bare_number_is_parsed_then_it_is_refused() {
        let error = instruction::parse_id("3").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}

fn ids(instructions: Vec<Instruction>) -> Vec<String> {
    instructions.into_iter().map(|found| found.id).collect()
}

fn named_workspace(test: &mut TestWorkspace, name: &str) -> Workspace {
    test.write(|tx| {
        workspace::init(
            tx,
            &Locator::Named(name.to_owned()),
            None,
            &InitSource::Empty,
        )
    })
}
