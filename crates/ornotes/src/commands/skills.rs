//! `ornotes skills`.

use crate::context::Context;
use crate::output::CommandResult;

pub fn run(_command: &crate::cli::SkillsCommand, _ctx: &mut Context) -> CommandResult {
    super::not_yet("skills")
}
