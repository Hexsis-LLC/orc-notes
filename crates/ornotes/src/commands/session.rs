//! `ornotes session`.

use crate::cli::SessionCommand;
use crate::context::Context;
use crate::output::{CommandResult, Failure, Output, to_value};
use crate::render::{
    EntryState, describe_changes, entry_line, fog_line, log_line, section, session_line,
};
use ornotes_core::clock;
use ornotes_core::detect::Locator;
use ornotes_core::instruction::{self, Moment};
use ornotes_core::session::{self, Session};
use ornotes_core::session_work::{self, SessionSummary};
use ornotes_core::{Error, ErrorCode};
use serde_json::json;

pub fn run(command: &SessionCommand, ctx: &mut Context) -> CommandResult {
    match command {
        SessionCommand::Start { name, harness } => {
            let (started, due) = ctx.write(|tx, workspace| {
                let started = session::start(tx, workspace, name, harness)?;
                let due = instruction::due(tx, workspace, &started.harness, Moment::Start)?;
                Ok((started, due))
            })?;
            ctx.act_in(&started.name);
            let text = format!(
                "Started the session {} in {}.\nPass --session {} on every write.",
                started.name, started.harness, started.name
            );
            Ok(Output::new(json!({"session": to_value(&started)}), text).with_instructions(due))
        }
        SessionCommand::Resume { name, harness } => {
            let (summary, due) = ctx.session_command(name, |tx, workspace| {
                let resumed = session::resume(tx, workspace, name, harness.as_deref())?;
                let summary = session_work::summary(tx, workspace, &resumed)?;
                let due = instruction::due(tx, workspace, &resumed.harness, Moment::Start)?;
                Ok((summary, due))
            })?;
            Ok(Output::new(to_value(&summary), summary_text(&summary)).with_instructions(due))
        }
        SessionCommand::List { all } => {
            let sessions = ctx
                .read(|tx, workspace| session::list(tx, workspace, *all))
                .map_err(|error| no_workspace_yet(error, ctx))?;
            let text = if sessions.is_empty() {
                "No sessions; start one with `ornotes session start <name> --harness <harness>`."
                    .to_owned()
            } else {
                sessions
                    .iter()
                    .map(session_line)
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Ok(Output::new(json!({"sessions": to_value(&sessions)}), text))
        }
        SessionCommand::Close { name } => close(name, ctx),
        SessionCommand::Reopen { name } => {
            let reopened =
                ctx.session_command(name, |tx, workspace| session::reopen(tx, workspace, name))?;
            Ok(simple(
                &reopened,
                format!("Reopened the session {}.", reopened.name),
            ))
        }
        SessionCommand::Delete { name } => {
            let deleted =
                ctx.session_command(name, |tx, workspace| session::delete(tx, workspace, name))?;
            Ok(simple(
                &deleted,
                format!(
                    "Deleted the session {}; `ornotes session restore {}` brings it back.",
                    deleted.name, deleted.name
                ),
            ))
        }
        SessionCommand::Restore { name } => {
            let restored = ctx.write(|tx, workspace| session::restore(tx, workspace, name))?;
            ctx.act_in(&restored.name);
            Ok(simple(
                &restored,
                format!("Restored the session {} (closed).", restored.name),
            ))
        }
    }
}

/// Restates a missing workspace for `session list`, the first command an
/// agent runs: there's nothing to resume yet, and `ornotes init` creates the
/// workspace. It names the repository root OR Notes resolved, and the error
/// code stays the same.
fn no_workspace_yet(error: Error, ctx: &Context) -> Error {
    if error.code != ErrorCode::WorkspaceNotInitialised {
        return error;
    }
    let Ok(Locator::Repository(root)) = ctx.locator() else {
        return error;
    };
    Error {
        message: format!(
            "the repository at {} has no OR Notes workspace yet, so there are no sessions to resume; run `ornotes init` to create it, then `ornotes session start <name> --harness <harness>`",
            root.display()
        ),
        ..error
    }
}

fn simple(session: &Session, text: String) -> Output {
    Output::new(json!({"session": to_value(session)}), text)
}

/// Closes a session; the close instructions are due on every attempt,
/// including one the rule refuses.
fn close(name: &str, ctx: &mut Context) -> CommandResult {
    let (result, due) = ctx.session_command(name, |tx, workspace| {
        let found = session::find(tx, workspace, name)?;
        let due = instruction::due(tx, workspace, &found.harness, Moment::Close)?;
        Ok((session_work::close(tx, workspace, name), due))
    })?;
    match result {
        Ok(closed) => Ok(
            simple(&closed, format!("Closed the session {}.", closed.name)).with_instructions(due),
        ),
        Err(error) => Err(Failure {
            error,
            instructions: due,
            session: None,
        }),
    }
}

fn summary_text(summary: &SessionSummary) -> String {
    let session = &summary.session;
    let recent = summary.recent.iter().map(|version| {
        format!(
            "{} v{}  {}  {}  ({} by {})",
            version.entry,
            version.version,
            version.title,
            describe_changes(&version.changed, &EntryState::from(&version.snapshot)).join("; "),
            clock::age(&version.written_at),
            version.session
        )
    });
    [
        format!(
            "Resumed the session {} in {}.",
            session.name, session.harness
        ),
        section(
            "Unfinished entries",
            summary.unfinished.iter().map(entry_line),
        ),
        section(
            "Waiting on the human",
            summary.waiting_on_human.iter().map(entry_line),
        ),
        section("Fog", summary.fog.iter().map(fog_line)),
        section("Recent log", summary.log_lines.iter().map(log_line)),
        section("Recent versions", recent),
    ]
    .join("\n")
}
