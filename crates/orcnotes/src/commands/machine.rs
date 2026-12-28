//! `orcnotes machine add`: name a machine that never connects to the sync
//! service, so an entry's next step can run on it (sync-service FR-014).

use crate::cli::MachineCommand;
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use orcnotes_core::machine;
use orcnotes_core::renamed::{code_span, flag};
use orcnotes_core::types::Reason;
use serde_json::json;

pub fn run(command: &MachineCommand, ctx: &mut Context) -> CommandResult {
    match command {
        MachineCommand::Add { name, reason } => {
            let reason = Reason::new(reason, "reason")?;
            let added = ctx.store_write(|tx| machine::add_named(tx, name, &reason))?;
            Ok(Output::new(
                json!({"machine": to_value(&added)}),
                format!(
                    "Added the machine {}, which never connects. Give a next step to it with {}.",
                    added.name,
                    code_span(&flag("runs-on", &added.name))
                ),
            ))
        }
    }
}
