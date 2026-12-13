//! `orcnotes log`.

use crate::cli::{FollowUpFlags, LogArgs, LogCommand};
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use crate::render::log_line;
use orcnotes_core::drift;
use orcnotes_core::entry;
use orcnotes_core::log::{self, FollowUp, FollowUps, LogFilter};
use orcnotes_core::next_step::NextStep;
use orcnotes_core::renamed::shell_quote;
use orcnotes_core::session_work::WriteOptions;
use orcnotes_core::{Error, ErrorCode};
use serde_json::json;

pub fn run(args: &LogArgs, ctx: &mut Context) -> CommandResult {
    match &args.command {
        Some(LogCommand::Add {
            text,
            entry,
            follow_ups,
            next_step,
            next_by,
            runs_on,
        }) => {
            let follow_ups = follow_ups_from(follow_ups)?;
            let next = match (next_step, next_by) {
                (Some(text), Some(by)) => {
                    Some(NextStep::new(text, by)?.runs_on(runs_on.as_deref()))
                }
                _ => None,
            };
            let options = match (&next, entry.as_slice()) {
                (Some(next), [one]) => WriteOptions::logging_next_step(one, next),
                _ => WriteOptions::default(),
            };
            let written = ctx.session_write_with(options, |tx, workspace, session| {
                log::add_giving_next_step(
                    tx,
                    workspace,
                    session,
                    text,
                    entry,
                    follow_ups.as_ref(),
                    next.as_ref(),
                )
            });
            let (logged, due) = match (written, entry.as_slice(), &next) {
                (Err(refused), [one], None) => {
                    return Err(offer_same_command(ctx, refused, text, one, args).into());
                }
                (written, _, _) => written?,
            };
            let line = &logged.line;
            let mut text = format!(
                "Logged in {}: {}",
                line.session,
                line.text.trim_end().replace('\n', "\n    ")
            );
            if !line.entries.is_empty() {
                text.push_str(&format!("  ({})", line.entries.join(", ")));
            }
            for created in &logged.follow_ups {
                text.push_str(&format!(
                    "\nAdded follow-up {}  [{}/{}]  {} (version {}).",
                    created.id, created.workflow, created.status, created.title, created.version
                ));
            }
            let mut data = json!({"log_line": to_value(line)});
            if let Some(changed) = &logged.next {
                text.push_str(&format!(
                    "\nChanged the next step of {}  [{}/{}]  {} (version {}).",
                    changed.id, changed.workflow, changed.status, changed.title, changed.version
                ));
                data["next"] = to_value(changed);
            }
            Ok(Output::new(data, text).with_instructions(due))
        }
        None => {
            let filter = LogFilter {
                session: ctx.session_flag.clone(),
                since: args.since.as_deref().map(entry::parse_since).transpose()?,
                limit: args.limit.map(|limit| limit as usize),
            };
            let page = ctx.read(|tx, workspace| log::list(tx, workspace, &filter))?;
            let mut lines: Vec<String> = Vec::new();
            if page.omitted > 0 {
                let noun = if page.omitted == 1 { "line" } else { "lines" };
                lines.push(format!(
                    "({} earlier {noun} left out; pass --limit to see more)",
                    page.omitted
                ));
            }
            lines.extend(page.log_lines.iter().map(log_line));
            let text = if page.log_lines.is_empty() {
                "No log lines; write one with `orcnotes log add <text>`.".to_owned()
            } else {
                lines.join("\n")
            };
            Ok(Output::new(to_value(&page), text))
        }
    }
}

/// `refused`, a refusal of a `log add` naming one entry, with the same
/// command giving that entry a new next step as `ENTRY_DRIFTING`'s first
/// way (agent-friction FR-008), when the entry is in the acting session, so
/// that command can give it one; otherwise as it is (review of #222, L1).
fn offer_same_command(
    ctx: &mut Context,
    refused: Error,
    text: &str,
    one: &str,
    args: &LogArgs,
) -> Error {
    if refused.code != ErrorCode::EntryDrifting {
        return refused;
    }
    let Ok(session) = ctx.acting_name() else {
        return refused;
    };
    let Ok(found) = ctx.read(|tx, workspace| entry::get_live(tx, workspace, one)) else {
        return refused;
    };
    if found.session != session {
        return refused;
    }
    let command = same_with_next_step(text, one, found.runs_on.as_deref(), args, &session);
    drift::offering_same_command(refused, &command)
}

/// The refused `log add` of `text` naming `entry` again, with `--next-step
/// <new step> --next-by <owner>` added, and the entry's `--runs-on` when its
/// next step runs on a machine, so the new step keeps it (review of #222,
/// M1). The follow-up flags it was given are left out: they're the agent's
/// to give again.
fn same_with_next_step(
    text: &str,
    entry: &str,
    runs_on: Option<&str>,
    args: &LogArgs,
    session: &str,
) -> String {
    let follow_ups = match &args.command {
        Some(LogCommand::Add { follow_ups, .. }) if !follow_ups.follow_up.is_empty() => {
            " <the same --follow-up flags>"
        }
        _ => "",
    };
    format!(
        "orcnotes log add {} --entry {entry}{follow_ups} --next-step <new step> --next-by <owner>{runs_on} --session {session}",
        shell_quote(text),
        runs_on = runs_on
            .map(|machine| format!(" --runs-on {}", shell_word(machine)))
            .unwrap_or_default()
    )
}

/// The follow-ups the flags give, or `None` when there are none. Clap
/// requires the workflow and status with any `--follow-up`, and `main`
/// refuses counts that differ before this runs.
pub fn follow_ups_from(flags: &FollowUpFlags) -> Result<Option<FollowUps>, Error> {
    let (Some(workflow), Some(status)) = (&flags.follow_up_workflow, &flags.follow_up_status)
    else {
        return Ok(None);
    };
    if let Some(mismatch) = flags.count_mismatch() {
        return Err(Error::new(ErrorCode::Usage, mismatch));
    }
    let items = flags
        .follow_up
        .iter()
        .zip(&flags.follow_up_next)
        .zip(&flags.follow_up_by)
        .enumerate()
        .map(|(index, ((title, next), by))| {
            Ok(FollowUp {
                title: title.clone(),
                next_step: NextStep::new(next, by)?
                    .runs_on(flags.follow_up_runs_on.get(index).map(String::as_str)),
            })
        })
        .collect::<Result<_, Error>>()?;
    Ok(Some(FollowUps {
        workflow: workflow.clone(),
        status: status.clone(),
        items,
    }))
}

/// `word` as one shell word: as it is when it needs no quoting, as a machine
/// name usually doesn't, or quoted.
fn shell_word(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if plain {
        word.to_owned()
    } else {
        shell_quote(word)
    }
}
