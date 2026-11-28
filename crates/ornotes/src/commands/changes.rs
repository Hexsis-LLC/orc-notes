//! `ornotes changes`.

use crate::cli::ChangesArgs;
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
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
    let described = describe(change);
    let marker = if change.deleted && !change.changed.iter().any(|field| field == "deleted") {
        "  deleted"
    } else {
        ""
    };
    format!(
        "{} v{}  [{}]  {}  {}  ({}, session {}){marker}",
        change.id,
        change.version,
        change.status,
        change.title,
        described.join("; "),
        clock::age(&change.written_at),
        change.session,
    )
}

/// Each change in plain words, in the order the fields first changed. A
/// status change already says which status the entry is in, so its status
/// group and needs-the-human flag aren't repeated. The wording stays true when
/// a workflow change, such as a status rename, changed the entry.
fn describe(change: &Change) -> Vec<String> {
    let status_changed = change.changed.iter().any(|field| field == "status");
    change
        .changed
        .iter()
        .filter_map(|field| match field.as_str() {
            "created" => Some("created".to_owned()),
            "title" => Some("retitled".to_owned()),
            "body" => Some("body edited".to_owned()),
            "workflow" => Some(format!("moved to workflow {}", change.workflow)),
            "status" => Some(format!("status now {}", change.status)),
            "status_group" | "needs_human" if status_changed => None,
            "status_group" => Some("status group changed".to_owned()),
            "needs_human" => Some("needs-the-human flag changed".to_owned()),
            "session" => Some(format!("moved to session {}", change.session)),
            "parent" => Some("part-of link changed".to_owned()),
            "blocked_by" => Some("blocked-by links changed".to_owned()),
            "related_to" => Some("related-to links changed".to_owned()),
            "deleted" if change.deleted => Some("deleted".to_owned()),
            "deleted" => Some("restored".to_owned()),
            other => Some(format!("{other} changed")),
        })
        .collect()
}
