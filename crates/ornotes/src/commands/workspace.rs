//! `ornotes init` and `ornotes workspace`.

use crate::cli::{InitArgs, WorkspaceCommand};
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use ornotes_core::clock;
use ornotes_core::types::StalenessRule;
use ornotes_core::workspace::{self, InitSource, Workspace};
use serde_json::json;

pub fn init(args: &InitArgs, ctx: &mut Context) -> CommandResult {
    let locator = ctx.locator()?;
    let source = match (&args.from, args.empty) {
        (Some(from), _) => InitSource::CopyFrom(from.clone()),
        (None, true) => InitSource::Empty,
        (None, false) => InitSource::Baseline,
    };
    let created = ctx
        .store()?
        .write(|tx| workspace::init(tx, &locator, args.name.as_deref(), &source))?;
    let from = match &source {
        InitSource::Baseline => "the baseline".to_owned(),
        InitSource::Empty => "nothing".to_owned(),
        InitSource::CopyFrom(name) => format!("the workspace {name}"),
    };
    let text = format!(
        "Created the workspace {} from {from}{}.\nNext: start a session with `ornotes session start <name> --harness <harness>`.",
        created.name,
        created
            .repo_root
            .as_deref()
            .map(|root| format!(" for {root}"))
            .unwrap_or_default()
    );
    Ok(Output::new(json!({"workspace": to_value(&created)}), text))
}

pub fn run(command: &WorkspaceCommand, ctx: &mut Context) -> CommandResult {
    match command {
        WorkspaceCommand::List => {
            let workspaces = ctx.store()?.read(|tx| workspace::list(tx))?;
            let text = if workspaces.is_empty() {
                "No workspaces yet; run `ornotes init` in a repository.".to_owned()
            } else {
                workspaces.iter().map(line).collect::<Vec<_>>().join("\n")
            };
            Ok(Output::new(
                json!({"workspaces": to_value(&workspaces)}),
                text,
            ))
        }
        WorkspaceCommand::Show => {
            let found = ctx.read(|_, workspace| Ok(workspace.clone()))?;
            Ok(Output::new(
                json!({"workspace": to_value(&found)}),
                line(&found),
            ))
        }
        WorkspaceCommand::Set {
            idle_after,
            clear_idle_after: _,
        } => {
            let rule = idle_after
                .as_deref()
                .map(|text| StalenessRule::parse(text, "--idle-after"))
                .transpose()?;
            let (changed, due) = ctx
                .session_write(|tx, workspace, _| workspace::set_idle_after(tx, workspace, rule))?;
            let text = match changed.idle_after {
                Some(rule) => format!(
                    "Set the idle-after rule of {} to {rule}: an open session idle longer than that is stale.",
                    changed.name
                ),
                None => format!("Cleared the idle-after rule of {}.", changed.name),
            };
            Ok(Output::new(json!({"workspace": to_value(&changed)}), text).with_instructions(due))
        }
    }
}

fn line(workspace: &Workspace) -> String {
    format!(
        "{}  {}  last activity {}  {}",
        workspace.name,
        workspace.repo_root.as_deref().unwrap_or("(no repository)"),
        workspace
            .last_activity_at
            .as_deref()
            .map_or_else(|| "never".to_owned(), clock::age),
        workspace.idle_after.map_or_else(
            || "no idle-after rule".to_owned(),
            |rule| format!("sessions idle after {rule}")
        )
    )
}
