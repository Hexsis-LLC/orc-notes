//! `ornotes changes`.

use crate::context::Context;
use crate::output::CommandResult;

pub fn run(_args: &crate::cli::ChangesArgs, _ctx: &mut Context) -> CommandResult {
    super::not_yet("changes")
}
