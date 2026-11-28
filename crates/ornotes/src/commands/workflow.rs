//! `ornotes workflow`.

use crate::context::Context;
use crate::output::CommandResult;

pub fn run(_command: &crate::cli::WorkflowCommand, _ctx: &mut Context) -> CommandResult {
    super::not_yet("workflow")
}
