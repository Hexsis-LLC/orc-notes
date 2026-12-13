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
        }) => {
            let follow_ups = follow_ups_from(follow_ups)?;
            let next = match (next_step, next_by) {
                (Some(text), Some(by)) => Some(NextStep::new(text, by)?),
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
                    let session = ctx.acting_name().unwrap_or_else(|_| "<session>".to_owned());
                    return Err(drift::offering_same_command(
                        refused,
                        &same_with_next_step(text, one, args, &session),
                    )
                    .into());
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

/// The refused `log add` of `text` naming `entry` again, with `--next-step
/// <new step> --next-by <owner>` added, as `ENTRY_DRIFTING`'s first way
/// (agent-friction FR-008). The follow-up flags it was given are left out:
/// they're the agent's to give again.
fn same_with_next_step(text: &str, entry: &str, args: &LogArgs, session: &str) -> String {
    let follow_ups = match &args.command {
        Some(LogCommand::Add { follow_ups, .. }) if !follow_ups.follow_up.is_empty() => {
            " <the same --follow-up flags>"
        }
        _ => "",
    };
    format!(
        "orcnotes log add {} --entry {entry}{follow_ups} --next-step <new step> --next-by <owner> --session {session}",
        shell_quote(text)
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
