//! `ornotes changes`.

use crate::cli::ChangesArgs;
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use ornotes_core::entry::{self, Change};
use serde_json::json;

pub fn run(args: &ChangesArgs, ctx: &mut Context) -> CommandResult {
    let since = entry::parse_since(&args.since)?;
    let session = ctx.session_flag.clone();
    let changes =
        ctx.read(|tx, workspace| entry::changes_since(tx, workspace, &since, session.as_deref()))?;
    let text = if changes.is_empty() {
        format!("Nothing changed since {}.", args.since)
    } else {
        changes.iter().map(line).collect::<Vec<_>>().join("\n")
    };
    Ok(Output::new(
        json!({"since": args.since, "changes": to_value(&changes)}),
        text,
    ))
}

fn line(change: &Change) -> String {
    format!(
        "{} v{}  [{}]  {}  changed {}  ({}, session {}){}",
        change.id,
        change.version,
        change.status,
        change.title,
        change.changed.join(", "),
        change.written_at,
        change.session,
        if change.deleted { "  deleted" } else { "" }
    )
}
