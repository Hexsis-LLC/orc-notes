//! `ornotes changes`.

use crate::cli::ChangesArgs;
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use crate::render::{EntryState, describe_changes, section, session_event_line};
use ornotes_core::clock;
use ornotes_core::entry::{self, Change};
use ornotes_core::session;
use serde_json::json;

/// `changes`: the entries changed since a point, then the session events in
/// the same window, each list newest first, filtered by `--session`.
pub fn run(args: &ChangesArgs, ctx: &mut Context) -> CommandResult {
    let since = entry::parse_since(&args.since)?;
    let session = ctx.session_flag.clone();
    let (changes, events) = ctx.read(|tx, workspace| {
        let changes = entry::changes_since(tx, workspace, &since, session.as_deref())?;
        let after = entry::since_time(tx, workspace, &since)?;
        let events = session::events_after(tx, workspace, &after, session.as_deref())?;
        Ok((changes, events))
    })?;
    let text = if changes.is_empty() && events.is_empty() {
        format!("Nothing changed since {}.", args.since)
    } else {
        let entries = if changes.is_empty() {
            format!("No entry changed since {}.", args.since)
        } else {
            changes.iter().map(line).collect::<Vec<_>>().join("\n")
        };
        format!(
            "{entries}\n\n{}",
            section("Session events", events.iter().map(session_event_line))
        )
    };
    Ok(Output::new(
        json!({
            "since": args.since,
            "changes": to_value(&changes),
            "session_events": to_value(&events),
        }),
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
