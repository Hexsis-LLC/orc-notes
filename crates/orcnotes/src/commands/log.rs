//! `orcnotes log`.

use crate::cli::{FollowUpFlags, LogArgs, LogCommand};
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use crate::render::log_line;
use orcnotes_core::entry;
use orcnotes_core::log::{self, FollowUp, FollowUps, LogFilter};
use orcnotes_core::next_step::NextStep;
use orcnotes_core::{Error, ErrorCode};
use serde_json::json;

pub fn run(args: &LogArgs, ctx: &mut Context) -> CommandResult {
    match &args.command {
        Some(LogCommand::Add {
            text,
            entry,
            follow_ups,
        }) => {
            let follow_ups = follow_ups_from(follow_ups)?;
            let (logged, due) = ctx.session_write(|tx, workspace, session| {
                log::add_with_follow_ups(tx, workspace, session, text, entry, follow_ups.as_ref())
            })?;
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
            Ok(Output::new(json!({"log_line": to_value(line)}), text).with_instructions(due))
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
