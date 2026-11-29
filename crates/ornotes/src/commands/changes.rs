//! `ornotes changes`.

use crate::cli::ChangesArgs;
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use crate::render::{EntryState, describe_changes, recorded_reasons};
use ornotes_core::clock;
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
    let described = describe_changes(
        &change.changed,
        &EntryState {
            workflow: &change.workflow,
            status: &change.status,
            session: &change.session,
            deleted: change.deleted,
        },
    );
    let marker = if change.deleted && !change.changed.iter().any(|field| field == "deleted") {
        "  deleted"
    } else {
        ""
    };
    let reasons = recorded_reasons(&change.reasons)
        .map(|reasons| format!("  {reasons}"))
        .unwrap_or_default();
    format!(
        "{} v{}  [{}]  {}  {}  ({}, session {}){marker}{reasons}",
        change.id,
        change.version,
        change.status,
        change.title,
        described.join("; "),
        clock::age(&change.written_at),
        change.session,
    )
}
