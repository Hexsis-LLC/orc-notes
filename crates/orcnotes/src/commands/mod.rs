//! One module per command group.

pub mod changes;
pub mod checkpoint;
pub mod conflict;
pub mod entry;
pub mod fog;
pub mod friction;
pub mod harness;
pub mod instructions;
pub mod log;
pub mod machine;
pub mod map;
pub mod reference;
pub mod retro;
pub mod session;
pub mod skills;
pub mod sync;
pub mod update;
pub mod waiting;
pub mod workflow;
pub mod workspace;

use crate::cli::Command;
use crate::context::Context;
use crate::output::{CommandResult, Failure, Output};

/// Runs a parsed command, naming the session it acted in on its result.
pub fn run(command: &Command, ctx: &mut Context) -> CommandResult {
    let result = dispatch(command, ctx);
    let session = ctx.acting_session();
    let checkpoint = ctx.opened_checkpoint();
    match result {
        Ok(output) => Ok(Output {
            session,
            checkpoint,
            ..output
        }),
        Err(failure) => Err(Failure {
            session: session.map(String::into_boxed_str),
            ..failure
        }),
    }
}

fn dispatch(command: &Command, ctx: &mut Context) -> CommandResult {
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
        Command::Waiting => waiting::run(ctx),
        Command::Log(args) => log::run(args, ctx),
        Command::Friction(command) => friction::run(command, ctx),
        Command::Retro(args) => retro::run(args, ctx),
        Command::Checkpoint(command) => checkpoint::run(command, ctx),
        Command::Link(command) => reference::link(command, ctx),
        Command::Show(args) => reference::show(args, ctx),
        Command::Skills(command) => skills::run(command, ctx),
        Command::Update(args) => update::run(args),
        Command::Sync(crate::cli::SyncCommand::Show { id }) => conflict::show(id.as_deref(), ctx),
        Command::Sync(crate::cli::SyncCommand::Settle {
            id, redo, reason, ..
        }) => conflict::settle(id, *redo, reason, ctx),
        Command::Sync(command) => sync::run(command, ctx.json),
        Command::Machine(command) => machine::run(command, ctx),
        Command::Harness(command) => harness::run(command, ctx),
    }
}
