//! `ornotes log`.

use crate::cli::{LogArgs, LogCommand};
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use crate::render::log_line;
use ornotes_core::entry;
use ornotes_core::log::{self, LogFilter};
use serde_json::json;

pub fn run(args: &LogArgs, ctx: &mut Context) -> CommandResult {
    match &args.command {
        Some(LogCommand::Add { text, entry }) => {
            let (line, due) = ctx.session_write(|tx, workspace, session| {
                log::add(tx, workspace, session, text, entry)
            })?;
            let mut text = format!(
                "Logged in {}: {}",
                line.session,
                line.text.trim_end().replace('\n', "\n    ")
            );
            if !line.entries.is_empty() {
                text.push_str(&format!("  ({})", line.entries.join(", ")));
            }
            Ok(Output::new(json!({"log_line": to_value(&line)}), text).with_instructions(due))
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
                "No log lines; write one with `ornotes log add <text>`.".to_owned()
            } else {
                lines.join("\n")
            };
            Ok(Output::new(to_value(&page), text))
        }
    }
}
