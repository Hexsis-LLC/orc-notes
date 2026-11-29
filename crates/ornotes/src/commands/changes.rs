//! `ornotes changes`.

use crate::cli::ChangesArgs;
use crate::commands::friction::{
    occurrence_change_line, policy_change_line, settlement_change_line,
};
use crate::context::Context;
use crate::output::{CommandResult, Output, to_value};
use crate::render::{
    EntryState, describe_changes, fog_event_line, recorded_reasons, section, session_event_line,
};
use ornotes_core::clock;
use ornotes_core::entry::{self, Change};
use ornotes_core::{fog, friction, session};
use serde_json::json;

/// `changes`: the entries changed since a point, then the session events,
/// fog events, and friction (occurrences, settlements, and policy changes)
/// in the same window, filtered by `--session`.
pub fn run(args: &ChangesArgs, ctx: &mut Context) -> CommandResult {
    let since = entry::parse_since(&args.since)?;
    let session = ctx.session_flag.clone();
    let (changes, events, fog_events, friction) = ctx.read(|tx, workspace| {
        let changes = entry::changes_since(tx, workspace, &since, session.as_deref())?;
        let after = entry::since_time(tx, workspace, &since)?;
        let events = session::events_after(tx, workspace, &after, session.as_deref())?;
        let fog_events = fog::events_since(tx, workspace, &since, session.as_deref())?;
        let session_row = session::filter_row(tx, workspace, session.as_deref())?;
        let friction = friction::changes_since(tx, workspace, &after, session_row)?;
        Ok((changes, events, fog_events, friction))
    })?;
    let text = if changes.is_empty()
        && events.is_empty()
        && fog_events.is_empty()
        && friction.is_empty()
    {
        format!("Nothing changed since {}.", args.since)
    } else {
        let mut text = if changes.is_empty() {
            format!("No entry changed since {}.", args.since)
        } else {
            changes.iter().map(line).collect::<Vec<_>>().join("\n")
        };
        if !events.is_empty() {
            text.push_str("\n\n");
            text.push_str(&section(
                "Session events",
                events.iter().map(session_event_line),
            ));
        }
        if !fog_events.is_empty() {
            text.push_str("\n\n");
            text.push_str(&section(
                "Fog events",
                fog_events.iter().map(fog_event_line),
            ));
        }
        if !friction.is_empty() {
            text.push_str("\n\n");
            text.push_str(&section(
                "Friction",
                friction
                    .occurrences
                    .iter()
                    .map(occurrence_change_line)
                    .chain(friction.settlements.iter().map(settlement_change_line))
                    .chain(friction.policy_events.iter().map(policy_change_line)),
            ));
        }
        text
    };
    Ok(Output::new(
        json!({
            "since": args.since,
            "changes": to_value(&changes),
            "session_events": to_value(&events),
            "fog_events": to_value(&fog_events),
            "friction": to_value(&friction),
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
            has_next_step: change.next_step.is_some(),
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
