mod support;

use orcnotes_core::baseline;
use orcnotes_core::instruction::{self, Cadence, InstructionsView, Layer};
use orcnotes_core::workflow_reference::{StatusReference, WorkflowReference, workflow_reference};
use support::TestWorkspace;

mod given_a_workspace_with_the_baseline {
    use super::*;

    fn setup() -> TestWorkspace {
        TestWorkspace::new()
    }

    mod when_its_workflow_reference_is_generated {
        use super::*;

        fn act() -> Vec<WorkflowReference> {
            let mut test = setup();
            let workspace = test.workspace.clone();
            test.read(|tx| workflow_reference(tx, &workspace))
        }

        #[test]
        fn then_it_names_each_baseline_workflow() {
            let reference = act();
            assert!(
                baseline::WORKFLOWS
                    .iter()
                    .all(|workflow| find(&reference, workflow.name).is_some())
            );
        }

        #[test]
        fn then_it_names_each_baseline_status_with_its_group() {
            let reference = act();
            assert!(baseline::WORKFLOWS.iter().all(|workflow| {
                let found = find(&reference, workflow.name).unwrap();
                workflow.statuses.iter().all(|status| {
                    found
                        .statuses
                        .iter()
                        .any(|s| s.name == status.name && s.group == status.group)
                })
            }));
        }

        #[test]
        fn then_it_marks_each_baseline_status_that_needs_the_human() {
            let reference = act();
            assert!(baseline::WORKFLOWS.iter().all(|workflow| {
                let found = find(&reference, workflow.name).unwrap();
                workflow.statuses.iter().all(|status| {
                    found
                        .statuses
                        .iter()
                        .any(|s| s.name == status.name && s.needs_human == status.needs_human)
                })
            }));
        }

        #[test]
        fn then_it_names_each_baseline_transition_with_its_reason_mark() {
            let reference = act();
            assert!(baseline::WORKFLOWS.iter().all(|workflow| {
                let found = find(&reference, workflow.name).unwrap();
                workflow.transitions.iter().all(|expected| {
                    found.transitions.iter().any(|transition| {
                        transition.from.as_deref() == expected.from
                            && transition.to == expected.to
                            && transition.requires_reason == expected.requires_reason
                    })
                })
            }));
        }
    }

    #[test]
    fn when_a_status_is_added_then_the_reference_names_it() {
        let mut test = setup();
        let workspace = test.workspace.clone();
        test.write(|tx| {
            tx.execute(
                "INSERT INTO statuses (workflow_id, name, status_group, needs_human, position)
                 SELECT id, 'review', 'waiting', 1, 99 FROM workflows
                  WHERE workspace_id = ?1 AND name = 'work'",
                [workspace.id],
            )?;
            Ok(())
        });

        let reference = test.read(|tx| workflow_reference(tx, &workspace));

        assert!(
            find(&reference, "work")
                .unwrap()
                .statuses
                .contains(&StatusReference {
                    name: "review".to_owned(),
                    group: orcnotes_core::types::StatusGroup::Waiting,
                    needs_human: true,
                    requires_reason: false,
                    check_within: None,
                })
        );
    }

    mod when_the_view_is_built_for_a_harness {
        use super::*;

        fn act() -> InstructionsView {
            let mut test = setup();
            let workspace = test.workspace.clone();
            test.write(|tx| {
                instruction::add(
                    tx,
                    Layer::Global,
                    None,
                    None,
                    Cadence::Start,
                    "Global one",
                    None,
                )?;
                instruction::add(
                    tx,
                    Layer::Harness,
                    Some("claude-code"),
                    None,
                    Cadence::Close,
                    "Claude Code one",
                    None,
                )?;
                instruction::add(
                    tx,
                    Layer::Harness,
                    Some("codex"),
                    None,
                    Cadence::Close,
                    "Codex one",
                    None,
                )
            });
            test.read(|tx| instruction::view(tx, &workspace, Some("claude-code")))
        }

        #[test]
        fn then_it_includes_the_global_instruction() {
            assert!(texts(&act().global).contains(&"Global one"));
        }

        #[test]
        fn then_it_includes_the_harness_instruction() {
            assert!(texts(&act().harness).contains(&"Claude Code one"));
        }

        #[test]
        fn then_it_leaves_out_another_harness_instruction() {
            assert!(!texts(&act().harness).contains(&"Codex one"));
        }

        #[test]
        fn then_it_includes_the_baseline_workspace_instructions() {
            let view = act();
            assert!(
                baseline::INSTRUCTIONS
                    .iter()
                    .all(|baseline| texts(&view.workspace).contains(&baseline.text))
            );
        }

        #[test]
        fn then_it_includes_the_workflow_reference() {
            assert!(find(&act().workflows, "work").is_some());
        }
    }

    #[test]
    fn when_the_view_is_built_without_a_harness_then_its_harness_list_is_empty() {
        let mut test = setup();
        let workspace = test.workspace.clone();
        test.write(|tx| {
            instruction::add(
                tx,
                Layer::Harness,
                Some("codex"),
                None,
                Cadence::Start,
                "Codex one",
                None,
            )
        });

        let view = test.read(|tx| instruction::view(tx, &workspace, None));

        assert!(view.harness.is_empty());
    }
}

fn find<'a>(reference: &'a [WorkflowReference], name: &str) -> Option<&'a WorkflowReference> {
    reference.iter().find(|workflow| workflow.name == name)
}

fn texts(instructions: &[instruction::Instruction]) -> Vec<&str> {
    instructions
        .iter()
        .map(|found| found.text.as_str())
        .collect()
}
