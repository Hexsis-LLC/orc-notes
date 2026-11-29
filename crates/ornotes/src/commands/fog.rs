//! `ornotes fog`.

use crate::cli::FogCommand;
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use crate::render::fog_line;
use ornotes_core::fog::{self, FogItem};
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
            let (edited, due) = ctx.session_write(|tx, workspace, session| {
                fog::edit(tx, workspace, session, title, id)
            })?;
            Ok(item("Retitled", &edited).with_instructions(due))
        }
        FogCommand::Promote {
            fog: id,
            workflow,
            status,
        } => {
            let (promoted, due) = ctx.session_write(|tx, workspace, session| {
                fog::promote(tx, workspace, session, id, workflow, status.as_deref())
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
        } => {
            let (moved, due) = ctx.session_write(|tx, workspace, session| {
                fog::move_to(tx, workspace, session, id, to_session, entry.as_deref())
            })?;
            Ok(item("Moved", &moved).with_instructions(due))
        }
        FogCommand::Remove { fog: id } => {
            let (removed, due) = ctx
                .session_write(|tx, workspace, session| fog::remove(tx, workspace, session, id))?;
            Ok(item("Removed", &removed).with_instructions(due))
        }
    }
}

fn item(verb: &str, fog: &FogItem) -> Output {
    Output::new(
        json!({"fog_item": to_value(fog)}),
        format!("{verb} {}", fog_line(fog)),
    )
}
