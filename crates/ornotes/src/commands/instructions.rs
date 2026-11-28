//! `ornotes instructions`.

use crate::cli::{InstructionsArgs, InstructionsCommand};
use crate::context::Context;
use crate::output::{CommandResult, Output, instruction_line, to_value};
use crate::render::section;
use ornotes_core::instruction::{self, Instruction, InstructionsView, Layer};
use ornotes_core::session;
use ornotes_core::workflow_reference::WorkflowReference;
use ornotes_core::workspace;
use ornotes_core::{Error, ErrorCode};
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
            let (added, due) = write(ctx, Some(*layer), |tx, workspace| {
                instruction::add(tx, *layer, harness.as_deref(), workspace, *cadence, text)
            })?;
            Ok(Output::new(
                json!({"instruction": to_value(&added)}),
                format!("Added {}.", instruction_line(&added)),
            )
            .with_instructions(due))
        }
        Some(InstructionsCommand::Edit { id, text, cadence }) => {
            let layer = layer_of(ctx, id)?;
            let (edited, due) = write(ctx, Some(layer), |tx, workspace| {
                instruction::edit(tx, id, workspace, text.as_deref(), *cadence)
            })?;
            Ok(Output::new(
                json!({"instruction": to_value(&edited)}),
                format!("Changed {}.", instruction_line(&edited)),
            )
            .with_instructions(due))
        }
        Some(InstructionsCommand::Remove { id }) => {
            let layer = layer_of(ctx, id)?;
            let (removed, due) = write(ctx, Some(layer), |tx, workspace| {
                instruction::remove(tx, id, workspace)
            })?;
            Ok(Output::new(
                json!({"instruction": to_value(&removed)}),
                format!("Removed {}.", instruction_line(&removed)),
            )
            .with_instructions(due))
        }
        Some(InstructionsCommand::List { layer, harness }) => {
            let workspace = current_workspace(ctx)?;
            let listed = ctx
                .store()?
                .read(|tx| instruction::list(tx, workspace.as_ref(), *layer, harness.as_deref()))?;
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

/// The current workspace when there is one; global and harness instructions
/// work outside any workspace.
fn current_workspace(ctx: &mut Context) -> Result<Option<workspace::Workspace>, Error> {
    let locator = match ctx.locator() {
        Ok(locator) => locator,
        Err(error) if error.code == ErrorCode::NotInWorkspace => return Ok(None),
        Err(error) => return Err(error),
    };
    match ctx.store()?.read(|tx| workspace::find(tx, &locator)) {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.code == ErrorCode::WorkspaceNotInitialised => Ok(None),
        Err(error) => Err(error),
    }
}

fn layer_of(ctx: &mut Context, id: &str) -> Result<Layer, Error> {
    let workspace = current_workspace(ctx)?;
    Ok(ctx
        .store()?
        .read(|tx| instruction::get(tx, id, workspace.as_ref()))?
        .layer)
}

/// Runs an instruction change. A workspace-layer change is a write in the
/// acting session; a global or harness change names no session.
fn write<T>(
    ctx: &mut Context,
    layer: Option<Layer>,
    f: impl FnOnce(&rusqlite::Transaction<'_>, Option<&workspace::Workspace>) -> ornotes_core::Result<T>,
) -> Result<(T, Vec<Instruction>), Error> {
    if layer == Some(Layer::Workspace) {
        return ctx.session_write(|tx, workspace, _| f(tx, Some(workspace)));
    }
    let workspace = current_workspace(ctx)?;
    let value = ctx.store()?.write(|tx| f(tx, workspace.as_ref()))?;
    Ok((value, Vec::new()))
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
                "{} ({}{})",
                status.name,
                status.group.label(),
                if status.needs_human {
                    ", needs the human"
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
                "{} -> {}",
                transition.from.as_deref().unwrap_or("any"),
                transition.to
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
