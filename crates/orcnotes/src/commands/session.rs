//! `orcnotes session`.

use crate::cli::SessionCommand;
use crate::commands::instructions::pending_lines;
use crate::context::Context;
use crate::output::{CommandResult, Failure, Output, to_value};
use crate::render::{
    EntryState, describe_changes, entry_with_next_step, fog_line, log_line, section,
    session_event_line, session_line,
};
use orcnotes_core::clock;
use orcnotes_core::detect::Locator;
use orcnotes_core::harness_session;
use orcnotes_core::instruction::{self, Moment};
use orcnotes_core::session::{self, Session, SessionState};
use orcnotes_core::session_work::{self, Resumption, SessionView};
use orcnotes_core::staleness;
use orcnotes_core::types::Reason;
use orcnotes_core::{Error, ErrorCode};
use serde_json::json;

pub fn run(command: &SessionCommand, ctx: &mut Context) -> CommandResult {
    match command {
        SessionCommand::Start { name, harness } => {
            let binding = binding(ctx);
            let (started, due) = ctx.write(|tx, workspace| {
                let started = session::start(tx, workspace, name, harness)?;
                if let Some(id) = &binding {
                    harness_session::bind(tx, &started.harness, id, started.id)?;
                }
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
            let binding = binding(ctx);
            let (resumption, due) = ctx.session_command(name, |tx, workspace| {
                let resumption = session_work::resume(tx, workspace, name, harness.as_deref())?;
                if let Some(id) = &binding {
                    let session = &resumption.view.summary.session;
                    harness_session::bind(tx, &session.harness, id, session.id)?;
                }
                let due = instruction::due(
                    tx,
                    workspace,
                    &resumption.view.summary.session.harness,
                    Moment::Start,
                )?;
                Ok((resumption, due))
            })?;
            Ok(
                Output::new(to_value(&resumption), resumption_text(&resumption))
                    .with_instructions(due),
            )
        }
        SessionCommand::Show { name } => {
            let view = ctx.read(|tx, workspace| session_work::show(tx, workspace, name))?;
            let text = std::iter::once(session_line(&view.summary.session))
                .chain(std::iter::once(context_check_line(&view)))
                .chain(view_sections(&view))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Output::new(to_value(&view), text))
        }
        SessionCommand::List { all } => {
            let sessions = ctx
                .read(|tx, workspace| staleness::list_sessions(tx, workspace, *all))
                .map_err(|error| no_workspace_yet(error, ctx))?;
            let text = if sessions.is_empty() {
                "No sessions; start one with `orcnotes session start <name> --harness <harness>`."
                    .to_owned()
            } else {
                sessions
                    .iter()
                    .map(|listed| {
                        let line = session_line(&listed.session);
                        if listed.stale {
                            format!("{line}  stale")
                        } else {
                            line
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Ok(Output::new(json!({"sessions": to_value(&sessions)}), text))
        }
        SessionCommand::Close { name } => close(name, ctx),
        SessionCommand::Context {
            harness,
            pre_compact,
        } => crate::commands::session_context::run(harness, *pre_compact, ctx),
        SessionCommand::Reopen { name, reason } => {
            let reason = Reason::new(reason, "reason")?;
            let (reopened, due) = ctx.session_command(name, |tx, workspace| {
                let reopened = session::reopen(tx, workspace, name, &reason)?;
                let due = instruction::due(tx, workspace, &reopened.harness, Moment::Start)?;
                Ok((reopened, due))
            })?;
            Ok(simple(
                &reopened,
                format!("Reopened the session {}.", reopened.name),
            )
            .with_instructions(due))
        }
        SessionCommand::Delete { name, reason } => {
            let reason = Reason::new(reason, "reason")?;
            let deleted = ctx.session_command(name, |tx, workspace| {
                session::delete(tx, workspace, name, &reason)
            })?;
            Ok(simple(
                &deleted,
                format!(
                    "Deleted the session {}; `orcnotes session restore {} --reason <text>` brings it back.",
                    deleted.name, deleted.name
                ),
            ))
        }
        SessionCommand::Keep { name, reason } => {
            let reason = Reason::new(reason, "reason")?;
            let kept = ctx.session_command(name, |tx, workspace| {
                session::keep(tx, workspace, name, &reason)
            })?;
            Ok(simple(
                &kept,
                format!(
                    "Kept the session {}: it is no longer stale, and its idle clock restarts now.",
                    kept.name
                ),
            ))
        }
        SessionCommand::Restore {
            name,
            deleted_at,
            reason,
        } => {
            let reason = Reason::new(reason, "reason")?;
            let restored = ctx.write(|tx, workspace| {
                session::restore(tx, workspace, name, deleted_at.as_deref(), &reason)
            })?;
            ctx.act_in(&restored.name);
            Ok(simple(
                &restored,
                format!("Restored the session {} (closed).", restored.name),
            ))
        }
    }
}

/// Restates a missing workspace for `session list`, the first command an
/// agent runs: there's nothing to resume yet, and `orcnotes init` creates the
/// workspace. It names the repository root Orc Notes resolved, and the error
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
            "the repository at {} has no Orc Notes workspace yet, so there are no sessions to resume; run `orcnotes init` to create it, then `orcnotes session start <name> --harness <harness>`",
            root.display()
        ),
        ..error
    }
}

fn simple(session: &Session, text: String) -> Output {
    Output::new(json!({"session": to_value(session)}), text)
}

/// Closes a session. Every refused attempt prints the close instructions it
/// has yet to acknowledge; a close that succeeds prints none. A refusal over
/// those close instructions commits them as pending before it is reported,
/// and every other refusal rolls back (`session_work::close`). Only a
/// pending close instruction can be acknowledged, so a refusal that leaves
/// any printed one unstored says to close again first instead of how to
/// acknowledge them (spec FR-016, FR-017).
fn close(name: &str, ctx: &mut Context) -> CommandResult {
    let mut due = Vec::new();
    let mut all_stored = true;
    let attempt = ctx.session_command(name, |tx, workspace| {
        let found = session::find(tx, workspace, name)?;
        if found.state == SessionState::Open {
            due = instruction::close_due(tx, workspace, &found)?;
            let stored: Vec<i64> = instruction::pending(tx, &found)?
                .into_iter()
                .filter(|pending| pending.moment == Moment::Close.as_str())
                .map(|pending| pending.instruction.row_id)
                .collect();
            all_stored = due
                .iter()
                .all(|instruction| stored.contains(&instruction.row_id));
        }
        session_work::close(tx, workspace, name)
    });
    let (error, stored) = match attempt {
        Ok(session_work::CloseAttempt::Closed(closed)) => {
            return Ok(simple(
                &closed,
                format!("Closed the session {}.", closed.name),
            ));
        }
        Ok(session_work::CloseAttempt::Refused(error)) => (error, true),
        Err(error) => (error, all_stored),
    };
    Err(Failure {
        error,
        instructions: due,
        unstored_close: !stored,
        session: None,
    })
}

/// The harness conversation `ORCNOTES_HARNESS_SESSION` names, which `session
/// start` and `resume` bind to their session; a replay never binds
/// (retro-findings FR-093).
fn binding(ctx: &Context) -> Option<String> {
    if ctx.is_replaying() {
        return None;
    }
    harness_session::from_env()
}

fn resumption_text(resumption: &Resumption) -> String {
    let session = &resumption.view.summary.session;
    let mut lines = vec![format!(
        "Resumed the session {} in {}.",
        session.name, session.harness
    )];
    if let Some(change) = &resumption.harness_changed {
        lines.push(format!(
            "Harness changed from {} to {}.",
            change.from, change.to
        ));
    }
    lines.push(context_check_line(&resumption.view));
    // A harness whose instruction file is linked has its block off
    // (retro-findings FR-117).
    lines.extend(crate::blocks::linked_lines());
    lines.extend(view_sections(&resumption.view));
    lines.join("\n")
}

/// When the session's context check comes due next, such as `Context check:
/// after 40 writes or at 2026-12-02 15:20 UTC` (retro-findings FR-076).
pub(crate) fn context_check_line(view: &SessionView) -> String {
    let check = &view.context_check;
    if check.is_due() {
        return format!(
            "Context check: due; run `orcnotes session resume {}` before the next write.",
            view.summary.session.name
        );
    }
    let left = check.writes_left();
    let at = match (check.due_at.get(..10), check.due_at.get(11..16)) {
        (Some(date), Some(time)) => format!("{date} {time} UTC"),
        _ => check.due_at.clone(),
    };
    format!(
        "Context check: after {left} {} or at {at}.",
        if left == 1 { "write" } else { "writes" }
    )
}

/// Where a session stands, section by section, as `session resume` and
/// `session show` print it (spec FR-051).
pub(crate) fn view_sections(view: &SessionView) -> Vec<String> {
    let summary = &view.summary;
    let recent = summary.recent.iter().map(|version| {
        format!(
            "{} v{}  {}  {}  ({} by {})",
            version.entry,
            version.version,
            version.title,
            describe_changes(
                &version.changed,
                &EntryState::from(&version.snapshot).at(&version.written_at),
            )
            .join("; "),
            clock::age(&version.written_at),
            version.session
        )
    });
    vec![
        section(
            "Unfinished entries",
            summary
                .unfinished
                .iter()
                .map(|entry| entry_with_next_step(entry, 4)),
        ),
        section(
            "Waiting on the human",
            summary
                .waiting_on_human
                .iter()
                .map(|entry| entry_with_next_step(entry, 4)),
        ),
        section("Fog", summary.fog.iter().map(fog_line)),
        section("Recent log", summary.log_lines.iter().map(log_line)),
        section("Recent versions", recent),
        section("Session events", view.events.iter().map(session_event_line)),
        section(
            "Pending instructions",
            pending_lines(&view.pending_instructions)
                .into_iter()
                .map(|line| line[2..].to_owned()),
        ),
        open_checkpoint_section(summary.checkpoint.as_ref()),
        pending_friction_section(&summary.pending_friction),
    ]
}

/// The session's open checkpoint with its pending items and the command
/// that settles each (spec FR-038).
pub fn open_checkpoint_section(open: Option<&orcnotes_core::checkpoint::Checkpoint>) -> String {
    let Some(open) = open else {
        return section("Open checkpoint", std::iter::empty());
    };
    section(
        &format!("Open checkpoint {}", open.id),
        open.pending()
            .flat_map(|item| crate::commands::checkpoint::item_lines(item, &open.session))
            .map(|line| line.strip_prefix("- ").map(str::to_owned).unwrap_or(line)),
    )
}

/// The friction keys pending in the session with the command each policy
/// allows (spec FR-038).
pub fn pending_friction_section(pending: &[orcnotes_core::friction::FrictionDue]) -> String {
    section(
        "Pending friction",
        pending.iter().flat_map(|due| {
            [
                crate::output::friction_due_line(due)[2..].to_owned(),
                format!("    settle it with `{}`", due.settle),
            ]
        }),
    )
}
