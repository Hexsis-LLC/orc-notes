//! `ornotes fog`.

use crate::context::Context;
use crate::output::CommandResult;

pub fn run(_command: &crate::cli::FogCommand, _ctx: &mut Context) -> CommandResult {
    super::not_yet("fog")
}
