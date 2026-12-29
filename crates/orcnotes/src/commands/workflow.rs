//! `orcnotes workflow`.

use crate::cli::{StatusCommand, TransitionCommand, WorkflowCommand};
use crate::commands::entry::read_text;
use crate::commands::instructions::{no_check_within_text, workflow_text};
use crate::context::Context;
use crate::output::{self, CommandResult, Output, to_value};
use crate::render;
use orcnotes_core::renamed::advised_span;
use orcnotes_core::types::{Reason, StalenessRule};
use orcnotes_core::workflow::{
    self, AffectedEntry, ChangeOptions, EntryChange, HumanNotes, NewStatus, StatusChange, Workflow,
};
use orcnotes_core::workflow_reference::{StatusReference, TransitionReference, WorkflowReference};
use orcnotes_core::{Error, ErrorCode};
use serde_json::json;

pub fn run(command: &WorkflowCommand, ctx: &mut Context) -> CommandResult {
    match command {
        WorkflowCommand::List => {
            let workflows = ctx.read(workflow::list)?;
            let text = if workflows.is_empty() {
                output::none_yet(
                    "No workflows",
                    &format!(
                        "create one with {}",
                        advised_span("orcnotes workflow create <name>", &[])
                    ),
                    ctx.reading().is_some(),
                )
            } else {
                workflows.iter().map(text).collect::<Vec<_>>().join("\n")
            };
            Ok(Output::new(
                json!({"workflows": to_value(&workflows)}),
                text,
            ))
        }
        WorkflowCommand::Show { workflow: name } => {
            let found = ctx.read(|tx, workspace| workflow::get(tx, workspace, name))?;
            let mut value = to_value(&found);
            let reference = reference(&found);
            value["stranded"] = json!(reference.stranded);
            value["no_check_within"] = json!(reference.no_check_within);
            let text = workflow_text(&reference) + &no_check_within_text(&reference, ctx);
            Ok(Output::new(json!({"workflow": value}), text))
        }
        WorkflowCommand::Create { name } => change(
            ctx,
            |tx, workspace, session| workflow::create(tx, workspace, session, name),
            "Created",
        ),
        WorkflowCommand::Rename {
            workflow: name,
            new_name,
        } => change(
            ctx,
            |tx, workspace, session| workflow::rename(tx, workspace, session, name, new_name),
            "Renamed",
        ),
        WorkflowCommand::Delete {
            workflow: name,
            move_to,
            change,
        } => {
            let target = move_to.as_deref().map(split_target).transpose()?;
            let inputs =
                EntryChangeInputs::read(change.human_notes.as_deref(), change.reason.as_deref())?;
            let (deleted, due) = ctx.session_write(|tx, workspace, session| {
                workflow::delete_with(
                    tx,
                    workspace,
                    session,
                    name,
                    target.as_ref().map(|(w, s)| (w.as_str(), s.as_str())),
                    inputs.options(),
                )
            })?;
            Ok(Output::new(
                json!({"workflow": to_value(&deleted.workflow), "affected": to_value(&deleted.affected)}),
                format!(
                    "Deleted the workflow {}.\n{}",
                    deleted.workflow.name,
                    affected_text(&deleted.affected)
                ),
            )
            .with_instructions(due))
        }
        WorkflowCommand::Status(command) => status(command, ctx),
        WorkflowCommand::Transition(command) => transition(command, ctx),
        WorkflowCommand::MoveEntries { from, to, change } => {
            let from = split_target(from)?;
            let to = split_target(to)?;
            let inputs =
                EntryChangeInputs::read(change.human_notes.as_deref(), change.reason.as_deref())?;
            let (moved, due) = ctx.session_write(|tx, workspace, session| {
                workflow::move_entries_with(
                    tx,
                    workspace,
                    session,
                    (&from.0, &from.1),
                    (&to.0, &to.1),
                    inputs.options(),
                )
            })?;
            Ok(Output::new(
                json!({"moved": moved.len(), "affected": to_value(&moved)}),
                format!(
                    "Moved {} entries from {}:{} to {}:{}.\n{}",
                    moved.len(),
                    from.0,
                    from.1,
                    to.0,
                    to.1,
                    affected_text(&moved)
                ),
            )
            .with_instructions(due))
        }
    }
}

fn status(command: &StatusCommand, ctx: &mut Context) -> CommandResult {
    match command {
        StatusCommand::Add {
            workflow: name,
            status,
            group,
            needs_human,
            requires_reason,
            check_within,
            after,
        } => {
            let check_within = check_within_rule(check_within.as_deref())?;
            change(
                ctx,
                |tx, workspace, session| {
                    workflow::add_status(
                        tx,
                        workspace,
                        session,
                        name,
                        NewStatus {
                            name: status,
                            group: Some(*group),
                            needs_human: *needs_human,
                            requires_reason: *requires_reason,
                            check_within,
                            after: after.as_deref(),
                        },
                    )
                },
                "Added a status to",
            )
        }
        StatusCommand::Rename {
            workflow: name,
            status,
            new_name,
        } => change(
            ctx,
            |tx, workspace, session| {
                workflow::rename_status(tx, workspace, session, name, status, new_name)
            },
            "Renamed a status of",
        ),
        StatusCommand::Set {
            workflow: name,
            status,
            group,
            needs_human,
            not_needs_human,
            requires_reason,
            not_requires_reason,
            check_within,
            clear_check_within,
            position,
            change: entry_change,
        } => {
            let check_within = check_within_rule(check_within.as_deref())?;
            let needs = flag(*needs_human, *not_needs_human);
            let reason = flag(*requires_reason, *not_requires_reason);
            let inputs = EntryChangeInputs::read(entry_change.human_notes.as_deref(), None)?;
            entries_change(
                ctx,
                |tx, workspace, session| {
                    workflow::set_status_with(
                        tx,
                        workspace,
                        session,
                        name,
                        status,
                        StatusChange {
                            group: *group,
                            needs_human: needs,
                            requires_reason: reason,
                            check_within,
                            clear_check_within: *clear_check_within,
                            position: *position,
                        },
                        inputs.options(),
                    )
                },
                "Changed a status of",
            )
        }
        StatusCommand::Merge {
            workflow: name,
            status,
            into,
            change: entry_change,
        } => {
            let inputs = EntryChangeInputs::read(
                entry_change.human_notes.as_deref(),
                entry_change.reason.as_deref(),
            )?;
            entries_change(
                ctx,
                |tx, workspace, session| {
                    workflow::merge_status_with(
                        tx,
                        workspace,
                        session,
                        name,
                        status,
                        into,
                        inputs.options(),
                    )
                },
                "Merged a status of",
            )
        }
        StatusCommand::Remove {
            workflow: name,
            status,
            move_to,
            change: entry_change,
        } => {
            let inputs = EntryChangeInputs::read(
                entry_change.human_notes.as_deref(),
                entry_change.reason.as_deref(),
            )?;
            entries_change(
                ctx,
                |tx, workspace, session| {
                    workflow::remove_status_with(
                        tx,
                        workspace,
                        session,
                        name,
                        status,
                        move_to.as_deref(),
                        inputs.options(),
                    )
                },
                "Removed a status from",
            )
        }
    }
}

fn transition(command: &TransitionCommand, ctx: &mut Context) -> CommandResult {
    match command {
        TransitionCommand::Add {
            workflow: name,
            from,
            to,
            requires_reason,
        } => change(
            ctx,
            |tx, workspace, session| {
                workflow::add_transition(
                    tx,
                    workspace,
                    session,
                    name,
                    any(from),
                    to,
                    *requires_reason,
                )
            },
            "Added a transition to",
        ),
        TransitionCommand::Set {
            workflow: name,
            from,
            to,
            requires_reason,
            not_requires_reason: _,
        } => change(
            ctx,
            |tx, workspace, session| {
                workflow::set_transition(
                    tx,
                    workspace,
                    session,
                    name,
                    any(from),
                    to,
                    *requires_reason,
                )
            },
            "Changed a transition of",
        ),
        TransitionCommand::Remove {
            workflow: name,
            from,
            to,
        } => change(
            ctx,
            |tx, workspace, session| {
                workflow::remove_transition(tx, workspace, session, name, any(from), to)
            },
            "Removed a transition from",
        ),
    }
}

/// The inputs of a workflow change that moves or regroups entries, read
/// from its flags before the change runs.
struct EntryChangeInputs {
    human_notes: Option<HumanNotes>,
    reason: Option<Reason>,
}

impl EntryChangeInputs {
    /// Reads `--human-notes` (a file, or `-` for standard input) and
    /// `--reason`, refusing a blank reason.
    fn read(human_notes: Option<&str>, reason: Option<&str>) -> Result<EntryChangeInputs, Error> {
        let human_notes = human_notes
            .map(|path| HumanNotes::parse(&read_text(path)?))
            .transpose()?;
        let reason = reason.map(|text| Reason::new(text, "reason")).transpose()?;
        Ok(EntryChangeInputs {
            human_notes,
            reason,
        })
    }

    fn options(&self) -> ChangeOptions<'_> {
        ChangeOptions {
            human_notes: self.human_notes.as_ref(),
            reason: self.reason.as_ref(),
        }
    }
}

/// A pair of opposite flags as a change: `Some(true)`, `Some(false)`, or
/// `None` when neither is given.
fn flag(on: bool, off: bool) -> Option<bool> {
    match (on, off) {
        (true, _) => Some(true),
        (_, true) => Some(false),
        _ => None,
    }
}

/// Parses `--check-within`, refusing text that isn't a duration and a zero
/// duration with `INVALID_INPUT`.
fn check_within_rule(text: Option<&str>) -> Result<Option<StalenessRule>, Error> {
    text.map(|text| StalenessRule::parse(text, "--check-within"))
        .transpose()
}

/// `any`, exactly in lowercase, means a transition from every status (spec
/// FR-034); any other spelling names a status.
fn any(from: &str) -> Option<&str> {
    (from != workflow::ANY).then_some(from)
}

/// Splits `<workflow>:<status>`.
pub fn split_target(text: &str) -> Result<(String, String), Error> {
    text.rsplit_once(':')
        .filter(|(workflow, status)| !workflow.is_empty() && !status.is_empty())
        .map(|(workflow, status)| (workflow.to_owned(), status.to_owned()))
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidInput,
                format!("'{text}' isn't <workflow>:<status>"),
            )
        })
}

fn change(
    ctx: &mut Context,
    f: impl FnOnce(
        &rusqlite::Connection,
        &orcnotes_core::workspace::Workspace,
        &orcnotes_core::session::Session,
    ) -> orcnotes_core::Result<Workflow>,
    verb: &str,
) -> CommandResult {
    let (changed, due) = ctx.session_write(f)?;
    Ok(shown(
        &changed,
        format!("{verb} the workflow {}:\n{}", changed.name, text(&changed)),
    )
    .with_instructions(due))
}

/// Runs a workflow change that can move or regroup entries, showing the
/// workflow and listing each live entry it moved or regrouped (spec FR-035).
fn entries_change(
    ctx: &mut Context,
    f: impl FnOnce(
        &rusqlite::Connection,
        &orcnotes_core::workspace::Workspace,
        &orcnotes_core::session::Session,
    ) -> orcnotes_core::Result<EntryChange>,
    verb: &str,
) -> CommandResult {
    let (changed, due) = ctx.session_write(f)?;
    Ok(Output::new(
        json!({"workflow": to_value(&changed.workflow), "affected": to_value(&changed.affected)}),
        format!(
            "{verb} the workflow {}:\n{}\n{}",
            changed.workflow.name,
            text(&changed.workflow),
            affected_text(&changed.affected)
        ),
    )
    .with_instructions(due))
}

/// The entries a change moved or regrouped, one per line.
fn affected_text(affected: &[AffectedEntry]) -> String {
    render::section(
        "Entries affected",
        affected
            .iter()
            .map(|entry| format!("{}  {}", entry.id, entry.title)),
    )
}

fn shown(workflow: &Workflow, text: String) -> Output {
    Output::new(json!({"workflow": to_value(workflow)}), text)
}

fn text(workflow: &Workflow) -> String {
    workflow_text(&reference(workflow))
}

fn reference(workflow: &Workflow) -> WorkflowReference {
    WorkflowReference::new(
        workflow.name.clone(),
        workflow
            .statuses
            .iter()
            .map(|status| StatusReference {
                name: status.name.clone(),
                group: status.group,
                needs_human: status.needs_human,
                requires_reason: status.requires_reason,
                check_within: status.check_within,
            })
            .collect(),
        workflow
            .transitions
            .iter()
            .map(|transition| TransitionReference {
                from: transition.from.clone(),
                to: transition.to.clone(),
                requires_reason: transition.requires_reason,
            })
            .collect(),
    )
}
