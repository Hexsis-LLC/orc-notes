//! One module per command group.

pub mod changes;
pub mod entry;
pub mod fog;
pub mod instructions;
pub mod map;
pub mod reference;
pub mod session;
pub mod skills;
pub mod workflow;
pub mod workspace;

use crate::cli::Command;
use crate::context::Context;
use crate::output::CommandResult;

/// Runs a parsed command.
pub fn run(command: &Command, ctx: &mut Context) -> CommandResult {
    match command {
        Command::Init(args) => workspace::init(args, ctx),
        Command::Workspace(command) => workspace::run(command, ctx),
        Command::Session(command) => session::run(command, ctx),
        Command::Instructions(args) => instructions::run(args, ctx),
        Command::Workflow(command) => workflow::run(command, ctx),
        Command::Entry(command) => entry::run(command, ctx),
        Command::Fog(command) => fog::run(command, ctx),
        Command::Map(args) => map::run(args, ctx),
        Command::Changes(args) => changes::run(args, ctx),
        Command::Link(command) => reference::link(command, ctx),
        Command::Show(args) => reference::show(args, ctx),
        Command::Skills(command) => skills::run(command, ctx),
    }
}

/// The refusal for a command a later phase of this track implements.
pub(crate) fn not_yet(name: &str) -> CommandResult {
    Err(ornotes_core::Error::new(
        ornotes_core::ErrorCode::InvalidInput,
        format!("`ornotes {name}` isn't implemented yet"),
    )
    .into())
}
