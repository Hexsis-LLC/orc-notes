//! `orcnotes session`.

use crate::cli::SessionCommand;
use crate::commands::instructions::pending_lines;
use crate::context::Context;
use crate::joined;
use crate::output::{self, CommandResult, Failure, Output, to_value};
use crate::render::{
    EntryState, describe_changes, entry_with_next_step, fog_line, lines_removed, log_line, section,
    session_event_line, session_line,
};
use orcnotes_core::clock;
use orcnotes_core::context_check::{self, SessionCheck};
use orcnotes_core::detect::Locator;
use orcnotes_core::instruction::{self, Moment};
use orcnotes_core::reference::Target;
use orcnotes_core::renamed::{advised_span, code_span, flag};
use orcnotes_core::session::{self, CheckAnswer, Session, SessionState};
use orcnotes_core::session_work::{self, Resumption, SessionView};
use orcnotes_core::staleness;
use orcnotes_core::types::{Reason, UserSaid};
use orcnotes_core::{Error, ErrorCode};
use serde_json::{Value, json};

pub fn run(command: &SessionCommand, ctx: &mut Context) -> CommandResult {
    match command {
        SessionCommand::Start { name, harness } => {
            let folder = ctx.named_folder()?;
            let (started, due) = ctx.write(|tx, workspace| {
                let started = session::start(tx, workspace, name, harness)?;
                if let Some(folder) = &folder {
                    orcnotes_core::workspace::record_folder(tx, workspace, folder)?;
                }
                let due = instruction::due(tx, workspace, &started.harness, Moment::Start)?;
                Ok((started, due))
            })?;
            ctx.act_in(&started.name);
            let text = format!(
                "Started the session {} in {}.\nPass {} on every write.",
                started.name,
                started.harness,
                flag("session", &started.name)
            );
            Ok(Output::new(json!({"session": to_value(&started)}), text).with_instructions(due))
        }
        SessionCommand::Resume { name, harness } => {
            let folder = ctx.named_folder()?;
            let (resumption, due) = ctx.session_command(name, |tx, workspace| {
                let resumption = session_work::resume(tx, workspace, name, harness.as_deref())?;
                if let Some(folder) = &folder {
                    orcnotes_core::workspace::record_folder(tx, workspace, folder)?;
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
            let mut joined = ctx
                .each_part(|tx, workspace| staleness::list_sessions(tx, workspace, *all))
                .map_err(|error| no_workspace_yet(error, ctx))?;
            // Another machine's part is read from its copy.
            let copy = ctx.reading().is_some();
            for read in &mut joined.reads {
                if copy || read.other().is_some() {
                    read.value
                        .iter_mut()
                        .for_each(staleness::ListedSession::read_from_copy);
                }
            }
            let mut rows: Vec<(String, String, Value)> = Vec::new();
            for read in &joined.reads {
                let values = joined::marked(read.part.as_ref(), to_value(&read.value), |item| {
                    joined::session_in(item, "name")
                });
                for (listed, value) in read.value.iter().zip(values) {
                    let mut named = listed.session.clone();
                    if let Some(part) = read.other() {
                        named.name = part.reference(Target::Session(named.name));
                        named.machine = named.machine.or_else(|| part.machine_ref());
                    }
                    let mut line = session_line(&named);
                    if listed.stale {
                        line.push_str("  stale");
                    }
                    if let Some(reason) = &listed.kept {
                        line.push_str(&format!("  kept: {}", reason.replace('\n', " ")));
                    }
                    rows.push((listed.session.last_activity_at.clone(), line, value));
                }
            }
            if joined.group.is_some() {
                rows.sort_by(|a, b| b.0.cmp(&a.0));
            }
            let (lines, sessions): (Vec<String>, Vec<Value>) = rows
                .into_iter()
                .map(|(_, line, value)| (line, value))
                .unzip();
            let mut text = if sessions.is_empty() {
                output::none_yet(
                    "No sessions",
                    &format!(
                        "start one with {}",
                        advised_span("orcnotes session start <name> --harness <harness>", &[])
                    ),
                    copy,
                )
            } else {
                lines.join("\n")
            };
            let mut data = json!({"sessions": sessions});
            joined.describe(&mut data, &mut text);
            Ok(Output::new(data, text))
        }
        SessionCommand::Close { name } => close(name, ctx),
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
        SessionCommand::Delete {
            name,
            reason,
            user_said,
        } => {
            let reason = Reason::new(reason, "reason")?;
            let words = user_said.as_deref().map(UserSaid::new).transpose()?;
            let deleted = ctx.session_command(name, |tx, workspace| {
                session::delete(tx, workspace, name, &reason, words.as_ref())
            })?;
            Ok(simple(
                &deleted,
                format!(
                    "Deleted the session {}; {} brings it back.",
                    deleted.name,
                    advised_span(
                        "orcnotes session restore {} --reason <text>",
                        &[&deleted.name]
                    )
                ),
            ))
        }
        SessionCommand::Keep { names, reason } => {
            let reason = Reason::new(reason, "reason")?;
            let kept = ctx.keep_sessions(names, &reason)?;
            let text = kept.iter().map(kept_line).collect::<Vec<_>>().join("\n");
            Ok(match kept.as_slice() {
                [one] => simple(one, text),
                _ => Output::new(json!({"sessions": to_value(&kept)}), text),
            })
        }
        SessionCommand::Check {
            have_all,
            last_words,
            missing,
            reload,
        } => check(*have_all, last_words, missing, *reload, ctx),
        SessionCommand::Restore {
            name,
            deleted_at,
            reason,
        } => {
            let reason = Reason::new(reason, "reason")?;
            let restored = ctx.session_command(name, |tx, workspace| {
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
            "the repository at {} has no Orc Notes workspace yet, so there are no sessions to resume; run `orcnotes init` to create it, then {}",
            root.display(),
            advised_span("orcnotes session start <name> --harness <harness>", &[])
        ),
        ..error
    }
}

fn kept_line(session: &Session) -> String {
    let name = &session.name;
    match session.state {
        SessionState::Closed => {
            format!("Kept the closed session {name}: it isn't stale again unless it's reopened.")
        }
        _ => format!(
            "Kept the session {name}: it is no longer stale, and its idle clock restarts now."
        ),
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
    let refused = ctx.replayed_close_refused();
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
        session_work::close_as(tx, workspace, name, refused)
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

/// `session check`: the session's state and a cue for each instruction that
/// applies to it; with an answer, it prints the instructions asked for in
/// full and clears the context check (retro-findings FR-122 to FR-124).
fn check(
    have_all: bool,
    last_words: &[String],
    missing: &[String],
    reload: bool,
    ctx: &mut Context,
) -> CommandResult {
    let answer = if have_all {
        Some((CheckAnswer::HaveAll, last_words))
    } else if reload {
        Some((CheckAnswer::Reload, &[][..]))
    } else if !missing.is_empty() {
        Some((CheckAnswer::Missing, missing))
    } else {
        None
    };
    // A plain check writes only this machine's record that it printed
    // (FR-130), so it records no operation either way.
    // The advice to resume names the session's harness, so it runs as
    // written (session-overview-harness FR-004).
    let mut harness = String::new();
    let checked = ctx.session_check(|tx, workspace, acting| {
        harness = acting.harness.clone();
        context_check::check(tx, workspace, acting, answer)
    })?;
    let text = check_text(&checked, &harness);
    Ok(Output::new(to_value(&checked), text))
}

fn check_text(checked: &SessionCheck, harness: &str) -> String {
    let name = &checked.session;
    let mut lines = context_check::list_lines(checked);
    if checked.cleared {
        lines.push(format!(
            "Cleared the context check; it comes due again after {} writes or {} of writing. If you don't recognise the state above, run {}.",
            checked.every,
            context_check::hours_and_minutes(checked.after_secs),
            advised_span("orcnotes session resume {} --harness {}", &[&name, &harness]),
        ));
    } else {
        lines.extend(context_check::answer_lines(checked, harness));
    }
    lines.join("\n")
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
    lines.extend(view_sections(&resumption.view));
    lines.join("\n")
}

/// When the session's context check comes due next, such as `Context check:
/// after 25 writes or 1h of writing` (retro-findings FR-120, FR-121).
pub(crate) fn context_check_line(view: &SessionView) -> String {
    let check = &view.context_check;
    let name = &view.summary.session.name;
    if check.is_due() {
        return format!(
            "Context check: due; run {} before the next write.",
            advised_span("orcnotes session check --session {}", &[&name])
        );
    }
    let left = check.writes_left();
    format!(
        "Context check: after {left} {} or {} of writing.",
        if left == 1 { "write" } else { "writes" },
        orcnotes_core::context_check::hours_and_minutes(check.active_secs_left())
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
        section(
            "Deadlines",
            summary.deadlines.iter().map(|item| {
                let marker =
                    crate::render::deadline_marker(Some(&item.deadline_at), item.deadline_state)
                        .unwrap_or_default();
                format!("{}  {}  {marker}", item.entry, item.title)
            }),
        ),
        section("Fog", summary.fog.iter().map(fog_line)),
        section(
            "Recent log",
            summary
                .removed_before
                .as_deref()
                .map(lines_removed)
                .into_iter()
                .chain(summary.log_lines.iter().map(log_line)),
        ),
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
                format!("    settle it with {}", code_span(&due.settle)),
            ]
        }),
    )
}
