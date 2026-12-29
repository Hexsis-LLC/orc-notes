//! `orcnotes log`.

use crate::cli::{FollowUpFlags, LogArgs, LogCommand};
use crate::context::Context;
use crate::joined;
use crate::output::{self, CommandResult, Output, to_value};
use crate::render::{lines_removed, log_line};
use orcnotes_core::drift;
use orcnotes_core::entry;
use orcnotes_core::log::{self, FollowUp, FollowUps, Line, LogFilter};
use orcnotes_core::next_step::NextStep;
use orcnotes_core::renamed::{Arg, advised_span, command, flag};
use orcnotes_core::session_work::WriteOptions;
use orcnotes_core::{Error, ErrorCode, removal};
use serde_json::{Value, json};

pub fn run(args: &LogArgs, ctx: &mut Context) -> CommandResult {
    match &args.command {
        Some(LogCommand::Add {
            text,
            entry,
            follow_ups,
            next_step,
            next_by,
            runs_on,
            no_promise,
        }) => {
            let follow_ups = follow_ups_from(follow_ups)?;
            let next = match (next_step, next_by) {
                (Some(text), Some(by)) => {
                    Some(NextStep::new(text, by)?.runs_on(runs_on.as_deref()))
                }
                _ => None,
            };
            let line = Line {
                text,
                entries: entry,
                follow_ups: follow_ups.as_ref(),
                next: next.as_ref(),
                no_promise: *no_promise,
            };
            let written = ctx
                .session_write_with(WriteOptions::logging(&line), |tx, workspace, session| {
                    log::add_line(tx, workspace, session, &line)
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
            if line.no_promise {
                text.push_str(&format!("  {}", crate::render::NO_PROMISE));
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
            let limit = args.limit.map(|limit| limit as usize);
            let since = args.since.as_deref().map(entry::parse_since).transpose()?;
            let since = since_everywhere(ctx, since)?;
            let filter = LogFilter {
                session: ctx.session_flag.clone(),
                since,
                limit,
            };
            let joined = ctx.each_part(|tx, workspace| log::list(tx, workspace, &filter))?;
            // One log, oldest first, whichever machine wrote each line.
            let mut rows: Vec<(String, String, Value)> = Vec::new();
            let mut omitted = 0;
            let mut removed_up_to = None;
            for read in &joined.reads {
                omitted += read.value.omitted;
                removed_up_to = removed_up_to.max(read.value.removed_up_to.clone());
                let values = joined::marked(
                    read.part.as_ref(),
                    to_value(&read.value.log_lines),
                    |item| joined::session_in(item, "session"),
                );
                for (line, value) in read.value.log_lines.iter().zip(values) {
                    let mut named = line.clone();
                    if let Some(part) = read.other() {
                        let machine = part.machine_name();
                        named.session = format!("{} on {machine}", line.session);
                        for id in named.entries.iter_mut().chain(&mut named.follow_ups) {
                            *id = format!("{machine}'s {id}");
                        }
                    }
                    rows.push((line.written_at.clone(), log_line(&named), value));
                }
            }
            if joined.group.is_some() {
                rows.sort_by(|a, b| a.0.cmp(&b.0));
                let over = rows
                    .len()
                    .saturating_sub(limit.unwrap_or(log::DEFAULT_LIMIT));
                rows.drain(..over);
                omitted += over;
            }
            // The same point in every part.
            let from = joined
                .reads
                .first()
                .and_then(|read| read.value.since.as_deref());
            let removed_before = removal::reached(
                removed_up_to,
                (omitted == 0).then(|| from.unwrap_or_default()),
                rows.iter()
                    .map(|(written_at, ..)| written_at.as_str())
                    .min(),
            );
            let mut lines: Vec<String> = Vec::new();
            if omitted > 0 {
                let noun = if omitted == 1 { "line" } else { "lines" };
                lines.push(format!(
                    "({omitted} earlier {noun} left out; pass --limit to see more)"
                ));
            }
            lines.extend(removed_before.as_deref().map(lines_removed));
            let (rendered, log_lines): (Vec<String>, Vec<Value>) = rows
                .into_iter()
                .map(|(_, line, value)| (line, value))
                .unzip();
            lines.extend(rendered);
            if log_lines.is_empty() {
                lines.push(output::none_yet(
                    "No log lines",
                    &format!(
                        "write one with {}",
                        advised_span("orcnotes log add <text>", &[])
                    ),
                    ctx.reading().is_some(),
                ));
            }
            let mut text = lines.join("\n");
            let mut data = json!({"log_lines": log_lines, "omitted": omitted});
            if let Some(before) = removed_before {
                data["removed_before"] = json!(before);
            }
            joined.describe(&mut data, &mut text);
            Ok(Output::new(data, text))
        }
    }
}

/// `since` as every part of a linked workspace reads it: the time a version
/// of this machine's own entry was written, for `e12@3`.
pub fn since_everywhere(
    ctx: &mut Context,
    since: Option<entry::Since>,
) -> Result<Option<entry::Since>, Error> {
    match since {
        Some(since @ entry::Since::Version { .. }) if ctx.joined()?.is_some() => {
            let time = ctx.read(|tx, workspace| entry::since_time(tx, workspace, &since))?;
            Ok(Some(entry::Since::Time(time)))
        }
        since => Ok(since),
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
/// M1), and `--no-promise` when it was given, so the line keeps its
/// declaration (agent-friction FR-018). The follow-up flags it was given are
/// left out: they're the agent's to give again.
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
        Some(LogCommand::Add {
            no_promise: true, ..
        }) => " --no-promise",
        _ => "",
    };
    let runs_on = runs_on
        .map(|machine| format!(" {}", flag("runs-on", machine)))
        .unwrap_or_default();
    command(
        "orcnotes log add",
        &[Arg::Text(text)],
        &format!(
            " {}{follow_ups} --next-step <new step> --next-by <owner>{runs_on} {}",
            flag("entry", entry),
            flag("session", session)
        ),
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
