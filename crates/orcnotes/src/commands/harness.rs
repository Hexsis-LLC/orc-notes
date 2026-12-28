//! `orcnotes harness add` and `orcnotes harness list`: register the harness
//! an agent runs in when Orc Notes doesn't know it, and list the ones it
//! accepts (ADR 0026).

use crate::cli::HarnessCommand;
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use orcnotes_core::ErrorCode;
use orcnotes_core::harness::{self, Harness};
use orcnotes_core::renamed::{code_span, flag};
use serde_json::json;

pub fn run(command: &HarnessCommand, ctx: &mut Context) -> CommandResult {
    match command {
        HarnessCommand::Add { id, name } => add(id, name, ctx),
        HarnessCommand::List => list(ctx),
    }
}

fn add(id: &str, name: &str, ctx: &mut Context) -> CommandResult {
    match ctx.store_write(|tx| harness::add(tx, id, name)) {
        Ok(added) => Ok(Output::new(
            json!({"harness": to_value(&added), "added": true}),
            format!(
                "Registered the harness {id} as {name}. Start or resume a session in it with {}.",
                code_span(&flag("harness", id))
            ),
        )),
        // A built-in ID, or one already held with this name: the write
        // rolled back, so nothing was recorded or sent (FR-006).
        Err(error) if error.code == ErrorCode::NoChange && error.repeat => {
            let held = ctx
                .read_db(|tx| harness::find(tx, id))?
                .ok_or(error.clone())?;
            Ok(Output::new(
                json!({"harness": to_value(&held), "added": false}),
                format!("{}; nothing changed.", capitalised(&error.message)),
            ))
        }
        Err(error) => Err(error.into()),
    }
}

fn list(ctx: &mut Context) -> CommandResult {
    let harnesses = ctx.read_db(harness::list)?;
    let text = harnesses.iter().map(line).collect::<Vec<_>>().join("\n");
    Ok(Output::new(
        json!({"harnesses": to_value(&harnesses)}),
        format!("Harnesses:\n{text}"),
    ))
}

fn line(harness: &Harness) -> String {
    let source = if harness.built_in {
        "built in".to_owned()
    } else {
        match &harness.machine {
            None => "registered on this machine".to_owned(),
            Some(machine) => format!("registered on {}", machine.name),
        }
    };
    format!("  {} {} ({source})", harness.id, harness.name)
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}
