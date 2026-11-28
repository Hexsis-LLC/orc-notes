//! `ornotes map`.

use crate::context::Context;
use crate::output::CommandResult;

pub fn run(_args: &crate::cli::MapArgs, _ctx: &mut Context) -> CommandResult {
    super::not_yet("map")
}
