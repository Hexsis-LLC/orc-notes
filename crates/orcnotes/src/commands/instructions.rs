//! `orcnotes instructions`.

use crate::cli::{InstructionsArgs, InstructionsCommand};
use crate::context::Context;
use crate::output::{CommandResult, Output, copy_mark, instruction_line, to_value};
use crate::render::section;
use orcnotes_core::carry_out::{self, CarryOut};
use orcnotes_core::clock;
use orcnotes_core::detect::Locator;
use orcnotes_core::instruction::{self, Instruction, InstructionsView, Layer, PendingInstruction};
use orcnotes_core::renamed::{advised_for_listed, code_span, flag};
use orcnotes_core::session::{self, Session};
use orcnotes_core::session_work::WriteOptions;
use orcnotes_core::types::Reason;
use orcnotes_core::workflow_reference::WorkflowReference;
use orcnotes_core::workspace::{self, Workspace};
use orcnotes_core::{Error, ErrorCode};
use rusqlite::Connection;
use serde_json::json;

pub fn run(args: &InstructionsArgs, ctx: &mut Context) -> CommandResult {
    match &args.command {
        None => view(args.harness.as_deref(), ctx),
        Some(InstructionsCommand::Add {
            text,
            layer,
            harness,
            cadence,
            machine,
        }) => {
            instruction::check_scope(*layer, harness.as_deref(), machine.is_some())?;
            let (added, due) = change(
                ctx,
                |_, _| Ok(*layer),
                |tx, workspace, acting| {
                    let scope = machine
                        .as_deref()
                        .map(|name| scope_machine(tx, name))
                        .transpose()?;
                    instruction::add_scoped(
                        tx,
                        *layer,
                        harness.as_deref(),
                        scope.as_deref(),
                        workspace,
                        *cadence,
                        text,
                        acting,
                    )
                },
            )?;
            Ok(Output::new(
                json!({"instruction": to_value(&added)}),
                format!("Added {}", instruction_summary(&added)),
            )
            .with_instructions(due))
        }
        Some(InstructionsCommand::Edit {
            id,
            text,
            cadence,
            machine,
            any_machine,
        }) => {
            if machine.is_some() && *any_machine {
                return Err(Error::new(
                    ErrorCode::InvalidInput,
                    "give --machine <name> to keep it to one machine, or --any-machine to let it apply on every machine, not both",
                )
                .into());
            }
            let (edited, due) = change(
                ctx,
                |tx, workspace| Ok(instruction::get(tx, id, workspace)?.layer),
                |tx, workspace, acting| {
                    let scope = machine
                        .as_deref()
                        .map(|name| scope_machine(tx, name))
                        .transpose()?;
                    let rescope = match (&scope, any_machine) {
                        (Some(gid), _) => Some(instruction::Rescope::Machine(gid)),
                        (None, true) => Some(instruction::Rescope::AnyMachine),
                        (None, false) => None,
                    };
                    instruction::edit_scoped(
                        tx,
                        id,
                        workspace,
                        text.as_deref(),
                        *cadence,
                        rescope,
                        acting,
                    )
                },
            )?;
            Ok(Output::new(
                json!({"instruction": to_value(&edited)}),
                format!("Changed {}", instruction_summary(&edited)),
            )
            .with_instructions(due))
        }
        Some(InstructionsCommand::Remove { id, reason }) => {
            let reason = Reason::new(reason, "reason")?;
            let (removed, due) = change(
                ctx,
                |tx, workspace| Ok(instruction::get(tx, id, workspace)?.layer),
                |tx, workspace, acting| instruction::remove(tx, id, workspace, &reason, acting),
            )?;
            Ok(Output::new(
                json!({"instruction": to_value(&removed)}),
                format!(
                    "Removed {} (reason: {})",
                    instruction_summary(&removed),
                    reason.as_str()
                ),
            )
            .with_instructions(due))
        }
        Some(InstructionsCommand::Ack { ids, note }) => ack(ids, note.as_deref(), ctx),
        Some(InstructionsCommand::Pending) => pending(ctx),
        Some(InstructionsCommand::List {
            layer,
            harness,
            removed,
            all_machines,
        }) => {
            let copy_of = ctx.reading().map(|copy| copy.machine.id.clone());
            let in_copy = copy_of.is_some();
            // A workspace named in another machine's copy is found there,
            // whatever this checkout's is (agent-paper-cuts FR-060).
            let named = if in_copy && ctx.workspace_flag.is_some() {
                Some(ctx.read(|_, workspace| Ok(workspace.clone()))?)
            } else {
                None
            };
            let locator = ctx.locator();
            // Another machine's copy holds only its own registrations, so
            // the harness is checked against this machine first (review
            // round 1 of #205).
            if let (true, Some(harness)) = (in_copy, harness.as_deref()) {
                ctx.read_this_machine(|tx| orcnotes_core::harness::check(tx, harness))?;
            }
            let listed = ctx.read_db(|tx| {
                let workspace = match named {
                    Some(named) => Some(named),
                    None => optional_workspace(tx, &locator)?.ok(),
                };
                let list = if in_copy {
                    instruction::list_in_copy
                } else {
                    instruction::list
                };
                let mut listed =
                    list(tx, workspace.as_ref(), *layer, harness.as_deref(), *removed)?;
                instruction::mark_copies(tx, &mut listed, copy_of.as_deref())?;
                Ok(listed)
            })?;
            let read_from = ctx.reading().map(|copy| copy.machine.name.as_str());
            let mut text = match (listed.is_empty(), removed) {
                (true, false) => "No instructions.".to_owned(),
                (true, true) => "No removed instructions.".to_owned(),
                (false, _) => listed
                    .iter()
                    .map(|it| listed_line(it) + &copy_mark(it, read_from))
                    .collect::<Vec<_>>()
                    .join("\n"),
            };
            let mut data = json!({"instructions": to_value(&listed)});
            // Other machines' own instructions, labelled (sync-service
            // FR-031).
            if *all_machines {
                let data_dir = orcnotes_core::store::data_dir()?;
                let others = crate::holders::Holdings::read(&data_dir)?.machine_instructions()?;
                let mut rows = Vec::new();
                for (machine, found) in &others {
                    let views = found
                        .global
                        .iter()
                        .chain(found.harness.iter().flat_map(|h| h.instructions.iter()));
                    let mut lines = Vec::new();
                    for view in views {
                        lines.push(format!(
                            "  {} {}",
                            listed_line(&view.instruction),
                            view.reference
                        ));
                    }
                    if !lines.is_empty() {
                        text.push_str(&format!(
                            "\n\nOn {}, which alone changes them; {}:\n{}",
                            machine.name,
                            instruction::WHERE_THEY_APPLY,
                            lines.join("\n")
                        ));
                    }
                    rows.push(json!({"machine": machine, "instructions": to_value(found)}));
                }
                data["other_machines"] = json!(rows);
            }
            Ok(Output::new(data, text))
        }
    }
}

/// The global ID of the machine `name` names, by its name or global ID, for
/// an instruction's scope (sync-service FR-032): this machine or a machine
/// the sync service listed, which this one then keeps by name. Read inside
/// the write, whose writer is this machine's, or, in a replay, the
/// operation's. On a machine that isn't connected it's refused with
/// `SYNC_NOT_CONNECTED`, and an unknown name with `MACHINE_UNKNOWN`.
fn scope_machine(tx: &Connection, name: &str) -> orcnotes_core::Result<String> {
    let Some(writer) = orcnotes_core::sync::scope::writer() else {
        return Err(Error::new(
            ErrorCode::SyncNotConnected,
            format!(
                "this machine isn't connected to a sync service, so no instruction can be kept to the machine '{name}'; use --layer global or --layer harness, which apply on this machine, or connect it with `orcnotes sync connect` first"
            ),
        ));
    };
    let found = writer
        .known
        .iter()
        .chain(std::iter::once(&writer.this))
        .find(|machine| machine.gid == name || machine.name.eq_ignore_ascii_case(name))
        .cloned();
    let Some(machine) = found else {
        let mut names: Vec<String> = writer
            .known
            .iter()
            .chain(std::iter::once(&writer.this))
            .map(|machine| machine.name.clone())
            .collect();
        names.sort();
        names.dedup();
        return Err(Error::new(
            ErrorCode::MachineUnknown,
            format!(
                "no connected machine is named '{name}'; use one the sync service listed when this machine last reached it ({}), or, for a machine added since, run `orcnotes sync status` first, which asks the service for its machines",
                names.join(", ")
            ),
        )
        .with_details(json!({"machine": name, "known": names})));
    };
    orcnotes_core::machine::remember(tx, &machine)?;
    Ok(machine.gid)
}

/// The current workspace inside a transaction. The outer error is a storage
/// failure; the inner one says why there is no workspace (outside any
/// repository, or not initialised), which only workspace-layer changes need.
/// Global and harness instructions work without a workspace.
pub(crate) fn optional_workspace(
    tx: &Connection,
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

/// One listed instruction as text; a removed one also says when, why, and
/// by which session.
fn listed_line(instruction: &Instruction) -> String {
    let line = instruction_line(instruction);
    match &instruction.removal {
        Some(removal) => format!(
            "{line}  removed {}{}: {}",
            clock::age(&removal.removed_at),
            removal
                .removed_session
                .as_deref()
                .map(|session| format!(" by {session}"))
                .unwrap_or_default(),
            removal.removed_reason
        ),
        None => line,
    }
}

/// Runs an instruction change in one transaction. `layer_of` names the layer
/// the change touches. A workspace-layer change is a write in the acting
/// session, which `--session` names and `f` gets: held while instructions
/// are pending in it or it holds an overdue entry, counted, and checked for
/// due instructions (`session_work::session_write`). A global or harness
/// change needs no session; given `--session`, it is a write in that session
/// the same way, which it records as the actor. Given `--for`, any change
/// is a session write, so it needs `--session`.
fn change<T>(
    ctx: &mut Context,
    layer_of: impl FnOnce(&Connection, Option<&Workspace>) -> orcnotes_core::Result<Layer>,
    f: impl FnOnce(&Connection, Option<&Workspace>, Option<&Session>) -> orcnotes_core::Result<T>,
) -> Result<(T, Vec<Instruction>), Error> {
    let locator = ctx.locator();
    let acting = ctx.acting_name();
    let named = ctx.session_flag.clone();
    let carry_out = ctx.carry_out.clone();
    let command = ctx.command.clone();
    let mut known = None;
    let mut opened = None;
    let result = ctx.store_write(|tx| {
        let workspace = optional_workspace(tx, &locator)?;
        let layer = layer_of(tx, workspace.as_ref().ok())?;
        let name = match (layer, named) {
            (Layer::Workspace, _) => acting?,
            (_, Some(name)) => name,
            (_, None) if !carry_out.is_empty() => acting?,
            (_, None) => {
                let value = f(tx, workspace.as_ref().ok(), None)?;
                return Ok((value, Vec::new()));
            }
        };
        let workspace = workspace?;
        let acting = orcnotes_core::session::acting(tx, &workspace, &name)?;
        known = Some(acting.name.clone());
        let ids: Vec<&str> = carry_out.iter().map(String::as_str).collect();
        let carry_out = CarryOut::new(&command, &ids);
        carry_out::session_write_for(
            tx,
            &workspace,
            &acting,
            &WriteOptions::default(),
            &carry_out,
            || f(tx, Some(&workspace), Some(&acting)),
        )
        .map(|written| {
            opened = written.checkpoint;
            (written.value, written.due)
        })
    });
    if let Some(name) = known {
        ctx.act_in(name);
    }
    if result.is_ok() {
        ctx.opened(opened);
    }
    result
}

/// Acknowledges each named instruction in the acting session, and says what
/// is still pending. `acknowledgement` holds the one acknowledgement when one
/// instruction is named, and is null when several are; `acknowledgements`
/// holds each, in the order named.
fn ack(ids: &[String], note: Option<&str>, ctx: &mut Context) -> CommandResult {
    let note = note.map(|note| Reason::new(note, "note")).transpose()?;
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let (acknowledged, remaining) = ctx.session_ack(|tx, workspace, session| {
        let acknowledged = instruction::ack_many(tx, workspace, session, &ids, note.as_ref())?;
        Ok((acknowledged, instruction::pending(tx, session)?))
    })?;
    let session = ctx.acting_session().unwrap_or_default();
    let rest = if remaining.is_empty() {
        format!("Nothing else is pending in {session}.")
    } else {
        let ids: Vec<&str> = remaining
            .iter()
            .map(|pending| pending.instruction.id.as_str())
            .collect();
        format!("Still pending: {}.", ids.join(", "))
    };
    let lines: Vec<String> = acknowledged
        .iter()
        .map(|ack| format!("Acknowledged {}", instruction_summary(&ack.instruction)))
        .collect();
    let single = match acknowledged.as_slice() {
        [one] => to_value(one),
        _ => serde_json::Value::Null,
    };
    Ok(Output::new(
        json!({
            "acknowledgement": single,
            "acknowledgements": to_value(&acknowledged),
            "pending_instructions": to_value(&remaining),
        }),
        format!("{}\n{rest}", lines.join("\n")),
    ))
}

/// Lists the instructions pending in the session `--session` names.
fn pending(ctx: &mut Context) -> CommandResult {
    let name = ctx.session_flag.clone().ok_or_else(|| {
        Error::new(
            ErrorCode::SessionRequired,
            "name the session whose pending instructions to list: pass --session <name>",
        )
    })?;
    let (found, pending) = ctx.read(|tx, workspace| {
        let found = session::find(tx, workspace, &name)?;
        let pending = instruction::pending(tx, &found)?;
        Ok((found, pending))
    })?;
    let text = if pending.is_empty() {
        format!("No instructions are pending in {}.", found.name)
    } else {
        format!(
            "Pending in {}:\n{}\n{}",
            found.name,
            pending_lines(&pending).join("\n"),
            ack_hint(&found.name)
        )
    };
    Ok(Output::new(
        json!({"pending_instructions": to_value(&pending)}),
        text,
    ))
}

/// Pending instructions as text lines, each saying when it came due.
pub fn pending_lines(pending: &[PendingInstruction]) -> Vec<String> {
    pending
        .iter()
        .map(|pending| {
            let due = match pending.moment.as_str() {
                "write" => format!("due at write {}", pending.write_count),
                "close" => "due at the close".to_owned(),
                _ => "due at the start".to_owned(),
            };
            format!("{}  ({due})", instruction_line(&pending.instruction))
        })
        .collect()
}

/// How to acknowledge each instruction in the session `session`.
pub fn ack_hint(session: &str) -> String {
    crate::output::ack_hint(Some(session))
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

/// The instructions view for `--session`, or for `--harness` without a
/// session. With neither, it is refused, so no harness instruction is left
/// out unnoticed (FR-018).
fn view(harness: Option<&str>, ctx: &mut Context) -> CommandResult {
    let session_name = ctx.session_flag.clone();
    if session_name.is_none() && harness.is_none() {
        return Err(Error::new(
            ErrorCode::SessionRequired,
            "name whose instructions to print: pass --session <name> for a session's, or --harness <harness> for a harness's without a session",
        )
        .into());
    }
    let view = ctx.read(|tx, workspace| {
        if let Some(harness) = harness {
            orcnotes_core::harness::ensure_known(tx, harness)?;
        }
        let harness = match (&session_name, harness) {
            (Some(name), _) => Some(session::find(tx, workspace, name)?.harness),
            (None, Some(harness)) => Some(harness.to_owned()),
            (None, None) => None,
        };
        instruction::view(tx, workspace, harness.as_deref())
    })?;
    Ok(Output::new(to_value(&view), view_text(&view, ctx)))
}

fn view_text(view: &InstructionsView, ctx: &Context) -> String {
    let lines = |list: &[Instruction]| {
        list.iter()
            .map(|it| instruction_line(it) + &copy_mark(it, None))
            .map(|line| line[2..].to_owned())
            .collect::<Vec<_>>()
    };
    let mut parts = vec![
        section("Global instructions", lines(&view.global)),
        section("Harness instructions", lines(&view.harness)),
    ];
    // Only a connected machine has machine instructions (sync-service
    // FR-032), so the section shows only when one applies here.
    if !view.machine.is_empty() {
        parts.push(section("Machine instructions", lines(&view.machine)));
    }
    parts.push(section("Workspace instructions", lines(&view.workspace)));
    // Other machines' that would apply but don't (review round 1 of #142).
    if !view.not_applied.is_empty() {
        parts.push(section("Not applied here", lines(&view.not_applied)));
    }
    parts.push("Workflows (live):".to_owned());
    for workflow in &view.workflows {
        parts.push(workflow_text(workflow) + &no_check_within_text(workflow, ctx));
    }
    if view.workflows.is_empty() {
        parts.push("  none".to_owned());
    }
    parts.join("\n")
}

/// The line under a workflow that names its unfinished statuses with no
/// check-within rule, with the command that gives one a rule, or nothing
/// when each has one (agent-paper-cuts FR-057). Another machine's workflow
/// gets no command, since only that machine changes it.
pub fn no_check_within_text(workflow: &WorkflowReference, ctx: &Context) -> String {
    let statuses = &workflow.no_check_within;
    if statuses.is_empty() {
        return String::new();
    }
    let mut text = format!(
        "\n    no check-within rule, so never overdue: {}",
        statuses.join(", ")
    );
    if ctx.reading().is_none() {
        let session = ctx.session_flag.as_deref();
        let session = session.map_or("--session <name>".to_owned(), |it| flag("session", it));
        let command = advised_for_listed(
            "orcnotes workflow status set {} <status> --check-within <duration> {+}",
            &[&workflow.name, &session],
            "<status>",
            statuses.iter().map(String::as_str),
        );
        text.push_str(&format!("; set one with {}", code_span(&command)));
    }
    text
}

/// A workflow's statuses, transitions, and any stranded statuses as text.
pub fn workflow_text(workflow: &WorkflowReference) -> String {
    let statuses: Vec<String> = workflow
        .statuses
        .iter()
        .map(|status| {
            format!(
                "{} ({}{}{}{})",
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
                },
                status
                    .check_within
                    .map(|rule| format!(", check within {rule}"))
                    .unwrap_or_default()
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
    let mut text = format!(
        "  {}\n    statuses: {}\n    transitions: {}",
        workflow.name,
        statuses.join(", "),
        if transitions.is_empty() {
            "none".to_owned()
        } else {
            transitions.join(", ")
        }
    );
    if !workflow.stranded.is_empty() {
        text.push_str(&format!(
            "\n    stranded (no path to a done status): {}",
            workflow.stranded.join(", ")
        ));
    }
    text
}
