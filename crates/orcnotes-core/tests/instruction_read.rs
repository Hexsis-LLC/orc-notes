mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::instruction::{self, Cadence, Layer};
use orcnotes_core::instruction_read;
use orcnotes_core::reference::{self, Reference, Target};
use support::{TestWorkspace, reason_of};

/// The instructions added on top of the Baseline's own workspace ones.
struct Ids {
    global: String,
    t3: String,
    claude: String,
    workspace: String,
    removed: String,
}

/// A global instruction, one for t3-code, one for claude-code, one in the
/// workspace "test", and a global one removed.
fn setup() -> (TestWorkspace, Ids) {
    let mut test = TestWorkspace::new();
    let workspace = test.workspace.clone();
    let add = |test: &mut TestWorkspace, layer, harness, in_workspace: bool, cadence, text| {
        let workspace = in_workspace.then_some(&workspace);
        test.write(|tx| instruction::add(tx, layer, harness, workspace, cadence, text, None))
            .id
    };
    let ids = Ids {
        global: add(
            &mut test,
            Layer::Global,
            None,
            false,
            Cadence::Start,
            "Read the plan.",
        ),
        t3: add(
            &mut test,
            Layer::Harness,
            Some("t3-code"),
            false,
            Cadence::Every(5),
            "Check threads.",
        ),
        claude: add(
            &mut test,
            Layer::Harness,
            Some("claude-code"),
            false,
            Cadence::Close,
            "Write a summary.",
        ),
        workspace: add(
            &mut test,
            Layer::Workspace,
            None,
            true,
            Cadence::Start,
            "Run task check.",
        ),
        removed: add(
            &mut test,
            Layer::Global,
            None,
            false,
            Cadence::Start,
            "Old rule.",
        ),
    };
    let removed = ids.removed.clone();
    test.write(|tx| instruction::remove(tx, &removed, None, &reason_of("Replaced"), None));
    (test, ids)
}

mod given_instructions_in_every_layer_and_one_removed {
    use super::*;

    mod when_the_machines_instructions_are_read {
        use super::*;

        fn act() -> (Ids, instruction_read::MachineInstructions) {
            let (mut test, ids) = setup();
            (
                ids,
                test.read(|tx| instruction_read::machine_instructions(tx)),
            )
        }

        #[test]
        fn then_the_global_ones_come_without_the_removed_one() {
            let (ids, machine) = act();
            let found: Vec<String> = machine
                .global
                .into_iter()
                .map(|i| i.instruction.id)
                .collect();
            assert_eq!(found, [ids.global]);
        }

        #[test]
        fn then_the_harness_ones_group_by_harness_in_name_order() {
            let (ids, machine) = act();
            let groups: Vec<(String, Vec<String>)> = machine
                .harness
                .into_iter()
                .map(|g| {
                    (
                        g.harness,
                        g.instructions
                            .into_iter()
                            .map(|i| i.instruction.id)
                            .collect(),
                    )
                })
                .collect();
            assert_eq!(
                groups,
                [
                    ("claude-code".to_owned(), vec![ids.claude]),
                    ("t3-code".to_owned(), vec![ids.t3]),
                ]
            );
        }

        #[test]
        fn then_each_carries_its_text_cadence_and_empty_host_reference() {
            let (ids, machine) = act();
            let json = serde_json::to_value(&machine.harness[1].instructions[0]).unwrap();
            assert_eq!(
                (&json["text"], &json["cadence"], &json["reference"]),
                (
                    &serde_json::json!("Check threads."),
                    &serde_json::json!("every:5"),
                    &serde_json::json!(format!("orcnotes:///instruction/{}", ids.t3))
                )
            );
        }
    }

    mod when_the_workspaces_instructions_are_read {
        use super::*;

        fn act() -> (Ids, instruction_read::WorkspaceInstructions) {
            let (mut test, ids) = setup();
            let workspace = test.workspace.clone();
            (
                ids,
                test.read(|tx| instruction_read::workspace_instructions(tx, &workspace)),
            )
        }

        #[test]
        fn then_only_workspace_ones_come_each_with_its_workspace_reference() {
            let (ids, read) = act();
            let wrong: Vec<String> = read
                .instructions
                .iter()
                .filter(|i| {
                    i.instruction.layer != Layer::Workspace
                        || i.reference
                            != format!("orcnotes://test/instruction/{}", i.instruction.id)
                })
                .map(|i| i.instruction.id.clone())
                .collect();
            let has_added = read
                .instructions
                .iter()
                .any(|i| i.instruction.id == ids.workspace);
            assert_eq!((wrong, has_added), (vec![], true));
        }

        #[test]
        fn then_its_workflows_come_with_statuses_in_order_and_transitions() {
            let (_, read) = act();
            let question = read
                .workflows
                .iter()
                .find(|w| w.name == "question")
                .unwrap();
            let statuses: Vec<&str> = question.statuses.iter().map(|s| s.name.as_str()).collect();
            let baseline = orcnotes_core::baseline::WORKFLOWS
                .iter()
                .find(|w| w.name == "question")
                .unwrap();
            assert_eq!(
                (statuses, question.transitions.len()),
                (
                    vec!["open", "asked", "answered", "dropped"],
                    baseline.transitions.len()
                )
            );
        }
    }

    mod when_each_instructions_reference_is_built {
        use super::*;

        #[test]
        fn then_global_and_harness_ones_have_no_workspace_and_workspace_ones_do() {
            let (mut test, ids) = setup();
            let built = test.read(|tx| {
                [&ids.global, &ids.t3, &ids.workspace]
                    .iter()
                    .map(|id| instruction_read::reference_of(tx, id).map(|r| r.to_string()))
                    .collect::<orcnotes_core::Result<Vec<_>>>()
            });
            assert_eq!(
                built,
                [
                    format!("orcnotes:///instruction/{}", ids.global),
                    format!("orcnotes:///instruction/{}", ids.t3),
                    format!("orcnotes://test/instruction/{}", ids.workspace)
                ]
            );
        }

        #[test]
        fn then_a_removed_one_has_none() {
            let (mut test, ids) = setup();
            let error = test
                .test
                .store
                .read(|tx| instruction_read::reference_of(tx, &ids.removed))
                .unwrap_err();
            assert_eq!(error.code, ErrorCode::InstructionNotFound);
        }
    }

    mod when_references_are_resolved {
        use super::*;

        fn resolve(test: &mut TestWorkspace, text: &str) -> orcnotes_core::Result<String> {
            let parsed = reference::parse(text)?;
            test.test
                .store
                .read(|tx| instruction_read::resolve(tx, &parsed))
                .map(|found| found.id)
        }

        #[test]
        fn then_each_right_form_names_its_instruction() {
            let (mut test, ids) = setup();
            let found = [
                resolve(
                    &mut test,
                    &format!("orcnotes:///instruction/{}", ids.claude),
                )
                .unwrap(),
                resolve(
                    &mut test,
                    &format!("orcnotes://test/instruction/{}", ids.workspace),
                )
                .unwrap(),
            ];
            assert_eq!(found, [ids.claude, ids.workspace]);
        }

        #[test]
        fn then_a_form_that_doesnt_match_the_layer_is_refused() {
            let (mut test, ids) = setup();
            let codes = [
                resolve(
                    &mut test,
                    &format!("orcnotes://test/instruction/{}", ids.global),
                )
                .unwrap_err()
                .code,
                resolve(
                    &mut test,
                    &format!("orcnotes:///instruction/{}", ids.workspace),
                )
                .unwrap_err()
                .code,
            ];
            assert_eq!(
                codes,
                [
                    ErrorCode::InstructionNotFound,
                    ErrorCode::InstructionNotFound
                ]
            );
        }

        #[test]
        fn then_a_removed_one_is_refused() {
            let (mut test, ids) = setup();
            let code = resolve(
                &mut test,
                &format!("orcnotes:///instruction/{}", ids.removed),
            )
            .unwrap_err()
            .code;
            assert_eq!(code, ErrorCode::InstructionNotFound);
        }
    }
}

mod given_the_instruction_reference_forms {
    use super::*;

    mod when_each_is_built_and_parsed_back {
        use super::*;

        #[test]
        fn then_it_round_trips() {
            let forms = [
                Reference::new("", Target::Instruction("i3".to_owned())),
                Reference::new("orc-notes", Target::Instruction("i6".to_owned())),
            ];
            let parsed: Vec<Reference> = forms
                .iter()
                .map(|r| reference::parse(&r.to_string()).unwrap())
                .collect();
            assert_eq!(parsed, forms);
        }
    }

    mod when_malformed_ones_are_parsed {
        use super::*;

        #[test]
        fn then_each_is_refused() {
            let refused: Vec<bool> = [
                "orcnotes:///instruction/3",
                "orcnotes:///instruction/i0",
                "orcnotes:///entry/e1",
                "orcnotes:///instruction/i3/extra",
                "orcnotes:///instruction/i3?all=true",
            ]
            .iter()
            .map(|text| reference::parse(text).is_err())
            .collect();
            assert_eq!(refused, [true; 5]);
        }
    }
}

/// Review of the phase 5 screenshots: a global instruction kept here from
/// the machine `mac`, which the sync service no longer lists, so the CLI
/// marked it unlisted.
mod given_an_instruction_kept_from_a_machine_the_service_no_longer_lists {
    use super::*;

    fn kept_from_removed_mac() -> (TestWorkspace, String) {
        let (mut test, ids) = setup();
        let id = ids.global.clone();
        test.write(|tx| {
            tx.execute(
                "UPDATE instructions SET owner_machine = 'mac-gid' WHERE number = ?1",
                [id.trim_start_matches('i').parse::<i64>().unwrap()],
            )?;
            tx.execute(
                "INSERT INTO sync_state (key, value) VALUES ('machine_name:mac-gid', 'mac'), (?1, '1')",
                [instruction::unlisted_key("mac-gid")],
            )?;
            Ok(())
        });
        (test, id)
    }

    #[test]
    fn when_the_machines_instructions_are_read_then_it_says_it_was_removed() {
        let (mut test, id) = kept_from_removed_mac();

        let machine = test.read(|tx| instruction_read::machine_instructions(tx));

        let json = serde_json::to_value(&machine.global).unwrap();
        let kept = json
            .as_array()
            .unwrap()
            .iter()
            .find(|found| found["id"] == id.as_str())
            .unwrap();
        assert_eq!(kept["not_applied"], "removed");
    }
}
