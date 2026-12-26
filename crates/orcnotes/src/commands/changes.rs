//! `orcnotes changes`.

use crate::cli::ChangesArgs;
use crate::commands::checkpoint::{opening_line, settled_text};
use crate::commands::friction::{
    occurrence_change_line, policy_change_line, settlement_change_line,
};
use crate::commands::log::since_everywhere;
use crate::context::Context;
use crate::joined::{entry_in, marked, session_in};
use crate::output::checkpoint_item_line;
use crate::output::{CommandResult, Output, to_value};
use crate::render::{
    EntryState, checkpoints_removed, describe_changes, fog_event_line, recorded_reasons, section,
    session_event_line,
};
use orcnotes_core::clock;
use orcnotes_core::entry::{self, Change, Since};
use orcnotes_core::workspace::{self, Workspace};
use orcnotes_core::{Result, checkpoint, fog, friction, removal, retro, session};
use rusqlite::Connection;
use serde_json::{Value, json};

/// `changes`: the entries changed since a point, then the session events,
/// fog events, friction (occurrences, settlements, and policy changes), and
/// checkpoints (openings and settled items), and recorded retros in the same
/// window, and how many deleted entries were removed for good, filtered by
/// `--session`.
pub fn run(args: &ChangesArgs, ctx: &mut Context) -> CommandResult {
    let since = since_everywhere(ctx, Some(entry::parse_since(&args.since)?))?
        .expect("a point stays a point");
    let session = ctx.session_flag.clone();
    let joined =
        ctx.each_part(|tx, workspace| part(args, &since, session.as_deref(), tx, workspace))?;
    if joined.group.is_none() {
        let Changed { data, text, .. } = joined.reads.into_iter().next().expect("one read").value;
        return Ok(Output::new(data, text));
    }
    // This machine's own changes, then each other machine's under its name.
    let mut data = json!({"since": args.since});
    let mut texts = Vec::new();
    let mut removed_before = None;
    for read in &joined.reads {
        let mut value = read.value.data.clone();
        removed_before = removed_before.max(value["removed_before"].as_str().map(str::to_owned));
        if let Some(part) = &read.part {
            for (key, target) in [("changes", "id"), ("session_events", "session")] {
                value[key] = marked(Some(part), value[key].take(), |item| match key {
                    "changes" => entry_in(item, target),
                    _ => session_in(item, target),
                })
                .into();
            }
            on_machine(&mut value, &json!(part.machine));
        }
        merge(&mut data, value);
        match read.other() {
            None => texts.push(read.value.text.clone()),
            Some(part) if !read.value.empty => texts.push(format!(
                "On {}, read-only here, named as orcnotes://{}@{}/entry/<id>:\n{}",
                part.machine_name(),
                part.machine_name(),
                part.workspace.name,
                read.value.text
            )),
            Some(_) => {}
        }
    }
    let mut text = texts.join("\n\n");
    if let Some(before) = removed_before {
        data["removed_before"] = json!(before);
    }
    joined.describe(&mut data, &mut text);
    Ok(Output::new(data, text))
}

/// Gives every item in `data`'s lists its `machine`.
fn on_machine(data: &mut Value, machine: &Value) {
    match data {
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|field| on_machine(field, machine)),
        Value::Array(items) => {
            for item in items.iter_mut().filter_map(Value::as_object_mut) {
                item.insert("machine".to_owned(), machine.clone());
            }
        }
        _ => {}
    }
}

/// Adds `more`'s lists and counts to `data`'s, at every level.
fn merge(data: &mut Value, more: Value) {
    match (data, more) {
        (Value::Object(data), Value::Object(more)) => {
            for (key, value) in more {
                match data.get_mut(&key) {
                    Some(held) => merge(held, value),
                    None => {
                        data.insert(key, value);
                    }
                }
            }
        }
        (Value::Array(data), Value::Array(more)) => data.extend(more),
        (data @ Value::Number(_), Value::Number(more)) => {
            *data = json!(data.as_i64().unwrap_or(0) + more.as_i64().unwrap_or(0));
        }
        _ => {}
    }
}

/// What changed in one part.
struct Changed {
    data: Value,
    text: String,
    empty: bool,
}

fn part(
    args: &ChangesArgs,
    since: &Since,
    session: Option<&str>,
    tx: &Connection,
    workspace: &Workspace,
) -> Result<Changed> {
    let changes = entry::changes_since(tx, workspace, since, session)?;
    let after = entry::since_time(tx, workspace, since)?;
    let events = session::events_after(tx, workspace, &after, session)?;
    let fog_events = fog::events_since(tx, workspace, since, session)?;
    let session_row = session::filter_row(tx, workspace, session)?;
    let friction = friction::changes_since(tx, workspace, &after, session_row)?;
    let checkpoints = checkpoint::changes_since(tx, workspace, &after, session_row)?;
    let retros = retro::recorded_since(tx, workspace, &after, session_row)?;
    let renames = workspace::renames_since(tx, workspace, &after, session_row)?;
    let removed = entry::removed_since(tx, workspace, &after, session_row)?;
    // One that arrived after `after` can have been settled long before it.
    let removed_before = removal::reached(
        removal::log_removed_before(tx, workspace.id, session_row)?,
        Some(&after),
        checkpoints.oldest_settled(),
    );
    let empty = changes.is_empty()
        && events.is_empty()
        && fog_events.is_empty()
        && friction.is_empty()
        && checkpoints.is_empty()
        && retros.is_empty()
        && renames.is_empty()
        && removed == 0;
    let mut text =
        if empty {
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
            if !checkpoints.is_empty() {
                text.push_str("\n\n");
                text.push_str(&section(
                    "Checkpoints",
                    checkpoints.opened.iter().map(opening_line).chain(
                        checkpoints.settled.iter().map(|settled| {
                            format!(
                                "{} in {}: {}",
                                checkpoint_item_line(
                                    &settled.item.id,
                                    settled.item.kind,
                                    settled.item.subject.as_deref(),
                                    &settled.item.text
                                )[2..]
                                    .to_owned(),
                                settled.session,
                                settled_text(&settled.item)
                            )
                        }),
                    ),
                ));
            }
            if !retros.is_empty() {
                text.push_str("\n\n");
                text.push_str(&section(
                    "Retros",
                    retros.iter().map(|retro| {
                        format!(
                            "{} in {}, {}: {}",
                            retro.id,
                            retro.session,
                            clock::age(&retro.recorded_at),
                            retro.summary.lines().next().unwrap_or_default()
                        )
                    }),
                ));
            }
            if !renames.is_empty() {
                text.push_str("\n\n");
                text.push_str(&section(
                    "Workspace renames",
                    renames.iter().map(crate::commands::workspace::rename_line),
                ));
            }
            if removed > 0 {
                text.push_str(&format!(
                    "\n\n{removed} deleted {} removed for good.",
                    if removed == 1 {
                        "entry was"
                    } else {
                        "entries were"
                    }
                ));
            }
            text
        };
    let mut data = json!({
        "since": args.since,
        "changes": to_value(&changes),
        "session_events": to_value(&events),
        "fog_events": to_value(&fog_events),
        "friction": to_value(&friction),
        "checkpoints": to_value(&checkpoints),
        "retros": to_value(&retros),
        "workspace_renames": to_value(&renames),
        "removed_entries": removed,
    });
    // A retro since then is among the changes, so this never follows
    // "Nothing changed".
    if let Some(before) = &removed_before {
        text.push_str(&format!("\n\n{}", checkpoints_removed(before)));
        data["removed_before"] = json!(before);
    }
    Ok(Changed { data, text, empty })
}

fn line(change: &Change) -> String {
    // A confirmation of the next step names its note, which its reason
    // isn't repeated as.
    let confirmed = change.confirmed.as_ref();
    let described = describe_changes(
        &change.changed,
        &EntryState {
            workflow: &change.workflow,
            status: &change.status,
            session: &change.session,
            deleted: change.deleted,
            has_next_step: change.next_step.is_some(),
            checklist: &[],
            written_at: None,
            confirmed: confirmed.and_then(|confirmed| confirmed.reason.as_deref()),
            human_note_kept: false,
        },
    );
    let marker = if change.deleted && !change.changed.iter().any(|field| field == "deleted") {
        "  deleted"
    } else {
        ""
    };
    let others: Vec<_> = change
        .reasons
        .iter()
        .filter(|reason| Some(reason.version) != confirmed.map(|confirmed| confirmed.version))
        .cloned()
        .collect();
    let reasons = recorded_reasons(&others)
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
