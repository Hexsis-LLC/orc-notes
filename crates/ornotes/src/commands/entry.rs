//! `ornotes entry`.

use crate::context::Context;
use crate::output::CommandResult;

pub fn run(_command: &crate::cli::EntryCommand, _ctx: &mut Context) -> CommandResult {
    super::not_yet("entry")
}
