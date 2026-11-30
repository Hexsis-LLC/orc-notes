//! `orcnotes fog`.

use crate::cli::FogCommand;
use crate::commands::entry::{read_human_note, required_next_step};
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use crate::render::{fog_event_line, fog_line};
use orcnotes_core::fog::{self, FogItem};
use orcnotes_core::session_work::WriteOptions;
use orcnotes_core::types::Reason;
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
            let (edited, due) = ctx
                .session_write_with(WriteOptions::on_fog(id), |tx, workspace, session| {
                    fog::edit(tx, workspace, session, title, id)
                })?;
            Ok(item("Retitled", &edited).with_instructions(due))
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
            let (moved, due) =
                ctx.session_write_with(WriteOptions::on_fog(id), |tx, workspace, session| {
                    fog::move_to(
                        tx,
                        workspace,
                        session,
                        id,
                        to_session,
                        entry.as_deref(),
                        &reason,
                    )
                })?;
            Ok(item("Moved", &moved).with_instructions(due))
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

fn item(verb: &str, fog: &FogItem) -> Output {
    Output::new(
        json!({"fog_item": to_value(fog)}),
        format!("{verb} {}", fog_line(fog)),
    )
}
