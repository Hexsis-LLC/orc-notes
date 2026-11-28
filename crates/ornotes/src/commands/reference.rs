//! `ornotes link` and `ornotes show`.

use crate::cli::{LinkCommand, ShowArgs};
use crate::context::Context;
use crate::output::CommandResult;

pub fn link(_command: &LinkCommand, _ctx: &mut Context) -> CommandResult {
    super::not_yet("link")
}

pub fn show(_args: &ShowArgs, _ctx: &mut Context) -> CommandResult {
    super::not_yet("show")
}
