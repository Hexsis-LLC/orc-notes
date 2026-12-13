//! `orcnotes fog`.

use crate::cli::FogCommand;
use crate::commands::entry::{read_human_note, required_next_step};
use crate::context::{Context, Outcome};
use crate::output::{CommandResult, Output, to_value};
use crate::render::{fog_event_line, fog_line};
use orcnotes_core::Error;
use orcnotes_core::fog::{self, FogItem};
use orcnotes_core::session::Session;
use orcnotes_core::session_work::WriteOptions;
use orcnotes_core::types::Reason;
use orcnotes_core::workspace::Workspace;
use rusqlite::Connection;
use serde_json::json;

pub fn run(command: &FogCommand, ctx: &mut Context) -> CommandResult {
    match command {
        FogCommand::Add { title, entry } => {
            let (added, due) = ctx.session_write(|tx, workspace, session| {
                fog::add(tx, workspace, session, title, entry.as_deref())
            })?;
            Ok(item("Added", &added).with_instructions(due))
        }
        FogCommand::List { entry } => {
            let session = ctx.session_flag.clone();
            let items = ctx.read(|tx, workspace| {
                fog::list(tx, workspace, session.as_deref(), entry.as_deref())
            })?;
            let text = if items.is_empty() {
                "No fog.".to_owned()
            } else {
                items.iter().map(fog_line).collect::<Vec<_>>().join("\n")
            };
            Ok(Output::new(json!({"fog": to_value(&items)}), text))
        }
        FogCommand::Edit { fog: id, title } => {
            fog_write(ctx, id, "Retitled", |tx, workspace, session| {
                fog::edit(tx, workspace, session, title, id)
            })
        }
        FogCommand::Promote {
            fog: id,
            workflow,
            status,
            human_note,
            next_step,
        } => {
            let human_note = read_human_note(human_note)?;
            let next_step = required_next_step(next_step)?;
            let (promoted, due) =
                ctx.session_write_with(WriteOptions::on_fog(id), |tx, workspace, session| {
                    fog::promote_with(
                        tx,
                        workspace,
                        session,
                        id,
                        workflow,
                        status,
                        &next_step,
                        human_note.as_ref(),
                    )
                })?;
            let text = format!(
                "Promoted {id} to {}  [{}/{}]  {}{}.",
                promoted.id,
                promoted.workflow,
                promoted.status,
                promoted.title,
                promoted
                    .parent
                    .as_deref()
                    .map(|parent| format!(", part of {parent}"))
                    .unwrap_or_default()
            );
            Ok(Output::new(json!({"entry": to_value(&promoted)}), text).with_instructions(due))
        }
        FogCommand::Move {
            fog: id,
            to_session,
            entry,
            reason,
        } => {
            let reason = Reason::new(reason, "reason")?;
            let replaying = ctx.is_replaying();
            fog_write(ctx, id, "Moved", |tx, workspace, session| {
                // As `entry move` (review round 2 of PR #212, M).
                if !replaying {
                    crate::context::ensure_no_conflicting_start(tx, workspace, to_session)?;
                }
                fog::move_to(
                    tx,
                    workspace,
                    session,
                    id,
                    to_session,
                    entry.as_deref(),
                    &reason,
                )
            })
        }
        FogCommand::Dismiss { fog: id, reason } => {
            let reason = Reason::new(reason, "reason")?;
            let (dismissed, due) = ctx
                .session_write_with(WriteOptions::on_fog(id), |tx, workspace, session| {
                    fog::dismiss(tx, workspace, session, id, &reason)
                })?;
            Ok(item("Dismissed", &dismissed).with_instructions(due))
        }
        FogCommand::History { fog: id } => {
            let (found, events) = ctx.read(|tx, workspace| {
                Ok((
                    fog::get(tx, workspace, id)?,
                    fog::history(tx, workspace, id)?,
                ))
            })?;
            let mut lines = vec![fog_line(&found)];
            lines.extend(
                events
                    .iter()
                    .map(|event| format!("  {}", fog_event_line(event))),
            );
            Ok(Output::new(
                json!({"fog": found.id, "events": to_value(&events)}),
                lines.join("\n"),
            ))
        }
    }
}

/// Runs a change to the fog item `id` whose repeat is harmless (issue
/// #141) and reports it: `verb` and the item it changed, or, when it asked
/// for exactly the state the item is already in and so wrote nothing, the
/// item as it stands and why nothing changed. `data.changed` says which.
fn fog_write(
    ctx: &mut Context,
    id: &str,
    verb: &str,
    f: impl FnOnce(&Connection, &Workspace, &Session) -> Result<FogItem, Error>,
) -> CommandResult {
    match ctx.session_write_or_repeat(WriteOptions::on_fog(id), f)? {
        Outcome::Changed(fog, due) => {
            let mut output = item(verb, &fog);
            output.data["changed"] = json!(true);
            Ok(output.with_instructions(due))
        }
        Outcome::Unchanged(repeat) => {
            let fog = ctx.read(|tx, workspace| fog::get(tx, workspace, id))?;
            Ok(Output::new(
                json!({"fog_item": to_value(&fog), "changed": false}),
                format!("Unchanged {}: {}.", fog_line(&fog), repeat.message),
            ))
        }
    }
}

fn item(verb: &str, fog: &FogItem) -> Output {
    Output::new(
        json!({"fog_item": to_value(fog)}),
        format!("{verb} {}", fog_line(fog)),
    )
}
