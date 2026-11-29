//! `ornotes instructions`.

use crate::cli::{InstructionsArgs, InstructionsCommand};
use crate::context::Context;
use crate::output::{CommandResult, Output, instruction_line, to_value};
use crate::render::section;
use ornotes_core::detect::Locator;
use ornotes_core::instruction::{self, Instruction, InstructionsView, Layer, Moment};
use ornotes_core::session;
use ornotes_core::workflow_reference::WorkflowReference;
use ornotes_core::workspace::{self, Workspace};
use ornotes_core::{Error, ErrorCode};
use rusqlite::Transaction;
use serde_json::json;

pub fn run(args: &InstructionsArgs, ctx: &mut Context) -> CommandResult {
    match &args.command {
        None => view(args.harness.as_deref(), ctx),
        Some(InstructionsCommand::Add {
            text,
            layer,
            harness,
            cadence,
        }) => {
            let (added, due) = change(
                ctx,
                |_, _| Ok(*layer),
                |tx, workspace| {
                    instruction::add(tx, *layer, harness.as_deref(), workspace, *cadence, text)
                },
            )?;
            Ok(Output::new(
                json!({"instruction": to_value(&added)}),
                format!("Added {}", instruction_summary(&added)),
            )
            .with_instructions(due))
        }
        Some(InstructionsCommand::Edit { id, text, cadence }) => {
            let (edited, due) = change(
                ctx,
                |tx, workspace| Ok(instruction::get(tx, id, workspace)?.layer),
                |tx, workspace| instruction::edit(tx, id, workspace, text.as_deref(), *cadence),
            )?;
            Ok(Output::new(
                json!({"instruction": to_value(&edited)}),
                format!("Changed {}", instruction_summary(&edited)),
            )
            .with_instructions(due))
        }
        Some(InstructionsCommand::Remove { id }) => {
            let (removed, due) = change(
                ctx,
                |tx, workspace| Ok(instruction::get(tx, id, workspace)?.layer),
                |tx, workspace| instruction::remove(tx, id, workspace),
            )?;
            Ok(Output::new(
                json!({"instruction": to_value(&removed)}),
                format!("Removed {}", instruction_summary(&removed)),
            )
            .with_instructions(due))
        }
        Some(InstructionsCommand::List { layer, harness }) => {
            let locator = ctx.locator();
            let listed = ctx.store()?.read(|tx| {
                let workspace = optional_workspace(tx, &locator)?.ok();
                instruction::list(tx, workspace.as_ref(), *layer, harness.as_deref())
            })?;
            let text = if listed.is_empty() {
                "No instructions.".to_owned()
            } else {
                listed
                    .iter()
                    .map(instruction_line)
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Ok(Output::new(
                json!({"instructions": to_value(&listed)}),
                text,
            ))
        }
    }
}

/// The current workspace inside a transaction. The outer error is a storage
/// failure; the inner one says why there is no workspace (outside any
/// repository, or not initialised), which only workspace-layer changes need.
/// Global and harness instructions work without a workspace.
fn optional_workspace(
    tx: &Transaction<'_>,
    locator: &Result<Locator, Error>,
) -> Result<Result<Workspace, Error>, Error> {
    let locator = match locator {
        Ok(locator) => locator,
        Err(error) if error.code == ErrorCode::NotInWorkspace => return Ok(Err(error.clone())),
        Err(error) => return Err(error.clone()),
    };
    match workspace::find(tx, locator) {
        Ok(found) => Ok(Ok(found)),
        Err(error) if error.code == ErrorCode::WorkspaceNotInitialised => Ok(Err(error)),
        Err(error) => Err(error),
    }
}

/// Runs an instruction change in one transaction. `layer_of` names the layer
/// the change touches; a workspace-layer change is a write in the acting
/// session, counted and checked for due instructions, while a global or harness
/// change names no session.
fn change<T>(
    ctx: &mut Context,
    layer_of: impl FnOnce(&Transaction<'_>, Option<&Workspace>) -> ornotes_core::Result<Layer>,
    f: impl FnOnce(&Transaction<'_>, Option<&Workspace>) -> ornotes_core::Result<T>,
) -> Result<(T, Vec<Instruction>), Error> {
    let locator = ctx.locator();
    let acting = ctx.acting_name();
    ctx.store()?.write(|tx| {
        let workspace = optional_workspace(tx, &locator)?;
        let layer = layer_of(tx, workspace.as_ref().ok())?;
        if layer != Layer::Workspace {
            let value = f(tx, workspace.as_ref().ok())?;
            return Ok((value, Vec::new()));
        }
        let workspace = workspace?;
        let name = acting?;
        let acting = session::acting(tx, &workspace, &name)?;
        let value = f(tx, Some(&workspace))?;
        let count = session::record_write(tx, acting.id)?;
        let due = instruction::due(tx, &workspace, &acting.harness, Moment::Write { count })?;
        Ok((value, due))
    })
}

/// One changed instruction as text, as the other commands name what they
/// changed: `<id> [<layer>, <cadence>] <text>`.
fn instruction_summary(instruction: &Instruction) -> String {
    format!(
        "{} [{}, {}] {}",
        instruction.id,
        instruction.layer_label(),
        instruction.cadence,
        instruction.text
    )
}

fn view(harness: Option<&str>, ctx: &mut Context) -> CommandResult {
    let session_name = ctx.session_flag.clone().or_else(|| {
        std::env::var(crate::context::SESSION_ENV)
            .ok()
            .filter(|s| !s.is_empty())
    });
    let view = ctx.read(|tx, workspace| {
        let harness = match (&session_name, harness) {
            (Some(name), _) => Some(session::find(tx, workspace, name)?.harness),
            (None, Some(harness)) => Some(harness.to_owned()),
            (None, None) => None,
        };
        instruction::view(tx, workspace, harness.as_deref())
    })?;
    Ok(Output::new(to_value(&view), view_text(&view)))
}

fn view_text(view: &InstructionsView) -> String {
    let lines = |list: &[Instruction]| {
        list.iter()
            .map(instruction_line)
            .map(|line| line[2..].to_owned())
            .collect::<Vec<_>>()
    };
    let mut parts = vec![
        section("Global instructions", lines(&view.global)),
        section("Harness instructions", lines(&view.harness)),
        section("Workspace instructions", lines(&view.workspace)),
        "Workflows (live):".to_owned(),
    ];
    for workflow in &view.workflows {
        parts.push(workflow_text(workflow));
    }
    if view.workflows.is_empty() {
        parts.push("  none".to_owned());
    }
    parts.join("\n")
}

/// A workflow's statuses and transitions as text.
pub fn workflow_text(workflow: &WorkflowReference) -> String {
    let statuses: Vec<String> = workflow
        .statuses
        .iter()
        .map(|status| {
            format!(
                "{} ({}{}{})",
                status.name,
                status.group.label(),
                if status.needs_human {
                    ", needs the human"
                } else {
                    ""
                },
                if status.requires_reason {
                    ", requires a reason"
                } else {
                    ""
                }
            )
        })
        .collect();
    let transitions: Vec<String> = workflow
        .transitions
        .iter()
        .map(|transition| {
            format!(
                "{} -> {}{}",
                transition.from.as_deref().unwrap_or("any"),
                transition.to,
                if transition.requires_reason {
                    " (requires a reason)"
                } else {
                    ""
                }
            )
        })
        .collect();
    format!(
        "  {}\n    statuses: {}\n    transitions: {}",
        workflow.name,
        statuses.join(", "),
        if transitions.is_empty() {
            "none".to_owned()
        } else {
            transitions.join(", ")
        }
    )
}
